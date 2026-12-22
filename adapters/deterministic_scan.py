#!/usr/bin/env python3
"""
Tier-1 Zero-LLM Deterministic Full-Book Continuity Scanner (`adapters/deterministic_scan.py`).

Stdlib-only Python 3.12+ engine modeled on the corpus-atlas deterministic-first
architecture: scan 100% of a manuscript deterministically in milliseconds to emit
verbatim-grounded `novelc` directives (calendar anchors, date deltas, ages,
immutable physical traits, mortality, instance-qualified physical ownership,
scene co-presence, and explicit note/diary disclosures), then solve global
constraints via the Rust `novelc timeline` compiler.

Any LLM involvement (`--llm-verify` on flagged diagnostics or `--llm-enrich` for
implicit semantics) is strictly secondary and opt-in.
"""
from __future__ import annotations

import collections
import dataclasses
import re
import unicodedata
from typing import Any


_MONTH_MAP: dict[str, int] = {
    "january": 1, "jan": 1,
    "february": 2, "feb": 2,
    "march": 3, "mar": 3,
    "april": 4, "apr": 4,
    "may": 5,
    "june": 6, "jun": 6,
    "july": 7, "jul": 7,
    "august": 8, "aug": 8,
    "september": 9, "sept": 9, "sep": 9,
    "october": 10, "oct": 10,
    "november": 11, "nov": 11,
    "december": 12, "dec": 12,
}

_MONTH_PAT = (
    r"(?:January|February|March|April|May|June|July|August|September|October|November|December|"
    r"Jan\.|Feb\.|Aug\.|Sept\.|Oct\.|Nov\.|Dec\.)"
)
_WEEKDAY_PAT = r"(?:Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday)"

# Unicode-aware Latin proper-name token (handles Dantes/Dantès, Mercédès, Éponine, Bolkónski, etc.)
_UPPER_L = r"A-Z\u00C0-\u00D6\u00D8-\u00DE"
_LOWER_L = r"a-z\u00DF-\u00F6\u00F8-\u00FF"
_NAME_TOK = rf"[{_UPPER_L}][{_LOWER_L}]{{2,18}}"
_NAME_PAIR = rf"{_NAME_TOK}(?:\s+{_NAME_TOK})?"

_ORDINAL_WORDS: dict[str, int] = {
    "first": 1, "second": 2, "third": 3, "fourth": 4, "fifth": 5,
    "sixth": 6, "seventh": 7, "eighth": 8, "ninth": 9, "tenth": 10,
    "eleventh": 11, "twelfth": 12, "thirteenth": 13, "fourteenth": 14,
    "fifteenth": 15, "sixteenth": 16, "seventeenth": 17, "eighteenth": 18,
    "nineteenth": 19, "twentieth": 20, "twenty-first": 21, "twenty-second": 22,
    "twenty-third": 23, "twenty-fourth": 24, "twenty-fifth": 25, "twenty-sixth": 26,
    "twenty-seventh": 27, "twenty-eighth": 28, "twenty-ninth": 29, "thirtieth": 30,
    "thirty-first": 31,
}

_CARDINAL_WORDS: dict[str, int] = {
    "one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6,
    "seven": 7, "eight": 8, "nine": 9, "ten": 10, "eleven": 11, "twelve": 12,
    "thirteen": 13, "fourteen": 14, "fifteen": 15, "sixteen": 16, "seventeen": 17,
    "eighteen": 18, "nineteen": 19, "twenty": 20, "twenty-one": 21, "twenty-two": 22,
    "twenty-three": 23, "twenty-four": 24, "twenty-five": 25, "twenty-six": 26,
    "twenty-seven": 27, "twenty-eight": 28, "twenty-nine": 29, "thirty": 30,
    "thirty-five": 35, "forty": 40, "forty-five": 45, "fifty": 50, "sixty": 60,
    "seventy": 70, "eighty": 80, "ninety": 90,
}

_DAY_PAT = (
    r"(?:(?:3[01]|[12]\d|0?[1-9])(?:st|nd|rd|th)?|"
    + "|".join(sorted(_ORDINAL_WORDS.keys(), key=len, reverse=True))
    + r")"
)

_NUM_WORD_PAT = "|".join(sorted(_CARDINAL_WORDS.keys(), key=len, reverse=True))

_HONORIFICS = (
    r"Mr\.|Mrs\.|Miss|Ms\.|Dr\.|Count|Countess|Professor|Captain|Lady|Sir|Lord|"
    r"Prince|Princess|Baron|Baroness|Duke|Duchess|General|Colonel|Major|Lieutenant|"
    r"Monsieur|Madame|Mademoiselle|M\.|Mme\.?|Inspector|Father|Doctor|King|Queen|Emperor|Abbe|Abb\u00e9"
)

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
    "volume", "appendix", "preface", "introduction", "note", "notes", "entry",
    "january", "february", "march", "april", "may", "june", "july", "august",
    "september", "october", "november", "december", "monday", "tuesday", "wednesday",
    "thursday", "friday", "saturday", "sunday", "god", "lord", "heaven", "earth",
    "dear", "good", "great", "poor", "old", "young", "new", "sir", "madam", "lady",
    "miss", "mrs", "mr", "dr", "count", "professor", "captain", "doctor", "father",
    "mother", "brother", "sister", "uncle", "aunt", "friend", "prince", "princess",
    "general", "colonel", "major", "baron", "duke", "duchess", "king", "queen",
    "emperor", "empress", "monsieur", "madame", "mademoiselle", "inspector", "saint",
    "abbe", "countess", "baroness", "lieutenant", "madamoiselle",
    "england", "london", "france", "paris", "russia", "moscow", "petersburg",
    "vienna", "rome", "italy", "spain", "germany", "austria", "prussia", "europe",
    "america", "bohemia", "transylvania", "waterloo", "marseilles", "marseille",
    "toulon", "lyons", "lyon", "montfermeil", "montreuil", "smolensk", "borodino",
    "austerlitz", "tilsit", "vilna", "vitebsk", "bald", "hills", "whitby", "exeter",
    "bistritz", "carfax", "ingolstadt", "geneva", "chamonix", "archangel",
    "hertfordshire", "derbyshire", "kent", "sussex", "brighton", "netherfield",
    "longbourn", "pemberley", "rosings", "meryton", "baker", "street", "road",
    "house", "hall", "castle", "palace", "church", "abbey", "hotel", "inn", "river",
    "sea", "lake", "mountain", "forest", "bridge", "square", "avenue", "place",
    "gardens", "garden", "park", "lane", "court", "tower", "gate", "prison",
    "french", "english", "russian", "german", "austrian", "spanish", "italian",
    "british", "turkish", "polish", "swiss", "dutch", "greek", "roman", "latin",
    "christian", "catholic", "protestant", "christmas", "easter", "carnival",
    "lent", "morning", "evening", "night", "noon", "midnight", "spring",
    "summer", "autumn", "winter", "today", "tomorrow", "yesterday", "alas", "pray",
    "come", "look", "see", "let", "give", "take", "make", "have", "had", "has",
    "was", "were", "been", "being", "are", "is", "could", "would", "should",
    "might", "must", "shall", "will", "can", "did", "does", "do", "from", "into",
    "upon", "with", "without", "within", "through", "under", "over", "about",
    "above", "below", "between", "among", "during", "against", "toward", "towards",
    "across", "behind", "beside", "beyond", "near", "around", "along", "inside",
    "outside", "another", "other", "people", "men", "women", "man", "woman",
    "child", "children", "boy", "girl", "soldier", "soldiers", "army", "guard",
    "police", "committee", "council", "convention", "republic", "empire", "state",
    "history", "nature", "truth", "life", "death", "time", "world", "love", "fate",
    "providence", "fortune", "justice", "honor", "honour", "glory", "liberty",
    "revolution", "restoration", "barricade", "convent", "sewer", "theatre",
    "gutenberg", "project", "ebook", "license", "foundation", "archive", "etext",
    "watched", "watching", "looked", "looking", "heard", "hearing", "told", "asked",
    "called", "found", "left", "met", "knew", "turned", "walked", "ran", "sat",
    "stood", "felt", "thought", "saw", "seeing", "gave", "took", "kept", "held",
    "entry", "entries", "log", "logs", "terminal", "file", "record",
})

_GENERIC_ITEM_ADJS = frozenset({
    "a", "an", "the", "this", "that", "these", "those", "my", "your", "his", "her",
    "its", "our", "their", "own", "same", "other", "another", "last", "first",
    "second", "next", "whole", "entire", "single", "few", "many", "some", "any",
    "each", "every", "such", "certain", "little", "small", "large", "big", "great",
    "good", "bad", "old", "new", "long", "short", "thin", "thick", "open", "closed",
    "empty", "full", "heavy", "light", "simple", "plain", "common", "usual",
    "ordinary", "mere", "very", "only", "poor", "dear", "fresh", "half", "brief",
})

