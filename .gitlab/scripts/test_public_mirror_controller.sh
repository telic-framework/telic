#!/usr/bin/env bash
set -euo pipefail

test -z "${TELIC_PUBLIC_PUSH_TOKEN:-}"
test -n "${CI_PROJECT_DIR:-}"
gitleaks_version_verifier="$CI_PROJECT_DIR/.gitlab/scripts/verify_pinned_gitleaks_version.sh"
test_component=${TELIC_PUBLIC_MIRROR_TEST_COMPONENT:-all}
case "$test_component" in
  all | controller | scanner) ;;
  *)
    echo "unknown public mirror test component: $test_component" >&2
    exit 2
    ;;
esac
if test "$test_component" != controller; then
  gitleaks_binary=$(command -v gitleaks)
  test "$("$gitleaks_version_verifier" "$gitleaks_binary")" = 8.24.3
fi

fixture_root=$(mktemp -d)
if test "$test_component" = scanner; then
  trap 'rm -rf "$fixture_root"' EXIT
fi

if test "$test_component" != scanner; then
test -n "${CI_COMMIT_SHA:-}"
candidate_artifact_root="$CI_PROJECT_DIR/.cache/public-mirror"
candidate_backup_root="$fixture_root/candidate-backup"
valid_candidate_root="$fixture_root/valid-candidate"
mkdir -p "$candidate_backup_root"
cp "$candidate_artifact_root/candidate.bundle" "$candidate_backup_root/candidate.bundle"
cp "$candidate_artifact_root/candidate.manifest" "$candidate_backup_root/candidate.manifest"
receipt_was_present=0
if test -f "$candidate_artifact_root/receipt.json"; then
  cp "$candidate_artifact_root/receipt.json" "$candidate_backup_root/receipt.json"
  receipt_was_present=1
fi

restore_candidate_artifacts() {
  cp "$valid_candidate_root/candidate.bundle" "$candidate_artifact_root/candidate.bundle"
  cp "$valid_candidate_root/candidate.manifest" "$candidate_artifact_root/candidate.manifest"
}

cleanup_controller_fixture() {
  cp "$candidate_backup_root/candidate.bundle" "$candidate_artifact_root/candidate.bundle"
  cp "$candidate_backup_root/candidate.manifest" "$candidate_artifact_root/candidate.manifest"
  rm -f "$candidate_artifact_root/receipt.json"
  if test "$receipt_was_present" = 1; then
    cp "$candidate_backup_root/receipt.json" "$candidate_artifact_root/receipt.json"
  fi
  rm -rf "$fixture_root"
}
trap cleanup_controller_fixture EXIT
private_remote="$fixture_root/private.git"
public_remote="$fixture_root/public.git"
git init --quiet --bare "$private_remote"
git init --quiet --bare "$public_remote"
test_timeout_binary=$(command -v timeout)
test_bash_binary=$(command -v bash)
test_python_binary=$(command -v python3)
snapshot_helper="$CI_PROJECT_DIR/.gitlab/scripts/compute_public_source_snapshot.sh"
history_rewriter="$CI_PROJECT_DIR/.gitlab/scripts/rewrite_public_history.py"

private_source="$fixture_root/private-source"
mkdir -p \
  "$private_source/.gitlab" \
  "$private_source/.gitlab-control" \
  "$private_source/versioning"
git init --quiet --initial-branch=main "$private_source"
git -C "$private_source" config user.name 'Telic Test'
git -C "$private_source" config user.email test@example.com
printf 'public source\n' > "$private_source/README.md"
printf 'private control\n' > "$private_source/.gitlab/private.yml"
printf 'private root control\n' > "$private_source/.gitlab-internal.yml"
printf 'private generalized control\n' \
  > "$private_source/.gitlab-control/private.yml"
printf '{}\n' > "$private_source/versioning/version-domains.json"
git -C "$private_source" add .
git -C "$private_source" commit --quiet -m 'Add mirror fixture source'
printf 'terminal authority\n' >> "$private_source/README.md"
git -C "$private_source" add README.md
git -C "$private_source" commit --quiet -m 'Advance mirror fixture source'
private_source_sha=$(git -C "$private_source" rev-parse HEAD)
git -C "$private_source" push --quiet "$private_remote" \
  "$private_source_sha:refs/heads/__telic_mirror_test__"

valid_candidate_repository="$fixture_root/valid-candidate-repository"
valid_candidate_tip=$("$test_python_binary" "$history_rewriter" \
  --source "$private_source" \
  --output "$valid_candidate_repository" \
  --revision "$private_source_sha" \
  --source-host "$CI_SERVER_HOST" \
  --source-path "$CI_PROJECT_PATH")
valid_source_snapshot=$("$test_bash_binary" "$snapshot_helper" \
  --repository "$private_source" --revision "$private_source_sha")
valid_candidate_snapshot=$("$test_bash_binary" "$snapshot_helper" \
  --repository "$valid_candidate_repository" --revision "$valid_candidate_tip")
test "$valid_candidate_snapshot" = "$valid_source_snapshot"
test -z "$(git -C "$valid_candidate_repository" ls-tree -r --name-only \
  "$valid_candidate_tip" | awk -F/ '$1 ~ /^\.gitlab/ { print }')"
