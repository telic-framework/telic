#!/bin/sh
set -eu

if [ "$#" -ne 1 ]; then
  echo "usage: $0 rust|typescript|python|go" >&2
  exit 2
fi

LANGUAGE=$1
ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

case ${TELIC_SDK_PREBUILT:-0} in
  0)
    cargo build --locked --profile conformance -p telic-cli -p telic-test-adapter
    TELIC_BIN="$ROOT/target/conformance/telic"
    TELIC_TEST_PLUGIN="$ROOT/target/conformance/telic-test-adapter"
    ;;
  1)
    : "${TELIC_BIN:?TELIC_BIN is required when TELIC_SDK_PREBUILT=1}"
    : "${TELIC_TEST_PLUGIN:?TELIC_TEST_PLUGIN is required when TELIC_SDK_PREBUILT=1}"
    ;;
  *)
    echo "TELIC_SDK_PREBUILT must be 0 or 1" >&2
    exit 2
    ;;
esac
test -x "$TELIC_BIN"
test -x "$TELIC_TEST_PLUGIN"
TELIC_WAIT_ACTIVATION_FIXTURE="$ROOT/tests/fixtures/wait-activation.json"
TELIC_DURABLE_CONTROL_FIXTURE="$ROOT/tests/fixtures/durable-control.json"
TELIC_DURABLE_CANCEL_FIXTURE="$ROOT/tests/fixtures/durable-cancel-control.json"
TELIC_DURABLE_TERMINAL_FIXTURE="$ROOT/tests/fixtures/durable-terminal-responses.json"
TELIC_APPLIED_EFFECT_SUMMARY_FIXTURE="$ROOT/tests/fixtures/applied-effect-summary.json"
TELIC_VIRTUAL_OCCURRENCE_FIXTURE="$ROOT/tests/fixtures/virtual-work-occurrence.json"
TELIC_VIRTUAL_CONTROL_FIXTURE="$ROOT/tests/fixtures/virtual-work-control.json"
TELIC_VIRTUAL_MIGRATION_FIXTURE="$ROOT/tests/fixtures/virtual-region-migration-control.json"
TELIC_VIRTUAL_COMPACTION_FIXTURE="$ROOT/tests/fixtures/virtual-compaction-control.json"
TELIC_VIRTUAL_REHYDRATION_FIXTURE="$ROOT/tests/fixtures/virtual-rehydration-control.json"
TELIC_VIRTUAL_CLAIM_FIXTURE="$ROOT/tests/fixtures/virtual-claim-control.json"
TELIC_VIRTUAL_LEASE_RENEWAL_FIXTURE="$ROOT/tests/fixtures/virtual-lease-renewal-control.json"
TELIC_VIRTUAL_RECOVERY_FIXTURE="$ROOT/tests/fixtures/virtual-recovery-control.json"
TELIC_VIRTUAL_RUN_WEIGHT_FIXTURE="$ROOT/tests/fixtures/virtual-run-weight-control.json"
TELIC_EVOLUTION_CONTROL_FIXTURE="$ROOT/tests/fixtures/evolution-control.json"
TELIC_EVOLUTION_RESTART_FIXTURE="$ROOT/tests/fixtures/evolution-restart-control.json"
TELIC_LIVE_EVOLUTION_CONTROL_FIXTURE="$ROOT/tests/fixtures/live-evolution-control.json"
TELIC_ENGINE_FAILURE_FIXTURE="$ROOT/tests/fixtures/engine-failures.json"
TELIC_MALICIOUS_ENGINE="$ROOT/tests/fixtures/malicious-engine"
TELIC_MALICIOUS_EFFECT_ENGINE="$ROOT/tests/fixtures/malicious-effect-engine"
TELIC_UNSUPPORTED_ENGINE="$ROOT/tests/fixtures/unsupported-engine-protocol"
TELIC_SLOW_ENGINE="$ROOT/tests/fixtures/slow-engine"
TELIC_RUST_SDK_CONFORMANCE_REQUIRED=1
for fixture in \
  "$TELIC_WAIT_ACTIVATION_FIXTURE" \
  "$TELIC_DURABLE_CONTROL_FIXTURE" \
  "$TELIC_DURABLE_CANCEL_FIXTURE" \
  "$TELIC_DURABLE_TERMINAL_FIXTURE" \
  "$TELIC_APPLIED_EFFECT_SUMMARY_FIXTURE" \
  "$TELIC_VIRTUAL_OCCURRENCE_FIXTURE" \
  "$TELIC_VIRTUAL_CONTROL_FIXTURE" \
  "$TELIC_VIRTUAL_MIGRATION_FIXTURE" \
  "$TELIC_VIRTUAL_COMPACTION_FIXTURE" \
  "$TELIC_VIRTUAL_REHYDRATION_FIXTURE" \
  "$TELIC_VIRTUAL_CLAIM_FIXTURE" \
  "$TELIC_VIRTUAL_LEASE_RENEWAL_FIXTURE" \
  "$TELIC_VIRTUAL_RECOVERY_FIXTURE" \
  "$TELIC_VIRTUAL_RUN_WEIGHT_FIXTURE" \
  "$TELIC_EVOLUTION_CONTROL_FIXTURE" \
  "$TELIC_EVOLUTION_RESTART_FIXTURE" \
  "$TELIC_LIVE_EVOLUTION_CONTROL_FIXTURE" \
  "$TELIC_ENGINE_FAILURE_FIXTURE"
