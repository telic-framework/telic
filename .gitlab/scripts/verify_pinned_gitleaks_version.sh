#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C

readonly PINNED_GITLEAKS_VERSION=8.24.3
readonly PINNED_GITLEAKS_OCI_VERSION=v8.24.3

require_oci_image=0
if test "${1:-}" = --oci-image; then
  require_oci_image=1
  shift
fi
if test "$#" -ne 1; then
  echo "usage: verify_pinned_gitleaks_version.sh [--oci-image] /absolute/path/to/gitleaks" >&2
  exit 2
fi

gitleaks_binary=$1
case "$gitleaks_binary" in
  /*) ;;
  *)
    echo "Gitleaks binary path must be absolute" >&2
    exit 2
    ;;
esac
test -x "$gitleaks_binary"

version_output=$(mktemp)
trap 'rm -f "$version_output"' EXIT
"$gitleaks_binary" version > "$version_output"
if printf '%s\n' "$PINNED_GITLEAKS_OCI_VERSION" | cmp -s - "$version_output"; then
  :
elif printf '%s\n' "$PINNED_GITLEAKS_VERSION" | cmp -s - "$version_output"; then
  if test "$require_oci_image" = 1; then
    echo "pinned Gitleaks OCI image did not report $PINNED_GITLEAKS_OCI_VERSION" >&2
    exit 1
  fi
else
  echo "Gitleaks reported an unsupported version" >&2
  exit 1
fi

printf '%s\n' "$PINNED_GITLEAKS_VERSION"