mkdir -p "$valid_candidate_root"
git -C "$valid_candidate_repository" bundle create \
  "$valid_candidate_root/candidate.bundle" refs/heads/main
valid_bundle_sha256=$(sha256sum \
  "$valid_candidate_root/candidate.bundle" | awk '{print $1}')
printf '%s\n' \
  'telic.public-mirror-candidate/1' \
  "private_source_sha=$private_source_sha" \
  "public_source_sha=$valid_candidate_tip" \
  "public_source_snapshot_digest=$valid_source_snapshot" \
  "bundle_sha256=$valid_bundle_sha256" \
  > "$valid_candidate_root/candidate.manifest"
restore_candidate_artifacts

test_environment=(
  CI_COMMIT_BRANCH=__telic_mirror_test__
  CI_DEFAULT_BRANCH=__telic_mirror_test__
  CI_COMMIT_SHA="$private_source_sha"
  CI_PROJECT_DIR="$CI_PROJECT_DIR"
  CI_PROJECT_PATH="$CI_PROJECT_PATH"
  CI_SERVER_HOST="$CI_SERVER_HOST"
  TELIC_PRIVATE_TEST_REPOSITORY="$private_remote"
  TELIC_PRIVATE_TEST_WORKTREE="$private_source"
  TELIC_PUBLIC_MIRROR_TEST_MODE=1
  TELIC_PUBLIC_TEST_BASH_BINARY="$test_bash_binary"
  TELIC_PUBLIC_TEST_PYTHON_BINARY="$test_python_binary"
  TELIC_PUBLIC_TEST_TIMEOUT_BINARY="$test_timeout_binary"
  TELIC_PUBLIC_PUSH_TOKEN=fixture-token
  TELIC_PUBLIC_TEST_REPOSITORY="$public_remote"
)

receipt="$candidate_artifact_root/receipt.json"

new_candidate_tamper_repository() {
  local label=$1
  tamper_repository="$fixture_root/tamper-$label"
  git clone --quiet --no-checkout "$valid_candidate_root/candidate.bundle" \
    "$tamper_repository"
  git -C "$tamper_repository" checkout --quiet -B main refs/remotes/origin/main
  git -C "$tamper_repository" config user.name 'Telic Test'
  git -C "$tamper_repository" config user.email test@example.com
}

install_candidate_repository_artifact() {
  local repository=$1
  local label=$2
  local tip snapshot bundle bundle_digest
  tip=$(git -C "$repository" rev-parse refs/heads/main)
  snapshot=$("$test_bash_binary" "$snapshot_helper" \
    --repository "$repository" --revision "$tip")
  test "$snapshot" = "$valid_source_snapshot"
  bundle="$fixture_root/$label.bundle"
  git -C "$repository" bundle create "$bundle" refs/heads/main
  bundle_digest=$(sha256sum "$bundle" | awk '{print $1}')
  cp "$bundle" "$candidate_artifact_root/candidate.bundle"
  printf '%s\n' \
    'telic.public-mirror-candidate/1' \
    "private_source_sha=$private_source_sha" \
    "public_source_sha=$tip" \
    "public_source_snapshot_digest=$snapshot" \
    "bundle_sha256=$bundle_digest" \
    > "$candidate_artifact_root/candidate.manifest"
}

expect_full_history_rejected_before_remote_read() {
  local label=$1
  local output status
  rm -f "$receipt"
  set +e
  output=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
    "${test_environment[@]}" \
    TELIC_PRIVATE_TEST_REPOSITORY="$fixture_root/$label-private-remote-must-not-be-read" \
    TELIC_PUBLIC_TEST_REPOSITORY="$fixture_root/$label-public-remote-must-not-be-read" \
    "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh" 2>&1)
  status=$?
  set -e
  if test "$status" -ne 1 \
    || ! printf '%s\n' "$output" \
      | grep -Fq 'candidate full history does not match the trusted rewrite' \
    || test -e "$receipt" \
    || git --git-dir "$public_remote" show-ref --verify --quiet refs/heads/main; then
    echo "mirror controller accepted $label before remote-read authority" >&2
    exit 1
  fi
}

sed \
  's/^public_source_snapshot_digest=.*/public_source_snapshot_digest=sha256:0000000000000000000000000000000000000000000000000000000000000000/' \
  "$valid_candidate_root/candidate.manifest" \
  > "$candidate_artifact_root/candidate.manifest"
rm -f "$receipt"
set +e
manifest_snapshot_tamper=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
  "${test_environment[@]}" \
  "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh" 2>&1)
manifest_snapshot_tamper_status=$?
set -e
if test "$manifest_snapshot_tamper_status" -ne 1 \
  || ! printf '%s\n' "$manifest_snapshot_tamper" \
    | grep -Fq 'manifest snapshot does not match the frozen private exact tip' \
  || test -e "$receipt" \
  || git --git-dir "$public_remote" show-ref --verify --quiet refs/heads/main; then
  echo "mirror controller accepted manifest-snapshot-tamper" >&2
  exit 1
fi
restore_candidate_artifacts

new_candidate_tamper_repository excluded-registry-only-coherent-tamper
printf '{"tampered":true}\n' \
  > "$tamper_repository/versioning/version-domains.json"
