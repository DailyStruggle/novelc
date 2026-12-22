#!/usr/bin/env python3
"""
Untagged Raw Prose -> `novelc` Directive Extractor (`adapters/extract_prose.py`).

Stdlib-only Python 3.12+ tool that reads an unannotated Markdown or plain-text
manuscript and emits a non-destructive annotated copy (`<stem>.novelc.md`) with
`<!-- @... -->` directives so `novelc check` can run `rustc` over raw prose:
  - Default mode: local loopback Ollama (`http://127.0.0.1:11434/api/chat`,
    default `gemma4:26b`, `think=False`, loopback-only enforced).
  - `--offline` mode: deterministic zero-LLM heuristic extractor (detects
    speakers from dialogue tags, scene breaks `---`/`***`, internal-thought
    italics, and emits starter `@cast` / `@scene_pov` / `@interiority` tags).
  - Optional `--check` flag immediately invokes `cargo run -p novelc -- check`.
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

_DIALOGUE_SPEAKER_RE = re.compile(
    r'["\u201c][^"\u201d]+["\u201d]\s*,?\s*(?:([A-Z][a-z]{1,20})\s+(?:said|asked|whispered|murmured|replied|muttered|sighed|laughed)|(?:said|asked|whispered|murmured|replied)\s+(?:my\s+|Mr\.\s+|Mrs\.\s+|Miss\s+)?([A-Z][a-z]{1,20}))\b'
)
_THOUGHT_SPEAKER_RE = re.compile(
    r"\b([A-Z][a-z]{1,20})\s+(?:thought|wondered|felt|told (?:herself|himself|themselves)|knew|realized|feared|hoped|suspected|looked|sat|gazed)\b"
)
_SCENE_BREAK_RE = re.compile(r"^\s*(?:---+|===+|\*\*\*+|##\s+.+)$")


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


def extract_directives_offline(raw_md: str) -> dict[str, Any]:
    """Deterministic zero-LLM heuristic extractor for raw untagged fiction prose."""
    lines = raw_md.splitlines()
    cast_counts: dict[str, int] = {}
    for line in lines:
        for pat in (_DIALOGUE_SPEAKER_RE, _THOUGHT_SPEAKER_RE):
            for m in pat.finditer(line):
                name = next((g for g in m.groups() if g), "")
                if name and name.lower() not in ("she", "he", "they", "the", "and", "but", "when", "then", "this", "that", "there", "here"):
                    cast_counts[name] = cast_counts.get(name, 0) + 1

    cast = [k for k, _ in sorted(cast_counts.items(), key=lambda kv: (-kv[1], kv[0]))[:12]]
    annotations: list[dict[str, Any]] = []
    active_pov: str | None = None

    for idx, line in enumerate(lines, 1):
        s = line.strip()
        if not s:
            continue
        if _SCENE_BREAK_RE.match(s):
            if active_pov is not None:
                annotations.append({"line": idx, "directive": "@scene_break"})
                active_pov = None
            continue
        m_th = _THOUGHT_SPEAKER_RE.search(s)
        if m_th and m_th.group(1) in cast:
            who = m_th.group(1)
            if active_pov is None:
                active_pov = who
                annotations.append({"line": idx, "directive": f"@scene_pov {who}"})
            annotations.append({"line": idx, "directive": f"@interiority {who}: {s[:72]}"})
        elif active_pov is None:
            m_dl = _DIALOGUE_SPEAKER_RE.search(s)
            dl_who = next((g for g in m_dl.groups() if g), "") if m_dl else ""
            if dl_who in cast:
                active_pov = dl_who
                annotations.append({"line": idx, "directive": f"@focalize close: {active_pov}"})

    if active_pov is not None:
        annotations.append({"line": max(1, len(lines)), "directive": "@scene_break"})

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
        "In JSON field `cast`, return ONLY plain character names (e.g. [\"Laura\", \"Carmilla\", \"Father\"]) — NEVER directives.\n"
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
    if cmd == "scene_pov" and arg:
        return [arg]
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
    if cmd in ("confess", "imply", "clarify", "tell") and ":" in arg:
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
    """Normalize cast list from actually referenced actors and ensure `@scene_pov` precedes `@interiority`."""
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
        # Validate minimal delimiter syntax so malformed LLM tags don't fail lowering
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
    for item in normalized["annotations"]:
        ln = max(1, min(len(lines) if lines else 1, int(item.get("line", 1))))
        d = str(item.get("directive") or "").strip()
        if d.startswith("@"):
            by_line.setdefault(ln, []).append(f"<!-- {d} -->")

    out: list[str] = []
    cast = normalized["cast"]
    if cast:
        out.append(f"<!-- @cast {', '.join(cast)} -->")
    for idx, line in enumerate(lines, 1):
        for tag in by_line.get(idx, []):
            out.append(tag)
        out.append(line)
    return "\n".join(out) + "\n"


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Extract novelc directives from raw untagged Markdown prose.")
    ap.add_argument("input", help="Path to raw untagged .md or .txt manuscript.")
    ap.add_argument("--out", default="", help="Output path (default: <stem>.novelc.md alongside input).")
    ap.add_argument("--offline", action="store_true", help="Use deterministic zero-LLM heuristic extractor.")
    ap.add_argument("--model", default=DEFAULT_MODEL, help=f"Local Ollama model (default: {DEFAULT_MODEL}).")
    ap.add_argument("--endpoint", default=DEFAULT_OLLAMA_ENDPOINT, help="Loopback Ollama chat endpoint.")
    ap.add_argument("--check", action="store_true", help="Run `cargo run -p novelc -- check` on the output.")
    ns = ap.parse_args(argv)

    in_path = pathlib.Path(ns.input).expanduser().resolve()
    raw_md = in_path.read_text(encoding="utf-8")
    out_path = (
        pathlib.Path(ns.out).expanduser().resolve()
        if ns.out
        else in_path.with_name(f"{in_path.stem}.novelc.md")
    )

    if ns.offline:
        extracted = extract_directives_offline(raw_md)
    else:
        try:
            extracted = extract_directives_ollama(raw_md, endpoint=ns.endpoint, model=ns.model)
        except (urllib.error.URLError, TimeoutError, OSError) as exc:
            print(f"Warning: local Ollama unavailable ({exc}); falling back to --offline heuristic extractor.", file=sys.stderr)
            extracted = extract_directives_offline(raw_md)

    annotated = render_annotated_markdown(raw_md, extracted)
    out_path.write_text(annotated, encoding="utf-8")
    print(f"Wrote annotated manuscript: {out_path} (cast={len(extracted.get('cast') or [])}, directives={len(extracted.get('annotations') or [])})")

    if ns.check:
        repo_root = pathlib.Path(__file__).resolve().parents[1]
        proc = subprocess.run(
            ["cargo", "run", "-p", "novelc", "--", "check", str(out_path)],
            cwd=str(repo_root),
            check=False,
        )
        return proc.returncode
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
