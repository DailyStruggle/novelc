#!/usr/bin/env python3
"""
Empirical Metrics & Scaling Benchmark Suite (`benchmarks/bench_metrics.py`).

Measures four quantitative dimensions of `novelc` without visualization tools:
  1. Full-Chapter Public-Domain Corpus Extraction (6 Project Gutenberg classics,
     ~2,500-3,500 words each): clips, directives, tag density, latency, and
     false-positive rate on unmodified published prose.
  2. Automated Chaos / Mutation Fault Injection (6 works x 6 bug classes = 36
     real-literature fault-injection trials): per-bug recall, precision, F1.
  3. Scale & True Incremental Slice Compute (10 -> 2,500 clips, release build):
     cold full latency, throughput (clips/s), warm 0-edit latency, warm 1-clip
     edit `recheck_slice` ratio & speedup, differential parity vs full analysis,
     and `novelc timeline` vs `rustc --emit=metadata` latency comparison.
  4. CFG Topology Expressiveness Matrix (Linear, Non-Linear Cold-Open, Branching
     DAG `@branch`/`@merge`, Cyclic Time-Loop `@loop`/`@loop_back`, and
     Multi-Chapter Directory).
"""
from __future__ import annotations

import argparse
import json
import pathlib
import shutil
import statistics
import subprocess
import sys
import time
from typing import Any

REPO_ROOT = pathlib.Path(__file__).resolve().parents[1]
if str(REPO_ROOT / "adapters") not in sys.path:
    sys.path.insert(0, str(REPO_ROOT / "adapters"))
if str(REPO_ROOT / "benchmarks") not in sys.path:
    sys.path.insert(0, str(REPO_ROOT / "benchmarks"))

import extract_prose as ep
import bench_gutenberg_corpus as bgc


def _run_timeline_json(
    novelc_bin: pathlib.Path,
    target: pathlib.Path,
    *,
    cache: pathlib.Path | None = None,
) -> tuple[int, dict[str, Any], float]:
    cmd = [str(novelc_bin), "timeline", str(target), "--json"]
    if cache is not None:
        cmd.extend(["--incremental-cache", str(cache)])
    t0 = time.perf_counter()
    proc = subprocess.run(cmd, cwd=str(REPO_ROOT), capture_output=True, text=True, check=False)
    wall_ms = (time.perf_counter() - t0) * 1000.0
    payload = json.loads(proc.stdout) if proc.stdout.strip().startswith("{") else {}
    return proc.returncode, payload, wall_ms


def _load_full_chapter(spec: bgc.WorkSpec, cache_dir: pathlib.Path, max_chars: int = 18000) -> tuple[str, str]:
    cache_file = cache_dir / f"pg{spec.pg_id}.txt"
    if cache_file.is_file():
        text = cache_file.read_text(encoding="utf-8", errors="replace")
        idx = text.find(spec.anchor_phrase)
        if idx >= 0:
            chunk = text[idx : idx + max_chars]
            cut = chunk.rfind("\n\n")
            if cut > 2000:
                chunk = chunk[:cut]
            return chunk.strip() + "\n", f"gutenberg:pg{spec.pg_id}"
    return spec.fallback_excerpt, "fallback"