git -C "$tamper_repository" add versioning/version-domains.json
git -C "$tamper_repository" commit --quiet \
  -m 'Tamper only the source-snapshot-excluded registry'
install_candidate_repository_artifact "$tamper_repository" \
  excluded-registry-only-coherent-tamper
expect_full_history_rejected_before_remote_read \
  excluded-registry-only-coherent-tamper
restore_candidate_artifacts

new_candidate_tamper_repository commit-message-coherent-tamper
git -C "$tamper_repository" commit --quiet --amend \
  -m 'Tamper public commit message only'
install_candidate_repository_artifact "$tamper_repository" \
  commit-message-coherent-tamper
expect_full_history_rejected_before_remote_read commit-message-coherent-tamper
restore_candidate_artifacts

new_candidate_tamper_repository commit-author-coherent-tamper
git -C "$tamper_repository" commit --quiet --amend --no-edit \
  --author 'Tampered Author <tampered-author@example.com>'
install_candidate_repository_artifact "$tamper_repository" \
  commit-author-coherent-tamper
expect_full_history_rejected_before_remote_read commit-author-coherent-tamper
restore_candidate_artifacts

new_candidate_tamper_repository commit-parent-history-coherent-tamper
git -C "$tamper_repository" commit --quiet --allow-empty \
  -m 'Tamper the retained parent graph'
install_candidate_repository_artifact "$tamper_repository" \
  commit-parent-history-coherent-tamper
expect_full_history_rejected_before_remote_read \
  commit-parent-history-coherent-tamper
restore_candidate_artifacts

artifact_repository="$fixture_root/artifact-code-repository"
git clone --quiet --no-checkout "$candidate_artifact_root/candidate.bundle" \
  "$artifact_repository"
git -C "$artifact_repository" checkout --quiet -B main refs/remotes/origin/main
git -C "$artifact_repository" config user.name 'Telic Test'
git -C "$artifact_repository" config user.email test@example.com
artifact_code_sentinel="$fixture_root/artifact-code-sentinel"
mkdir -p "$artifact_repository/scripts"
printf '%s\n' \
  '#!/usr/bin/env python3' \
  'from pathlib import Path' \
  "Path('$artifact_code_sentinel').write_text('executed', encoding='utf-8')" \
  "print('sha256:' + '0' * 64)" \
  > "$artifact_repository/scripts/version_domains.py"
chmod 755 "$artifact_repository/scripts/version_domains.py"
git -C "$artifact_repository" add scripts/version_domains.py
git -C "$artifact_repository" commit --quiet -m 'Add artifact-code sentinel'
artifact_source_tip=$(git -C "$artifact_repository" rev-parse HEAD)
artifact_source_snapshot=$(/bin/bash "$snapshot_helper" \
  --repository "$artifact_repository" --revision "$artifact_source_tip")
artifact_bundle="$fixture_root/artifact-code.bundle"
git -C "$artifact_repository" bundle create "$artifact_bundle" refs/heads/main
artifact_bundle_sha256=$(sha256sum "$artifact_bundle" | awk '{print $1}')
manifest_private_source_sha=$(sed -n \
  's/^private_source_sha=//p' "$valid_candidate_root/candidate.manifest")
cp "$artifact_bundle" "$candidate_artifact_root/candidate.bundle"
printf '%s\n' \
  'telic.public-mirror-candidate/1' \
  "private_source_sha=$manifest_private_source_sha" \
  "public_source_sha=$artifact_source_tip" \
  "public_source_snapshot_digest=$artifact_source_snapshot" \
  "bundle_sha256=$artifact_bundle_sha256" \
  > "$candidate_artifact_root/candidate.manifest"
rm -f "$receipt"
set +e
artifact_code_output=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
  "${test_environment[@]}" \
  "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh" 2>&1)
artifact_code_status=$?
set -e
if test "$artifact_code_status" -ne 1 \
  || ! printf '%s\n' "$artifact_code_output" \
    | grep -Fq 'candidate full history does not match the trusted rewrite' \
  || test -e "$artifact_code_sentinel" \
  || test -e "$receipt" \
  || git --git-dir "$public_remote" show-ref --verify --quiet refs/heads/main; then
  echo "mirror controller accepted artifact-code-sentinel" >&2
  exit 1
fi
git -C "$artifact_repository" push --quiet "$public_remote" \
  refs/heads/main:refs/heads/main
rm -f "$receipt"
set +e
artifact_noop_output=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
  "${test_environment[@]}" \
  "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh" 2>&1)
artifact_noop_status=$?
set -e
if test "$artifact_noop_status" -ne 1 \
  || ! printf '%s\n' "$artifact_noop_output" \
    | grep -Fq 'candidate full history does not match the trusted rewrite' \
  || test -e "$artifact_code_sentinel" \
  || test -e "$receipt" \
  || test "$(git --git-dir "$public_remote" rev-parse refs/heads/main)" \
    != "$artifact_source_tip"; then
  echo "mirror controller accepted artifact-code-noop-sentinel" >&2
  exit 1
fi
git --git-dir "$public_remote" update-ref -d refs/heads/main
restore_candidate_artifacts

