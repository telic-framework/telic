#!/usr/bin/env python3
"""Mechanical SDK strong-typing budget, negative compile-time test, and policy gate.

Enforces tests/harness/sdk-type-budget.json across all four Telic SDKs:
  1. Go: compiler-exact `go doc -all` inspection + negative compile-time type tests.
  2. TypeScript: zero `any` / `@ts-ignore` / exported `Record<string, unknown>` + `tsc` negative `@ts-expect-error` verification.
  3. Python: AST inspection of all public annotations + zero `# type: ignore` in package + `mypy --strict` positive and negative checks.
  4. Rust: public `serde_json::Value` boundary budget + `cargo test --doc` `compile_fail` doctests.
"""

from __future__ import annotations

import ast
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
BUDGET_PATH = ROOT / "tests" / "harness" / "sdk-type-budget.json"


def _run(cmd: list[str], *, cwd: Path = ROOT, env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        cmd,
        cwd=str(cwd),
        env=env,
        text=True,
        capture_output=True,
        check=False,
    )


def check_go(budget: dict[str, object]) -> list[str]:
    errors: list[str] = []
    go_cfg = budget["go"]
    assert isinstance(go_cfg, dict)
    pkg_dir = ROOT / str(go_cfg["package_dir"])

    proc = _run(["go", "doc", "-all", "."], cwd=pkg_dir)
    if proc.returncode != 0:
        return [f"go doc -all failed: {proc.stderr.strip()}"]

    allowed_raw = [item["pattern"] for item in go_cfg["allowed_exported_raw_message_symbols"]]
    # Inspect non-comment declaration lines in `go doc -all` output.
    for lineno, raw_line in enumerate(proc.stdout.splitlines(), start=1):
        # Indented doc prose starts with 4 spaces (struct fields start with \t).
        if raw_line.startswith("    "):
            continue
        line = raw_line.strip()
        if not line or line.startswith("//") or line.startswith("package ") or line.startswith("import "):
            continue

        if "map[string]any" in line or "map[string]interface{}" in line:
            errors.append(f"go doc:{lineno}: forbidden map[string]any in exported API: {line}")
        if "interface{}" in line:
            errors.append(f"go doc:{lineno}: forbidden interface{{}} in exported API: {line}")

        # Strip compile-time generic type parameter brackets `[T any]`, `[In, Out any]`, etc.
        without_type_params = re.sub(r"\[[A-Za-z0-9_,\s]+?\bany\b\]", "[]", line)
        if re.search(r"\bany\b", without_type_params):
            errors.append(f"go doc:{lineno}: forbidden value-level `any` in exported API: {line}")

        if "json.RawMessage" in line:
            normalized = re.sub(r"\s+", " ", line)
            if not any(pattern in normalized for pattern in allowed_raw):
                errors.append(f"go doc:{lineno}: unauthorized json.RawMessage in exported API: {line}")

    # Negative compile-time type tests for Go (each snippet must fail `go build`).
    negative_cases = {
        "wrong_input_type": """package negcheck
import telic "github.com/telic-framework/telic/sdk/go"
type InA struct { Message string `json:"message"` }
type InB struct { Count int `json:"count"` }
type OutA struct { OK bool `json:"ok"` }
func f(t telic.EngineTransport, p telic.TypedPlan[InA, OutA], pl telic.EnginePluginTarget) {
    _, _ = telic.RunTyped(t, p, InB{Count: 1}, pl, "run:neg")
}
""",
        "wrong_output_assignment": """package negcheck
import telic "github.com/telic-framework/telic/sdk/go"
type InA struct { Message string `json:"message"` }
type OutA struct { OK bool `json:"ok"` }
type OutB struct { Score int `json:"score"` }
func f(t telic.EngineTransport, p telic.TypedPlan[InA, OutA], pl telic.EnginePluginTarget) {
    var _ telic.TypedExecutionOutcome[OutB]
    var bad telic.TypedExecutionOutcome[OutB]
    bad, _ = telic.RunTyped(t, p, InA{Message: "ok"}, pl, "run:neg")
    _ = bad
}
""",
        "wrong_binding_finish": """package negcheck
import telic "github.com/telic-framework/telic/sdk/go"
type OutA struct { OK bool `json:"ok"` }
type OutB struct { Score int `json:"score"` }
func f(b *telic.TypedFlowBuilder[OutA, OutA]) {
    wrong := telic.NewBinding[OutB]("wrong")
    _ = b.FinishBinding(wrong)
}
""",
        "closed_page_summary_field": """package negcheck
import telic "github.com/telic-framework/telic/sdk/go"
func f(page telic.DurableQueryPage[telic.DurableRunIndexSummary]) {
    _ = page.Items[0].NonexistentField
}
""",
    }
    with tempfile.TemporaryDirectory(prefix="telic-go-neg-") as tmp:
        tmp_path = Path(tmp)
        (tmp_path / "go.mod").write_text(
            f"module example.com/negcheck\n\ngo 1.26.0\n\n"
            f"require github.com/telic-framework/telic/sdk/go v0.0.0\n\n"
            f"replace github.com/telic-framework/telic/sdk/go => {pkg_dir}\n",
            encoding="utf-8",
        )
        for name, src in negative_cases.items():
            case_dir = tmp_path / name
            case_dir.mkdir()
            (case_dir / "check.go").write_text(src, encoding="utf-8")
            res = _run(["go", "build", f"./{name}"], cwd=tmp_path)
            if res.returncode == 0:
                errors.append(f"go negative type test `{name}` unexpectedly compiled!")

    return errors


