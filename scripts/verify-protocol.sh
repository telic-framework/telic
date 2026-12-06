#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

echo "== Build shared engine and test plugin =="
cargo build --profile conformance -p telic-cli -p telic-test-adapter
cargo test -p telic-cli --bin telic
TELIC_BIN="$ROOT/target/conformance/telic"

echo "== Frozen schemas and semantic rejection =="
uv run --project sdk/python --frozen python "$ROOT/scripts/validate_schemas.py" "$ROOT" "$TELIC_BIN"
if "$TELIC_BIN" seal --input "$ROOT/tests/fixtures/invalid-plan.json" >/dev/null 2>&1; then
  echo "invalid semantic plan was unexpectedly accepted" >&2
  exit 1
fi

echo "shared Plan ID: $("$TELIC_BIN" seal --input "$ROOT/tests/fixtures/cross-language-plan.json" | python3 -c 'import json, sys; print(json.load(sys.stdin)["plan_id"])')"
echo "shared Resource ID: $("$TELIC_BIN" resource seal --input "$ROOT/tests/fixtures/resource-candidate.json" | python3 -c 'import json, sys; print(json.load(sys.stdin)["resource_id"])')"
