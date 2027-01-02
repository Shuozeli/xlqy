"""Synthetic saves only. The checker never opens a writable connection."""

import json
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


class BagMigrationTest(unittest.TestCase):
    def check_backup(self, lengths, *options, wal=False, pending=None, store_length=64, pages=None):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "save.sqlite3"
            db = sqlite3.connect(path)
            if wal:
                db.execute("PRAGMA journal_mode=WAL")
            db.execute("CREATE TABLE characters (data TEXT, deleted INTEGER)")
            for i, count in enumerate(lengths):
                bag = [None] * count
                if count:
                    bag[-1] = {"name": "example-item"}
                player = {"inventory": {"bag": bag}}
                if store_length is not None:
                    store = [None] * store_length
                    if store:
                        store[-1] = {"name": "example-item"}
                    player["inventory"]["store"] = store
                data = {"format": "xlqy3-player", "version": 14, "player": player}
                if pages is not None:
                    data["version"] = 15
                    player["inventory"] = {
                        "bag": {"capacity": 1000, "pages": pages},
                        "store": {"capacity": 2000, "pages": [[49, 1 << 39, [{"name": "example-item"}]]]},
                    }
                raw = json.dumps(data) if count else "{"
                db.execute("INSERT INTO characters VALUES (?, ?)", (raw, i % 2))
            db.commit()
            db.close()
            if pending:
                Path(str(path) + pending).write_bytes(b"pending")
            files = set(path.parent.iterdir())
            before = path.read_bytes()
            script = Path(__file__).with_name("check_bag_migration.py")
            result = subprocess.run([sys.executable, script, path, *options], capture_output=True, text=True)
            self.assertEqual(before, path.read_bytes())
            self.assertEqual(files, set(path.parent.iterdir()))
            self.assertNotIn("example-item", result.stdout + result.stderr)
            return result

    def test_standalone_wal_backup_and_pending_journals(self):
        self.assertEqual(self.check_backup([200], wal=True).returncode, 0)
        for suffix in ("-wal", "-journal"):
            self.assertEqual(self.check_backup([200], pending=suffix).returncode, 2)

    def test_legacy_and_partial_rollout(self):
        self.assertEqual(self.check_backup([40, 200], "--before-upgrade").returncode, 0)
        mixed = self.check_backup([200, 1000])
        self.assertEqual(mixed.returncode, 0)
        self.assertIn("occupied_above_200=1", mixed.stdout)
        self.assertIn("deleted=1", mixed.stdout)
        self.assertEqual(self.check_backup([200, 1000], "--before-upgrade").returncode, 1)

    def test_store_is_checked_independently_and_records_are_counted_once(self):
        for size in (65, 2001):
            self.assertEqual(self.check_backup([200], store_length=size).returncode, 1)
        self.assertEqual(self.check_backup([200], "--before-upgrade", store_length=2000).returncode, 1)
        expanded = self.check_backup([1000], store_length=2000)
        self.assertEqual(expanded.returncode, 0)
        for metric in ("occupied_above_64", "store_expanded", "too_long_for_old_server"):
            self.assertIn(metric + "=1", expanded.stdout)
        self.assertIn("store_missing=1", self.check_backup([40], store_length=None).stdout)

    def test_page_mask_and_rollback_checks(self):
        last = [24, 1 << 39, [{"name": "example-item"}]]
        report = self.check_backup([1], pages=[last])
        self.assertEqual(report.returncode, 0)
        for metric in ("paged", "occupied_above_200", "occupied_above_64"):
            self.assertIn(metric + "=1", report.stdout)
        self.assertEqual(self.check_backup([1], "--before-paging", pages=[]).returncode, 1)
        for bad in ([last, last], [[25, 1, [{}]]], [[0, 1 << 40, [{}]]],
                    [[0, 0, []]], [[0, 3, [{}]]], [[0, 1, [None]]], [[False, 1, [{}]]]):
            self.assertEqual(self.check_backup([1], pages=bad).returncode, 1)

    def test_review_unexpected_or_invalid_data(self):
        result = self.check_backup([0, 201, 1001])
        self.assertEqual(result.returncode, 1)
        for metric in ("oversized", "unexpected_length", "invalid"):
            self.assertIn(metric + "=1", result.stdout)
