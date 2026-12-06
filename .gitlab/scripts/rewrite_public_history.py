#!/usr/bin/env python3
"""Create one deterministic public-only Git history from an exact source tip."""

from __future__ import annotations

import argparse
import dataclasses
import hashlib
import os
import pathlib
import subprocess
import sys
import tempfile
import zlib
from collections.abc import Callable


REMOVED_PATHS = (
    b".github/workflows/mirror.yml",
)
PRIVATE_ROOT_COMPONENT_PREFIX = b".gitlab"
PRIVATE_MARKERS = (
    b"TELIC_SOURCE_",
    b"TELIC_PUBLIC_PUSH_TOKEN",
)
SIGNATURE_HEADERS = (b"gpgsig", b"gpgsig-sha256", b"mergetag")


def private_export_path(path: bytes) -> bool:
    root_component = path.split(b"/", 1)[0]
    return (
        root_component.startswith(PRIVATE_ROOT_COMPONENT_PREFIX)
        or path in REMOVED_PATHS
    )


def run(
    arguments: list[str],
    *,
    cwd: pathlib.Path | None = None,
    capture: bool = False,
    input_bytes: bytes | None = None,
) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run(
        arguments,
        cwd=cwd,
        check=True,
        capture_output=capture,
        input=input_bytes,
    )


def git_output(repository: pathlib.Path, *arguments: str) -> bytes:
    return run(["git", *arguments], cwd=repository, capture=True).stdout


