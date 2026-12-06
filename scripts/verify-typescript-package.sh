#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
mkdir -p "$ROOT/.cache"

pnpm --dir sdk/typescript install --frozen-lockfile
pnpm --dir sdk/typescript run build
node sdk/typescript/scripts/prepare-package.mjs telic "$ROOT/.cache/npm-telic"
node sdk/typescript/scripts/prepare-package.mjs '@telic/sdk' "$ROOT/.cache/npm-telic-sdk"
npm pack --dry-run --json "$ROOT/.cache/npm-telic" >/dev/null
npm pack --dry-run --json "$ROOT/.cache/npm-telic-sdk" >/dev/null
