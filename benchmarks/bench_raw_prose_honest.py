#!/usr/bin/env python3
"""
Honest Raw-Prose Perturbation Benchmark (`benchmarks/bench_raw_prose_honest.py`).

Tests `novelc` end-to-end WITHOUT any hand-written `<!-- @... -->` directives:
  1. Loads unmodified full chapters (~3,000 words each) of 6 Project Gutenberg classics.
  2. Applies 5 pure-English raw-prose perturbations (ZERO directives injected):
       - raw_post_death_action   : inserts a plain English death sentence early in the chapter
       - raw_dated_bilocation    : inserts two same-date scenes in two different cities
       - raw_unacquired_item_use : inserts a plain English sentence using an unacquired physical item
       - raw_pov_head_hop        : inserts a stray 2nd-character interiority sentence in a close-POV chapter
       - raw_unverified_act      : inserts a conjecture followed by acting on it without verification
  3. Runs `adapters/extract_prose.py` (`--offline --timeline`) -> `novelc timeline --json`.
  4. Reports honest unmodified FPR + raw-prose perturbation recall (no synthetic directive shortcuts).
"""
from __future__ import annotations

import argparse
import json
import pathlib
import subprocess
import sys
from typing import Any

REPO_ROOT = pathlib.Path(__file__).resolve().parents[1]
if str(REPO_ROOT / "adapters") not in sys.path:
    sys.path.insert(0, str(REPO_ROOT / "adapters"))
if str(REPO_ROOT / "benchmarks") not in sys.path:
    sys.path.insert(0, str(REPO_ROOT / "benchmarks"))

import extract_prose as ep
import bench_gutenberg_corpus as bgc
import bench_metrics as bm


def _run_raw_prose(novelc_bin: pathlib.Path, raw_text: str, out_md: pathlib.Path) -> tuple[int, dict[str, Any]]:
    extracted = ep.extract_directives_offline(raw_text, emit_clips=True)
    annotated = ep.render_annotated_markdown(raw_text, extracted)
    out_md.write_text(annotated, encoding="utf-8")
    rc, data, _ = bm._run_timeline_json(novelc_bin, out_md)
    return rc, data