def visit_git_records(
    repository: pathlib.Path,
    arguments: list[str],
    delimiter: bytes,
    visit: Callable[[bytes], None],
) -> None:
    """Visit one Git command's delimited records without retaining its output."""

    if len(delimiter) != 1:
        raise ValueError("Git stream delimiter must be one byte")
    process = subprocess.Popen(
        ["git", *arguments],
        cwd=repository,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if process.stdout is None:
        process.kill()
        process.wait()
        if process.stderr is not None:
            process.stderr.close()
        raise RuntimeError("Git record stream has no stdout")
    pending = bytearray()
    try:
        while chunk := process.stdout.read(64 * 1024):
            pending.extend(chunk)
            while True:
                boundary = pending.find(delimiter)
                if boundary < 0:
                    break
                visit(bytes(pending[:boundary]))
                del pending[: boundary + 1]
        if pending:
            raise ValueError("Git record stream is not delimiter-terminated")
    except BaseException:
        if process.poll() is None:
            process.kill()
        process.wait()
        if process.stderr is not None:
            process.stderr.close()
        raise
    finally:
        process.stdout.close()
    return_code = process.wait()
    stderr = b"" if process.stderr is None else process.stderr.read()
    if process.stderr is not None:
        process.stderr.close()
    if return_code != 0:
        raise subprocess.CalledProcessError(return_code, process.args, stderr=stderr)


def git_stream_fingerprint(
    repository: pathlib.Path, arguments: list[str]
) -> tuple[int, str]:
    """Return byte length and SHA-256 for one Git stream using bounded memory."""

    process = subprocess.Popen(
        ["git", *arguments],
        cwd=repository,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if process.stdout is None:
        process.kill()
        process.wait()
        if process.stderr is not None:
            process.stderr.close()
        raise RuntimeError("Git digest stream has no stdout")
    digest = hashlib.sha256()
    byte_count = 0
    try:
        while chunk := process.stdout.read(64 * 1024):
            digest.update(chunk)
            byte_count += len(chunk)
    except BaseException:
        if process.poll() is None:
            process.kill()
        process.wait()
        if process.stderr is not None:
            process.stderr.close()
        raise
    finally:
        process.stdout.close()
    return_code = process.wait()
    stderr = b"" if process.stderr is None else process.stderr.read()
    if process.stderr is not None:
        process.stderr.close()
    if return_code != 0:
        raise subprocess.CalledProcessError(return_code, process.args, stderr=stderr)
    return byte_count, digest.hexdigest()


def object_hash(repository: pathlib.Path, object_type: str, value: bytes) -> str:
    preimage = f"{object_type} {len(value)}\0".encode("ascii") + value
    digest = hashlib.sha1(preimage).hexdigest()
    destination = repository / ".git" / "objects" / digest[:2] / digest[2:]
    if destination.exists():
        return digest
    destination.parent.mkdir(parents=True, exist_ok=True)
    temporary = destination.with_name(f"{destination.name}.tmp-{os.getpid()}")
    try:
        temporary.write_bytes(zlib.compress(preimage))
        os.replace(temporary, destination)
    finally:
        temporary.unlink(missing_ok=True)
    return digest


class GitObjectReader:
    def __init__(self, repository: pathlib.Path) -> None:
        self.process = subprocess.Popen(
            ["git", "cat-file", "--batch"],
            cwd=repository,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )

    def read(self, object_id: str, expected_type: str) -> bytes:
        if self.process.stdin is None or self.process.stdout is None:
            raise RuntimeError("Git object reader is closed")
        self.process.stdin.write(object_id.encode("ascii") + b"\n")
        self.process.stdin.flush()
        header = self.process.stdout.readline().rstrip(b"\n").split(b" ")
        if len(header) != 3 or header[0] != object_id.encode("ascii"):
            raise ValueError(f"Git returned malformed object header for {object_id}")
        object_type = header[1].decode("ascii")
        if object_type != expected_type:
            raise ValueError(
                f"Git object {object_id} is {object_type}, expected {expected_type}"
            )
        size = int(header[2].decode("ascii"))
        value = self.process.stdout.read(size)
        if len(value) != size or self.process.stdout.read(1) != b"\n":
            raise ValueError(f"Git returned a truncated object {object_id}")
        return value

    def close(self) -> None:
        if self.process.stdin is not None and not self.process.stdin.closed:
            self.process.stdin.close()
        return_code = self.process.wait()
        if self.process.stdout is not None:
            self.process.stdout.close()
        stderr = b"" if self.process.stderr is None else self.process.stderr.read()
        if self.process.stderr is not None:
            self.process.stderr.close()
        if return_code != 0:
            raise subprocess.CalledProcessError(
                return_code, self.process.args, stderr=stderr
            )

    def __enter__(self) -> GitObjectReader:
        return self

    def __exit__(self, *_exception: object) -> None:
        self.close()


def split_commit(raw: bytes) -> tuple[list[tuple[bytes, bytes]], bytes]:
    header_bytes, separator, message = raw.partition(b"\n\n")
    if not separator:
        raise ValueError("source commit has no header/message separator")
    headers: list[tuple[bytes, bytes]] = []
    for line in header_bytes.split(b"\n"):
        if line.startswith(b" "):
            if not headers:
                raise ValueError("source commit starts with a continuation header")
            key, value = headers[-1]
            headers[-1] = (key, value + line + b"\n")
            continue
        key, separator, value = line.partition(b" ")
        if not separator:
            raise ValueError("source commit contains a malformed header")
        headers.append((key, value + b"\n"))
    return headers, message


def join_commit(headers: list[tuple[bytes, bytes]], message: bytes) -> bytes:
    return b"".join(key + b" " + value for key, value in headers) + b"\n" + message


@dataclasses.dataclass
class HistoryRewriter:
    source: pathlib.Path
    output: pathlib.Path
    reader: GitObjectReader
    replacements: tuple[tuple[bytes, bytes], ...]
    commit_map: dict[str, str] = dataclasses.field(default_factory=dict)
    blob_map: dict[str, str] = dataclasses.field(default_factory=dict)
    tree_map: dict[tuple[str, bytes], str | None] = dataclasses.field(
        default_factory=dict
    )

    def rewrite_blob(self, source_oid: str) -> str:
        cached = self.blob_map.get(source_oid)
        if cached is not None:
            return cached
        value = self.reader.read(source_oid, "blob")
        for old, new in self.replacements:
            value = value.replace(old, new)
        rewritten = object_hash(self.output, "blob", value)
        self.blob_map[source_oid] = rewritten
        return rewritten

    def rewrite_tree(self, source_oid: str, prefix: bytes = b"") -> str | None:
        cache_key = (source_oid, prefix)
        if cache_key in self.tree_map:
            return self.tree_map[cache_key]
        entries: list[bytes] = []
        raw_entries = self.reader.read(source_oid, "tree")
        offset = 0
        while offset < len(raw_entries):
            mode_end = raw_entries.find(b" ", offset)
            name_end = raw_entries.find(b"\0", mode_end + 1)
            oid_end = name_end + 21
            if mode_end < 0 or name_end < 0 or oid_end > len(raw_entries):
                raise ValueError("source tree contains a malformed entry")
            mode = raw_entries[offset:mode_end]
            name = raw_entries[mode_end + 1 : name_end]
            child_oid = raw_entries[name_end + 1 : oid_end].hex()
            offset = oid_end
            if b"/" in name or not name:
                raise ValueError("source tree contains a malformed path")
            path = name if not prefix else prefix + b"/" + name
            if private_export_path(path):
                continue
            if mode == b"40000":
                rewritten_oid = self.rewrite_tree(child_oid, path)
                if rewritten_oid is None:
                    continue
            elif mode in (b"100644", b"100755", b"120000"):
                rewritten_oid = self.rewrite_blob(child_oid)
            elif mode == b"160000":
                rewritten_oid = child_oid
            else:
                raise ValueError(
                    f"source tree contains unsupported mode {mode.decode(errors='replace')}"
                )
            entries.append(mode + b" " + name + b"\0" + bytes.fromhex(rewritten_oid))
        if not entries:
            self.tree_map[cache_key] = None
            return None
        rewritten = object_hash(self.output, "tree", b"".join(entries))
        self.tree_map[cache_key] = rewritten
        return rewritten

    def rewrite_commit(self, source_oid: str) -> str:
        raw = self.reader.read(source_oid, "commit")
        headers, message = split_commit(raw)
        source_tree: str | None = None
        source_parents: list[str] = []
        retained: list[tuple[bytes, bytes]] = []
        for key, value in headers:
            if key == b"tree":
                if source_tree is not None:
                    raise ValueError("source commit contains multiple tree headers")
                source_tree = value.rstrip(b"\n").decode("ascii")
            elif key == b"parent":
                source_parents.append(value.rstrip(b"\n").decode("ascii"))
            elif key not in SIGNATURE_HEADERS:
                retained.append((key, value))
        if source_tree is None:
            raise ValueError("source commit has no tree header")
        rewritten_tree = self.rewrite_tree(source_tree)
        if rewritten_tree is None:
            rewritten_tree = object_hash(self.output, "tree", b"")
        rewritten_headers = [(b"tree", rewritten_tree.encode("ascii") + b"\n")]
        for parent in source_parents:
            rewritten_parent = self.commit_map.get(parent)
            if rewritten_parent is None:
                raise ValueError(f"source parent {parent} was not rewritten first")
            rewritten_headers.append(
                (b"parent", rewritten_parent.encode("ascii") + b"\n")
            )
        rewritten_headers.extend(retained)
        rewritten = object_hash(
            self.output, "commit", join_commit(rewritten_headers, message)
        )
        self.commit_map[source_oid] = rewritten
        return rewritten


def history_metadata_fingerprint(
    repository: pathlib.Path, revision: str
) -> tuple[int, int, str]:
    commit_count = int(
        git_output(repository, "rev-list", "--count", revision).decode("ascii").strip()
    )
    byte_count, digest = git_stream_fingerprint(
        repository,
        [
            "log",
            "--reverse",
            "--topo-order",
            "--format=%an%x00%ae%x00%aI%x00%cn%x00%ce%x00%cI%x00%B%x00",
            revision,
        ],
    )
    return commit_count, byte_count, digest


def verify_public_history(
    repository: pathlib.Path,
    revision: str,
    forbidden: tuple[bytes, ...],
) -> None:
    hexadecimal = frozenset(b"0123456789abcdef")

    def require_object_id(encoded: bytes) -> str:
        if len(encoded) != 40 or any(byte not in hexadecimal for byte in encoded):
            raise ValueError("public export contains a malformed object ID")
        return encoded.decode("ascii")

    with tempfile.TemporaryDirectory() as temporary:
        temporary_root = pathlib.Path(temporary)
        unsorted_oids = temporary_root / "blob-oids"
        sorted_oids = temporary_root / "blob-oids.sorted"
        commit_count = 0
        with unsorted_oids.open("wb") as blob_ids, GitObjectReader(
            repository
        ) as reader:

            def visit_commit(encoded_commit: bytes) -> None:
                nonlocal commit_count
                commit = require_object_id(encoded_commit)
                commit_count += 1
                raw_commit = reader.read(commit, "commit")
                if any(marker in raw_commit for marker in forbidden):
                    raise ValueError(
                        f"public export commit {commit} metadata contains private-source material"
                    )

                def visit_entry(raw_entry: bytes) -> None:
                    metadata, separator, path = raw_entry.partition(b"\t")
                    if not separator:
                        raise ValueError(
                            "public export contains a malformed tree entry"
                        )
                    if private_export_path(path):
                        raise ValueError(
                            f"public export commit {commit} retained private path {path!r}"
                        )
                    fields = metadata.split(b" ")
                    if len(fields) != 3:
                        raise ValueError(
                            "public export contains malformed tree metadata"
                        )
                    _, object_type, object_oid = fields
                    if object_type == b"blob":
                        require_object_id(object_oid)
                        blob_ids.write(object_oid + b"\n")

                visit_git_records(
                    repository,
                    ["ls-tree", "-r", "-z", commit],
                    b"\0",
                    visit_entry,
                )

            visit_git_records(
                repository,
                ["rev-list", "--reverse", "--topo-order", revision],
                b"\n",
                visit_commit,
            )
        if commit_count == 0:
            raise ValueError("public export contains no commits")
        run(
            ["sort", "-u", "-o", str(sorted_oids), str(unsorted_oids)],
            cwd=repository,
        )
        blob_count = 0
        with sorted_oids.open("rb") as blob_ids, GitObjectReader(repository) as reader:
            for encoded_oid in blob_ids:
                object_oid = require_object_id(encoded_oid.rstrip(b"\n"))
                blob_count += 1
                blob = reader.read(object_oid, "blob")
                if any(marker in blob for marker in forbidden):
                    raise ValueError(
                        f"public export blob {object_oid} contains private-source material"
                    )
                del blob
        if blob_count == 0:
            raise ValueError("public export contains no blobs")


def rewrite(
    source: pathlib.Path,
    output: pathlib.Path,
    revision: str,
    source_host: str,
    source_path: str,
) -> str:
    """Rewrite one exact source revision and prove its reachable public history."""

    if output.exists():
        raise ValueError(f"public export destination already exists: {output}")
    if not source_host or not source_path:
        raise ValueError("private source host and path are required")
    source_revision = (
        git_output(source, "rev-parse", "--verify", f"{revision}^{{commit}}")
        .decode("ascii")
        .strip()
    )
    source_format = git_output(source, "rev-parse", "--show-object-format").strip()
    if source_format != b"sha1":
        raise ValueError("public GitHub history requires a SHA-1 source repository")
    before = history_metadata_fingerprint(source, source_revision)
    run(["git", "init", "--quiet", "--initial-branch=main", str(output)])
    replacements = (
        (source_host.encode(), b"github.com"),
        (source_path.encode(), b"telic-framework/telic"),
        (PRIVATE_MARKERS[0], b"RETIRED_PRIVATE_SOURCE_"),
        (PRIVATE_MARKERS[1], b"RETIRED_PRIVATE_PUSH_TOKEN"),
    )
    source_commit_count = 0
    with GitObjectReader(source) as reader:
        rewriter = HistoryRewriter(source, output, reader, replacements)

        def visit_source_commit(encoded_commit: bytes) -> None:
            nonlocal source_commit_count
            if len(encoded_commit) != 40 or any(
                byte not in b"0123456789abcdef" for byte in encoded_commit
            ):
                raise ValueError("source history contains a malformed commit ID")
            commit = encoded_commit.decode("ascii")
            source_commit_count += 1
            rewriter.rewrite_commit(commit)

        visit_git_records(
            source,
            ["rev-list", "--reverse", "--topo-order", source_revision],
            b"\n",
            visit_source_commit,
        )
    if source_commit_count == 0:
        raise ValueError("source revision contains no commits")
    rewritten_tip = rewriter.commit_map[source_revision]
    run(
        ["git", "update-ref", "refs/heads/main", rewritten_tip],
        cwd=output,
    )
    run(["git", "symbolic-ref", "HEAD", "refs/heads/main"], cwd=output)
    run(["git", "reset", "--quiet", "--hard", rewritten_tip], cwd=output)
    after = history_metadata_fingerprint(output, rewritten_tip)
    if before != after:
        raise ValueError(
            "public export changed author, committer, date, or message metadata"
        )
    forbidden = (source_host.encode(), source_path.encode(), *PRIVATE_MARKERS)
    verify_public_history(output, rewritten_tip, forbidden)
    return rewritten_tip


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", type=pathlib.Path, required=True)
    parser.add_argument("--output", type=pathlib.Path, required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--source-host", required=True)
    parser.add_argument("--source-path", required=True)
    arguments = parser.parse_args()
    try:
        print(
            rewrite(
                arguments.source.resolve(),
                arguments.output.resolve(),
                arguments.revision,
                arguments.source_host,
                arguments.source_path,
            )
        )
    except (OSError, UnicodeError, ValueError, subprocess.CalledProcessError) as error:
        print(f"public history rewrite failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
