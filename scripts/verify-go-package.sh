#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
CONSUMER=$(mktemp -d "${TMPDIR:-/tmp}/telic-go-package.XXXXXX")
trap 'rm -rf "$CONSUMER"' EXIT HUP INT TERM

cd "$CONSUMER"
go mod init example.com/telic-package-check
go mod edit -replace github.com/telic-framework/telic/sdk/go="$ROOT/sdk/go"
go mod edit -require=github.com/telic-framework/telic/sdk/go@v0.1.0
printf '%s\n' \
  'package packagecheck' \
  '' \
  'import telic "github.com/telic-framework/telic/sdk/go"' \
  '' \
  'func Engine() telic.CliEngine { return telic.CliEngine{} }' \
  > package_test.go
go test ./...