_PHYSICAL_ITEMS = (
    r"letter|journal|diary|key|ring|will|testament|pistol|revolver|knife|dagger|"
    r"sword|rifle|gun|crucifix|stake|memorandum|telegram|photograph|portrait|"
    r"picture|locket|diamond|jewel|vial|poison|notebook|document|manuscript|"
    r"chest|casket|seal|passport|packet|envelope|necklace|bracelet|amulet|"
    r"brooch|watch|medallion|chalice|wand|lantern|lamp|mirror|flask|phial|purse"
)

_GENERIC_CLASS_NOUNS = frozenset({
    "letter", "letters", "key", "keys", "paper", "papers", "note_paper", "notepaper",
    "note", "notes", "crucifix", "box", "boxes", "ring", "knife", "gun", "pistol",
    "revolver", "book", "journal", "diary", "document", "documents", "coin", "coins",
    "vial", "bottle", "envelope", "packet", "bag", "chest", "portrait", "picture",
    "photograph", "watch", "card", "receipt", "telegram", "memorandum", "sword",
    "dagger", "necklace", "bracelet", "locket", "mirror", "lamp", "lantern", "purse",
})

_TRAIT_COLORS = (
    r"blue|brown|grey|gray|green|black|hazel|amber|violet|red|golden|blonde|blond|"
    r"fair|auburn|white|silver|chestnut|flaxen|dark|raven|sandy|ginger|crimson"
)

# Match standard chapter/book/part headers AND Roman-numeral anthology story headers (e.g. `II. THE RED-HEADED LEAGUE`)
_HEADING_RE = re.compile(
    r"^\s*(?:(?:CHAPTER|BOOK|VOLUME|PART|EPILOGUE|PROLOGUE|LETTER|STAVE|CANTO|ACT|SCENE)\b.*|"
    r"(?:[IVXLCDM]{1,6})\.\s+[A-Z0-9][A-Z0-9\s,'\-:]{2,70})$",
    re.IGNORECASE,
)
_ANTHOLOGY_STORY_RE = re.compile(r"^\s*(?:[IVXLCDM]{1,6})\.\s+[A-Z][A-Z\s,'\-:]{3,70}$")

_NON_YEAR_FOLLOW_RE = re.compile(
    r"^\s*(?:francs?|pounds?|livres?|rubles?|roubles?|dollars?|shillings?|guineas?|"
    r"men|soldiers?|troops?|horse|horses|infantry|cavalry|guns?|cannon|cannons?|"
    r"yards?|feet|foot|miles?|leagues?|paces?|metres?|meters?|kilometres?|versts?|"
    r"tons?|acres?|steps?|copies|volumes?|pages?|lines?|words?|times|guests?|people|souls?)\b",
    re.IGNORECASE,
)

_BARE_YEAR_RE = re.compile(r"\b(1[4-9]\d\d|20[0-2]\d)\b")
_MONTH_YEAR_RE = re.compile(rf"\b(?:{_MONTH_PAT})\s*,?\s*(?:of\s+)?(1[4-9]\d\d|20[0-2]\d)\b", re.IGNORECASE)
_MONTH_SHORT_YEAR_RE = re.compile(rf"\b(?:{_MONTH_PAT})\s*,?\s*'(\d{{2}})\b", re.IGNORECASE)
_HISTORICAL_BACKREF_RE = re.compile(
    r"\b(?:born\s+in|since|before|until|prior\s+to|back\s+in|from\s+\d{4}\s+to|"
    r"between\s+\d{4}\s+and|campaign\s+of|revolution\s+of|treaty\s+of|battle\s+of|"
    r"peace\s+of|war\s+of|king\s+in|emperor\s+in|died\s+in|built\s+in|founded\s+in)\b",
    re.IGNORECASE,
)

# Epistolary journal/diary date prefix: `_6 August._--`, `3 May.--`, `_22 September._`
_JOURNAL_DATE_PREFIX_RE = re.compile(
    rf"^\s*(?:(?:{_DAY_PAT})\s+(?:of\s+)?(?:{_MONTH_PAT})|(?:{_MONTH_PAT})\s+(?:{_DAY_PAT}))"
    rf"(?:\s*,?\s*(1[4-9]\d\d|20[0-2]\d))?[.,]?\s*(?:--|-|:|\.)",
    re.IGNORECASE,
)


@dataclasses.dataclass
class Paragraph:
    index: int
    start_line: int
    end_line: int
    text: str
    heading: str
    chapter_idx: int
    is_story_boundary: bool = False


@dataclasses.dataclass
class EntityRegistry:
    canonical_names: set[str]
    alias_to_canonical: dict[str, str]
    ambiguous_aliases: set[str]
    counts: dict[str, int]

    def resolve(self, raw_name: str) -> str | None:
        cleaned = re.sub(rf"^(?:{_HONORIFICS})\s+", "", raw_name.strip(), flags=re.IGNORECASE)
        cleaned = re.sub(r"['’]s$", "", cleaned).strip()
        key = _slug(cleaned)
        if not key or key in _STOP_NAMES:
            return None
        if key in self.canonical_names:
            return key
        if key in self.alias_to_canonical and key not in self.ambiguous_aliases:
            return self.alias_to_canonical[key]
        return None


def _ascii_fold(s: str) -> str:
    return "".join(
        ch for ch in unicodedata.normalize("NFKD", s) if not unicodedata.combining(ch)
    )


def _slug(s: str) -> str:
    folded = _ascii_fold(s).strip().lower()
    return re.sub(r"[^a-z0-9]+", "_", folded).strip("_")


def _clean_text(s: str) -> str:
    return (
        s.replace("\u2018", "'")
        .replace("\u2019", "'")
        .replace("\u201c", '"')
        .replace("\u201d", '"')
        .replace("\u2014", " -- ")
        .replace("\u2013", "-")
    )


def _strip_italics(s: str) -> str:
    return re.sub(r"_([^_]{1,80})_", r"\1", s)


def _parse_day(tok: str) -> int | None:
    t = tok.strip().lower()
    if t in _ORDINAL_WORDS:
        return _ORDINAL_WORDS[t]
    m = re.match(r"^(\d{1,2})(?:st|nd|rd|th)?$", t)
    if m:
        d = int(m.group(1))
        if 1 <= d <= 31:
            return d
    return None


def _parse_month(tok: str) -> int | None:
    t = tok.strip().lower().rstrip(".")
    return _MONTH_MAP.get(t)


def _parse_small_int(tok: str) -> int | None:
    t = tok.strip().lower()
    if t.isdigit():
        return int(t)
    return _CARDINAL_WORDS.get(t)


def _fmt_date(year: int | None, month: int, day: int) -> str | None:
    max_days = (0, 31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31)
    if not (1 <= month <= 12) or not (1 <= day <= max_days[month]):
        return None
    if year is not None:
        return f"{year:04d}-{month:02d}-{day:02d}"
    return f"{month:02d}-{day:02d}"


def strip_gutenberg_boilerplate(text: str) -> tuple[str, int]:
    """Strip Project Gutenberg header/footer if present; return `(body, line_offset)`."""
    lines = text.splitlines()
    start_idx = 0
    end_idx = len(lines)
    for i, ln in enumerate(lines):
        if "*** START OF" in ln:
            start_idx = i + 1
            break
    for i in range(len(lines) - 1, start_idx, -1):
        if "*** END OF" in lines[i]:
            end_idx = i
            break
    return "\n".join(lines[start_idx:end_idx]), start_idx


def segment_paragraphs(text: str, *, line_offset: int = 0) -> list[Paragraph]:
    """Unwrap hard-wrapped prose into logical paragraphs with exact 1-based source line spans."""
    lines = text.splitlines()
    paras: list[Paragraph] = []
    buf: list[str] = []
    st = 1
    cur_head = "Opening"
    chap_idx = 1

    def _flush(end_ln: int) -> None:
        nonlocal cur_head, chap_idx
        if not buf:
            return
        raw = re.sub(r"\s+", " ", " ".join(buf)).strip()
        if not raw:
            buf.clear()
            return
        clean = _strip_italics(_clean_text(raw))
        is_story = False
        if _HEADING_RE.match(clean) and len(clean) < 120:
            cur_head = clean
            chap_idx += 1
            is_story = bool(_ANTHOLOGY_STORY_RE.match(clean))
        paras.append(
            Paragraph(
                index=len(paras),
                start_line=st + line_offset,
                end_line=end_ln + line_offset,
                text=clean,
                heading=cur_head,
                chapter_idx=chap_idx,
                is_story_boundary=is_story,
            )
        )
        buf.clear()

    for idx, ln in enumerate(lines, 1):
        if not ln.strip():
            _flush(idx - 1)
            continue
        if not buf:
            st = idx
        buf.append(ln.strip())
    _flush(len(lines))
    return paras