def suite_1_and_2_real_corpus_and_mutations(
    novelc_bin: pathlib.Path, work_dir: pathlib.Path
) -> tuple[dict[str, Any], dict[str, Any]]:
    cache_dir = REPO_ROOT / "target" / "gutenberg-cache"
    corpus_rows: list[dict[str, Any]] = []
    bug_classes = (
        ("bilocation", "NLE TRACK COLLISION / BILOCATION"),
        ("post_death_action", "FABULA MORTALITY VIOLATION"),
        ("missing_item_ownership", "FABULA DEF-USE / OWNERSHIP VIOLATION"),
        ("epistemic_taint_leak", "EPISTEMIC TAINT FLOW VIOLATION"),
        ("pov_head_hopping", "FOCALIZATION / HEAD-HOPPING"),
        ("unresolved_chekhov_setup", "LIVENESS / UNRESOLVED SETUP"),
    )
    bug_hits: dict[str, int] = {k: 0 for k, _ in bug_classes}
    total_trials = 0
    total_caught = 0
    fp_count = 0

    for spec in bgc.CORPUS:
        chapter_text, source = _load_full_chapter(spec, cache_dir)
        words = len(chapter_text.split())

        t_ext0 = time.perf_counter()
        extracted = ep.extract_directives_offline(chapter_text, emit_clips=True)
        ext_ms = (time.perf_counter() - t_ext0) * 1000.0
        annotated = ep.render_annotated_markdown(chapter_text, extracted)

        base_path = work_dir / f"full_{spec.slug}.novelc.md"
        base_path.write_text(annotated, encoding="utf-8")

        rc, data, _wall = _run_timeline_json(novelc_bin, base_path)
        n_errors = int(data.get("errors", 0))
        if rc != 0 or n_errors > 0:
            fp_count += 1

        cast = extracted.get("cast") or ["Alice", "Bob"]
        actor_a = cast[0]
        actor_b = cast[1] if len(cast) > 1 else "Stranger"
        n_dirs = len(extracted.get("annotations") or [])
        density = round((n_dirs / max(1, words)) * 1000.0, 2)

        corpus_rows.append({
            "work": f"{spec.title} ({spec.year})",
            "source": source,
            "words": words,
            "clips": int(data.get("clips", 0)),
            "cast": len(cast),
            "directives": n_dirs,
            "tags_per_1k_words": density,
            "extract_ms": round(ext_ms, 2),
            "analyze_us": int(data.get("elapsed_us", 0)),
            "false_positives": n_errors,
        })

        # Automated mutation fault injection (6 independent defect classes per real classic)
        mutations = {
            "bilocation": (
                f"\n<!-- @clip mut_loc_a [9000..9020] @ London -->\n<!-- @present {actor_a} -->\n<!-- @scene_break -->\n"
                f"<!-- @clip mut_loc_b [9010..9030] @ Vienna -->\n<!-- @present {actor_a} -->\n<!-- @scene_break -->\n"
            ),
            "post_death_action": (
                f"\n<!-- @clip mut_die [9100..9110] @ Harbor -->\n<!-- @die {actor_a} -->\n<!-- @scene_break -->\n"
                f"<!-- @clip mut_ghost [9120..9130] @ Study -->\n<!-- @speak {actor_a} -> {actor_b} -->\n<!-- @scene_break -->\n"
            ),
            "missing_item_ownership": (
                f"\n<!-- @clip mut_item [9200..9210] @ Vault -->\n<!-- @use {actor_a}: unacquired_master_key -->\n<!-- @scene_break -->\n"
            ),
            "epistemic_taint_leak": (
                f"\n<!-- @clip mut_taint [9300..9310] @ Parlor -->\n"
                f"<!-- @claim {actor_a}: unverified_rumor [unreliable] -->\n"
                f"<!-- @rely {actor_a}: unverified_rumor -->\n<!-- @scene_break -->\n"
            ),
            "pov_head_hopping": (
                f"\n<!-- @clip mut_pov [9400..9410] @ Carriage -->\n"
                f"<!-- @focalize close: {actor_a} -->\n"
                f"<!-- @interiority {actor_b}: silent opposing plan -->\n<!-- @scene_break -->\n"
            ),
            "unresolved_chekhov_setup": (
                f"\n<!-- @clip mut_gun [9500..9510] @ Attic -->\n"
                f"<!-- @foreshadow forgotten_silver_dagger -->\n<!-- @scene_break -->\n"
            ),
        }

        for bug_key, expected_pass in bug_classes:
            total_trials += 1
            mut_path = work_dir / f"mut_{spec.slug}_{bug_key}.novelc.md"
            mut_path.write_text(annotated + mutations[bug_key], encoding="utf-8")
            m_rc, m_data, _ = _run_timeline_json(novelc_bin, mut_path)
            passes = [d.get("pass") for d in (m_data.get("diagnostics") or [])]
            if m_rc != 0 and expected_pass in passes:
                bug_hits[bug_key] += 1
                total_caught += 1

    s1 = {
        "works": len(corpus_rows),
        "total_words": sum(r["words"] for r in corpus_rows),
        "total_clips": sum(r["clips"] for r in corpus_rows),
        "total_directives": sum(r["directives"] for r in corpus_rows),
        "false_positive_works": fp_count,
        "false_positive_rate": round(fp_count / max(1, len(corpus_rows)), 4),
        "rows": corpus_rows,
    }
    precision = 1.0 if (total_caught > 0 and fp_count == 0) else round(total_caught / max(1, total_caught + fp_count), 4)
    recall = round(total_caught / max(1, total_trials), 4)
    f1 = round((2 * precision * recall) / max(1e-9, precision + recall), 4)
    s2 = {
        "trials": total_trials,
        "caught": total_caught,
        "recall": recall,
        "precision": precision,
        "f1": f1,
        "per_bug_recall": {k: f"{v}/{len(bgc.CORPUS)}" for k, v in bug_hits.items()},
    }
    return s1, s2