non_fast_forward_repository="$fixture_root/non-fast-forward-public"
git init --quiet --initial-branch=main "$non_fast_forward_repository"
git -C "$non_fast_forward_repository" config user.name 'Telic Test'
git -C "$non_fast_forward_repository" config user.email test@example.com
printf 'unrelated public history\n' > "$non_fast_forward_repository/value"
git -C "$non_fast_forward_repository" add value
git -C "$non_fast_forward_repository" commit --quiet -m 'Create unrelated public history'
non_fast_forward_tip=$(git -C "$non_fast_forward_repository" rev-parse HEAD)
nonempty_ref=refs/tags/existing-public-history
git -C "$non_fast_forward_repository" tag existing-public-history
git -C "$non_fast_forward_repository" push --quiet "$public_remote" \
  "$nonempty_ref:$nonempty_ref"
rm -f "$receipt"
set +e
missing_main_output=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
  "${test_environment[@]}" \
  "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh" 2>&1)
missing_main_status=$?
set -e
if test "$missing_main_status" -ne 1 \
  || ! printf '%s\n' "$missing_main_output" \
    | grep -Fq 'public main is absent but the public repository is not empty' \
  || test -e "$receipt" \
  || git --git-dir "$public_remote" show-ref --verify --quiet refs/heads/main \
  || test "$(git --git-dir "$public_remote" rev-parse "$nonempty_ref")" \
    != "$non_fast_forward_tip"; then
  echo "mirror controller accepted a missing main in a nonempty repository" >&2
  exit 1
fi
git --git-dir "$public_remote" update-ref -d "$nonempty_ref"

git -C "$non_fast_forward_repository" push --quiet "$public_remote" \
  refs/heads/main:refs/heads/main
rm -f "$receipt"
set +e
non_fast_forward_output=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
  "${test_environment[@]}" \
  "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh" 2>&1)
non_fast_forward_status=$?
set -e
if test "$non_fast_forward_status" -ne 1 \
  || ! printf '%s\n' "$non_fast_forward_output" \
    | grep -Fq 'candidate does not fast-forward the current public main' \
  || test -e "$receipt" \
  || test "$(git --git-dir "$public_remote" rev-parse refs/heads/main)" \
    != "$non_fast_forward_tip"; then
  echo "mirror controller accepted a non-fast-forward public update" >&2
  exit 1
fi
git --git-dir "$public_remote" update-ref -d refs/heads/main

first=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
  "${test_environment[@]}" \
  "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh")
case "$first" in
  *"published and read back public mirror"*) ;;
  *)
    echo "mirror controller black-box did not publish" >&2
    exit 1
    ;;
esac
published_tip=$(git --git-dir "$public_remote" rev-parse refs/heads/main)
mirror_receipt_ref="refs/tags/telic-mirror/$published_tip"
mirror_receipt_tag_sha=$(git --git-dir "$public_remote" rev-parse "$mirror_receipt_ref")
test "$(git --git-dir "$public_remote" cat-file -t "$mirror_receipt_tag_sha")" = tag
test "$(git --git-dir "$public_remote" rev-list -n 1 "$mirror_receipt_tag_sha")" = "$published_tip"
grep -Fq "\"public_source_sha\": \"$published_tip\"" "$receipt"
grep -Fq "\"mirror_receipt_ref\": \"$mirror_receipt_ref\"" "$receipt"
grep -Fq "\"mirror_receipt_tag_sha\": \"$mirror_receipt_tag_sha\"" "$receipt"
mirror_receipt_message=$(git --git-dir "$public_remote" cat-file tag \
  "$mirror_receipt_tag_sha" | sed '1,/^$/d')
printf '%s\n' "$mirror_receipt_message" \
  | grep -Fq "\"private_source_sha\":\"$private_source_sha\""
printf '%s\n' "$mirror_receipt_message" \
  | grep -Fq "\"public_source_sha\":\"$published_tip\""
printf '%s\n' "$mirror_receipt_message" \
  | grep -Fq "\"public_source_snapshot_digest\":\"$valid_source_snapshot\""
printf '%s\n' "$mirror_receipt_message" \
  | grep -Fq '"receipt_version":"telic.public-mirror-receipt/1"'

second=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
  "${test_environment[@]}" \
  "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh")
case "$second" in
  *"public mirror and authenticated receipt already match"*) ;;
  *)
    echo "mirror controller black-box did not no-op" >&2
    exit 1
    ;;
esac

git --git-dir "$public_remote" update-ref -d refs/heads/main
git --git-dir "$public_remote" update-ref -d "$mirror_receipt_ref"
pre_receive_hook="$public_remote/hooks/pre-receive"
printf '%s\n' \
  '#!/bin/sh' \
  'while read -r old_oid new_oid ref_name; do' \
  "  test -n \"\$old_oid\" && test -n \"\$new_oid\"" \
  "  case \"\$ref_name\" in" \
  '    refs/tags/telic-mirror/*) exit 1 ;;' \
  '  esac' \
  'done' \
  'exit 0' \
  > "$pre_receive_hook"
chmod +x "$pre_receive_hook"
rm -f "$receipt"
set +e
atomic_rejection=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
  "${test_environment[@]}" \
  "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh" 2>&1)
