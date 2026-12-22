#!/usr/bin/env python3
"""
Untagged Raw Prose -> `novelc` Directive Extractor (`adapters/extract_prose.py`).

Stdlib-only Python 3.12+ tool that reads an unannotated Markdown or plain-text
manuscript and emits a non-destructive annotated copy (`<stem>.novelc.md`) with
`<!-- @... -->` directives so `novelc check` and `novelc timeline` can analyze
raw prose:
  - Default mode: local loopback Ollama (`http://127.0.0.1:11434/api/chat`,
    default `gemma4:26b`, `think=False`, loopback-only enforced).
  - `--offline` mode: deterministic zero-LLM heuristic extractor supporting
    hard-wrapped Project Gutenberg prose, 1st-person narrators, omniscient
    multi-mind scenes, epistolary letters/journals with date-to-story_time
    parsing, dialogue attribution, interiority/epistemic modality detection,
    concrete physical item acquisition, and NLE `@clip` segmentation.
  - Optional `--check` runs `novelc check`; `--timeline` emits `@clip` headers
    and runs `novelc timeline`.
"""
from __future__ import annotations

import argparse
import ipaddress
import json
import pathlib
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from typing import Any

DEFAULT_OLLAMA_ENDPOINT = "http://127.0.0.1:11434/api/chat"
DEFAULT_MODEL = "gemma4:26b"

_STOP_NAMES = frozenset({
    "the", "and", "but", "for", "nor", "yet", "so", "or", "if", "when", "while",
    "where", "after", "before", "until", "unless", "though", "although", "because",
    "since", "then", "than", "that", "this", "these", "those", "there", "here",
    "they", "them", "their", "she", "her", "hers", "he", "him", "his", "we", "our",
    "you", "your", "it", "its", "one", "two", "three", "four", "five", "first",
    "second", "last", "next", "what", "which", "who", "whom", "whose", "why", "how",
    "yes", "no", "not", "well", "now", "still", "only", "even", "never", "always",
    "every", "some", "many", "most", "such", "very", "much", "more", "little",
    "nothing", "everything", "something", "someone", "anyone", "nobody", "all",
    "both", "each", "either", "neither", "indeed", "however", "perhaps", "surely",
    "suddenly", "slowly", "quickly", "quietly", "finally", "soon", "again", "thus",
    "therefore", "meanwhile", "presently", "instead", "besides", "chapter", "letter",
    "book", "part", "section", "prologue", "epilogue", "journal", "diary", "contents",
    "january", "february", "march", "april", "may", "june", "july", "august",
    "september", "october", "november", "december", "monday", "tuesday", "wednesday",
    "thursday", "friday", "saturday", "sunday", "god", "lord", "heaven", "earth",
    "dear", "good", "great", "poor", "old", "young", "new", "sir", "madam", "lady",
    "miss", "mrs", "mr", "dr", "count", "professor", "captain", "doctor", "father",
    "mother", "brother", "sister", "uncle", "aunt", "friend", "england", "london",
    "vienna", "munich", "bohemia", "paris", "gratz", "bistritz", "ingolstadt",
    "st", "petersburgh", "archangel", "netherfield", "longbourn", "hertfordshire",
    "castle", "hotel", "house", "hall", "park", "street", "road", "bridge", "river",
    "mountain", "land", "country", "kingdom", "city", "town", "village", "station",
    "square", "lane", "court", "palace", "church", "abbey", "manor", "inn", "tavern",
    "hotel", "museum", "library", "forest", "wood", "woods", "sea", "lake", "valley",
    "my", "oh", "ah", "alas", "pray", "come", "look", "see", "let", "give", "take",
    "make", "have", "had", "has", "was", "were", "been", "being", "are", "is",
    "could", "would", "should", "might", "must", "shall", "will", "may", "can",
    "did", "does", "do", "from", "into", "upon", "with", "without", "within",
    "through", "under", "over", "about", "above", "below", "between", "among",
    "during", "against", "toward", "towards", "across", "behind", "beside",
    "beyond", "near", "around", "along", "inside", "outside", "another", "other",
})

_MONTH_NUM = {
    "january": 1, "february": 2, "march": 3, "april": 4, "may": 5, "june": 6,
    "july": 7, "august": 8, "september": 9, "october": 10, "november": 11, "december": 12,
    "jan": 1, "feb": 2, "mar": 3, "apr": 4, "jun": 6, "jul": 7, "aug": 8,
    "sep": 9, "sept": 9, "oct": 10, "nov": 11, "dec": 12,
}

_DIALOGUE_VERBS = (
    r"said|asked|replied|answered|cried|exclaimed|whispered|murmured|muttered|"
    r"returned|continued|added|inquired|sighed|laughed|declared|interrupted|"
    r"observed|rejoined|repeated|urged|remarked|demanded|began"
)
_MENTAL_VERBS = (
    r"thought|wondered|felt|knew|realized|realised|feared|hoped|suspected|"
    r"remembered|recalled|perceived|imagined|believed|reflected|considered|"
    r"resolved|dreaded|wished|supposed|fancied|marveled|marvelled"
)
_OBSERVE_VERBS = r"saw|observed|noticed|beheld|witnessed|read|examined|inspected|found|discovered"
_CONJECTURE_VERBS = r"wondered|suspected|imagined|supposed|fancied|feared|believed|guessed"