def build_entity_registry(paras: list[Paragraph]) -> EntityRegistry:
    """Build a Unicode-aware canonical character registry with ambiguity-safe alias resolution."""
    full_name_re = re.compile(rf"\b({_NAME_TOK})\s+({_NAME_TOK})\b")
    hon_re = re.compile(rf"\b(?:{_HONORIFICS})\s+({_NAME_TOK})\b")
    subject_re = re.compile(
        rf"\b({_NAME_TOK})\s+(?:said|asked|replied|answered|cried|whispered|thought|"
        r"felt|knew|looked|turned|walked|entered|smiled|nodded|died|gave|handed|took|held)\b"
    )

    full_counts: collections.Counter[tuple[str, str]] = collections.Counter()
    single_counts: collections.Counter[str] = collections.Counter()
    hon_counts: collections.Counter[str] = collections.Counter()

    for p in paras:
        if len(p.text) < 20 and _HEADING_RE.match(p.text):
            continue
        for m in full_name_re.finditer(p.text):
            fl, ll = _slug(m.group(1)), _slug(m.group(2))
            if not fl or not ll or fl in _STOP_NAMES or ll in _STOP_NAMES:
                continue
            full_counts[(fl, ll)] += 1
        for m in hon_re.finditer(p.text):
            nm = _slug(m.group(1))
            if nm and nm not in _STOP_NAMES:
                hon_counts[nm] += 1
        for m in subject_re.finditer(p.text):
            nm = _slug(m.group(1))
            if nm and nm not in _STOP_NAMES:
                single_counts[nm] += 1

    canonical: set[str] = set()
    alias_candidates: dict[str, set[str]] = collections.defaultdict(set)
    counts: dict[str, int] = {}

    for (fl, ll), cnt in full_counts.items():
        if cnt >= 2 or (cnt == 1 and (single_counts[fl] >= 3 or hon_counts[ll] >= 3)):
            slug = f"{fl}_{ll}"
            canonical.add(slug)
            counts[slug] = cnt + single_counts[fl] + hon_counts[ll]
            alias_candidates[fl].add(slug)
            alias_candidates[ll].add(slug)

    for nm, cnt in (single_counts + hon_counts).items():
        if nm in _STOP_NAMES:
            continue
        if cnt >= 3 and nm not in alias_candidates:
            canonical.add(nm)
            counts[nm] = cnt

    alias_to_canonical: dict[str, str] = {}
    ambiguous: set[str] = set()
    for alias, targets in alias_candidates.items():
        if len(targets) == 1:
            alias_to_canonical[alias] = next(iter(targets))
        else:
            ambiguous.add(alias)

    return EntityRegistry(
        canonical_names=canonical,
        alias_to_canonical=alias_to_canonical,
        ambiguous_aliases=ambiguous,
        counts=counts,
    )


def _extract_valid_years(text: str) -> list[int]:
    """Return 4-digit years in text that are not followed by currency/unit/troop nouns."""
    years: list[int] = []
    for m in _BARE_YEAR_RE.finditer(text):
        after = text[m.end() : m.end() + 25]
        if _NON_YEAR_FOLLOW_RE.match(after):
            continue
        yr = int(m.group(1))
        if 1000 <= yr <= 2100:
            years.append(yr)
    return years


def _extract_dates_in_span(text: str) -> list[tuple[int, int, int | None, int, int, str]]:
    """
    Find explicit calendar dates in `text`.
    Returns sorted non-overlapping list of `(start, end, year_or_none, month, day, raw_str)`.
    """
    re_mdy = re.compile(
        rf"\b(?P<mon>{_MONTH_PAT})\s+(?:the\s+)?(?P<day>{_DAY_PAT})"
        rf"(?:\s*,?\s*(?:in\s+the\s+year\s+|of\s+)?(?P<yr>1[4-9]\d\d|20[0-2]\d))?\b",
        re.IGNORECASE,
    )
    re_dmy = re.compile(
        rf"\b(?:the\s+)?(?P<day>{_DAY_PAT})\s+(?:day\s+of\s+|of\s+)?(?P<mon>{_MONTH_PAT})"
        rf"(?:\s*,?\s*(?:in\s+the\s+year\s+|of\s+)?(?P<yr>1[4-9]\d\d|20[0-2]\d))?\b",
        re.IGNORECASE,
    )

    hits: list[tuple[int, int, int | None, int, int, str]] = []
    for pat in (re_mdy, re_dmy):
        for m in pat.finditer(text):
            mon = _parse_month(m.group("mon"))
            day = _parse_day(m.group("day"))
            if mon is None or day is None:
                continue
            yr_s = m.group("yr")
            yr: int | None = None
            if yr_s:
                after = text[m.end() : m.end() + 20]
                if not _NON_YEAR_FOLLOW_RE.match(after):
                    yr = int(yr_s)
            if _fmt_date(yr, mon, day) is None:
                continue
            hits.append((m.start(), m.end(), yr, mon, day, m.group(0)))

    hits.sort(key=lambda h: (h[0], -(h[1] - h[0])))
    out: list[tuple[int, int, int | None, int, int, str]] = []
    for h in hits:
        if out and h[0] < out[-1][1]:
            continue
        out.append(h)
    return out


# Calendar anchor patterns
_ANCHOR_WD_MDY_RE = re.compile(
    rf"\b(?P<wd>{_WEEKDAY_PAT})\s*,?\s*(?:the\s+)?(?P<mon>{_MONTH_PAT})\s+(?:the\s+)?(?P<day>{_DAY_PAT})"
    rf"(?:\s*,?\s*(?:of\s+)?(?P<yr>1[4-9]\d\d|20[0-2]\d))?\b",
    re.IGNORECASE,
)
_ANCHOR_WD_DMY_RE = re.compile(
    rf"\b(?P<wd>{_WEEKDAY_PAT})\s*,?\s*(?:the\s+)?(?P<day>{_DAY_PAT})\s+(?:day\s+of\s+|of\s+)?(?P<mon>{_MONTH_PAT})"
    rf"(?:\s*,?\s*(?:of\s+)?(?P<yr>1[4-9]\d\d|20[0-2]\d))?\b",
    re.IGNORECASE,
)
_ANCHOR_DATE_WAS_WD_RE = re.compile(
    rf"\b(?:(?P<mon1>{_MONTH_PAT})\s+(?:the\s+)?(?P<day1>{_DAY_PAT})|(?:the\s+)?(?P<day2>{_DAY_PAT})\s+(?:day\s+of\s+|of\s+)?(?P<mon2>{_MONTH_PAT}))"
    rf"(?:\s*,?\s*(?:of\s+)?(?P<yr>1[4-9]\d\d|20[0-2]\d))?"
    rf"(?:\s*,?\s*(?:which\s+)?(?:was|is|being|fell\s+on|happened\s+to\s+be)\s+(?:on\s+)?(?:a\s+)?)(?P<wd>{_WEEKDAY_PAT})\b",
    re.IGNORECASE,
)

_ELAPSED_DELTA_RE = re.compile(
    rf"\b(?P<num>\d{{1,3}}|{_NUM_WORD_PAT})\s+(?P<unit>days?|weeks?|months?|years?)\s*"
    rf"(?:to\s+a\s+day|later|after(?:wards?)?|since|earlier|before|elapsed|had\s+passed|passed|after\s+that|from\s+that)\b",
    re.IGNORECASE,
)

_AGO_RE = re.compile(
    rf"\b(?:just\s+|exactly\s+|precisely\s+)?(?P<num>\d{{1,3}}|{_NUM_WORD_PAT})\s+(?P<unit>days?|weeks?|months?|years?)\s+ago\b",
    re.IGNORECASE,
)
_TODAY_WD_RE = re.compile(
    rf"\b(?:to-?day\s+is|this\s+is|it\s+is)\s+(?P<wd>{_WEEKDAY_PAT})\b",
    re.IGNORECASE,
)
_DATED_CUE_RE = re.compile(
    r"\b(?:dated|date\s+of|bore\s+the\s+date|postmark(?:ed)?|of\s+the\s+date|paper\s+of|notice|announcement|cardboard)\b",
    re.IGNORECASE,
)
_TODAY_DATE_CUE_RE = re.compile(
    r"\b(?:to-?day|this\s+(?:very\s+)?(?:morning|day|evening)|just\s+now|dated\s+to-?day|this\s+is\s+the)\b",
    re.IGNORECASE,
)

_AGE_PAT_1 = re.compile(
    rf"\b(?:(?:{_HONORIFICS})\s+)?(?P<name>{_NAME_PAIR})\s+"
    rf"(?:was|is)\s+(?:now\s+|then\s+)?(?P<num>\d{{1,2}}|{_NUM_WORD_PAT})\s+years\s+(?:old|of\s+age)\b"
)
_AGE_PAT_2 = re.compile(
    rf"\b(?:(?:{_HONORIFICS})\s+)?(?P<name>{_NAME_PAIR})\s*,\s*"
    rf"aged\s+(?P<num>\d{{1,2}}|{_NUM_WORD_PAT})\b"
)