atomic_rejection_status=$?
set -e
if test "$atomic_rejection_status" -ne 1 \
  || ! printf '%s\n' "$atomic_rejection" \
    | grep -Fq 'public mirror did not converge' \
  || git --git-dir "$public_remote" rev-parse --verify refs/heads/main >/dev/null 2>&1 \
  || git --git-dir "$public_remote" rev-parse --verify "$mirror_receipt_ref" >/dev/null 2>&1 \
  || test -e "$receipt"; then
  echo "mirror controller did not preserve atomic branch/receipt rejection" >&2
  exit 1
fi
rm -f "$pre_receive_hook"
recovered=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
  "${test_environment[@]}" \
  TELIC_PUBLIC_TEST_PUSH_RESPONSE_LOSS=1 \
  "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh")
case "$recovered" in
  *"push response failed, but exact readback confirmed"*) ;;
  *)
    echo "mirror controller black-box did not close lost response" >&2
    exit 1
    ;;
esac
test "$(git --git-dir "$public_remote" rev-parse refs/heads/main)" = "$published_tip"
test "$(git --git-dir "$public_remote" rev-parse "$mirror_receipt_ref")" = \
  "$mirror_receipt_tag_sha"

alternate_worktree="$fixture_root/alternate"
git clone --quiet "$public_remote" "$alternate_worktree"
git -C "$alternate_worktree" config user.name 'Telic Test'
git -C "$alternate_worktree" config user.email test@example.com
printf 'concurrent\n' > "$alternate_worktree/concurrent"
git -C "$alternate_worktree" add concurrent
git -C "$alternate_worktree" commit --quiet -m 'Concurrent public movement'
alternate_tip=$(git -C "$alternate_worktree" rev-parse HEAD)
git -C "$alternate_worktree" push --quiet "$public_remote" \
  "HEAD:refs/heads/__telic_concurrent_test__"
rm -f "$receipt"
set +e
noop_race=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
  "${test_environment[@]}" \
  TELIC_PUBLIC_TEST_NOOP_RACE_TIP="$alternate_tip" \
  "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh" 2>&1)
noop_race_status=$?
set -e
if test "$noop_race_status" -ne 1 \
  || ! printf '%s\n' "$noop_race" | grep -Fq 'tip moved during no-op closure' \
  || test -e "$receipt"; then
  echo "mirror controller no-op race did not fail before receipt" >&2
  exit 1
fi
test "$(git --git-dir "$public_remote" rev-parse refs/heads/main)" = "$alternate_tip"
git --git-dir "$public_remote" update-ref refs/heads/main "$published_tip"
git --git-dir "$public_remote" update-ref -d refs/heads/__telic_concurrent_test__

expect_controller_environment_rejected() {
  label=$1
  shift
  rm -f "$receipt"
  set +e
  hostile_output=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
    "${test_environment[@]}" "$@" \
    "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh" 2>&1)
  hostile_status=$?
  set -e
  if test "$hostile_status" -ne 1 \
    || ! printf '%s\n' "$hostile_output" | grep -Fq 'rejects inherited Git/network variable' \
    || test -e "$receipt"; then
    echo "mirror controller accepted hostile $label environment" >&2
    exit 1
  fi
}

hostile_remote="$fixture_root/hostile.git"
git clone --quiet --bare "$public_remote" "$hostile_remote"
git --git-dir "$public_remote" update-ref refs/heads/main "$alternate_tip"
expect_controller_environment_rejected instead-of \
  GIT_CONFIG_COUNT=1 \
  "GIT_CONFIG_KEY_0=url.file://$hostile_remote.insteadOf" \
  "GIT_CONFIG_VALUE_0=$public_remote"
test "$(git --git-dir "$public_remote" rev-parse refs/heads/main)" = "$alternate_tip"
test "$(git --git-dir "$hostile_remote" rev-parse refs/heads/main)" = "$published_tip"
git --git-dir "$public_remote" update-ref refs/heads/main "$published_tip"

printf 'hostile CA\n' > "$fixture_root/hostile-ca.pem"
expect_controller_environment_rejected ssl-ca \
  "GIT_SSL_CAINFO=$fixture_root/hostile-ca.pem"
expect_controller_environment_rejected proxy \
  HTTPS_PROXY=http://127.0.0.1:9
expect_controller_environment_rejected askpass \
  GIT_ASKPASS="$fixture_root/hostile-askpass"
expect_controller_environment_rejected ssh-command \
  GIT_SSH_COMMAND="$fixture_root/hostile-ssh"

hostile_worktree="$fixture_root/hostile-worktree"
git clone --quiet --no-hardlinks "$CI_PROJECT_DIR" "$hostile_worktree"
git -C "$hostile_worktree" config remote.origin.url \
  "https://$CI_SERVER_HOST/$CI_PROJECT_PATH.git"
git -C "$hostile_worktree" config \
  "url.file://$hostile_remote.insteadOf" "$public_remote"
rm -f "$receipt"
set +e
hostile_local=$(/usr/bin/env -i HOME="${HOME:-/tmp}" PATH="$PATH" LC_ALL=C \
  "${test_environment[@]}" \
  TELIC_PRIVATE_TEST_WORKTREE="$hostile_worktree" \
  "$CI_PROJECT_DIR/.gitlab/scripts/publish-public-mirror.sh" 2>&1)