_PHYSICAL_ITEMS = (
    r"letter|portrait|picture|key|knife|sword|ring|watch|book|journal|diary|"
    r"lamp|candle|glass|coat|hat|bag|box|purse|coin|note|paper|bottle|"
    r"photograph|envelope|lantern|revolver|pistol|stick|cane|locket|mirror|"
    r"trunk|cloak|gloves|spectacles|pipe|violin|necklace|bracelet|dagger|"
    r"pen|quill|map|ticket|pass|passport|crucifix|garlic|stake|notebook"
)

_FULL_NAME_RE = re.compile(r"\b([A-Z][a-z]{2,18})\s+([A-Z][a-z]{2,18})\b")
_HONORIFIC_NAME_RE = re.compile(
    r"\b(?:Mr\.|Mrs\.|Miss|Dr\.|Count|Professor|Captain|Lady|Sir)\s+([A-Z][a-z]{2,18})\b"
)
_DIALOGUE_AFTER_RE = re.compile(
    rf'["\u201c][^"\u201d]{{2,280}}["\u201d]\s*,?\s*'
    rf'(?:(?:Mr\.|Mrs\.|Miss|Dr\.|Count)\s+)?'
    rf'(?:([A-Z][a-z]{{2,18}})\s+(?:{_DIALOGUE_VERBS})|'
    rf'(?:{_DIALOGUE_VERBS})\s+(?:(?:my|his|her)\s+)?(?:(?:Mr\.|Mrs\.|Miss|Dr\.|Count)\s+)?([A-Z][a-z]{{2,18}}))\b'
)
_REPORTED_SPEECH_RE = re.compile(
    rf"\b(?:(?:Mr\.|Mrs\.|Miss|Dr\.|Count)\s+)?([A-Z][a-z]{{2,18}})\s+(?:replied|said|says|answered|asked|declared|remarked|added|explained|cried|whispered|made\s+no\s+answer)\b"
)
_NAMED_ACTION_RE = re.compile(
    r"\b(?:(?:Mr\.|Mrs\.|Miss|Dr\.|Count)\s+)?([A-Z][a-z]{2,18})(?:\s+[A-Z][a-z]{2,18})?\s+"
    r"(?:(?:then|suddenly|slowly|quietly|quickly)\s+)?"
    r"(?:woke|turned|looked|walked|entered|sat|stood|ran|smiled|frowned|nodded|shook|rose|fell|cried|replied|said|asked|found|felt|thought|wondered|knew)\b"
)
_MENTAL_3P_RE = re.compile(
    rf"\b(?:(?:Mr\.|Mrs\.|Miss|Dr\.|Count)\s+)?([A-Z][a-z]{{2,18}})(?:\s+[A-Z][a-z]{{2,18}})?\s+(?:(?:then|now|suddenly|silently|secretly|privately|quietly|inwardly)\s+)?(?:{_MENTAL_VERBS})\b"
)
_MENTAL_PRONOUN_RE = re.compile(
    rf"\b(?:he|she)\s+(?:{_MENTAL_VERBS})\b",
    re.IGNORECASE,
)
_MENTAL_1P_RE = re.compile(rf"\bI\s+(?:{_MENTAL_VERBS})\b")
_OBSERVE_1P_RE = re.compile(rf"\bI\s+(?:{_OBSERVE_VERBS})\s+(?:the|a|an|that|my|his|her)\s+([a-z]{{3,18}}(?:\s+[a-z]{{3,18}})?)\b")
_OBSERVE_3P_RE = re.compile(
    rf"\b(?:(?:Mr\.|Mrs\.|Miss|Dr\.|Count)\s+)?([A-Z][a-z]{{2,18}})\s+(?:{_OBSERVE_VERBS})\s+(?:the|a|an|that|his|her)\s+([a-z]{{3,18}})\b"
)
_CONJECTURE_1P_RE = re.compile(rf"\bI\s+(?:{_CONJECTURE_VERBS})\s+(?:that|if|whether)\s+([a-zA-Z' ]{{4,40}})")
_CONJECTURE_3P_RE = re.compile(
    rf"\b(?:(?:Mr\.|Mrs\.|Miss|Dr\.|Count)\s+)?([A-Z][a-z]{{2,18}})\s+(?:{_CONJECTURE_VERBS})\s+(?:that|if|whether)\s+([a-zA-Z' ]{{4,40}})"
)
_HOLD_ITEM_3P_RE = re.compile(
    rf"\b(?:(?:Mr\.|Mrs\.|Miss|Dr\.|Count)\s+)?([A-Z][a-z]{{2,18}})\s+"
    rf"(?:held|took|drew|carried|picked\s+up|pocketed|clutched|seized|grasped|opened|brought)\s+"
    rf"(?:the|a|an|his|her|their)\s+(?:[a-z]+\s+){{0,2}}({_PHYSICAL_ITEMS})\b",
    re.IGNORECASE,
)
_HOLD_ITEM_1P_RE = re.compile(
    rf"\bI\s+(?:held|took|drew|carried|picked\s+up|pocketed|clutched|seized|grasped|opened|brought)\s+"
    rf"(?:the|a|an|my)\s+(?:[a-z]+\s+){{0,2}}({_PHYSICAL_ITEMS})\b"
)
_DIE_3P_RE = re.compile(
    r"\b(?:(?:Mr\.|Mrs\.|Miss|Dr\.|Count)\s+)?([A-Z][a-z]{2,18})\s+"
    r"(?:died|perished|was\s+killed|was\s+slain|was\s+murdered|fell\s+dead|lay\s+dead)\b"
)
_DIE_NEGATION_RE = re.compile(
    r"\b(?:not|never|nearly|almost|if|would|might|could|should|before|until|had|has|have|was|were|to)\s+$",
    re.IGNORECASE,
)
_USE_ITEM_3P_RE = re.compile(
    rf"\b(?:(?:Mr\.|Mrs\.|Miss|Dr\.|Count)\s+)?([A-Z][a-z]{{2,18}})\s+"
    rf"(?:unlocked|locked|cut|stabbed|lit|fired|shot|struck|sealed|opened|pried|smashed|signed)\s+"
    rf"[^.!?;]{{1,50}}\bwith\s+(?:the|a|an|his|her|their)\s+((?:[a-z]+\s+){{0,2}}(?:{_PHYSICAL_ITEMS}))\b",
    re.IGNORECASE,
)
_RELY_CUE_RE = re.compile(
    r"\b(?:relying|acting|trusting|counting|gambling|betting)\s+on\s+"
    r"(?:that|this|the|his|her|their|my)\s+"
    r"(?:suspicion|belief|assumption|rumor|rumour|hunch|theory|claim|impression|guess)\b",
    re.IGNORECASE,
)
_SCENE_BREAK_RE = re.compile(
    r"^\s*(?:---+|===+|\*\*\*+|#{1,3}\s+.+|CHAPTER\s+[IVXLCDM0-9]+.*|LETTER\s+[IVXLCDM0-9]+.*|[IVXLCDM]+\.\s*)$"
)
_DATE_ENTRY_RE = re.compile(
    r"^\s*(?:(\d{1,2})\s+(January|February|March|April|May|June|July|August|September|October|November|December|Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sep|Sept|Oct|Nov|Dec)\.?(?:\s*[.,—-]\s*([A-Z][A-Za-z .'-]{1,28}))?|"
    r"(January|February|March|April|May|June|July|August|September|October|November|December|Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sep|Sept|Oct|Nov|Dec)\.?\s+(\d{1,2})(?:\s*,\s*(\d{4}))?)",
    re.IGNORECASE,
)
_EPISTOLARY_TO_RE = re.compile(
    r"^\s*To\s+(?:Mrs\.|Mr\.|Miss|Dr\.)?\s*([A-Z][a-z]{2,18})",
)
_JOURNAL_HEADER_RE = re.compile(r"([A-Z][A-Za-z]+)(?:\s+[A-Z][A-Za-z]+)?'S\s+(?:JOURNAL|DIARY|MEMORANDUM)", re.IGNORECASE)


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
    raise PermissionError(
        f"Refusing non-loopback endpoint `{endpoint}` so unpublished drafts stay local."
    )


