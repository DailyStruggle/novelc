#!/usr/bin/env python3
"""
Compile any SQLite database following the `ast_claims` schema (compatible with
`corpus-atlas` DOCUMENT_PROSE databases and the included `greek_myth_sample.py`
fixture) directly into Rust and check it across two independent `rustc` lenses:

  Lens 1 (Type Coherence & Voice Quarantine):
    - `SIRED_OR_CREATED` single-origin typestate (`Origin<CreatorA>` vs `Origin<CreatorB>`)
    - `ALLIED_OR_JOINED` vs `FOUGHT_OR_OPPOSED` mutually exclusive `Stance<Allied|Opposed>`
    - `IC_NARRATOR` / `EPISTOLARY_POST` / `UNCERTAIN_RUMOR` quarantined in `unsafe`
  Lens 2 (Mortality & Consumption Borrow Check):
    - `DIABLERIZED` and `DESTROYED_OR_PURGED` consume the target by value (`!Copy`).
    - Subsequent actions or double-destruction fail `rustc` with `E0382`.
"""
from __future__ import annotations

import argparse
import pathlib
import re
import sqlite3
import subprocess
import sys
import time
from typing import Any

RUST_KEYWORDS = {
    "as", "break", "const", "continue", "crate", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
    "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct",
    "super", "trait", "true", "type", "unsafe", "use", "where", "while",
    "async", "await", "dyn", "abstract", "become", "box", "do", "final",
    "macro", "override", "priv", "typeof", "unsized", "virtual", "yield", "try",
}

EDITION_RANK = {
    "Canonical": 1,
    "Revised": 2,
    "V20": 3,
    "V5": 4,
}


def rust_ident(sym_id: str) -> str:
    raw = sym_id.split(":", 1)[-1]
    s = re.sub(r"[^a-zA-Z0-9]+", "_", raw).strip("_").lower()
    if not s or s[0].isdigit():
        s = f"e_{s}"
    if s in RUST_KEYWORDS:
        s = f"r_{s}"
    return s


def rust_type(sym_id: str) -> str:
    parts = [p for p in re.split(r"[^a-zA-Z0-9]+", sym_id.split(":", 1)[-1]) if p]
    camel = "".join(p[:1].upper() + p[1:] for p in parts) or "Entity"
    if camel[0].isdigit():
        camel = f"E{camel}"
    return f"Sym_{camel}"


def esc(s: str) -> str:
    return (
        str(s or "")
        .replace("\\", "\\\\")
        .replace('"', '\\"')
        .replace("\n", " ")
        .replace("\r", "")
    )


def fetch_claims(
    db_path: pathlib.Path,
    domain: str | None,
    book_substr: str | None,
    edition: str | None,
    limit: int,
) -> list[dict[str, Any]]:
    con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    con.row_factory = sqlite3.Row
    where = ["predicate != 'VIEWS_OR_JUDGES'"]
    params: list[Any] = []
    if domain:
        where.append("domain = ?")
        params.append(domain)
    if book_substr:
        where.append("citation LIKE ?")
        params.append(f"%{book_substr}%")
    if edition:
        where.append("edition = ?")
        params.append(edition)

    sql = f"""
        SELECT claim_id, domain, src_symbol_id, predicate, dst_symbol_id,
               polarity, epistemic_voice, edition, citation, verbatim_quote
        FROM ast_claims
        WHERE {' AND '.join(where)}
        ORDER BY claim_id ASC
        LIMIT ?
    """
    params.append(limit)
    rows = [dict(r) for r in con.execute(sql, params).fetchall()]
    con.close()
    rows.sort(
        key=lambda r: (
            EDITION_RANK.get(r["edition"], 9),
            r["citation"] or "",
            r["claim_id"],
        )
    )
    return rows


def run_rustc(
    rs_code: str,
    rs_path: pathlib.Path,
    rlib_path: pathlib.Path,
) -> tuple[bool, str, float]:
    rs_path.write_text(rs_code, encoding="utf-8")
    rmeta = rs_path.with_suffix(".rmeta")
    t0 = time.perf_counter()
    proc = subprocess.run(
        [
            "rustc",
            "--edition=2021",
            "--crate-type=bin",
            "--emit=metadata",
            "--color=never",
            "--extern",
            f"story_core={rlib_path}",
            "-o",
            str(rmeta),
            str(rs_path),
        ],
        capture_output=True,
        text=True,
    )
    dt_ms = (time.perf_counter() - t0) * 1000.0
    return proc.returncode == 0, proc.stderr, dt_ms