_ATTR_MODS = r"(?:bright|dark|deep|large|small|soft|clear|sharp|piercing|keen|long|short|thick|curly|wavy|straight|glossy|fine|beautiful|sparkling|expressive|heavy)"
_ATTR_POSS_RE = re.compile(
    rf"\b(?P<name>{_NAME_PAIR})'s\s+(?:{_ATTR_MODS}\s+)?(?P<val>{_TRAIT_COLORS})\s+(?P<trait>eyes|hair|beard)\b"
)
_ATTR_HAD_RE = re.compile(
    rf"\b(?P<name>{_NAME_PAIR})\s+(?:had|has|with)\s+(?:(?:a|the|very|rather)\s+)?(?:{_ATTR_MODS}\s+)?"
    rf"(?P<val>{_TRAIT_COLORS})\s+(?P<trait>eyes|hair|beard)\b"
)
_ATTR_PRONOUN_RE = re.compile(
    rf"\b(?:his|her)\s+(?:{_ATTR_MODS}\s+)?(?P<val>{_TRAIT_COLORS})\s+(?P<trait>eyes|hair|beard)\b",
    re.IGNORECASE,
)
_ATTR_1P_RE = re.compile(
    rf"\b(?:I\s+(?:have|had)|my)\s+(?:(?:(?:long|short|thick|curly|wavy|straight|glossy|fine|icy|bright|deep|large|small|soft|clear|sharp|piercing|keen|ebony|raven|waist-length|shoulder-length|jet|dark|pale|big|wide)\s+){{0,3}})(?P<val>{_TRAIT_COLORS})\s+(?P<trait>eyes|hair|beard)\b",
    re.IGNORECASE,
)
_TRANSIENT_RED_EYE_RE = re.compile(r"\b(?:cry|crying|cried|tears|bloodshot|tired|sleep|smoke|dust|weeping|wept|swollen|puffy)\b", re.IGNORECASE)

# Permanent injury / war-wound / missing-limb tracking (1st-person `narrator` & 3rd-person characters)
_BODY_PARTS = r"shoulder|leg|arm|chest|knee|thigh|hip|ankle|wrist|hand|foot|neck|cheek|forehead|brow"
_WOUND_WEAPONS = r"(?:[A-Za-z]+\s+)?(?:bullet|ball|shot|arrow|blade|sword|knife|dagger|lance|spear|sabre|bayonet|shrapnel)"
_WOUND_1P_STRUCK_RE = re.compile(
    rf"\bI\s+(?:was\s+struck|was\s+shot|was\s+wounded|received\s+a\s+wound)\s+(?:on|in)\s+(?:the|my)\s+(?P<part>{_BODY_PARTS})\s+(?:by|with)\s+(?:a|an)\s+{_WOUND_WEAPONS}\b",
    re.IGNORECASE,
)
_WOUND_1P_NURSING_RE = re.compile(
    rf"\bmy\s+(?:wounded|shattered|scarred|injured)\s+(?P<part>{_BODY_PARTS})\b",
    re.IGNORECASE,
)
_WOUND_1P_HAD_BULLET_RE = re.compile(
    rf"\bI\s+had\s+(?:a|an)\s+{_WOUND_WEAPONS}\s+(?:through|in|into|lodged\s+in)\s+(?:my|the)\s+(?P<part>{_BODY_PARTS})\b",
    re.IGNORECASE,
)
_MISSING_LIMB_1P_RE = re.compile(
    r"\bI\s+(?:had\s+)?lost\s+my\s+(?P<side>left|right)\s+(?P<limb>arm|hand|leg|foot|eye|ear)\b",
    re.IGNORECASE,
)
_MISSING_LIMB_3P_RE = re.compile(
    rf"\b(?P<name>{_NAME_PAIR})\s+(?:had\s+)?lost\s+(?:his|her)\s+(?P<side>left|right)\s+(?P<limb>arm|hand|leg|foot|eye|ear)\b"
)

# Attire / equipment physical-state precondition (e.g., stripping naked then using pockets)
_ATTIRE_STRIP_1P_RE = re.compile(
    r"\bI\s+(?:pulled\s+off|took\s+off|stripped\s+off|threw\s+off|cast\s+off)\s+(?:all\s+)?my\s+(?:clothes|cloaths|garments)\b|\bI\s+stripped\s+(?:myself\s+)?naked\b",
    re.IGNORECASE,
)
_ATTIRE_DRESS_1P_RE = re.compile(
    r"\bI\s+(?:put\s+on|donned|dressed\s+(?:myself\s+)?in|rummag(?:ed|ing)\s+for|found\s+some|got\s+some|slipped\s+on|swam\s+on\s+board\s+in)\s+[^.!?;]{0,30}\b(?:clothes|cloaths|shirt|coat|breeches|trousers|jacket|garments|linen)\b|\bI\s+dressed\s+myself\b",
    re.IGNORECASE,
)
_POCKET_USE_1P_RE = re.compile(
    r"\b(?:filled|stuffed|crammed|emptied)\s+my\s+pockets?\b|\bput\s+[^.!?;]{1,35}\b(?:in|into)\s+my\s+pockets?\b",
    re.IGNORECASE,
)


def _sentence_snippet(text: str, pos: int, max_len: int = 160) -> str:
    left = max(text.rfind(".", 0, pos), text.rfind("!", 0, pos), text.rfind("?", 0, pos))
    right_candidates = [i for i in (text.find(".", pos), text.find("!", pos), text.find("?", pos)) if i >= 0]
    right = min(right_candidates) + 1 if right_candidates else len(text)
    sent = text[left + 1 : right].strip()
    if len(sent) > max_len:
        half = max_len // 2
        rel = max(0, pos - (left + 1))
        s0 = max(0, rel - half)
        sent = sent[s0 : s0 + max_len].strip()
    return sent


def _sole_paragraph_actor(text: str, entities: EntityRegistry) -> str | None:
    """Return the unique canonical character named as a non-possessive/non-object actor in `text`."""
    found: set[str] = set()
    for m in re.finditer(rf"\b(?:(?:{_HONORIFICS})\s+)?({_NAME_PAIR})\b", text):
        # Skip possessive object mentions like `"her silver eyes looking up into Jetstream's"`
        if text[m.end() : m.end() + 2] in ("'s", "\u2019s"):
            continue
        before = text[max(0, m.start() - 18) : m.start()]
        if re.search(r"\b(?:into|at|to|toward|towards|for|with|from|against)\s+$", before, re.I):
            continue
        who = entities.resolve(m.group(1))
        if who:
            found.add(who)
            if len(found) > 1:
                return None
    return next(iter(found)) if len(found) == 1 else None


