#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
export PATH=/usr/bin:/bin:/sbin

readonly GIT_BINARY=/usr/bin/git
readonly ENV_BINARY=/usr/bin/env
readonly PRODUCTION_GITLEAKS_BINARY=/usr/bin/gitleaks

gitleaks_binary=$PRODUCTION_GITLEAKS_BINARY
gitleaks_version_options=(--oci-image)
if test "${TELIC_PUBLIC_MIRROR_SCAN_TEST_MODE:-0}" = 1; then
  gitleaks_binary=${TELIC_PUBLIC_TEST_GITLEAKS_BINARY:?TELIC_PUBLIC_TEST_GITLEAKS_BINARY is required in test mode}
  gitleaks_version_options=()
  case "$gitleaks_binary" in
    /*) ;;
    *)
      echo "mirror scanner test tool path must be absolute" >&2
      exit 2
      ;;
  esac
fi

test -z "${TELIC_PUBLIC_PUSH_TOKEN:-}"
test -n "${CI_PROJECT_DIR:-}"
test -n "${CI_COMMIT_SHA:-}"
test -n "${CI_SERVER_HOST:-}"
test -n "${CI_PROJECT_PATH:-}"
readonly GITLEAKS_VERSION_VERIFIER="$CI_PROJECT_DIR/.gitlab/scripts/verify_pinned_gitleaks_version.sh"
test -x "$GITLEAKS_VERSION_VERIFIER"
test "$("$GITLEAKS_VERSION_VERIFIER" \
  "${gitleaks_version_options[@]}" "$gitleaks_binary")" = 8.24.3

scan_root=$(mktemp -d)
trap 'rm -rf "$scan_root"' EXIT
git_home="$scan_root/home"
mkdir -p "$git_home"

scan_git() {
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

test "$CI_COMMIT_SHA" = "$(scan_git -C "$CI_PROJECT_DIR" rev-parse HEAD)"

candidate_root="$CI_PROJECT_DIR/.cache/public-mirror"
bundle_path="$candidate_root/candidate.bundle"
manifest_path="$candidate_root/candidate.manifest"
snapshot_helper="$CI_PROJECT_DIR/.gitlab/scripts/compute_public_source_snapshot.sh"
candidate_verifier="$CI_PROJECT_DIR/.gitlab/scripts/verify_public_mirror_candidate.sh"
test -f "$bundle_path"
test -f "$manifest_path"
test -x "$snapshot_helper"
test -x "$candidate_verifier"

mapfile -t manifest < "$manifest_path"
test "${#manifest[@]}" -eq 5
test "${manifest[0]}" = telic.public-mirror-candidate/1
private_source_sha=${manifest[1]#private_source_sha=}
public_source_sha=${manifest[2]#public_source_sha=}
source_snapshot=${manifest[3]#public_source_snapshot_digest=}
bundle_sha256=${manifest[4]#bundle_sha256=}
test "${manifest[1]}" = "private_source_sha=$private_source_sha"
test "${manifest[2]}" = "public_source_sha=$public_source_sha"
test "${manifest[3]}" = "public_source_snapshot_digest=$source_snapshot"
test "${manifest[4]}" = "bundle_sha256=$bundle_sha256"
test "$private_source_sha" = "$CI_COMMIT_SHA"
[[ "$public_source_sha" =~ ^[0-9a-f]{40}$ ]]
[[ "$source_snapshot" =~ ^sha256:[0-9a-f]{64}$ ]]
[[ "$bundle_sha256" =~ ^[0-9a-f]{64}$ ]]
printf '%s  %s\n' "$bundle_sha256" "$bundle_path" | sha256sum -c -

mapfile -t bundle_heads < <(scan_git bundle list-heads "$bundle_path")
test "${#bundle_heads[@]}" -eq 1
read -r bundle_tip bundle_ref extra <<< "${bundle_heads[0]}"
test "$bundle_tip" = "$public_source_sha"
test "$bundle_ref" = refs/heads/main
test -z "${extra:-}"

candidate_repository="$scan_root/candidate"
scan_git clone --quiet --no-local --no-checkout \
  "$bundle_path" "$candidate_repository"
scan_git -C "$candidate_repository" update-ref \
  refs/heads/main refs/remotes/origin/main
scan_git -C "$candidate_repository" symbolic-ref HEAD refs/heads/main
scan_git -C "$candidate_repository" remote remove origin
test "$(scan_git -C "$candidate_repository" \
  rev-parse --verify 'refs/heads/main^{commit}')" = "$public_source_sha"

private_snapshot=$(/bin/bash "$snapshot_helper" \
  --repository "$CI_PROJECT_DIR" --revision "$CI_COMMIT_SHA")
candidate_snapshot=$(/bin/bash "$snapshot_helper" \
  --repository "$candidate_repository" --revision "$public_source_sha")
test "$source_snapshot" = "$private_snapshot"
test "$candidate_snapshot" = "$private_snapshot"

"$ENV_BINARY" -i \
  HOME="$git_home" \
  PATH="${gitleaks_binary%/*}:/usr/bin:/bin:/sbin" \
  LC_ALL=C \
  GIT_CONFIG_NOSYSTEM=1 \
  GIT_CONFIG_SYSTEM=/dev/null \
  GIT_CONFIG_GLOBAL=/dev/null \
  GIT_NO_REPLACE_OBJECTS=1 \
  GIT_TERMINAL_PROMPT=0 \
  /bin/bash "$candidate_verifier" \
  --repository "$candidate_repository" \
  --revision "$public_source_sha" \
  --source-host "$CI_SERVER_HOST" \
  --source-path "$CI_PROJECT_PATH"

echo "scanned exact public mirror candidate $public_source_sha"
