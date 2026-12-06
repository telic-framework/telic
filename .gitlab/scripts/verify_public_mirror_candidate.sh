#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C

readonly MAX_PUBLIC_MIRROR_BLOB_BYTES=$((8 * 1024 * 1024))
# Gitleaks interprets this flag in decimal megabytes. Nine keeps every admitted
# 8 MiB record below its skip threshold; the byte-exact limit remains authority.
readonly GITLEAKS_MAX_TARGET_MEGABYTES=9
readonly GIT_LFS_POINTER_HEADER_HEX=76657273696f6e2068747470733a2f2f6769742d6c66732e6769746875622e636f6d2f737065632f7631
readonly MAX_ZIP_EOCD_CANDIDATES=4096
readonly MAX_ZIP_DIRECTORY_ENTRIES=4096

script_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
gitleaks_binary=$(command -v gitleaks)
test "$("$script_root/verify_pinned_gitleaks_version.sh" \
  "$gitleaks_binary")" = 8.24.3

read_little_endian_uint() {
  local path=$1
  local offset=$2
  local width=$3
  local byte multiplier=1 value=0
  local -a bytes=()
  read -r -a bytes < <(od -An -v -tu1 -j "$offset" -N "$width" "$path")
  if test "${#bytes[@]}" -ne "$width"; then
    return 1
  fi
  for byte in "${bytes[@]}"; do
    if ! [[ "$byte" =~ ^[0-9]+$ ]] || test "$byte" -gt 255; then
      return 1
    fi
    value=$((value + byte * multiplier))
    multiplier=$((multiplier * 256))
  done
  printf '%s\n' "$value"
}

read_hex_at() {
  local path=$1
  local offset=$2
  local width=$3
  od -An -v -tx1 -j "$offset" -N "$width" "$path" | tr -d ' \n'
}