do
  test -r "$fixture"
done
for executable_fixture in \
  "$TELIC_MALICIOUS_ENGINE" \
  "$TELIC_MALICIOUS_EFFECT_ENGINE" \
  "$TELIC_UNSUPPORTED_ENGINE" \
  "$TELIC_SLOW_ENGINE"
do
  test -x "$executable_fixture"
done
TELIC_EXPECTED_PLAN_ID=$("$TELIC_BIN" seal --input "$ROOT/tests/fixtures/cross-language-plan.json" | sed -n 's/.*"plan_id"[[:space:]]*:[[:space:]]*"\(sha256:[0-9a-f]\{64\}\)".*/\1/p')
TELIC_EXPECTED_RESOURCE_ID=$("$TELIC_BIN" resource seal --input "$ROOT/tests/fixtures/resource-candidate.json" | sed -n 's/.*"resource_id"[[:space:]]*:[[:space:]]*"\(sha256:[0-9a-f]\{64\}\)".*/\1/p')
test -n "$TELIC_EXPECTED_PLAN_ID"
test -n "$TELIC_EXPECTED_RESOURCE_ID"
export TELIC_BIN TELIC_TEST_PLUGIN TELIC_WAIT_ACTIVATION_FIXTURE
export TELIC_DURABLE_CONTROL_FIXTURE TELIC_DURABLE_CANCEL_FIXTURE
export TELIC_DURABLE_TERMINAL_FIXTURE
export TELIC_APPLIED_EFFECT_SUMMARY_FIXTURE
export TELIC_VIRTUAL_OCCURRENCE_FIXTURE TELIC_VIRTUAL_CONTROL_FIXTURE
export TELIC_VIRTUAL_MIGRATION_FIXTURE TELIC_EXPECTED_PLAN_ID
export TELIC_VIRTUAL_COMPACTION_FIXTURE TELIC_VIRTUAL_REHYDRATION_FIXTURE
export TELIC_VIRTUAL_CLAIM_FIXTURE TELIC_VIRTUAL_LEASE_RENEWAL_FIXTURE
export TELIC_VIRTUAL_RECOVERY_FIXTURE
export TELIC_VIRTUAL_RUN_WEIGHT_FIXTURE
export TELIC_EVOLUTION_CONTROL_FIXTURE
export TELIC_EVOLUTION_RESTART_FIXTURE
export TELIC_LIVE_EVOLUTION_CONTROL_FIXTURE
export TELIC_ENGINE_FAILURE_FIXTURE
export TELIC_MALICIOUS_ENGINE TELIC_MALICIOUS_EFFECT_ENGINE TELIC_SLOW_ENGINE
export TELIC_UNSUPPORTED_ENGINE TELIC_RUST_SDK_CONFORMANCE_REQUIRED
export TELIC_EXPECTED_RESOURCE_ID

case "$LANGUAGE" in
  rust)
    cargo test --locked -p telic --lib --test facade --test cross_language --test typed
    cargo test --locked -p telic --features schemars --test typed
    python3 "$ROOT/scripts/verify_sdk_typing.py" --language rust
    ;;
  typescript)
    pnpm --dir sdk/typescript install --frozen-lockfile
    pnpm --dir sdk/typescript run build
    pnpm --dir sdk/typescript test
    python3 "$ROOT/scripts/verify_sdk_typing.py" --language typescript
    ;;
  python)
    python3 "$ROOT/scripts/verify_sdk_typing.py" --language python
    uv run --project sdk/python --frozen python -m unittest discover -s "$ROOT/sdk/python/tests"
    ;;
  go)
    python3 "$ROOT/scripts/verify_sdk_typing.py" --language go
    (cd sdk/go && go vet ./... && go test ./...)
    ;;
  *)
    echo "unsupported SDK language: $LANGUAGE" >&2
    exit 2
    ;;
esac