def check_typescript(budget: dict[str, object]) -> list[str]:
    errors: list[str] = []
    ts_cfg = budget["typescript"]
    assert isinstance(ts_cfg, dict)
    src_dir = ROOT / str(ts_cfg["source_dir"])

    any_pattern = re.compile(r"(:\s*any\b|\bas\s+any\b|<any>|\bany\[\])")
    ignore_pattern = re.compile(r"@ts-(ignore|nocheck|expect-error)")

    for ts_file in sorted(src_dir.rglob("*.ts")):
        lines = ts_file.read_text(encoding="utf-8").splitlines()
        in_exported_type = False
        brace_depth = 0
        for lineno, line in enumerate(lines, start=1):
            stripped = line.strip()
            if stripped.startswith("//") or stripped.startswith("*"):
                if ignore_pattern.search(stripped):
                    errors.append(f"{ts_file.relative_to(ROOT)}:{lineno}: forbidden TS ignore directive: {stripped}")
                continue
            if any_pattern.search(line):
                errors.append(f"{ts_file.relative_to(ROOT)}:{lineno}: forbidden `any` in TS SDK source: {stripped}")
            if ignore_pattern.search(line):
                errors.append(f"{ts_file.relative_to(ROOT)}:{lineno}: forbidden TS ignore directive: {stripped}")

            if re.match(r"^export\s+(type|interface|class|function|const)\b", stripped):
                in_exported_type = True
                brace_depth = line.count("{") - line.count("}")
            elif in_exported_type:
                brace_depth += line.count("{") - line.count("}")

            if in_exported_type and "Record<string, unknown>" in line:
                errors.append(
                    f"{ts_file.relative_to(ROOT)}:{lineno}: forbidden Record<string, unknown> in exported TS API: {stripped}"
                )

            if in_exported_type and brace_depth <= 0 and (stripped.endswith(";") or stripped.endswith("}")):
                in_exported_type = False

    # Running `tsc -p tsconfig.json` enforces both strict compilation AND all `@ts-expect-error` negative tests in test/typed.ts.
    tsc = _run(["pnpm", "--dir", "sdk/typescript", "run", "build"])
    if tsc.returncode != 0:
        errors.append(f"TypeScript build / @ts-expect-error negative check failed:\n{tsc.stdout}\n{tsc.stderr}")

    return errors


def _annotation_contains_any(node: ast.AST | None) -> bool:
    if node is None:
        return False
    for child in ast.walk(node):
        if isinstance(child, ast.Name) and child.id == "Any":
            return True
        if isinstance(child, ast.Attribute) and child.attr == "Any":
            return True
    return False


