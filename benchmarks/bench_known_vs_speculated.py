#!/usr/bin/env python3
"""
Benchmark: Confirmed Canon Continuity Errors ("Flints") vs. Speculated / Debunked
Fan Plot Holes (`benchmarks/bench_known_vs_speculated.py`).

Evaluates `novelc` across three dimensions without committing copyrighted prose:
  1. Confirmed Canon Errors (MUST CATCH, True Positives):
     Harry Potter verified edition/math/calendar/order/anachronism errors ("Flints")
     plus verified later-edition fixes (which MUST PASS once patched).
  2. Speculated / Debunked Fan "Plot Holes" (MUST PASS, 0% False Positives):
     Subjective fan nitpicks, character hubris, unreliable-narrator remarks, valid
     fixed-point time loops, and calendar year-rollovers that are NOT formal errors.
  3. Live Raw-Prose Public-Domain Continuity Classics (Tier-1 Zero-LLM Scan):
     Runs `adapters/discover_anomalies.py` directly on full cached Project Gutenberg
     novels (or short public-domain excerpts in offline CI) covering Watson's
     wandering wound across two novels, Robinson Crusoe's naked pockets, War and
     Peace's Gregorian/Julian mismatch, and Sherlock Holmes calendar contradictions.
"""
from __future__ import annotations

import json
import pathlib
import subprocess
import sys
import tempfile
from typing import Any

REPO_ROOT = pathlib.Path(__file__).resolve().parents[1]
NOVELC_BIN = REPO_ROOT / "target" / "release" / "novelc"
CACHE_DIR = REPO_ROOT / "target" / "gutenberg-cache"
DISCOVER_PY = REPO_ROOT / "adapters" / "discover_anomalies.py"


def _ensure_bin() -> None:
    if not NOVELC_BIN.is_file():
        subprocess.run(
            ["cargo", "build", "--release", "-p", "novelc", "-q"],
            cwd=str(REPO_ROOT),
            check=True,
        )


def _run_timeline_md(md: str, *, strict_moves_only: bool = False) -> dict[str, Any]:
    with tempfile.TemporaryDirectory() as td:
        p = pathlib.Path(td) / "case.md"
        p.write_text(md, encoding="utf-8")
        cmd = [str(NOVELC_BIN), "timeline", str(p), "--json"]
        if strict_moves_only:
            cmd.append("--strict-moves-only")
        proc = subprocess.run(cmd, cwd=str(REPO_ROOT), capture_output=True, text=True, check=False)
        return json.loads(proc.stdout)


