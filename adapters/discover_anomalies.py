#!/usr/bin/env python3
"""
Neuro-Symbolic Continuity Discovery Scanner (`adapters/discover_anomalies.py`).

Splits any unannotated novel or story into paragraph-aligned windows, extracts
atomic verbatim-quoted facts via loopback Ollama (e.g. `gemma4:31b`, `think=False`,
loopback-only enforced) or deterministic offline regexes, enforces a strict
verbatim-substring grounding gate so hallucinated facts are discarded before
compilation, and solves global cross-chapter constraints via `novelc timeline`
(Passes 1-6: Gregorian & Mod-7 Calendar SAT, Date-Delta Arithmetic, Linear Age
Progression, Immutable Attribute Drift, Bilocation, Mortality, Ownership).
"""
from __future__ import annotations

import argparse
import ipaddress
import json
import pathlib
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from typing import Any

DEFAULT_OLLAMA_ENDPOINT = "http://127.0.0.1:11434/api/chat"
DEFAULT_MODEL = "gemma4:31b"

_FACT_SCHEMA: dict[str, Any] = {
    "type": "object",
    "required": ["date_bindings", "calendar_anchors", "date_deltas", "ages", "attributes"],
    "properties": {
        "date_bindings": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["label", "date", "quote"],
                "properties": {
                    "label": {"type": "string"},
                    "date": {"type": "string"},
                    "quote": {"type": "string"},
                },
            },
        },
        "calendar_anchors": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["date", "weekday", "quote"],
                "properties": {
                    "date": {"type": "string"},
                    "weekday": {"type": "string"},
                    "quote": {"type": "string"},
                },
            },
        },
        "date_deltas": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["date_a", "date_b", "claimed_val", "unit", "quote"],
                "properties": {
                    "date_a": {"type": "string"},
                    "date_b": {"type": "string"},
                    "claimed_val": {"type": "integer"},
                    "unit": {"type": "string"},
                    "quote": {"type": "string"},
                },
            },
        },
        "ages": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["who", "year", "age", "quote"],
                "properties": {
                    "who": {"type": "string"},
                    "year": {"type": "integer"},
                    "age": {"type": "integer"},
                    "quote": {"type": "string"},
                },
            },
        },
        "attributes": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["who", "trait", "value", "quote"],
                "properties": {
                    "who": {"type": "string"},
                    "trait": {"type": "string"},
                    "value": {"type": "string"},
                    "quote": {"type": "string"},
                },
            },
        },
    },
}

_SYSTEM_PROMPT = (
    "You extract ONLY explicit, literal, verifiable factual claims from a fiction excerpt.\n"
    "Do NOT guess plot holes and NEVER perform mental date arithmetic yourself.\n"
    "Extract ONLY facts directly stated in the text:\n"
    "1. `date_bindings`: ONLY when the text explicitly states a specific scene's concrete calendar date "
    "(`YYYY-MM-DD` or `MM-DD`). For single-day stories use `label='story_today'`; for multi-year novels spanning "
    "different chapters/years, include the chapter/event in the label (e.g. `ch35_carnival`, `waterloo_day`).\n"
    "2. `calendar_anchors`: ONLY when the text explicitly links a date (`YYYY-MM-DD`, `MM-DD`, OR a symbolic label) "
    "to a weekday (`Monday`..`Sunday`). NEVER invent a year unless the year is explicitly stated in the excerpt.\n"
    "3. `date_deltas`: ONLY when the text explicitly states an elapsed duration (`days`, `weeks`, `months`, `years`) "
    "between two explicit dates (`YYYY-MM-DD` or `MM-DD`) or between a stated past date and a symbolic `label`. "
    "NEVER compute a missing end date yourself!\n"
    "4. `ages`: ONLY when the text explicitly states BOTH a specific named character's numeric age AND a numeric year (`YYYY`) "
    "in the same passage/chapter header. Use canonical character names (`who`, e.g. `edmond_dantes`, `natasha_rostova`, `jean_valjean`, `cosette`).\n"
    "5. `attributes`: ONLY explicit permanent identity or physical traits (trait in: `eyes`, `hair`, `handedness`, `scar`, `first_name`, `surname`) "
    "of a specific named character (`who`), with a single simple lowercase value (e.g. `blue`, `black`, `grey`, `blonde`, `left`). "
    "Do NOT extract transient descriptions (e.g. `pale`, `wet`, `disheveled`, `dreamy`) or unnamed people.\n"
    "CRITICAL: Every item MUST include `quote`: an exact, verbatim substring copied directly from the excerpt (>= 15 characters). "
    "If a category has no explicit facts in this excerpt, return []."
)


