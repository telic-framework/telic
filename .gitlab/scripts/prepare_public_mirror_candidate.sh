#!/usr/bin/env bash
set -euo pipefail

test -z "${TELIC_PUBLIC_PUSH_TOKEN:-}"
test -n "${CI_PROJECT_DIR:-}"
test -n "${CI_COMMIT_SHA:-}"
test -n "${CI_SERVER_HOST:-}"
test -n "${CI_PROJECT_PATH:-}"
test "$CI_COMMIT_SHA" = "$(git -C "$CI_PROJECT_DIR" rev-parse HEAD)"

candidate_root="$CI_PROJECT_DIR/.cache/public-mirror"
bundle_path="$candidate_root/candidate.bundle"
manifest_path="$candidate_root/candidate.manifest"
snapshot_helper="$CI_PROJECT_DIR/.gitlab/scripts/compute_public_source_snapshot.sh"
rewrite_root=$(mktemp -d)
trap 'rm -rf "$rewrite_root"' EXIT
mkdir -p "$candidate_root"
test -x "$snapshot_helper"

private_source_sha=$(git -C "$CI_PROJECT_DIR" \
  rev-parse --verify "$CI_COMMIT_SHA^{commit}")
test "$private_source_sha" = "$CI_COMMIT_SHA"
source_snapshot=$(/bin/bash "$snapshot_helper" \
  --repository "$CI_PROJECT_DIR" --revision "$private_source_sha")
if ! [[ "$source_snapshot" =~ ^sha256:[0-9a-f]{64}$ ]]; then
  echo "public mirror source snapshot digest is malformed" >&2
  exit 1
fi

public_tip=$(python3 "$CI_PROJECT_DIR/.gitlab/scripts/rewrite_public_history.py" \
  --source "$CI_PROJECT_DIR" \
  --output "$rewrite_root/repository" \
  --revision "$CI_COMMIT_SHA" \
  --source-host "$CI_SERVER_HOST" \
  --source-path "$CI_PROJECT_PATH")
if ! [[ "$public_tip" =~ ^[0-9a-f]{40}$ ]]; then
  echo "rewritten public tip is malformed" >&2
  exit 1
fi
test "$public_tip" = "$(git -C "$rewrite_root/repository" rev-parse refs/heads/main)"

public_snapshot=$(/bin/bash "$snapshot_helper" \
  --repository "$rewrite_root/repository" --revision "$public_tip")
test "$public_snapshot" = "$source_snapshot"

git -C "$rewrite_root/repository" bundle create "$bundle_path" refs/heads/main
git -C "$rewrite_root/repository" bundle verify "$bundle_path"
bundle_sha256=$(sha256sum "$bundle_path" | awk '{print $1}')
if ! [[ "$bundle_sha256" =~ ^[0-9a-f]{64}$ ]]; then
  echo "public mirror bundle digest is malformed" >&2
  exit 1
fi

printf '%s\n' \
  'telic.public-mirror-candidate/1' \
  "private_source_sha=$private_source_sha" \
  "public_source_sha=$public_tip" \
  "public_source_snapshot_digest=$source_snapshot" \
  "bundle_sha256=$bundle_sha256" \
  > "$manifest_path"

echo "prepared public mirror candidate $public_tip"