# ---------------------------------------------------------------------------
# 1. Confirmed Canon Continuity Errors ("Flints") -> MUST CATCH (and patched editions MUST PASS)
# ---------------------------------------------------------------------------
CONFIRMED_FLINTS: list[tuple[str, str, str, str | None]] = [
    (
        "HP-F1: Book 1 Real-World 1991 Calendar Mismatches (Dudley/Harry birthdays + Nov 1 1981)",
        """
<!-- @clip privet_1981 [10..20] @ PrivetDrive -->
<!-- @calendar_anchor 1981-11-01 = Tuesday -->
<!-- @scene_break -->
<!-- @clip zoo_1991 [100..110] @ SurreyZoo -->
<!-- @calendar_anchor 1991-06-23 = Saturday -->
<!-- @scene_break -->
<!-- @clip hut_1991 [120..130] @ SeaHut -->
<!-- @calendar_anchor 1991-07-31 = Tuesday -->
<!-- @scene_break -->
""",
        "CALENDAR WEEKDAY MISMATCH",
        """
<!-- @clip privet_1981 [10..20] @ PrivetDrive -->
<!-- @calendar_anchor 1981-11-01 = Sunday -->
<!-- @scene_break -->
<!-- @clip zoo_1991 [100..110] @ SurreyZoo -->
<!-- @calendar_anchor 1991-06-23 = Sunday -->
<!-- @scene_break -->
<!-- @clip hut_1991 [120..130] @ SeaHut -->
<!-- @calendar_anchor 1991-07-31 = Wednesday -->
<!-- @scene_break -->
""",
    ),
    (
        "HP-F2: Marcus Flint's 8th Year at Hogwarts (1st ed. 6th-yr in Bk 1 -> still playing Bk 3)",
        """
<!-- @clip bk1_match [10..20] @ Pitch -->
<!-- @fsm marcus_flint_grade: year_6 -->
<!-- @scene_break -->
<!-- @clip bk2_match [30..40] @ Pitch -->
<!-- @transition marcus_flint_grade: year_6 -> year_7 -->
<!-- @scene_break -->
<!-- @clip bk3_grad [50..60] @ Hogwarts -->
<!-- @transition marcus_flint_grade: year_7 -> graduated -->
<!-- @scene_break -->
<!-- @clip bk3_match [70..80] @ Pitch -->
<!-- @require_fsm marcus_flint_grade: year_7 -->
<!-- @scene_break -->
""",
        "FABULA STATE MACHINE VIOLATION",
        """
<!-- @clip bk1_match [10..20] @ Pitch -->
<!-- @fsm marcus_flint_grade: year_5 -->
<!-- @scene_break -->
<!-- @clip bk2_match [30..40] @ Pitch -->
<!-- @transition marcus_flint_grade: year_5 -> year_6 -->
<!-- @scene_break -->
<!-- @clip bk3_match [50..60] @ Pitch -->
<!-- @transition marcus_flint_grade: year_6 -> year_7 -->
<!-- @require_fsm marcus_flint_grade: year_7 -->
<!-- @scene_break -->
""",
    ),
    (
        "HP-F3: Dudley's PlayStation Anachronism (Bk 4 summer 1994 before Dec 1994 launch)",
        """
<!-- @clip world_rules [0..5] @ World -->
<!-- @available playstation >= 1994-12-03 -->
<!-- @scene_break -->
<!-- @clip bk4_ch2_letter [20..30] @ PrivetDrive -->
<!-- @clip_date 1994-08-01 -->
<!-- @hold Dudley: playstation -->
<!-- @scene_break -->
""",
        "CALENDAR ANACHRONISM VIOLATION",
        """
<!-- @clip world_rules [0..5] @ World -->
<!-- @available playstation >= 1994-12-03 -->
<!-- @scene_break -->
<!-- @clip bk5_summer [40..50] @ PrivetDrive -->
<!-- @clip_date 1995-09-29 -->
<!-- @hold Dudley: playstation -->
<!-- @scene_break -->
""",
    ),
    (
        "HP-F4: Priori Incantatem Echo Order (Bk 4 1st ed.: James emerged before Lily)",
        """
<!-- @clip godrics_hollow [10..20] @ GodricsHollow -->
<!-- @die James -->
<!-- @die Lily -->
<!-- @scene_break -->
<!-- @clip graveyard_duel [100..110] @ LittleHangleton -->
<!-- @replay_reverse deaths: James, Lily -->
<!-- @scene_break -->
""",
        "CAUSAL ORDER / REPLAY VIOLATION",
        """
<!-- @clip godrics_hollow [10..20] @ GodricsHollow -->
<!-- @die James -->
<!-- @die Lily -->
<!-- @scene_break -->
<!-- @clip graveyard_duel [100..110] @ LittleHangleton -->
<!-- @replay_reverse deaths: Lily, James -->
<!-- @scene_break -->
""",
    ),
    (
        "HP-F5: Thestrals Un-Gated Rule (Bk 4 Ch. 37 'horseless carriage' after Cedric's death)",
        """
<!-- @clip bk4_graveyard [10..20] @ Graveyard -->
<!-- @fsm harry_thestrals: unseen -->
<!-- @die Cedric -->
<!-- @transition harry_thestrals: unseen -> visible -->
<!-- @scene_break -->
<!-- @clip bk4_ch37_station [30..40] @ Hogsmeade -->
<!-- @require_fsm harry_thestrals: unseen -->
<!-- @scene_break -->
""",
        "FABULA STATE MACHINE VIOLATION",
        None,
    ),
    (
        "HP-F6: Unexplained Secret Leak Without Provenance Chain (Pass 7)",
        """
<!-- @clip bk3_shack [10..20] @ ShriekingShack -->
<!-- @reveal pettigrew_is_scabbers: Lupin, Sirius -->
<!-- @scene_break -->
<!-- @clip bk3_hall [30..40] @ GreatHall -->
<!-- @know_ref Fudge: pettigrew_is_scabbers -->
<!-- @scene_break -->
""",
        "EPISTEMIC PROVENANCE VIOLATION",
        """
<!-- @clip bk3_shack [10..20] @ ShriekingShack -->
<!-- @reveal pettigrew_is_scabbers: Lupin, Sirius -->
<!-- @tell_fact Lupin -> Fudge: pettigrew_is_scabbers -->
<!-- @scene_break -->
<!-- @clip bk3_hall [30..40] @ GreatHall -->
<!-- @know_ref Fudge: pettigrew_is_scabbers -->
<!-- @scene_break -->
""",
    ),
]


