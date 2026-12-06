//! Pure-Rust strict indentation-based `.telic.yaml` subset parser and `.telic.json` loader.
//!
//! Deliberately rejects YAML footguns:
//! - tabs (`\t`) anywhere outside quoted strings
//! - anchors, aliases, and merge keys (`&`, `*`, `<<`)
//! - YAML tags (`!`)
//! - multi-document separators (`---`, `...`)
//! - floating-point numbers (only exact integers within `MAX_EXACT_INTEGER` bounds)
//! - unquoted Norway booleans (`yes`, `no`, `on`, `off`, `y`, `n`)
//! - duplicate keys in any mapping

use std::path::Path;

use serde_json::{Map, Number, Value};
use telic_core::MAX_EXACT_INTEGER;
use telic_runtime::decode_strict_json_value;

use crate::error::{ManifestError, ManifestResult};

/// Load and strictly parse either a `.telic.json`/`.json` or `.telic.yaml`/`.yaml` file.
///
/// # Errors
///
/// Returns a parse or I/O error if the file cannot be read or violates strict JSON/YAML rules.
pub fn parse_document_file(path: &Path) -> ManifestResult<Value> {
    let raw = std::fs::read_to_string(path)?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if ext == "json" {
        decode_strict_json_value(raw.as_bytes()).map_err(ManifestError::Parse)
    } else {
        parse_strict_yaml(&raw)
    }
}

#[derive(Debug, Clone)]
struct Line<'a> {
    number: usize,
    indent: usize,
    content: &'a str,
}

/// Parse a strict Telic YAML subset document into a canonical `serde_json::Value`.
///
/// # Errors
///
/// Returns [`ManifestError::Parse`] on any syntax error or forbidden YAML construct.
pub fn parse_strict_yaml(input: &str) -> ManifestResult<Value> {
    let mut lines = Vec::new();
    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);

        // Reject tabs in leading indentation or outside quotes.
        reject_unquoted_tabs(line, line_no)?;

        let stripped = strip_comment(line, line_no)?;
        let trimmed = stripped.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "---"
            || trimmed.starts_with("--- ")
            || trimmed == "..."
            || trimmed.starts_with("... ")
        {
            return Err(ManifestError::Parse(format!(
                "line {line_no}: multi-document YAML markers ('---'/'...') are forbidden"
            )));
        }
        let indent = stripped.bytes().take_while(|b| *b == b' ').count();
        lines.push(Line {
            number: line_no,
            indent,
            content: stripped[indent..].trim_end(),
        });
    }

    if lines.is_empty() {
        return Err(ManifestError::Parse("empty YAML document".to_owned()));
    }

    let mut cursor = 0_usize;
    let value = parse_block(&lines, &mut cursor, lines[0].indent)?;
    if cursor < lines.len() {
        return Err(ManifestError::Parse(format!(
            "line {}: unexpected trailing content",
            lines[cursor].number
        )));
    }
    Ok(value)
}

fn reject_unquoted_tabs(line: &str, line_no: usize) -> ManifestResult<()> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for ch in line.chars() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '\t' => {
                return Err(ManifestError::Parse(format!(
                    "line {line_no}: tab characters are forbidden in strict Telic YAML"
                )));
            }
            '"' => in_double = true,
            '\'' => in_single = true,
            '#' => break,
            _ => {}
        }
    }
    Ok(())
}

fn strip_comment(line: &str, line_no: usize) -> ManifestResult<&str> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut prev_ws = true;
    for (i, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_double = true;
                prev_ws = false;
            }
            '\'' => {
                in_single = true;
                prev_ws = false;
            }
            '#' if prev_ws => return Ok(&line[..i]),
            c => prev_ws = c.is_whitespace(),
        }
    }
    if in_single || in_double {
        return Err(ManifestError::Parse(format!(
            "line {line_no}: unterminated quoted string"
        )));
    }
    Ok(line)
}

