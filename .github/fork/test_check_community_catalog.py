"""Offline contract tests for the catalog publication check."""

import importlib.util
from pathlib import Path
import unittest


SCRIPT = Path(__file__).with_name("check-community-catalog.py")
spec = importlib.util.spec_from_file_location("check_community_catalog", SCRIPT)
catalog = importlib.util.module_from_spec(spec)
spec.loader.exec_module(catalog)
BASE = catalog.CATALOG.read_bytes().replace(b"\r\n", b"\n").removesuffix(b"\n")


class CatalogContractTests(unittest.TestCase):
    def test_bundled_tsv_and_supported_line_endings(self):
        self.assertEqual(len(catalog.validate(BASE)), 8)
        for separator in (b"\n", b"\r\n"):
            rows = separator.join(BASE.split(b"\n"))
            for candidate in (rows, rows + separator):
                with self.subTest(separator=separator, final=bool(candidate.endswith(separator))):
                    self.assertEqual(len(catalog.validate(candidate)), 8)

    def test_rejects_invalid_line_endings_and_malformed_data(self):
        cases = {
            "bare CR": BASE.replace(b"\n", b"\r"),
            "final bare CR": BASE + b"\r",
            "vertical tab": BASE.replace(b"\n", b"\x0b"),
            "unicode line separator": BASE.replace(b"\n", "\u2028".encode()),
            "unicode paragraph separator": BASE.replace(b"\n", "\u2029".encode()),
            "blank row": BASE + b"\n\n",
            "malformed row": BASE + b"\ninvalid",
            "missing tab": BASE.replace(b"\t", b" ", 1),
            "extra tab": BASE.replace(b"\t", b"\t\t", 1),
            "duplicate": BASE + b"\n" + BASE.split(b"\n")[0],
            "invalid effect": BASE.replace(b"|3|0|", b"|9|0|", 1),
            "invalid checksum": BASE.replace(b"AQIA", b"BQIA", 1),
            "long title": BASE.replace(b"Nacre", b"A" * 15, 1),
            "empty author": BASE.replace(b"\tOpaline\t", b"\t\t", 1),
            "bad UTF-8": BASE + b"\xff",
            "BOM": b"\xef\xbb\xbf" + BASE,
            "empty": b"",
            "over 16 KiB": b"x" * (catalog.MAX_BYTES + 1),
        }
        for name, candidate in cases.items():
            with self.subTest(name=name), self.assertRaises(ValueError):
                catalog.validate(candidate)

    def test_rejects_more_than_32_unique_scenes(self):
        code = BASE.split(b"\n")[0].split(b"\t")[2]
        prefix = code.rsplit(b"|", 3)[0]
        rows = [b"Entry%02d\tOpaline\t" % n + prefix + b"|%d|%d|" % (n // 8, n % 8) for n in range(33)]
        self.assertEqual(len(catalog.validate(b"\n".join(rows[:32]))), 32)
        with self.assertRaises(ValueError):
            catalog.validate(b"\n".join(rows))


if __name__ == "__main__":
    unittest.main()