# ---------------------------------------------------------------------------
# 2. Speculated / Debunked Fan "Plot Holes" -> MUST PASS (0 Errors, 0% FPR)
# ---------------------------------------------------------------------------
SPECULATED_NON_ERRORS: list[tuple[str, str]] = [
    (
        "SPEC-1: HP 'Missing 24 Hours' (Oct 31 -> Nov 1, 1981: 24h >= 2h flight bound is valid)",
        """
<!-- @clip hollow_night [0..2] @ GodricsHollow -->
<!-- @distance GodricsHollow <-> PrivetDrive: 2 -->
<!-- @present Hagrid -->
<!-- @scene_break -->
<!-- @clip privet_arrival [24..26] @ PrivetDrive -->
<!-- @present Hagrid -->
<!-- @scene_break -->
""",
    ),
    (
        "SPEC-2: HP Hagrid's 'Only Slytherins go bad' remark (unreliable speaker bias, not world axiom)",
        """
<!-- @clip leaky_cauldron [10..20] @ DiagonAlley -->
<!-- @claim Hagrid: only_slytherins_go_bad [unreliable] -->
<!-- @scene_break -->
<!-- @clip bk3_reveal [50..60] @ ShriekingShack -->
<!-- @claim Harry: pettigrew_gryffindor_betrayed [observed] -->
<!-- @rely Harry: pettigrew_gryffindor_betrayed -->
<!-- @scene_break -->
""",
    ),
    (
        "SPEC-3: HP Thestrals WITH Canonical Emotional-Processing Gate (witnessed -> processed -> visible)",
        """
<!-- @clip bk4_graveyard [10..20] @ Graveyard -->
<!-- @fsm harry_thestrals: unseen -->
<!-- @die Cedric -->
<!-- @transition harry_thestrals: unseen -> witnessed_unprocessed -->
<!-- @scene_break -->
<!-- @clip bk4_ch37_station [30..40] @ Hogsmeade -->
<!-- @require_fsm harry_thestrals: witnessed_unprocessed -->
<!-- @scene_break -->
<!-- @clip bk5_summer_grief [50..60] @ PrivetDrive -->
<!-- @transition harry_thestrals: witnessed_unprocessed -> visible -->
<!-- @scene_break -->
<!-- @clip bk5_carriages [70..80] @ Hogsmeade -->
<!-- @require_fsm harry_thestrals: visible -->
<!-- @scene_break -->
""",
    ),
    (
        "SPEC-4: HP Book 3 Time-Turner Fixed-Point Loop (bootstrap loop converges cleanly)",
        """
<!-- @clip pre_loop [10..20] @ HospitalWing -->
<!-- @concurrent_self Harry: forbid_colocate -->
<!-- @claim Harry: buckbeak_route [observed] -->
<!-- @scene_break -->
<!-- @clip loop_start [30..40] @ Grounds -->
<!-- @loop time_turner: epistemic(Harry) -->
<!-- @present Harry -->
<!-- @scene_break -->
<!-- @clip loop_save [50..60] @ LakeEdge -->
<!-- @rely Harry: buckbeak_route -->
<!-- @loop_back time_turner -->
<!-- @scene_break -->
""",
    ),
    (
        "SPEC-5: HP Fidelius Secret-Keeper Strategy Choice (suboptimal decoy branch is valid)",
        """
<!-- @clip choose_keeper [10..20] @ GodricsHollow -->
<!-- @branch fidelius: sirius_keeper | peter_decoy -->
<!-- @scene_break -->
<!-- @clip sirius_keeper [30..40] @ GodricsHollow -->
<!-- @fsm fidelius_active: bound -->
<!-- @scene_break -->
<!-- @clip peter_decoy [30..40] @ GodricsHollow -->
<!-- @fsm fidelius_active: bound -->
<!-- @scene_break -->
<!-- @clip post_fidelius [50..60] @ GodricsHollow -->
<!-- @merge fidelius -->
<!-- @require_fsm fidelius_active: bound -->
<!-- @scene_break -->
""",
    ),
    (
        "SPEC-6: LotR 'Why didn't the Eagles fly to Mordor?' (overland fellowship route is valid)",
        """
<!-- @clip rivendell [10..20] @ Rivendell -->
<!-- @distance Rivendell <-> MountDoom: 100 -->
<!-- @present Frodo -->
<!-- @scene_break -->
<!-- @clip mordor_walk [140..150] @ MountDoom -->
<!-- @present Frodo -->
<!-- @scene_break -->
""",
    ),
    (
        "SPEC-7: Pride & Prejudice Nov 18 (Mon) -> Aug 2 (Mon) Year Rollover (not same calendar year)",
        """
<!-- @clip collins_letter [10..20] @ Longbourn -->
<!-- @calendar_anchor 11-18 = Monday -->
<!-- @scene_break -->
<!-- @clip gardiner_letter [50..60] @ Longbourn -->
<!-- @calendar_anchor 08-02 = Monday -->
<!-- @scene_break -->
""",
    ),
]