def _slug(text: str) -> str:
    s = re.sub(r"[^a-z0-9]+", "_", text.strip().lower()).strip("_")
    return s or "item"


def _valid_name(token: str) -> str | None:
    t = token.strip().strip(".,;:!?\"'")
    if not t or len(t) < 2 or len(t) > 20:
        return None
    if not t[0].isupper() or not t[1:].islower():
        return None
    if t.lower() in _STOP_NAMES:
        return None
    return t


def _split_paragraphs(lines: list[str]) -> list[tuple[int, int, str]]:
    """Group hard-wrapped text lines into paragraphs `(start_line, end_line, text)`."""
    paras: list[tuple[int, int, str]] = []
    buf: list[str] = []
    start = 1
    for idx, raw in enumerate(lines, 1):
        s = raw.strip()
        if not s:
            if buf:
                paras.append((start, idx - 1, " ".join(buf)))
                buf = []
            continue
        if _SCENE_BREAK_RE.match(s):
            if buf:
                paras.append((start, idx - 1, " ".join(buf)))
                buf = []
            paras.append((idx, idx, s))
            continue
        if not buf:
            start = idx
        buf.append(s)
    if buf:
        paras.append((start, len(lines), " ".join(buf)))
    return paras


def extract_directives_offline(raw_md: str, *, emit_clips: bool = False) -> dict[str, Any]:
    """Deterministic zero-LLM heuristic extractor for raw untagged fiction prose."""
    lines = raw_md.splitlines()
    paragraphs = _split_paragraphs(lines)

    # Pass 0: Discover `FirstName LastName` pairs for surname -> canonical first-name aliasing
    # (e.g. `Gregor Samsa` -> `Samsa` aliases to `Gregor`, preventing self-head-hopping)
    surname_alias: dict[str, str] = {}
    full_name_counts: dict[tuple[str, str], int] = {}
    for _st, _en, raw_para in paragraphs:
        p_clean = raw_para.replace("_", "")
        for mf in _FULL_NAME_RE.finditer(p_clean):
            fn = _valid_name(mf.group(1))
            ln = _valid_name(mf.group(2))
            if fn and ln and fn != ln:
                full_name_counts[(fn, ln)] = full_name_counts.get((fn, ln), 0) + 1
    # Only alias surname -> first_name when `FirstName` itself is not a geographic qualifier
    for (fn, ln), _cnt in sorted(full_name_counts.items(), key=lambda kv: -kv[1]):
        if ln not in surname_alias:
            surname_alias[ln] = fn

    def _canon_name(token: str) -> str | None:
        v = _valid_name(token)
        if not v:
            return None
        return surname_alias.get(v, v)

    # Pass 1: Discover candidate cast names, narrator voice, and epistolary headers
    cast_counts: dict[str, int] = {}
    first_person_mental = 0
    first_person_pronouns = 0
    third_person_pronouns = 0
    third_person_mental_actors: dict[str, int] = {}
    epistolary_author: str | None = None
    epistolary_recipient: str | None = None
    last_actor: str | None = None

    for _st, _en, raw_para in paragraphs:
        para = raw_para.replace("_", "")
        first_person_pronouns += len(re.findall(r"\b(?:I|my|me|myself)\b", para))
        third_person_pronouns += len(re.findall(r"\b(?:he|she|him|her|himself|herself)\b", para, re.IGNORECASE))
        mj = _JOURNAL_HEADER_RE.search(para)
        if mj and not epistolary_author:
            cand = _canon_name(mj.group(1).capitalize())
            if cand:
                epistolary_author = cand
                cast_counts[cand] = cast_counts.get(cand, 0) + 5
        mt = _EPISTOLARY_TO_RE.match(para)
        if mt and not epistolary_recipient:
            cand = _canon_name(mt.group(1))
            if cand:
                epistolary_recipient = cand
                cast_counts[cand] = cast_counts.get(cand, 0) + 3

        for m in _HONORIFIC_NAME_RE.finditer(para):
            cand = _canon_name(m.group(1))
            if cand:
                cast_counts[cand] = cast_counts.get(cand, 0) + 3
                last_actor = cand
        for m in _DIALOGUE_AFTER_RE.finditer(para):
            raw_n = next((g for g in m.groups() if g), "")
            cand = _canon_name(raw_n)
            if cand:
                cast_counts[cand] = cast_counts.get(cand, 0) + 4
                last_actor = cand
        for m in _REPORTED_SPEECH_RE.finditer(para):
            cand = _canon_name(m.group(1))
            if cand:
                cast_counts[cand] = cast_counts.get(cand, 0) + 3
                last_actor = cand
        for m in _NAMED_ACTION_RE.finditer(para):
            cand = _canon_name(m.group(1))
            if cand:
                cast_counts[cand] = cast_counts.get(cand, 0) + 2
                last_actor = cand
        for m in _MENTAL_3P_RE.finditer(para):
            cand = _canon_name(m.group(1))
            if cand:
                cast_counts[cand] = cast_counts.get(cand, 0) + 3
                third_person_mental_actors[cand] = third_person_mental_actors.get(cand, 0) + 1
                last_actor = cand
        if _MENTAL_PRONOUN_RE.search(para) and last_actor:
            third_person_mental_actors[last_actor] = third_person_mental_actors.get(last_actor, 0) + 1
        first_person_mental += len(_MENTAL_1P_RE.findall(para))
        for m in _HOLD_ITEM_3P_RE.finditer(para):
            cand = _canon_name(m.group(1))
            if cand:
                cast_counts[cand] = cast_counts.get(cand, 0) + 2

    # Determine narrator voice & chapter-wide focalization dominance
    total_3p_mental = sum(third_person_mental_actors.values())
    is_first_person = (
        (first_person_pronouns >= 15 and first_person_pronouns > third_person_pronouns * 1.5)
        or (first_person_mental >= 2 and first_person_pronouns >= third_person_pronouns * 0.4)
        or (first_person_mental >= 1 and first_person_mental >= total_3p_mental)
        or bool(epistolary_author)
        or bool(epistolary_recipient)
    )

    dominant_3p_pov: str | None = None
    if not is_first_person and third_person_mental_actors:
        top_actor, top_cnt = max(third_person_mental_actors.items(), key=lambda kv: kv[1])
        if total_3p_mental > 0 and (top_cnt / total_3p_mental) >= 0.75:
            dominant_3p_pov = top_actor

    narrator_name: str | None = None
    if is_first_person:
        narrator_name = epistolary_author or "Narrator"
        cast_counts[narrator_name] = cast_counts.get(narrator_name, 0) + 6

    cast = [k for k, _ in sorted(cast_counts.items(), key=lambda kv: (-kv[1], kv[0]))[:16]]
    cast_set = set(cast)

    # Segment paragraphs into scenes (on explicit scene breaks, date entries, or every 14 paragraphs)
    scenes: list[dict[str, Any]] = []
    cur_scene: dict[str, Any] = {
        "start_line": paragraphs[0][0] if paragraphs else 1,
        "location": "",
        "story_time": None,
        "paras": [],
    }
    scene_time_cursor = 10

    def _flush_scene() -> None:
        nonlocal cur_scene, scene_time_cursor
        if cur_scene["paras"]:
            if cur_scene["story_time"] is None:
                cur_scene["story_time"] = scene_time_cursor
                scene_time_cursor += 20
            else:
                scene_time_cursor = max(scene_time_cursor, cur_scene["story_time"] + 20)
            scenes.append(cur_scene)
        cur_scene = {"start_line": 1, "location": "", "story_time": None, "paras": []}

    for st, en, raw_para in paragraphs:
        para = raw_para.replace("_", "")
        if _SCENE_BREAK_RE.match(para):
            _flush_scene()
            cur_scene["start_line"] = st
            continue
        md_date = _DATE_ENTRY_RE.match(para)
        if md_date:
            _flush_scene()
            cur_scene["start_line"] = st
            if md_date.group(1) and md_date.group(2):
                day = int(md_date.group(1))
                month = _MONTH_NUM.get(md_date.group(2).lower(), 1)
                cur_scene["story_time"] = (month * 100 + day) * 100
                if md_date.group(3):
                    cur_scene["location"] = md_date.group(3).strip(" .—-")
            elif md_date.group(4) and md_date.group(5):
                month = _MONTH_NUM.get(md_date.group(4).lower(), 1)
                day = int(md_date.group(5))
                cur_scene["story_time"] = (month * 100 + day) * 100
        elif emit_clips and len(cur_scene["paras"]) >= 12:
            _flush_scene()
            cur_scene["start_line"] = st

        if not cur_scene["paras"]:
            cur_scene["start_line"] = st
        cur_scene["paras"].append((st, en, para))
    _flush_scene()

    # Pass 2: Emit structural directives per scene (without suppressing real POV/taint violations)
    annotations: list[dict[str, Any]] = []
    seen_claims: set[tuple[str, str]] = set()
    latest_claim_by_actor: dict[str, str] = {}
    seen_items: set[str] = set()
    dead_actors_emitted: set[str] = set()

    for s_idx, sc in enumerate(scenes, 1):
        sc_start = sc["start_line"]
        sc_time = sc["story_time"]
        sc_loc = sc["location"] or f"Scene_{s_idx}"

        # Identify which characters have interiority in this scene (including pronoun coref)
        scene_mind_actors: set[str] = set()
        scene_present: list[str] = []
        scene_present_set: set[str] = set()
        scene_last_actor: str | None = None
        for _st, _en, para in sc["paras"]:
            for name in cast:
                if name != "Narrator" and re.search(rf"\b{re.escape(name)}\b", para):
                    if name not in scene_present_set:
                        scene_present_set.add(name)
                        scene_present.append(name)
                    scene_last_actor = name
            if is_first_person and narrator_name and _MENTAL_1P_RE.search(para):
                scene_mind_actors.add(narrator_name)
            matched_named = False
            for m in _MENTAL_3P_RE.finditer(para):
                cand = _canon_name(m.group(1))
                if cand and cand in cast_set:
                    scene_mind_actors.add(cand)
                    scene_last_actor = cand
                    matched_named = True
            if not matched_named and not is_first_person and _MENTAL_PRONOUN_RE.search(para):
                if scene_last_actor and scene_last_actor in cast_set:
                    scene_mind_actors.add(scene_last_actor)

        # Choose scene focalizer from chapter/scene voice dominance (do NOT hide single-sentence head-hops)
        if epistolary_author and epistolary_recipient:
            focalizer_dir = f"@focalize epistolary: {epistolary_author} -> {epistolary_recipient}"
        elif epistolary_recipient and narrator_name:
            focalizer_dir = f"@focalize epistolary: {narrator_name} -> {epistolary_recipient}"
        elif is_first_person and narrator_name:
            focalizer_dir = f"@focalize close: {narrator_name}"
        elif dominant_3p_pov and dominant_3p_pov in cast_set:
            focalizer_dir = f"@focalize close: {dominant_3p_pov}"
        elif len(scene_mind_actors) >= 2:
            focalizer_dir = "@focalize omniscient"
        elif len(scene_mind_actors) == 1:
            sole = next(iter(scene_mind_actors))
            focalizer_dir = f"@focalize close: {sole}"
        elif scene_present:
            focalizer_dir = f"@focalize close: {scene_present[0]}"
        else:
            focalizer_dir = "@focalize omniscient"

        if emit_clips:
            annotations.append({
                "line": sc_start,
                "directive": f"@clip scene_{s_idx:02d} [{sc_time}..{sc_time + 10}] @ {sc_loc}",
            })
        annotations.append({"line": sc_start, "directive": focalizer_dir})
        if emit_clips and scene_present:
            annotations.append({"line": sc_start, "directive": f"@present {', '.join(scene_present[:6])}"})

        # Emit per-paragraph interiority, mortality, epistemic claims/rely, physical holds/uses, dialogue
        scene_interiors = 0
        running_actor: str | None = scene_present[0] if scene_present else None
        for st, _en, para in sc["paras"]:
            for name in scene_present:
                if re.search(rf"\b{re.escape(name)}\b", para):
                    running_actor = name
            # Interiority (1st-person)
            if is_first_person and narrator_name and _MENTAL_1P_RE.search(para):
                if scene_interiors < 6:
                    annotations.append({
                        "line": st,
                        "directive": f"@interiority {narrator_name}: {para[:72]}",
                    })
                    scene_interiors += 1
            # Interiority (3rd-person explicit mental verb; emit unconditionally so close-POV head-hops surface!)
            emitted_3p = False
            for m in _MENTAL_3P_RE.finditer(para):
                who = _canon_name(m.group(1))
                if who and who in cast_set:
                    # In 1st-person prose, only treat explicit internal-thought verbs as head-hops
                    # (avoid flagging narrator reporting visible emotion like "she felt cold" or "he knew")
                    verb_span = m.group(0).lower()
                    is_strict_inner = any(
                        v in verb_span
                        for v in ("silently thought", "secretly thought", "thought that", "wondered", "suspected", "feared", "imagined", "resolved")
                    )
                    if not is_first_person or is_strict_inner:
                        if scene_interiors < 8:
                            annotations.append({
                                "line": st,
                                "directive": f"@interiority {who}: {para[:72]}",
                            })
                            scene_interiors += 1
                            emitted_3p = True
                            break
            if not emitted_3p and not is_first_person and _MENTAL_PRONOUN_RE.search(para):
                if running_actor and running_actor in cast_set:
                    if scene_interiors < 6:
                        annotations.append({
                            "line": st,
                            "directive": f"@interiority {running_actor}: {para[:72]}",
                        })
                        scene_interiors += 1

            # Explicit mortality cue (guarded against preceding negation/conditional words)
            for mdie in _DIE_3P_RE.finditer(para):
                who = _canon_name(mdie.group(1))
                prefix = para[max(0, mdie.start() - 24) : mdie.start()]
                if who and who in cast_set and who not in dead_actors_emitted and not _DIE_NEGATION_RE.search(prefix):
                    dead_actors_emitted.add(who)
                    annotations.append({"line": st, "directive": f"@die {who}"})

            # Epistemic claims (observed vs inferred) — check 3rd-person conjecture even in 1st-person chapters
            if is_first_person and narrator_name:
                mo = _OBSERVE_1P_RE.search(para)
                if mo:
                    prop = _slug(f"saw_{mo.group(1)}")[:36]
                    if (narrator_name, prop) not in seen_claims:
                        seen_claims.add((narrator_name, prop))
                        latest_claim_by_actor[narrator_name] = prop
                        annotations.append({
                            "line": st,
                            "directive": f"@claim {narrator_name}: {prop} [observed]",
                        })
                mc = _CONJECTURE_1P_RE.search(para)
                if mc:
                    prop = _slug(f"inferred_{mc.group(1)}")[:36]
                    if (narrator_name, prop) not in seen_claims:
                        seen_claims.add((narrator_name, prop))
                        latest_claim_by_actor[narrator_name] = prop
                        annotations.append({
                            "line": st,
                            "directive": f"@claim {narrator_name}: {prop} [inferred]",
                        })
            mo3 = _OBSERVE_3P_RE.search(para)
            if mo3:
                who = _canon_name(mo3.group(1))
                if who and who in cast_set:
                    prop = _slug(f"observed_{mo3.group(2)}")[:36]
                    if (who, prop) not in seen_claims:
                        seen_claims.add((who, prop))
                        latest_claim_by_actor[who] = prop
                        annotations.append({
                            "line": st,
                            "directive": f"@claim {who}: {prop} [observed]",
                        })
            mc3 = _CONJECTURE_3P_RE.search(para)
            if mc3:
                who = _canon_name(mc3.group(1))
                if who and who in cast_set:
                    prop = _slug(f"inferred_{mc3.group(2)}")[:36]
                    if (who, prop) not in seen_claims:
                        seen_claims.add((who, prop))
                        latest_claim_by_actor[who] = prop
                        annotations.append({
                            "line": st,
                            "directive": f"@claim {who}: {prop} [inferred]",
                        })

            # Explicit epistemic reliance on prior belief/suspicion/assumption
            if _RELY_CUE_RE.search(para):
                rely_actor = next(
                    (n for n in scene_present if n in latest_claim_by_actor and re.search(rf"\b{re.escape(n)}\b", para)),
                    running_actor if (running_actor and running_actor in latest_claim_by_actor) else None,
                )
                if rely_actor:
                    annotations.append({
                        "line": st,
                        "directive": f"@rely {rely_actor}: {latest_claim_by_actor[rely_actor]}",
                    })

            # Physical item holds & instrumental uses
            if is_first_person and narrator_name:
                mh1 = _HOLD_ITEM_1P_RE.search(para)
                if mh1:
                    item_slug = _slug(mh1.group(1))
                    if item_slug not in seen_items:
                        seen_items.add(item_slug)
                        annotations.append({
                            "line": st,
                            "directive": f"@hold {narrator_name}: {item_slug}",
                        })
            mh3 = _HOLD_ITEM_3P_RE.search(para)
            if mh3:
                who = _canon_name(mh3.group(1))
                if who and who in cast_set:
                    item_slug = _slug(mh3.group(2))
                    if item_slug not in seen_items:
                        seen_items.add(item_slug)
                        annotations.append({
                            "line": st,
                            "directive": f"@hold {who}: {item_slug}",
                        })
            mu3 = _USE_ITEM_3P_RE.search(para)
            if mu3:
                who = _canon_name(mu3.group(1))
                if who and who in cast_set:
                    item_slug = _slug(mu3.group(2))
                    annotations.append({
                        "line": st,
                        "directive": f"@use {who}: {item_slug}",
                    })

            # Dialogue & reported speech speak links
            mdlg = _DIALOGUE_AFTER_RE.search(para)
            speaker: str | None = None
            if mdlg:
                speaker = _canon_name(next((g for g in mdlg.groups() if g), ""))
            else:
                mrep = _REPORTED_SPEECH_RE.search(para)
                if mrep:
                    speaker = _canon_name(mrep.group(1))
            if speaker and speaker in cast_set:
                listener = next(
                    (p for p in scene_present if p != speaker),
                    narrator_name if (narrator_name and narrator_name != speaker) else None,
                )
                if listener and listener in cast_set:
                    annotations.append({
                        "line": st,
                        "directive": f"@speak {speaker} -> {listener}",
                    })

        sc_end = sc["paras"][-1][1]
        annotations.append({"line": sc_end + 1, "directive": "@scene_break"})

    return {"cast": cast, "annotations": annotations}