zip_container_present() {
  local path=$1
  local size tail_size tail_offset relative_eocd_offset eocd_offset comment_length
  local disk_number central_disk entries_on_disk entries_total
  local central_size central_offset archive_base central_start central_end
  local cursor entry filename_length extra_length entry_comment_length
  local local_offset local_start signature digital_signature_length valid
  local eocd_candidate_count=0

  size=$(wc -c < "$path" | tr -d ' ')
  if test "$size" -lt 22; then
    return 1
  fi
  tail_size=65557
  if test "$size" -lt "$tail_size"; then
    tail_size=$size
  fi
  tail_offset=$((size - tail_size))
  while IFS= read -r relative_eocd_offset; do
    eocd_candidate_count=$((eocd_candidate_count + 1))
    if test "$eocd_candidate_count" -gt "$MAX_ZIP_EOCD_CANDIDATES"; then
      return 0
    fi
    if ! [[ "$relative_eocd_offset" =~ ^[0-9]+$ ]]; then
      continue
    fi
    eocd_offset=$((tail_offset + relative_eocd_offset))
    if test $((eocd_offset + 22)) -gt "$size"; then
      continue
    fi
    comment_length=$(read_little_endian_uint "$path" $((eocd_offset + 20)) 2) \
      || continue
    if test $((eocd_offset + 22 + comment_length)) -gt "$size"; then
      continue
    fi
    disk_number=$(read_little_endian_uint "$path" $((eocd_offset + 4)) 2) \
      || continue
    central_disk=$(read_little_endian_uint "$path" $((eocd_offset + 6)) 2) \
      || continue
    entries_on_disk=$(read_little_endian_uint "$path" $((eocd_offset + 8)) 2) \
      || continue
    entries_total=$(read_little_endian_uint "$path" $((eocd_offset + 10)) 2) \
      || continue
    central_size=$(read_little_endian_uint "$path" $((eocd_offset + 12)) 4) \
      || continue
    central_offset=$(read_little_endian_uint "$path" $((eocd_offset + 16)) 4) \
      || continue

    if test "$disk_number" -ne 0 || test "$central_disk" -ne 0; then
      if test "$central_disk" -le "$disk_number" \
        && test "$entries_on_disk" -le "$entries_total"; then
        # A later split volume cannot authenticate the local headers held by
        # earlier volumes. The EOCD is enough to classify it as an unscannable
        # ZIP, but it is never expanded or treated as a complete archive.
        return 0
      fi
      continue
    fi
    if test "$entries_on_disk" -ne "$entries_total"; then
      continue
    fi
    if test "$entries_total" -eq 65535 \
      || test "$central_size" -eq 4294967295 \
      || test "$central_offset" -eq 4294967295; then
      if test "$eocd_offset" -ge 20 \
        && test "$(read_hex_at "$path" $((eocd_offset - 20)) 4)" = 504b0607; then
        return 0
      fi
      continue
    fi
    if test "$central_size" -gt "$eocd_offset" \
      || test "$central_offset" -gt $((eocd_offset - central_size)); then
      continue
    fi

    archive_base=$((eocd_offset - central_size - central_offset))
    central_start=$((archive_base + central_offset))
    central_end=$((central_start + central_size))
    if test "$central_end" -ne "$eocd_offset"; then
      continue
    fi
    if test "$entries_total" -eq 0; then
      if test "$central_size" -eq 0; then
        return 0
      fi
      continue
    fi
    if test "$entries_total" -gt "$MAX_ZIP_DIRECTORY_ENTRIES"; then
      if test "$central_size" -ge 46 \
        && test "$(read_hex_at "$path" "$central_start" 4)" = 504b0102; then
        return 0
      fi
      continue
    fi

    cursor=$central_start
    valid=1
    for ((entry = 0; entry < entries_total; entry++)); do
      if test $((cursor + 46)) -gt "$central_end" \
        || test "$(read_hex_at "$path" "$cursor" 4)" != 504b0102; then
        valid=0
        break
      fi
      filename_length=$(read_little_endian_uint "$path" $((cursor + 28)) 2) \
        || { valid=0; break; }
      extra_length=$(read_little_endian_uint "$path" $((cursor + 30)) 2) \
        || { valid=0; break; }
      entry_comment_length=$(read_little_endian_uint "$path" $((cursor + 32)) 2) \
        || { valid=0; break; }
      local_offset=$(read_little_endian_uint "$path" $((cursor + 42)) 4) \
        || { valid=0; break; }
      local_start=$((archive_base + local_offset))
      if test "$local_start" -lt "$archive_base" \
        || test $((local_start + 30)) -gt "$central_start" \
        || test "$(read_hex_at "$path" "$local_start" 4)" != 504b0304; then
        valid=0
        break
      fi
      cursor=$((cursor + 46 + filename_length + extra_length + entry_comment_length))
      if test "$cursor" -gt "$central_end"; then
        valid=0
        break
      fi
    done
    if test "$valid" -ne 1; then
      continue
    fi
    if test "$cursor" -lt "$central_end"; then
      signature=$(read_hex_at "$path" "$cursor" 4)
      if test "$signature" != 504b0505 || test $((cursor + 6)) -gt "$central_end"; then
        continue
      fi
      digital_signature_length=$(read_little_endian_uint "$path" $((cursor + 4)) 2) \
        || continue
      cursor=$((cursor + 6 + digital_signature_length))
    fi
    if test "$cursor" -eq "$central_end"; then
      return 0
    fi
  done < <(
    tail -c "$tail_size" "$path" \
      | grep -aob $'PK\005\006' \
      | cut -d: -f1 \
      || true
  )
  return 1
}

reject_unsupported_blob_container() {
  local blob=$1
  local blob_record=$2
  local prefix_hex archive_kind tar_magic
  prefix_hex=$(od -An -v -tx1 -N 43 "$blob_record" | tr -d ' \n')
  case "$prefix_hex" in
    "$GIT_LFS_POINTER_HEADER_HEX"*)
      echo "public mirror blob $blob is an unsupported Git LFS pointer" >&2
      exit 1
      ;;
  esac

  archive_kind=
  if zip_container_present "$blob_record"; then
    archive_kind=zip
  fi
  case "$prefix_hex" in
    1f8b*) archive_kind=gzip ;;
    425a68*) archive_kind=bzip2 ;;
    fd377a585a00*) archive_kind=xz ;;
    28b52ffd* | 5[0-9a-f]2a4d18*) archive_kind=zstd ;;
    377abcaf271c*) archive_kind=7z ;;
    526172211a0700* | 526172211a070100*) archive_kind=rar ;;
    213c617263683e0a* | 213c7468696e3e0a*) archive_kind='ar' ;;
    303730373031* | 303730373032* | 303730373037*) archive_kind=cpio ;;
  esac
  if test -z "$archive_kind" && test "$(wc -c < "$blob_record")" -ge 262; then
    tar_magic=$(od -An -v -tx1 -j 257 -N 5 "$blob_record" | tr -d ' \n')
    if test "$tar_magic" = 7573746172; then
      archive_kind=tar
    fi
  fi
  if test -n "$archive_kind"; then
    echo "public mirror blob $blob is an unsupported archive/container blob ($archive_kind)" >&2
    exit 1
  fi
}