fn parse_block(
    lines: &[Line<'_>],
    cursor: &mut usize,
    expected_indent: usize,
) -> ManifestResult<Value> {
    let line = &lines[*cursor];
    if line.indent != expected_indent {
        return Err(ManifestError::Parse(format!(
            "line {}: unexpected indentation {} (expected {expected_indent})",
            line.number, line.indent
        )));
    }
    if line.content == "-" || line.content.starts_with("- ") {
        parse_sequence(lines, cursor, expected_indent)
    } else if split_mapping_entry(line.content, line.number)?.is_some() {
        parse_mapping(lines, cursor, expected_indent)
    } else {
        let val = parse_inline_value(line.content, line.number)?;
        *cursor += 1;
        Ok(val)
    }
}

fn parse_sequence(
    lines: &[Line<'_>],
    cursor: &mut usize,
    seq_indent: usize,
) -> ManifestResult<Value> {
    let mut items = Vec::new();
    while *cursor < lines.len() {
        let line = &lines[*cursor];
        if line.indent < seq_indent {
            break;
        }
        if line.indent > seq_indent {
            return Err(ManifestError::Parse(format!(
                "line {}: unexpected indentation inside sequence",
                line.number
            )));
        }
        let rest = if line.content == "-" {
            ""
        } else if let Some(after) = line.content.strip_prefix("- ") {
            after.trim_start()
        } else {
            break;
        };

        let item_line_no = line.number;
        *cursor += 1;

        if rest.is_empty() {
            if *cursor >= lines.len() || lines[*cursor].indent <= seq_indent {
                items.push(Value::Null);
            } else {
                let child_indent = lines[*cursor].indent;
                items.push(parse_block(lines, cursor, child_indent)?);
            }
        } else if let Some((key, val_part)) = split_mapping_entry(rest, item_line_no)? {
            // Inline mapping started on the `- key: value` line.
            let mut map = Map::new();
            let entry_indent = seq_indent + 2;
            insert_mapping_entry(
                &mut map,
                key,
                val_part,
                item_line_no,
                entry_indent,
                lines,
                cursor,
            )?;
            while *cursor < lines.len() && lines[*cursor].indent >= entry_indent {
                if lines[*cursor].indent > entry_indent {
                    return Err(ManifestError::Parse(format!(
                        "line {}: unexpected indentation in sequence mapping item",
                        lines[*cursor].number
                    )));
                }
                let next_line = &lines[*cursor];
                let Some((k, v)) = split_mapping_entry(next_line.content, next_line.number)? else {
                    return Err(ManifestError::Parse(format!(
                        "line {}: expected mapping key: value entry",
                        next_line.number
                    )));
                };
                let ln = next_line.number;
                *cursor += 1;
                insert_mapping_entry(&mut map, k, v, ln, entry_indent, lines, cursor)?;
            }
            items.push(Value::Object(map));
        } else {
            items.push(parse_inline_value(rest, item_line_no)?);
        }
    }
    Ok(Value::Array(items))
}

fn parse_mapping(
    lines: &[Line<'_>],
    cursor: &mut usize,
    map_indent: usize,
) -> ManifestResult<Value> {
    let mut map = Map::new();
    while *cursor < lines.len() {
        let line = &lines[*cursor];
        if line.indent < map_indent {
            break;
        }
        if line.indent > map_indent {
            return Err(ManifestError::Parse(format!(
                "line {}: unexpected indentation inside mapping",
                line.number
            )));
        }
        let Some((key, val_part)) = split_mapping_entry(line.content, line.number)? else {
            return Err(ManifestError::Parse(format!(
                "line {}: expected 'key: value' mapping entry",
                line.number
            )));
        };
        let line_no = line.number;
        *cursor += 1;
        insert_mapping_entry(&mut map, key, val_part, line_no, map_indent, lines, cursor)?;
    }
    Ok(Value::Object(map))
}

fn insert_mapping_entry(
    map: &mut Map<String, Value>,
    raw_key: &str,
    val_part: &str,
    line_no: usize,
    parent_indent: usize,
    lines: &[Line<'_>],
    cursor: &mut usize,
) -> ManifestResult<()> {
    let key = parse_key(raw_key, line_no)?;
    if map.contains_key(&key) {
        return Err(ManifestError::Parse(format!(
            "line {line_no}: duplicate mapping key {key:?}"
        )));
    }
    let value = if val_part.is_empty() {
        if *cursor < lines.len() && lines[*cursor].indent > parent_indent {
            let child_indent = lines[*cursor].indent;
            parse_block(lines, cursor, child_indent)?
        } else {
            Value::Null
        }
    } else {
        parse_inline_value(val_part, line_no)?
    };
    map.insert(key, value);
    Ok(())
}

fn parse_key(raw: &str, line_no: usize) -> ManifestResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ManifestError::Parse(format!(
            "line {line_no}: empty mapping key"
        )));
    }
    if trimmed == "<<" {
        return Err(ManifestError::Parse(format!(
            "line {line_no}: YAML merge keys ('<<') are forbidden"
        )));
    }
    reject_forbidden_prefixes(trimmed, line_no)?;
    if trimmed.starts_with('"') || trimmed.starts_with('\'') {
        let val = parse_quoted_string(trimmed, line_no)?;
        Ok(val)
    } else {
        reject_norway_bool(trimmed, line_no)?;
        Ok(trimmed.to_owned())
    }
}

fn split_mapping_entry(content: &str, line_no: usize) -> ManifestResult<Option<(&str, &str)>> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut depth_brace = 0_usize;
    let mut depth_bracket = 0_usize;

    let bytes = content.as_bytes();
    for (i, ch) in content.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            '{' => depth_brace += 1,
            '}' => depth_brace = depth_brace.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            ':' if depth_brace == 0 && depth_bracket == 0 => {
                let next_is_boundary = i + 1 == bytes.len() || bytes[i + 1] == b' ';
                if next_is_boundary {
                    let key = content[..i].trim();
                    let val = content[i + 1..].trim();
                    return Ok(Some((key, val)));
                }
            }
            _ => {}
        }
    }
    if in_single || in_double {
        return Err(ManifestError::Parse(format!(
            "line {line_no}: unterminated quoted string"
        )));
    }
    Ok(None)
}

