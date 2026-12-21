#!/usr/bin/env python3
"""Generate a small public-domain Greek Mythology `ast_claims` SQLite fixture for testing `atlas_to_rust.py`."""
from __future__ import annotations

import argparse
import pathlib
import sqlite3

SAMPLE_CLAIMS = [
    # Competing origin myths for Aphrodite (Hesiod's Theogony vs Homer's Iliad) -> E0308 Origin mismatch!
    (
        1,
        "greek_myth",
        "myth:ouranos",
        "SIRED_OR_CREATED",
        "myth:aphrodite",
        "AFFIRMED",
        "OOC_CANON",
        "Canonical",
        "hesiod/theogony.md#Lines 188-200",
        "Aphrodite arose from the sea foam around the severed parts of Ouranos.",
    ),
    (
        2,
        "greek_myth",
        "myth:zeus",
        "SIRED_OR_CREATED",
        "myth:aphrodite",
        "AFFIRMED",
        "OOC_CANON",
        "Revised",
        "homer/iliad.md#Book 5, Line 370",
        "Homer names Aphrodite as the daughter of Zeus and Dione.",
    ),
    # Achilles kills Hector, then a broken later chronicle has Hector fighting again -> E0382 use after move!
    (
        3,
        "greek_myth",
        "myth:achilles",
        "DESTROYED_OR_PURGED",
        "myth:hector",
        "AFFIRMED",
        "OOC_CANON",
        "Canonical",
        "homer/iliad.md#Book 22",
        "Achilles slew Hector outside the walls of Troy.",
    ),
    (
        4,
        "greek_myth",
        "myth:hector",
        "FOUGHT_OR_OPPOSED",
        "myth:odysseus",
        "AFFIRMED",
        "OOC_CANON",
        "Revised",
        "apocrypha/broken_sequel.md#Chapter 3",
        "Hector rode out once more to duel Odysseus after the fall of Troy.",
    ),
    # Unreliable in-character narrator boast -> quarantined in `unsafe`!
    (
        5,
        "greek_myth",
        "myth:odysseus",
        "FOUGHT_OR_OPPOSED",
        "myth:poseidon",
        "UNCERTAIN_RUMOR",
        "IC_NARRATOR",
        "Canonical",
        "homer/odyssey.md#Book 9",
        "Odysseus tells the Phaeacians his own version of blinding Polyphemus.",
    ),
]


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="target/greek_myth.sqlite")
    args = ap.parse_args()
    out = pathlib.Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    if out.exists():
        out.unlink()

    con = sqlite3.connect(out)
    con.execute(
        """
        CREATE TABLE ast_claims (
            claim_id INTEGER PRIMARY KEY,
            domain TEXT,
            src_symbol_id TEXT,
            predicate TEXT,
            dst_symbol_id TEXT,
            polarity TEXT,
            epistemic_voice TEXT,
            edition TEXT,
            citation TEXT,
            verbatim_quote TEXT
        )
        """
    )
    con.executemany(
        "INSERT INTO ast_claims VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        SAMPLE_CLAIMS,
    )
    con.commit()
    con.close()
    print(f"Wrote {len(SAMPLE_CLAIMS)} sample claims to {out}")


if __name__ == "__main__":
    main()