repository=
revision=
source_host=
source_path=
while test "$#" -gt 0; do
  case "$1" in
    --repository)
      repository=${2:?--repository requires a value}
      shift 2
      ;;
    --revision)
      revision=${2:?--revision requires a value}
      shift 2
      ;;
    --source-host)
      source_host=${2:?--source-host requires a value}
      shift 2
      ;;
    --source-path)
      source_path=${2:?--source-path requires a value}
      shift 2
      ;;
    *)
      echo "unknown public mirror candidate verifier argument: $1" >&2
      exit 2
      ;;
  esac
done
test -d "$repository/.git"
test -n "$revision"
test -n "$source_host"
test -n "$source_path"
revision=$(git -C "$repository" rev-parse --verify "$revision^{commit}")

scan_root=$(mktemp -d)
trap 'rm -rf "$scan_root"' EXIT
empty_ignore_path="$scan_root/empty-gitleaks-ignore"
: > "$empty_ignore_path"
history_root="$scan_root/history"
metadata_root="$history_root/commit-metadata"
pathname_root="$history_root/pathnames"
blob_root="$history_root/blobs"
control_root="$scan_root/control"
blob_ids_path="$control_root/blob-ids"
blob_metadata_path="$control_root/blob-metadata"
mkdir -p "$metadata_root" "$pathname_root" "$blob_root" "$control_root"
: > "$blob_ids_path"

commit_count=0
path_count=0
while IFS= read -r commit; do
  test -n "$commit"
  commit_count=$((commit_count + 1))
  metadata_record="$metadata_root/$commit"
  git -C "$repository" cat-file commit "$commit" > "$metadata_record"
  metadata_size=$(wc -c < "$metadata_record" | tr -d ' ')
  if ! [[ "$metadata_size" =~ ^[0-9]+$ ]] || test "$metadata_size" -gt "$MAX_PUBLIC_MIRROR_BLOB_BYTES"; then
    echo "public mirror commit metadata exceeds scan record limit in $commit" >&2
    exit 1
  fi
  while IFS= read -r -d '' entry; do
    metadata=${entry%%$'\t'*}
    path=${entry#*$'\t'}
    test "$metadata" != "$entry"
    path_count=$((path_count + 1))
    pathname_record=$(printf '%012d' "$path_count")
    printf '%s' "$path" > "$pathname_root/$pathname_record"
    if test "${#path}" -gt "$MAX_PUBLIC_MIRROR_BLOB_BYTES"; then
      echo "public mirror pathname exceeds scan record limit in $commit" >&2
      exit 1
    fi
    case "$path" in
      .gitlab* | .github/workflows/mirror.yml)
        echo "public mirror candidate retained private path $path in $commit" >&2
        exit 1
        ;;
    esac
    IFS=' ' read -r mode object_type object_oid extra <<< "$metadata"
    test -n "$mode"
    test -n "$object_oid"
    test -z "${extra:-}"
    if test "$object_type" = blob; then
      printf '%s\n' "$object_oid" >> "$blob_ids_path"
    fi
  done < <(git -C "$repository" ls-tree -r -z "$commit")
done < <(git -C "$repository" rev-list --reverse --topo-order "$revision")
test "$commit_count" -gt 0
test "$path_count" -gt 0

sort -u "$blob_ids_path" -o "$blob_ids_path"
blob_count=$(wc -l < "$blob_ids_path" | tr -d ' ')
test "$blob_count" -gt 0
git -C "$repository" cat-file \
  --batch-check='%(objectname) %(objecttype) %(objectsize)' \
  < "$blob_ids_path" > "$blob_metadata_path"