fn parse_inline_value(raw: &str, line_no: usize) -> ManifestResult<Value> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Value::Null);
    }
    reject_forbidden_prefixes(trimmed, line_no)?;

    if trimmed.starts_with('[') {
        if !trimmed.ends_with(']') {
            return Err(ManifestError::Parse(format!(
                "line {line_no}: unterminated flow array"
            )));
        }
        let inner = trimmed[1..trimmed.len() - 1].trim();
        if inner.is_empty() {
            return Ok(Value::Array(Vec::new()));
        }
        let parts = split_flow_items(inner, line_no)?;
        let mut items = Vec::with_capacity(parts.len());
        for part in parts {
            items.push(parse_inline_value(part, line_no)?);
        }
        return Ok(Value::Array(items));
    }

    if trimmed.starts_with('{') {
        if !trimmed.ends_with('}') {
            return Err(ManifestError::Parse(format!(
                "line {line_no}: unterminated flow object"
            )));
        }
        let inner = trimmed[1..trimmed.len() - 1].trim();
        if inner.is_empty() {
            return Ok(Value::Object(Map::new()));
        }
        let parts = split_flow_items(inner, line_no)?;
        let mut map = Map::new();
        for part in parts {
            let Some((raw_k, raw_v)) = split_mapping_entry(part, line_no)? else {
                return Err(ManifestError::Parse(format!(
                    "line {line_no}: invalid flow object entry {part:?}"
                )));
            };
            let key = parse_key(raw_k, line_no)?;
            if map.contains_key(&key) {
                return Err(ManifestError::Parse(format!(
                    "line {line_no}: duplicate mapping key {key:?}"
                )));
            }
            map.insert(key, parse_inline_value(raw_v, line_no)?);
        }
        return Ok(Value::Object(map));
    }

    if trimmed.starts_with('"') || trimmed.starts_with('\'') {
        return Ok(Value::String(parse_quoted_string(trimmed, line_no)?));
    }

    if trimmed == "null" || trimmed == "~" {
        return Ok(Value::Null);
    }
    if trimmed == "true" {
        return Ok(Value::Bool(true));
    }
    if trimmed == "false" {
        return Ok(Value::Bool(false));
    }

    reject_norway_bool(trimmed, line_no)?;

    if looks_like_float_or_special_number(trimmed) {
        return Err(ManifestError::Parse(format!(
            "line {line_no}: floating-point or non-exact numeric literal {trimmed:?} is forbidden"
        )));
    }

    if let Ok(int_val) = trimmed.parse::<i64>() {
        #[allow(clippy::cast_possible_wrap)]
        let max_exact = MAX_EXACT_INTEGER as i64;
        if int_val < -max_exact || int_val > max_exact {
            return Err(ManifestError::Parse(format!(
                "line {line_no}: integer {int_val} exceeds exact cross-language integer bounds"
            )));
        }
        return Ok(Value::Number(Number::from(int_val)));
    }

    Ok(Value::String(trimmed.to_owned()))
}