def scan_calendar_deterministic(
    paras: list[Paragraph],
    entities: EntityRegistry,
) -> tuple[list[dict[str, Any]], dict[str, int]]:
    """
    Tier-1 deterministic Pass-6 extractor:
      - `@calendar_anchor` (exact Gregorian/Julian & yearless Mod-7, plus epistolary journal headers)
      - `@date_delta` (local-window two-date deltas <= 240 chars) & symbolic `@date_bind`
      - `@age` (when explicit year is present in paragraph/heading)
      - `@attr` (immutable eyes/hair/beard traits for unambiguous canonical characters)
    """
    events: list[dict[str, Any]] = []
    stats = {"anchors": 0, "deltas": 0, "bindings": 0, "ages": 0, "attrs": 0}

    # Estimate manuscript's dominant century (e.g. 1800, 1900, 2000) to resolve shorthand `'89` dates
    century_counts: collections.Counter[int] = collections.Counter()
    for p in paras:
        for y in _extract_valid_years(p.text):
            century_counts[(y // 100) * 100] += 1
    dominant_century: int | None = century_counts.most_common(1)[0][0] if century_counts else None

    active_year: int | None = None
    active_year_chap: int = -1
    current_journal_date: str | None = None
    current_journal_chap: int = -1
    recent_dated_events: list[tuple[int, int, str, int, str]] = []

    for pi_idx, p in enumerate(paras):
        txt = p.text
        prev_txt = paras[pi_idx - 1].text if pi_idx > 0 and paras[pi_idx - 1].chapter_idx == p.chapter_idx else ""
        next_txt = paras[pi_idx + 1].text if pi_idx + 1 < len(paras) and paras[pi_idx + 1].chapter_idx == p.chapter_idx else ""
        is_head = _HEADING_RE.match(txt) is not None and len(txt) < 120

        # Reset anthology-story state on Roman-numeral story boundaries (e.g. Sherlock Holmes stories)
        if p.is_story_boundary:
            active_year = None
            active_year_chap = -1
            current_journal_date = None

        # Update active_year from headings, explicit full dates, `Month, Year`, `Month, 'YY`, or paragraph-opening narrative year
        yrs = _extract_valid_years(txt)
        dates_in_p = _extract_dates_in_span(txt)
        short_yr_matches = _MONTH_SHORT_YEAR_RE.findall(txt) if dominant_century is not None else []
        if is_head and yrs:
            active_year = yrs[-1]
            active_year_chap = p.chapter_idx
        elif (yrs or short_yr_matches) and not _HISTORICAL_BACKREF_RE.search(txt):
            explicit_date_yrs = [d[2] for d in dates_in_p if d[2] is not None]
            my_matches = _MONTH_YEAR_RE.findall(txt)
            if explicit_date_yrs:
                active_year = explicit_date_yrs[-1]
                active_year_chap = p.chapter_idx
            elif my_matches:
                active_year = int(my_matches[-1])
                active_year_chap = p.chapter_idx
            elif short_yr_matches and dominant_century is not None:
                active_year = dominant_century + int(short_yr_matches[-1])
                active_year_chap = p.chapter_idx
            elif yrs and re.match(
                r"^(?:In|It\s+was\s+(?:in\s+)?|On\s+|During\s+|The\s+year\s+|One\s+night\s+in\s+)(?:the\s+year\s+)?(?:[A-Za-z]+\s*,?\s*)?(1[4-9]\d\d|20[0-2]\d)\b",
                txt,
            ):
                active_year = yrs[0]
                active_year_chap = p.chapter_idx

        para_has_explicit_year = yrs[-1] if (yrs and not _HISTORICAL_BACKREF_RE.search(txt)) else None
        # Carry active_year forward within the same story/arc (up to 4 chapters without reset)
        inherited_year = (
            para_has_explicit_year
            if para_has_explicit_year is not None
            else (active_year if (active_year is not None and (p.chapter_idx - active_year_chap) <= 6) else None)
        )

        # Track epistolary journal entry date headers (`_6 August._-- ...`, `3 May.-- ...`)
        jm = _JOURNAL_DATE_PREFIX_RE.match(txt)
        if jm and dates_in_p and dates_in_p[0][0] < 12:
            d0 = dates_in_p[0]
            jyr = d0[2] if d0[2] is not None else inherited_year
            current_journal_date = _fmt_date(jyr, d0[3], d0[4])
            current_journal_chap = p.chapter_idx
        elif is_head:
            current_journal_date = None

        # 1. Calendar anchors (`Weekday, Month Day[, Year]` / `Weekday, Day Month[, Year]` / `Date was Weekday`)
        seen_anchor_spans: list[tuple[int, int]] = []

        def _emit_anchor(start: int, end: int, wd: str, mon_s: str, day_s: str, yr_s: str | None) -> None:
            for s0, e0 in seen_anchor_spans:
                if start < e0 and end > s0:
                    return
            mon = _parse_month(mon_s)
            day = _parse_day(day_s)
            if mon is None or day is None:
                return
            yr = int(yr_s) if yr_s else inherited_year
            d_str = _fmt_date(yr, mon, day)
            if not d_str:
                return
            seen_anchor_spans.append((start, end))
            events.append({
                "kind": "calendar_anchor",
                "chap": p.chapter_idx,
                "line": p.start_line,
                "date": d_str,
                "weekday": wd.capitalize(),
                "quote": _sentence_snippet(txt, start),
            })
            stats["anchors"] += 1

        for m in _ANCHOR_WD_MDY_RE.finditer(txt):
            _emit_anchor(m.start(), m.end(), m.group("wd"), m.group("mon"), m.group("day"), m.group("yr"))
        for m in _ANCHOR_WD_DMY_RE.finditer(txt):
            _emit_anchor(m.start(), m.end(), m.group("wd"), m.group("mon"), m.group("day"), m.group("yr"))
        for m in _ANCHOR_DATE_WAS_WD_RE.finditer(txt):
            mon_s = m.group("mon1") or m.group("mon2")
            day_s = m.group("day1") or m.group("day2")
            _emit_anchor(m.start(), m.end(), m.group("wd"), mon_s, day_s, m.group("yr"))

        # Epistolary `"Today is Saturday"` inside a dated journal entry
        if current_journal_date and current_journal_chap == p.chapter_idx:
            tm_j = _TODAY_WD_RE.search(txt)
            if tm_j and not seen_anchor_spans:
                events.append({
                    "kind": "calendar_anchor",
                    "chap": p.chapter_idx,
                    "line": p.start_line,
                    "date": current_journal_date,
                    "weekday": tm_j.group("wd").capitalize(),
                    "quote": _sentence_snippet(txt, tm_j.start()),
                })
                stats["anchors"] += 1

        # 2. Local-window explicit two-date elapsed duration (`@date_delta` within <= 240 chars)
        if len(dates_in_p) >= 2:
            for dm in _ELAPSED_DELTA_RE.finditer(txt):
                val = _parse_small_int(dm.group("num"))
                unit = dm.group("unit").lower()
                if not val or val <= 0:
                    continue
                # Find the closest two distinct dates within 240 characters of the duration phrase
                nearby = [d for d in dates_in_p if abs(d[0] - dm.start()) <= 240]
                if len(nearby) < 2:
                    continue
                nearby.sort(key=lambda d: d[0])
                d1, d2 = nearby[0], nearby[-1]
                y1 = d1[2] if d1[2] is not None else d2[2]
                y2 = d2[2] if d2[2] is not None else d1[2]
                s1 = _fmt_date(y1, d1[3], d1[4])
                s2 = _fmt_date(y2, d2[3], d2[4])
                if s1 and s2 and s1 != s2:
                    events.append({
                        "kind": "date_delta",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "date_a": s1,
                        "date_b": s2,
                        "val": val,
                        "unit": unit,
                        "quote": _sentence_snippet(txt, dm.start(), max_len=180),
                    })
                    stats["deltas"] += 1
                    break

        # 3. Symbolic scene-today binding (`dated <DateA> ... <N> <unit> ago` + `To-day is <Weekday>`)
        sym_lbl = f"ch{p.chapter_idx:03d}_today"
        if dates_in_p:
            ago_m = _AGO_RE.search(txt)
            if ago_m:
                val = _parse_small_int(ago_m.group("num"))
                unit = ago_m.group("unit").lower()
                prior_dates = [d for d in dates_in_p if d[0] < ago_m.start() and (ago_m.start() - d[1]) <= 160]
                target_d = prior_dates[-1] if prior_dates else None
                if target_d and val:
                    d_str = _fmt_date(target_d[2] or inherited_year, target_d[3], target_d[4])
                    if d_str:
                        events.append({
                            "kind": "date_delta",
                            "chap": p.chapter_idx,
                            "line": p.start_line,
                            "date_a": d_str,
                            "date_b": sym_lbl,
                            "val": val,
                            "unit": unit,
                            "quote": _sentence_snippet(txt, ago_m.start()),
                        })
                        stats["deltas"] += 1
                        recent_dated_events.append((p.chapter_idx, p.index, d_str, p.start_line, _sentence_snippet(txt, ago_m.start())))
            elif any(c == p.chapter_idx and (p.index - pi) <= 120 for c, pi, _, _, _ in recent_dated_events):
                neighbor_ctx = f"{prev_txt} {txt} {next_txt}"
                for d in dates_in_p:
                    if d[2] is not None:
                        d_str = _fmt_date(d[2], d[3], d[4])
                        if d_str and (_TODAY_DATE_CUE_RE.search(neighbor_ctx) or _DATED_CUE_RE.search(neighbor_ctx)):
                            events.append({
                                "kind": "date_bind",
                                "chap": p.chapter_idx,
                                "line": p.start_line,
                                "label": sym_lbl,
                                "date": d_str,
                                "quote": _sentence_snippet(txt, d[0]),
                            })
                            stats["bindings"] += 1
                            break

        tm = _TODAY_WD_RE.search(txt)
        if tm and any(c == p.chapter_idx and (p.index - pi) <= 120 for c, pi, _, _, _ in recent_dated_events):
            events.append({
                "kind": "calendar_anchor",
                "chap": p.chapter_idx,
                "line": p.start_line,
                "date": sym_lbl,
                "weekday": tm.group("wd").capitalize(),
                "quote": _sentence_snippet(txt, tm.start()),
            })
            stats["anchors"] += 1

        # 4. Linear age progression (`@age`)
        if para_has_explicit_year is not None:
            for pat in (_AGE_PAT_1, _AGE_PAT_2):
                for m in pat.finditer(txt):
                    before = txt[max(0, m.start() - 25) : m.start()]
                    if re.search(r"\b(?:about|nearly|almost|around|some|over|under)\s*$", before, re.I):
                        continue
                    who = entities.resolve(m.group("name"))
                    age_v = _parse_small_int(m.group("num"))
                    if who and age_v is not None and 1 <= age_v <= 120:
                        events.append({
                            "kind": "age",
                            "chap": p.chapter_idx,
                            "line": p.start_line,
                            "who": who,
                            "year": para_has_explicit_year,
                            "age": age_v,
                            "quote": _sentence_snippet(txt, m.start()),
                        })
                        stats["ages"] += 1

        # 5. Immutable physical attributes (`@attr`) with unambiguous paragraph-local coreference
        matched_attr = False
        for pat in (_ATTR_POSS_RE, _ATTR_HAD_RE):
            for m in pat.finditer(txt):
                who = entities.resolve(m.group("name"))
                if not who:
                    continue
                val = m.group("val").lower()
                trait = m.group("trait").lower()
                events.append({
                    "kind": "attr",
                    "chap": p.chapter_idx,
                    "line": p.start_line,
                    "who": who,
                    "trait": trait,
                    "value": val,
                    "quote": _sentence_snippet(txt, m.start()),
                })
                stats["attrs"] += 1
                matched_attr = True

        if not matched_attr:
            pm = _ATTR_PRONOUN_RE.search(txt)
            if pm:
                sole = _sole_paragraph_actor(txt, entities)
                if sole:
                    events.append({
                        "kind": "attr",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "pos": pm.start(),
                        "who": sole,
                        "trait": pm.group("trait").lower(),
                        "value": pm.group("val").lower(),
                        "quote": _sentence_snippet(txt, pm.start()),
                    })
                    stats["attrs"] += 1

        # 5b. 1st-person narrator physical attributes (`I have icy blue eyes`, `my crimson eyes`)
        for m1p in _ATTR_1P_RE.finditer(txt):
            if txt[: m1p.start()].count('"') % 2 == 1:
                continue
            val = m1p.group("val").lower()
            trait = m1p.group("trait").lower()
            if trait == "eyes" and val == "red" and _TRANSIENT_RED_EYE_RE.search(txt[max(0, m1p.start() - 50) : m1p.end() + 50]):
                continue
            events.append({
                "kind": "attr",
                "chap": p.chapter_idx,
                "line": p.start_line,
                "pos": m1p.start(),
                "who": "narrator",
                "trait": trait,
                "value": val,
                "quote": _sentence_snippet(txt, m1p.start()),
            })
            stats["attrs"] += 1

        # 6. Permanent wound / scar / missing-limb tracking (1st-person `narrator` & 3rd-person characters)
        for wpat in (_WOUND_1P_STRUCK_RE, _WOUND_1P_NURSING_RE, _WOUND_1P_HAD_BULLET_RE):
            wm = wpat.search(txt)
            if wm:
                # Guard against quoted speech from a different speaker inside 1st-person narrative
                if txt[: wm.start()].count('"') % 2 == 1:
                    continue
                events.append({
                    "kind": "attr",
                    "chap": p.chapter_idx,
                    "line": p.start_line,
                    "pos": wm.start(),
                    "who": "narrator",
                    "trait": "wound_location",
                    "value": wm.group("part").lower(),
                    "quote": _sentence_snippet(txt, wm.start()),
                })
                stats["attrs"] += 1
                break

        ml1 = _MISSING_LIMB_1P_RE.search(txt)
        if ml1 and txt[: ml1.start()].count('"') % 2 == 0:
            events.append({
                "kind": "attr",
                "chap": p.chapter_idx,
                "line": p.start_line,
                "pos": ml1.start(),
                "who": "narrator",
                "trait": f"missing_{ml1.group('limb').lower()}",
                "value": ml1.group("side").lower(),
                "quote": _sentence_snippet(txt, ml1.start()),
            })
            stats["attrs"] += 1

        for ml3 in _MISSING_LIMB_3P_RE.finditer(txt):
            who = entities.resolve(ml3.group("name"))
            if who:
                events.append({
                    "kind": "attr",
                    "chap": p.chapter_idx,
                    "line": p.start_line,
                    "pos": ml3.start(),
                    "who": who,
                    "trait": f"missing_{ml3.group('limb').lower()}",
                    "value": ml3.group("side").lower(),
                    "quote": _sentence_snippet(txt, ml3.start()),
                })
                stats["attrs"] += 1

    return events, stats


# Ownership, Mortality, Co-Presence & Surface Provenance patterns
_OPT_ADV = r"(?:(?:then|suddenly|slowly|quietly|quickly|immediately|carefully|silently|promptly|again)\s+)?"

_DIE_PAT = re.compile(
    rf"\b(?:(?:{_HONORIFICS})\s+)?(?P<name>{_NAME_PAIR})\s+"
    r"(?:died|perished|expired|was\s+killed|was\s+slain|was\s+murdered|was\s+executed|"
    r"was\s+hanged|was\s+beheaded|fell\s+dead|lay\s+dead|is\s+dead)\b"
)
_DIE_GUARD_BEFORE = re.compile(
    r"\b(?:not|never|almost|nearly|if|would|might|could|should|before|unless|until|"
    r"whether|suppose|feared|dreaded|thought|believed|dreamed|pretended|as\s+if|"
    r"rather\s+than|had|wish|lest|about\s+to|said\s+that|rumor|rumour|reported\s+that|"
    r"heard\s+that|years\s+after|since|when)\s*$",
    re.IGNORECASE,
)
_DIE_GUARD_AFTER = re.compile(
    r"^\s*(?:years?\s+ago|months?\s+ago|long\s+ago|in\s+1[0-9]{3}|before\s+the|of\s+laughter|of\s+shame|away|down|out)\b",
    re.IGNORECASE,
)

_ITEM_QUALIFIED_PAT = (
    rf"(?:(?P<owner>{_NAME_TOK})'s\s+(?P<item1>{_PHYSICAL_ITEMS})|"
    rf"(?:the|a|an|his|her|their|my)\s+(?P<adj>[a-z]{{3,16}})\s+(?P<item2>{_PHYSICAL_ITEMS})|"
    rf"(?:the|a|an)\s+(?P<item3>{_PHYSICAL_ITEMS})\s+of\s+(?:the\s+)?(?P<of_qual>[A-Za-z]{{3,18}}))"
)

_TRANSFER_GIVE_RE = re.compile(
    rf"\b(?P<src>{_NAME_PAIR})\s+{_OPT_ADV}"
    r"(?:gave|handed|delivered|sent|passed|returned|presented|entrusted)\s+"
    + _ITEM_QUALIFIED_PAT
    + rf"\s+to\s+(?:(?:{_HONORIFICS})\s+)?(?P<dst>{_NAME_PAIR})\b"
)
_DESTROY_RE = re.compile(
    rf"\b(?P<actor>{_NAME_PAIR})\s+{_OPT_ADV}"
    r"(?:burned|burnt|destroyed|smashed|shattered|crushed|melted|tore\s+up|threw\s+into\s+the\s+fire)\s+"
    + _ITEM_QUALIFIED_PAT
    + r"\b"
)
_BORROW_READ_RE = re.compile(
    rf"\b(?P<actor>{_NAME_PAIR})\s+{_OPT_ADV}"
    r"(?:read|perused|examined|inspected|studied|glanced\s+at|looked\s+at)\s+"
    + _ITEM_QUALIFIED_PAT
    + r"\b"
)
_USE_WITH_RE = re.compile(
    rf"\b(?P<actor>{_NAME_PAIR})\s+{_OPT_ADV}"
    r"(?:unlocked|locked|cut|stabbed|fired|shot|struck|sealed|signed|pried)\s+"
    r"[^.!?;]{1,45}\bwith\s+"
    + _ITEM_QUALIFIED_PAT
    + r"\b"
)
_HOLD_RE = re.compile(
    rf"\b(?P<actor>{_NAME_PAIR})\s+{_OPT_ADV}"
    r"(?:pocketed|seized|snatched|stole|clutched|grasped|drew|picked\s+up|took)\s+"
    + _ITEM_QUALIFIED_PAT
    + r"\b"
)

_SHARE_NOTES_GIVE_RE = re.compile(
    rf"\b(?P<src>{_NAME_PAIR})\s+{_OPT_ADV}"
    r"(?:gave|handed|sent|showed|lent)\s+(?:his|her|their)\s+"
    r"(?:diary|journal|notes|letters|papers|memoranda|manuscript)\s+to\s+"
    rf"(?:(?:{_HONORIFICS})\s+)?(?P<dst>{_NAME_PAIR})\b"
)
_SHARE_NOTES_READ_RE = re.compile(
    rf"\b(?P<dst>{_NAME_PAIR})\s+{_OPT_ADV}"
    rf"(?:read|perused|examined|copied)\s+(?P<src>{_NAME_TOK})'s\s+"
    r"(?:diary|journal|notes|letters|papers|memoranda|manuscript)\b"
)

_PRESENT_ACTION_RE = re.compile(
    rf"\b(?:(?:{_HONORIFICS})\s+)?(?P<name>{_NAME_PAIR})\s+{_OPT_ADV}"
    r"(?:said|asked|replied|answered|cried|whispered|murmured|exclaimed|returned|"
    r"walked|entered|smiled|laughed|nodded|shook|stood|sat|rose|spoke|turned)\b"
)


def _extract_item_slug(m: re.Match[str], entities: EntityRegistry) -> str | None:
    owner = m.group("owner")
    item1 = m.group("item1")
    if owner and item1:
        ow = entities.resolve(owner) or _slug(owner)
        if ow in _STOP_NAMES:
            return None
        slug = f"{ow}_{_slug(item1)}"
        return slug if slug not in _GENERIC_CLASS_NOUNS else None
    adj = (m.group("adj") or "").lower()
    item2 = m.group("item2") or ""
    if adj and item2:
        if adj in _GENERIC_ITEM_ADJS or adj in _STOP_NAMES:
            return None
        slug = f"{_slug(adj)}_{_slug(item2)}"
        return slug if slug not in _GENERIC_CLASS_NOUNS else None
    item3 = m.group("item3") or ""
    of_qual = _slug(m.group("of_qual") or "")
    if item3 and of_qual and of_qual not in _STOP_NAMES and of_qual not in _GENERIC_ITEM_ADJS:
        slug = f"{of_qual}_{_slug(item3)}"
        return slug if slug not in _GENERIC_CLASS_NOUNS else None
    return None


def scan_ownership_and_provenance_deterministic(
    paras: list[Paragraph],
    entities: EntityRegistry,
    *,
    include_ownership: bool = True,
    include_provenance: bool = True,
) -> tuple[list[dict[str, Any]], list[tuple[str, int, str]], dict[str, int]]:
    """
    Tier-1 deterministic Passes 1-5 & Pass 7 surface extractor:
      - Named character deaths (`@die`) with counterfactual/pluperfect guards
      - Instance-qualified physical item events (`@hold`, `@transfer`, `@use`, `@borrow_read`, `@destroy`)
      - Scene-level co-presence (`@present`)
      - Explicit diary/journal/note disclosures (`@share_notes`)
    """
    events: list[dict[str, Any]] = []
    confirmed_deaths: list[tuple[str, int, str]] = []
    seen_dead: set[str] = set()
    stats = {"deaths": 0, "items": 0, "present": 0, "shares": 0}
    seen_present_per_chap: dict[int, set[str]] = collections.defaultdict(set)
    attire_fsm_init = False
    attire_unclothed = False

    for p in paras:
        txt = p.text

        # 1st-person attire-state FSM (e.g., stripping naked to swim, then filling pockets before dressing)
        if include_ownership:
            ms_strip = _ATTIRE_STRIP_1P_RE.search(txt)
            if ms_strip and txt[: ms_strip.start()].count('"') % 2 == 0 and not attire_unclothed:
                if not attire_fsm_init:
                    events.append({
                        "kind": "fsm_init",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "pos": max(0, ms_strip.start() - 1),
                        "arc": "narrator_attire",
                        "state": "clothed",
                        "quote": _sentence_snippet(txt, ms_strip.start()),
                    })
                    attire_fsm_init = True
                events.append({
                    "kind": "fsm_step",
                    "chap": p.chapter_idx,
                    "line": p.start_line,
                    "pos": ms_strip.start(),
                    "arc": "narrator_attire",
                    "from_st": "clothed",
                    "to_st": "unclothed",
                    "quote": _sentence_snippet(txt, ms_strip.start()),
                })
                attire_unclothed = True
                stats["items"] += 1

            if attire_unclothed:
                mp_pock = _POCKET_USE_1P_RE.search(txt)
                if mp_pock and txt[: mp_pock.start()].count('"') % 2 == 0:
                    events.append({
                        "kind": "fsm_require",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "pos": mp_pock.start(),
                        "arc": "narrator_attire",
                        "expected": "clothed",
                        "quote": _sentence_snippet(txt, mp_pock.start()),
                    })
                    stats["items"] += 1

                ms_dress = _ATTIRE_DRESS_1P_RE.search(txt)
                if ms_dress and txt[: ms_dress.start()].count('"') % 2 == 0:
                    events.append({
                        "kind": "fsm_step",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "pos": ms_dress.start(),
                        "arc": "narrator_attire",
                        "from_st": "unclothed",
                        "to_st": "clothed",
                        "quote": _sentence_snippet(txt, ms_dress.start()),
                    })
                    attire_unclothed = False
                    stats["items"] += 1

        for m in _PRESENT_ACTION_RE.finditer(txt):
            # Reject indirect speech inside quotation marks (e.g. `"That's what Kage said, anyway."`)
            if txt[: m.start()].count('"') % 2 == 1:
                continue
            who = entities.resolve(m.group("name"))
            if who and who not in seen_present_per_chap[p.chapter_idx]:
                before = txt[max(0, m.start() - 35) : m.start()]
                if re.search(r"\b(?:had|remembered|recalled|dreamed|used\s+to|ghost\s+of)\s+$", before, re.I):
                    continue
                seen_present_per_chap[p.chapter_idx].add(who)
                events.append({
                    "kind": "present",
                    "chap": p.chapter_idx,
                    "line": p.start_line,
                    "pos": m.start(),
                    "who": who,
                    "quote": _sentence_snippet(txt, m.start(), max_len=140),
                })
                stats["present"] += 1

        for m in _DIE_PAT.finditer(txt):
            before = txt[max(0, m.start() - 45) : m.start()]
            after = txt[m.end() : m.end() + 35]
            if _DIE_GUARD_BEFORE.search(before) or _DIE_GUARD_AFTER.search(after):
                continue
            q_before = txt[: m.start()].count('"')
            if q_before % 2 == 1:
                continue
            who = entities.resolve(m.group("name"))
            if not who or who in seen_dead:
                continue
            seen_dead.add(who)
            snip = _sentence_snippet(txt, m.start())
            confirmed_deaths.append((who, p.start_line, snip))
            events.append({
                "kind": "die",
                "chap": p.chapter_idx,
                "line": p.start_line,
                "pos": m.start(),
                "who": who,
                "quote": snip,
            })
            stats["deaths"] += 1

        if include_ownership:
            for m in _TRANSFER_GIVE_RE.finditer(txt):
                src = entities.resolve(m.group("src"))
                dst = entities.resolve(m.group("dst"))
                item = _extract_item_slug(m, entities)
                if src and dst and item and src != dst:
                    events.append({
                        "kind": "transfer",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "pos": m.start(),
                        "actor": src,
                        "to_actor": dst,
                        "item": item,
                        "quote": _sentence_snippet(txt, m.start()),
                    })
                    stats["items"] += 1

            for m in _DESTROY_RE.finditer(txt):
                actor = entities.resolve(m.group("actor"))
                item = _extract_item_slug(m, entities)
                if actor and item:
                    events.append({
                        "kind": "destroy",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "pos": m.start(),
                        "actor": actor,
                        "item": item,
                        "quote": _sentence_snippet(txt, m.start()),
                    })
                    stats["items"] += 1

            for m in _USE_WITH_RE.finditer(txt):
                actor = entities.resolve(m.group("actor"))
                item = _extract_item_slug(m, entities)
                if actor and item:
                    events.append({
                        "kind": "use",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "pos": m.start(),
                        "actor": actor,
                        "item": item,
                        "quote": _sentence_snippet(txt, m.start()),
                    })
                    stats["items"] += 1

            for m in _BORROW_READ_RE.finditer(txt):
                actor = entities.resolve(m.group("actor"))
                item = _extract_item_slug(m, entities)
                if actor and item:
                    events.append({
                        "kind": "borrow_read",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "pos": m.start(),
                        "actor": actor,
                        "item": item,
                        "quote": _sentence_snippet(txt, m.start()),
                    })
                    stats["items"] += 1

            for m in _HOLD_RE.finditer(txt):
                actor = entities.resolve(m.group("actor"))
                item = _extract_item_slug(m, entities)
                if actor and item:
                    events.append({
                        "kind": "hold",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "pos": m.start(),
                        "actor": actor,
                        "item": item,
                        "quote": _sentence_snippet(txt, m.start()),
                    })
                    stats["items"] += 1

        if include_provenance:
            for m in _SHARE_NOTES_GIVE_RE.finditer(txt):
                src = entities.resolve(m.group("src"))
                dst = entities.resolve(m.group("dst"))
                if src and dst and src != dst:
                    events.append({
                        "kind": "share_notes",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "from": src,
                        "to": [dst],
                        "quote": _sentence_snippet(txt, m.start()),
                    })
                    stats["shares"] += 1
            for m in _SHARE_NOTES_READ_RE.finditer(txt):
                src = entities.resolve(m.group("src"))
                dst = entities.resolve(m.group("dst"))
                if src and dst and src != dst:
                    events.append({
                        "kind": "share_notes",
                        "chap": p.chapter_idx,
                        "line": p.start_line,
                        "from": src,
                        "to": [dst],
                        "quote": _sentence_snippet(txt, m.start()),
                    })
                    stats["shares"] += 1

    return events, confirmed_deaths, stats


def scan_post_death_appearances_safe(
    full_text: str,
    confirmed_deaths: list[tuple[str, int, str]],
    entities: EntityRegistry,
) -> list[dict[str, Any]]:
    """
    Full-book deterministic post-death scan with ambiguity-safe name matching:
    never matches a surname shared with living family members (`entities.ambiguous_aliases`).
    """
    lines = full_text.splitlines()
    findings: list[dict[str, Any]] = []
    speech_verbs = r"(?:said|asked|replied|answered|cried|whispered|murmured|exclaimed|returned|walked|entered|smiled|opened|laughed)"
    past_ctx = re.compile(
        r"\b(?:had|used\s+to|remembered|recalled|before\s+his\s+death|before\s+her\s+death|"
        r"ghost|dream|vision|memory|portrait|picture|spirit|tomb|grave)\b",
        re.IGNORECASE,
    )

    for who_slug, death_line, death_quote in confirmed_deaths:
        parts = [t for t in who_slug.split("_") if len(t) >= 3]
        if not parts:
            continue
        pats: list[str] = []
        if len(parts) >= 2:
            pats.append(r"\s+".join(re.escape(p.capitalize()) for p in parts))
        for tok in parts:
            if len(tok) >= 4 and tok not in entities.ambiguous_aliases:
                pats.append(re.escape(tok.capitalize()))
        if not pats:
            continue
        name_pat = "|".join(pats)
        act_re = re.compile(
            rf'(?:["\u201c][^"\u201d]{{3,220}}["\u201d]\s*,?\s*(?:{speech_verbs}\s+)?(?:{name_pat})\b|\b(?:{name_pat})\s+{speech_verbs}\b)'
        )
        for ln_no in range(min(len(lines), death_line + 40), len(lines)):
            ln = _ascii_fold(lines[ln_no])
            if act_re.search(ln) and not past_ctx.search(ln):
                findings.append({
                    "who": who_slug,
                    "death_line": death_line,
                    "death_quote": death_quote,
                    "reappear_line": ln_no + 1,
                    "snippet": lines[ln_no].strip()[:160],
                })
                break
    return findings


def render_deterministic_markdown(
    events: list[dict[str, Any]],
    *,
    title: str = "Deterministic Tier-1 Continuity Stream",
) -> str:
    """Group deterministic events by chapter into NLE `@clip` blocks with verbatim `[src~L...]` provenance."""
    out: list[str] = [f"# {title}\n"]
    by_chap: dict[int, list[dict[str, Any]]] = collections.defaultdict(list)
    actors: list[str] = []
    seen_actors: set[str] = set()

    def _reg(a: str | None) -> None:
        if a and a not in seen_actors:
            seen_actors.add(a)
            actors.append(a)

    for ev in events:
        by_chap[int(ev["chap"])].append(ev)
        for k in ("who", "actor", "to_actor", "from"):
            _reg(ev.get(k))
        for w in ev.get("to") or []:
            _reg(w)

    if actors:
        out.append(f"<!-- @cast {', '.join(actors)} -->\n")

    for clip_num, chap in enumerate(sorted(by_chap.keys()), 1):
        t0 = clip_num * 20
        lines: list[str] = [f"<!-- @clip ch_{chap:03d} [{t0}..{t0 + 10}] @ Chapter_{chap} -->"]
        for ev in sorted(by_chap[chap], key=lambda e: (int(e["line"]), int(e.get("pos", 0)))):
            k = ev["kind"]
            ln = ev["line"]
            q = str(ev.get("quote") or "").replace("\n", " ")[:160]
            if k == "calendar_anchor":
                lines.append(f"<!-- @calendar_anchor {ev['date']} = {ev['weekday']} -->")
            elif k == "date_bind":
                lines.append(f"<!-- @date_bind {ev['label']} = {ev['date']} -->")
            elif k == "date_delta":
                lines.append(f"<!-- @date_delta {ev['date_a']} -> {ev['date_b']} == {ev['val']} {ev['unit']} -->")
            elif k == "age":
                lines.append(f"<!-- @age {ev['who']} @ {ev['year']} = {ev['age']} -->")
            elif k == "attr":
                lines.append(f"<!-- @attr {ev['who']}.{ev['trait']} = {ev['value']} -->")
            elif k == "present":
                lines.append(f"<!-- @present {ev['who']} -->")
            elif k == "die":
                lines.append(f"<!-- @die {ev['who']} -->")
            elif k == "hold":
                lines.append(f"<!-- @hold {ev['actor']}: {ev['item']} -->")
            elif k == "transfer":
                lines.append(f"<!-- @transfer {ev['item']}: {ev['actor']} -> {ev['to_actor']} -->")
            elif k == "use":
                lines.append(f"<!-- @use {ev['actor']}: {ev['item']} -->")
            elif k == "borrow_read":
                lines.append(f"<!-- @borrow_read {ev['actor']}: {ev['item']} -->")
            elif k == "destroy":
                lines.append(f"<!-- @destroy {ev['actor']}: {ev['item']} -->")
            elif k == "share_notes":
                lines.append(f"<!-- @share_notes {ev['from']} -> {', '.join(ev['to'])} -->")
            elif k == "fsm_init":
                lines.append(f"<!-- @fsm {ev['arc']}: {ev['state']} -->")
            elif k == "fsm_step":
                lines.append(f"<!-- @transition {ev['arc']}: {ev['from_st']} -> {ev['to_st']} -->")
            elif k == "fsm_require":
                lines.append(f"<!-- @require_fsm {ev['arc']}: {ev['expected']} -->")
            else:
                continue
            src_prefix = f"{ev['book']}:" if ev.get("book") else ""
            lines.append(f"> [src~{src_prefix}L{ln}] {q}")
        lines.append("<!-- @scene_break -->\n")
        out.append("\n".join(lines))

    return "\n".join(out) + "\n"


def run_deterministic_scan(
    raw_text: str,
    *,
    mode: str = "all",
    strip_gutenberg: bool = True,
) -> dict[str, Any]:
    """Run full-book zero-LLM Tier-1 extraction and return markdown, events, deaths, and stats."""
    body, line_offset = strip_gutenberg_boilerplate(raw_text) if strip_gutenberg else (raw_text, 0)
    paras = segment_paragraphs(body, line_offset=line_offset)
    entities = build_entity_registry(paras)

    all_events: list[dict[str, Any]] = []
    cal_stats: dict[str, int] = {}
    own_stats: dict[str, int] = {}
    confirmed_deaths: list[tuple[str, int, str]] = []
    post_death: list[dict[str, Any]] = []

    if mode in ("all", "calendar"):
        cal_evs, cal_stats = scan_calendar_deterministic(paras, entities)
        all_events.extend(cal_evs)

    if mode in ("all", "ownership", "provenance"):
        own_evs, confirmed_deaths, own_stats = scan_ownership_and_provenance_deterministic(
            paras,
            entities,
            include_ownership=(mode in ("all", "ownership")),
            include_provenance=(mode in ("all", "provenance")),
        )
        all_events.extend(own_evs)
        if confirmed_deaths:
            post_death = scan_post_death_appearances_safe(raw_text, confirmed_deaths, entities)

    md = render_deterministic_markdown(
        all_events,
        title=f"Deterministic Tier-1 Continuity Stream (mode={mode})",
    )
    return {
        "markdown": md,
        "events": all_events,
        "confirmed_deaths": confirmed_deaths,
        "post_death_candidates": post_death,
        "entities_count": len(entities.canonical_names),
        "ambiguous_aliases_count": len(entities.ambiguous_aliases),
        "paragraphs_count": len(paras),
        "calendar_stats": cal_stats,
        "ownership_stats": own_stats,
    }


def run_deterministic_series_scan(
    books: list[tuple[str, str]],
    *,
    mode: str = "all",
    strip_gutenberg: bool = True,
) -> dict[str, Any]:
    """
    Scan multiple books sequentially as one unified cross-book continuity timeline
    (e.g., `A Study in Scarlet` + `The Sign of the Four` to catch cross-book attribute/mortality drift).
    """
    if len(books) == 1:
        return run_deterministic_scan(books[0][1], mode=mode, strip_gutenberg=strip_gutenberg)

    combined_events: list[dict[str, Any]] = []
    total_cal: dict[str, int] = collections.Counter()
    total_own: dict[str, int] = collections.Counter()
    total_paras = 0
    total_entities = 0
    total_ambig = 0
    confirmed_deaths: list[tuple[str, int, str]] = []
    post_death: list[dict[str, Any]] = []
    chap_offset = 0

    for book_idx, (label, raw_text) in enumerate(books, 1):
        res = run_deterministic_scan(raw_text, mode=mode, strip_gutenberg=strip_gutenberg)
        max_chap = 0
        for ev in res["events"]:
            ev_copy = dict(ev)
            ev_copy["chap"] = int(ev["chap"]) + chap_offset
            ev_copy["book"] = label
            max_chap = max(max_chap, int(ev["chap"]))
            combined_events.append(ev_copy)
        chap_offset += max(max_chap, 1) + 5
        total_paras += res["paragraphs_count"]
        total_entities += res["entities_count"]
        total_ambig += res["ambiguous_aliases_count"]
        total_cal.update(res["calendar_stats"])
        total_own.update(res["ownership_stats"])
        confirmed_deaths.extend(res["confirmed_deaths"])
        post_death.extend(res["post_death_candidates"])

    md = render_deterministic_markdown(
        combined_events,
        title=f"Deterministic Tier-1 Multi-Book Series Stream ({len(books)} books, mode={mode})",
    )
    return {
        "markdown": md,
        "events": combined_events,
        "confirmed_deaths": confirmed_deaths,
        "post_death_candidates": post_death,
        "entities_count": total_entities,
        "ambiguous_aliases_count": total_ambig,
        "paragraphs_count": total_paras,
        "calendar_stats": dict(total_cal),
        "ownership_stats": dict(total_own),
    }