def main() -> int:
    ap = argparse.ArgumentParser(description="Honest raw-prose perturbation benchmark (zero hand-written directives).")
    ap.add_argument("--json", dest="as_json", action="store_true")
    ap.add_argument("--min-recall", type=float, default=0.0, help="Optional minimum recall threshold to exit 0.")
    args = ap.parse_args()

    subprocess.run(["cargo", "build", "--release", "-p", "novelc", "-q"], cwd=str(REPO_ROOT), check=True)
    novelc_bin = REPO_ROOT / "target" / "release" / "novelc"

    cache_dir = REPO_ROOT / "target" / "gutenberg-cache"
    work_dir = REPO_ROOT / "target" / "raw-prose-honest"
    work_dir.mkdir(parents=True, exist_ok=True)

    bug_classes = (
        ("raw_post_death_action", "FABULA MORTALITY VIOLATION"),
        ("raw_dated_bilocation", "NLE TRACK COLLISION / BILOCATION"),
        ("raw_unacquired_item_use", "FABULA DEF-USE / OWNERSHIP VIOLATION"),
        ("raw_pov_head_hop", "FOCALIZATION / HEAD-HOPPING"),
        ("raw_unverified_act", "EPISTEMIC TAINT FLOW VIOLATION"),
    )

    unmodified_fps = 0
    hits: dict[str, int] = {k: 0 for k, _ in bug_classes}
    details: list[dict[str, Any]] = []

    for spec in bgc.CORPUS:
        raw_chapter, source = bm._load_full_chapter(spec, cache_dir)
        base_rc, base_data = _run_raw_prose(novelc_bin, raw_chapter, work_dir / f"{spec.slug}_clean.novelc.md")
        if base_rc != 0 or int(base_data.get("errors", 0)) > 0:
            unmodified_fps += 1

        # Pick an extracted real character name from the unmodified chapter (not Narrator)
        base_ext = ep.extract_directives_offline(raw_chapter, emit_clips=True)
        real_names = [n for n in (base_ext.get("cast") or []) if n != "Narrator"]
        actor = real_names[0] if real_names else "Arthur"
        other = real_names[1] if len(real_names) > 1 else "Clara"
        if other == actor:
            other = "Clara"

        # Split chapter paragraphs for realistic mid-text insertion
        paras = raw_chapter.split("\n\n")
        mid = max(1, len(paras) // 3)

        # Pure English prose perturbations (ZERO `<!-- @... -->` directives!)
        perturbations: dict[str, str] = {
            "raw_post_death_action": (
                f"1 May. Courtyard.\n\n{actor} died suddenly upon the stone steps.\n\n"
                f"2 May. Study.\n\n\"We must leave at once,\" {actor} said.\n\n"
                + raw_chapter
            ),
            "raw_dated_bilocation": (
                raw_chapter
                + f"\n\n14 June. London.\n\n{actor} stood alone by the river docks.\n\n"
                + f"14 June. Vienna.\n\n{actor} walked into the quiet parlor.\n"
            ),
            "raw_unacquired_item_use": (
                raw_chapter
                + f"\n\n15 June. Vault.\n\n{actor} unlocked the heavy iron chest with the brass key.\n"
            ),
            "raw_pov_head_hop": (
                "\n\n".join(
                    paras[:mid]
                    + [f"{other} silently thought that the whole undertaking was doomed."]
                    + paras[mid:]
                )
            ),
            "raw_unverified_act": (
                raw_chapter
                + f"\n\n16 June. Harbor.\n\n{actor} suspected that the bridge was mined.\n\n"
                + f"Relying on that suspicion, {actor} ordered the bridge burned.\n"
            ),
        }

        row_res: dict[str, bool] = {}
        for bug_key, expected_pass in bug_classes:
            rc, data = _run_raw_prose(
                novelc_bin,
                perturbations[bug_key],
                work_dir / f"{spec.slug}_{bug_key}.novelc.md",
            )
            passes = [d.get("pass") for d in (data.get("diagnostics") or [])]
            caught = rc != 0 and expected_pass in passes
            if caught:
                hits[bug_key] += 1
            row_res[bug_key] = caught
        details.append({"work": f"{spec.title} ({spec.year})", "source": source, "actor": actor, "other": other, "caught": row_res})

    total_trials = len(bgc.CORPUS) * len(bug_classes)
    total_caught = sum(hits.values())
    recall = round(total_caught / max(1, total_trials), 4)
    fpr = round(unmodified_fps / max(1, len(bgc.CORPUS)), 4)

    summary = {
        "unmodified_false_positives": f"{unmodified_fps}/{len(bgc.CORPUS)}",
        "fpr": fpr,
        "total_caught": total_caught,
        "total_trials": total_trials,
        "overall_recall": recall,
        "per_bug_recall": {k: f"{v}/{len(bgc.CORPUS)}" for k, v in hits.items()},
        "details": details,
    }

    if args.as_json:
        print(json.dumps(summary, indent=2))
    else:
        print("================================================================================")
        print("  HONEST RAW-PROSE PERTURBATION BENCHMARK (ZERO HAND-WRITTEN DIRECTIVES)")
        print("================================================================================")
        print(f"  Unmodified Classics FPR : {unmodified_fps}/{len(bgc.CORPUS)} ({fpr:.1%})")
        print(f"  Raw-Prose Recall        : {total_caught}/{total_trials} ({recall:.1%})")
        print()
        for k, v in hits.items():
            print(f"    - {k:26s}: {v}/{len(bgc.CORPUS)}")
        print()
        for d in details:
            flags = " ".join(f"{k[4:10]}={'HIT' if ok else 'MISS'}" for k, ok in d["caught"].items())
            print(f"  {d['work']:38s} | {flags}")

    return 0 if (unmodified_fps == 0 and recall >= args.min_recall) else 1


if __name__ == "__main__":
    raise SystemExit(main())