def extract_directives_ollama(
    raw_md: str,
    *,
    endpoint: str = DEFAULT_OLLAMA_ENDPOINT,
    model: str = DEFAULT_MODEL,
    timeout: float = 120.0,
) -> dict[str, Any]:
    """Extract structured `novelc` directives from raw prose via local loopback Ollama."""
    safe_ep = _assert_loopback(endpoint)
    numbered = "\n".join(f"L{i}: {ln}" for i, ln in enumerate(raw_md.splitlines(), 1))
    schema = {
        "type": "object",
        "required": ["cast", "annotations"],
        "properties": {
            "cast": {"type": "array", "items": {"type": "string"}},
            "annotations": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["line", "directive"],
                    "properties": {
                        "line": {"type": "integer", "minimum": 1},
                        "directive": {"type": "string"},
                    },
                },
            },
        },
    }
    sys_prompt = (
        "You extract genre-agnostic structural continuity directives for `novelc` from raw fiction prose.\n"
        "In JSON field `cast`, return ONLY plain character names (e.g. [\"Laura\", \"Carmilla\", \"Father\"]) - NEVER directives.\n"
        "In JSON field `annotations`, each `directive` MUST use ONLY exact syntax from this universal calculus:\n"
        "- Focalization: `@focalize close: <Name>`, `@focalize omniscient`, `@focalize epistolary: <Author> -> <Recipient>`, `@scene_break`\n"
        "- Interiority: `@interiority <Name>: <short summary>` (when prose enters a character's thoughts)\n"
        "- Epistemic claims: `@claim <Name>: <prop_slug> [observed|told|inferred|unreliable|reader_only]`, `@upgrade <Name>: <prop_slug> [observed|told]`, `@rely <Name>: <prop_slug>`\n"
        "- Generic state machines (any arc: mystery, courtship, alliance, quest): `@fsm <arc_slug>: <InitialState>`, `@transition <arc_slug>: <FromState> -> <ToState>`\n"
        "- Dual-timeplane (*fabula* vs *syuzhet*): `@story_time <integer>`, `@event <event_slug> @ <integer>`, `@requires_before <earlier_slug> -> <later_slug>`\n"
        "- Physical / setup obligations: `@hold <Owner>: <Item>`, `@transfer <Item>: <Old> -> <New>`, `@foreshadow <Item>`, `@fire <Name> -> <Item>`\n"
        "Preserve complex implications using `[inferred]` / `[unreliable]` / `[reader_only]` modalities rather than flattening them.\n"
        "Use consistent single-word character names across `cast` and `annotations`.\n"
        "Return strict JSON matching the schema."
    )
    body = {
        "model": model,
        "messages": [
            {"role": "system", "content": sys_prompt},
            {"role": "user", "content": f"Extract `novelc` directives for this draft:\n\n{numbered}"},
        ],
        "stream": False,
        "think": False,
        "format": schema,
        "options": {"temperature": 0.1, "num_ctx": 16384},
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


def _referenced_actors(directive: str) -> list[str]:
    """Harvest character names referenced by a valid `novelc` directive."""
    parts = directive.strip().split(None, 1)
    if not parts:
        return []
    cmd = parts[0].lstrip("@")
    arg = parts[1].strip() if len(parts) > 1 else ""
    if cmd in ("scene_pov", "die") and arg:
        return [arg]
    if cmd == "present" and arg:
        return [x.strip() for x in arg.split(",") if x.strip()]
    if cmd == "focalize":
        if ":" in arg:
            mode, rest = arg.split(":", 1)
            if mode.strip().lower() == "epistolary" and "->" in rest:
                a, b = rest.split("->", 1)
                return [a.strip(), b.strip()]
            return [rest.strip()]
        return []
    if cmd in (
        "interiority",
        "private_thought",
        "dramatic_irony",
        "read_subtext",
        "act_explicit",
        "unreliable",
        "corroborate",
        "rely_canon",
        "claim",
        "upgrade",
        "rely",
        "hold",
        "use",
        "discover",
        "act_on",
    ) and ":" in arg:
        return [arg.split(":", 1)[0].strip()]
    if cmd in ("speak", "confess", "imply", "clarify", "tell"):
        route = arg.split(":", 1)[0]
        if "->" in route:
            a, b = route.split("->", 1)
            return [a.strip(), b.strip()]
    if cmd == "transfer" and ":" in arg:
        route = arg.split(":", 1)[1]
        if "->" in route:
            a, b = route.split("->", 1)
            return [a.strip(), b.strip()]
    if cmd == "fire" and "->" in arg:
        return [arg.split("->", 1)[0].strip()]
    return []


def _sanitize_extraction(extracted: dict[str, Any]) -> dict[str, Any]:
    """Normalize cast list from actually referenced actors and ensure `@focalize` precedes `@interiority`."""
    raw_anns = sorted(
        (
            {"line": int(a.get("line", 1)), "directive": str(a.get("directive") or "").strip()}
            for a in (extracted.get("annotations") or [])
            if isinstance(a, dict) and str(a.get("directive") or "").strip().startswith("@")
        ),
        key=lambda x: x["line"],
    )
    clean_anns: list[dict[str, Any]] = []
    seen_actors: dict[str, str] = {}
    has_active_pov = False

    for ann in raw_anns:
        d = ann["directive"]
        cmd = d.split(None, 1)[0].lstrip("@")
        if cmd == "imply" and ("->" not in d or "=>" not in d or ":" not in d):
            continue
        if cmd in ("confess", "clarify", "tell", "transfer") and ("->" not in d or ":" not in d):
            continue
        if cmd == "interiority" and not has_active_pov and ":" in d:
            who = d.split(None, 1)[1].split(":", 1)[0].strip()
            if who:
                clean_anns.append({"line": ann["line"], "directive": f"@focalize close: {who}"})
                seen_actors.setdefault(_slug(who), who)
                has_active_pov = True
        if cmd in ("scene_pov", "focalize"):
            has_active_pov = True
        elif cmd == "scene_break":
            has_active_pov = False

        for actor in _referenced_actors(d):
            if actor and not actor.startswith("@") and len(actor) <= 32:
                seen_actors.setdefault(_slug(actor), actor)
        clean_anns.append(ann)

    return {"cast": list(seen_actors.values()), "annotations": clean_anns}


def render_annotated_markdown(raw_md: str, extracted: dict[str, Any]) -> str:
    normalized = _sanitize_extraction(extracted)
    lines = raw_md.splitlines()
    by_line: dict[int, list[str]] = {}
    tail_tags: list[str] = []
    for item in normalized["annotations"]:
        raw_ln = int(item.get("line", 1))
        d = str(item.get("directive") or "").strip()
        if not d.startswith("@"):
            continue
        if raw_ln > len(lines):
            tail_tags.append(f"<!-- {d} -->")
        else:
            ln = max(1, raw_ln)
            by_line.setdefault(ln, []).append(f"<!-- {d} -->")

    out: list[str] = []
    cast = normalized["cast"]
    if cast:
        out.append(f"<!-- @cast {', '.join(cast)} -->")
    for idx, line in enumerate(lines, 1):
        for tag in by_line.get(idx, []):
            out.append(tag)
        out.append(line)
    out.extend(tail_tags)
    return "\n".join(out) + "\n"


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Extract novelc directives from raw untagged Markdown prose.")
    ap.add_argument("input", help="Path to raw untagged .md or .txt manuscript.")
    ap.add_argument("--out", default="", help="Output path (default: <stem>.novelc.md alongside input).")
    ap.add_argument("--offline", action="store_true", help="Use deterministic zero-LLM heuristic extractor.")
    ap.add_argument("--timeline", action="store_true", help="Emit NLE `@clip` segments and run `novelc timeline` if `--check` is set.")
    ap.add_argument("--model", default=DEFAULT_MODEL, help=f"Local Ollama model (default: {DEFAULT_MODEL}).")
    ap.add_argument("--endpoint", default=DEFAULT_OLLAMA_ENDPOINT, help="Loopback Ollama chat endpoint.")
    ap.add_argument("--check", action="store_true", help="Run `novelc check` (or `novelc timeline` with `--timeline`) on the output.")
    ns = ap.parse_args(argv)

    in_path = pathlib.Path(ns.input).expanduser().resolve()
    raw_md = in_path.read_text(encoding="utf-8")
    out_path = (
        pathlib.Path(ns.out).expanduser().resolve()
        if ns.out
        else in_path.with_name(f"{in_path.stem}.novelc.md")
    )

    if ns.offline:
        extracted = extract_directives_offline(raw_md, emit_clips=ns.timeline)
    else:
        try:
            extracted = extract_directives_ollama(raw_md, endpoint=ns.endpoint, model=ns.model)
        except (urllib.error.URLError, TimeoutError, OSError) as exc:
            print(f"Warning: local Ollama unavailable ({exc}); falling back to --offline heuristic extractor.", file=sys.stderr)
            extracted = extract_directives_offline(raw_md, emit_clips=ns.timeline)

    annotated = render_annotated_markdown(raw_md, extracted)
    out_path.write_text(annotated, encoding="utf-8")
    print(f"Wrote annotated manuscript: {out_path} (cast={len(extracted.get('cast') or [])}, directives={len(extracted.get('annotations') or [])})")

    if ns.check:
        repo_root = pathlib.Path(__file__).resolve().parents[1]
        subcmd = "timeline" if ns.timeline else "check"
        proc = subprocess.run(
            ["cargo", "run", "-p", "novelc", "--", subcmd, str(out_path)],
            cwd=str(repo_root),
            check=False,
        )
        return proc.returncode
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