def _generate_novel_markdown(n_clips: int, n_subplots: int = 20, *, mutate_clip_idx: int | None = None) -> str:
    """Generate a realistic multi-subplot NLE manuscript with `n_clips` clips."""
    parts: list[str] = []
    # Distribute clips evenly across `n_subplots` independent narrative tracks
    for i in range(n_clips):
        sp = i % n_subplots
        step = i // n_subplots
        t0 = i * 20
        t1 = t0 + 10
        hero = f"Hero_{sp:02d}"
        ally = f"Ally_{sp:02d}"
        item = f"relic_{sp:02d}"
        claim = f"clue_{sp:02d}"
        arc = f"arc_{sp:02d}"
        gun = f"setup_{sp:02d}"
        loc = f"District_{sp:02d}_Room_{step}"

        lines = [
            f"<!-- @clip scene_{i:04d} [{t0}..{t1}] @ {loc} -->",
            f"<!-- @focalize close: {hero} -->",
            f"<!-- @present {hero}, {ally} -->",
            f"<!-- @interiority {hero}: Step {step} internal reflection on subplot {sp}. -->",
        ]
        if step == 0:
            lines.append(f"<!-- @hold {hero}: {item} -->")
            lines.append(f"<!-- @fsm {arc}: Opening -->")
            lines.append(f"<!-- @claim {hero}: {claim} [inferred] -->")
            lines.append(f"<!-- @foreshadow {gun} -->")
        elif step == 1:
            lines.append(f"<!-- @upgrade {hero}: {claim} [observed] -->")
            lines.append(f"<!-- @transition {arc}: Opening -> Rising -->")
            lines.append(f"<!-- @use {hero}: {item} -->")
        else:
            lines.append(f"<!-- @rely {hero}: {claim} -->")
            lines.append(f"<!-- @use {hero}: {item} -->")
            if i + n_subplots >= n_clips:
                lines.append(f"<!-- @fire {hero} -> {gun} -->")

        if mutate_clip_idx == i:
            # Plant a real defect in this single clip to test differential incremental detection
            lines.append(f"<!-- @claim {hero}: injected_unverified [unreliable] -->")
            lines.append(f"<!-- @rely {hero}: injected_unverified -->")

        lines.append("<!-- @scene_break -->\n")
        parts.append("\n".join(lines))
    return "\n".join(parts)