hostile_local_status=$?
set -e
if test "$hostile_local_status" -ne 1 \
  || ! printf '%s\n' "$hostile_local" | grep -Fq 'rejects dangerous local Git config' \
  || test -e "$receipt"; then
  echo "mirror controller accepted hostile local Git config" >&2
  exit 1
fi

echo "public mirror controller black-box passed"
fi

if test "$test_component" != controller; then

leaky_repository="$fixture_root/leaky"
git init --quiet --initial-branch=main "$leaky_repository"
git -C "$leaky_repository" config user.name 'Telic Test'
git -C "$leaky_repository" config user.email test@example.com
printf 'token = %s%s\n' \
  'ghp_' 'bh6fI750Foa5MZSA3OHXcG1GdSK5LYQqxVr5' \
  > "$leaky_repository/old-secret"
git -C "$leaky_repository" add old-secret
git -C "$leaky_repository" commit --quiet -m 'Add historical value'
rm "$leaky_repository/old-secret"
git -C "$leaky_repository" add -u
git -C "$leaky_repository" commit --quiet -m 'Remove historical value'
set +e
"$CI_PROJECT_DIR/.gitlab/scripts/verify_public_mirror_candidate.sh" \
  --repository "$leaky_repository" \
  --revision refs/heads/main \
  --source-host private-fixture.invalid \
  --source-path private-fixture/telic \
  >/dev/null 2>&1
history_scan_status=$?
set -e
if test "$history_scan_status" -ne 1; then
  echo "mirror scanner did not reject a secret retained only in an old blob" >&2
  exit 1
fi

metadata_repository="$fixture_root/metadata-leak"
git init --quiet --initial-branch=main "$metadata_repository"
git -C "$metadata_repository" config user.name 'Telic Test'
git -C "$metadata_repository" config user.email test@example.com
printf 'public\n' > "$metadata_repository/value"
git -C "$metadata_repository" add value
metadata_message="Record $(printf '%s%s' \
  'npm_' 'bh6fI750Foa5MZSA3OHXcG1GdSK5LYQqxVr5')"
git -C "$metadata_repository" commit --quiet -m "$metadata_message"
set +e
"$CI_PROJECT_DIR/.gitlab/scripts/verify_public_mirror_candidate.sh" \
  --repository "$metadata_repository" \
  --revision refs/heads/main \
  --source-host private-fixture.invalid \
  --source-path private-fixture/telic \
  >/dev/null 2>&1
metadata_scan_status=$?
set -e
if test "$metadata_scan_status" -ne 1; then
  echo "mirror scanner did not reject secret-bearing commit metadata" >&2
  exit 1
fi

scan_fixture_index=0
new_scan_repository() {
  label=$1
  scan_fixture_index=$((scan_fixture_index + 1))
  scan_repository="$fixture_root/scan-${scan_fixture_index}-${label}"
  git init --quiet --initial-branch=main "$scan_repository"
  git -C "$scan_repository" config user.name 'Telic Test'
  git -C "$scan_repository" config user.email test@example.com
}

write_padding() {
  byte_count=$1
  if test "$byte_count" -gt 0; then
    head -c "$byte_count" /dev/zero | tr '\000' x
  fi
}

write_filler_lines() {
  line_count=$1
  awk -v count="$line_count" 'BEGIN { for (line = 0; line < count; line++) print "filler" }'
}

expect_scan_rejected() {
  label=$1
  expected_error=${2:-}
  scan_output="$fixture_root/$label.scan-output"
  set +e
  if test "${inject_ignore_environment:-0}" = 1; then
    GITLEAKS_CONFIG="$fixture_root/malicious-gitleaks.toml" \
    GITLEAKS_CONFIG_TOML='title = "disabled environment config"' \
      "$CI_PROJECT_DIR/.gitlab/scripts/verify_public_mirror_candidate.sh" \
      --repository "$scan_repository" \
      --revision refs/heads/main \
      --source-host private-fixture.invalid \
      --source-path private-fixture/telic \
      >"$scan_output" 2>&1
  else
    "$CI_PROJECT_DIR/.gitlab/scripts/verify_public_mirror_candidate.sh" \
      --repository "$scan_repository" \
      --revision refs/heads/main \
      --source-host private-fixture.invalid \
      --source-path private-fixture/telic \
      >"$scan_output" 2>&1
  fi
  scan_status=$?
  set -e
  if test "$scan_status" -ne 1; then
    echo "mirror scanner did not reject $label" >&2
    exit 1
  fi
  if test -n "$expected_error"; then
    grep -Fq "$expected_error" "$scan_output"
  fi
}

expect_scan_accepted() {
  label=$1
  scan_output="$fixture_root/$label.scan-output"
  if ! "$CI_PROJECT_DIR/.gitlab/scripts/verify_public_mirror_candidate.sh" \
    --repository "$scan_repository" \
    --revision refs/heads/main \
    --source-host private-fixture.invalid \
    --source-path private-fixture/telic \
    >"$scan_output" 2>&1; then
    echo "mirror scanner rejected clean $label" >&2
    cat "$scan_output" >&2
    exit 1
  fi
  grep -Eq '^verified [0-9]+ commits and [0-9]+ unique blobs \(sha256:[0-9a-f]{64}\)$' \
    "$scan_output"
}