def _assert_loopback(endpoint: str) -> str:
    parsed = urllib.parse.urlparse(endpoint.strip())
    host = (parsed.hostname or "").strip().lower()
    if host in ("localhost", "127.0.0.1", "::1"):
        return endpoint.strip()
    try:
        if ipaddress.ip_address(host).is_loopback:
            return endpoint.strip()
    except ValueError:
        pass
    raise PermissionError(f"Refusing non-loopback endpoint `{endpoint}`.")


def _norm_ws(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip().lower()


def _quote_grounded(quote: str, chunk_text: str) -> bool:
    q = _norm_ws(quote)
    if len(q) < 12:
        return False
    # Allow straight vs curly quotes/apostrophes differences
    def _unify(s: str) -> str:
        return (
            s.replace("\u2018", "'")
            .replace("\u2019", "'")
            .replace("\u201c", '"')
            .replace("\u201d", '"')
            .replace("\u2014", "--")
            .replace("_", "")
        )
    return _unify(q) in _unify(_norm_ws(chunk_text))


def _slug(s: str) -> str:
    return re.sub(r"[^a-z0-9]+", "_", s.strip().lower()).strip("_")


_PRE_MONTH_RE = re.compile(r"\b(?:January|February|March|April|May|June|July|August|September|October|November|December)\b", re.I)
_PRE_WD_RE = re.compile(r"\b(?:Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday)\b", re.I)
_PRE_YEAR_RE = re.compile(r"\b1[6789]\d\d\b")
_PRE_DAY_RE = re.compile(r"\b(?:\d{1,2}(?:st|nd|rd|th)?|first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|eleventh|twelfth|thirteenth|fourteenth|fifteenth|sixteenth|seventeenth|eighteenth|nineteenth|twentieth|twenty-\w+|thirtieth|thirty-first)\b", re.I)
_PRE_DELTA_RE = re.compile(r"\b(?:\d+|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fourteen|fifteen|sixteen|eighteen|twenty|thirty)\s+(?:days?|weeks?|months?|years?)\s+(?:ago|later|after|before|since|earlier|old|of\s+age)\b", re.I)
_PRE_AGE_RE = re.compile(r"\b(?:years\s+(?:old|of\s+age)|aged\s+(?:\d+|twenty|thirty|forty|fifty|sixty|seventeen|eighteen|nineteen)|at\s+the\s+age\s+of)\b", re.I)
_PRE_TRAIT_RE = re.compile(r"\b(?:blue|brown|grey|gray|green|black|hazel|red|golden|blonde|fair|auburn|white|silver|chestnut|flaxen)\s+(?:eyes|hair|beard)\b", re.I)
_PRE_HEAD_RE = re.compile(r"^\s*(?:CHAPTER|BOOK|VOLUME|PART|EPILOGUE)\b.*$", re.I)


def _is_signal_para(p: str) -> bool:
    has_mon = bool(_PRE_MONTH_RE.search(p))
    has_wd = bool(_PRE_WD_RE.search(p))
    has_yr = bool(_PRE_YEAR_RE.search(p))
    has_day = bool(_PRE_DAY_RE.search(p))
    if has_mon and (has_wd or has_yr or has_day):
        return True
    if has_yr and (_PRE_AGE_RE.search(p) or _PRE_DELTA_RE.search(p) or has_wd):
        return True
    if _PRE_AGE_RE.search(p) or _PRE_TRAIT_RE.search(p):
        return True
    return False


def _window_long_para(p: str) -> str:
    """Keep full short paragraphs; for giant >180-word paragraphs, keep matching sentences +/- 1 neighbor."""
    if len(p.split()) <= 180:
        return p
    sents = re.split(r"(?<=[.!?])\s+", p)
    keep: set[int] = set()
    for i, s in enumerate(sents):
        if _is_signal_para(s):
            keep.update({max(0, i - 1), i, min(len(sents) - 1, i + 1)})
    if not keep:
        return p[:1200]
    return " ".join(sents[i] for i in sorted(keep))


def prefilter_text(text: str) -> tuple[str, dict[str, int]]:
    """Stage 1 deterministic prefilter: retain only date/age/delta/trait-bearing paragraphs + chapter headers."""
    lines = text.splitlines()
    # Group into paragraphs preserving start line
    paras: list[tuple[int, str]] = []
    buf: list[str] = []
    st = 1
    for i, ln in enumerate(lines, 1):
        if not ln.strip():
            if buf:
                paras.append((st, re.sub(r"\s+", " ", " ".join(buf)).strip()))
                buf = []
            continue
        if not buf:
            st = i
        buf.append(ln.strip())
    if buf:
        paras.append((st, re.sub(r"\s+", " ", " ".join(buf)).strip()))

    out: list[str] = []
    cur_head = ""
    emitted_head = ""
    kept_paras = 0
    for st_ln, p in paras:
        if _PRE_HEAD_RE.match(p) and len(p) < 120:
            cur_head = p
            continue
        if _is_signal_para(p):
            if cur_head and cur_head != emitted_head:
                out.append(f"\n=== {cur_head} ===")
                emitted_head = cur_head
            out.append(f"[L{st_ln}] {_window_long_para(p)}")
            kept_paras += 1

    filtered = "\n\n".join(out) + "\n"
    return filtered, {
        "total_words": len(text.split()),
        "kept_words": len(filtered.split()),
        "total_paras": len(paras),
        "kept_paras": kept_paras,
    }


def chunk_text(text: str, *, max_words: int = 2400) -> list[tuple[int, str]]:
    """Split text into paragraph-aligned chunks `(start_line, chunk_str)`."""
    lines = text.splitlines()
    chunks: list[tuple[int, str]] = []
    buf: list[str] = []
    start_line = 1
    words = 0
    for idx, ln in enumerate(lines, 1):
        w = len(ln.split())
        if words >= max_words and not ln.strip():
            chunks.append((start_line, "\n".join(buf)))
            buf = []
            words = 0
            start_line = idx + 1
            continue
        if not buf:
            start_line = idx
        buf.append(ln)
        words += w
    if buf:
        chunks.append((start_line, "\n".join(buf)))
    return chunks


def extract_facts_ollama(
    chunk: str,
    *,
    endpoint: str = DEFAULT_OLLAMA_ENDPOINT,
    model: str = DEFAULT_MODEL,
    timeout: float = 180.0,
) -> dict[str, Any]:
    safe_ep = _assert_loopback(endpoint)
    body = {
        "model": model,
        "messages": [
            {"role": "system", "content": _SYSTEM_PROMPT},
            {"role": "user", "content": f"Extract verbatim-quoted factual claims from this excerpt:\n\n{chunk}"},
        ],
        "stream": False,
        "think": False,
        "format": _FACT_SCHEMA,
        "options": {"temperature": 0.0, "num_ctx": 16384},
    }
    req = urllib.request.Request(
        safe_ep,
        data=json.dumps(body).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        raw = json.loads(resp.read().decode("utf-8"))
    content = str((raw.get("message") or {}).get("content") or "{}").strip()
    return json.loads(content)


def build_verified_directive_markdown(
    chunks: list[tuple[int, str]],
    chunk_facts: list[dict[str, Any]],
    *,
    scope_today_per_chunk: bool = False,
) -> tuple[str, dict[str, int]]:
    out: list[str] = ["# Neuro-Symbolic Verified Fact Stream\n"]
    stats = {"accepted": 0, "rejected_ungrounded": 0}
    valid_date_re = re.compile(r"^(?:\d{4}-)?\d{2}-\d{2}$")
    valid_date_or_sym_re = re.compile(r"^(?:(?:\d{4}-)?\d{2}-\d{2}|[a-z][a-z0-9_]{1,30})$")
    valid_wd = {"monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"}
    valid_units = {"day", "days", "week", "weeks", "month", "months", "year", "years"}

    for idx, ((start_ln, chunk), facts) in enumerate(zip(chunks, chunk_facts), 1):
        t0 = idx * 20
        clip_lines: list[str] = [f"<!-- @clip chunk_{idx:03d} [{t0}..{t0 + 10}] @ Chunk_{idx} -->"]
        has_ops = False
        scope_lbl = lambda lbl: f"chunk_{idx:03d}_today" if (scope_today_per_chunk and lbl == "story_today") else lbl

        for item in facts.get("date_bindings") or []:
            lbl = scope_lbl(_slug(str(item.get("label") or "")))
            d = str(item.get("date") or "").strip()
            q = str(item.get("quote") or "").strip()
            if not lbl or not valid_date_re.match(d):
                continue
            if not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            clip_lines.append(f"<!-- @date_bind {lbl} = {d} -->")
            clip_lines.append(f"> [src~L{start_ln}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        for item in facts.get("calendar_anchors") or []:
            d = scope_lbl(str(item.get("date") or "").strip())
            wd = str(item.get("weekday") or "").strip()
            q = str(item.get("quote") or "").strip()
            if not valid_date_or_sym_re.match(d) or wd.lower() not in valid_wd:
                continue
            if not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            clip_lines.append(f"<!-- @calendar_anchor {d} = {wd.capitalize()} -->")
            clip_lines.append(f"> [src~L{start_ln}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        for item in facts.get("date_deltas") or []:
            da = scope_lbl(str(item.get("date_a") or "").strip())
            db = scope_lbl(str(item.get("date_b") or "").strip())
            unit = str(item.get("unit") or "").strip().lower()
            q = str(item.get("quote") or "").strip()
            try:
                val = int(item.get("claimed_val"))
            except (TypeError, ValueError):
                continue
            if not valid_date_or_sym_re.match(da) or not valid_date_or_sym_re.match(db) or da == db or unit not in valid_units:
                continue
            if not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            clip_lines.append(f"<!-- @date_delta {da} -> {db} == {val} {unit} -->")
            clip_lines.append(f"> [src~L{start_ln}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        for item in facts.get("ages") or []:
            who = _slug(str(item.get("who") or ""))
            q = str(item.get("quote") or "").strip()
            try:
                yr = int(item.get("year"))
                ag = int(item.get("age"))
            except (TypeError, ValueError):
                continue
            if not who or not (1000 <= yr <= 3000) or not (0 <= ag <= 150):
                continue
            if not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            clip_lines.append(f"<!-- @age {who} @ {yr} = {ag} -->")
            clip_lines.append(f"> [src~L{start_ln}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        for item in facts.get("attributes") or []:
            who = _slug(str(item.get("who") or ""))
            tr = _slug(str(item.get("trait") or ""))
            val = _slug(str(item.get("value") or ""))
            q = str(item.get("quote") or "").strip()
            if not who or not tr or not val:
                continue
            if not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            clip_lines.append(f"<!-- @attr {who}.{tr} = {val} -->")
            clip_lines.append(f"> [src~L{start_ln}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        if has_ops:
            clip_lines.append("<!-- @scene_break -->\n")
            out.append("\n".join(clip_lines))

    return "\n".join(out) + "\n", stats


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Neuro-symbolic continuity discovery scanner (local LLM + novelc Rust solver).")
    ap.add_argument("input", help="Path to raw .txt or .md novel/story.")
    ap.add_argument("--start-marker", default="", help="Optional substring to begin scanning from.")
    ap.add_argument("--end-marker", default="", help="Optional substring to stop scanning at.")
    ap.add_argument("--max-words", type=int, default=2400, help="Words per extraction window.")
    ap.add_argument("--max-chunks", type=int, default=0, help="Optional cap on chunks processed (0 = all).")
    ap.add_argument("--prefilter", action="store_true", help="Stage 1 deterministic prefilter (compress 500k-word epics 10-30x before LLM extraction).")
    ap.add_argument("--model", default=DEFAULT_MODEL, help=f"Loopback Ollama model (default: {DEFAULT_MODEL}).")
    ap.add_argument("--endpoint", default=DEFAULT_OLLAMA_ENDPOINT)
    ap.add_argument("--out", default="", help="Output verified .novelc.md path.")
    ns = ap.parse_args(argv)

    in_path = pathlib.Path(ns.input).expanduser().resolve()
    text = in_path.read_text(encoding="utf-8", errors="replace")
    if ns.start_marker:
        si = text.find(ns.start_marker)
        if si >= 0:
            text = text[si:]
    if ns.end_marker:
        ei = text.find(ns.end_marker)
        if ei > 0:
            text = text[:ei]

    if ns.prefilter:
        # Strip Project Gutenberg boilerplate if present
        g_s = text.find("*** START OF")
        g_e = text.find("*** END OF")
        if g_s >= 0 and g_e > g_s:
            text = text[g_s:g_e]
        text, pstats = prefilter_text(text)
        ratio = pstats["total_words"] / max(1, pstats["kept_words"])
        print(
            f"Stage 1 prefilter: {pstats['total_words']:,}w -> {pstats['kept_words']:,}w "
            f"({pstats['kept_paras']}/{pstats['total_paras']} paras, {ratio:.1f}x compression)"
        )

    chunks = chunk_text(text, max_words=ns.max_words)
    if ns.max_chunks > 0:
        chunks = chunks[: ns.max_chunks]

    print(f"Scanning {in_path.name}: {len(text.split()):,} words across {len(chunks)} chunk(s) using {ns.model}...")
    all_facts: list[dict[str, Any]] = []
    t0 = time.perf_counter()
    for i, (_ln, ch) in enumerate(chunks, 1):
        tc0 = time.perf_counter()
        facts = extract_facts_ollama(ch, endpoint=ns.endpoint, model=ns.model)
        all_facts.append(facts)
        n_raw = sum(len(facts.get(k) or []) for k in ("date_bindings", "calendar_anchors", "date_deltas", "ages", "attributes"))
        print(f"  chunk {i}/{len(chunks)}: {n_raw} candidate fact(s) in {time.perf_counter() - tc0:.1f}s")

    md, stats = build_verified_directive_markdown(chunks, all_facts, scope_today_per_chunk=ns.prefilter)
    out_path = pathlib.Path(ns.out).expanduser().resolve() if ns.out else in_path.with_suffix(".discovered.novelc.md")
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(md, encoding="utf-8")
    print(
        f"Grounding gate: accepted={stats['accepted']}, rejected_ungrounded={stats['rejected_ungrounded']} "
        f"(total extract={time.perf_counter() - t0:.1f}s)"
    )

    repo_root = pathlib.Path(__file__).resolve().parents[1]
    novelc_bin = repo_root / "target" / "release" / "novelc"
    if not novelc_bin.is_file():
        subprocess.run(["cargo", "build", "--release", "-p", "novelc", "-q"], cwd=str(repo_root), check=True)

    proc = subprocess.run([str(novelc_bin), "timeline", str(out_path)], cwd=str(repo_root), check=False)
    return proc.returncode


if __name__ == "__main__":
    raise SystemExit(main())