def suite_3_scaling_and_incremental(
    novelc_bin: pathlib.Path, work_dir: pathlib.Path
) -> dict[str, Any]:
    scales = [10, 100, 500, 1000, 2500]
    scale_rows: list[dict[str, Any]] = []

    for n_clips in scales:
        n_subplots = min(20, max(2, n_clips // 5))
        md_clean = _generate_novel_markdown(n_clips, n_subplots=n_subplots)
        md_edited = _generate_novel_markdown(n_clips, n_subplots=n_subplots, mutate_clip_idx=n_clips - 1)
        f_path = work_dir / f"scale_{n_clips}.md"
        c_path = work_dir / f"scale_{n_clips}.cache.json"
        if c_path.exists():
            c_path.unlink()

        # 1. Cold full analysis (median of 3 runs)
        cold_us_list: list[int] = []
        f_path.write_text(md_clean, encoding="utf-8")
        for _ in range(3):
            if c_path.exists():
                c_path.unlink()
            rc_c, d_c, _ = _run_timeline_json(novelc_bin, f_path, cache=c_path)
            assert rc_c == 0, f"Expected clean synthetic novel at scale {n_clips}, got {d_c}"
            cold_us_list.append(int(d_c["elapsed_us"]))
        cold_us = int(statistics.median(cold_us_list))

        # 2. Warm 0-edit cache hit (median of 3 runs)
        warm0_us_list: list[int] = []
        for _ in range(3):
            rc_w0, d_w0, _ = _run_timeline_json(novelc_bin, f_path, cache=c_path)
            assert rc_w0 == 0 and d_w0["incremental"]["used_slice_fast_path"] is True
            warm0_us_list.append(int(d_w0["elapsed_us"]))
        warm0_us = int(statistics.median(warm0_us_list))

        # 3. Warm 1-clip edit (single subplot dirty) + differential parity vs full analysis
        f_path.write_text(md_edited, encoding="utf-8")
        rc_full, d_full, _ = _run_timeline_json(novelc_bin, f_path)
        rc_inc, d_inc, _ = _run_timeline_json(novelc_bin, f_path, cache=c_path)

        diff_parity = (
            rc_full == rc_inc
            and d_full["errors"] == d_inc["errors"]
            and d_full["diagnostics"] == d_inc["diagnostics"]
        )
        inc_us = int(d_inc["elapsed_us"])
        inc_meta = d_inc["incremental"]
        slice_size = int(inc_meta["recheck_slice"])
        slice_pct = round((slice_size / n_clips) * 100.0, 1)
        speedup = round(cold_us / max(1, inc_us), 2)
        throughput = int(round((n_clips * 1_000_000.0) / max(1, cold_us)))

        # Optional comparison vs `novelc check` (`rustc --emit=metadata`) at <= 100 clips
        rustc_ms: float | None = None
        if n_clips <= 100:
            # Build linear rustc-compatible manuscript with equivalent clip count
            lin_lines = ["<!-- @cast Hero -->", "<!-- @focalize close: Hero -->"]
            for k in range(n_clips):
                lin_lines.append(f"<!-- @interiority Hero: Beat {k} -->")
                lin_lines.append(f"<!-- @claim Hero: p_{k} [observed] -->")
                lin_lines.append(f"<!-- @rely Hero: p_{k} -->")
            lin_lines.append("<!-- @scene_break -->")
            lin_path = work_dir / f"linear_rustc_{n_clips}.md"
            lin_path.write_text("\n".join(lin_lines) + "\n", encoding="utf-8")
            t_r0 = time.perf_counter()
            subprocess.run(
                [str(novelc_bin), "check", str(lin_path), "--summary-only"],
                cwd=str(REPO_ROOT),
                capture_output=True,
                check=False,
            )
            rustc_ms = round((time.perf_counter() - t_r0) * 1000.0, 1)

        scale_rows.append({
            "clips": n_clips,
            "subplots": n_subplots,
            "cold_us": cold_us,
            "cold_clips_per_sec": throughput,
            "warm_0edit_us": warm0_us,
            "warm_1edit_us": inc_us,
            "recheck_slice": slice_size,
            "recheck_slice_pct": slice_pct,
            "edit_speedup_x": speedup,
            "differential_parity": diff_parity,
            "rustc_check_ms": rustc_ms,
        })

    return {
        "all_differential_parity_ok": all(r["differential_parity"] for r in scale_rows),
        "rows": scale_rows,
    }


def suite_4_cfg_topology_matrix(
    novelc_bin: pathlib.Path, work_dir: pathlib.Path
) -> dict[str, Any]:
    # Build clean & broken multi-chapter directory fixtures
    clean_dir = work_dir / "book_clean"
    broken_dir = work_dir / "book_broken"
    for d in (clean_dir, broken_dir):
        if d.exists():
            shutil.rmtree(d)
        d.mkdir(parents=True)

    (clean_dir / "ch01.md").write_text(
        "<!-- @clip ch1 [10..20] @ Harbor -->\n<!-- @hold Hana: lantern -->\n<!-- @foreshadow signal -->\n<!-- @scene_break -->\n",
        encoding="utf-8",
    )
    (clean_dir / "ch02.md").write_text(
        "<!-- @clip ch2 [30..40] @ Pier -->\n<!-- @use Hana: lantern -->\n<!-- @fire Hana -> signal -->\n<!-- @scene_break -->\n",
        encoding="utf-8",
    )
    (broken_dir / "ch01.md").write_text(
        "<!-- @clip ch1 [10..20] @ Harbor -->\n<!-- @hold Hana: lantern -->\n<!-- @transfer lantern: Hana -> Rin -->\n<!-- @scene_break -->\n",
        encoding="utf-8",
    )
    (broken_dir / "ch02.md").write_text(
        "<!-- @clip ch2 [30..40] @ Pier -->\n<!-- @use Hana: lantern -->\n<!-- @scene_break -->\n",
        encoding="utf-8",
    )

    cases = [
        ("Linear Rustc (`novelc check`)", "check", REPO_ROOT / "manuscripts/clean_draft.md", REPO_ROOT / "manuscripts/broken_borrowck.md"),
        ("Non-Linear Cold-Open + Parallel", "timeline", REPO_ROOT / "manuscripts/nonlinear_cold_open.md", REPO_ROOT / "manuscripts/nonlinear_broken_nle.md"),
        ("Branching DAG (`@branch`/`@merge`)", "timeline", REPO_ROOT / "manuscripts/branching_cfg_clean.md", REPO_ROOT / "manuscripts/branching_cfg_broken.md"),
        ("Cyclic Time-Loop (`@loop`/`@loop_back`)", "timeline", REPO_ROOT / "manuscripts/timeloop_cfg_clean.md", REPO_ROOT / "manuscripts/timeloop_cfg_broken.md"),
        ("Multi-Chapter Directory", "timeline", clean_dir, broken_dir),
    ]
    rows: list[dict[str, Any]] = []
    passed = 0
    for label, mode, clean_p, broken_p in cases:
        if mode == "check":
            c_ok = subprocess.run([str(novelc_bin), "check", str(clean_p), "--summary-only"], cwd=str(REPO_ROOT), capture_output=True).returncode == 0
            b_rc = subprocess.run([str(novelc_bin), "check", str(broken_p), "--summary-only"], cwd=str(REPO_ROOT), capture_output=True).returncode
            b_caught = b_rc != 0
            b_errs = 1 if b_caught else 0
        else:
            c_rc, c_d, _ = _run_timeline_json(novelc_bin, clean_p)
            b_rc, b_d, _ = _run_timeline_json(novelc_bin, broken_p)
            c_ok = c_rc == 0 and int(c_d.get("errors", 0)) == 0
            b_caught = b_rc != 0 and int(b_d.get("errors", 0)) > 0
            b_errs = int(b_d.get("errors", 0))
        if c_ok and b_caught:
            passed += 1
        rows.append({
            "topology": label,
            "clean_pass": c_ok,
            "broken_caught": b_caught,
            "broken_errors": b_errs,
        })

    return {"passed": f"{passed}/{len(cases)}", "all_ok": passed == len(cases), "rows": rows}


def suite_5_epic_saga_stress_tests(
    novelc_bin: pathlib.Path, work_dir: pathlib.Path
) -> dict[str, Any]:
    """Verify full multi-book Harry Potter (7 books) and LotR (6 books) sagas
    clean pass + 12 saga-native canonical plot-hole fault-injection trials."""
    hp_src = REPO_ROOT / "manuscripts" / "series_harry_potter"
    lotr_src = REPO_ROOT / "manuscripts" / "series_lotr"

    hp_rc, hp_clean, _ = _run_timeline_json(novelc_bin, hp_src)
    lotr_rc, lotr_clean, _ = _run_timeline_json(novelc_bin, lotr_src)

    saga_mutations: list[tuple[str, pathlib.Path, str, str, str, str]] = [
        # (label, src_dir, target_file, old_str, new_str, expected_pass)
        (
            "HP: Concurrent-self same-location collision (Book 3)",
            hp_src,
            "03_prisoner_of_azkaban.md",
            "@ Forest Edge",
            "@ Hagrids Hut",
            "CONCURRENT SELF-COLLISION VIOLATION",
        ),
        (
            "HP: Graveyard travel without established transit (Book 4)",
            hp_src,
            "04_goblet_of_fire.md",
            "<!-- @transit Harry, Cedric: triwizard_portkey -->",
            "",
            "SPATIAL-TEMPORAL TRAVEL VIOLATION",
        ),
        (
            "HP: Unestablished Portkey transit / Deus Ex Machina (Book 4)",
            hp_src,
            "04_goblet_of_fire.md",
            "<!-- @establish triwizard_portkey -->",
            "",
            "UNESTABLISHED MECHANISM / DEUS EX MACHINA",
        ),
        (
            "HP: Duplicate destruction of Diary Horcrux (Book 7)",
            hp_src,
            "07_deathly_hallows.md",
            "<!-- @destroy Ron: horcrux_locket -->",
            "<!-- @destroy Ron: horcrux_locket -->\n<!-- @destroy Harry: horcrux_diary -->",
            "FABULA ARTIFACT DESTRUCTION VIOLATION",
        ),
        (
            "HP: Voldemort wields Elder Wand without disarming Draco (Book 7)",
            hp_src,
            "07_deathly_hallows.md",
            "<!-- @use Harry: elder_wand -->",
            "<!-- @use Voldemort: elder_wand -->",
            "FABULA DEF-USE / OWNERSHIP VIOLATION",
        ),
        (
            "HP: Voldemort acts before revival (Book 3)",
            hp_src,
            "03_prisoner_of_azkaban.md",
            "<!-- @present Harry, Hermione, Ron -->",
            "<!-- @present Harry, Hermione, Ron, Voldemort -->",
            "FABULA MORTALITY VIOLATION",
        ),
        (
            "HP: Relying on unreliable Snape assumption in Book 1",
            hp_src,
            "01_philosophers_stone.md",
            "<!-- @claim Harry: snape_is_enemy [unreliable] -->",
            "<!-- @claim Harry: snape_is_enemy [unreliable] -->\n<!-- @rely Harry: snape_is_enemy -->",
            "EPISTEMIC TAINT FLOW VIOLATION",
        ),
        (
            "LotR: Frodo bilocates at Helms Deep during Book IV (Book 3/4)",
            lotr_src,
            "03_book3_treason_of_isengard.md",
            "<!-- @present Aragorn, Legolas, Gimli, Gandalf -->",
            "<!-- @present Aragorn, Legolas, Gimli, Gandalf, Frodo -->",
            "NLE TRACK COLLISION / BILOCATION",
        ),
        (
            "LotR: Cormallen escape without transit (Book 6)",
            lotr_src,
            "06_book6_mordor_and_return.md",
            "<!-- @transit Frodo, Sam: great_eagles -->",
            "",
            "SPATIAL-TEMPORAL TRAVEL VIOLATION",
        ),
        (
            "LotR: Unestablished Eagles / Valar revival (Deus Ex Machina)",
            lotr_src,
            "01_book1_shire_to_rivendell.md",
            "<!-- @establish great_eagles, valar_return -->",
            "",
            "UNESTABLISHED MECHANISM / DEUS EX MACHINA",
        ),
        (
            "LotR: Using the One Ring after Mount Doom destruction (Book 6)",
            lotr_src,
            "06_book6_mordor_and_return.md",
            "<!-- @present Frodo, Sam, Aragorn, Legolas, Gimli, Gandalf, Merry, Pippin, Eowyn -->",
            "<!-- @present Frodo, Sam, Aragorn, Legolas, Gimli, Gandalf, Merry, Pippin, Eowyn -->\n<!-- @use Frodo: one_ring -->",
            "FABULA ARTIFACT DESTRUCTION VIOLATION",
        ),
        (
            "LotR: Boromir speaks at Helms Deep after Amon Hen death (Book 3)",
            lotr_src,
            "03_book3_treason_of_isengard.md",
            "<!-- @present Aragorn, Legolas, Gimli -->",
            "<!-- @present Aragorn, Legolas, Gimli -->\n<!-- @speak Boromir -> Aragorn -->",
            "FABULA MORTALITY VIOLATION",
        ),
        (
            "LotR: Gandalf acts at Lothlorien before revival (Book 2)",
            lotr_src,
            "02_book2_south_to_amon_hen.md",
            "<!-- @present Frodo, Sam, Merry, Pippin, Aragorn, Legolas, Gimli, Boromir -->\n<!-- @hold Frodo: phial_of_galadriel -->",
            "<!-- @present Frodo, Sam, Merry, Pippin, Aragorn, Legolas, Gimli, Boromir, Gandalf -->\n<!-- @hold Frodo: phial_of_galadriel -->",
            "FABULA MORTALITY VIOLATION",
        ),
        (
            "LotR: Sauron acts on uncorroborated Aragorn-has-Ring belief (Book 5)",
            lotr_src,
            "05_book5_war_of_the_ring.md",
            "<!-- @claim Sauron: aragorn_has_ring [unreliable] -->",
            "<!-- @claim Sauron: aragorn_has_ring [unreliable] -->\n<!-- @rely Sauron: aragorn_has_ring -->",
            "EPISTEMIC TAINT FLOW VIOLATION",
        ),
    ]

    caught = 0
    mut_rows: list[dict[str, Any]] = []
    for idx, (label, src_dir, fname, old_s, new_s, expected_pass) in enumerate(saga_mutations):
        tmp_dir = work_dir / f"saga_mut_{idx:02d}"
        if tmp_dir.exists():
            shutil.rmtree(tmp_dir)
        shutil.copytree(src_dir, tmp_dir)
        tf = tmp_dir / fname
        orig = tf.read_text(encoding="utf-8")
        assert old_s in orig, f"Mutation anchor not found in {tf}: {old_s!r}"
        tf.write_text(orig.replace(old_s, new_s, 1), encoding="utf-8")
        m_rc, m_data, _ = _run_timeline_json(novelc_bin, tmp_dir)
        passes = [d.get("pass") for d in (m_data.get("diagnostics") or [])]
        hit = m_rc != 0 and expected_pass in passes
        if hit:
            caught += 1
        mut_rows.append({"case": label, "expected_pass": expected_pass, "caught": hit})

    return {
        "hp_clean_ok": hp_rc == 0 and int(hp_clean.get("errors", 0)) == 0,
        "hp_clips": int(hp_clean.get("clips", 0)),
        "hp_us": int(hp_clean.get("elapsed_us", 0)),
        "lotr_clean_ok": lotr_rc == 0 and int(lotr_clean.get("errors", 0)) == 0,
        "lotr_clips": int(lotr_clean.get("clips", 0)),
        "lotr_us": int(lotr_clean.get("elapsed_us", 0)),
        "mutations_caught": caught,
        "mutations_total": len(saga_mutations),
        "all_ok": (
            hp_rc == 0
            and int(hp_clean.get("errors", 0)) == 0
            and lotr_rc == 0
            and int(lotr_clean.get("errors", 0)) == 0
            and caught == len(saga_mutations)
        ),
        "rows": mut_rows,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Empirical metrics and scaling benchmark suite for novelc.")
    ap.add_argument("--json", dest="as_json", action="store_true")
    args = ap.parse_args()

    # Build release binary for honest compute/scaling metrics (and debug story-core for `novelc check`)
    subprocess.run(["cargo", "build", "--release", "-p", "novelc", "-q"], cwd=str(REPO_ROOT), check=True)
    subprocess.run(["cargo", "build", "-p", "story-core", "-q"], cwd=str(REPO_ROOT), check=True)
    novelc_bin = REPO_ROOT / "target" / "release" / "novelc"

    work_dir = REPO_ROOT / "target" / "metrics-bench"
    work_dir.mkdir(parents=True, exist_ok=True)

    s1, s2 = suite_1_and_2_real_corpus_and_mutations(novelc_bin, work_dir)
    s3 = suite_3_scaling_and_incremental(novelc_bin, work_dir)
    s4 = suite_4_cfg_topology_matrix(novelc_bin, work_dir)
    s5 = suite_5_epic_saga_stress_tests(novelc_bin, work_dir)

    report = {
        "suite_1_real_corpus": s1,
        "suite_2_mutation_fault_injection": s2,
        "suite_3_scaling_incremental": s3,
        "suite_4_cfg_topologies": s4,
        "suite_5_epic_sagas": s5,
    }

    if args.as_json:
        print(json.dumps(report, indent=2))
    else:
        print("================================================================================")
        print("  SUITE 1 :: FULL-CHAPTER PUBLIC-DOMAIN EXTRACTION (6 WORKS, UNMODIFIED PROSE)")
        print("================================================================================")
        print(f"  Total words: {s1['total_words']:,} | Clips: {s1['total_clips']} | Directives: {s1['total_directives']} | False Positives: {s1['false_positive_works']}/{s1['works']} (FPR={s1['false_positive_rate']:.1%})")
        print()
        print(f"  {'Work':38s} | {'Words':>5s} | {'Clips':>5s} | {'Tags':>4s} | {'Tags/1k':>7s} | {'Ext ms':>6s} | {'NLE us':>6s} | {'FP':>2s}")
        print("  " + "-" * 92)
        for r in s1["rows"]:
            print(
                f"  {r['work']:38s} | {r['words']:5d} | {r['clips']:5d} | {r['directives']:4d} | "
                f"{r['tags_per_1k_words']:7.2f} | {r['extract_ms']:6.2f} | {r['analyze_us']:6d} | {r['false_positives']:2d}"
            )

        print()
        print("================================================================================")
        print("  SUITE 2 :: AUTOMATED CHAOS / MUTATION FAULT INJECTION (6 WORKS x 6 BUGS = 36)")
        print("================================================================================")
        print(f"  Caught: {s2['caught']}/{s2['trials']} | Recall: {s2['recall']:.1%} | Precision: {s2['precision']:.1%} | F1: {s2['f1']:.3f}")
        for k, v in s2["per_bug_recall"].items():
            print(f"    - {k:28s}: {v}")

        print()
        print("================================================================================")
        print("  SUITE 3 :: SCALING & TRUE INCREMENTAL SLICE COMPUTE (RELEASE BUILD)")
        print("================================================================================")
        print(f"  Differential parity (incremental == full): {'PASS (100%)' if s3['all_differential_parity_ok'] else 'FAIL'}")
        print()
        print(f"  {'Clips':>5s} | {'Cold us':>8s} | {'Clips/s':>9s} | {'Warm0 us':>8s} | {'1-Edit us':>9s} | {'Slice %':>7s} | {'Speedup':>7s} | {'rustc ms':>8s}")
        print("  " + "-" * 84)
        for r in s3["rows"]:
            rc_str = f"{r['rustc_check_ms']:.1f}" if r["rustc_check_ms"] is not None else "-"
            print(
                f"  {r['clips']:5d} | {r['cold_us']:8d} | {r['cold_clips_per_sec']:9,d} | "
                f"{r['warm_0edit_us']:8d} | {r['warm_1edit_us']:9d} | {r['recheck_slice_pct']:6.1f}% | "
                f"{r['edit_speedup_x']:6.2f}x | {rc_str:>8s}"
            )

        print()
        print("================================================================================")
        print("  SUITE 4 :: CFG TOPOLOGY EXPRESSIVENESS MATRIX")
        print("================================================================================")
        print(f"  Passed: {s4['passed']}")
        for r in s4["rows"]:
            print(
                f"    - {r['topology']:40s} | clean={'OK' if r['clean_pass'] else 'FAIL'} | "
                f"broken={'CAUGHT' if r['broken_caught'] else 'MISS'} ({r['broken_errors']} err)"
            )

        print()
        print("================================================================================")
        print("  SUITE 5 :: EPIC MULTI-BOOK SAGAS (HARRY POTTER 7 BOOKS + LOTR 6 BOOKS)")
        print("================================================================================")
        print(
            f"  Harry Potter (7 books, {s5['hp_clips']} clips): {'PASS (0 err)' if s5['hp_clean_ok'] else 'FAIL'} in {s5['hp_us']} us"
        )
        print(
            f"  Lord of the Rings (6 books, {s5['lotr_clips']} clips): {'PASS (0 err)' if s5['lotr_clean_ok'] else 'FAIL'} in {s5['lotr_us']} us"
        )
        print(f"  Saga-native plot-hole mutations caught: {s5['mutations_caught']}/{s5['mutations_total']}")
        for r in s5["rows"]:
            print(f"    - {r['case']:62s} | {'CAUGHT' if r['caught'] else 'MISS'}")

    ok = (
        s1["false_positive_works"] == 0
        and s2["caught"] == s2["trials"]
        and s3["all_differential_parity_ok"]
        and s4["all_ok"]
        and s5["all_ok"]
    )
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