write_gitleaks_version_probe() {
  probe_path=$1
  probe_version=$2
  printf '%s\n' \
    '#!/bin/sh' \
    "test \"\$#\" -eq 1" \
    "test \"\$1\" = version" \
    "printf '%s\\n' '$probe_version'" \
    > "$probe_path"
  chmod +x "$probe_path"
}

for accepted_version in 8.24.3 v8.24.3; do
  version_probe="$fixture_root/gitleaks-version-accepted-${accepted_version}"
  write_gitleaks_version_probe "$version_probe" "$accepted_version"
  test "$("$gitleaks_version_verifier" "$version_probe")" = 8.24.3
done
oci_version_probe="$fixture_root/gitleaks-version-oci"
write_gitleaks_version_probe "$oci_version_probe" v8.24.3
test "$("$gitleaks_version_verifier" --oci-image "$oci_version_probe")" = 8.24.3
release_version_probe="$fixture_root/gitleaks-version-release"
write_gitleaks_version_probe "$release_version_probe" 8.24.3
set +e
"$gitleaks_version_verifier" --oci-image "$release_version_probe" >/dev/null 2>&1
release_as_oci_status=$?
set -e
test "$release_as_oci_status" -eq 1
rejected_version_index=0
for rejected_version in \
  v8.24.30 \
  8.24.4 \
  'gitleaks version 8.24.3' \
  $'v8.24.3\nextra-output'; do
  rejected_version_index=$((rejected_version_index + 1))
  version_probe="$fixture_root/gitleaks-version-rejected-${rejected_version_index}"
  write_gitleaks_version_probe "$version_probe" "$rejected_version"
  set +e
  "$gitleaks_version_verifier" "$version_probe" >/dev/null 2>&1
  rejected_version_status=$?
  set -e
  test "$rejected_version_status" -eq 1
done

canary_piece_a=bh6fI750
canary_piece_b=Foa5MZSA
canary_piece_c=3OHXcG1G
canary_piece_d=dSK5LYQq
canary_piece_e=xVr5
secret_suffix=$canary_piece_a$canary_piece_b$canary_piece_c$canary_piece_d$canary_piece_e
for specification in \
  front:0:128 \
  boundary:65536:128 \
  cross-boundary:65534:128 \
  end:128:0 \
  large:$((3 * 1024 * 1024)):$((3 * 1024 * 1024)); do
  IFS=: read -r label prefix_bytes suffix_bytes <<< "$specification"
  new_scan_repository "$label"
  {
    write_padding "$prefix_bytes"
    printf '%s%s' 'ghp_' "$secret_suffix"
    write_padding "$suffix_bytes"
  } > "$scan_repository/value"
  git -C "$scan_repository" add value
  git -C "$scan_repository" commit --quiet -m "Add $label secret position"
  expect_scan_rejected "$label"
done

for specification in \
  line-front:1 \
  line-62189:62189 \
  line-62190:62190 \
  line-end:1000000; do
  IFS=: read -r label target_line <<< "$specification"
  new_scan_repository "$label"
  write_filler_lines "$((target_line - 1))" > "$scan_repository/value"
  printf '%s%s\n' 'ghp_' "$secret_suffix" >> "$scan_repository/value"
  git -C "$scan_repository" add value
  git -C "$scan_repository" commit --quiet -m "Add $label high-line secret"
  expect_scan_rejected "$label"
done

new_scan_repository allow-annotation
printf 'token = %s%s # gitleaks:allow\n' \
  'ghp_' "$secret_suffix" > "$scan_repository/value"
git -C "$scan_repository" add value
git -C "$scan_repository" commit --quiet -m 'Add allow-annotated secret'
expect_scan_rejected allow-annotation

new_scan_repository repository-ignore-state
printf 'title = "disabled repository config"\n' \
  > "$scan_repository/.gitleaks.toml"
printf '*\n' > "$scan_repository/.gitleaksignore"
printf 'token = %s%s\n' 'ghp_' "$secret_suffix" > "$scan_repository/value"
git -C "$scan_repository" add .
git -C "$scan_repository" commit --quiet -m 'Add ignored secret'
printf 'title = "disabled path config"\n' \
  > "$fixture_root/malicious-gitleaks.toml"
inject_ignore_environment=1 expect_scan_rejected repository-ignore-state

max_blob_bytes=$((8 * 1024 * 1024))
secret_bytes=40
new_scan_repository max-blob
{
  write_padding "$((max_blob_bytes - secret_bytes))"
  printf '%s%s' 'ghp_' "$secret_suffix"
} > "$scan_repository/value"
git -C "$scan_repository" add value
git -C "$scan_repository" commit --quiet -m 'Add exact-limit secret'
expect_scan_rejected max-blob

new_scan_repository oversized-blob
write_padding "$((max_blob_bytes + 1))" > "$scan_repository/value"
git -C "$scan_repository" add value
git -C "$scan_repository" commit --quiet -m 'Add over-limit blob'
expect_scan_rejected oversized-blob 'exceeds public mirror blob limit'

