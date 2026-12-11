"""Stdlib-only stdio-to-loopback bridge for Telic Python LocalApp."""

from __future__ import annotations

import os
import sys
import urllib.error
import urllib.request


def main() -> int:
    port_raw = os.environ.get("TELIC_LOCAL_BRIDGE_PORT")
    token = os.environ.get("TELIC_LOCAL_BRIDGE_TOKEN")
    if not port_raw or not token:
        sys.stderr.write("missing TELIC_LOCAL_BRIDGE_PORT or TELIC_LOCAL_BRIDGE_TOKEN\n")
        return 2
    try:
        port = int(port_raw)
    except ValueError:
        sys.stderr.write(f"invalid TELIC_LOCAL_BRIDGE_PORT: {port_raw}\n")
        return 2
    if port <= 0 or port > 65535:
        sys.stderr.write(f"invalid TELIC_LOCAL_BRIDGE_PORT: {port_raw}\n")
        return 2

    payload = sys.stdin.buffer.read()
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}/rpc",
        data=payload,
        headers={
            "Content-Type": "application/json",
            "X-Telic-Bridge-Token": token,
        },
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=60) as resp:
            body = resp.read()
            if resp.status != 200:
                sys.stderr.write(
                    f"local bridge returned HTTP {resp.status}: {body.decode('utf-8', 'replace')}\n"
                )
                return 2
            sys.stdout.buffer.write(body)
            sys.stdout.buffer.flush()
            return 0
    except urllib.error.URLError as exc:
        sys.stderr.write(f"local bridge transport failed: {exc}\n")
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
