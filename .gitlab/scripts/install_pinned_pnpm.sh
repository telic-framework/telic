#!/usr/bin/env bash
set -euo pipefail

readonly PNPM_VERSION=11.17.0
readonly PNPM_URL=https://registry.npmjs.org/pnpm/-/pnpm-11.17.0.tgz
readonly PNPM_SHA512=cca3cea332ad254bb84145f966d19f4879615210346fc92c79a047f23a0d7b3cca3c3792f0076ba1f1831d277efbcf0a9119b31a9a60eca7fb3d6231f331ef72

test -n "${CI_PROJECT_DIR:-}"
install_root="$CI_PROJECT_DIR/.cache/pnpm-$PNPM_VERSION"
test ! -e "$install_root"
mkdir -p "$install_root/bin"
archive=$(mktemp)
trap 'rm -f "$archive"' EXIT

curl --fail --silent --show-error --location \
  --proto '=https' --proto-redir '=https' --tlsv1.2 \
  --output "$archive" "$PNPM_URL"
printf '%s  %s\n' "$PNPM_SHA512" "$archive" | sha512sum -c - >/dev/null
tar --extract --gzip --file "$archive" --directory "$install_root"

package_json="$install_root/package/package.json"
pnpm_entry="$install_root/package/bin/pnpm.mjs"
test -f "$package_json"
test -f "$pnpm_entry"
node --input-type=module - "$package_json" <<'NODE'
import fs from "node:fs";

const path = process.argv[2];
const manifest = JSON.parse(fs.readFileSync(path, "utf8"));
if (
  manifest.version !== "11.17.0" ||
  manifest.bin?.pnpm !== "bin/pnpm.mjs" ||
  manifest.engines?.node !== ">=22.13"
) {
  throw new Error("pnpm archive metadata does not match the pinned tool");
}
NODE
ln -s ../package/bin/pnpm.mjs "$install_root/bin/pnpm"
test "$(node "$pnpm_entry" --version)" = "$PNPM_VERSION"
printf '%s\n' "$install_root/bin"