def build_type_coherence_rs(
    claims: list[dict[str, Any]],
    allow_ic: bool,
) -> tuple[str, dict[int, dict[str, Any]]]:
    lines: list[str] = [
        "#![allow(unused_variables, dead_code, non_camel_case_types)]",
        "#![allow(unsafe_code)]" if allow_ic else "#![deny(unsafe_code)]",
        "extern crate story_core;",
        "fn main() {",
    ]
    line_map: dict[int, dict[str, Any]] = {}

    syms: set[str] = set()
    for c in claims:
        syms.add(c["src_symbol_id"])
        syms.add(c["dst_symbol_id"])
    for s in sorted(syms):
        lines.append(f"    struct {rust_type(s)};")
        lines.append(f"    let {rust_ident(s)} = story_core::Character::alive();")

    seen_origin: dict[str, str] = {}
    seen_stance: dict[tuple[str, str], str] = {}
    seen_origin_pairs: set[tuple[str, str]] = set()
    seen_stance_triples: set[tuple[str, str, str]] = set()

    for c in claims:
        src = rust_ident(c["src_symbol_id"])
        dst = rust_ident(c["dst_symbol_id"])
        src_ty = rust_type(c["src_symbol_id"])
        pred = c["predicate"]
        voice = c["epistemic_voice"]
        pol = c["polarity"]
        cite = esc(c["citation"])
        quote = esc((c["verbatim_quote"] or "")[:70])

        is_unreliable = voice in ("IC_NARRATOR", "EPISTOLARY_POST") or pol == "UNCERTAIN_RUMOR"
        if is_unreliable:
            lines.append(
                f'    unsafe {{ story_core::cheats::unreliable_narrator("{voice}", "{cite}"); }} // [{c["edition"]}|{voice}] {quote}'
            )
            line_map[len(lines)] = c
            continue

        if pred == "SIRED_OR_CREATED" and src != dst:
            if (src, dst) in seen_origin_pairs:
                continue
            seen_origin_pairs.add((src, dst))
            if dst not in seen_origin:
                seen_origin[dst] = src_ty
                lines.append(
                    f"    let origin_of_{dst} = story_core::sire_or_create::<{src_ty}>(&{src}, &{dst}); // [{c['edition']}] {cite}"
                )
            else:
                lines.append(
                    f"    story_core::unify_origin(&origin_of_{dst}, story_core::sire_or_create::<{src_ty}>(&{src}, &{dst})); // [{c['edition']}] {cite}"
                )
            line_map[len(lines)] = c

        elif pred in ("ALLIED_OR_JOINED", "FOUGHT_OR_OPPOSED") and src != dst:
            pair = (src, dst) if src < dst else (dst, src)
            if (pair[0], pair[1], pred) in seen_stance_triples:
                continue
            seen_stance_triples.add((pair[0], pair[1], pred))
            fn_name = "affirm_allied" if pred == "ALLIED_OR_JOINED" else "affirm_opposed"
            svar = f"stance_{pair[0]}__vs__{pair[1]}"
            if pair not in seen_stance:
                seen_stance[pair] = pred
                lines.append(
                    f"    let {svar} = story_core::{fn_name}(&{pair[0]}, &{pair[1]}); // [{c['edition']}] {cite}"
                )
            else:
                lines.append(
                    f"    story_core::unify_stance(&{svar}, story_core::{fn_name}(&{pair[0]}, &{pair[1]})); // [{c['edition']}] {cite}"
                )
            line_map[len(lines)] = c

    lines.append("}")
    return "\n".join(lines), line_map


def build_mortality_causality_rs(
    claims: list[dict[str, Any]],
) -> tuple[str, dict[int, dict[str, Any]]]:
    lines: list[str] = [
        "#![allow(unused_variables, dead_code, unsafe_code)]",
        "extern crate story_core;",
        "fn main() {",
    ]
    line_map: dict[int, dict[str, Any]] = {}

    ooc = [
        c
        for c in claims
        if c["epistemic_voice"] not in ("IC_NARRATOR", "EPISTOLARY_POST")
        and c["polarity"] != "UNCERTAIN_RUMOR"
    ]
    syms: set[str] = set()
    for c in ooc:
        syms.add(c["src_symbol_id"])
        syms.add(c["dst_symbol_id"])
    for s in sorted(syms):
        lines.append(f"    let {rust_ident(s)} = story_core::Character::alive();")

    seen_exact: set[tuple[str, str, str, str]] = set()
    for c in ooc:
        src = rust_ident(c["src_symbol_id"])
        dst = rust_ident(c["dst_symbol_id"])
        pred = c["predicate"]
        if src == dst:
            continue
        key = (src, pred, dst, c["citation"] or "")
        if key in seen_exact:
            continue
        seen_exact.add(key)
        cite = esc(c["citation"])

        if pred == "DIABLERIZED":
            lines.append(f"    story_core::diablerize(&{src}, {dst}); // [{c['edition']}] {cite}")
        elif pred == "DESTROYED_OR_PURGED":
            lines.append(f"    story_core::destroy_entity(&{src}, {dst}); // [{c['edition']}] {cite}")
        elif pred == "ALLIED_OR_JOINED":
            lines.append(f"    let _ = story_core::affirm_allied(&{src}, &{dst}); // [{c['edition']}] {cite}")
        elif pred == "FOUGHT_OR_OPPOSED":
            lines.append(f"    let _ = story_core::affirm_opposed(&{src}, &{dst}); // [{c['edition']}] {cite}")
        elif pred == "TRUE_IDENTITY_OF":
            lines.append(f"    story_core::assert_identity(&{src}, &{dst}); // [{c['edition']}] {cite}")
        else:
            continue
        line_map[len(lines)] = c

    lines.append("}")
    return "\n".join(lines), line_map