new_scan_repository prefixed-deflated-zip
printf '#!/bin/sh\nexit 0\n' > "$scan_repository/value"
printf '\x50\x4b\x03\x04\x14\x00\x00\x00\x08\x00\x00\x00\x21\x50\x29\xa9\xc1\xf5\x33\x00\x00\x00\x31\x00\x00\x00\x0a\x00\x00\x00\x73\x65\x63\x72\x65\x74\x2e\x74\x78\x74\x2b\xc9\xcf\x4e\xcd\x53\xb0\x55\x48\xcf\x28\x88\x4f\xca\x30\x4b\xf3\x34\x37\x35\x70\xcb\x4f\x34\xf5\x8d\x0a\x76\x34\xf6\xf7\x88\x48\x76\x37\x74\x4f\x09\xf6\x36\xf5\x89\x0c\x2c\xac\x08\x2b\x32\xe5\x02\x00\x50\x4b\x01\x02\x14\x03\x14\x00\x00\x00\x08\x00\x00\x00\x21\x50\x29\xa9\xc1\xf5\x33\x00\x00\x00\x31\x00\x00\x00\x0a\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x80\x81\x00\x00\x00\x00\x73\x65\x63\x72\x65\x74\x2e\x74\x78\x74\x50\x4b\x05\x06\x00\x00\x00\x00\x01\x00\x01\x00\x38\x00\x00\x00\x5b\x00\x00\x00\x00\x00' \
  >> "$scan_repository/value"
git -C "$scan_repository" add value
git -C "$scan_repository" commit --quiet -m 'Add prefixed deflated ZIP blob'
expect_scan_rejected prefixed-deflated-zip 'unsupported archive/container blob (zip)'

new_scan_repository split-zip-final-volume
# This is the exact 1,148-byte final volume emitted by Info-ZIP 3.0 for a
# stored 65 KiB payload under `zip -X -0 -s 64k`. The preceding .z01 volume
# owns the local header; this volume retains 1,069 payload bytes, its central
# directory, and the multi-disk EOCD.
{
  head -c 1069 /dev/zero | tr '\000' a
  printf '\x50\x4b\x01\x02\x1e\x03\x0a\x00\x00\x00\x00\x00\x00\x00\x21\x50\xec\x18\xae\xb0\x00\x04\x01\x00\x00\x04\x01\x00\x0b\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xa4\x81\x04\x00\x00\x00\x70\x61\x79\x6c\x6f\x61\x64\x2e\x74\x78\x74\x50\x4b\x05\x06\x01\x00\x01\x00\x01\x00\x01\x00\x39\x00\x00\x00\x2d\x04\x00\x00\x00\x00'
} > "$scan_repository/value"
git -C "$scan_repository" add value
git -C "$scan_repository" commit --quiet -m 'Add real split ZIP final volume'
expect_scan_rejected split-zip-final-volume \
  'unsupported archive/container blob (zip)'

new_scan_repository ordinary-pk-bytes
printf 'ordinary data contains PK\x03\x04 and PK\x05\x06 byte sequences without ZIP structure\n' \
  > "$scan_repository/value"
git -C "$scan_repository" add value
git -C "$scan_repository" commit --quiet -m 'Add ordinary PK byte sequences'
expect_scan_accepted ordinary-pk-bytes

new_scan_repository tar-archive
{
  write_padding 257
  printf 'ustar\000archive payload\n'
} > "$scan_repository/value"
git -C "$scan_repository" add value
git -C "$scan_repository" commit --quiet -m 'Add tar container blob'
expect_scan_rejected tar-archive 'unsupported archive/container blob (tar)'

new_scan_repository git-lfs-pointer
printf '%s\n%s\n%s\n' \
  'version https://git-lfs.github.com/spec/v1' \
  'oid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' \
  'size 7' > "$scan_repository/value"
git -C "$scan_repository" add value
git -C "$scan_repository" commit --quiet -m 'Add Git LFS pointer'
expect_scan_rejected git-lfs-pointer 'unsupported Git LFS pointer'

new_scan_repository historical-pat-path
pat_path="retired-ghp_$secret_suffix"
printf 'public\n' > "$scan_repository/$pat_path"
git -C "$scan_repository" add "$pat_path"
git -C "$scan_repository" commit --quiet -m 'Add historical PAT-shaped path'
rm "$scan_repository/$pat_path"
git -C "$scan_repository" add -u
git -C "$scan_repository" commit --quiet -m 'Delete historical PAT-shaped path'
expect_scan_rejected historical-pat-path

new_scan_repository historical-private-host-path
private_host_path=private-fixture.invalid
printf 'public\n' > "$scan_repository/$private_host_path"
git -C "$scan_repository" add "$private_host_path"
git -C "$scan_repository" commit --quiet -m 'Add historical private-host path'
rm "$scan_repository/$private_host_path"
git -C "$scan_repository" add -u
git -C "$scan_repository" commit --quiet -m 'Delete historical private-host path'
expect_scan_rejected historical-private-host-path 'retained private-source material'

new_scan_repository root-gitlab-prefix
printf 'private\n' > "$scan_repository/.gitlab-internal.yml"
git -C "$scan_repository" add .gitlab-internal.yml
git -C "$scan_repository" commit --quiet -m 'Add root private-control path'
expect_scan_rejected root-gitlab-prefix 'retained private path'

echo "public mirror scanner black-box passed"
fi
