#!/usr/bin/env python3
"""
Deterministic-First, LLM-Secondary Continuity Scanner (`adapters/discover_anomalies.py`).

Modeled on the corpus-atlas Tier-1/Tier-2 architecture:
  - Tier 1 (DEFAULT, zero-LLM, milliseconds per 500k-word novel): runs a full-book
    deterministic scan (`adapters/deterministic_scan.py`) for calendar anchors,
    date deltas, linear age progression, immutable traits, named deaths,
    instance-qualified physical ownership, scene co-presence, and diary/note
    disclosures, then solves global cross-chapter constraints via `novelc timeline`.
  - Tier 2a (`--llm-verify`, opt-in): sends ONLY the 1-2 conflicting source
    paragraphs behind each flagged diagnostic to loopback Ollama (e.g. `gemma4:31b`,
    `think=False`) to verify whether it is a true continuity error vs. a flashback,
    quoted document, figurative expression, or entity collision.
  - Tier 2b (`--llm-enrich`, opt-in): runs chunked loopback Ollama extraction with
    a strict verbatim-substring grounding gate for implicit semantics (oblique
    transfers, unnamed setups, implicit reveals/knowledge references).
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

_ADAPTER_DIR = pathlib.Path(__file__).resolve().parent
if str(_ADAPTER_DIR) not in sys.path:
    sys.path.insert(0, str(_ADAPTER_DIR))

import deterministic_scan as det_scan  # noqa: E402

DEFAULT_OLLAMA_ENDPOINT = "http://127.0.0.1:11434/api/chat"
DEFAULT_MODEL = "gemma4:31b"

_PROVENANCE_SCHEMA: dict[str, Any] = {
    "type": "object",
    "required": ["deaths", "reveals", "disclosures", "knowledge_refs"],
    "properties": {
        "deaths": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["who", "quote"],
                "properties": {
                    "who": {"type": "string"},
                    "quote": {"type": "string"},
                },
            },
        },
        "reveals": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["fact", "witnesses", "quote"],
                "properties": {
                    "fact": {"type": "string"},
                    "witnesses": {"type": "array", "items": {"type": "string"}},
                    "quote": {"type": "string"},
                },
            },
        },
        "disclosures": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["from", "to", "fact", "quote"],
                "properties": {
                    "from": {"type": "string"},
                    "to": {"type": "array", "items": {"type": "string"}},
                    "fact": {"type": "string"},
                    "quote": {"type": "string"},
                },
            },
        },
        "knowledge_refs": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["who", "fact", "quote"],
                "properties": {
                    "who": {"type": "string"},
                    "fact": {"type": "string"},
                    "quote": {"type": "string"},
                },
            },
        },
    },
}

_PROVENANCE_SYSTEM_PROMPT = (
    "You extract ONLY explicit information-flow and mortality facts from a fiction excerpt.\n"
    "Reuse exact canonical snake_case IDs from the SYMBOL TABLE for already-seen characters and facts.\n"
    "1. `deaths`: ONLY when a specific NAMED character literally dies in this excerpt (the character's name must appear in the quote).\n"
    "2. `reveals`: ONLY major plot secrets/discoveries revealed or witnessed in this excerpt (`fact` = descriptive snake_case slug, `witnesses` = characters directly present).\n"
    "3. `disclosures`: ONLY explicit letters, diaries, conversations, or note-sharing where `from` tells `to` about `fact` (use `fact='ALL_NOTES'` when sharing full diaries/journals).\n"
    "4. `knowledge_refs`: ONLY when a character `who` explicitly mentions, acts on, or relies on a specific secret `fact` from the SYMBOL TABLE.\n"
    "CRITICAL: Every item MUST include `quote`: an exact verbatim substring (>= 15 chars) from the excerpt. Keep concise (<= 10 events/chunk)."
)

_GENERIC_CLASS_NOUNS = frozenset({
    "letter", "letters", "key", "keys", "paper", "papers", "note_paper", "notepaper",
    "note", "notes", "crucifix", "box", "boxes", "ring", "knife", "gun", "pistol",
    "revolver", "book", "journal", "diary", "document", "documents", "coin", "coins",
    "vial", "bottle", "envelope", "packet", "bag", "chest", "portrait", "picture",
    "photograph", "watch", "card", "receipt", "telegram", "memorandum",
})

_OWNERSHIP_SCHEMA: dict[str, Any] = {
    "type": "object",
    "required": ["item_events", "mortality_events", "liveness_events", "epistemic_events"],
    "properties": {
        "item_events": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["kind", "actor", "to_actor", "item", "quote"],
                "properties": {
                    "kind": {"type": "string", "enum": ["hold", "transfer", "use", "borrow_read", "destroy"]},
                    "actor": {"type": "string"},
                    "to_actor": {"type": "string"},
                    "item": {"type": "string"},
                    "quote": {"type": "string"},
                },
            },
        },
        "mortality_events": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["kind", "who", "quote"],
                "properties": {
                    "kind": {"type": "string", "enum": ["die", "act"]},
                    "who": {"type": "string"},
                    "quote": {"type": "string"},
                },
            },
        },
        "liveness_events": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["kind", "actor", "setup", "quote"],
                "properties": {
                    "kind": {"type": "string", "enum": ["foreshadow", "fire", "dismiss"]},
                    "actor": {"type": "string"},
                    "setup": {"type": "string"},
                    "quote": {"type": "string"},
                },
            },
        },
        "epistemic_events": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["kind", "who", "prop", "modality", "quote"],
                "properties": {
                    "kind": {"type": "string", "enum": ["claim", "upgrade", "rely"]},
                    "who": {"type": "string"},
                    "prop": {"type": "string"},
                    "modality": {
                        "type": "string",
                        "enum": ["observed", "told", "inferred", "unreliable", "reader_only"],
                    },
                    "quote": {"type": "string"},
                },
            },
        },
    },
}

_OWNERSHIP_SYSTEM_PROMPT = (
    "You extract ONLY explicit, literal, plot-significant resource, mortality, promise/setup, and secret events from fiction.\n"
    "Do NOT guess plot holes. Reuse exact canonical snake_case IDs from the provided SYMBOL TABLE whenever referring to an already-seen entity.\n"
    "1. `item_events`: ONLY unique, plot-significant physical objects. ALWAYS qualify item IDs with owner/origin/modifier "
    "(e.g. `bistritz_peasant_crucifix`, `van_helsing_gold_crucifix`, `lucy_breast_memorandum`, `carfax_chapel_key`) — "
    "NEVER use bare generic class nouns like `crucifix`, `letter`, `note_paper`, `key`, `box`, `paper`, `ring`, `book`! "
    "Ignore mundane generic props (chairs, doors, tea, coats). "
    "`kind='hold'` when `actor` first acquires/takes/picks up `item`; `kind='transfer'` when `actor` hands/gives/mails `item` to `to_actor`; "
    "`kind='use'` when `actor` exclusively wields/fires/unlocks/spends `item` (must own it); `kind='borrow_read'` when `actor` merely reads/inspects an item held by someone else (shared `&Item` borrow); `kind='destroy'` when `actor` burns/smashes/destroys `item` permanently.\n"
    "2. `mortality_events`: `kind='die'` ONLY when a specific NAMED character literally dies in this excerpt (never metaphors, unnamed people, or past historical figures; NEVER recycle a different dead character's ID from the symbol table for an unnamed 'he/she died'!). "
    "`kind='act'` ONLY when a named character actively speaks or acts in person in this excerpt (especially if previously dead or major cast).\n"
    "3. `liveness_events`: `kind='foreshadow'` ONLY for explicit vows, oaths, specific mysteries, or ominous setups planted to be paid off later; "
    "`kind='fire'` when paid off/fulfilled by `actor`; `kind='dismiss'` when explicitly abandoned/resolved.\n"
    "4. `epistemic_events`: `kind='claim'` when `who` learns/suspects a specific plot secret (`modality`: `observed`/`told` if confirmed, `inferred`/`unreliable` if guessed/unverified, `reader_only` if known only to reader); "
    "`kind='upgrade'` when later confirmed (`observed`/`told`); `kind='rely'` ONLY when `who` takes a concrete decision/action based on `prop`.\n"
    "CRITICAL: Every item MUST include `quote`: an exact, verbatim substring copied directly from the excerpt (>= 15 chars). Keep output concise (at most 12 highest-signal events per chunk)."
)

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
    active_year = ""
    kept_paras = 0
    for st_ln, p in paras:
        if _PRE_HEAD_RE.match(p) and len(p) < 120:
            cur_head = p
            myh = _PRE_YEAR_RE.search(p)
            if myh:
                active_year = myh.group(0)
            continue
        my = _PRE_YEAR_RE.findall(p)
        if my:
            active_year = my[-1]
        if _is_signal_para(p):
            if cur_head and cur_head != emitted_head:
                out.append(f"\n=== {cur_head} ===")
                emitted_head = cur_head
            yr_tag = f" | active_year={active_year}" if active_year else ""
            out.append(f"[L{st_ln}{yr_tag}] {_window_long_para(p)}")
            kept_paras += 1

    filtered = "\n\n".join(out) + "\n"
    return filtered, {
        "total_words": len(text.split()),
        "kept_words": len(filtered.split()),
        "total_paras": len(paras),
        "kept_paras": kept_paras,
    }


_OWN_ITEM_RE = re.compile(
    r"\b(?:letter|journal|diary|key|ring|will|testament|pistol|revolver|knife|dagger|sword|rifle|gun|"
    r"crucifix|garlic|stake|memorandum|telegram|photograph|portrait|picture|locket|diamond|jewel|vial|poison|"
    r"notebook|document|paper|manuscript|chest|casket|box|seal|passport|banknote|cheque|check|bill|packet|envelope)\b",
    re.I,
)
_OWN_ACTION_RE = re.compile(
    r"\b(?:gave|handed|sent|mailed|delivered|took|seized|stole|pocketed|drew|unlocked|opened|burned|destroyed|smashed|broke|"
    r"hid|buried|locked|read|wrote|signed|found|dropped|lost|returned|kept|carried|wore|fired|shot|stabbed)\b",
    re.I,
)
_OWN_MORTALITY_RE = re.compile(
    r"\b(?:died|dead|death|killed|murdered|slain|corpse|funeral|buried|grave|coffin|perished|expired|suicide|hanged|beheaded|staked)\b",
    re.I,
)
_OWN_SETUP_RE = re.compile(
    r"\b(?:swear|swore|vow|vowed|oath|promise|promised|secret|mystery|prophecy|curse|warning|revenge|vengeance|confess|confessed|discovered|suspected)\b",
    re.I,
)


def _is_ownership_signal_para(p: str) -> bool:
    if _OWN_MORTALITY_RE.search(p):
        return True
    if _OWN_ITEM_RE.search(p) and _OWN_ACTION_RE.search(p):
        return True
    if _OWN_SETUP_RE.search(p):
        return True
    return False


def prefilter_ownership_text(text: str) -> tuple[str, dict[str, int]]:
    """Stage 1 prefilter for ownership, mortality, promise/setup liveness, and secret flows."""
    lines = text.splitlines()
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
        if _is_ownership_signal_para(p):
            if cur_head and cur_head != emitted_head:
                out.append(f"\n=== {cur_head} ===")
                emitted_head = cur_head
            if len(p.split()) > 160:
                sents = re.split(r"(?<=[.!?])\s+", p)
                keep: set[int] = set()
                for si, s in enumerate(sents):
                    if _is_ownership_signal_para(s):
                        keep.update({max(0, si - 1), si, min(len(sents) - 1, si + 1)})
                snippet = " ".join(sents[si] for si in sorted(keep)) if keep else p[:1000]
            else:
                snippet = p
            out.append(f"[L{st_ln}] {snippet}")
            kept_paras += 1

    filtered = "\n\n".join(out) + "\n"
    return filtered, {
        "total_words": len(text.split()),
        "kept_words": len(filtered.split()),
        "total_paras": len(paras),
        "kept_paras": kept_paras,
    }


def extract_ownership_ollama(
    chunk: str,
    symbol_table: dict[str, list[str]],
    *,
    endpoint: str = DEFAULT_OLLAMA_ENDPOINT,
    model: str = DEFAULT_MODEL,
    timeout: float = 180.0,
) -> dict[str, Any]:
    safe_ep = _assert_loopback(endpoint)
    sym_summary = (
        f"CURRENT SYMBOL TABLE (reuse these exact snake_case IDs when referring to existing entities):\n"
        f"- characters: {', '.join(symbol_table['characters'][-40:]) or '(none yet)'}\n"
        f"- dead_characters: {', '.join(symbol_table['dead'][-20:]) or '(none yet)'}\n"
        f"- items: {', '.join(symbol_table['items'][-40:]) or '(none yet)'}\n"
        f"- setups: {', '.join(symbol_table['setups'][-30:]) or '(none yet)'}\n"
        f"- secrets: {', '.join(symbol_table['secrets'][-30:]) or '(none yet)'}\n\n"
    )
    body = {
        "model": model,
        "messages": [
            {"role": "system", "content": _OWNERSHIP_SYSTEM_PROMPT},
            {"role": "user", "content": f"{sym_summary}Extract verbatim-quoted events from this excerpt:\n\n{chunk}"},
        ],
        "stream": False,
        "think": False,
        "format": _OWNERSHIP_SCHEMA,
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
    parsed = json.loads(content)
    if parsed.get("verdict") == "CONFIRMED":
        parsed["category"] = "true_contradiction"
    return parsed


def build_verified_ownership_markdown(
    chunks: list[tuple[int, str]],
    chunk_events: list[dict[str, Any]],
) -> tuple[str, dict[str, int]]:
    out: list[str] = ["# Neuro-Symbolic Verified Ownership, Mortality, Liveness & Epistemic Stream\n"]
    stats = {"accepted": 0, "rejected_ungrounded": 0}
    valid_mod = {"observed", "told", "inferred", "unreliable", "reader_only"}
    all_actors: list[str] = []
    seen_actors: set[str] = set()

    def _reg_actor(a: str) -> None:
        if a and a not in seen_actors:
            seen_actors.add(a)
            all_actors.append(a)

    clip_blocks: list[str] = []
    for idx, ((start_ln, chunk), evs) in enumerate(zip(chunks, chunk_events), 1):
        t0 = idx * 20
        clip_lines: list[str] = [f"<!-- @clip chunk_{idx:03d} [{t0}..{t0 + 10}] @ Chunk_{idx} -->"]
        has_ops = False

        for it in evs.get("item_events") or []:
            kind = str(it.get("kind") or "").strip().lower()
            actor = _slug(str(it.get("actor") or ""))
            to_actor = _slug(str(it.get("to_actor") or ""))
            item = _slug(str(it.get("item") or ""))
            q = str(it.get("quote") or "").strip()
            if not actor or not item or item in _GENERIC_CLASS_NOUNS:
                continue
            if not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            _reg_actor(actor)
            if kind == "hold":
                clip_lines.append(f"<!-- @hold {actor}: {item} -->")
            elif kind == "transfer" and to_actor and to_actor != actor:
                _reg_actor(to_actor)
                clip_lines.append(f"<!-- @transfer {item}: {actor} -> {to_actor} -->")
            elif kind == "use":
                clip_lines.append(f"<!-- @use {actor}: {item} -->")
            elif kind == "borrow_read":
                clip_lines.append(f"<!-- @borrow_read {actor}: {item} -->")
            elif kind == "destroy":
                clip_lines.append(f"<!-- @destroy {actor}: {item} -->")
            else:
                continue
            clip_lines.append(f"> [src~L{_resolve_orig_line(chunk, q, start_ln)}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        for mv in evs.get("mortality_events") or []:
            kind = str(mv.get("kind") or "").strip().lower()
            who = _slug(str(mv.get("who") or ""))
            q = str(mv.get("quote") or "").strip()
            if not who:
                continue
            if not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            _reg_actor(who)
            if kind == "die":
                # Guard against LLM recycling an unrelated character's ID for an unnamed pronoun death
                tokens = [t for t in who.split("_") if len(t) >= 3]
                q_low = _norm_ws(q)
                if tokens and not any(t in q_low for t in tokens):
                    stats["rejected_ungrounded"] += 1
                    continue
                clip_lines.append(f"<!-- @die {who} -->")
            elif kind == "act":
                clip_lines.append(f"<!-- @present {who} -->")
            else:
                continue
            clip_lines.append(f"> [src~L{_resolve_orig_line(chunk, q, start_ln)}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        for lv in evs.get("liveness_events") or []:
            kind = str(lv.get("kind") or "").strip().lower()
            actor = _slug(str(lv.get("actor") or ""))
            setup = _slug(str(lv.get("setup") or ""))
            q = str(lv.get("quote") or "").strip()
            if not setup:
                continue
            if not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            if kind == "foreshadow":
                clip_lines.append(f"<!-- @foreshadow {setup} -->")
            elif kind == "fire" and actor:
                _reg_actor(actor)
                clip_lines.append(f"<!-- @fire {actor} -> {setup} -->")
            elif kind == "dismiss":
                clip_lines.append(f"<!-- @dismiss {setup} -->")
            else:
                continue
            clip_lines.append(f"> [src~L{_resolve_orig_line(chunk, q, start_ln)}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        for ep in evs.get("epistemic_events") or []:
            kind = str(ep.get("kind") or "").strip().lower()
            who = _slug(str(ep.get("who") or ""))
            prop = _slug(str(ep.get("prop") or ""))
            mod = str(ep.get("modality") or "observed").strip().lower()
            q = str(ep.get("quote") or "").strip()
            if not who or not prop or mod not in valid_mod:
                continue
            if not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            _reg_actor(who)
            if kind == "claim":
                clip_lines.append(f"<!-- @claim {who}: {prop} [{mod}] -->")
            elif kind == "upgrade":
                clip_lines.append(f"<!-- @upgrade {who}: {prop} [{mod}] -->")
            elif kind == "rely":
                clip_lines.append(f"<!-- @rely {who}: {prop} -->")
            else:
                continue
            clip_lines.append(f"> [src~L{_resolve_orig_line(chunk, q, start_ln)}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        if has_ops:
            clip_lines.append("<!-- @scene_break -->\n")
            clip_blocks.append("\n".join(clip_lines))

    if all_actors:
        out.append(f"<!-- @cast {', '.join(all_actors)} -->\n")
    out.extend(clip_blocks)
    return "\n".join(out) + "\n", stats


def extract_provenance_ollama(
    chunk: str,
    symbol_table: dict[str, list[str]],
    *,
    endpoint: str = DEFAULT_OLLAMA_ENDPOINT,
    model: str = DEFAULT_MODEL,
    timeout: float = 180.0,
) -> dict[str, Any]:
    safe_ep = _assert_loopback(endpoint)
    sym_summary = (
        f"CURRENT SYMBOL TABLE (reuse these exact snake_case IDs):\n"
        f"- characters: {', '.join(symbol_table['characters'][-40:]) or '(none yet)'}\n"
        f"- facts: {', '.join(symbol_table['facts'][-40:]) or '(none yet)'}\n\n"
    )
    body = {
        "model": model,
        "messages": [
            {"role": "system", "content": _PROVENANCE_SYSTEM_PROMPT},
            {"role": "user", "content": f"{sym_summary}Extract verbatim-quoted provenance events:\n\n{chunk}"},
        ],
        "stream": False,
        "think": False,
        "format": _PROVENANCE_SCHEMA,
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
    parsed = json.loads(content)
    if parsed.get("verdict") == "CONFIRMED":
        parsed["category"] = "true_contradiction"
    return parsed


def scan_post_death_appearances(
    full_text: str,
    confirmed_deaths: list[tuple[str, int, str]],
) -> list[dict[str, Any]]:
    """Deterministic full-book scan across ALL remaining paragraphs after each confirmed death
    to catch post-death dialogue/action (use-after-free) even in un-prefiltered mundane scenes."""
    lines = full_text.splitlines()
    findings: list[dict[str, Any]] = []
    speech_verbs = r"(?:said|asked|replied|answered|cried|whispered|murmured|exclaimed|returned|walked|entered|smiled|opened|laughed)"
    past_ctx = re.compile(r"\b(?:had|used\s+to|remembered|recalled|before\s+his\s+death|before\s+her\s+death|ghost|dream|vision)\b", re.I)

    for who_slug, death_line, _q in confirmed_deaths:
        tokens = [t for t in who_slug.split("_") if len(t) >= 4]
        if not tokens:
            continue
        name_pat = "|".join(re.escape(t.capitalize()) for t in tokens)
        act_re = re.compile(
            rf'(?:["\u201c][^"\u201d]{{3,220}}["\u201d]\s*,?\s*(?:{speech_verbs}\s+)?(?:{name_pat})\b|\b(?:{name_pat})\s+{speech_verbs}\b)'
        )
        # Skip 40 lines right after death (funeral/reaction scene)
        for ln_no in range(min(len(lines), death_line + 40), len(lines)):
            ln = lines[ln_no]
            if act_re.search(ln) and not past_ctx.search(ln):
                findings.append({
                    "who": who_slug,
                    "death_line": death_line,
                    "reappear_line": ln_no + 1,
                    "snippet": ln.strip()[:140],
                })
                break
    return findings


def build_verified_provenance_markdown(
    chunks: list[tuple[int, str]],
    chunk_events: list[dict[str, Any]],
) -> tuple[str, dict[str, int], list[tuple[str, int, str]]]:
    out: list[str] = ["# Neuro-Symbolic Verified Information-Flow Provenance Stream\n"]
    stats = {"accepted": 0, "rejected_ungrounded": 0}
    confirmed_deaths: list[tuple[str, int, str]] = []
    seen_dead: set[str] = set()

    for idx, ((start_ln, chunk), evs) in enumerate(zip(chunks, chunk_events), 1):
        t0 = idx * 20
        clip_lines: list[str] = [f"<!-- @clip chunk_{idx:03d} [{t0}..{t0 + 10}] @ Chunk_{idx} -->"]
        has_ops = False

        for d in evs.get("deaths") or []:
            who = _slug(str(d.get("who") or ""))
            q = str(d.get("quote") or "").strip()
            if not who or not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            tokens = [t for t in who.split("_") if len(t) >= 3]
            if tokens and not any(t in _norm_ws(q) for t in tokens):
                stats["rejected_ungrounded"] += 1
                continue
            clip_lines.append(f"<!-- @die {who} -->")
            clip_lines.append(f"> [src~L{start_ln}] {q[:140]}")
            if who not in seen_dead:
                seen_dead.add(who)
                confirmed_deaths.append((who, start_ln, q))
            stats["accepted"] += 1
            has_ops = True

        for r in evs.get("reveals") or []:
            fact = _slug(str(r.get("fact") or ""))
            wits = [_slug(str(w)) for w in (r.get("witnesses") or []) if _slug(str(w))]
            q = str(r.get("quote") or "").strip()
            if not fact or not wits or not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            clip_lines.append(f"<!-- @reveal {fact}: {', '.join(wits)} -->")
            clip_lines.append(f"> [src~L{start_ln}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        for disc in evs.get("disclosures") or []:
            frm = _slug(str(disc.get("from") or ""))
            tos = [_slug(str(w)) for w in (disc.get("to") or []) if _slug(str(w))]
            fact_raw = str(disc.get("fact") or "").strip()
            q = str(disc.get("quote") or "").strip()
            if not frm or not tos or not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            if fact_raw.upper() == "ALL_NOTES":
                clip_lines.append(f"<!-- @share_notes {frm} -> {', '.join(tos)} -->")
            else:
                fact = _slug(fact_raw)
                if not fact:
                    continue
                clip_lines.append(f"<!-- @tell_fact {frm} -> {', '.join(tos)}: {fact} -->")
            clip_lines.append(f"> [src~L{start_ln}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        for kr in evs.get("knowledge_refs") or []:
            who = _slug(str(kr.get("who") or ""))
            fact = _slug(str(kr.get("fact") or ""))
            q = str(kr.get("quote") or "").strip()
            if not who or not fact or not _quote_grounded(q, chunk):
                stats["rejected_ungrounded"] += 1
                continue
            clip_lines.append(f"<!-- @know_ref {who}: {fact} -->")
            clip_lines.append(f"> [src~L{start_ln}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        if has_ops:
            clip_lines.append("<!-- @scene_break -->\n")
            out.append("\n".join(clip_lines))

    return "\n".join(out) + "\n", stats, confirmed_deaths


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
    parsed = json.loads(content)
    if parsed.get("verdict") == "CONFIRMED":
        parsed["category"] = "true_contradiction"
    return parsed


def _resolve_orig_line(chunk: str, quote: str, fallback_ln: int) -> int:
    """If `chunk` is prefiltered with `[L12345]` paragraph tags, resolve the original book line for `quote`."""
    q_norm = _norm_ws(quote)[:40]
    if q_norm:
        pos = _norm_ws(chunk).find(q_norm)
        if pos >= 0:
            # Map back to last `[L\d+` marker before matching quote in raw chunk
            approx_raw = chunk[: min(len(chunk), int(pos * 1.15) + 200)]
            tags = re.findall(r"\[L(\d+)(?:\s*\||\])", approx_raw)
            if tags:
                return int(tags[-1])
    first_tag = re.search(r"\[L(\d+)(?:\s*\||\])", chunk)
    return int(first_tag.group(1)) if first_tag else fallback_ln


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
            clip_lines.append(f"> [src~L{_resolve_orig_line(chunk, q, start_ln)}] {q[:140]}")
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
            clip_lines.append(f"> [src~L{_resolve_orig_line(chunk, q, start_ln)}] {q[:140]}")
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
            clip_lines.append(f"> [src~L{_resolve_orig_line(chunk, q, start_ln)}] {q[:140]}")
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
            clip_lines.append(f"> [src~L{_resolve_orig_line(chunk, q, start_ln)}] {q[:140]}")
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
            clip_lines.append(f"> [src~L{_resolve_orig_line(chunk, q, start_ln)}] {q[:140]}")
            stats["accepted"] += 1
            has_ops = True

        if has_ops:
            clip_lines.append("<!-- @scene_break -->\n")
            out.append("\n".join(clip_lines))

    return "\n".join(out) + "\n", stats


_VERIFY_SCHEMA: dict[str, Any] = {
    "type": "object",
    "required": ["verdict", "category", "reason"],
    "properties": {
        "verdict": {"type": "string", "enum": ["CONFIRMED", "FALSE_POSITIVE", "UNCERTAIN"]},
        "category": {
            "type": "string",
            "enum": [
                "true_contradiction",
                "flashback_or_history",
                "quoted_or_hypothetical",
                "different_entity",
                "figurative_or_metaphor",
                "extractor_parse_error",
                "other",
            ],
        },
        "reason": {"type": "string"},
    },
}

_VERIFY_SYSTEM_PROMPT = (
    "You are an objective editorial continuity verifier auditing a single diagnostic emitted by a formal static analyzer (`novelc`).\n"
    "You are given the analyzer's diagnostic AND the exact surrounding raw-text passages from the source book.\n"
    "Decide strictly from the provided source passages whether the diagnostic is:\n"
    "  - `CONFIRMED`: the source text genuinely asserts the conflicting facts (e.g., an impossible weekday for a date, a wrong elapsed month count, a character acting alive after dying, a real attribute flip, or using an item after transferring/destroying it).\n"
    "  - `FALSE_POSITIVE`: the extractor misread context (e.g., historical flashback/backstory year, quoted letter or hypothetical 'if he died', two different characters sharing a name, figurative speech, or a regex parsing artifact).\n"
    "  - `UNCERTAIN`: the excerpt lacks enough context to decide.\n"
    "When `verdict` is `CONFIRMED`, `category` MUST be `true_contradiction`.\n"
    "Output ONLY JSON matching the schema. Cite the exact phrasing in `reason` (1-2 concise sentences)."
)


def _extract_source_window(raw_lines: list[str], line_no: int, radius: int = 6, max_chars: int = 1800) -> str:
    if line_no <= 0 or not raw_lines:
        return ""
    lo = max(0, line_no - 1 - radius)
    hi = min(len(raw_lines), line_no - 1 + radius + 1)
    chunk: list[str] = []
    for i in range(lo, hi):
        ln_txt = raw_lines[i]
        if len(ln_txt) > 500:
            ln_txt = ln_txt[:500] + " ...[truncated]"
        chunk.append(f"L{i + 1}: {ln_txt}")
    out = "\n".join(chunk)
    return out[:max_chars]


def _find_md_provenance_lines(md_lines: list[str], diag: dict[str, Any]) -> list[int]:
    """Resolve `[src~L...]` or `[src~<book>:L...]` source line numbers for a `novelc timeline --json` diagnostic."""
    found: list[int] = []
    md_line = int(diag.get("md_line") or 0)
    src_re = re.compile(r"\[src~(?:[^:\]]+:)?L(\d+)\]")

    def _add_near(idx_1based: int) -> None:
        for off in (0, 1, 2, -1):
            k = idx_1based - 1 + off
            if 0 <= k < len(md_lines):
                m = src_re.search(md_lines[k])
                if m:
                    ln = int(m.group(1))
                    if ln not in found:
                        found.append(ln)
                    return

    if md_line > 0:
        _add_near(md_line)

    # First check explicit `(L<md_line>)` back-references emitted in `detail` (e.g. `Death occurred in clip ch_186 (L718)`)
    detail = str(diag.get("detail") or "") + " " + str(diag.get("message") or "")
    for ref_m in re.finditer(r"\(L(\d+)\)", detail):
        ref_md_ln = int(ref_m.group(1))
        if ref_md_ln != md_line:
            _add_near(ref_md_ln)
        if len(found) >= 3:
            return found[:3]

    # Fallback: locate any referenced earlier clip/date token in `detail`
    for token in re.findall(r"\b(?:ch_\d{3}|chunk_\d{3}|\d{4}-\d{2}-\d{2}|\d{2}-\d{2})\b", detail):
        for idx, ln_txt in enumerate(md_lines, 1):
            if idx == md_line:
                continue
            if token in ln_txt and "<!-- @" in ln_txt:
                _add_near(idx)
                break
        if len(found) >= 2:
            break

    return found[:3]


def verify_diagnostic_ollama(
    diag_title: str,
    diag_detail: str,
    passages: list[tuple[int, str]],
    *,
    endpoint: str = DEFAULT_OLLAMA_ENDPOINT,
    model: str = DEFAULT_MODEL,
    timeout: float = 120.0,
) -> dict[str, Any]:
    safe_ep = _assert_loopback(endpoint)
    ctx_blocks = [
        f"--- SOURCE PASSAGE AROUND LINE {ln} ---\n{txt}"
        for ln, txt in passages
        if txt.strip()
    ]
    user_msg = (
        f"DIAGNOSTIC: {diag_title}\n"
        f"DETAIL: {diag_detail}\n\n"
        + ("\n\n".join(ctx_blocks) if ctx_blocks else "(no source passage located)")
    )
    body = {
        "model": model,
        "messages": [
            {"role": "system", "content": _VERIFY_SYSTEM_PROMPT},
            {"role": "user", "content": user_msg},
        ],
        "stream": False,
        "think": False,
        "format": _VERIFY_SCHEMA,
        "options": {"temperature": 0.0, "num_ctx": 8192},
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
    parsed = json.loads(content)
    if parsed.get("verdict") == "CONFIRMED":
        parsed["category"] = "true_contradiction"
    return parsed


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Deterministic-first, LLM-secondary continuity scanner (Tier-1 zero-LLM + novelc Rust solver; optional Tier-2 --llm-verify / --llm-enrich)."
    )
    ap.add_argument("input", nargs="+", help="Path(s) to raw .txt or .md novel/story (pass multiple files for cross-book series continuity).")
    ap.add_argument("--start-marker", default="", help="Optional substring to begin scanning from.")
    ap.add_argument("--end-marker", default="", help="Optional substring to stop scanning at.")
    ap.add_argument(
        "--mode",
        choices=["all", "calendar", "ownership", "provenance"],
        default="all",
        help="Scan mode: `all` (default in Tier-1 deterministic scan), `calendar`, `ownership`, or `provenance`.",
    )
    ap.add_argument(
        "--llm-verify",
        action="store_true",
        help="Tier-2a: run loopback Ollama entailment/context verification ONLY on flagged diagnostics (fast, 1 call per diagnostic).",
    )
    ap.add_argument(
        "--llm-enrich",
        action="store_true",
        help="Tier-2b: run chunked loopback Ollama semantic extraction instead of Tier-1 deterministic-only extraction.",
    )
    ap.add_argument("--rustc", action="store_true", help="Also compile the verified stream through `novelc check` (`rustc --emit=metadata`) for E0382 / unused-variable proofs.")
    ap.add_argument("--strict-moves-only", action="store_true", help="Allow implicit first-mention `@hold` and report only true use-after-move / use-after-destroy errors (auto-enabled in `all` and `ownership`).")
    ap.add_argument("--max-words", type=int, default=2400, help="Words per extraction window (only used with --llm-enrich).")
    ap.add_argument("--max-chunks", type=int, default=0, help="Optional cap on chunks processed (only used with --llm-enrich; 0 = all).")
    ap.add_argument("--prefilter", action="store_true", help="Stage 1 paragraph prefilter (only used with --llm-enrich).")
    ap.add_argument("--keep-gutenberg", action="store_true", help="Do not strip Project Gutenberg header/footer boilerplate.")
    ap.add_argument("--model", default=DEFAULT_MODEL, help=f"Loopback Ollama model for Tier-2 flags (default: {DEFAULT_MODEL}).")
    ap.add_argument("--endpoint", default=DEFAULT_OLLAMA_ENDPOINT)
    ap.add_argument("--out", default="", help="Output verified .novelc.md path.")
    ap.add_argument("--json", action="store_true", dest="as_json", help="Emit machine-readable JSON summary.")
    ns = ap.parse_args(argv)

    in_paths = [pathlib.Path(p).expanduser().resolve() for p in ns.input]
    in_path = in_paths[0]
    books_data: list[tuple[str, str]] = []
    for p in in_paths:
        txt = p.read_text(encoding="utf-8", errors="replace")
        if ns.start_marker:
            si = txt.find(ns.start_marker)
            if si >= 0:
                txt = txt[si:]
        if ns.end_marker:
            ei = txt.find(ns.end_marker)
            if ei > 0:
                txt = txt[:ei]
        books_data.append((p.name, txt))
    full_text = "\n\n".join(txt for _, txt in books_data)
    raw_lines = full_text.splitlines()
    t0 = time.perf_counter()

    confirmed_deaths: list[tuple[str, int, str]] = []
    post_death_candidates: list[dict[str, Any]] = []
    tier_label = "Tier-2 (--llm-enrich)" if ns.llm_enrich else "Tier-1 (deterministic, zero-LLM)"

    if not ns.llm_enrich:
        scan = det_scan.run_deterministic_series_scan(
            books_data,
            mode=ns.mode,
            strip_gutenberg=(not ns.keep_gutenberg),
        )
        md = scan["markdown"]
        confirmed_deaths = scan["confirmed_deaths"]
        post_death_candidates = scan["post_death_candidates"]
        extract_s = time.perf_counter() - t0
        if not ns.as_json:
            label_str = in_path.name if len(in_paths) == 1 else f"{len(in_paths)} books ({', '.join(p.name for p in in_paths)})"
            print(
                f"Tier-1 deterministic scan [{label_str} | mode={ns.mode}]: "
                f"{len(full_text.split()):,} words, {scan['paragraphs_count']:,} paras, "
                f"{scan['entities_count']} canonical entities ({scan['ambiguous_aliases_count']} ambiguous aliases skipped), "
                f"{len(scan['events'])} grounded events in {extract_s * 1000:.1f} ms"
            )
            if scan["calendar_stats"]:
                cs = scan["calendar_stats"]
                print(
                    f"  Calendar: anchors={cs['anchors']}, deltas={cs['deltas']}, "
                    f"bindings={cs['bindings']}, ages={cs['ages']}, attrs={cs['attrs']}"
                )
            if scan["ownership_stats"]:
                os_ = scan["ownership_stats"]
                print(
                    f"  Ownership/Cast: deaths={os_['deaths']}, items={os_['items']}, "
                    f"present={os_['present']}, note_shares={os_['shares']}"
                )
    else:
        llm_mode = "calendar" if ns.mode == "all" else ns.mode
        text = full_text
        if ns.prefilter:
            g_s = text.find("*** START OF")
            g_e = text.find("*** END OF")
            if g_s >= 0 and g_e > g_s:
                text = text[g_s:g_e]
                full_text = text
                raw_lines = full_text.splitlines()
            if llm_mode in ("ownership", "provenance"):
                text, pstats = prefilter_ownership_text(text)
            else:
                text, pstats = prefilter_text(text)
            ratio = pstats["total_words"] / max(1, pstats["kept_words"])
            if not ns.as_json:
                print(
                    f"Stage 1 prefilter ({llm_mode}): {pstats['total_words']:,}w -> {pstats['kept_words']:,}w "
                    f"({pstats['kept_paras']}/{pstats['total_paras']} paras, {ratio:.1f}x compression)"
                )

        chunks = chunk_text(text, max_words=ns.max_words)
        if ns.max_chunks > 0:
            chunks = chunks[: ns.max_chunks]

        if not ns.as_json:
            print(f"Tier-2 LLM enrich {in_path.name} [mode={llm_mode}]: {len(text.split()):,} words across {len(chunks)} chunk(s) using {ns.model}...")
        all_facts: list[dict[str, Any]] = []

        if llm_mode == "ownership":
            sym: dict[str, list[str]] = {"characters": [], "dead": [], "items": [], "setups": [], "secrets": []}
            def _add_sym(bucket: str, val: str) -> None:
                v = _slug(val)
                if v and v not in sym[bucket]:
                    sym[bucket].append(v)

            for i, (_ln, ch) in enumerate(chunks, 1):
                tc0 = time.perf_counter()
                evs = extract_ownership_ollama(ch, sym, endpoint=ns.endpoint, model=ns.model)
                all_facts.append(evs)
                for it in evs.get("item_events") or []:
                    _add_sym("characters", str(it.get("actor") or ""))
                    _add_sym("characters", str(it.get("to_actor") or ""))
                    item_s = _slug(str(it.get("item") or ""))
                    if item_s and item_s not in _GENERIC_CLASS_NOUNS:
                        _add_sym("items", item_s)
                for mv in evs.get("mortality_events") or []:
                    w = str(mv.get("who") or "")
                    _add_sym("characters", w)
                    if str(mv.get("kind") or "").lower() == "die":
                        _add_sym("dead", w)
                for lv in evs.get("liveness_events") or []:
                    _add_sym("characters", str(lv.get("actor") or ""))
                    _add_sym("setups", str(lv.get("setup") or ""))
                for ep in evs.get("epistemic_events") or []:
                    _add_sym("characters", str(ep.get("who") or ""))
                    _add_sym("secrets", str(ep.get("prop") or ""))
                n_raw = sum(len(evs.get(k) or []) for k in ("item_events", "mortality_events", "liveness_events", "epistemic_events"))
                if not ns.as_json:
                    print(f"  chunk {i}/{len(chunks)}: {n_raw} candidate event(s) in {time.perf_counter() - tc0:.1f}s [syms: {len(sym['characters'])}c/{len(sym['items'])}i/{len(sym['setups'])}s]")
            md, stats = build_verified_ownership_markdown(chunks, all_facts)
        elif llm_mode == "provenance":
            sym_p: dict[str, list[str]] = {"characters": [], "facts": []}
            def _add_psym(bucket: str, val: str) -> None:
                v = _slug(val)
                if v and v not in sym_p[bucket]:
                    sym_p[bucket].append(v)

            for i, (_ln, ch) in enumerate(chunks, 1):
                tc0 = time.perf_counter()
                evs = extract_provenance_ollama(ch, sym_p, endpoint=ns.endpoint, model=ns.model)
                all_facts.append(evs)
                for d in evs.get("deaths") or []:
                    _add_psym("characters", str(d.get("who") or ""))
                for r in evs.get("reveals") or []:
                    _add_psym("facts", str(r.get("fact") or ""))
                    for w in r.get("witnesses") or []:
                        _add_psym("characters", str(w))
                for disc in evs.get("disclosures") or []:
                    _add_psym("characters", str(disc.get("from") or ""))
                    for w in disc.get("to") or []:
                        _add_psym("characters", str(w))
                    f_raw = str(disc.get("fact") or "")
                    if f_raw.upper() != "ALL_NOTES":
                        _add_psym("facts", f_raw)
                for kr in evs.get("knowledge_refs") or []:
                    _add_psym("characters", str(kr.get("who") or ""))
                    _add_psym("facts", str(kr.get("fact") or ""))
                n_raw = sum(len(evs.get(k) or []) for k in ("deaths", "reveals", "disclosures", "knowledge_refs"))
                if not ns.as_json:
                    print(f"  chunk {i}/{len(chunks)}: {n_raw} provenance event(s) in {time.perf_counter() - tc0:.1f}s [syms: {len(sym_p['characters'])}c/{len(sym_p['facts'])}f]")
            md, stats, confirmed_deaths = build_verified_provenance_markdown(chunks, all_facts)
            if confirmed_deaths:
                post_death_candidates = scan_post_death_appearances(full_text, confirmed_deaths)
        else:
            for i, (_ln, ch) in enumerate(chunks, 1):
                tc0 = time.perf_counter()
                facts = extract_facts_ollama(ch, endpoint=ns.endpoint, model=ns.model)
                all_facts.append(facts)
                n_raw = sum(len(facts.get(k) or []) for k in ("date_bindings", "calendar_anchors", "date_deltas", "ages", "attributes"))
                if not ns.as_json:
                    print(f"  chunk {i}/{len(chunks)}: {n_raw} candidate fact(s) in {time.perf_counter() - tc0:.1f}s")
            md, stats = build_verified_directive_markdown(chunks, all_facts, scope_today_per_chunk=ns.prefilter)

        extract_s = time.perf_counter() - t0
        if not ns.as_json:
            print(
                f"Grounding gate: accepted={stats['accepted']}, rejected_ungrounded={stats['rejected_ungrounded']} "
                f"(total extract={extract_s:.1f}s)"
            )

    out_path = pathlib.Path(ns.out).expanduser().resolve() if ns.out else in_path.with_suffix(f".{ns.mode}.novelc.md")
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(md, encoding="utf-8")

    repo_root = pathlib.Path(__file__).resolve().parents[1]
    novelc_bin = repo_root / "target" / "release" / "novelc"
    if not novelc_bin.is_file():
        subprocess.run(["cargo", "build", "--release", "-p", "novelc", "-q"], cwd=str(repo_root), check=True)

    tl_cmd = [str(novelc_bin), "timeline", str(out_path), "--json"]
    if ns.strict_moves_only or ns.mode in ("all", "ownership"):
        tl_cmd.append("--strict-moves-only")
    proc = subprocess.run(tl_cmd, cwd=str(repo_root), capture_output=True, text=True, check=False)
    try:
        tl_report = json.loads(proc.stdout)
    except json.JSONDecodeError:
        tl_report = {"diagnostics": [], "errors": 0, "warnings": 0, "elapsed_us": 0, "clips": 0}

    clips_count = int(tl_report.get("clips") or 0)
    err_count = int(tl_report.get("errors") or 0)
    warn_count = int(tl_report.get("warnings") or 0)
    diagnostics = list(tl_report.get("diagnostics") or [])
    md_lines = md.splitlines()

    verified_results: list[dict[str, Any]] = []
    if ns.llm_verify and (diagnostics or post_death_candidates):
        tv0 = time.perf_counter()
        if not ns.as_json:
            print(
                f"\nTier-2a LLM entailment verification ({ns.model}) on "
                f"{len(diagnostics)} compiler diagnostic(s) + {len(post_death_candidates)} post-death candidate(s)..."
            )
        for d in diagnostics:
            src_lines = _find_md_provenance_lines(md_lines, d)
            passages = [(ln, _extract_source_window(raw_lines, ln)) for ln in src_lines]
            verdict = verify_diagnostic_ollama(
                f"[{d.get('severity')} :: {d.get('pass')}] {d.get('message')}",
                str(d.get("detail") or ""),
                passages,
                endpoint=ns.endpoint,
                model=ns.model,
            )
            verified_results.append({
                "source": "novelc_timeline",
                "diagnostic": d,
                "src_lines": src_lines,
                "verification": verdict,
            })
        for pd in post_death_candidates:
            passages = [
                (int(pd["death_line"]), _extract_source_window(raw_lines, int(pd["death_line"]))),
                (int(pd["reappear_line"]), _extract_source_window(raw_lines, int(pd["reappear_line"]))),
            ]
            verdict = verify_diagnostic_ollama(
                f"[POST-DEATH CANDIDATE] `{pd['who']}` active after death",
                f"Died at L{pd['death_line']} (`{pd.get('death_quote', '')[:120]}`); reappeared at L{pd['reappear_line']} (`{pd['snippet']}`)",
                passages,
                endpoint=ns.endpoint,
                model=ns.model,
            )
            verified_results.append({
                "source": "post_death_scan",
                "candidate": pd,
                "src_lines": [int(pd["death_line"]), int(pd["reappear_line"])],
                "verification": verdict,
            })
        verify_s = time.perf_counter() - tv0
    else:
        verify_s = 0.0

    if ns.as_json:
        payload = {
            "input": in_path.name,
            "mode": ns.mode,
            "tier": tier_label,
            "extract_ms": round(extract_s * 1000.0, 2),
            "solve_us": tl_report.get("elapsed_us", 0),
            "verify_ms": round(verify_s * 1000.0, 2),
            "clips_count": clips_count,
            "error_count": err_count,
            "warn_count": warn_count,
            "diagnostics": diagnostics,
            "post_death_candidates": post_death_candidates,
            "verified": verified_results,
            "out_md": str(out_path),
        }
        print(json.dumps(payload, indent=2))
    else:
        print(
            f"Rust solver (`novelc timeline`): clips={clips_count}, "
            f"errors={err_count}, notes={warn_count}, "
            f"solve={tl_report.get('elapsed_us', 0)} us"
        )
        if not ns.llm_verify:
            for idx, d in enumerate(diagnostics, 1):
                src_lns = _find_md_provenance_lines(md_lines, d)
                src_tag = f" [src~L{','.join(str(x) for x in src_lns)}]" if src_lns else ""
                print(f"  {idx}. [{d.get('severity')} :: {d.get('pass')}] {d.get('clip_id')} (md:L{d.get('md_line')}){src_tag}")
                print(f"     {d.get('message')}")
                print(f"     {d.get('detail')}")
            if post_death_candidates:
                print(f"Full-book post-death cast scan ({len(confirmed_deaths)} confirmed death(s)): {len(post_death_candidates)} candidate(s)")
                for r in post_death_candidates:
                    print(f"  [POST-DEATH CANDIDATE] `{r['who']}` died ~L{r['death_line']}, active at L{r['reappear_line']}: {r['snippet']}")
        else:
            confirmed = [v for v in verified_results if v["verification"].get("verdict") == "CONFIRMED"]
            uncertain = [v for v in verified_results if v["verification"].get("verdict") == "UNCERTAIN"]
            filtered = [v for v in verified_results if v["verification"].get("verdict") == "FALSE_POSITIVE"]
            print(
                f"Tier-2a verification done in {verify_s:.1f}s: "
                f"CONFIRMED={len(confirmed)}, UNCERTAIN={len(uncertain)}, FILTERED_FP={len(filtered)}"
            )
            for label, bucket in (("CONFIRMED", confirmed), ("UNCERTAIN", uncertain), ("FILTERED_FP", filtered)):
                for item in bucket:
                    ver = item["verification"]
                    if item["source"] == "novelc_timeline":
                        d = item["diagnostic"]
                        title = f"[{d.get('pass')}] {d.get('message')} (src~L{','.join(str(x) for x in item['src_lines'])})"
                    else:
                        c = item["candidate"]
                        title = f"[POST-DEATH] `{c['who']}` L{c['death_line']} -> L{c['reappear_line']}"
                    print(f"  [{label} :: {ver.get('category')}] {title}")
                    print(f"     {ver.get('reason')}")

    if ns.rustc:
        if not ns.as_json:
            print("\n--- RUSTC (`novelc check`) BORROW-CHECKER PASS ---")
        subprocess.run([str(novelc_bin), "check", str(out_path), "--summary-only"], cwd=str(repo_root), check=False)

    if ns.llm_verify:
        remaining = [
            v for v in verified_results
            if v["verification"].get("verdict") in ("CONFIRMED", "UNCERTAIN")
        ]
        return 1 if remaining else 0
    return proc.returncode


if __name__ == "__main__":
    raise SystemExit(main())