def check_python(budget: dict[str, object]) -> list[str]:
    errors: list[str] = []
    py_cfg = budget["python"]
    assert isinstance(py_cfg, dict)
    pkg_dir = ROOT / str(py_cfg["package_dir"])

    # 1. Zero `# type: ignore` anywhere in package source.
    for py_file in sorted(pkg_dir.rglob("*.py")):
        rel = py_file.relative_to(ROOT)
        text = py_file.read_text(encoding="utf-8")
        for lineno, line in enumerate(text.splitlines(), start=1):
            if "# type: ignore" in line:
                errors.append(f"{rel}:{lineno}: forbidden `# type: ignore` in Python SDK source")

    # 2. Zero `Any` anywhere in strict_zero_any_modules.
    for rel_str in py_cfg["strict_zero_any_modules"]:
        path = ROOT / str(rel_str)
        tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
        for node in ast.walk(tree):
            if isinstance(node, ast.Name) and node.id == "Any":
                errors.append(f"{rel_str}:{getattr(node, 'lineno', 0)}: forbidden `Any` in zero-Any module")
            if isinstance(node, ast.ImportFrom):
                for alias in node.names:
                    if alias.name == "Any":
                        errors.append(f"{rel_str}:{node.lineno}: forbidden `from ... import Any` in zero-Any module")

    # 3. Zero `Any` in any public class/function/method signature or alias in __init__.py.
    init_path = pkg_dir / "__init__.py"
    init_tree = ast.parse(init_path.read_text(encoding="utf-8"), filename=str(init_path))
    for node in init_tree.body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and not node.name.startswith("_"):
            for arg in [*node.args.posonlyargs, *node.args.args, *node.args.kwonlyargs]:
                if _annotation_contains_any(arg.annotation):
                    errors.append(f"sdk/python/src/telic/__init__.py:{node.lineno}: public function `{node.name}` arg `{arg.arg}` uses Any")
            if _annotation_contains_any(node.returns):
                errors.append(f"sdk/python/src/telic/__init__.py:{node.lineno}: public function `{node.name}` return uses Any")
        elif isinstance(node, ast.ClassDef) and not node.name.startswith("_"):
            for item in node.body:
                if isinstance(item, (ast.FunctionDef, ast.AsyncFunctionDef)) and (
                    not item.name.startswith("_") or item.name == "__init__"
                ):
                    for arg in [*item.args.posonlyargs, *item.args.args, *item.args.kwonlyargs]:
                        if _annotation_contains_any(arg.annotation):
                            errors.append(
                                f"sdk/python/src/telic/__init__.py:{item.lineno}: public method `{node.name}.{item.name}` arg `{arg.arg}` uses Any"
                            )
                    if _annotation_contains_any(item.returns):
                        errors.append(
                            f"sdk/python/src/telic/__init__.py:{item.lineno}: public method `{node.name}.{item.name}` return uses Any"
                        )
        elif isinstance(node, ast.Assign):
            for target in node.targets:
                if isinstance(target, ast.Name) and not target.id.startswith("_") and _annotation_contains_any(node.value):
                    errors.append(
                        f"sdk/python/src/telic/__init__.py:{node.lineno}: public alias `{target.id}` uses Any"
                    )

    # 4. Run mypy --strict on package and positive typed tests.
    mypy_pos = _run(
        [
            "uv",
            "run",
            "--project",
            "sdk/python",
            "--frozen",
            "python",
            "-m",
            "mypy",
            "sdk/python/src/telic",
            "sdk/python/tests/test_typed.py",
        ]
    )
    if mypy_pos.returncode != 0:
        errors.append(f"Python mypy --strict positive check failed:\n{mypy_pos.stdout}\n{mypy_pos.stderr}")

    # 5. Run mypy --strict on negative typing tests and verify every expected error fires.
    neg_path = ROOT / "sdk" / "python" / "tests" / "typing_negative.py"
    expected_errors: dict[int, str] = {}
    for lineno, line in enumerate(neg_path.read_text(encoding="utf-8").splitlines(), start=1):
        match = re.search(r"#\s*EXPECT_ERROR:\s*([a-z0-9_-]+)", line)
        if match:
            expected_errors[lineno] = match.group(1)

    mypy_neg = _run(
        [
            "uv",
            "run",
            "--project",
            "sdk/python",
            "--frozen",
            "python",
            "-m",
            "mypy",
            str(neg_path),
        ]
    )
    actual_errors: dict[int, set[str]] = {}
    for line in mypy_neg.stdout.splitlines():
        m = re.match(r"^.*typing_negative\.py:(\d+):\s*error:.*\[([a-z0-9_-]+)\]\s*$", line)
        if m:
            actual_errors.setdefault(int(m.group(1)), set()).add(m.group(2))

    for lineno, code in sorted(expected_errors.items()):
        if code not in actual_errors.get(lineno, set()):
            errors.append(
                f"Python negative typing test line {lineno} expected mypy error [{code}], got {sorted(actual_errors.get(lineno, set()))}"
            )
    for lineno, codes in sorted(actual_errors.items()):
        if lineno not in expected_errors:
            errors.append(f"Python negative typing test line {lineno} had unexpected mypy errors {sorted(codes)}")

    return errors


