"""Offline prepublication check for the scene catalog (no profile or network access)."""

import argparse
import base64
import hashlib
from pathlib import Path
import sys
import unicodedata


ROOT = Path(__file__).resolve().parents[2]
CATALOG = ROOT / "crates/shell/res/community-v1.tsv"
MAX_BYTES = 16 * 1024
ALLOWED_PUNCTUATION = " -_’'."


def fail(message: str) -> None:
    raise ValueError(message)


def label(value: str, limit: int) -> str:
    trimmed = value.strip()
    if not trimmed or len(trimmed) > limit or any(
        not (unicodedata.category(char)[0] in "LN" or char in ALLOWED_PUNCTUATION)
        for char in trimmed
    ):
        fail(f"invalid label: {value!r}")
    return trimmed


def theme_code(code: str) -> None:
    if len(code) != 48 or not code.startswith("opaline-"):
        fail("invalid theme code length or prefix")
    body = code[8:]
    try:
        data = base64.b64decode(body, altchars=b"-_", validate=True)
    except (ValueError, base64.binascii.Error):
        fail("invalid theme code alphabet")
    if len(data) != 30 or base64.urlsafe_b64encode(data).decode().rstrip("=") != body:
        fail("noncanonical theme encoding")
    checksum = 0x811C9DC5
    for byte in data[:-2]:
        checksum = ((checksum ^ byte) * 0x01000193) & 0xFFFFFFFF
    checksum = (checksum ^ (checksum >> 16)) & 0xFFFF
    if data[-2:] != checksum.to_bytes(2, "little"):
        fail("invalid theme checksum")
    if data[0] != 1 or any(data[i] >= limit for i, limit in [(1, 3), (2, 3), (3, 3), (5, 4), (6, 3), (7, 4), (27, 10)]):
        fail("unknown theme field")


def validate(raw: bytes) -> list[tuple[str, str, str]]:
    if not raw or len(raw) > MAX_BYTES or raw.startswith(b"\xef\xbb\xbf"):
        fail("catalog size or BOM is invalid")
    try:
        content = raw.decode("utf-8")
    except UnicodeDecodeError:
        fail("catalog must be UTF-8")
    # Match the Rust reader: rows end in LF or CRLF, with an optional final
    # line ending. Python splitlines() also accepts CR, VT and U+2028.
    final_lf = content.endswith("\n")
    lines = content.split("\n")
    if lines[-1] == "":
        lines.pop()
    rows = []
    titles = set()
    scenes = set()
    for number, line in enumerate(lines, 1):
        if line.endswith("\r") and (number < len(lines) or final_lf):
            line = line[:-1]
        if any((unicodedata.category(char) == "Cc" and char != "\t") or char in "\u2028\u2029" for char in line):
            fail(f"line {number}: invalid line ending or control character")
        fields = line.split("\t")
        if len(fields) != 3:
            fail(f"line {number}: expected three TSV fields")
        title, author = label(fields[0], 14), label(fields[1], 28)
        code = fields[2]
        parts = code.split("|")
        if len(parts) != 5 or parts[0] != "scene1":
            fail(f"line {number}: invalid scene code")
        theme_code(parts[1])
        if parts[2] not in {"0", "1", "2", "3", "4"} or parts[3] not in {str(n) for n in range(8)}:
            fail(f"line {number}: invalid effect or flags")
        if parts[4]:
            fail(f"line {number}: public wallpaper IDs need a separate source check")
        if title in titles or code in scenes:
            fail(f"line {number}: duplicate title or scene")
        titles.add(title)
        scenes.add(code)
        rows.append((title, author, code))
    if not 1 <= len(rows) <= 32:
        fail("catalog must have 1–32 entries")
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compare", type=Path, help="second local TSV to compare byte for byte")
    args = parser.parse_args()
    try:
        source = CATALOG.read_bytes()
        rows = validate(source)
        if args.compare:
            other = args.compare.read_bytes()
            validate(other)
            if source != other:
                fail("compared catalog differs from the bundled TSV")
    except (OSError, ValueError) as error:
        print(f"Catalog check FAILED: {error}", file=sys.stderr)
        return 1
    print(f"Catalog OK: {len(rows)} scenes, {len(source)} bytes, SHA-256 {hashlib.sha256(source).hexdigest()}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
