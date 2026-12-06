#!/usr/bin/env python3
"""Run Telic SMT-LIB2 inductive formal proofs and self-calibration check via Z3."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
import shutil
import subprocess
import sys


ROOT = Path(__file__).resolve().parent.parent
SMT_DIR = ROOT / "formal" / "smt"

Z3_CANDIDATES = (
    "/opt/homebrew/bin/z3",
    "/home/linuxbrew/.linuxbrew/bin/z3",
    "/usr/local/bin/z3",
    "/usr/bin/z3",
)


@dataclass(frozen=True)
class ObligationResult:
    """Single SMT proof obligation result."""

    file: str
    name: str
    expected: str
    actual: str

    @property
    def passed(self) -> bool:
        return self.actual == self.expected


def locate_z3() -> str:
    """Locate the z3 binary on PATH or standard Homebrew/Linuxbrew locations."""
    found = shutil.which("z3")
    if found:
        return found
    for candidate in Z3_CANDIDATES:
        if Path(candidate).is_file():
            return candidate
    raise FileNotFoundError(
        "z3 binary not found on PATH or in standard locations "
        f"({', '.join(Z3_CANDIDATES)})"
    )


def run_smt_file(z3_bin: str, smt_file: Path) -> list[ObligationResult]:
    """Execute one SMT-LIB2 file with Z3 and parse OBLIGATION markers."""
    proc = subprocess.run(
        [z3_bin, "-T:30", "-smt2", str(smt_file)],
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"z3 exited with code {proc.returncode} on {smt_file.relative_to(ROOT)}:\n"
            f"{proc.stderr.strip() or proc.stdout.strip()}"
        )

    lines = [line.strip() for line in proc.stdout.splitlines() if line.strip()]
    results: list[ObligationResult] = []
    idx = 0
    while idx < len(lines):
        line = lines[idx]
        if line.startswith("OBLIGATION "):
            parts = line.split()
            if len(parts) != 4 or parts[2] != "EXPECT":
                raise RuntimeError(f"Malformed OBLIGATION marker in {smt_file}: {line}")
            name = parts[1]
            expected = parts[3]
            if idx + 1 >= len(lines):
                raise RuntimeError(f"Missing Z3 status after {line} in {smt_file}")
            actual = lines[idx + 1]
            results.append(
                ObligationResult(
                    file=str(smt_file.relative_to(ROOT)),
                    name=name,
                    expected=expected,
                    actual=actual,
                )
            )
            idx += 2
        else:
            raise RuntimeError(
                f"Unexpected Z3 output in {smt_file.relative_to(ROOT)}: {line}"
            )

    if not results:
        raise RuntimeError(f"No OBLIGATION markers found in {smt_file.relative_to(ROOT)}")
    return results


def main() -> int:
    """Run all SMT-LIB2 proof files and print a structured verification summary."""
    try:
        z3_bin = locate_z3()
    except FileNotFoundError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 2

    version_proc = subprocess.run(
        [z3_bin, "--version"], capture_output=True, text=True, check=False
    )
    z3_version = version_proc.stdout.strip() or "unknown"

    smt_files = sorted(SMT_DIR.glob("*.smt2"))
    if not smt_files:
        print(f"ERROR: no .smt2 files found in {SMT_DIR}", file=sys.stderr)
        return 2

    all_results: list[ObligationResult] = []
    for smt_file in smt_files:
        try:
            all_results.extend(run_smt_file(z3_bin, smt_file))
        except RuntimeError as exc:
            print(f"ERROR: {exc}", file=sys.stderr)
            return 1

    passed_count = sum(1 for r in all_results if r.passed)
    failed = [r for r in all_results if not r.passed]

    print(f"Telic Formal Verification Summary ({z3_version})")
    print(f"Solver: {z3_bin}")
    print("-" * 78)
    for res in all_results:
        status = "PASS" if res.passed else "FAIL"
        print(
            f"[{status}] {res.name:<58} expected={res.expected:<5} actual={res.actual}"
        )
    print("-" * 78)
    print(
        f"Total obligations: {len(all_results)} | Passed: {passed_count} | Failed: {len(failed)}"
    )

    if failed:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