fn split_flow_items(inner: &str, line_no: usize) -> ManifestResult<Vec<&str>> {
    let mut items = Vec::new();
    let mut start = 0_usize;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut depth_brace = 0_usize;
    let mut depth_bracket = 0_usize;

    for (i, ch) in inner.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            '{' => depth_brace += 1,
            '}' => depth_brace = depth_brace.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            ',' if depth_brace == 0 && depth_bracket == 0 => {
                let piece = inner[start..i].trim();
                if piece.is_empty() {
                    return Err(ManifestError::Parse(format!(
                        "line {line_no}: empty item in flow collection"
                    )));
                }
                items.push(piece);
                start = i + 1;
            }
            _ => {}
        }
    }
    if in_single || in_double || depth_brace != 0 || depth_bracket != 0 {
        return Err(ManifestError::Parse(format!(
            "line {line_no}: unbalanced delimiters in flow collection"
        )));
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() {
        items.push(tail);
    }
    Ok(items)
}

fn parse_quoted_string(raw: &str, line_no: usize) -> ManifestResult<String> {
    if raw.starts_with('"') {
        serde_json::from_str::<String>(raw).map_err(|err| {
            ManifestError::Parse(format!(
                "line {line_no}: invalid double-quoted string: {err}"
            ))
        })
    } else if raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2 {
        Ok(raw[1..raw.len() - 1].replace("''", "'"))
    } else {
        Err(ManifestError::Parse(format!(
            "line {line_no}: malformed quoted string {raw:?}"
        )))
    }
}

fn reject_forbidden_prefixes(token: &str, line_no: usize) -> ManifestResult<()> {
    if token.starts_with('&') || token.starts_with('*') {
        return Err(ManifestError::Parse(format!(
            "line {line_no}: YAML anchors and aliases ('&'/'*') are forbidden"
        )));
    }
    if token.starts_with('!') {
        return Err(ManifestError::Parse(format!(
            "line {line_no}: YAML tags ('!') are forbidden"
        )));
    }
    if token == "<<" {
        return Err(ManifestError::Parse(format!(
            "line {line_no}: YAML merge keys ('<<') are forbidden"
        )));
    }
    Ok(())
}

fn reject_norway_bool(token: &str, line_no: usize) -> ManifestResult<()> {
    let lower = token.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "yes" | "no" | "on" | "off" | "y" | "n" | "true" | "false"
    ) && token != "true"
        && token != "false"
    {
        return Err(ManifestError::Parse(format!(
            "line {line_no}: unquoted YAML boolean variant {token:?} is forbidden; use lowercase true/false or quote it"
        )));
    }
    Ok(())
}

fn looks_like_float_or_special_number(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    if matches!(lower.as_str(), ".inf" | "+.inf" | "-.inf" | ".nan") {
        return true;
    }
    let body = token
        .strip_prefix('-')
        .or_else(|| token.strip_prefix('+'))
        .unwrap_or(token);
    if body.is_empty() || !body.as_bytes()[0].is_ascii_digit() {
        return false;
    }
    // Reject floats like `1.5`, `1e3`, `1.0e-2` while allowing version strings like `1.0.0`?
    // Actually if it parses as f64 and not i64, it's a float!
    token.parse::<i64>().is_err() && token.parse::<f64>().is_ok()
}
