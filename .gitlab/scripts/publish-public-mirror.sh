#!/usr/bin/env bash
set -euo pipefail
export PATH=/usr/bin:/bin:/sbin
export LC_ALL=C

readonly GIT_BINARY=/usr/bin/git
readonly ENV_BINARY=/usr/bin/env
readonly PRODUCTION_BASH_BINARY=/bin/bash
readonly PRODUCTION_PYTHON_BINARY=/usr/local/bin/python3
readonly PRODUCTION_TIMEOUT_BINARY=/usr/bin/timeout

timeout_binary=$PRODUCTION_TIMEOUT_BINARY
bash_binary=$PRODUCTION_BASH_BINARY
python_binary=$PRODUCTION_PYTHON_BINARY
if test "${TELIC_PUBLIC_MIRROR_TEST_MODE:-0}" = 1; then
  bash_binary=${TELIC_PUBLIC_TEST_BASH_BINARY:?TELIC_PUBLIC_TEST_BASH_BINARY is required in test mode}
  python_binary=${TELIC_PUBLIC_TEST_PYTHON_BINARY:?TELIC_PUBLIC_TEST_PYTHON_BINARY is required in test mode}
  timeout_binary=${TELIC_PUBLIC_TEST_TIMEOUT_BINARY:?TELIC_PUBLIC_TEST_TIMEOUT_BINARY is required in test mode}
  case "$bash_binary:$python_binary:$timeout_binary" in
    /*:/*:/*) ;;
    *)
      echo "mirror test tool paths must be absolute" >&2
      exit 2
      ;;
  esac
fi
test -x "$GIT_BINARY"
test -x "$ENV_BINARY"
test -x "$bash_binary"
test -x "$python_binary"
test -x "$timeout_binary"

reject_hostile_git_environment() {
  while IFS= read -r name; do
    case "$name" in
      GIT_CHECKOUT | GIT_CLEAN_FLAGS | GIT_CLONE_PATH | GIT_DEPTH | \
        GIT_FETCH_EXTRA_FLAGS | GIT_STRATEGY | GIT_SUBMODULE_DEPTH | \
        GIT_SUBMODULE_FORCE_HTTPS | GIT_SUBMODULE_PATHS | \
        GIT_SUBMODULE_STRATEGY | GIT_SUBMODULE_UPDATE_FLAGS)
        ;;
      GIT_* | HTTP_PROXY | HTTPS_PROXY | ALL_PROXY | NO_PROXY | \
        http_proxy | https_proxy | all_proxy | no_proxy | SSH_* | \
        SSL_CERT_FILE | SSL_CERT_DIR | CURL_CA_BUNDLE | \
        REQUESTS_CA_BUNDLE | GCM_*)
        echo "public mirror rejects inherited Git/network variable $name" >&2
        exit 1
        ;;
    esac
  done < <(compgen -e)
}

reject_hostile_git_environment
test -n "${CI_PROJECT_DIR:-}"
test -n "${CI_COMMIT_SHA:-}"
test "${CI_COMMIT_BRANCH:-}" = "${CI_DEFAULT_BRANCH:-main}"
test -n "${TELIC_PUBLIC_PUSH_TOKEN:-}"
test -n "${CI_SERVER_HOST:-}"
test -n "${CI_PROJECT_PATH:-}"

runtime_root=$(mktemp -d)
trap 'rm -rf "$runtime_root"' EXIT
git_home="$runtime_root/home"
mkdir -p "$git_home"

authority_git() {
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

authority_git_timed() {
  "$timeout_binary" 30 "$ENV_BINARY" -i \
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

authority_git_https_read() {
  url=$1
  shift
  "$timeout_binary" 30 "$ENV_BINARY" -i \
    HOME="$git_home" \
    PATH=/usr/bin:/bin:/sbin \
    LC_ALL=C \
    GIT_CONFIG_NOSYSTEM=1 \
    GIT_CONFIG_SYSTEM=/dev/null \
    GIT_CONFIG_GLOBAL=/dev/null \
    GIT_NO_REPLACE_OBJECTS=1 \
    GIT_TERMINAL_PROMPT=0 \
    GIT_CONFIG_COUNT=1 \
    GIT_CONFIG_KEY_0="http.$url.followRedirects" \
    GIT_CONFIG_VALUE_0=false \
    "$GIT_BINARY" "$@"
}

authority_git_https_read_authenticated() {
  url=$1
  header=$2
  shift 2
  "$timeout_binary" 30 "$ENV_BINARY" -i \
    HOME="$git_home" \
    PATH=/usr/bin:/bin:/sbin \
    LC_ALL=C \
    GIT_CONFIG_NOSYSTEM=1 \
    GIT_CONFIG_SYSTEM=/dev/null \
    GIT_CONFIG_GLOBAL=/dev/null \
    GIT_NO_REPLACE_OBJECTS=1 \
    GIT_TERMINAL_PROMPT=0 \
    GIT_CONFIG_COUNT=2 \
    GIT_CONFIG_KEY_0="http.$url.extraHeader" \
    GIT_CONFIG_VALUE_0="$header" \
    GIT_CONFIG_KEY_1="http.$url.followRedirects" \
    GIT_CONFIG_VALUE_1=false \
    "$GIT_BINARY" "$@"
}

authority_git_https_push_authenticated() {
  url=$1
  header=$2
  shift 2
  "$ENV_BINARY" -i \
    HOME="$git_home" \
    PATH=/usr/bin:/bin:/sbin \
    LC_ALL=C \
    GIT_CONFIG_NOSYSTEM=1 \
    GIT_CONFIG_SYSTEM=/dev/null \
    GIT_CONFIG_GLOBAL=/dev/null \
    GIT_NO_REPLACE_OBJECTS=1 \
    GIT_TERMINAL_PROMPT=0 \
    GIT_CONFIG_COUNT=3 \
    GIT_CONFIG_KEY_0="http.$url.extraHeader" \
    GIT_CONFIG_VALUE_0="$header" \
    GIT_CONFIG_KEY_1="http.$url.followRedirects" \
    GIT_CONFIG_VALUE_1=false \
    GIT_CONFIG_KEY_2=core.hooksPath \
    GIT_CONFIG_VALUE_2=/dev/null \
    "$GIT_BINARY" "$@"
}

authority_git_local_push() {
  "$ENV_BINARY" -i \
    HOME="$git_home" \
    PATH=/usr/bin:/bin:/sbin \
    LC_ALL=C \
    GIT_CONFIG_NOSYSTEM=1 \
    GIT_CONFIG_SYSTEM=/dev/null \
    GIT_CONFIG_GLOBAL=/dev/null \
    GIT_NO_REPLACE_OBJECTS=1 \
    GIT_TERMINAL_PROMPT=0 \
    GIT_CONFIG_COUNT=1 \
    GIT_CONFIG_KEY_0=core.hooksPath \
    GIT_CONFIG_VALUE_0=/dev/null \
    "$GIT_BINARY" "$@"
}

expected_private_origin_url="https://$CI_SERVER_HOST/$CI_PROJECT_PATH.git"

assert_safe_local_config() {
  repository=$1
  git_dir=$(authority_git -C "$repository" rev-parse --absolute-git-dir)
  common_dir=$(authority_git -C "$repository" rev-parse --path-format=absolute --git-common-dir)
  for config_path in "$common_dir/config" "$git_dir/config.worktree"; do
    test -f "$config_path" || continue
    config_dump="$runtime_root/local-config"
    authority_git config --file "$config_path" --no-includes --null --list \
      > "$config_dump"
    while IFS= read -r -d '' record; do
      key=${record%%$'\n'*}
      value=${record#*$'\n'}
      test "$key" != "$record"
      case "$key" in
        remote.origin.url)
          case "$value" in
            "$expected_private_origin_url" | \
              https://gitlab-ci-token:*@"$CI_SERVER_HOST/$CI_PROJECT_PATH.git")
              ;;
            *)
              echo "public mirror rejects unexpected local origin URL" >&2
              exit 1
              ;;
          esac
          ;;
        include.* | includeif.* | url.* | http.* | credential.* | filter.* | \
          alias.* | ssh.* | submodule.*.url | remote.*.proxy | \
          remote.*.proxyauthmethod | remote.*.uploadpack | \
          remote.*.receivepack | core.askpass | core.gitproxy | \
          core.sshcommand | core.hookspath | core.fsmonitor | core.editor | \
          core.pager | core.worktree | diff.*.command | merge.*.driver | \
          difftool.*.cmd | mergetool.*.cmd)
          echo "public mirror rejects dangerous local Git config $key" >&2
          exit 1
          ;;
      esac
    done < "$config_dump"
  done
}

source_checkout="$CI_PROJECT_DIR"
if test "${TELIC_PUBLIC_MIRROR_TEST_MODE:-0}" = 1; then
  test "${CI_COMMIT_BRANCH:-}" = __telic_mirror_test__
  test "${CI_DEFAULT_BRANCH:-}" = __telic_mirror_test__
  public_repository=${TELIC_PUBLIC_TEST_REPOSITORY:?TELIC_PUBLIC_TEST_REPOSITORY is required in test mode}
  private_repository=${TELIC_PRIVATE_TEST_REPOSITORY:?TELIC_PRIVATE_TEST_REPOSITORY is required in test mode}
  source_checkout=${TELIC_PRIVATE_TEST_WORKTREE:-$CI_PROJECT_DIR}
  for local_path in "$public_repository" "$private_repository" "$source_checkout"; do
    case "$local_path" in
      /* | file://*) ;;
      *)
        echo "mirror test repositories and worktree must be local" >&2
        exit 2
        ;;
    esac
  done
  private_authorization=
else
  test "${TELIC_PUBLIC_MIRROR_TEST_MODE:-0}" = 0
  test "${CI_ENVIRONMENT_NAME:-}" = public-mirror
  test "${CI_SERVER_PROTOCOL:-https}" = https
  test -n "${CI_JOB_TOKEN:-}"
  test "${TELIC_PUBLIC_TEST_PUSH_RESPONSE_LOSS:-0}" = 0
  test -z "${TELIC_PUBLIC_TEST_NOOP_RACE_TIP:-}"
  public_repository=https://github.com/telic-framework/telic.git
  private_repository="$expected_private_origin_url"
  private_authorization="Authorization: Basic $(printf 'gitlab-ci-token:%s' "$CI_JOB_TOKEN" | base64 | tr -d '\n')"
fi

assert_safe_local_config "$source_checkout"
private_source_sha=$(authority_git -C "$source_checkout" \
  rev-parse --verify "$CI_COMMIT_SHA^{commit}")
if ! [[ "$private_source_sha" =~ ^[0-9a-f]{40}$ ]] \
  || test "$private_source_sha" != "$CI_COMMIT_SHA" \
  || test "$private_source_sha" != "$(authority_git -C "$source_checkout" rev-parse HEAD)"; then
  echo "public mirror private source is not the frozen exact CI tip" >&2
  exit 1
fi

candidate_root="$CI_PROJECT_DIR/.cache/public-mirror"
bundle_path="$candidate_root/candidate.bundle"
manifest_path="$candidate_root/candidate.manifest"
snapshot_helper="$CI_PROJECT_DIR/.gitlab/scripts/compute_public_source_snapshot.sh"
history_rewriter="$CI_PROJECT_DIR/.gitlab/scripts/rewrite_public_history.py"
test -f "$bundle_path"
test -f "$manifest_path"
test -x "$snapshot_helper"
test -f "$history_rewriter"

mapfile -t manifest < "$manifest_path"
test "${#manifest[@]}" -eq 5
test "${manifest[0]}" = telic.public-mirror-candidate/1
manifest_private_source_sha=${manifest[1]#private_source_sha=}
manifest_source_tip=${manifest[2]#public_source_sha=}
manifest_source_snapshot=${manifest[3]#public_source_snapshot_digest=}
bundle_sha256=${manifest[4]#bundle_sha256=}
test "${manifest[1]}" = "private_source_sha=$manifest_private_source_sha"
test "${manifest[2]}" = "public_source_sha=$manifest_source_tip"
test "${manifest[3]}" = "public_source_snapshot_digest=$manifest_source_snapshot"
test "${manifest[4]}" = "bundle_sha256=$bundle_sha256"
[[ "$manifest_private_source_sha" =~ ^[0-9a-f]{40}$ ]]
[[ "$manifest_source_tip" =~ ^[0-9a-f]{40}$ ]]
[[ "$manifest_source_snapshot" =~ ^sha256:[0-9a-f]{64}$ ]]
[[ "$bundle_sha256" =~ ^[0-9a-f]{64}$ ]]
test "$manifest_private_source_sha" = "$private_source_sha"
printf '%s  %s\n' "$bundle_sha256" "$bundle_path" | sha256sum -c -

candidate_checkout="$runtime_root/candidate"
authority_git clone --quiet --no-local --no-checkout "$bundle_path" "$candidate_checkout"
authority_git -C "$candidate_checkout" update-ref \
  refs/heads/main refs/remotes/origin/main
authority_git -C "$candidate_checkout" symbolic-ref HEAD refs/heads/main
authority_git -C "$candidate_checkout" remote remove origin
assert_safe_local_config "$candidate_checkout"
source_tip=$(authority_git -C "$candidate_checkout" \
  rev-parse --verify 'refs/heads/main^{commit}')
if ! [[ "$source_tip" =~ ^[0-9a-f]{40}$ ]] \
  || test "$manifest_source_tip" != "$source_tip"; then
  echo "public mirror candidate bundle tip does not match its manifest" >&2
  exit 1
fi
expected_checkout="$runtime_root/expected"
expected_source_tip=$("$ENV_BINARY" -i \
  HOME="$git_home" \
  PATH=/usr/local/bin:/usr/bin:/bin:/sbin \
  LC_ALL=C \
  GIT_CONFIG_NOSYSTEM=1 \
  GIT_CONFIG_SYSTEM=/dev/null \
  GIT_CONFIG_GLOBAL=/dev/null \
  GIT_NO_REPLACE_OBJECTS=1 \
  GIT_TERMINAL_PROMPT=0 \
  "$python_binary" "$history_rewriter" \
  --source "$source_checkout" \
  --output "$expected_checkout" \
  --revision "$private_source_sha" \
  --source-host "$CI_SERVER_HOST" \
  --source-path "$CI_PROJECT_PATH")
if ! [[ "$expected_source_tip" =~ ^[0-9a-f]{40}$ ]] \
  || test "$source_tip" != "$expected_source_tip"; then
  echo "public mirror candidate full history does not match the trusted rewrite" >&2
  exit 1
fi
private_source_snapshot=$("$bash_binary" "$snapshot_helper" \
  --repository "$source_checkout" --revision "$private_source_sha")
candidate_source_snapshot=$("$bash_binary" "$snapshot_helper" \
  --repository "$candidate_checkout" --revision "$source_tip")
if test "$manifest_source_snapshot" != "$private_source_snapshot"; then
  echo "public mirror manifest snapshot does not match the frozen private exact tip" >&2
  exit 1
fi
if test "$candidate_source_snapshot" != "$private_source_snapshot"; then
  echo "public mirror bundle snapshot does not match the frozen private exact tip" >&2
  exit 1
fi
source_snapshot=$candidate_source_snapshot

receipt_tag_name="telic-mirror/$source_tip"
receipt_ref="refs/tags/$receipt_tag_name"
private_committer_epoch=$(authority_git -C "$source_checkout" \
  show -s --format=%ct "$private_source_sha")
[[ "$private_committer_epoch" =~ ^[0-9]+$ ]]
receipt_message=$(printf \
  '{"private_source_sha":"%s","public_source_sha":"%s","public_source_snapshot_digest":"%s","receipt_version":"telic.public-mirror-receipt/1"}' \
  "$private_source_sha" "$source_tip" "$source_snapshot")
receipt_tag_object="$runtime_root/public-mirror-receipt.tag"
printf 'object %s\ntype commit\ntag %s\ntagger Telic Public Mirror <mirror@telic.dev> %s +0000\n\n%s\n' \
  "$source_tip" "$receipt_tag_name" "$private_committer_epoch" \
  "$receipt_message" > "$receipt_tag_object"
receipt_tag_sha=$(authority_git -C "$candidate_checkout" \
  hash-object -t tag -w "$receipt_tag_object")
[[ "$receipt_tag_sha" =~ ^[0-9a-f]{40}$ ]]
test "$(authority_git -C "$candidate_checkout" cat-file -t "$receipt_tag_sha")" = tag
test "$(authority_git -C "$candidate_checkout" rev-list -n 1 "$receipt_tag_sha")" = "$source_tip"
authority_git -C "$candidate_checkout" update-ref "$receipt_ref" "$receipt_tag_sha"

read_tip() {
  repository=$1
  ref=$2
  authorization=${3:-}
  readback_status=0
  case "$repository" in
    https://*)
      if test -n "$authorization"; then
        readback=$(authority_git_https_read_authenticated \
          "$repository" "$authorization" \
          -C "$git_home" ls-remote --refs "$repository" "$ref") \
          || readback_status=$?
      else
        readback=$(authority_git_https_read \
          "$repository" -C "$git_home" ls-remote --refs "$repository" "$ref") \
          || readback_status=$?
      fi
      ;;
    *)
      readback=$(authority_git_timed \
        -C "$git_home" ls-remote --refs "$repository" "$ref") \
        || readback_status=$?
      ;;
  esac
  if test "$readback_status" -ne 0; then
    echo "remote tip readback failed for $ref" >&2
    return 75
  fi
  mapfile -t lines <<< "$readback"
  if test -z "$readback"; then
    return 0
  fi
  if test "${#lines[@]}" -ne 1; then
    echo "remote tip readback returned multiple refs for $ref" >&2
    return 75
  fi
  read -r oid observed_ref extra <<< "${lines[0]}"
  if ! [[ "$oid" =~ ^[0-9a-f]{40}$ ]] || test "$observed_ref" != "$ref" || test -n "${extra:-}"; then
    echo "remote tip readback was malformed for $ref" >&2
    return 75
  fi
  printf '%s\n' "$oid"
}

read_all_refs() {
  repository=$1
  readback_status=0
  case "$repository" in
    https://*)
      readback=$(authority_git_https_read \
        "$repository" -C "$git_home" ls-remote --refs "$repository") \
        || readback_status=$?
      ;;
    *)
      readback=$(authority_git_timed \
        -C "$git_home" ls-remote --refs "$repository") \
        || readback_status=$?
      ;;
  esac
  if test "$readback_status" -ne 0; then
    echo "public repository ref inventory readback failed" >&2
    return 75
  fi
  test -n "$readback" || return 0
  while IFS= read -r line; do
    read -r oid observed_ref extra <<< "$line"
    if ! [[ "$oid" =~ ^[0-9a-f]{40}$ ]] \
      || ! [[ "$observed_ref" =~ ^refs/ ]] \
      || test -n "${extra:-}"; then
      echo "public repository ref inventory was malformed" >&2
      return 75
    fi
  done <<< "$readback"
  printf '%s\n' "$readback"
}

fetch_public_predecessor() {
  predecessor=$1
  predecessor_ref=refs/telic-public-predecessor/main
  fetch_status=0
  case "$public_repository" in
    https://*)
      authority_git_https_read "$public_repository" \
        -C "$candidate_checkout" fetch --no-tags --no-write-fetch-head \
        "$public_repository" "$predecessor:$predecessor_ref" \
        || fetch_status=$?
      ;;
    *)
      authority_git_timed -C "$candidate_checkout" \
        fetch --no-tags --no-write-fetch-head \
        "$public_repository" "$predecessor:$predecessor_ref" \
        || fetch_status=$?
      ;;
  esac
  if test "$fetch_status" -ne 0 \
    || test "$(authority_git -C "$candidate_checkout" rev-parse "$predecessor_ref")" \
      != "$predecessor"; then
    echo "current public main object fetch failed" >&2
    return 75
  fi
}

assert_current_private_tip() {
  current_private_tip=$(read_tip \
    "$private_repository" "refs/heads/$CI_DEFAULT_BRANCH" "$private_authorization")
  test -n "$current_private_tip"
  test "$current_private_tip" = "$private_source_sha"
}

write_receipt() {
  receipt_path="$candidate_root/receipt.json"
  printf '{\n  "mirror_receipt_ref": "%s",\n  "mirror_receipt_tag_sha": "%s",\n  "private_source_sha": "%s",\n  "public_source_sha": "%s",\n  "public_source_snapshot_digest": "%s",\n  "receipt_version": "telic.public-mirror-receipt/1"\n}\n' \
    "$receipt_ref" "$receipt_tag_sha" "$private_source_sha" "$source_tip" \
    "$source_snapshot" > "$receipt_path"
}

public_tip=$(read_tip "$public_repository" refs/heads/main)
public_receipt_tag_sha=$(read_tip "$public_repository" "$receipt_ref")
assert_current_private_tip
if test -n "$public_tip"; then
  fetch_public_predecessor "$public_tip" || exit $?
  if ! authority_git -C "$candidate_checkout" cat-file -e "$public_tip^{commit}" \
    || ! authority_git -C "$candidate_checkout" \
      merge-base --is-ancestor "$public_tip" "$source_tip"; then
    echo "public mirror candidate does not fast-forward the current public main" >&2
    exit 1
  fi
else
  public_refs=$(read_all_refs "$public_repository") || exit $?
  if test -n "$public_refs"; then
    echo "public main is absent but the public repository is not empty" >&2
    exit 1
  fi
fi
if test -n "$public_receipt_tag_sha" \
  && test "$public_receipt_tag_sha" != "$receipt_tag_sha"; then
  echo "public mirror receipt ref conflicts with the exact source mapping" >&2
  exit 1
fi
if test "$source_tip" = "$public_tip" \
  && test "$receipt_tag_sha" = "$public_receipt_tag_sha"; then
  if test "${TELIC_PUBLIC_TEST_NOOP_RACE_TIP:-}" != ""; then
    test "${TELIC_PUBLIC_MIRROR_TEST_MODE:-0}" = 1
    [[ "$TELIC_PUBLIC_TEST_NOOP_RACE_TIP" =~ ^[0-9a-f]{40}$ ]]
    authority_git --git-dir="$public_repository" update-ref \
      refs/heads/main "$TELIC_PUBLIC_TEST_NOOP_RACE_TIP"
  fi
  confirmed_public_tip=$(read_tip "$public_repository" refs/heads/main)
  confirmed_receipt_tag_sha=$(read_tip "$public_repository" "$receipt_ref")
  if test "$confirmed_public_tip" != "$source_tip"; then
    echo "public mirror tip moved during no-op closure" >&2
    exit 1
  fi
  if test "$confirmed_receipt_tag_sha" != "$receipt_tag_sha"; then
    echo "public mirror receipt moved during no-op closure" >&2
    exit 1
  fi
  write_receipt
  echo "public mirror and authenticated receipt already match rewritten source $source_tip"
  exit 0
fi
if test -n "$public_receipt_tag_sha"; then
  echo "public mirror receipt exists while public main names another source" >&2
  exit 1
fi

assert_current_private_tip
authorization="Authorization: Basic $(printf 'x-access-token:%s' "$TELIC_PUBLIC_PUSH_TOKEN" | base64 | tr -d '\n')"
push_status=0
case "$public_repository" in
  https://*)
    if test "$source_tip" = "$public_tip"; then
      authority_git_https_push_authenticated \
        "$public_repository" "$authorization" \
        -C "$candidate_checkout" \
        push --atomic --force-with-lease="$receipt_ref:" "$public_repository" \
        "$receipt_ref:$receipt_ref" || push_status=$?
    else
      authority_git_https_push_authenticated \
        "$public_repository" "$authorization" \
        -C "$candidate_checkout" \
        push --atomic \
        --force-with-lease="refs/heads/main:$public_tip" \
        --force-with-lease="$receipt_ref:" \
        "$public_repository" \
        refs/heads/main:refs/heads/main "$receipt_ref:$receipt_ref" \
        || push_status=$?
    fi
    ;;
  *)
    if test "$source_tip" = "$public_tip"; then
      authority_git_local_push -C "$candidate_checkout" \
        push --atomic --force-with-lease="$receipt_ref:" "$public_repository" \
        "$receipt_ref:$receipt_ref" || push_status=$?
    else
      authority_git_local_push -C "$candidate_checkout" \
        push --atomic \
        --force-with-lease="refs/heads/main:$public_tip" \
        --force-with-lease="$receipt_ref:" \
        "$public_repository" \
        refs/heads/main:refs/heads/main "$receipt_ref:$receipt_ref" \
        || push_status=$?
    fi
    ;;
esac
if test "${TELIC_PUBLIC_TEST_PUSH_RESPONSE_LOSS:-0}" = 1; then
  test "${TELIC_PUBLIC_MIRROR_TEST_MODE:-0}" = 1
  push_status=86
fi
readback_status=0
observed_tip=$(read_tip "$public_repository" refs/heads/main) || readback_status=$?
observed_receipt_tag_sha=$(read_tip "$public_repository" "$receipt_ref") \
  || readback_status=$?
if test "$readback_status" -ne 0; then
  echo "public mirror mutation outcome is ambiguous for source $source_tip, receipt $receipt_tag_sha, and predecessor $public_tip" >&2
  exit 75
fi
if test "$observed_tip" != "$source_tip"; then
  echo "public mirror did not converge to source $source_tip; observed ${observed_tip:-<missing>} (push status $push_status)" >&2
  exit 1
fi
if test "$observed_receipt_tag_sha" != "$receipt_tag_sha"; then
  echo "public mirror receipt did not converge to $receipt_tag_sha; observed ${observed_receipt_tag_sha:-<missing>} (push status $push_status)" >&2
  exit 1
fi
write_receipt
if test "$push_status" -eq 0; then
  echo "published and read back public mirror $source_tip with receipt $receipt_tag_sha"
else
  echo "public mirror push response failed, but exact readback confirmed $source_tip and receipt $receipt_tag_sha"
fi