def check_rust(budget: dict[str, object]) -> list[str]:
    errors: list[str] = []
    rust_cfg = budget["rust"]
    assert isinstance(rust_cfg, dict)
    src_dir = ROOT / str(rust_cfg["source_dir"])
    allowed_map = rust_cfg["allowed_pub_serde_json_value_boundaries"]
    assert isinstance(allowed_map, dict)

    for rs_file in sorted(src_dir.rglob("*.rs")):
        rel = str(rs_file.relative_to(ROOT))
        lines = rs_file.read_text(encoding="utf-8").splitlines()
        in_test_mod = False
        pub_value_lines = 0
        for idx, line in enumerate(lines):
            lineno = idx + 1
            stripped = line.strip()
            if stripped == "mod tests {" or (
                stripped.startswith("#[cfg(test)]")
                and idx + 1 < len(lines)
                and lines[idx + 1].strip().startswith("mod ")
            ):
                in_test_mod = True
            if in_test_mod:
                continue
            if "#[allow(warnings)]" in stripped:
                errors.append(f"{rel}:{lineno}: forbidden #[allow(warnings)]")
            if stripped.startswith("//"):
                continue
            if re.search(r"\bValue\b", stripped) and (
                stripped.startswith("pub ")
                or ": Value" in stripped
                or "&Value" in stripped
                or "-> Result<Value" in stripped
                or "-> EngineResult<Value" in stripped
            ):
                pub_value_lines += 1

        max_allowed = int(allowed_map.get(rel, {}).get("max_lines", 0))
        if pub_value_lines > max_allowed:
            errors.append(
                f"{rel}: public serde_json::Value count {pub_value_lines} exceeds budget {max_allowed}"
            )

    # Rust compile_fail doctests.
    doctest = _run(["cargo", "test", "--locked", "-p", "telic", "--doc"])
    if doctest.returncode != 0:
        errors.append(f"Rust compile_fail doctests failed:\n{doctest.stdout}\n{doctest.stderr}")

    return errors


def main() -> int:
    import argparse

    parser = argparse.ArgumentParser(description="Verify Telic SDK strong-typing budgets and negative type tests.")
    parser.add_argument(
        "--language",
        choices=["go", "typescript", "python", "rust"],
        default=None,
        help="Run only the specified SDK language gate (default: all four).",
    )
    args = parser.parse_args()

    budget = json.loads(BUDGET_PATH.read_text(encoding="utf-8"))
    all_errors: list[str] = []

    checks = [
        ("go", "Go", check_go),
        ("typescript", "TypeScript", check_typescript),
        ("python", "Python", check_python),
        ("rust", "Rust", check_rust),
    ]
    for key, label, fn in checks:
        if args.language is not None and args.language != key:
            continue
        errs = fn(budget)
        if errs:
            print(f"[FAIL] {label} typing gate ({len(errs)} issue(s)):")
            for err in errs:
                print(f"  - {err}")
            all_errors.extend(errs)
        else:
            print(f"[PASS] {label} typing gate")

    if all_errors:
        return 1
    scope = args.language if args.language is not None else "All four"
    print(f"{scope} SDK strong-typing gate(s) passed with zero budget violations.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
