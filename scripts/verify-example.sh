#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
mkdir -p "$ROOT/.cache"

cargo run --quiet -p telic-example-hello-world -- Ada > "$ROOT/.cache/hello-world-result.json"
python3 -c 'import json, pathlib, sys; result = json.loads(pathlib.Path(sys.argv[1]).read_text()); assert result["run_id"] == "run:hello-world"; assert result["value"] == {"message": "Hello, Ada!"}; assert len(result["effects"]) == 1' "$ROOT/.cache/hello-world-result.json"

cargo run --quiet -p telic-example-hello-world -- Ada --unknown-once > "$ROOT/.cache/hello-world-unknown-result.json"
python3 -c 'import json, pathlib, sys; result = json.loads(pathlib.Path(sys.argv[1]).read_text()); assert result["value"] == {"message": "Hello, Ada!"}; assert len(result["effects"]) == 1' "$ROOT/.cache/hello-world-unknown-result.json"

cargo build --quiet --profile conformance -p telic-cli
export TELIC_BIN="${CARGO_TARGET_DIR:-$ROOT/target}/conformance/telic"

cargo test --quiet --profile conformance \
  -p telic-example-durable-evaluation-campaign \
  -p telic-example-oracle-verification \
  -p telic-example-verifiable-coding-agent \
  -p telic-example-self-hosting-telic \
  -p telic-example-live-worktree-self-hosting -- --test-threads=1
