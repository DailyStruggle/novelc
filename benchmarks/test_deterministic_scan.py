#!/usr/bin/env python3
"""
Offline Unit & End-to-End Regression Suite for Tier-1 Deterministic Continuity Scan
(`adapters/deterministic_scan.py` + `adapters/discover_anomalies.py` + `novelc timeline`).

Runs with ZERO LLM calls and ZERO external dependencies in < 0.3s.
"""
from __future__ import annotations

import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

REPO_ROOT = pathlib.Path(__file__).resolve().parents[1]
ADAPTERS_DIR = REPO_ROOT / "adapters"
if str(ADAPTERS_DIR) not in sys.path:
    sys.path.insert(0, str(ADAPTERS_DIR))

import deterministic_scan as ds  # noqa: E402


class DeterministicScanTests(unittest.TestCase):
    def _run_cli(self, raw_text: str, mode: str = "all") -> dict:
        with tempfile.TemporaryDirectory() as td:
            in_p = pathlib.Path(td) / "draft.txt"
            out_p = pathlib.Path(td) / "draft.novelc.md"
            in_p.write_text(raw_text, encoding="utf-8")
            proc = subprocess.run(
                [
                    sys.executable,
                    str(ADAPTERS_DIR / "discover_anomalies.py"),
                    str(in_p),
                    "--mode",
                    mode,
                    "--out",
                    str(out_p),
                    "--json",
                ],
                cwd=str(REPO_ROOT),
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertTrue(proc.stdout.strip(), f"empty stdout; stderr={proc.stderr}")
            return json.loads(proc.stdout)

    def test_shorthand_century_and_weekday_mismatch(self) -> None:
        text = (
            "CHAPTER I\n\n"
            "In 1888, Arthur Pendelton moved to London. Arthur Pendelton said nothing.\n\n"
            "One night in June, '89, Arthur Pendelton walked into the hall. "
            "\"What day is this?\" Arthur Pendelton asked. \"Friday, June 19th.\"\n"
        )
        res = self._run_cli(text, mode="calendar")
        passes = [d["pass"] for d in res["diagnostics"]]
        self.assertIn("CALENDAR WEEKDAY MISMATCH", passes, res)

    def test_symbolic_scene_today_delta_and_weekday(self) -> None:
        text = (
            "I. THE RED NOTICE\n\n"
            "\"It is the paper of April 27, 1890. Just two months ago.\" Jonas Finch said.\n\n"
            "He held up a cardboard notice. It read in this fashion:\n\n"
            "\"THE CLUB IS CLOSED. October 9, 1890.\"\n\n"
            "\"To-day is Saturday,\" Jonas Finch remarked.\n"
        )
        res = self._run_cli(text, mode="calendar")
        passes = [d["pass"] for d in res["diagnostics"]]
        self.assertIn("CALENDAR DURATION CONTRADICTION", passes, res)
        self.assertIn("CALENDAR WEEKDAY MISMATCH", passes, res)

    def test_yearless_mod7_same_year_error_vs_year_rollover_clean(self) -> None:
        bad = (
            "CHAPTER I\n\n"
            "It was Saturday, July 11th.\n\n"
            "CHAPTER II\n\n"
            "On Saturday, the 31st of August, the convoy departed.\n"
        )
        res_bad = self._run_cli(bad, mode="calendar")
        self.assertIn("CALENDAR MOD-7 CONTRADICTION", [d["pass"] for d in res_bad["diagnostics"]])

        rollover = (
            "CHAPTER I\n\n"
            "The letter was dated Monday, November 18th.\n\n"
            "CHAPTER II\n\n"
            "The reply arrived on Monday, August 2.\n"
        )
        res_ok = self._run_cli(rollover, mode="calendar")
        self.assertEqual(res_ok["error_count"], 0, res_ok)

    def test_epistolary_journal_header_binds_today_weekday(self) -> None:
        text = (
            "CHAPTER I\n\n"
            "_6 August._--Today is Saturday, and the ship still has not arrived.\n\n"
            "CHAPTER II\n\n"
            "_31 October._--Today is Wednesday, and the mist lifted.\n"
        )
        res = self._run_cli(text, mode="calendar")
        self.assertIn("CALENDAR MOD-7 CONTRADICTION", [d["pass"] for d in res["diagnostics"]], res)

    def test_unicode_names_and_ambiguous_surname_disambiguation(self) -> None:
        text = (
            "CHAPTER I\n\n"
            "Edmond Dantès entered the courtyard. Edmond Dantès spoke softly. "
            "Mercédès walked to the gate. Mercédès smiled. Mercédès replied calmly.\n"
            "Jane Bennet walked to the lawn. Jane Bennet smiled. "
            "Elizabeth Bennet walked beside her. Elizabeth Bennet replied.\n\n"
            "CHAPTER II\n\n"
            "Jane Bennet died in the winter storm.\n\n"
            + ("\n" * 45)
            + "CHAPTER III\n\n"
            "Elizabeth Bennet said the storm had passed. Bennet smiled at the guests.\n"
        )
        scan = ds.run_deterministic_scan(text, mode="all")
        self.assertIn("edmond_dantes", scan["markdown"])
        self.assertIn("mercedes", scan["markdown"])
        # Shared surname `bennet` must NOT trigger a false post-death hit for `jane_bennet`!
        self.assertEqual(scan["post_death_candidates"], [], scan)

    def test_deterministic_ownership_use_after_move_and_use_after_destroy(self) -> None:
        text = (
            "CHAPTER I\n\n"
            "Clara Vance entered the vault. Clara Vance smiled. "
            "Marcus Hale entered behind her. Marcus Hale nodded.\n"
            "Clara Vance took the brass key from the desk. "
            "Clara Vance handed the brass key to Marcus Hale.\n\n"
            "CHAPTER II\n\n"
            "Clara Vance unlocked the cellar door with the brass key.\n\n"
            "CHAPTER III\n\n"
            "Marcus Hale burned the crimson letter in the hearth. "
            "Marcus Hale sealed the packet with the crimson letter.\n"
        )
        res = self._run_cli(text, mode="ownership")
        passes = [d["pass"] for d in res["diagnostics"]]
        self.assertIn("FABULA DEF-USE / OWNERSHIP VIOLATION", passes, res)
        self.assertIn("FABULA ARTIFACT DESTRUCTION VIOLATION", passes, res)
        self.assertEqual(res["error_count"], 2)


if __name__ == "__main__":
    unittest.main(verbosity=2)