def parse_rustc_findings(
    stderr: str,
    rs_name: str,
    line_map: dict[int, dict[str, Any]],
) -> list[tuple[str, dict[str, Any] | None]]:
    out = []
    lines = stderr.splitlines()
    for i, line in enumerate(lines):
        if line.startswith("error") and not line.startswith("error: aborting due to"):
            claim = None
            for look in range(i + 1, min(i + 4, len(lines))):
                idx = lines[look].find(f"{rs_name}:")
                if idx != -1:
                    after = lines[look][idx + len(rs_name) + 1 :]
                    num = after.split(":", 1)[0]
                    if num.isdigit():
                        claim = line_map.get(int(num))
                        break
            out.append((line, claim))
    return out


def main() -> int:
    ap = argparse.ArgumentParser(
        description="Compile an ast_claims SQLite database into Rust & verify with rustc"
    )
    ap.add_argument("--db", required=True, help="Path to SQLite database containing ast_claims")
    ap.add_argument("--domain", default=None, help="Filter ast_claims.domain")
    ap.add_argument("--book", default=None, help="Substring filter on citation path")
    ap.add_argument("--edition", default=None, help="Filter edition")
    ap.add_argument("--limit", type=int, default=120, help="Max claims to lower")
    ap.add_argument(
        "--allow-ic-narrators",
        action="store_true",
        help="Allow IC_NARRATOR unsafe blocks instead of failing Lens 1",
    )
    ap.add_argument("--max-print", type=int, default=8, help="Max findings to print per lens")
    args = ap.parse_args()

    root = pathlib.Path(__file__).resolve().parents[1]
    subprocess.run(["cargo", "build", "-p", "story-core", "-q"], cwd=root, check=True)
    rlib = root / "target" / "debug" / "libstory_core.rlib"
    gen_dir = root / "target" / "atlas-rust-gen"
    gen_dir.mkdir(parents=True, exist_ok=True)

    db_path = pathlib.Path(args.db)
    claims = fetch_claims(db_path, args.domain, args.book, args.edition, args.limit)
    ic_count = sum(
        1
        for c in claims
        if c["epistemic_voice"] in ("IC_NARRATOR", "EPISTOLARY_POST")
        or c["polarity"] == "UNCERTAIN_RUMOR"
    )

    print("========================================================================")
    print(f"  AST_CLAIMS -> RUSTC CANON COMPILER :: {db_path.name}")
    print(
        f"  Slice: domain={args.domain or '*'}  book={args.book or '*'}  "
        f"edition={args.edition or '*'}  claims={len(claims)} (IC/rumor={ic_count})"
    )
    print("========================================================================")

    rs1, map1 = build_type_coherence_rs(claims, allow_ic=args.allow_ic_narrators)
    ok1, err1, ms1 = run_rustc(rs1, gen_dir / "lens1_types.rs", rlib)
    f1 = parse_rustc_findings(err1, "lens1_types.rs", map1)
    print(
        f"\n[LENS 1: TYPE COHERENCE & VOICE QUARANTINE] ({ms1:.0f} ms) -> "
        f"{'PASS' if ok1 else f'{len(f1)} rustc error(s)'}"
    )
    for idx, (hdr, cl) in enumerate(f1[: args.max_print], 1):
        print(f"  {idx}. {hdr}")
        if cl:
            print(
                f"     Claim:  {cl['src_symbol_id']} --{cl['predicate']}--> "
                f"{cl['dst_symbol_id']} [{cl['edition']} | {cl['epistemic_voice']}]"
            )
            print(f"     Source: {cl['citation']}")
            print(f"     Quote:  \"{(cl['verbatim_quote'] or '')[:110]}\"")

    rs2, map2 = build_mortality_causality_rs(claims)
    ok2, err2, ms2 = run_rustc(rs2, gen_dir / "lens2_mortality.rs", rlib)
    f2 = parse_rustc_findings(err2, "lens2_mortality.rs", map2)
    print(
        f"\n[LENS 2: MORTALITY & CONSUMPTION BORROW CHECK] ({ms2:.0f} ms) -> "
        f"{'PASS' if ok2 else f'{len(f2)} rustc error(s)'}"
    )
    for idx, (hdr, cl) in enumerate(f2[: args.max_print], 1):
        print(f"  {idx}. {hdr}")
        if cl:
            print(
                f"     Claim:  {cl['src_symbol_id']} --{cl['predicate']}--> "
                f"{cl['dst_symbol_id']} [{cl['edition']} | {cl['epistemic_voice']}]"
            )
            print(f"     Source: {cl['citation']}")
            print(f"     Quote:  \"{(cl['verbatim_quote'] or '')[:110]}\"")

    return 0


if __name__ == "__main__":
    sys.exit(main())