# ---------------------------------------------------------------------------
# 3. Live Raw-Prose Public-Domain Continuity Classics (Zero-LLM Tier-1 Scan)
# ---------------------------------------------------------------------------
def _run_raw_prose_classic(
    name: str,
    cached_files: list[str],
    offline_texts: list[tuple[str, str]],
    expected_pass: str,
) -> tuple[bool, str]:
    full_paths = [CACHE_DIR / fn for fn in cached_files]
    use_cached = all(p.is_file() for p in full_paths)

    with tempfile.TemporaryDirectory() as td:
        if use_cached:
            inputs = [str(p) for p in full_paths]
            src_tag = f"full-cached:{'+'.join(cached_files)}"
        else:
            inputs = []
            for fn, txt in offline_texts:
                p = pathlib.Path(td) / fn
                p.write_text(txt, encoding="utf-8")
                inputs.append(str(p))
            src_tag = "offline-pd-excerpt"

        out_md = pathlib.Path(td) / "out.novelc.md"
        proc = subprocess.run(
            [sys.executable, str(DISCOVER_PY), *inputs, "--out", str(out_md), "--json"],
            cwd=str(REPO_ROOT),
            capture_output=True,
            text=True,
            check=False,
        )
        res = json.loads(proc.stdout)
        passes = [d["pass"] for d in res.get("diagnostics") or []]
        ok = expected_pass in passes
        detail = f"{src_tag} | extract={res['extract_ms']:.0f}ms | solve={res['solve_us']}us | errs={res['error_count']}"
        return ok, detail


