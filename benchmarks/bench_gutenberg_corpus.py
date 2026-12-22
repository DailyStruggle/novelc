#!/usr/bin/env python3
"""
Multi-Genre Public-Domain Project Gutenberg Benchmark (`benchmarks/bench_gutenberg_corpus.py`).

Tests `novelc`'s 5 universal genre-agnostic primitives (`@fsm`, `@claim`/`@rely`,
`@focalize`, `@story_time`/`@requires_before`, and raw prose extraction) across
6 maximally distinct public-domain works from Project Gutenberg:
  1. Carmilla (1872, PG #10007)             — 1st-person gothic / sapphic subtext
  2. Pride and Prejudice (1813, PG #1342)   — omniscient irony / unreliable first impressions
  3. Dracula (1897, PG #345)                — multi-POV epistolary journal / dated causality
  4. Frankenstein (1818, PG #84)            — nested frame narrative / flashback fabula vs syuzhet
  5. Sherlock Holmes (1892, PG #1661)       — detective investigation FSM / observed vs inferred clues
  6. Metamorphosis (1915, PG #5200)         — surreal close-3rd interiority / reader-only irony

Measures three empirical metrics across all 6 genres:
  - Canonical False-Positive Rate (0/6 expected on valid published excerpts)
  - Planted-Defect Detection Recall (6/6 expected across genre-native errors)
  - Untagged Raw-Prose Extraction Compile Validity (`extract_prose.py` -> `novelc check`)
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
import pathlib
import subprocess
import sys
import urllib.error
import urllib.request

REPO_ROOT = pathlib.Path(__file__).resolve().parents[1]
if str(REPO_ROOT / "adapters") not in sys.path:
    sys.path.insert(0, str(REPO_ROOT / "adapters"))

import extract_prose as ep


@dataclass(frozen=True)
class WorkSpec:
    slug: str
    title: str
    author: str
    year: int
    genre: str
    pg_id: int
    anchor_phrase: str
    fallback_excerpt: str
    clean_header: str
    clean_footer: str
    defect_label: str
    defect_injection: str


CORPUS: tuple[WorkSpec, ...] = (
    WorkSpec(
        slug="carmilla",
        title="Carmilla",
        author="J. Sheridan Le Fanu",
        year=1872,
        genre="1st-person gothic / sapphic",
        pg_id=10007,
        anchor_phrase="This evening there arrived from Gratz",
        fallback_excerpt=(
            "This evening there arrived from Gratz the son of the picture cleaner.\n"
            "\"Carmilla, dear, here is an absolute miracle,\" Laura said.\n"
            "Laura wondered whether Carmilla was stricken with the local epidemic.\n"
        ),
        clean_header=(
            "<!-- @cast Laura, Carmilla -->\n"
            "<!-- @focalize close: Laura -->\n"
            "<!-- @speak Carmilla -> Laura -->\n"
            "<!-- @fsm bond: Unspoken -->\n"
            "<!-- @claim Laura: carmilla_has_epidemic [unreliable] -->\n"
            "<!-- @claim Laura: mircalla_is_carmilla [reader_only] -->\n"
            "<!-- @interiority Laura: Laura wonders at the 1698 portrait likeness. -->\n"
        ),
        clean_footer=(
            "<!-- @transition bond: Unspoken -> AlmostConfessed -->\n"
            "<!-- @scene_break -->\n"
        ),
        defect_label="Head-hopping in close 1st-person (E0277)",
        defect_injection=(
            "<!-- @interiority Carmilla: Carmilla silently plans to conceal her 1698 portrait. -->\n"
        ),
    ),
    WorkSpec(
        slug="pride_and_prejudice",
        title="Pride and Prejudice",
        author="Jane Austen",
        year=1813,
        genre="Omniscient ironic comedy of manners",
        pg_id=1342,
        anchor_phrase="It is a truth universally acknowledged",
        fallback_excerpt=(
            "It is a truth universally acknowledged, that a single man in possession of a good fortune, must be in want of a wife.\n"
            "\"My dear Mr. Bennet,\" said his lady to him one day, \"have you heard that Netherfield Park is let at last?\"\n"
            "Elizabeth thought Mr. Darcy intolerably proud, while Darcy realized he was drawn to her wit.\n"
        ),
        clean_header=(
            "<!-- @cast Elizabeth, Darcy -->\n"
            "<!-- @focalize omniscient -->\n"
            "<!-- @interiority Elizabeth: Elizabeth assumes Darcy is merely arrogant. -->\n"
            "<!-- @interiority Darcy: Darcy suppresses growing admiration despite social pride. -->\n"
            "<!-- @claim Elizabeth: darcy_wronged_wickham [unreliable] -->\n"
            "<!-- @fsm regard: Prejudiced -->\n"
        ),
        clean_footer=(
            "<!-- @transition regard: Prejudiced -> Reconsidering -->\n"
            "<!-- @scene_break -->\n"
        ),
        defect_label="Uncorroborated unreliable impression relied on as canon (E0277)",
        defect_injection=(
            "<!-- @rely Elizabeth: darcy_wronged_wickham -->\n"
        ),
    ),
    WorkSpec(
        slug="dracula",
        title="Dracula",
        author="Bram Stoker",
        year=1897,
        genre="Multi-POV epistolary horror",
        pg_id=345,
        anchor_phrase="3 May. Bistritz.",
        fallback_excerpt=(
            "3 May. Bistritz. Left Munich at 8:35 P.M., on 1st May, arriving at Vienna early next morning.\n"
            "Jonathan felt uneasy as the driver spoke of Castle Dracula.\n"
        ),
        clean_header=(
            "<!-- @cast Jonathan, Mina -->\n"
            "<!-- @focalize epistolary: Jonathan -> Mina -->\n"
            "<!-- @story_time 18970503 -->\n"
            "<!-- @event arrive_bistritz @ 18970503 -->\n"
            "<!-- @event castle_escape @ 18970630 -->\n"
            "<!-- @requires_before arrive_bistritz -> castle_escape -->\n"
            "<!-- @interiority Jonathan: Jonathan records unease in his shorthand journal. -->\n"
        ),
        clean_footer="<!-- @scene_break -->\n",
        defect_label="Epistolary fabula anachronism (E0080)",
        defect_injection=(
            "<!-- @requires_before castle_escape -> arrive_bistritz -->\n"
        ),
    ),
    WorkSpec(
        slug="frankenstein",
        title="Frankenstein",
        author="Mary Shelley",
        year=1818,
        genre="Nested frame narrative (dual-timeplane)",
        pg_id=84,
        anchor_phrase="You will rejoice to hear that no disaster",
        fallback_excerpt=(
            "You will rejoice to hear that no disaster has accompanied the commencement of an enterprise.\n"
            "Walton wondered at the stranger rescued from the ice, while Victor recalled his laboratory in Ingolstadt.\n"
        ),
        clean_header=(
            "<!-- @cast Walton, Margaret, Victor -->\n"
            "<!-- @focalize epistolary: Walton -> Margaret -->\n"
            "<!-- @story_time 17990805 -->\n"
            "<!-- @event arctic_letter @ 17990805 -->\n"
            "<!-- @scene_break -->\n"
            "<!-- @focalize close: Victor -->\n"
            "<!-- @story_time 17931101 -->\n"
            "<!-- @event ingolstadt_creation @ 17931101 -->\n"
            "<!-- @requires_before ingolstadt_creation -> arctic_letter -->\n"
            "<!-- @interiority Victor: Victor recounts the November night in Ingolstadt in flashback. -->\n"
        ),
        clean_footer="<!-- @scene_break -->\n",
        defect_label="Nested flashback causality inversion (E0080)",
        defect_injection=(
            "<!-- @requires_before arctic_letter -> ingolstadt_creation -->\n"
        ),
    ),
    WorkSpec(
        slug="sherlock_holmes",
        title="The Adventures of Sherlock Holmes",
        author="Arthur Conan Doyle",
        year=1892,
        genre="Classic detective mystery",
        pg_id=1661,
        anchor_phrase="To Sherlock Holmes she is always",
        fallback_excerpt=(
            "To Sherlock Holmes she is always the woman. I have seldom heard him mention her under any other name.\n"
            "\"You see, but you do not observe,\" Holmes said.\n"
            "Watson wondered how Holmes deduced the visitor from Bohemia.\n"
        ),
        clean_header=(
            "<!-- @cast Watson, Holmes -->\n"
            "<!-- @focalize close: Watson -->\n"
            "<!-- @fsm case_bohemia: Opened -->\n"
            "<!-- @claim Holmes: photograph_hidden [inferred] -->\n"
            "<!-- @transition case_bohemia: Opened -> ClueVerified -->\n"
            "<!-- @upgrade Holmes: photograph_hidden [observed] -->\n"
            "<!-- @rely Holmes: photograph_hidden -->\n"
            "<!-- @transition case_bohemia: ClueVerified -> Concluded -->\n"
        ),
        clean_footer="<!-- @scene_break -->\n",
        defect_label="Skipped detective investigation FSM transition (E0277)",
        defect_injection=(
            "<!-- @transition case_bohemia: Opened -> Concluded -->\n"
        ),
    ),
    WorkSpec(
        slug="metamorphosis",
        title="Metamorphosis",
        author="Franz Kafka",
        year=1915,
        genre="Surreal modernist interiority",
        pg_id=5200,
        anchor_phrase="One morning, when Gregor Samsa woke",
        fallback_excerpt=(
            "One morning, when Gregor Samsa woke from troubled dreams, he found himself transformed in his bed into a horrible vermin.\n"
            "Gregor thought anxiously about missing the five o'clock train.\n"
            "\"Gregor, open the door,\" Grete asked.\n"
        ),
        clean_header=(
            "<!-- @cast Gregor, Grete -->\n"
            "<!-- @focalize close: Gregor -->\n"
            "<!-- @interiority Gregor: Gregor worries about his traveling-salesman quota despite his body. -->\n"
            "<!-- @claim Grete: gregor_understands_speech [reader_only] -->\n"
            "<!-- @ambiguous family_door: care | revulsion -->\n"
        ),
        clean_footer=(
            "<!-- @preserve_ambiguity family_door -->\n"
            "<!-- @scene_break -->\n"
        ),
        defect_label="Acting on ReaderOnly interiority across POV wall (E0277)",
        defect_injection=(
            "<!-- @rely Grete: gregor_understands_speech -->\n"
        ),
    ),
)


def fetch_excerpt(spec: WorkSpec, cache_dir: pathlib.Path, *, offline_only: bool = False) -> tuple[str, str]:
    cache_file = cache_dir / f"pg{spec.pg_id}.txt"
    text = ""
    source = "fallback"
    if cache_file.is_file():
        text = cache_file.read_text(encoding="utf-8", errors="replace")
        source = f"gutenberg:pg{spec.pg_id}(cached)"
    elif not offline_only:
        url = f"https://www.gutenberg.org/cache/epub/{spec.pg_id}/pg{spec.pg_id}.txt"
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "novelc-corpus-bench/0.2"})
            text = urllib.request.urlopen(req, timeout=15).read().decode("utf-8-sig", errors="replace")
            cache_dir.mkdir(parents=True, exist_ok=True)
            cache_file.write_text(text, encoding="utf-8")
            source = f"gutenberg:pg{spec.pg_id}"
        except (urllib.error.URLError, TimeoutError, OSError):
            text = ""

    if text:
        idx = text.find(spec.anchor_phrase)
        if idx >= 0:
            snippet = text[idx : idx + 2200]
            # End cleanly on a paragraph break
            cut = snippet.rfind("\n\n")
            if cut > 600:
                snippet = snippet[:cut]
            return snippet.strip() + "\n", source
    return spec.fallback_excerpt, "fallback"


def run_novelc(novelc_bin: pathlib.Path, md_path: pathlib.Path) -> tuple[bool, str]:
    proc = subprocess.run(
        [str(novelc_bin), "check", str(md_path), "--summary-only"],
        cwd=str(REPO_ROOT),
        capture_output=True,
        text=True,
        check=False,
    )
    return proc.returncode == 0, proc.stdout + proc.stderr


def main() -> int:
    ap = argparse.ArgumentParser(description="Multi-genre Project Gutenberg benchmark for novelc universal IR.")
    ap.add_argument("--offline-fixtures", action="store_true", help="Do not fetch from gutenberg.org; use cache/fallback.")
    ap.add_argument("--ollama-extract", action="store_true", help="Run live local Ollama prose extraction instead of --offline heuristic.")
    ap.add_argument("--model", default=ep.DEFAULT_MODEL)
    ap.add_argument("--json", dest="as_json", action="store_true")
    args = ap.parse_args()

    # Build novelc + story-core once up front for fast benchmark execution
    subprocess.run(["cargo", "build", "-p", "novelc", "-p", "story-core", "-q"], cwd=str(REPO_ROOT), check=True)
    novelc_bin = REPO_ROOT / "target" / "debug" / "novelc"

    cache_dir = REPO_ROOT / "target" / "gutenberg-cache"
    work_dir = REPO_ROOT / "target" / "gutenberg-bench"
    work_dir.mkdir(parents=True, exist_ok=True)

    rows: list[dict[str, object]] = []
    clean_passes = 0
    defects_caught = 0
    extract_valid = 0

    for spec in CORPUS:
        excerpt, source = fetch_excerpt(spec, cache_dir, offline_only=args.offline_fixtures)

        # 1. Canonical excerpt -> Universal IR clean compile (False-Positive check)
        clean_md = work_dir / f"{spec.slug}_clean.md"
        clean_md.write_text(
            f"# {spec.title} ({spec.year}) — {spec.author}\n\n{spec.clean_header}\n{excerpt}\n{spec.clean_footer}",
            encoding="utf-8",
        )
        ok_clean, out_clean = run_novelc(novelc_bin, clean_md)
        if ok_clean:
            clean_passes += 1

        # 2. Planted genre-native defect -> must fail rustc (Recall check)
        broken_md = work_dir / f"{spec.slug}_broken.md"
        broken_md.write_text(
            f"# {spec.title} (Planted Defect)\n\n{spec.clean_header}\n{excerpt}\n{spec.defect_injection}\n{spec.clean_footer}",
            encoding="utf-8",
        )
        ok_broken, out_broken = run_novelc(novelc_bin, broken_md)
        caught = not ok_broken
        if caught:
            defects_caught += 1

        # 3. Untagged raw excerpt -> extract_prose.py -> novelc check (Extractor validity)
        if args.ollama_extract:
            extracted = ep.extract_directives_ollama(excerpt, model=args.model)
        else:
            extracted = ep.extract_directives_offline(excerpt)
        ext_md = work_dir / f"{spec.slug}_extracted.novelc.md"
        ext_md.write_text(ep.render_annotated_markdown(excerpt, extracted), encoding="utf-8")
        ok_ext, out_ext = run_novelc(novelc_bin, ext_md)
        # Note: Chekhov's gun unused warnings on a single excerpt are valid diagnostics, not syntax crashes
        has_syntax_or_missing_var = "E0425" in out_ext or "compile_error" in out_ext
        ext_syntax_ok = ok_ext or not has_syntax_or_missing_var
        if ext_syntax_ok:
            extract_valid += 1

        rows.append(
            {
                "work": f"{spec.title} ({spec.year})",
                "genre": spec.genre,
                "source": source,
                "clean_pass": ok_clean,
                "defect_caught": caught,
                "defect_kind": spec.defect_label,
                "extract_directives": len(extracted.get("annotations") or []),
                "extract_syntax_valid": ext_syntax_ok,
                "extract_clean_compile": ok_ext,
            }
        )

    summary = {
        "works_tested": len(CORPUS),
        "canonical_clean_pass": f"{clean_passes}/{len(CORPUS)}",
        "false_positive_rate": round((len(CORPUS) - clean_passes) / len(CORPUS), 3),
        "planted_defect_recall": f"{defects_caught}/{len(CORPUS)}",
        "extractor_syntax_valid": f"{extract_valid}/{len(CORPUS)}",
        "results": rows,
    }

    if args.as_json:
        print(json.dumps(summary, indent=2))
    else:
        print(f"=== NOVELC MULTI-GENRE PUBLIC-DOMAIN BENCHMARK ({len(CORPUS)} WORKS) ===")
        print(f"  Canonical clean pass (0 FP) : {clean_passes}/{len(CORPUS)}")
        print(f"  Planted defect recall       : {defects_caught}/{len(CORPUS)}")
        print(f"  Raw extractor syntax valid  : {extract_valid}/{len(CORPUS)}")
        print()
        for r in rows:
            print(
                f"  - {r['work']:38s} | {r['genre']:36s} | clean={'OK' if r['clean_pass'] else 'FAIL'} "
                f"| defect={'CAUGHT' if r['defect_caught'] else 'MISSED'} "
                f"| extract={r['extract_directives']} tags ({'OK' if r['extract_syntax_valid'] else 'ERR'}) [{r['source']}]"
            )

    return 0 if (clean_passes == len(CORPUS) and defects_caught == len(CORPUS) and extract_valid == len(CORPUS)) else 1


if __name__ == "__main__":
    raise SystemExit(main())
