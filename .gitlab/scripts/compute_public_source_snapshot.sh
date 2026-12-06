#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
export PATH=/usr/bin:/bin:/sbin

readonly GIT_BINARY=/usr/bin/git
readonly ENV_BINARY=/usr/bin/env

repository=
revision=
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
    *)
      echo "unknown public source snapshot argument: $1" >&2
      exit 2
      ;;
  esac
done
case "$repository" in
  /*) ;;
  *)
    echo "public source snapshot repository must be absolute" >&2
    exit 2
    ;;
esac
if ! [[ "$revision" =~ ^[0-9a-f]{40}$ ]]; then
  echo "public source snapshot revision must be an exact SHA-1 commit" >&2
  exit 2
fi

snapshot_root=$(mktemp -d)
trap 'rm -rf "$snapshot_root"' EXIT
git_home="$snapshot_root/home"
mkdir -p "$git_home"

snapshot_git() {
  "$ENV_BINARY" -i \
    HOME="$git_home" \
    PATH=/usr/bin:/bin:/sbin \
    LC_ALL=C \
    GIT_CONFIG_NOSYSTEM=1 \
    GIT_CONFIG_SYSTEM=/dev/null \
    GIT_CONFIG_GLOBAL=/dev/null \
    GIT_NO_REPLACE_OBJECTS=1 \
    GIT_TERMINAL_PROMPT=0 \
    "$GIT_BINARY" "$@"
}

if test "$(snapshot_git -C "$repository" rev-parse --show-object-format)" != sha1 \
  || test "$(snapshot_git -C "$repository" rev-parse --verify "$revision^{commit}")" != "$revision"; then
  echo "public source snapshot revision is not an exact SHA-1 commit" >&2
  exit 1
fi

write_uint64_be() {
  local value=$1
  local shift byte octal
  for shift in 56 48 40 32 24 16 8 0; do
    byte=$(((value >> shift) & 255))
    printf -v octal '%03o' "$byte"
    printf '%b' "\\$octal"
  done
}

append_field() {
  local value=$1
  write_uint64_be "${#value}"
  printf '%s' "$value"
}

public_source_path() {
  local root_component=${1%%/*}
  case "$root_component" in
    .gitlab*) return 1 ;;
  esac
  case "$1" in
    .github/workflows/mirror.yml | versioning/version-domains.json)
      return 1
      ;;
  esac
  return 0
}

entries_path="$snapshot_root/entries"
preimage_path="$snapshot_root/preimage"
: > "$entries_path"
entry_count=0
while IFS= read -r -d '' entry; do
  metadata=${entry%%$'\t'*}
  path=${entry#*$'\t'}
  if test "$metadata" = "$entry"; then
    echo "public source snapshot contains malformed tree metadata" >&2
    exit 1
  fi
  public_source_path "$path" || continue
  IFS=' ' read -r mode object_type object_oid extra <<< "$metadata"
  if ! [[ "$object_oid" =~ ^[0-9a-f]{40}$ ]] \
    || test "$object_type" != blob \
    || test -n "${extra:-}"; then
    echo "public source snapshot contains an unsupported Git object at $path" >&2
    exit 1
  fi
  case "$mode" in
    100644 | 100755 | 120000) ;;
    *)
      echo "public source snapshot contains unsupported mode $mode at $path" >&2
      exit 1
      ;;
  esac
  printf '%s\0%s\0%s\0%s\0' \
    "$path" "$mode" "$object_type" "$object_oid" >> "$entries_path"
  entry_count=$((entry_count + 1))
done < <(snapshot_git -C "$repository" ls-tree -r -z --full-tree "$revision")

read_count=0
{
  append_field telic.public-source-snapshot/1
  write_uint64_be "$entry_count"
  while IFS= read -r -d '' path \
      && IFS= read -r -d '' mode \
      && IFS= read -r -d '' object_type \
      && IFS= read -r -d '' object_oid; do
    object_size=$(snapshot_git -C "$repository" cat-file -s "$object_oid")
    if ! [[ "$object_size" =~ ^[0-9]+$ ]]; then
      echo "public source snapshot blob stream is malformed" >&2
      exit 1
    fi
    append_field "$path"
    append_field "$mode"
    append_field "$object_type"
    write_uint64_be "$object_size"
    snapshot_git -C "$repository" cat-file blob "$object_oid"
    read_count=$((read_count + 1))
  done < "$entries_path"
  if test "$read_count" -ne "$entry_count"; then
    echo "public source snapshot entry stream is incomplete" >&2
    exit 1
  fi
} > "$preimage_path"

digest=$(sha256sum "$preimage_path" | awk '{print $1}')
if ! [[ "$digest" =~ ^[0-9a-f]{64}$ ]]; then
  echo "public source snapshot digest is malformed" >&2
  exit 1
fi
printf 'sha256:%s\n' "$digest"