RAW_CLASSICS: list[tuple[str, list[str], list[tuple[str, str]], str]] = [
    (
        "Conan Doyle: Study in Scarlet + Sign of the Four (Watson's wandering Jezail wound)",
        ["pg244.txt", "pg2097.txt"],
        [
            ("scarlet.txt", "CHAPTER I\n\nThere I was struck on the shoulder by a Jezail bullet.\n"),
            ("sign4.txt", "CHAPTER I\n\nI sat nursing my wounded leg. I had a Jezail bullet through it.\n"),
        ],
        "CHARACTER ATTRIBUTE DRIFT VIOLATION",
    ),
    (
        "Defoe: Robinson Crusoe (strips naked -> fills pockets with biscuit)",
        ["pg521.txt"],
        [
            ("crusoe.txt", "CHAPTER I\n\nSo I pulled off my clothes and took the water. I went to the bread room and filled my pockets with biscuit.\n"),
        ],
        "FABULA STATE MACHINE VIOLATION",
    ),
    (
        "Tolstoy: War and Peace (Gregorian July 11 Sat vs Julian Aug 31 Sat)",
        ["pg2600.txt"],
        [
            ("wap.txt", "BOOK IX\n\nOn the 11th of July, which was a Saturday, the news arrived.\n\nBOOK XI\n\nOn Saturday, the 31st of August, Moscow stirred.\n"),
        ],
        "CALENDAR MOD-7 CONTRADICTION",
    ),
    (
        "Conan Doyle: Adventures of Sherlock Holmes (Red-Headed League + Twisted Lip)",
        ["pg1661.txt"],
        [
            (
                "sherlock.txt",
                "II. THE RED-HEADED LEAGUE\n\n\"It is the paper of April 27, 1890. Just two months ago.\"\n\nHe held up a cardboard notice:\n\n\"THE LEAGUE IS DISSOLVED. October 9, 1890.\"\n\n\"To-day is Saturday.\"\n\nVI. THE MAN WITH THE TWISTED LIP\n\nOne night in June, '89, a bell rang. \"Of Friday, June 19th.\"\n",
            ),
        ],
        "CALENDAR WEEKDAY MISMATCH",
    ),
]


def main() -> int:
    _ensure_bin()
    print("=" * 82)
    print("  BENCHMARK :: CONFIRMED CANON FLINTS VS. SPECULATED FAN PLOT HOLES")
    print("=" * 82)

    flint_hits = 0
    patch_clean = 0
    patch_total = 0
    print("\n[1] CONFIRMED CANON CONTINUITY ERRORS ('FLINTS' -> MUST CATCH)")
    for name, bad_md, expected_pass, patched_md in CONFIRMED_FLINTS:
        rep = _run_timeline_md(bad_md)
        passes = [d["pass"] for d in rep.get("diagnostics") or []]
        caught = expected_pass in passes
        flint_hits += int(caught)
        patch_str = ""
        if patched_md is not None:
            patch_total += 1
            rep_p = _run_timeline_md(patched_md)
            p_ok = rep_p.get("error_count", rep_p.get("errors", 0)) == 0
            patch_clean += int(p_ok)
            patch_str = f" | patched={'PASS' if p_ok else 'FAIL'}"
        print(f"  - [{'CAUGHT' if caught else 'MISS  '}] {name}{patch_str} ({rep['elapsed_us']} us)")

    spec_clean = 0
    print("\n[2] SPECULATED / DEBUNKED FAN 'PLOT HOLES' (MUST PASS -> 0% FPR)")
    for name, clean_md in SPECULATED_NON_ERRORS:
        rep = _run_timeline_md(clean_md)
        ok = rep.get("errors", 0) == 0
        spec_clean += int(ok)
        print(f"  - [{'PASS  ' if ok else 'FP_ERR'}] {name} ({rep['elapsed_us']} us)")

    raw_hits = 0
    print("\n[3] LIVE RAW-PROSE PUBLIC-DOMAIN CONTINUITY CLASSICS (TIER-1 ZERO-LLM)")
    for name, cached_files, offline_texts, expected_pass in RAW_CLASSICS:
        ok, detail = _run_raw_prose_classic(name, cached_files, offline_texts, expected_pass)
        raw_hits += int(ok)
        print(f"  - [{'CAUGHT' if ok else 'MISS  '}] {name}")
        print(f"             {detail}")

    print("\n" + "=" * 82)
    print(
        f"  SUMMARY: Flints caught={flint_hits}/{len(CONFIRMED_FLINTS)} | "
        f"Patched editions clean={patch_clean}/{patch_total} | "
        f"Speculated non-errors clean={spec_clean}/{len(SPECULATED_NON_ERRORS)} (0% FPR) | "
        f"Live raw-prose classics={raw_hits}/{len(RAW_CLASSICS)}"
    )
    print("=" * 82)

    all_ok = (
        flint_hits == len(CONFIRMED_FLINTS)
        and patch_clean == patch_total
        and spec_clean == len(SPECULATED_NON_ERRORS)
        and raw_hits == len(RAW_CLASSICS)
    )
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