materialized_count=0
while IFS=' ' read -r blob object_type object_size extra; do
  if ! [[ "$blob" =~ ^[0-9a-f]{40}$ ]] \
    || test "$object_type" != blob \
    || ! [[ "$object_size" =~ ^[0-9]+$ ]] \
    || test -n "${extra:-}"; then
    echo "public mirror blob metadata is malformed" >&2
    exit 1
  fi
  if test "$object_size" -gt "$MAX_PUBLIC_MIRROR_BLOB_BYTES"; then
    echo "public mirror blob $blob exceeds public mirror blob limit" >&2
    exit 1
  fi
  materialized_count=$((materialized_count + 1))
  blob_record="$blob_root/$blob"
  git -C "$repository" cat-file blob "$blob" > "$blob_record"
  materialized_size=$(wc -c < "$blob_record" | tr -d ' ')
  test "$materialized_size" = "$object_size"
  reject_unsupported_blob_container "$blob" "$blob_record"
done < "$blob_metadata_path"
test "$materialized_count" -eq "$blob_count"

for marker in \
  "$source_host" \
  "$source_path" \
  TELIC_SOURCE_ \
  TELIC_PUBLIC_PUSH_TOKEN; do
  if grep -aFrq -- "$marker" "$history_root"; then
    echo "public mirror history retained private-source material" >&2
    exit 1
  fi
done

canary_root="$scan_root/canaries"
mkdir -p "$canary_root/clean"
printf 'public source\n' > "$canary_root/clean/value"
if ! env -u GITLEAKS_CONFIG -u GITLEAKS_CONFIG_TOML \
  gitleaks detect --no-git --no-banner --redact --ignore-gitleaks-allow \
  --gitleaks-ignore-path "$empty_ignore_path" \
  --source "$canary_root/clean" \
  >/dev/null 2>&1; then
  echo "public mirror secret scanner rejected its clean canary" >&2
  exit 1
fi

for kind in github-classic github-fine-grained npm aws private-key; do
  canary="$canary_root/$kind"
  mkdir -p "$canary"
  case "$kind" in
    github-classic)
      printf 'token = %s%s\n' \
        'ghp_' 'bh6fI750Foa5MZSA3OHXcG1GdSK5LYQqxVr5' > "$canary/value"
      ;;
    github-fine-grained)
      printf 'token = %s%s\n' \
        'github_pat_' \
        'uSax3LOeIK929218cEA22nlUbhteujnd2WatOjxgPLp1rx6lby1oCsLd51lmEZInTkO4NRGSUPjPK3KUO5' > "$canary/value"
      ;;
    npm)
      printf 'token = %s%s\n' \
        'npm_' 'bh6fI750Foa5MZSA3OHXcG1GdSK5LYQqxVr5' > "$canary/value"
      ;;
    aws)
      printf 'aws_access_key_id = %s%s\n' \
        'AKIA' 'Z3NDE8M5R4T7Q2W6' > "$canary/value"
      ;;
    private-key)
      printf '%s%s\n%s\n%s%s\n' \
        '-----BEGIN ' 'PRIVATE KEY-----' \
        'MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7W2Y8mN4pR6tK9vD3F1xL5qH7sJ2cV8bN0zG4aE6uP9wT3yR5iO1kM7dS2fA8hC6jL0nQ4xB9vK3pZ5rU7mY1gD8sF2wE6aN0cJ4iL9tP3xR5vB7kQ1' \
        '-----END ' 'PRIVATE KEY-----' > "$canary/value"
      ;;
  esac
  set +e
  env -u GITLEAKS_CONFIG -u GITLEAKS_CONFIG_TOML \
    gitleaks detect --no-git --no-banner --redact --ignore-gitleaks-allow \
    --gitleaks-ignore-path "$empty_ignore_path" \
    --source "$canary" \
    >/dev/null 2>&1
  canary_status=$?
  set -e
  if test "$canary_status" -ne 1; then
    echo "public mirror secret scanner did not reject the $kind canary" >&2
    exit 1
  fi
done

env -u GITLEAKS_CONFIG -u GITLEAKS_CONFIG_TOML \
  gitleaks detect --no-git --no-banner --redact --ignore-gitleaks-allow \
  --gitleaks-ignore-path "$empty_ignore_path" \
  --max-target-megabytes "$GITLEAKS_MAX_TARGET_MEGABYTES" \
  --source "$history_root" \
  >/dev/null

coverage_preimage=$(mktemp)
{
  printf 'telic.public-mirror-secret-scan/1\0%s\0%s\0' \
    "$commit_count" "$blob_count"
  cat "$blob_ids_path"
} > "$coverage_preimage"
coverage_digest=$(sha256sum "$coverage_preimage" | awk '{print $1}')
echo "verified $commit_count commits and $blob_count unique blobs (sha256:$coverage_digest)"
