use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocalizerMode {
    Unspecified,
    Close(String),
    Omniscient,
    Epistolary { author: String, recipient: String },
}

impl FocalizerMode {
    fn label(&self) -> String {
        match self {
            FocalizerMode::Unspecified => "unspecified".into(),
            FocalizerMode::Close(w) => format!("close:{w}"),
            FocalizerMode::Omniscient => "omniscient".into(),
            FocalizerMode::Epistolary { author, recipient } => {
                format!("epistolary:{author}->{recipient}")
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EpistemicLevel {
    Unknown = 0,
    ReaderOnly = 1,
    Unreliable = 2,
    Inferred = 3,
    Told = 4,
    Observed = 5,
}

impl EpistemicLevel {
    fn is_grounded(self) -> bool {
        matches!(self, EpistemicLevel::Told | EpistemicLevel::Observed)
    }

    fn as_str(self) -> &'static str {
        match self {
            EpistemicLevel::Unknown => "Unknown",
            EpistemicLevel::ReaderOnly => "ReaderOnly",
            EpistemicLevel::Unreliable => "Unreliable",
            EpistemicLevel::Inferred => "Inferred",
            EpistemicLevel::Told => "Told",
            EpistemicLevel::Observed => "Observed",
        }
    }

    fn parse(s: &str) -> Self {
        match s
            .trim()
            .trim_matches(|c| c == '[' || c == ']')
            .to_ascii_lowercase()
            .as_str()
        {
            "observed" => EpistemicLevel::Observed,
            "told" => EpistemicLevel::Told,
            "inferred" | "subtext" => EpistemicLevel::Inferred,
            "unreliable" | "subjective" => EpistemicLevel::Unreliable,
            "reader_only" | "irony" => EpistemicLevel::ReaderOnly,
            _ => EpistemicLevel::Observed,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoopCarry {
    EpistemicAll,
    EpistemicActor(String),
    All,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum ClipOp {
    Cast(String),
    Present(String),
    Interiority { who: String, thought: String },
    Hold { owner: String, item: String },
    Transfer { item: String, from: String, to: String },
    UseItem { owner: String, item: String },
    BorrowRead { reader: String, item: String },
    Die { who: String },
    Speak { from: String, to: String },
    Foreshadow { gun: String },
    Fire { who: String, gun: String },
    Dismiss { gun: String },
    Ambiguous { key: String, opt_a: String, opt_b: String },
    PreserveAmbiguity { key: String },
    ResolveAmbiguity { key: String, chosen: String },
    FsmInit { arc: String, state: String },
    FsmStep { arc: String, from: String, to: String },
    FsmRequire { arc: String, expected: String },
    RecordEvent { log: String, event: String },
    ReplayOrder { log: String, items: Vec<String>, reverse: bool },
    AvailableAfter { item: String, min_date: String },
    ClipDate { date_raw: String },
    Claim { who: String, prop: String, level: EpistemicLevel },
    Upgrade { who: String, prop: String, level: EpistemicLevel },
    Rely { who: String, prop: String },
    EventMark { name: String, time: i64 },
    RequiresBefore { earlier: String, later: String },
    Branch { group: String, arms: Vec<Vec<String>> },
    Merge { group: String },
    LoopStart { name: String, carry: LoopCarry },
    LoopBack { name: String },
    Distance { loc_a: String, loc_b: String, min_time: i64 },
    Establish { mechanism: String },
    Transit { who: String, mechanism: String },
    ConcurrentSelf { who: String, forbid_colocate: bool },
    Revive { who: String, mechanism: String },
    Destroy { who: String, item: String },
    CalendarAnchor { date_raw: String, weekday: String },
    DateBind { label: String, date_raw: String },
    DateDelta { date_a: String, date_b: String, claimed_val: i64, unit: String },
    AgeClaim { who: String, year: i64, age: i64 },
    AttrSet { who: String, trait_name: String, value: String },
    AttrMutate { who: String, trait_name: String, from: String, to: String },
    Reveal { fact: String, witnesses: Vec<String> },
    TellFact { from: String, to: Vec<String>, fact: String },
    ShareNotes { from: String, to: Vec<String> },
    KnowRef { who: String, fact: String },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnalyzeOptions {
    /// When true, first mention of an unheld item in `@transfer`/`@use`/`@borrow_read`
    /// implicitly initializes ownership rather than flagging missing `@hold`; only true
    /// use-after-move and use-after-destroy violations are reported.
    pub strict_moves_only: bool,
}

#[derive(Clone, Debug)]
pub struct LocatedOp {
    pub md_line: usize,
    pub prose: String,
    pub tag: String,
    pub op: ClipOp,
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub clip_id: String,
    pub source_file: String,
    pub discourse_index: usize,
    pub story_start: i64,
    pub story_end: i64,
    pub location: String,
    pub focalizer: FocalizerMode,
    pub md_start_line: usize,
    pub md_end_line: usize,
    pub ops: Vec<LocatedOp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NleDiagnostic {
    pub pass: Cow<'static, str>,
    pub severity: Cow<'static, str>, // "ERROR" | "WARN"
    pub clip_id: String,
    pub source_file: String,
    pub md_line: usize,
    pub message: String,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct TimelineReport {
    pub clips: Vec<Clip>,
    pub diagnostics: Vec<NleDiagnostic>,
    pub error_count: usize,
    pub warn_count: usize,
    pub elapsed_us: u128,
}

#[derive(Clone, Debug)]
pub struct IncrementalDiff {
    pub cache_hit: bool,
    pub used_slice_fast_path: bool,
    pub unchanged_clips: Vec<String>,
    pub dirty_clips: Vec<String>,
    pub removed_clips: Vec<String>,
    pub affected_tracks: Vec<String>,
    pub recheck_slice: Vec<String>,
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut last_us = false;
    for ch in s.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_us = false;
        } else if !last_us && !out.is_empty() {
            out.push('_');
            last_us = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

fn nearest_prose(lines: &[&str], idx: usize) -> String {
    for raw in lines.iter().skip(idx + 1).take(3) {
        let t = raw.trim();
        if !t.is_empty() && !t.starts_with("<!--") && !t.starts_with('#') {
            return t.to_string();
        }
    }
    for raw in lines[..idx].iter().rev().take(3) {
        let t = raw.trim();
        if !t.is_empty() && !t.starts_with("<!--") && !t.starts_with('#') {
            return t.to_string();
        }
    }
    lines[idx].trim().to_string()
}

fn parse_clip_header(arg: &str, fallback_idx: usize, default_t: i64) -> (String, i64, i64, String) {
    // Syntax: `@clip <id> [t0..t1] @ <location>` (bracketed range and `@ location` optional)
    let (left, loc) = match arg.split_once('@') {
        Some((l, r)) => (l.trim(), r.trim().to_string()),
        None => (arg.trim(), String::new()),
    };
    let (id_part, range_part) = match left.split_once('[') {
        Some((i, r)) => (i.trim(), Some(r.trim_end_matches(']').trim())),
        None => (left.trim(), None),
    };
    let clip_id = if id_part.is_empty() {
        format!("clip_{fallback_idx}")
    } else {
        slug(id_part)
    };
    let (t0, t1) = if let Some(rp) = range_part {
        if let Some((a, b)) = rp.split_once("..") {
            let s = a.trim().parse::<i64>().unwrap_or(default_t);
            let e = b.trim().parse::<i64>().unwrap_or(s + 10);
            (s, e.max(s))
        } else {
            let s = rp.parse::<i64>().unwrap_or(default_t);
            (s, s + 10)
        }
    } else {
        (default_t, default_t + 10)
    };
    (clip_id, t0, t1, loc)
}

fn parse_loop_header(arg: &str) -> (String, LoopCarry) {
    // Syntax: `@loop <name>` or `@loop <name> [carry: epistemic|all|epistemic:<actor>]`
    let (name_raw, carry_raw) = match arg.split_once('[') {
        Some((n, rest)) => (n.trim(), Some(rest.trim_end_matches(']').trim())),
        None => (arg.trim(), None),
    };
    let name = slug(name_raw);
    let carry = if let Some(cr) = carry_raw {
        let rhs = cr
            .split_once(':')
            .map(|(_, r)| r.trim())
            .unwrap_or(cr.trim());
        let low = rhs.to_ascii_lowercase();
        if low == "all" {
            LoopCarry::All
        } else if let Some(actor) = low.strip_prefix("epistemic:") {
            let a = slug(actor);
            if a.is_empty() {
                LoopCarry::EpistemicAll
            } else {
                LoopCarry::EpistemicActor(a)
            }
        } else {
            LoopCarry::EpistemicAll
        }
    } else {
        LoopCarry::EpistemicAll
    };
    (name, carry)
}

/// Segment a Markdown string into NLE Clips with explicit or inferred
/// `story_start..story_end` intervals, locations, focalizers, CFG branches/loops, and typed ops.
#[allow(dead_code)]
pub fn parse_segmented_timeline(md: &str) -> Vec<Clip> {
    parse_segmented_timeline_with_source(md, "", 0, 0)
}

fn parse_segmented_timeline_with_source(
    md: &str,
    source_file: &str,
    initial_clip_offset: usize,
    initial_time: i64,
) -> Vec<Clip> {
    let lines: Vec<&str> = md.lines().collect();
    let mut clips: Vec<Clip> = Vec::new();
    let mut next_auto_time: i64 = initial_time;

    let mut cur: Option<Clip> = None;
    let mut global_cast: Vec<LocatedOp> = Vec::new();

    let flush_cur = |cur: &mut Option<Clip>, clips: &mut Vec<Clip>, end_line: usize| {
        if let Some(mut c) = cur.take() {
            c.md_end_line = end_line.max(c.md_start_line);
            if !c.ops.is_empty()
                || !c.location.is_empty()
                || c.focalizer != FocalizerMode::Unspecified
            {
                clips.push(c);
            }
        }
    };

    let ensure_cur = |cur: &mut Option<Clip>,
                      clips_len: usize,
                      next_t: &mut i64,
                      md_line: usize| {
        if cur.is_none() {
            let t0 = *next_t;
            *next_t += 10;
            *cur = Some(Clip {
                clip_id: format!("clip_{}", initial_clip_offset + clips_len + 1),
                source_file: source_file.to_string(),
                discourse_index: initial_clip_offset + clips_len,
                story_start: t0,
                story_end: t0 + 10,
                location: String::new(),
                focalizer: FocalizerMode::Unspecified,
                md_start_line: md_line,
                md_end_line: md_line,
                ops: Vec::new(),
            });
        }
    };

    for (idx, raw) in lines.iter().enumerate() {
        let trimmed = raw.trim();
        let md_line = idx + 1;

        let Some(rest) = trimmed.strip_prefix("<!--") else {
            continue;
        };
        let Some(inner) = rest.strip_suffix("-->") else {
            continue;
        };
        let body = inner.trim();
        let Some(directive) = body.strip_prefix('@') else {
            continue;
        };

        let prose = nearest_prose(&lines, idx);
        let (cmd, arg) = match directive.split_once(char::is_whitespace) {
            Some((c, a)) => (c.trim(), a.trim()),
            None => (directive.trim(), ""),
        };

        if cmd == "clip" {
            flush_cur(&mut cur, &mut clips, md_line.saturating_sub(1));
            let (cid, t0, t1, loc) =
                parse_clip_header(arg, initial_clip_offset + clips.len() + 1, next_auto_time);
            next_auto_time = t1.max(next_auto_time) + 10;
            cur = Some(Clip {
                clip_id: cid,
                source_file: source_file.to_string(),
                discourse_index: initial_clip_offset + clips.len(),
                story_start: t0,
                story_end: t1,
                location: loc,
                focalizer: FocalizerMode::Unspecified,
                md_start_line: md_line,
                md_end_line: md_line,
                ops: Vec::new(),
            });
            continue;
        }

        if cmd == "scene_break" {
            flush_cur(&mut cur, &mut clips, md_line);
            continue;
        }

        if cmd == "cast" && cur.is_none() {
            for who in arg.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                global_cast.push(LocatedOp {
                    md_line,
                    prose: prose.clone(),
                    tag: directive.to_string(),
                    op: ClipOp::Cast(slug(who)),
                });
            }
            continue;
        }

        ensure_cur(&mut cur, clips.len(), &mut next_auto_time, md_line);
        let c = cur.as_mut().unwrap();
        c.md_end_line = md_line;

        let mut push_op = |op: ClipOp| {
            c.ops.push(LocatedOp {
                md_line,
                prose: prose.clone(),
                tag: directive.to_string(),
                op,
            });
        };

        match cmd {
            "cast" => {
                for who in arg.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    push_op(ClipOp::Cast(slug(who)));
                }
            }
            "present" => {
                for who in arg.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    push_op(ClipOp::Present(slug(who)));
                }
            }
            "location" => {
                c.location = arg.trim().to_string();
            }
            "story_time" => {
                if let Some((a, b)) = arg.split_once("..") {
                    if let (Ok(s), Ok(e)) = (a.trim().parse::<i64>(), b.trim().parse::<i64>()) {
                        c.story_start = s;
                        c.story_end = e.max(s);
                    }
                } else if let Ok(s) = arg.trim().parse::<i64>() {
                    c.story_start = s;
                    c.story_end = s + 10;
                }
            }
            "scene_pov" => {
                let w = slug(arg);
                c.focalizer = FocalizerMode::Close(w.clone());
                push_op(ClipOp::Present(w));
            }
            "focalize" => {
                let low = arg.to_ascii_lowercase();
                if low == "omniscient" {
                    c.focalizer = FocalizerMode::Omniscient;
                } else if let Some((mode, rest_f)) = arg.split_once(':') {
                    if mode.trim().eq_ignore_ascii_case("epistolary") {
                        if let Some((a, r)) = rest_f.split_once("->") {
                            let auth = slug(a);
                            let rec = slug(r);
                            c.focalizer = FocalizerMode::Epistolary {
                                author: auth.clone(),
                                recipient: rec,
                            };
                            push_op(ClipOp::Present(auth));
                        }
                    } else {
                        let w = slug(rest_f);
                        c.focalizer = FocalizerMode::Close(w.clone());
                        push_op(ClipOp::Present(w));
                    }
                }
            }
            "interiority" => {
                if let Some((who, thought)) = arg.split_once(':') {
                    push_op(ClipOp::Interiority {
                        who: slug(who),
                        thought: thought.trim().to_string(),
                    });
                }
            }
            "hold" => {
                if let Some((owner, item)) = arg.split_once(':') {
                    let o = slug(owner);
                    push_op(ClipOp::Present(o.clone()));
                    push_op(ClipOp::Hold {
                        owner: o,
                        item: slug(item),
                    });
                }
            }
            "transfer" => {
                if let Some((item, route)) = arg.split_once(':') {
                    if let Some((old_o, new_o)) = route.split_once("->") {
                        let from = slug(old_o);
                        let to = slug(new_o);
                        push_op(ClipOp::Present(from.clone()));
                        push_op(ClipOp::Present(to.clone()));
                        push_op(ClipOp::Transfer {
                            item: slug(item),
                            from,
                            to,
                        });
                    }
                }
            }
            "use" => {
                if let Some((owner, item)) = arg.split_once(':') {
                    let o = slug(owner);
                    push_op(ClipOp::Present(o.clone()));
                    push_op(ClipOp::UseItem {
                        owner: o,
                        item: slug(item),
                    });
                }
            }
            "borrow_read" => {
                if let Some((reader, item)) = arg.split_once(':') {
                    let r = slug(reader);
                    push_op(ClipOp::Present(r.clone()));
                    push_op(ClipOp::BorrowRead {
                        reader: r,
                        item: slug(item),
                    });
                }
            }
            "die" => {
                let w = slug(arg);
                push_op(ClipOp::Present(w.clone()));
                push_op(ClipOp::Die { who: w });
            }
            "speak" => {
                if let Some((a, b)) = arg.split_once("->") {
                    let f = slug(a);
                    let t = slug(b);
                    push_op(ClipOp::Present(f.clone()));
                    push_op(ClipOp::Present(t.clone()));
                    push_op(ClipOp::Speak { from: f, to: t });
                }
            }
            "foreshadow" => push_op(ClipOp::Foreshadow { gun: slug(arg) }),
            "fire" => {
                if let Some((who, gun)) = arg.split_once("->") {
                    let w = slug(who);
                    push_op(ClipOp::Present(w.clone()));
                    push_op(ClipOp::Fire {
                        who: w,
                        gun: slug(gun),
                    });
                }
            }
            "dismiss" => push_op(ClipOp::Dismiss { gun: slug(arg) }),
            "ambiguous" => {
                if let Some((k, opts)) = arg.split_once(':') {
                    if let Some((a, b)) = opts.split_once('|') {
                        push_op(ClipOp::Ambiguous {
                            key: slug(k),
                            opt_a: a.trim().to_string(),
                            opt_b: b.trim().to_string(),
                        });
                    }
                }
            }
            "preserve_ambiguity" => push_op(ClipOp::PreserveAmbiguity { key: slug(arg) }),
            "resolve_ambiguity" => {
                if let Some((k, ch)) = arg.split_once("=>") {
                    push_op(ClipOp::ResolveAmbiguity {
                        key: slug(k),
                        chosen: ch.trim().to_string(),
                    });
                }
            }
            "fsm" => {
                if let Some((arc, st)) = arg.split_once(':') {
                    push_op(ClipOp::FsmInit {
                        arc: slug(arc),
                        state: slug(st),
                    });
                }
            }
            "transition" => {
                if let Some((arc, tr)) = arg.split_once(':') {
                    if let Some((f, t)) = tr.split_once("->") {
                        push_op(ClipOp::FsmStep {
                            arc: slug(arc),
                            from: slug(f),
                            to: slug(t),
                        });
                    }
                }
            }
            "arc_start" => {
                if let Some((pair, st)) = arg.split_once(':') {
                    push_op(ClipOp::FsmInit {
                        arc: slug(pair),
                        state: slug(st),
                    });
                }
            }
            "arc_step" => {
                if let Some((pair, tr)) = arg.split_once(':') {
                    if let Some((f, t)) = tr.split_once("->") {
                        push_op(ClipOp::FsmStep {
                            arc: slug(pair),
                            from: slug(f),
                            to: slug(t),
                        });
                    }
                }
            }
            "claim" => {
                if let Some((who, rest_c)) = arg.split_once(':') {
                    let (p_raw, m_raw) = match rest_c.trim().rsplit_once(char::is_whitespace) {
                        Some((p, m)) => (p, m),
                        None => (rest_c.trim(), "observed"),
                    };
                    push_op(ClipOp::Claim {
                        who: slug(who),
                        prop: slug(p_raw),
                        level: EpistemicLevel::parse(m_raw),
                    });
                }
            }
            "upgrade" => {
                if let Some((who, rest_u)) = arg.split_once(':') {
                    let (p_raw, m_raw) = match rest_u.trim().rsplit_once(char::is_whitespace) {
                        Some((p, m)) => (p, m),
                        None => (rest_u.trim(), "observed"),
                    };
                    push_op(ClipOp::Upgrade {
                        who: slug(who),
                        prop: slug(p_raw),
                        level: EpistemicLevel::parse(m_raw),
                    });
                }
            }
            "rely" => {
                if let Some((who, prop)) = arg.split_once(':') {
                    push_op(ClipOp::Rely {
                        who: slug(who),
                        prop: slug(prop),
                    });
                }
            }
            "unreliable" => {
                if let Some((who, prop)) = arg.split_once(':') {
                    push_op(ClipOp::Claim {
                        who: slug(who),
                        prop: slug(prop),
                        level: EpistemicLevel::Unreliable,
                    });
                }
            }
            "corroborate" => {
                if let Some((who, prop)) = arg.split_once(':') {
                    push_op(ClipOp::Upgrade {
                        who: slug(who),
                        prop: slug(prop),
                        level: EpistemicLevel::Observed,
                    });
                }
            }
            "rely_canon" => {
                if let Some((who, prop)) = arg.split_once(':') {
                    push_op(ClipOp::Rely {
                        who: slug(who),
                        prop: slug(prop),
                    });
                }
            }
            "event" => {
                let (name, t) = if let Some((n, ts)) = arg.split_once('@') {
                    (slug(n), ts.trim().parse::<i64>().unwrap_or(c.story_start))
                } else {
                    (slug(arg), c.story_start)
                };
                push_op(ClipOp::EventMark { name, time: t });
            }
            "requires_before" => {
                if let Some((a, b)) = arg.split_once("->") {
                    push_op(ClipOp::RequiresBefore {
                        earlier: slug(a),
                        later: slug(b),
                    });
                }
            }
            "branch" => {
                if let Some((grp, rhs)) = arg.split_once(':') {
                    let arms: Vec<Vec<String>> = rhs
                        .split('|')
                        .map(|arm| {
                            arm.split("->")
                                .map(slug)
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<String>>()
                        })
                        .filter(|arm| !arm.is_empty())
                        .collect();
                    if !arms.is_empty() {
                        push_op(ClipOp::Branch {
                            group: slug(grp),
                            arms,
                        });
                    }
                }
            }
            "merge" => {
                let grp = slug(arg);
                if !grp.is_empty() {
                    push_op(ClipOp::Merge { group: grp });
                }
            }
            "loop" => {
                let (name, carry) = parse_loop_header(arg);
                if !name.is_empty() {
                    push_op(ClipOp::LoopStart { name, carry });
                }
            }
            "loop_back" => {
                let name = slug(arg);
                if !name.is_empty() {
                    push_op(ClipOp::LoopBack { name });
                }
            }
            "distance" => {
                // Syntax: `@distance Shire <-> Rivendell: 20`
                if let Some((pair, val_str)) = arg.split_once(':') {
                    if let (Some((a, b)), Ok(min_t)) =
                        (pair.split_once("<->"), val_str.trim().parse::<i64>())
                    {
                        push_op(ClipOp::Distance {
                            loc_a: slug(a),
                            loc_b: slug(b),
                            min_time: min_t.max(0),
                        });
                    }
                }
            }
            "establish" => {
                for m in arg.split(',').map(slug).filter(|s| !s.is_empty()) {
                    push_op(ClipOp::Establish { mechanism: m });
                }
            }
            "transit" => {
                // Syntax: `@transit Harry, Cedric: portkey`
                let (who_raw, mech) = match arg.split_once(':') {
                    Some((w, m)) => (w, slug(m)),
                    None => (arg, String::new()),
                };
                for w in who_raw.split(',').map(slug).filter(|s| !s.is_empty()) {
                    push_op(ClipOp::Transit {
                        who: w,
                        mechanism: mech.clone(),
                    });
                }
            }
            "concurrent_self" => {
                // Syntax: `@concurrent_self Harry, Hermione: forbid_colocate` or `allow_colocate`
                let (who_raw, mode_raw) = match arg.split_once(':') {
                    Some((w, m)) => (w, m.trim().to_ascii_lowercase()),
                    None => (arg, "forbid_colocate".to_string()),
                };
                let forbid_colocate = mode_raw != "allow_colocate";
                for w in who_raw.split(',').map(slug).filter(|s| !s.is_empty()) {
                    push_op(ClipOp::ConcurrentSelf {
                        who: w,
                        forbid_colocate,
                    });
                }
            }
            "revive" => {
                // Syntax: `@revive Gandalf: valar_maiar_origin`
                let (who_raw, mech) = match arg.split_once(':') {
                    Some((w, m)) => (w, slug(m)),
                    None => (arg, String::new()),
                };
                let w = slug(who_raw);
                if !w.is_empty() {
                    push_op(ClipOp::Revive {
                        who: w,
                        mechanism: mech,
                    });
                }
            }
            "destroy" => {
                // Syntax: `@destroy Harry: horcrux_diary`
                if let Some((who_raw, item_raw)) = arg.split_once(':') {
                    let w = slug(who_raw);
                    let it = slug(item_raw);
                    if !w.is_empty() && !it.is_empty() {
                        push_op(ClipOp::Present(w.clone()));
                        push_op(ClipOp::Destroy { who: w, item: it });
                    }
                }
            }
            "date_bind" => {
                // Syntax: `@date_bind scene_now = 1890-10-09`
                if let Some((lbl, d)) = arg.split_once('=') {
                    let l = slug(lbl);
                    let dr = d.trim().to_string();
                    if !l.is_empty() && !dr.is_empty() {
                        push_op(ClipOp::DateBind {
                            label: l,
                            date_raw: dr,
                        });
                    }
                }
            }
            "calendar_anchor" => {
                // Syntax: `@calendar_anchor 1890-10-09 = Thursday` or `@calendar_anchor 08-06 = Saturday`
                if let Some((d, wd)) = arg.split_once('=') {
                    let dr = d.trim().to_string();
                    let w = wd.trim().to_string();
                    if !dr.is_empty() && !w.is_empty() {
                        push_op(ClipOp::CalendarAnchor {
                            date_raw: dr,
                            weekday: w,
                        });
                    }
                }
            }
            "date_delta" => {
                // Syntax: `@date_delta 1890-04-27 -> 1890-10-09 == 2 months`
                if let Some((lhs, rhs)) = arg.split_once("==") {
                    if let Some((da, db)) = lhs.split_once("->") {
                        let mut parts = rhs.split_whitespace();
                        if let (Some(n_str), Some(unit_str)) = (parts.next(), parts.next()) {
                            if let Ok(n) = n_str.parse::<i64>() {
                                push_op(ClipOp::DateDelta {
                                    date_a: da.trim().to_string(),
                                    date_b: db.trim().to_string(),
                                    claimed_val: n,
                                    unit: unit_str.trim().to_ascii_lowercase(),
                                });
                            }
                        }
                    }
                }
            }
            "age" => {
                // Syntax: `@age Alice @ 1890 = 24`
                if let Some((lhs, age_str)) = arg.split_once('=') {
                    if let Some((who_raw, yr_str)) = lhs.split_once('@') {
                        if let (Ok(yr), Ok(ag)) =
                            (yr_str.trim().parse::<i64>(), age_str.trim().parse::<i64>())
                        {
                            push_op(ClipOp::AgeClaim {
                                who: slug(who_raw),
                                year: yr,
                                age: ag,
                            });
                        }
                    }
                }
            }
            "attr" => {
                // Syntax: `@attr Alice.eyes = green`
                if let Some((lhs, val)) = arg.split_once('=') {
                    if let Some((who_raw, tr_raw)) = lhs.split_once('.') {
                        push_op(ClipOp::AttrSet {
                            who: slug(who_raw),
                            trait_name: slug(tr_raw),
                            value: slug(val),
                        });
                    }
                }
            }
            "mutate_attr" => {
                // Syntax: `@mutate_attr Alice.hair: brown -> silver`
                if let Some((lhs, rhs)) = arg.split_once(':') {
                    if let (Some((who_raw, tr_raw)), Some((f, t))) =
                        (lhs.split_once('.'), rhs.split_once("->"))
                    {
                        push_op(ClipOp::AttrMutate {
                            who: slug(who_raw),
                            trait_name: slug(tr_raw),
                            from: slug(f),
                            to: slug(t),
                        });
                    }
                }
            }
            "reveal" => {
                // Syntax: `@reveal secret_plan` or `@reveal secret_plan: Alice, Bob`
                let (fact_raw, wits_raw) = match arg.split_once(':') {
                    Some((f, w)) => (f, Some(w)),
                    None => (arg, None),
                };
                let fact = slug(fact_raw);
                let witnesses: Vec<String> = wits_raw
                    .map(|w| w.split(',').map(slug).filter(|s| !s.is_empty()).collect())
                    .unwrap_or_default();
                if !fact.is_empty() {
                    for w in &witnesses {
                        push_op(ClipOp::Present(w.clone()));
                    }
                    push_op(ClipOp::Reveal { fact, witnesses });
                }
            }
            "tell_fact" => {
                // Syntax: `@tell_fact Alice -> Bob, Carol: secret_plan`
                if let Some((route, fact_raw)) = arg.split_once(':') {
                    if let Some((f_raw, t_raw)) = route.split_once("->") {
                        let from = slug(f_raw);
                        let to: Vec<String> =
                            t_raw.split(',').map(slug).filter(|s| !s.is_empty()).collect();
                        let fact = slug(fact_raw);
                        if !from.is_empty() && !to.is_empty() && !fact.is_empty() {
                            push_op(ClipOp::Present(from.clone()));
                            for rec in &to {
                                push_op(ClipOp::Present(rec.clone()));
                            }
                            push_op(ClipOp::TellFact { from, to, fact });
                        }
                    }
                }
            }
            "share_notes" => {
                // Syntax: `@share_notes Mina -> Seward, VanHelsing, Arthur`
                if let Some((f_raw, t_raw)) = arg.split_once("->") {
                    let from = slug(f_raw);
                    let to: Vec<String> =
                        t_raw.split(',').map(slug).filter(|s| !s.is_empty()).collect();
                    if !from.is_empty() && !to.is_empty() {
                        push_op(ClipOp::ShareNotes { from, to });
                    }
                }
            }
            "know_ref" => {
                // Syntax: `@know_ref Bob: secret_plan`
                if let Some((who_raw, fact_raw)) = arg.split_once(':') {
                    let who = slug(who_raw);
                    let fact = slug(fact_raw);
                    if !who.is_empty() && !fact.is_empty() {
                        push_op(ClipOp::Present(who.clone()));
                        push_op(ClipOp::KnowRef { who, fact });
                    }
                }
            }
            "require_fsm" => {
                // Syntax: `@require_fsm arc_name: expected_state`
                if let Some((arc_raw, st_raw)) = arg.split_once(':') {
                    let arc = slug(arc_raw);
                    let expected = slug(st_raw);
                    if !arc.is_empty() && !expected.is_empty() {
                        push_op(ClipOp::FsmRequire { arc, expected });
                    }
                }
            }
            "record" => {
                // Syntax: `@record wand_history: James`
                if let Some((log_raw, ev_raw)) = arg.split_once(':') {
                    let log = slug(log_raw);
                    let event = slug(ev_raw);
                    if !log.is_empty() && !event.is_empty() {
                        push_op(ClipOp::RecordEvent { log, event });
                    }
                }
            }
            "replay_reverse" => {
                // Syntax: `@replay_reverse deaths: Lily, James`
                if let Some((log_raw, list_raw)) = arg.split_once(':') {
                    let log = slug(log_raw);
                    let items: Vec<String> = list_raw
                        .split(',')
                        .map(slug)
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !log.is_empty() && items.len() >= 2 {
                        push_op(ClipOp::ReplayOrder {
                            log,
                            items,
                            reverse: true,
                        });
                    }
                }
            }
            "replay_forward" => {
                // Syntax: `@replay_forward deaths: James, Lily`
                if let Some((log_raw, list_raw)) = arg.split_once(':') {
                    let log = slug(log_raw);
                    let items: Vec<String> = list_raw
                        .split(',')
                        .map(slug)
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !log.is_empty() && items.len() >= 2 {
                        push_op(ClipOp::ReplayOrder {
                            log,
                            items,
                            reverse: false,
                        });
                    }
                }
            }
            "available" => {
                // Syntax: `@available playstation >= 1994-12-03` or `@available playstation >= 1995`
                if let Some((item_raw, date_part)) = arg.split_once(">=") {
                    let item = slug(item_raw);
                    let raw_d = date_part.trim();
                    let min_date = if raw_d.len() == 4 && raw_d.chars().all(|c| c.is_ascii_digit()) {
                        format!("{raw_d}-01-01")
                    } else {
                        raw_d.to_string()
                    };
                    if !item.is_empty() && !min_date.is_empty() {
                        push_op(ClipOp::AvailableAfter { item, min_date });
                    }
                }
            }
            "clip_date" => {
                // Syntax: `@clip_date 1994-08-01` or `@clip_date 1994`
                let raw_d = arg.trim();
                let norm = if raw_d.len() == 4 && raw_d.chars().all(|c| c.is_ascii_digit()) {
                    format!("{raw_d}-01-01")
                } else {
                    raw_d.to_string()
                };
                if !norm.is_empty() {
                    push_op(ClipOp::ClipDate { date_raw: norm });
                }
            }
            _ => {}
        }
    }

    flush_cur(&mut cur, &mut clips, lines.len());
    if !global_cast.is_empty() && !clips.is_empty() {
        let mut combined = global_cast;
        combined.append(&mut clips[0].ops);
        clips[0].ops = combined;
    }
    for (i, c) in clips.iter_mut().enumerate() {
        c.discourse_index = initial_clip_offset + i;
    }
    clips
}

fn collect_markdown_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("failed to read directory {}: {e}", dir.display()))?
        .filter_map(|res| res.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_markdown_files(&p, out)?;
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("md"))
            .unwrap_or(false)
        {
            out.push(p);
        }
    }
    Ok(())
}

/// Load and segment either a single Markdown file OR a multi-chapter directory
/// (recursively sorted `.md` files merged into one cross-chapter NLE clip graph).
pub fn parse_segmented_timeline_path(path: &Path) -> Result<Vec<Clip>, String> {
    if path.is_file() {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("manuscript.md");
        return Ok(parse_segmented_timeline_with_source(&text, fname, 0, 0));
    }
    if path.is_dir() {
        let mut files = Vec::new();
        collect_markdown_files(path, &mut files)?;
        if files.is_empty() {
            return Err(format!("No .md chapter files found in {}", path.display()));
        }
        let mut all_clips: Vec<Clip> = Vec::new();
        let mut next_time: i64 = 0;
        for f in files {
            let text = fs::read_to_string(&f)
                .map_err(|e| format!("failed to read {}: {e}", f.display()))?;
            let rel = f
                .strip_prefix(path)
                .unwrap_or(&f)
                .to_string_lossy()
                .to_string();
            let mut chapter_clips =
                parse_segmented_timeline_with_source(&text, &rel, all_clips.len(), next_time);
            if let Some(max_end) = chapter_clips.iter().map(|c| c.story_end).max() {
                next_time = max_end.max(next_time) + 10;
            }
            all_clips.append(&mut chapter_clips);
        }
        for (i, c) in all_clips.iter_mut().enumerate() {
            c.discourse_index = i;
        }
        return Ok(all_clips);
    }
    Err(format!("Path does not exist: {}", path.display()))
}

/// Reorder clips along the Discourse Track (*Syuzhet*) by clip_id list,
/// simulating NLE cut reordering while keeping each clip's `story_start..story_end` intact.
pub fn reorder_discourse_track(clips: Vec<Clip>, order: &[String]) -> Result<Vec<Clip>, String> {
    let mut by_id: HashMap<String, Clip> =
        clips.into_iter().map(|c| (c.clip_id.clone(), c)).collect();
    let mut out: Vec<Clip> = Vec::new();
    for raw in order {
        let key = slug(raw);
        match by_id.remove(&key) {
            Some(c) => out.push(c),
            None => return Err(format!("Unknown clip_id `{raw}` in --reorder list")),
        }
    }
    let mut rest: Vec<Clip> = by_id.into_values().collect();
    rest.sort_by_key(|c| c.discourse_index);
    out.extend(rest);
    for (i, c) in out.iter_mut().enumerate() {
        c.discourse_index = i;
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Abstract Fabula Dataflow State, Branch Meet (⊓), and Time-Loop Fixed Point
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FabulaState {
    dead_at: HashMap<String, (i64, String, usize)>,
    may_dead: HashMap<String, (String, i64, String, usize)>,
    item_owner: HashMap<String, (String, String)>,
    item_branch_gap: HashMap<String, String>,
    fsm_state: HashMap<String, (String, String)>,
    fsm_branch_gap: HashMap<String, String>,
    epistemic: HashMap<(String, String), (EpistemicLevel, String)>,
    epistemic_branch_gap: HashMap<(String, String), String>,
    /// Physical items acquired inside a time-loop that were reset on `@loop_back`
    loop_reset_items: HashMap<String, String>,
    /// Epistemic claims learned inside a time-loop by non-looper actors that were erased on reset
    loop_erased_claims: HashMap<(String, String), String>,
    /// Permanently destroyed artifacts: item -> (story_time, clip_id, md_line)
    destroyed_items: HashMap<String, (i64, String, usize)>,
    /// Established world capabilities/mechanisms/resources available for `@transit` and `@revive`
    established: HashMap<String, String>,
    /// Ordered causal event logs (`@record <log>: <event>` plus implicit `deaths` log from `@die`)
    event_logs: HashMap<String, Vec<(String, i64, String, usize)>>,
}

fn meet_fabula_states(group: &str, branch_exits: &[(String, FabulaState)]) -> FabulaState {
    let mut out = FabulaState::default();
    if branch_exits.is_empty() {
        return out;
    }

    // 1. Mortality Meet: Must-Be-Dead (intersection) + May-Be-Dead (union)
    let mut all_dead_chars: BTreeSet<String> = BTreeSet::new();
    for (_, st) in branch_exits {
        all_dead_chars.extend(st.dead_at.keys().cloned());
        all_dead_chars.extend(st.may_dead.keys().cloned());
    }
    for ch in all_dead_chars {
        let dead_everywhere = branch_exits.iter().all(|(_, st)| st.dead_at.contains_key(&ch));
        if dead_everywhere {
            if let Some((_, st)) = branch_exits.first() {
                if let Some(rec) = st.dead_at.get(&ch) {
                    out.dead_at.insert(ch, rec.clone());
                }
            }
        } else {
            for (b_label, st) in branch_exits {
                if let Some((dt, dclip, dline)) = st.dead_at.get(&ch) {
                    out.may_dead
                        .insert(ch.clone(), (b_label.clone(), *dt, dclip.clone(), *dline));
                    break;
                }
                if let Some(rec) = st.may_dead.get(&ch) {
                    out.may_dead.insert(ch.clone(), rec.clone());
                    break;
                }
            }
        }
    }

    // 2. Ownership Meet: Must-Hold Intersection across ALL branches
    let mut all_items: BTreeSet<String> = BTreeSet::new();
    for (_, st) in branch_exits {
        all_items.extend(st.item_owner.keys().cloned());
        all_items.extend(st.item_branch_gap.keys().cloned());
    }
    for item in all_items {
        let owners: Vec<(&str, Option<&str>)> = branch_exits
            .iter()
            .map(|(lbl, st)| (lbl.as_str(), st.item_owner.get(&item).map(|(o, _)| o.as_str())))
            .collect();
        let first_owner = owners[0].1;
        if let Some(common_owner) = first_owner {
            if owners.iter().all(|(_, o)| *o == Some(common_owner)) {
                out.item_owner
                    .insert(item, (common_owner.to_string(), format!("merge:{group}")));
                continue;
            }
        }
        let summary: Vec<String> = owners
            .iter()
            .map(|(lbl, o)| match o {
                Some(who) => format!("branch `{lbl}` -> held by `{who}`"),
                None => format!("branch `{lbl}` -> not acquired"),
            })
            .collect();
        out.item_branch_gap
            .insert(item, format!("merge `{group}`: {}", summary.join("; ")));
    }

    // 2b. Destroyed items union (destroyed on all branches => definitely destroyed)
    let mut all_destroyed: BTreeSet<String> = BTreeSet::new();
    for (_, st) in branch_exits {
        all_destroyed.extend(st.destroyed_items.keys().cloned());
    }
    for item in all_destroyed {
        if branch_exits
            .iter()
            .all(|(_, st)| st.destroyed_items.contains_key(&item))
        {
            if let Some((_, st)) = branch_exits.first() {
                if let Some(rec) = st.destroyed_items.get(&item) {
                    out.destroyed_items.insert(item, rec.clone());
                }
            }
        }
    }

    // 2c. Established mechanisms intersection (must be established on all branches)
    let mut all_est: BTreeSet<String> = BTreeSet::new();
    for (_, st) in branch_exits {
        all_est.extend(st.established.keys().cloned());
    }
    for mech in all_est {
        if branch_exits.iter().all(|(_, st)| st.established.contains_key(&mech)) {
            out.established.insert(mech, format!("merge:{group}"));
        }
    }

    // 3. FSM Meet: Must-Agree Intersection across ALL branches
    let mut all_arcs: BTreeSet<String> = BTreeSet::new();
    for (_, st) in branch_exits {
        all_arcs.extend(st.fsm_state.keys().cloned());
        all_arcs.extend(st.fsm_branch_gap.keys().cloned());
    }
    for arc in all_arcs {
        let states: Vec<(&str, Option<&str>)> = branch_exits
            .iter()
            .map(|(lbl, st)| (lbl.as_str(), st.fsm_state.get(&arc).map(|(s, _)| s.as_str())))
            .collect();
        let first_st = states[0].1;
        if let Some(common_st) = first_st {
            if states.iter().all(|(_, s)| *s == Some(common_st)) {
                out.fsm_state
                    .insert(arc, (common_st.to_string(), format!("merge:{group}")));
                continue;
            }
        }
        let summary: Vec<String> = states
            .iter()
            .map(|(lbl, s)| match s {
                Some(v) => format!("branch `{lbl}` -> `{v}`"),
                None => format!("branch `{lbl}` -> uninitialized"),
            })
            .collect();
        out.fsm_branch_gap
            .insert(arc, format!("merge `{group}`: {}", summary.join("; ")));
    }

    // 4. Epistemic Lattice Meet: Minimum level across ALL branches
    let mut all_claims: BTreeSet<(String, String)> = BTreeSet::new();
    for (_, st) in branch_exits {
        all_claims.extend(st.epistemic.keys().cloned());
    }
    for key in all_claims {
        let mut min_lvl = EpistemicLevel::Observed;
        let mut weakest_branch = String::new();
        let mut weakest_src = String::new();
        let mut any_grounded = false;
        let mut branch_summary: Vec<String> = Vec::new();

        for (lbl, st) in branch_exits {
            let (lvl, src) = match st.epistemic.get(&key) {
                Some((l, s)) => (*l, s.clone()),
                None => (EpistemicLevel::Unknown, format!("absent on branch `{lbl}`")),
            };
            if lvl.is_grounded() {
                any_grounded = true;
            }
            branch_summary.push(format!("branch `{lbl}` -> {}", lvl.as_str()));
            if lvl < min_lvl || weakest_branch.is_empty() {
                min_lvl = lvl;
                weakest_branch = lbl.clone();
                weakest_src = src;
            }
        }
        out.epistemic.insert(key.clone(), (min_lvl, weakest_src));
        if !min_lvl.is_grounded() && any_grounded {
            out.epistemic_branch_gap.insert(
                key,
                format!(
                    "merge `{group}` weakest path is branch `{weakest_branch}` ({}); all paths: {}",
                    min_lvl.as_str(),
                    branch_summary.join("; ")
                ),
            );
        }
    }

    out
}

/// Monotone Kildall join on `@loop_back`: resets physical state to `entry` (unless `LoopCarry::All`)
/// while carrying allowed epistemic knowledge across loop iterations.
fn join_loop_carry(
    loop_name: &str,
    entry: &FabulaState,
    prev_in: &FabulaState,
    body_exit: &FabulaState,
    carry: &LoopCarry,
) -> FabulaState {
    if matches!(carry, LoopCarry::All) {
        let mut next = body_exit.clone();
        for (k, (lvl, src)) in &prev_in.epistemic {
            let cur = next
                .epistemic
                .get(k)
                .map(|(l, _)| *l)
                .unwrap_or(EpistemicLevel::Unknown);
            if *lvl > cur {
                next.epistemic.insert(k.clone(), (*lvl, src.clone()));
            }
        }
        return next;
    }

    let mut next = entry.clone();
    next.epistemic = prev_in.epistemic.clone();
    next.loop_reset_items = prev_in.loop_reset_items.clone();
    next.loop_erased_claims = prev_in.loop_erased_claims.clone();

    // Flag physical items acquired inside the loop that do NOT survive physical reset
    for (item, (_owner, src_clip)) in &body_exit.item_owner {
        if !entry.item_owner.contains_key(item) {
            next.loop_reset_items.insert(
                item.clone(),
                format!(
                    "loop `{loop_name}` resets physical items on `@loop_back` (acquired in `{src_clip}`)"
                ),
            );
        }
    }

    // Carry epistemic claims monotonically for permitted actors; flag erased non-looper claims
    for ((who, prop), (lvl, src)) in &body_exit.epistemic {
        let allowed = match carry {
            LoopCarry::EpistemicAll | LoopCarry::All => true,
            LoopCarry::EpistemicActor(looper) => who == looper,
        };
        if allowed {
            let cur = next
                .epistemic
                .get(&(who.clone(), prop.clone()))
                .map(|(l, _)| *l)
                .unwrap_or(EpistemicLevel::Unknown);
            if *lvl > cur {
                next.epistemic.insert(
                    (who.clone(), prop.clone()),
                    (*lvl, format!("loop-carried via `{loop_name}` ({src})")),
                );
            }
        } else if lvl.is_grounded() && !entry.epistemic.contains_key(&(who.clone(), prop.clone())) {
            let looper_label = match carry {
                LoopCarry::EpistemicActor(l) => l.as_str(),
                _ => "looper",
            };
            next.loop_erased_claims.insert(
                (who.clone(), prop.clone()),
                format!(
                    "loop `{loop_name}` carries memory only for `{looper_label}`; `{who}`'s observation ({src}) was erased on `@loop_back`"
                ),
            );
        }
    }

    next
}

fn eval_clip(
    clip_idx: usize,
    clips: &[Clip],
    clip_index_by_id: &HashMap<String, usize>,
    event_times: &HashMap<String, i64>,
    state: &mut FabulaState,
    branch_exits: &mut HashMap<String, Vec<(String, FabulaState)>>,
    diags: &mut Vec<NleDiagnostic>,
    opts: AnalyzeOptions,
) {
    let c = &clips[clip_idx];
    let mut reported_dead_in_clip: HashSet<String> = HashSet::new();

    for lop in &c.ops {
        match &lop.op {
            ClipOp::Branch { group, arms } => {
                let entry_snapshot = state.clone();
                let mut exits: Vec<(String, FabulaState)> = Vec::new();
                for arm in arms {
                    let mut arm_state = entry_snapshot.clone();
                    let label = arm.join(" -> ");
                    let mut arm_indices: Vec<usize> = Vec::new();
                    for cid in arm {
                        if let Some(&idx) = clip_index_by_id.get(cid) {
                            arm_indices.push(idx);
                        } else {
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("CFG BRANCH TARGET ERROR"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: c.clip_id.clone(),
                                source_file: c.source_file.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "Branch `{group}` references unknown clip `{cid}`"
                                ),
                                detail: format!("Tag: @{}", lop.tag),
                            });
                        }
                    }
                    arm_indices.sort_by_key(|&i| {
                        (clips[i].story_start, clips[i].story_end, clips[i].discourse_index)
                    });
                    for idx in arm_indices {
                        eval_clip(
                            idx,
                            clips,
                            clip_index_by_id,
                            event_times,
                            &mut arm_state,
                            branch_exits,
                            diags,
                            opts,
                        );
                    }
                    exits.push((label, arm_state));
                }
                branch_exits.insert(group.clone(), exits);
            }
            ClipOp::Merge { group } => {
                if let Some(exits) = branch_exits.remove(group) {
                    *state = meet_fabula_states(group, &exits);
                } else {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("CFG MERGE WITHOUT BRANCH"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "`@merge {group}` has no preceding `@branch {group}` in fabula time"
                        ),
                        detail: format!("Tag: @{}", lop.tag),
                    });
                }
            }
            ClipOp::Present(w) | ClipOp::Speak { from: w, .. } => {
                if let Some((dt, dclip, dline)) = state.dead_at.get(w) {
                    if reported_dead_in_clip.insert(w.clone()) {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("FABULA MORTALITY VIOLATION"),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Character `{w}` acts at story_time={} after dying at story_time={dt}",
                                c.story_start
                            ),
                            detail: format!("Death occurred in clip `{dclip}` (L{dline})"),
                        });
                    }
                } else if let Some((b_label, dt, dclip, dline)) = state.may_dead.get(w) {
                    if reported_dead_in_clip.insert(w.clone()) {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("CFG BRANCH DATAFLOW :: MAY-BE-DEAD AFTER MERGE"),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Character `{w}` acts unconditionally after merge at story_time={}, but died on branch `{b_label}` (story_time={dt})",
                                c.story_start
                            ),
                            detail: format!("Branch death occurred in clip `{dclip}` (L{dline})"),
                        });
                    }
                }
            }
            ClipOp::Die { who } => {
                if let Some((dt, dclip, dline)) = state.dead_at.get(who) {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("FABULA MORTALITY VIOLATION"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "Character `{who}` dies twice (already dead at story_time={dt})"
                        ),
                        detail: format!("Prior death in clip `{dclip}` (L{dline})"),
                    });
                } else {
                    state.may_dead.remove(who);
                    state
                        .dead_at
                        .insert(who.clone(), (c.story_start, c.clip_id.clone(), lop.md_line));
                    state.event_logs.entry("deaths".to_string()).or_default().push((
                        who.clone(),
                        c.story_start,
                        c.clip_id.clone(),
                        lop.md_line,
                    ));
                }
            }
            ClipOp::Establish { mechanism } => {
                state
                    .established
                    .insert(mechanism.clone(), c.clip_id.clone());
            }
            ClipOp::Foreshadow { gun } => {
                state.established.insert(gun.clone(), c.clip_id.clone());
            }
            ClipOp::Transit { who, mechanism } => {
                if mechanism.is_empty() || !state.established.contains_key(mechanism) {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("UNESTABLISHED MECHANISM / DEUS EX MACHINA"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "`{who}` uses `@transit` mechanism `{mechanism}` at story_time={} before it was established via `@establish`, `@hold`, or `@foreshadow`",
                            c.story_start
                        ),
                        detail: format!("Tag: @{}", lop.tag),
                    });
                }
            }
            ClipOp::Revive { who, mechanism } => {
                let was_dead =
                    state.dead_at.remove(who).is_some() || state.may_dead.remove(who).is_some();
                if !was_dead {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("FABULA REVIVAL VIOLATION"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "Cannot revive `{who}` at story_time={}: character is not dead",
                            c.story_start
                        ),
                        detail: format!("Tag: @{}", lop.tag),
                    });
                } else if mechanism.is_empty() || !state.established.contains_key(mechanism) {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("UNESTABLISHED MECHANISM / DEUS EX MACHINA"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "Revival of `{who}` at story_time={} cites unestablished mechanism `{mechanism}` (must be established earlier via `@establish`, `@hold`, or `@foreshadow`)",
                            c.story_start
                        ),
                        detail: format!("Tag: @{}", lop.tag),
                    });
                }
            }
            ClipOp::Destroy { who, item } => {
                if let Some((dt, dclip, dline)) = state.destroyed_items.get(item) {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("FABULA ARTIFACT DESTRUCTION VIOLATION"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "`{who}` attempts to destroy `{item}` at story_time={}, but `{item}` was already destroyed at story_time={dt}",
                            c.story_start
                        ),
                        detail: format!("Already destroyed in clip `{dclip}` (L{dline})"),
                    });
                } else {
                    state.item_owner.remove(item);
                    state.item_branch_gap.remove(item);
                    state.loop_reset_items.remove(item);
                    state.destroyed_items.insert(
                        item.clone(),
                        (c.story_start, c.clip_id.clone(), lop.md_line),
                    );
                }
            }
            ClipOp::Hold { owner, item } => {
                if let Some((dt, dclip, dline)) = state.destroyed_items.get(item) {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("FABULA ARTIFACT DESTRUCTION VIOLATION"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "`{owner}` cannot hold `{item}` at story_time={}: artifact was destroyed at story_time={dt}",
                            c.story_start
                        ),
                        detail: format!("Destroyed in clip `{dclip}` (L{dline})"),
                    });
                } else {
                    state.item_branch_gap.remove(item);
                    state.loop_reset_items.remove(item);
                    state.established.insert(item.clone(), c.clip_id.clone());
                    state
                        .item_owner
                        .insert(item.clone(), (owner.clone(), c.clip_id.clone()));
                }
            }
            ClipOp::Transfer { item, from, to } => {
                if let Some((dt, dclip, dline)) = state.destroyed_items.get(item) {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("FABULA ARTIFACT DESTRUCTION VIOLATION"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "`{from}` cannot transfer `{item}` to `{to}` at story_time={}: artifact was destroyed at story_time={dt}",
                            c.story_start
                        ),
                        detail: format!("Destroyed in clip `{dclip}` (L{dline})"),
                    });
                } else {
                    match state.item_owner.get(item).cloned() {
                        Some((cur_owner, _)) if cur_owner == *from => {
                            state.item_branch_gap.remove(item);
                            state.loop_reset_items.remove(item);
                            state
                                .item_owner
                                .insert(item.clone(), (to.clone(), c.clip_id.clone()));
                        }
                        Some((cur_owner, src_clip)) => {
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("FABULA DEF-USE / OWNERSHIP VIOLATION"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: c.clip_id.clone(),
                                source_file: c.source_file.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "`{from}` cannot transfer `{item}` to `{to}`; `{cur_owner}` currently holds it in fabula time"
                                ),
                                detail: format!("Last acquired/transferred in clip `{src_clip}`"),
                            });
                        }
                        None => {
                            if let Some(gap) = state.item_branch_gap.get(item) {
                                diags.push(NleDiagnostic {
                                    pass: Cow::Borrowed(
                                        "CFG BRANCH DATAFLOW :: ITEM NOT GUARANTEED ON ALL BRANCHES",
                                    ),
                                    severity: Cow::Borrowed("ERROR"),
                                    clip_id: c.clip_id.clone(),
                                    source_file: c.source_file.clone(),
                                    md_line: lop.md_line,
                                    message: format!(
                                        "`{from}` transfers `{item}` after merge, but ownership is not guaranteed on all branches"
                                    ),
                                    detail: gap.clone(),
                                });
                            } else if let Some(reset_msg) = state.loop_reset_items.get(item) {
                                diags.push(NleDiagnostic {
                                    pass: Cow::Borrowed("TIME-LOOP PHYSICAL RESET VIOLATION"),
                                    severity: Cow::Borrowed("ERROR"),
                                    clip_id: c.clip_id.clone(),
                                    source_file: c.source_file.clone(),
                                    md_line: lop.md_line,
                                    message: format!(
                                        "`{from}` transfers `{item}` across a physical loop reset without re-acquiring it"
                                    ),
                                    detail: reset_msg.clone(),
                                });
                            } else if opts.strict_moves_only {
                                // Implicit first-mention acquisition: move directly to `to`
                                state
                                    .item_owner
                                    .insert(item.clone(), (to.clone(), c.clip_id.clone()));
                            } else {
                                diags.push(NleDiagnostic {
                                    pass: Cow::Borrowed("FABULA DEF-USE / OWNERSHIP VIOLATION"),
                                    severity: Cow::Borrowed("ERROR"),
                                    clip_id: c.clip_id.clone(),
                                    source_file: c.source_file.clone(),
                                    md_line: lop.md_line,
                                    message: format!(
                                        "`{from}` transfers `{item}` at story_time={} before any dominating `@hold` in fabula time",
                                        c.story_start
                                    ),
                                    detail: format!("Prose: \"{}\"", lop.prose),
                                });
                            }
                        }
                    }
                }
            }
            ClipOp::UseItem { owner, item } => {
                if let Some((dt, dclip, dline)) = state.destroyed_items.get(item) {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("FABULA ARTIFACT DESTRUCTION VIOLATION"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "`{owner}` cannot use `{item}` at story_time={}: artifact was destroyed at story_time={dt}",
                            c.story_start
                        ),
                        detail: format!("Destroyed in clip `{dclip}` (L{dline})"),
                    });
                } else {
                    match state.item_owner.get(item) {
                        Some((cur_owner, _)) if cur_owner == owner => {}
                        Some((cur_owner, src_clip)) => {
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("FABULA DEF-USE / OWNERSHIP VIOLATION"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: c.clip_id.clone(),
                                source_file: c.source_file.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "`{owner}` uses `{item}` at story_time={}, but `{cur_owner}` holds it",
                                    c.story_start
                                ),
                                detail: format!("Current holder set in clip `{src_clip}`"),
                            });
                        }
                        None => {
                            if let Some(gap) = state.item_branch_gap.get(item) {
                                diags.push(NleDiagnostic {
                                    pass: Cow::Borrowed(
                                        "CFG BRANCH DATAFLOW :: ITEM NOT GUARANTEED ON ALL BRANCHES",
                                    ),
                                    severity: Cow::Borrowed("ERROR"),
                                    clip_id: c.clip_id.clone(),
                                    source_file: c.source_file.clone(),
                                    md_line: lop.md_line,
                                    message: format!(
                                        "`{owner}` uses `{item}` unconditionally after merge, but `{item}` is not held on all branches"
                                    ),
                                    detail: gap.clone(),
                                });
                            } else if let Some(reset_msg) = state.loop_reset_items.get(item) {
                                diags.push(NleDiagnostic {
                                    pass: Cow::Borrowed("TIME-LOOP PHYSICAL RESET VIOLATION"),
                                    severity: Cow::Borrowed("ERROR"),
                                    clip_id: c.clip_id.clone(),
                                    source_file: c.source_file.clone(),
                                    md_line: lop.md_line,
                                    message: format!(
                                        "`{owner}` uses `{item}` across a physical time-loop reset without re-acquiring it"
                                    ),
                                    detail: reset_msg.clone(),
                                });
                            } else if opts.strict_moves_only {
                                // Implicit first-mention acquisition: establish `owner` as current holder
                                state
                                    .item_owner
                                    .insert(item.clone(), (owner.clone(), c.clip_id.clone()));
                            } else {
                                diags.push(NleDiagnostic {
                                    pass: Cow::Borrowed("FABULA DEF-USE / OWNERSHIP VIOLATION"),
                                    severity: Cow::Borrowed("ERROR"),
                                    clip_id: c.clip_id.clone(),
                                    source_file: c.source_file.clone(),
                                    md_line: lop.md_line,
                                    message: format!(
                                        "`{owner}` uses `{item}` at story_time={} with no prior dominating `@hold`",
                                        c.story_start
                                    ),
                                    detail: format!("Prose: \"{}\"", lop.prose),
                                });
                            }
                        }
                    }
                }
            }
            ClipOp::BorrowRead { reader, item } => {
                if let Some((dt, dclip, dline)) = state.destroyed_items.get(item) {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("FABULA ARTIFACT DESTRUCTION VIOLATION"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "`{reader}` cannot borrow/read `{item}` at story_time={}: artifact was destroyed at story_time={dt}",
                            c.story_start
                        ),
                        detail: format!("Destroyed in clip `{dclip}` (L{dline})"),
                    });
                } else if !state.item_owner.contains_key(item) && !opts.strict_moves_only {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("FABULA DEF-USE / OWNERSHIP VIOLATION"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "`{reader}` borrows/reads `{item}` at story_time={} with no prior dominating `@hold`",
                            c.story_start
                        ),
                        detail: format!("Prose: \"{}\"", lop.prose),
                    });
                }
            }
            ClipOp::FsmInit { arc, state: st } => {
                state.fsm_branch_gap.remove(arc);
                state
                    .fsm_state
                    .insert(arc.clone(), (st.clone(), c.clip_id.clone()));
            }
            ClipOp::FsmStep { arc, from, to } => match state.fsm_state.get(arc).cloned() {
                Some((cur_st, _)) if cur_st == *from => {
                    state.fsm_branch_gap.remove(arc);
                    state
                        .fsm_state
                        .insert(arc.clone(), (to.clone(), c.clip_id.clone()));
                }
                Some((cur_st, src_clip)) => {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("FABULA STATE MACHINE VIOLATION"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "Arc `{arc}` cannot transition `{from} -> {to}`; current fabula state is `{cur_st}`"
                        ),
                        detail: format!("Last state set in clip `{src_clip}`"),
                    });
                }
                None => {
                    if let Some(gap) = state.fsm_branch_gap.get(arc) {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed(
                                "CFG BRANCH DATAFLOW :: FSM STATE DIVERGED ACROSS BRANCHES",
                            ),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Arc `{arc}` transitions `{from} -> {to}` after merge, but branches do not agree on `{from}`"
                            ),
                            detail: gap.clone(),
                        });
                    } else {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("FABULA STATE MACHINE VIOLATION"),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Arc `{arc}` transitions `{from} -> {to}` before `@fsm {arc}: {from}` in fabula time"
                            ),
                            detail: format!("Prose: \"{}\"", lop.prose),
                        });
                    }
                }
            },
            ClipOp::FsmRequire { arc, expected } => match state.fsm_state.get(arc) {
                Some((cur_st, _)) if cur_st == expected => {}
                Some((cur_st, src_clip)) => {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("FABULA STATE MACHINE VIOLATION"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: c.clip_id.clone(),
                        source_file: c.source_file.clone(),
                        md_line: lop.md_line,
                        message: format!(
                            "Arc `{arc}` requires state `{expected}` at story_time={}, but current fabula state is `{cur_st}`",
                            c.story_start
                        ),
                        detail: format!("Last state set in clip `{src_clip}`"),
                    });
                }
                None => {
                    if let Some(gap) = state.fsm_branch_gap.get(arc) {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed(
                                "CFG BRANCH DATAFLOW :: FSM STATE DIVERGED ACROSS BRANCHES",
                            ),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Arc `{arc}` requires `{expected}` after merge, but branches do not agree"
                            ),
                            detail: gap.clone(),
                        });
                    } else {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("FABULA STATE MACHINE VIOLATION"),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Arc `{arc}` requires `{expected}` before `@fsm {arc}: ...` in fabula time"
                            ),
                            detail: format!("Tag: @{}", lop.tag),
                        });
                    }
                }
            },
            ClipOp::RecordEvent { log, event } => {
                state.event_logs.entry(log.clone()).or_default().push((
                    event.clone(),
                    c.story_start,
                    c.clip_id.clone(),
                    lop.md_line,
                ));
            }
            ClipOp::ReplayOrder {
                log,
                items,
                reverse,
            } => {
                let recorded = state.event_logs.get(log);
                let mut prev: Option<(usize, &str)> = None;
                for item in items {
                    let pos = recorded.and_then(|v| v.iter().position(|(ev, _, _, _)| ev == item));
                    match pos {
                        None => {
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("CAUSAL ORDER / REPLAY VIOLATION"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: c.clip_id.clone(),
                                source_file: c.source_file.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "Replay of `{log}` includes `{item}`, which was never recorded in fabula time"
                                ),
                                detail: format!("Tag: @{}", lop.tag),
                            });
                        }
                        Some(idx) => {
                            if let Some((prev_idx, prev_item)) = prev {
                                let valid = if *reverse {
                                    idx < prev_idx
                                } else {
                                    idx > prev_idx
                                };
                                if !valid {
                                    let dir = if *reverse {
                                        "reverse (LIFO)"
                                    } else {
                                        "forward (FIFO)"
                                    };
                                    diags.push(NleDiagnostic {
                                        pass: Cow::Borrowed("CAUSAL ORDER / REPLAY VIOLATION"),
                                        severity: Cow::Borrowed("ERROR"),
                                        clip_id: c.clip_id.clone(),
                                        source_file: c.source_file.clone(),
                                        md_line: lop.md_line,
                                        message: format!(
                                            "`{log}` {dir} replay emitted `{prev_item}` before `{item}`, contradicting recorded fabula order"
                                        ),
                                        detail: format!(
                                            "Recorded indices in `{log}`: `{prev_item}`=#{prev_idx}, `{item}`=#{idx}"
                                        ),
                                    });
                                }
                            }
                            prev = Some((idx, item.as_str()));
                        }
                    }
                }
            }
            ClipOp::Claim { who, prop, level } | ClipOp::Upgrade { who, prop, level } => {
                let key = (who.clone(), prop.clone());
                state.epistemic_branch_gap.remove(&key);
                state.loop_erased_claims.remove(&key);
                state.epistemic.insert(
                    key,
                    (
                        *level,
                        format!("taint source: clip `{}` (L{})", c.clip_id, lop.md_line),
                    ),
                );
            }
            ClipOp::Rely { who, prop } => {
                let key = (who.clone(), prop.clone());
                let (lvl, src_info) = match state.epistemic.get(&key) {
                    Some((l, s)) => (*l, s.clone()),
                    None => (
                        EpistemicLevel::Unknown,
                        "no dominating epistemic definition in fabula time".into(),
                    ),
                };
                if !lvl.is_grounded() {
                    if let Some(gap) = state.epistemic_branch_gap.get(&key) {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed(
                                "CFG BRANCH DATAFLOW :: EPISTEMIC CLAIM NOT GROUNDED ON ALL BRANCHES",
                            ),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "`{who}` relies on `{prop}` unconditionally after merge, but merged modality is `{}` (not Grounded on all paths)",
                                lvl.as_str()
                            ),
                            detail: gap.clone(),
                        });
                    } else if let Some(leak_msg) = state.loop_erased_claims.get(&key) {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("TIME-LOOP MEMORY LEAK (NON-LOOPER)"),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Non-looper `{who}` relies on `{prop}` from an erased time-loop iteration"
                            ),
                            detail: leak_msg.clone(),
                        });
                    } else {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("EPISTEMIC TAINT FLOW VIOLATION"),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "`{who}` relies on `{prop}` at story_time={} while epistemic modality is `{}` (not Grounded)",
                                c.story_start,
                                lvl.as_str()
                            ),
                            detail: src_info,
                        });
                    }
                }
            }
            ClipOp::RequiresBefore { earlier, later } => {
                if let (Some(&t1), Some(&t2)) = (event_times.get(earlier), event_times.get(later)) {
                    if t1 > t2 {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("FABULA ANACHRONISM"),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Event `{earlier}` (t={t1}) must precede `{later}` (t={t2}) in story time"
                            ),
                            detail: format!("Tag: @{}", lop.tag),
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

/// Run all 7 compiler static-analysis passes over the segmented NLE clip graph.
#[allow(dead_code)]
pub fn analyze_timeline(clips: Vec<Clip>) -> TimelineReport {
    analyze_timeline_with_options(clips, AnalyzeOptions::default())
}

/// Run all 7 compiler static-analysis passes with configurable analysis options
/// (e.g., `strict_moves_only` for raw-prose implicit-first-hold borrow checking):
///   1. NLE Track Interval-Overlap, Concurrent-Self & Spatial-Temporal Travel Bounds
///   2. Fabula Def-Use, Ownership, Mortality, FSM, Branching DAG Meet & Cyclic Time-Loop Fixed Point
///   3. Epistemic Taint / Information-Flow Lattice
///   4. Per-Clip Focalization Scope Verification
///   5. Discourse-Time Liveness / Dead-Store & Cut Order Diagnostics
///   6. Calendar SAT (Gregorian/Julian/Mod-7), Duration Delta, Age & Attribute Drift
///   7. Information-Flow Provenance Reachability (`@reveal`, `@tell_fact`, `@share_notes`, `@know_ref`)
pub fn analyze_timeline_with_options(clips: Vec<Clip>, opts: AnalyzeOptions) -> TimelineReport {
    let t0 = Instant::now();
    let mut diags: Vec<NleDiagnostic> = Vec::new();

    let clip_index_by_id: HashMap<String, usize> = clips
        .iter()
        .enumerate()
        .map(|(i, c)| (c.clip_id.clone(), i))
        .collect();
    let mut clip_branch: HashMap<String, (String, usize)> = HashMap::new();
    for c in &clips {
        for lop in &c.ops {
            if let ClipOp::Branch { group, arms } = &lop.op {
                for (arm_idx, arm) in arms.iter().enumerate() {
                    for cid in arm {
                        clip_branch.insert(cid.clone(), (group.clone(), arm_idx));
                    }
                }
            }
        }
    }

    let mut fabula_order: Vec<usize> = (0..clips.len()).collect();
    fabula_order.sort_by_key(|&i| {
        (clips[i].story_start, clips[i].story_end, clips[i].discourse_index)
    });

    // -----------------------------------------------------------------
    // PASS 1: NLE Track Interval-Overlap, Concurrent-Self & Spatial-Temporal Distance
    // -----------------------------------------------------------------
    let mut dist_map: HashMap<(String, String), i64> = HashMap::new();
    let mut clip_transits: HashMap<String, HashSet<String>> = HashMap::new();
    let mut clip_concurrent: HashMap<String, HashMap<String, bool>> = HashMap::new();

    for c in &clips {
        for lop in &c.ops {
            match &lop.op {
                ClipOp::Distance { loc_a, loc_b, min_time } => {
                    dist_map.insert((loc_a.clone(), loc_b.clone()), *min_time);
                    dist_map.insert((loc_b.clone(), loc_a.clone()), *min_time);
                }
                ClipOp::Transit { who, .. } => {
                    clip_transits
                        .entry(c.clip_id.clone())
                        .or_default()
                        .insert(format!("char:{who}"));
                }
                ClipOp::ConcurrentSelf { who, forbid_colocate } => {
                    clip_concurrent
                        .entry(c.clip_id.clone())
                        .or_default()
                        .insert(format!("char:{who}"), *forbid_colocate);
                }
                _ => {}
            }
        }
    }

    let mut tracks: BTreeMap<String, Vec<(i64, i64, String, String, String, usize)>> =
        BTreeMap::new();
    for c in &clips {
        if c.location.is_empty() {
            continue;
        }
        let mut seen_in_clip: HashSet<String> = HashSet::new();
        for lop in &c.ops {
            let entity = match &lop.op {
                ClipOp::Present(w) => Some(format!("char:{w}")),
                ClipOp::UseItem { item, .. }
                | ClipOp::Hold { item, .. }
                | ClipOp::Transfer { item, .. } => Some(format!("item:{item}")),
                _ => None,
            };
            if let Some(ent) = entity {
                if seen_in_clip.insert(ent.clone()) {
                    tracks.entry(ent).or_default().push((
                        c.story_start,
                        c.story_end,
                        c.location.clone(),
                        c.clip_id.clone(),
                        c.source_file.clone(),
                        lop.md_line,
                    ));
                }
            }
        }
    }
    for (entity, mut spans) in tracks {
        spans.sort_by_key(|s| (s.0, s.1));
        for i in 0..spans.len() {
            let a = &spans[i];
            for b in spans.iter().skip(i + 1) {
                if b.0 >= a.1 {
                    break;
                }
                if let (Some((ga, arm_a)), Some((gb, arm_b))) =
                    (clip_branch.get(&a.3), clip_branch.get(&b.3))
                {
                    if ga == gb && arm_a != arm_b {
                        continue;
                    }
                }
                let conc_rule = clip_concurrent
                    .get(&a.3)
                    .and_then(|m| m.get(&entity).copied())
                    .or_else(|| clip_concurrent.get(&b.3).and_then(|m| m.get(&entity).copied()));
                if let Some(forbid_colocate) = conc_rule {
                    if forbid_colocate && a.2.eq_ignore_ascii_case(&b.2) {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("CONCURRENT SELF-COLLISION VIOLATION"),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: b.3.clone(),
                            source_file: b.4.clone(),
                            md_line: b.5,
                            message: format!(
                                "`{entity}` occupies the same location `{}` across overlapping `@concurrent_self` clips [{}..{}] and [{}..{}] (forbid_colocate)",
                                a.2, a.0, a.1, b.0, b.1
                            ),
                            detail: format!(
                                "Colliding clips: `{}` (L{}) and `{}` (L{})",
                                a.3, a.5, b.3, b.5
                            ),
                        });
                    }
                    continue;
                }
                if !a.2.eq_ignore_ascii_case(&b.2) {
                    diags.push(NleDiagnostic {
                        pass: Cow::Borrowed("NLE TRACK COLLISION / BILOCATION"),
                        severity: Cow::Borrowed("ERROR"),
                        clip_id: b.3.clone(),
                        source_file: b.4.clone(),
                        md_line: b.5,
                        message: format!(
                            "`{entity}` overlaps in story time at two different locations: `{}` [{}..{}] vs `{}` [{}..{}]",
                            a.2, a.0, a.1, b.2, b.0, b.1
                        ),
                        detail: format!(
                            "Conflicting clips: `{}` (L{}) and `{}` (L{})",
                            a.3, a.5, b.3, b.5
                        ),
                    });
                }
            }
        }
        // Spatial-temporal travel-time lower-bound check on consecutive non-overlapping spans
        if !dist_map.is_empty() && entity.starts_with("char:") {
            for win in spans.windows(2) {
                let a = &win[0];
                let b = &win[1];
                if b.0 < a.1 {
                    continue; // overlapping handled above
                }
                if let (Some((ga, arm_a)), Some((gb, arm_b))) =
                    (clip_branch.get(&a.3), clip_branch.get(&b.3))
                {
                    if ga == gb && arm_a != arm_b {
                        continue;
                    }
                }
                let used_transit = clip_transits
                    .get(&b.3)
                    .map(|s| s.contains(&entity))
                    .unwrap_or(false);
                if used_transit {
                    continue;
                }
                let ka = slug(&a.2);
                let kb = slug(&b.2);
                if ka != kb {
                    if let Some(&min_t) = dist_map.get(&(ka, kb)) {
                        let dt = b.0 - a.1;
                        if dt < min_t {
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("SPATIAL-TEMPORAL TRAVEL VIOLATION"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: b.3.clone(),
                                source_file: b.4.clone(),
                                md_line: b.5,
                                message: format!(
                                    "`{entity}` travels from `{}` (ends t={}) to `{}` (starts t={}) in {dt} units, below minimum `@distance` of {min_t}",
                                    a.2, a.1, b.2, b.0
                                ),
                                detail: format!(
                                    "Clips: `{}` -> `{}` (declare established `@transit` or widen story_time gap)",
                                    a.3, b.3
                                ),
                            });
                        }
                    }
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // PASS 2 & PASS 3: Fabula Def-Use, Branch Meet & Cyclic Loop Fixed Point
    // -----------------------------------------------------------------
    let mut event_times: HashMap<String, i64> = HashMap::new();
    for &ci in &fabula_order {
        for lop in &clips[ci].ops {
            if let ClipOp::EventMark { name, time } = &lop.op {
                event_times.insert(name.clone(), *time);
            }
        }
    }

    let mut state = FabulaState::default();
    let mut branch_exits: HashMap<String, Vec<(String, FabulaState)>> = HashMap::new();

    let mut pos = 0;
    while pos < fabula_order.len() {
        let ci = fabula_order[pos];
        if clip_branch.contains_key(&clips[ci].clip_id) {
            pos += 1;
            continue;
        }

        // Check if this clip starts a cyclic `@loop <name>` region paired with `@loop_back <name>`
        let loop_header = clips[ci].ops.iter().find_map(|lop| {
            if let ClipOp::LoopStart { name, carry } = &lop.op {
                Some((name.clone(), carry.clone()))
            } else {
                None
            }
        });

        if let Some((loop_name, carry)) = loop_header {
            let tail_pos = (pos..fabula_order.len()).find(|&k| {
                clips[fabula_order[k]]
                    .ops
                    .iter()
                    .any(|lop| matches!(&lop.op, ClipOp::LoopBack { name } if name == &loop_name))
            });

            if let Some(end_pos) = tail_pos {
                let entry_state = state.clone();
                let mut iter_in = entry_state.clone();
                let loop_region = &fabula_order[pos..=end_pos];

                // Monotone Kildall worklist iteration (bounded lattice height => guaranteed convergence)
                for iter_idx in 0..8 {
                    let mut body_state = iter_in.clone();
                    let mut scratch_branch_exits = branch_exits.clone();
                    let mut scratch_diags = Vec::new();
                    for &lci in loop_region {
                        if clip_branch.contains_key(&clips[lci].clip_id) {
                            continue;
                        }
                        eval_clip(
                            lci,
                            &clips,
                            &clip_index_by_id,
                            &event_times,
                            &mut body_state,
                            &mut scratch_branch_exits,
                            &mut scratch_diags,
                            opts,
                        );
                    }
                    let next_in =
                        join_loop_carry(&loop_name, &entry_state, &iter_in, &body_state, &carry);
                    if iter_idx >= 1 && next_in == iter_in {
                        break;
                    }
                    iter_in = next_in;
                }

                // Final converged diagnostic pass over loop region
                let mut final_state = iter_in.clone();
                let mut header_exit_state = iter_in.clone();
                for (step, &lci) in loop_region.iter().enumerate() {
                    if clip_branch.contains_key(&clips[lci].clip_id) {
                        continue;
                    }
                    eval_clip(
                        lci,
                        &clips,
                        &clip_index_by_id,
                        &event_times,
                        &mut final_state,
                        &mut branch_exits,
                        &mut diags,
                        opts,
                    );
                    if step == 0 {
                        header_exit_state = final_state.clone();
                    }
                }

                // If the loop tail clip caused a death-triggered reset (`@die` + `@loop_back`),
                // exit the loop alive on the converged header state with converged carried knowledge.
                let tail_clip = &clips[fabula_order[end_pos]];
                let death_triggered_reset = tail_clip
                    .ops
                    .iter()
                    .any(|lop| matches!(&lop.op, ClipOp::Die { .. }));
                if death_triggered_reset && !matches!(carry, LoopCarry::All) {
                    let mut exit = header_exit_state;
                    exit.loop_reset_items.clear();
                    exit.loop_erased_claims.clear();
                    state = exit;
                } else {
                    final_state.loop_reset_items.clear();
                    final_state.loop_erased_claims.clear();
                    state = final_state;
                }

                pos = end_pos + 1;
                continue;
            }
        }

        eval_clip(
            ci,
            &clips,
            &clip_index_by_id,
            &event_times,
            &mut state,
            &mut branch_exits,
            &mut diags,
            opts,
        );
        pos += 1;
    }

    // -----------------------------------------------------------------
    // PASS 4: Per-Clip Focalization Scope Check
    // -----------------------------------------------------------------
    for c in &clips {
        for lop in &c.ops {
            if let ClipOp::Interiority { who, .. } = &lop.op {
                match &c.focalizer {
                    FocalizerMode::Omniscient | FocalizerMode::Unspecified => {}
                    FocalizerMode::Close(holder) if holder == who => {}
                    FocalizerMode::Epistolary { author, .. } if author == who => {}
                    other => {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("FOCALIZATION / HEAD-HOPPING"),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Entered `{who}`'s interiority inside focalization `{}`",
                                other.label()
                            ),
                            detail: format!("Prose: \"{}\"", lop.prose),
                        });
                    }
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // PASS 5: Discourse-Time Liveness / Dead-Store & Cut Order (Syuzhet)
    // -----------------------------------------------------------------
    let mut planted_guns: HashMap<String, (usize, String, String, usize)> = HashMap::new();
    let mut resolved_guns: HashSet<String> = HashSet::new();
    let mut planted_amb: HashMap<String, (String, String, usize)> = HashMap::new();
    let mut resolved_amb: HashSet<String> = HashSet::new();

    for c in &clips {
        for lop in &c.ops {
            match &lop.op {
                ClipOp::Foreshadow { gun } => {
                    planted_guns.insert(
                        gun.clone(),
                        (
                            c.discourse_index,
                            c.clip_id.clone(),
                            c.source_file.clone(),
                            lop.md_line,
                        ),
                    );
                }
                ClipOp::Fire { gun, .. } | ClipOp::Dismiss { gun } => {
                    resolved_guns.insert(gun.clone());
                    if !planted_guns.contains_key(gun) {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("SYUZHET CUT ORDER NOTE"),
                            severity: Cow::Borrowed("WARN"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Setup `{gun}` is paid off in discourse slot {} before being planted (cold-open / reverse reveal)",
                                c.discourse_index
                            ),
                            detail: format!(
                                "Clip `{}` [story {}..{}]",
                                c.clip_id, c.story_start, c.story_end
                            ),
                        });
                    }
                }
                ClipOp::Ambiguous { key, .. } => {
                    planted_amb.insert(
                        key.clone(),
                        (c.clip_id.clone(), c.source_file.clone(), lop.md_line),
                    );
                }
                ClipOp::PreserveAmbiguity { key } | ClipOp::ResolveAmbiguity { key, .. } => {
                    resolved_amb.insert(key.clone());
                }
                _ => {}
            }
        }
    }
    for (gun, (_didx, cid, sf, ln)) in &planted_guns {
        if !resolved_guns.contains(gun) {
            diags.push(NleDiagnostic {
                pass: Cow::Borrowed("LIVENESS / UNRESOLVED SETUP"),
                severity: Cow::Borrowed("ERROR"),
                clip_id: cid.clone(),
                source_file: sf.clone(),
                md_line: *ln,
                message: format!(
                    "Foreshadowed `{gun}` is still live at EOF (never fired or dismissed)"
                ),
                detail: format!("Planted in clip `{cid}` (L{ln})"),
            });
        }
    }
    for (key, (cid, sf, ln)) in &planted_amb {
        if !resolved_amb.contains(key) {
            diags.push(NleDiagnostic {
                pass: Cow::Borrowed("LIVENESS / UNRESOLVED AMBIGUITY"),
                severity: Cow::Borrowed("ERROR"),
                clip_id: cid.clone(),
                source_file: sf.clone(),
                md_line: *ln,
                message: format!("Ambiguity `{key}` was planted but neither preserved nor resolved"),
                detail: format!("Planted in clip `{cid}` (L{ln})"),
            });
        }
    }

    // -----------------------------------------------------------------
    // PASS 6: Calendar SAT (Gregorian & Mod-7), Duration Delta, Age & Trait Drift
    // -----------------------------------------------------------------
    run_pass6_calendar_and_attributes(&clips, &fabula_order, &mut diags);

    // -----------------------------------------------------------------
    // PASS 7: Information-Flow Provenance Reachability ("How Could They Know?")
    // -----------------------------------------------------------------
    run_pass7_epistemic_provenance(&clips, &fabula_order, &mut diags);

    sort_diagnostics(&mut diags, &clip_index_by_id, &clips);
    let error_count = diags.iter().filter(|d| d.severity == "ERROR").count();
    let warn_count = diags.iter().filter(|d| d.severity == "WARN").count();
    TimelineReport {
        clips,
        diagnostics: diags,
        error_count,
        warn_count,
        elapsed_us: t0.elapsed().as_micros(),
    }
}

fn is_leap_year(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
}

fn days_in_month(y: Option<i64>, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => match y {
            Some(yr) if is_leap_year(yr) => 29,
            None => 29, // allow Feb 29 when year unspecified
            _ => 28,
        },
        _ => 0,
    }
}

/// Howard Hinnant's exact civil-to-days count (1970-01-01 => 0, Thursday).
fn days_from_civil(y: i64, m: u8, d: u8) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = m as u64 + if m > 2 { 0 } else { 12 } - 3;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

fn weekday_name(idx: u8) -> &'static str {
    match idx {
        0 => "Monday",
        1 => "Tuesday",
        2 => "Wednesday",
        3 => "Thursday",
        4 => "Friday",
        5 => "Saturday",
        _ => "Sunday",
    }
}

fn parse_weekday(s: &str) -> Option<u8> {
    match s.trim().to_ascii_lowercase().as_str() {
        "monday" | "mon" => Some(0),
        "tuesday" | "tue" | "tues" => Some(1),
        "wednesday" | "wed" => Some(2),
        "thursday" | "thu" | "thur" | "thurs" => Some(3),
        "friday" | "fri" => Some(4),
        "saturday" | "sat" => Some(5),
        "sunday" | "sun" => Some(6),
        _ => None,
    }
}

/// Parse `YYYY-MM-DD` or `MM-DD` into `(Option<year>, month, day)` and validate calendar bounds.
fn parse_cal_date(raw: &str) -> Result<(Option<i64>, u8, u8), String> {
    let parts: Vec<&str> = raw.trim().split('-').collect();
    let (yr, m_str, d_str) = match parts.as_slice() {
        [y, m, d] => (
            Some(
                y.parse::<i64>()
                    .map_err(|_| format!("invalid year in `{raw}`"))?,
            ),
            *m,
            *d,
        ),
        [m, d] => (None, *m, *d),
        _ => return Err(format!("expected YYYY-MM-DD or MM-DD, got `{raw}`")),
    };
    let m = m_str
        .parse::<u8>()
        .map_err(|_| format!("invalid month in `{raw}`"))?;
    let d = d_str
        .parse::<u8>()
        .map_err(|_| format!("invalid day in `{raw}`"))?;
    let max_d = days_in_month(yr, m);
    if !(1..=12).contains(&m) || d < 1 || d > max_d {
        return Err(format!("impossible calendar date `{raw}`"));
    }
    Ok((yr, m, d))
}

/// Exact Julian calendar days relative to 1970-01-01 Gregorian (1969-12-19 Julian => 0, Thursday).
fn days_from_julian(y: i64, m: u8, d: u8) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let mp = m as i64 + if m > 2 { 0 } else { 12 } - 3;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let raw = y * 365 + y.div_euclid(4) + doy;
    raw - 719470
}

fn days_from_historical(y: i64, m: u8, d: u8) -> i64 {
    if y < 1582 || (y == 1582 && (m < 10 || (m == 10 && d < 15))) {
        days_from_julian(y, m, d)
    } else {
        days_from_civil(y, m, d)
    }
}

fn canonical_attr_value(trait_name: &str, val: &str) -> Option<&'static str> {
    if trait_name == "hair" || trait_name == "eyes" {
        match val {
            // Skip hair texture / length adjectives so "curly" vs "fair" is not flagged as color drift
            "curly" | "straight" | "wavy" | "short" | "long" | "thick" | "thin" | "tousled"
            | "large" | "bright" | "dreamy" | "penetrating" | "clear" | "pale" | "small" => {
                return None;
            }
            "blond" | "blonde" | "golden" | "fair" | "flaxen" | "yellow" => {
                return Some("blonde_fair");
            }
            "gray" | "grey" | "silver" => return Some("gray_silver"),
            "black" | "dark" | "jet_black" | "raven_black" | "blue_black" | "raven" | "ebony"
            | "jet" => {
                return Some("black_dark");
            }
            "red" | "crimson" | "scarlet" | "ruby" => return Some("red_crimson"),
            "brown" | "chestnut" | "auburn" => return Some("brown_auburn"),
            _ => {}
        }
    }
    None
}

fn attr_values_compatible(trait_name: &str, prev: &str, cur: &str) -> bool {
    if prev == cur {
        return true;
    }
    if trait_name == "hair" || trait_name == "eyes" {
        let is_non_color = |v: &str| {
            matches!(
                v,
                "curly"
                    | "straight"
                    | "wavy"
                    | "short"
                    | "long"
                    | "thick"
                    | "thin"
                    | "tousled"
                    | "large"
                    | "bright"
                    | "dreamy"
                    | "penetrating"
                    | "clear"
                    | "pale"
                    | "small"
            )
        };
        if is_non_color(prev) || is_non_color(cur) {
            return true;
        }
        if let (Some(a), Some(b)) = (
            canonical_attr_value(trait_name, prev),
            canonical_attr_value(trait_name, cur),
        ) {
            return a == b;
        }
    }
    false
}

fn run_pass6_calendar_and_attributes(
    clips: &[Clip],
    fabula_order: &[usize],
    diags: &mut Vec<NleDiagnostic>,
) {
    // First collect symbolic `@date_bind <label> = <date>` bindings across the entire work
    let mut date_bindings: HashMap<String, (String, String, usize)> = HashMap::new();
    for &ci in fabula_order {
        let c = &clips[ci];
        for lop in &c.ops {
            if let ClipOp::DateBind { label, date_raw } = &lop.op {
                match date_bindings.get(label) {
                    Some((prev_d, pclip, pline)) if prev_d != date_raw => {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("CALENDAR SYMBOLIC BINDING CONFLICT"),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Symbolic date `{label}` bound to `{date_raw}`, contradicting earlier binding `{prev_d}`"
                            ),
                            detail: format!("Prior binding in clip `{pclip}` (L{pline})"),
                        });
                    }
                    None => {
                        date_bindings.insert(
                            label.clone(),
                            (date_raw.clone(), c.clip_id.clone(), lop.md_line),
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    let resolve_date = |raw: &str| -> String {
        let k = slug(raw);
        if let Some((bound, _, _)) = date_bindings.get(&k) {
            bound.clone()
        } else {
            raw.trim().to_string()
        }
    };

    // Track mod-7 calendar offset per year bucket (None = year-less narrative epoch, reset on year rollover)
    let mut mod7_anchor: HashMap<Option<i64>, (i64, i64, String, String, String, usize)> =
        HashMap::new();
    let mut age_records: HashMap<String, Vec<(i64, i64, String, usize)>> = HashMap::new();
    let mut attr_state: HashMap<(String, String), (String, String, usize)> = HashMap::new();
    let mut era_bounds: HashMap<String, (i64, String, String, usize)> = HashMap::new();

    // Collect global `@available <item> >= <YYYY-MM-DD>` era bounds before checking clips
    for &ci in fabula_order {
        let c = &clips[ci];
        for lop in &c.ops {
            if let ClipOp::AvailableAfter { item, min_date } = &lop.op {
                if let Ok((Some(y), m, d)) = parse_cal_date(min_date) {
                    era_bounds.insert(
                        item.clone(),
                        (
                            days_from_historical(y, m, d),
                            min_date.clone(),
                            c.clip_id.clone(),
                            lop.md_line,
                        ),
                    );
                }
            }
        }
    }

    for &ci in fabula_order {
        let c = &clips[ci];
        let mut active_clip_date: Option<(i64, String)> = None;
        for lop in &c.ops {
            match &lop.op {
                ClipOp::ClipDate { date_raw } => {
                    let resolved = resolve_date(date_raw);
                    if let Ok((Some(y), m, d)) = parse_cal_date(&resolved) {
                        active_clip_date = Some((days_from_historical(y, m, d), resolved));
                    }
                }
                ClipOp::CalendarAnchor { date_raw, .. } => {
                    let resolved = resolve_date(date_raw);
                    if let Ok((Some(y), m, d)) = parse_cal_date(&resolved) {
                        active_clip_date = Some((days_from_historical(y, m, d), resolved));
                    }
                }
                ClipOp::DateBind { date_raw, .. } => {
                    if let Ok((Some(y), m, d)) = parse_cal_date(date_raw) {
                        active_clip_date =
                            Some((days_from_historical(y, m, d), date_raw.clone()));
                    }
                }
                _ => {}
            }
        }

        for lop in &c.ops {
            // Check item era availability against active clip date (chronological anachronism)
            let item_used: Option<&str> = match &lop.op {
                ClipOp::Hold { item, .. }
                | ClipOp::UseItem { item, .. }
                | ClipOp::BorrowRead { item, .. }
                | ClipOp::Transfer { item, .. } => Some(item.as_str()),
                _ => None,
            };
            if let (Some(item_name), Some((clip_day, clip_date_str))) =
                (item_used, active_clip_date.as_ref())
            {
                if let Some((min_day, min_date_str, decl_clip, decl_line)) =
                    era_bounds.get(item_name)
                {
                    if *clip_day < *min_day {
                        diags.push(NleDiagnostic {
                            pass: Cow::Borrowed("CALENDAR ANACHRONISM VIOLATION"),
                            severity: Cow::Borrowed("ERROR"),
                            clip_id: c.clip_id.clone(),
                            source_file: c.source_file.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Item `{item_name}` used on `{clip_date_str}`, before its earliest availability `{min_date_str}`"
                            ),
                            detail: format!(
                                "Era bound declared in clip `{decl_clip}` (L{decl_line})"
                            ),
                        });
                    }
                }
            }
            match &lop.op {
                ClipOp::CalendarAnchor { date_raw, weekday } => {
                    let resolved = resolve_date(date_raw);
                    let parsed_date = parse_cal_date(&resolved);
                    let parsed_wd = parse_weekday(weekday);
                    match (parsed_date, parsed_wd) {
                        (Err(err), _) => {
                            // If `date_raw` is an unbound symbolic label (starts with a letter, e.g. `ch003_today`), skip silently
                            if date_raw.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
                                diags.push(NleDiagnostic {
                                    pass: Cow::Borrowed("CALENDAR IMPOSSIBLE DATE"),
                                    severity: Cow::Borrowed("ERROR"),
                                    clip_id: c.clip_id.clone(),
                                    source_file: c.source_file.clone(),
                                    md_line: lop.md_line,
                                    message: format!("Invalid calendar date `{resolved}`: {err}"),
                                    detail: format!("Tag: @{}", lop.tag),
                                });
                            }
                        }
                        (Ok((yr_opt, m, d)), Some(wd)) => {
                            if let Some(y) = yr_opt {
                                let actual_wd =
                                    (days_from_historical(y, m, d) + 3).rem_euclid(7) as u8;
                                if actual_wd != wd {
                                    let cal_label = if y < 1582
                                        || (y == 1582 && (m < 10 || (m == 10 && d < 15)))
                                    {
                                        "Julian"
                                    } else {
                                        "Gregorian"
                                    };
                                    diags.push(NleDiagnostic {
                                        pass: Cow::Borrowed("CALENDAR WEEKDAY MISMATCH"),
                                        severity: Cow::Borrowed("ERROR"),
                                        clip_id: c.clip_id.clone(),
                                        source_file: c.source_file.clone(),
                                        md_line: lop.md_line,
                                        message: format!(
                                            "Date `{date_raw}` (`{resolved}`) is claimed to be {}, but {cal_label} calendar date was {}",
                                            weekday_name(wd),
                                            weekday_name(actual_wd)
                                        ),
                                        detail: format!("Tag: @{}", lop.tag),
                                    });
                                }
                            } else {
                                let ref_y = 2001_i64;
                                let doy =
                                    days_from_civil(ref_y, m, d) - days_from_civil(ref_y, 1, 1);
                                let off = (wd as i64 - doy).rem_euclid(7);
                                match mod7_anchor.get(&None).cloned() {
                                    // Moving backward in calendar month/day across fabula order crosses a New Year boundary;
                                    // start a fresh yearless Mod-7 epoch rather than false-flagging year N vs year N+1.
                                    Some((_, prev_doy, _, _, _, _)) if doy < prev_doy => {
                                        mod7_anchor.insert(
                                            None,
                                            (
                                                off,
                                                doy,
                                                resolved.clone(),
                                                weekday_name(wd).to_string(),
                                                c.clip_id.clone(),
                                                lop.md_line,
                                            ),
                                        );
                                    }
                                    Some((first_off, prev_doy, f_date, f_wd, f_clip, f_line)) => {
                                        // Across Feb 28 (doy 58) in a yearless span, a leap year shifts weekday offset by +1 mod 7
                                        // (so `off = (wd - doy_common) mod 7` shifts by +1 mod 7 when Feb 29 is inserted).
                                        let crosses_feb29 = prev_doy < 59 && doy >= 59;
                                        let leap_off = (first_off + 1).rem_euclid(7);
                                        let consistent =
                                            off == first_off || (crosses_feb29 && off == leap_off);
                                        if !consistent {
                                            let expected_wd =
                                                (doy + first_off).rem_euclid(7) as u8;
                                            diags.push(NleDiagnostic {
                                                pass: Cow::Borrowed("CALENDAR MOD-7 CONTRADICTION"),
                                                severity: Cow::Borrowed("ERROR"),
                                                clip_id: c.clip_id.clone(),
                                                source_file: c.source_file.clone(),
                                                md_line: lop.md_line,
                                                message: format!(
                                                    "`{resolved} = {}` contradicts earlier calendar anchor `{f_date} = {f_wd}` (under that calendar, `{resolved}` must be {})",
                                                    weekday_name(wd),
                                                    weekday_name(expected_wd)
                                                ),
                                                detail: format!(
                                                    "Conflicting anchor in clip `{f_clip}` (L{f_line})"
                                                ),
                                            });
                                        }
                                    }
                                    None => {
                                        mod7_anchor.insert(
                                            None,
                                            (
                                                off,
                                                doy,
                                                resolved.clone(),
                                                weekday_name(wd).to_string(),
                                                c.clip_id.clone(),
                                                lop.md_line,
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                ClipOp::DateDelta {
                    date_a,
                    date_b,
                    claimed_val,
                    unit,
                } => {
                    let ra = resolve_date(date_a);
                    let rb = resolve_date(date_b);
                    if let (Ok((ya, ma, da)), Ok((yb, mb, db))) =
                        (parse_cal_date(&ra), parse_cal_date(&rb))
                    {
                        let ref_ya = ya.or(yb).unwrap_or(2001);
                        let ref_yb = yb.or(ya).unwrap_or(ref_ya);
                        let actual_days = (days_from_historical(ref_yb, mb, db)
                            - days_from_historical(ref_ya, ma, da))
                        .abs();
                        let (claimed_days, tol): (f64, f64) = match unit.as_str() {
                            "day" | "days" => ((*claimed_val).abs() as f64, 1.5),
                            "week" | "weeks" => ((*claimed_val).abs() as f64 * 7.0, 3.5),
                            "month" | "months" => (
                                (*claimed_val).abs() as f64 * 30.4375,
                                ((*claimed_val).abs() as f64 * 6.0).max(16.0),
                            ),
                            "year" | "years" => (
                                (*claimed_val).abs() as f64 * 365.25,
                                ((*claimed_val).abs() as f64 * 45.0).max(45.0),
                            ),
                            _ => continue,
                        };
                        let diff = (actual_days as f64 - claimed_days).abs();
                        if diff > tol {
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("CALENDAR DURATION CONTRADICTION"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: c.clip_id.clone(),
                                source_file: c.source_file.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "Elapsed time `{date_a}` (`{ra}`) -> `{date_b}` (`{rb}`) is {actual_days} days, contradicting claimed `{claimed_val} {unit}` (~{:.0} days)",
                                    claimed_days
                                ),
                                detail: format!("Tag: @{}", lop.tag),
                            });
                        }
                    }
                }
                ClipOp::AgeClaim { who, year, age } => {
                    let recs = age_records.entry(who.clone()).or_default();
                    for (py, pa, pclip, pline) in recs.iter() {
                        let expected_delta = year - py;
                        let actual_delta = age - pa;
                        if (actual_delta - expected_delta).abs() > 1 {
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("CHARACTER AGE DRIFT VIOLATION"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: c.clip_id.clone(),
                                source_file: c.source_file.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "`{who}` is age {age} in {year}, contradicting age {pa} in {py} (expected ~{} +/- 1)",
                                    pa + expected_delta
                                ),
                                detail: format!("Prior age stated in clip `{pclip}` (L{pline})"),
                            });
                            break;
                        }
                    }
                    recs.push((*year, *age, c.clip_id.clone(), lop.md_line));
                }
                ClipOp::AttrSet {
                    who,
                    trait_name,
                    value,
                } => {
                    let key = (who.clone(), trait_name.clone());
                    match attr_state.get(&key) {
                        Some((prev_val, pclip, pline))
                            if !attr_values_compatible(trait_name, prev_val, value) =>
                        {
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("CHARACTER ATTRIBUTE DRIFT VIOLATION"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: c.clip_id.clone(),
                                source_file: c.source_file.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "`{who}.{trait_name}` changed silently from `{prev_val}` to `{value}` without `@mutate_attr`"
                                ),
                                detail: format!(
                                    "Earlier value set in clip `{pclip}` (L{pline})"
                                ),
                            });
                        }
                        None => {
                            attr_state.insert(
                                key,
                                (value.clone(), c.clip_id.clone(), lop.md_line),
                            );
                        }
                        _ => {}
                    }
                }
                ClipOp::AttrMutate {
                    who,
                    trait_name,
                    from,
                    to,
                } => {
                    let key = (who.clone(), trait_name.clone());
                    match attr_state.get(&key) {
                        Some((prev_val, pclip, pline)) if prev_val != from => {
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("CHARACTER ATTRIBUTE DRIFT VIOLATION"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: c.clip_id.clone(),
                                source_file: c.source_file.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "`@mutate_attr {who}.{trait_name}: {from} -> {to}` does not match current value `{prev_val}`"
                                ),
                                detail: format!("Current value set in clip `{pclip}` (L{pline})"),
                            });
                        }
                        _ => {
                            attr_state
                                .insert(key, (to.clone(), c.clip_id.clone(), lop.md_line));
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

fn copresence_path_exists(
    adj: &HashMap<String, HashSet<String>>,
    sources: &BTreeSet<String>,
    target: &str,
) -> bool {
    if sources.contains(target) {
        return true;
    }
    let mut visited: HashSet<&str> = HashSet::new();
    let mut q: VecDeque<&str> = VecDeque::new();
    for s in sources {
        visited.insert(s.as_str());
        q.push_back(s.as_str());
    }
    while let Some(u) = q.pop_front() {
        if let Some(nbs) = adj.get(u) {
            for v in nbs {
                if v == target {
                    return true;
                }
                if visited.insert(v.as_str()) {
                    q.push_back(v.as_str());
                }
            }
        }
    }
    false
}

fn run_pass7_epistemic_provenance(
    clips: &[Clip],
    fabula_order: &[usize],
    diags: &mut Vec<NleDiagnostic>,
) {
    let mut known_by: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut reveal_origin: HashMap<String, (String, usize)> = HashMap::new();
    let mut copresent_adj: HashMap<String, HashSet<String>> = HashMap::new();

    for &ci in fabula_order {
        let c = &clips[ci];
        let mut present_in_clip: BTreeSet<String> = BTreeSet::new();
        for lop in &c.ops {
            if let ClipOp::Present(w) = &lop.op {
                present_in_clip.insert(w.clone());
            }
        }
        // Record pairwise co-presence contact edges for reachability diagnostics
        let pres_vec: Vec<String> = present_in_clip.iter().cloned().collect();
        for i in 0..pres_vec.len() {
            for j in (i + 1)..pres_vec.len() {
                copresent_adj
                    .entry(pres_vec[i].clone())
                    .or_default()
                    .insert(pres_vec[j].clone());
                copresent_adj
                    .entry(pres_vec[j].clone())
                    .or_default()
                    .insert(pres_vec[i].clone());
            }
        }

        for lop in &c.ops {
            match &lop.op {
                ClipOp::Reveal { fact, witnesses } => {
                    let entry = known_by.entry(fact.clone()).or_default();
                    if witnesses.is_empty() {
                        entry.extend(present_in_clip.iter().cloned());
                    } else {
                        entry.extend(witnesses.iter().cloned());
                    }
                    reveal_origin
                        .entry(fact.clone())
                        .or_insert_with(|| (c.clip_id.clone(), lop.md_line));
                }
                ClipOp::TellFact { from, to, fact } => {
                    if let Some(knowers) = known_by.get(fact) {
                        if !knowers.contains(from) {
                            let k_list: Vec<&str> = knowers.iter().map(String::as_str).collect();
                            let reachable = copresence_path_exists(&copresent_adj, knowers, from);
                            let reach_note = if reachable {
                                "co-presence path exists, but no prior `@tell_fact`/`@share_notes` reached speaker"
                            } else {
                                "UNREACHABLE: no co-presence or disclosure path ever connected knowers to speaker"
                            };
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("EPISTEMIC PROVENANCE VIOLATION"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: c.clip_id.clone(),
                                source_file: c.source_file.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "`{from}` discloses `{fact}` at story_time={} without having learned it (knowers: [{}])",
                                    c.story_start,
                                    k_list.join(", ")
                                ),
                                detail: reach_note.to_string(),
                            });
                        }
                    }
                    let entry = known_by.entry(fact.clone()).or_default();
                    entry.insert(from.clone());
                    entry.extend(to.iter().cloned());
                    reveal_origin
                        .entry(fact.clone())
                        .or_insert_with(|| (c.clip_id.clone(), lop.md_line));
                }
                ClipOp::ShareNotes { from, to } => {
                    let facts_from: Vec<String> = known_by
                        .iter()
                        .filter(|(_, ks)| ks.contains(from))
                        .map(|(f, _)| f.clone())
                        .collect();
                    for f in facts_from {
                        if let Some(ks) = known_by.get_mut(&f) {
                            ks.extend(to.iter().cloned());
                        }
                    }
                }
                ClipOp::KnowRef { who, fact } => {
                    match known_by.get(fact) {
                        Some(knowers) if knowers.contains(who) => {}
                        Some(knowers) => {
                            let k_list: Vec<&str> = knowers.iter().map(String::as_str).collect();
                            let reachable = copresence_path_exists(&copresent_adj, knowers, who);
                            let origin = reveal_origin
                                .get(fact)
                                .map(|(cid, ln)| format!("revealed in `{cid}` (L{ln})"))
                                .unwrap_or_else(|| "prior reveal".into());
                            let reach_note = if reachable {
                                format!("{origin}; co-presence path exists, but no explicit `@tell_fact`/`@share_notes` reached `{who}`")
                            } else {
                                format!("{origin}; UNREACHABLE: no co-presence or disclosure path ever connected [{}] to `{who}`", k_list.join(", "))
                            };
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("EPISTEMIC PROVENANCE VIOLATION"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: c.clip_id.clone(),
                                source_file: c.source_file.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "`{who}` references `{fact}` at story_time={}, but `{fact}` is only known to [{}]",
                                    c.story_start,
                                    k_list.join(", ")
                                ),
                                detail: reach_note,
                            });
                        }
                        None => {
                            diags.push(NleDiagnostic {
                                pass: Cow::Borrowed("EPISTEMIC PROVENANCE VIOLATION"),
                                severity: Cow::Borrowed("ERROR"),
                                clip_id: c.clip_id.clone(),
                                source_file: c.source_file.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "`{who}` references `{fact}` at story_time={} before `{fact}` was revealed to anyone",
                                    c.story_start
                                ),
                                detail: format!("Tag: @{}", lop.tag),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

fn sort_diagnostics(
    diags: &mut [NleDiagnostic],
    clip_index_by_id: &HashMap<String, usize>,
    clips: &[Clip],
) {
    diags.sort_by(|a, b| {
        let da = clip_index_by_id
            .get(&a.clip_id)
            .map(|&i| clips[i].discourse_index)
            .unwrap_or(usize::MAX);
        let db = clip_index_by_id
            .get(&b.clip_id)
            .map(|&i| clips[i].discourse_index)
            .unwrap_or(usize::MAX);
        (da, a.md_line, a.pass.as_ref(), a.message.as_str()).cmp(&(
            db,
            b.md_line,
            b.pass.as_ref(),
            b.message.as_str(),
        ))
    });
}

// ---------------------------------------------------------------------------
// Zero-Dependency JSON Parser & OpenTimelineIO Round-Trip (Export + Import)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[derive(Clone, Debug)]
enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn get(&self, key: &str) -> Option<&JsonVal> {
        if let JsonVal::Obj(entries) = self {
            for (k, v) in entries {
                if k == key {
                    return Some(v);
                }
            }
        }
        None
    }

    fn as_str(&self) -> Option<&str> {
        if let JsonVal::Str(s) = self {
            Some(s.as_str())
        } else {
            None
        }
    }

    fn as_i64(&self) -> Option<i64> {
        if let JsonVal::Num(n) = self {
            Some(n.round() as i64)
        } else {
            None
        }
    }

    fn as_arr(&self) -> Option<&[JsonVal]> {
        if let JsonVal::Arr(a) = self {
            Some(a.as_slice())
        } else {
            None
        }
    }

    fn as_obj(&self) -> Option<&[(String, JsonVal)]> {
        if let JsonVal::Obj(o) = self {
            Some(o.as_slice())
        } else {
            None
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\n' | b'\r' | b'\t')
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_val(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => self.parse_str().map(JsonVal::Str),
            Some(b't') => self.expect_lit("true", JsonVal::Bool(true)),
            Some(b'f') => self.expect_lit("false", JsonVal::Bool(false)),
            Some(b'n') => self.expect_lit("null", JsonVal::Null),
            Some(c) if c == b'-' || c.is_ascii_digit() => self.parse_num(),
            other => Err(format!(
                "Unexpected JSON byte {:?} at offset {}",
                other, self.pos
            )),
        }
    }

    fn expect_lit(&mut self, lit: &str, val: JsonVal) -> Result<JsonVal, String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("Expected `{lit}` at offset {}", self.pos))
        }
    }

    fn parse_str(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("Expected `\"` at offset {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    if self.pos >= self.bytes.len() {
                        return Err("Unterminated escape in JSON string".into());
                    }
                    let esc = self.bytes[self.pos];
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            if self.pos + 4 > self.bytes.len() {
                                return Err("Truncated \\u escape".into());
                            }
                            let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                                .map_err(|e| e.to_string())?;
                            let cp = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
                            if let Some(ch) = char::from_u32(cp) {
                                out.push(ch);
                            }
                            self.pos += 4;
                        }
                        other => out.push(other as char),
                    }
                }
                _ if b < 0x80 => {
                    out.push(b as char);
                }
                _ => {
                    let start = self.pos - 1;
                    let end = (start + 4).min(self.bytes.len());
                    let ch = match std::str::from_utf8(&self.bytes[start..end]) {
                        Ok(s) => s.chars().next().unwrap(),
                        Err(err) => {
                            let valid = err.valid_up_to();
                            if valid == 0 {
                                return Err(format!("Invalid UTF-8 in JSON string at offset {start}"));
                            }
                            let s = std::str::from_utf8(&self.bytes[start..start + valid])
                                .map_err(|e| format!("Invalid UTF-8 in JSON string: {e}"))?;
                            s.chars().next().unwrap()
                        }
                    };
                    out.push(ch);
                    self.pos = start + ch.len_utf8();
                }
            }
        }
        Err("Unterminated JSON string".into())
    }

    fn parse_num(&mut self) -> Result<JsonVal, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let slice =
            std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
        let n = slice
            .parse::<f64>()
            .map_err(|e| format!("Invalid JSON number `{slice}`: {e}"))?;
        Ok(JsonVal::Num(n))
    }

    fn parse_arr(&mut self) -> Result<JsonVal, String> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_val()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(items));
                }
                other => return Err(format!("Expected `,` or `]` in array, got {:?}", other)),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JsonVal, String> {
        self.pos += 1;
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Obj(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!(
                    "Expected `:` after key `{key}` at offset {}",
                    self.pos
                ));
            }
            self.pos += 1;
            let val = self.parse_val()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(entries));
                }
                other => return Err(format!("Expected `,` or `}}` in object, got {:?}", other)),
            }
        }
    }
}

fn parse_json(src: &str) -> Result<JsonVal, String> {
    let mut p = JsonParser::new(src);
    p.parse_val()
}

pub fn json_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// Export the segmented clip graph as an OpenTimelineIO `Timeline.1` JSON file.
pub fn export_otio_json(
    report: &TimelineReport,
    title: &str,
    out_path: &Path,
) -> Result<(), String> {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"OTIO_SCHEMA\": \"Timeline.1\",\n");
    out.push_str(&format!("  \"name\": \"{}\",\n", json_esc(title)));
    out.push_str("  \"metadata\": {\n");
    out.push_str(&format!(
        "    \"novelc\": {{ \"clips\": {}, \"errors\": {}, \"warnings\": {} }}\n",
        report.clips.len(),
        report.error_count,
        report.warn_count
    ));
    out.push_str("  },\n");
    out.push_str("  \"tracks\": {\n");
    out.push_str("    \"OTIO_SCHEMA\": \"Stack.1\",\n");
    out.push_str("    \"name\": \"tracks\",\n");
    out.push_str("    \"children\": [\n");

    out.push_str("      {\n");
    out.push_str("        \"OTIO_SCHEMA\": \"Track.1\",\n");
    out.push_str("        \"name\": \"Discourse Cut (Syuzhet)\",\n");
    out.push_str("        \"kind\": \"Video\",\n");
    out.push_str("        \"children\": [\n");
    for (i, c) in report.clips.iter().enumerate() {
        let dur = (c.story_end - c.story_start).max(1);
        let comma = if i + 1 < report.clips.len() { "," } else { "" };
        out.push_str("          {\n");
        out.push_str("            \"OTIO_SCHEMA\": \"Clip.2\",\n");
        out.push_str(&format!("            \"name\": \"{}\",\n", json_esc(&c.clip_id)));
        out.push_str("            \"source_range\": {\n");
        out.push_str("              \"OTIO_SCHEMA\": \"TimeRange.1\",\n");
        out.push_str(&format!(
            "              \"start_time\": {{ \"OTIO_SCHEMA\": \"RationalTime.1\", \"value\": {}, \"rate\": 1.0 }},\n",
            c.story_start
        ));
        out.push_str(&format!(
            "              \"duration\": {{ \"OTIO_SCHEMA\": \"RationalTime.1\", \"value\": {}, \"rate\": 1.0 }}\n",
            dur
        ));
        out.push_str("            },\n");
        out.push_str(&format!(
            "            \"metadata\": {{ \"novelc\": {{ \"discourse_index\": {}, \"source_file\": \"{}\", \"location\": \"{}\", \"focalizer\": \"{}\", \"md_lines\": [{}, {}], \"op_count\": {} }} }}\n",
            c.discourse_index,
            json_esc(&c.source_file),
            json_esc(&c.location),
            json_esc(&c.focalizer.label()),
            c.md_start_line,
            c.md_end_line,
            c.ops.len()
        ));
        out.push_str(&format!("          }}{comma}\n"));
    }
    out.push_str("        ]\n");
    out.push_str("      }\n");
    out.push_str("    ]\n");
    out.push_str("  }\n");
    out.push_str("}\n");

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    fs::write(out_path, out).map_err(|e| e.to_string())
}

/// Apply an OpenTimelineIO `Timeline.1` JSON cut list onto a parsed manuscript's clips.
pub fn apply_otio_cut_list(clips: Vec<Clip>, otio_path: &Path) -> Result<Vec<Clip>, String> {
    let raw = fs::read_to_string(otio_path)
        .map_err(|e| format!("failed to read OTIO file {}: {e}", otio_path.display()))?;
    let root = parse_json(&raw)?;
    if let Some(schema) = root.get("OTIO_SCHEMA").and_then(JsonVal::as_str) {
        if !schema.starts_with("Timeline.") {
            return Err(format!(
                "Expected OTIO_SCHEMA `Timeline.*`, got `{schema}`"
            ));
        }
    }

    let tracks = root
        .get("tracks")
        .and_then(|t| t.get("children"))
        .and_then(JsonVal::as_arr)
        .ok_or_else(|| "OTIO JSON missing `tracks.children` array".to_string())?;

    let mut otio_clips: Vec<(String, Option<(i64, i64)>)> = Vec::new();
    for track in tracks {
        let Some(children) = track.get("children").and_then(JsonVal::as_arr) else {
            continue;
        };
        for item in children {
            let schema = item
                .get("OTIO_SCHEMA")
                .and_then(JsonVal::as_str)
                .unwrap_or("");
            if !schema.starts_with("Clip.") {
                continue;
            }
            let name = item
                .get("name")
                .and_then(JsonVal::as_str)
                .ok_or_else(|| "OTIO Clip.2 entry missing `name`".to_string())?;
            let range = item.get("source_range").and_then(|sr| {
                let start = sr
                    .get("start_time")
                    .and_then(|st| st.get("value"))
                    .and_then(JsonVal::as_i64)?;
                let dur = sr
                    .get("duration")
                    .and_then(|d| d.get("value"))
                    .and_then(JsonVal::as_i64)?;
                Some((start, start + dur.max(1)))
            });
            otio_clips.push((name.to_string(), range));
        }
        if !otio_clips.is_empty() {
            break;
        }
    }

    if otio_clips.is_empty() {
        return Err("OTIO file contained 0 `Clip.*` entries in `tracks.children`".into());
    }

    let by_id: HashMap<String, Clip> = clips.into_iter().map(|c| (c.clip_id.clone(), c)).collect();
    let mut out: Vec<Clip> = Vec::with_capacity(otio_clips.len());
    for (idx, (raw_name, range)) in otio_clips.into_iter().enumerate() {
        let key = slug(&raw_name);
        let mut c = by_id
            .get(&key)
            .cloned()
            .ok_or_else(|| format!("OTIO references unknown clip_id `{raw_name}`"))?;
        c.discourse_index = idx;
        if let Some((t0, t1)) = range {
            c.story_start = t0;
            c.story_end = t1;
        }
        out.push(c);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Incremental Dirty-Slice Content Hashing & Transitive Slice Re-Evaluation
// ---------------------------------------------------------------------------

struct Fnv1a64(u64);

impl Fnv1a64 {
    fn new() -> Self {
        Self(0xcbf29ce484222325)
    }

    fn write_bytes(&mut self, data: &[u8]) {
        for &b in data {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }

    fn write_str(&mut self, s: &str) {
        self.write_bytes(s.as_bytes());
        self.write_bytes(&[0xff]);
    }

    fn write_i64(&mut self, v: i64) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn finish(self) -> u64 {
        self.0
    }
}

/// Deterministic structural fingerprint of an NLE clip (ignores line-number drift
/// and non-directive prose edits).
pub fn clip_fingerprint(c: &Clip) -> u64 {
    let mut h = Fnv1a64::new();
    h.write_str(&c.clip_id);
    h.write_i64(c.discourse_index as i64);
    h.write_i64(c.story_start);
    h.write_i64(c.story_end);
    h.write_str(&c.location);
    h.write_str(&c.focalizer.label());
    for lop in &c.ops {
        if !matches!(lop.op, ClipOp::Cast(_)) {
            h.write_str(&lop.tag);
        }
    }
    h.finish()
}

/// Return the sorted deduplicated list of entity/narrative tracks touched by a single clip.
pub fn clip_touched_tracks(c: &Clip) -> Vec<String> {
    let mut tracks: Vec<String> = Vec::with_capacity(c.ops.len() + 2);
    match &c.focalizer {
        FocalizerMode::Close(w) => {
            tracks.push(format!("char:{w}"));
        }
        FocalizerMode::Epistolary { author, recipient } => {
            tracks.push(format!("char:{author}"));
            tracks.push(format!("char:{recipient}"));
        }
        _ => {}
    }
    for lop in &c.ops {
        match &lop.op {
            ClipOp::Cast(_) => {}
            ClipOp::Present(w) | ClipOp::Die { who: w } => {
                tracks.push(format!("char:{w}"));
            }
            ClipOp::Interiority { who, .. } => {
                tracks.push(format!("char:{who}"));
            }
            ClipOp::Hold { owner, item } | ClipOp::UseItem { owner, item } => {
                tracks.push(format!("char:{owner}"));
                tracks.push(format!("item:{item}"));
            }
            ClipOp::BorrowRead { reader, item } => {
                tracks.push(format!("char:{reader}"));
                tracks.push(format!("item:{item}"));
            }
            ClipOp::Transfer { item, from, to } => {
                tracks.push(format!("char:{from}"));
                tracks.push(format!("char:{to}"));
                tracks.push(format!("item:{item}"));
            }
            ClipOp::Speak { from, to } => {
                tracks.push(format!("char:{from}"));
                tracks.push(format!("char:{to}"));
            }
            ClipOp::Foreshadow { gun } | ClipOp::Dismiss { gun } => {
                tracks.push(format!("setup:{gun}"));
            }
            ClipOp::Fire { who, gun } => {
                tracks.push(format!("char:{who}"));
                tracks.push(format!("setup:{gun}"));
            }
            ClipOp::Ambiguous { key, .. }
            | ClipOp::PreserveAmbiguity { key }
            | ClipOp::ResolveAmbiguity { key, .. } => {
                tracks.push(format!("amb:{key}"));
            }
            ClipOp::FsmInit { arc, .. }
            | ClipOp::FsmStep { arc, .. }
            | ClipOp::FsmRequire { arc, .. } => {
                tracks.push(format!("fsm:{arc}"));
            }
            ClipOp::RecordEvent { log, .. } | ClipOp::ReplayOrder { log, .. } => {
                tracks.push(format!("log:{log}"));
            }
            ClipOp::AvailableAfter { item, .. } => {
                tracks.push("calendar:global".into());
                tracks.push(format!("item:{item}"));
            }
            ClipOp::ClipDate { .. } => {
                tracks.push("calendar:global".into());
            }
            ClipOp::Claim { who, prop, .. }
            | ClipOp::Upgrade { who, prop, .. }
            | ClipOp::Rely { who, prop } => {
                tracks.push(format!("char:{who}"));
                tracks.push(format!("claim:{who}.{prop}"));
            }
            ClipOp::EventMark { name, .. } => {
                tracks.push(format!("event:{name}"));
            }
            ClipOp::RequiresBefore { earlier, later } => {
                tracks.push(format!("event:{earlier}"));
                tracks.push(format!("event:{later}"));
            }
            ClipOp::Branch { group, arms } => {
                tracks.push(format!("branch:{group}"));
                for arm in arms {
                    for cid in arm {
                        tracks.push(format!("branch_member:{cid}"));
                    }
                }
            }
            ClipOp::Merge { group } => {
                tracks.push(format!("branch:{group}"));
            }
            ClipOp::LoopStart { name, .. } | ClipOp::LoopBack { name } => {
                tracks.push(format!("loop:{name}"));
            }
            ClipOp::Distance { loc_a, loc_b, .. } => {
                tracks.push(format!("dist:{loc_a}:{loc_b}"));
            }
            ClipOp::Establish { mechanism } => {
                tracks.push(format!("mech:{mechanism}"));
            }
            ClipOp::Transit { who, mechanism } | ClipOp::Revive { who, mechanism } => {
                tracks.push(format!("char:{who}"));
                if !mechanism.is_empty() {
                    tracks.push(format!("mech:{mechanism}"));
                }
            }
            ClipOp::ConcurrentSelf { who, .. } => {
                tracks.push(format!("char:{who}"));
            }
            ClipOp::Destroy { who, item } => {
                tracks.push(format!("char:{who}"));
                tracks.push(format!("item:{item}"));
            }
            ClipOp::CalendarAnchor { .. }
            | ClipOp::DateBind { .. }
            | ClipOp::DateDelta { .. } => {
                tracks.push("calendar:global".into());
            }
            ClipOp::AgeClaim { who, .. } => {
                tracks.push(format!("age:{who}"));
            }
            ClipOp::AttrSet { who, trait_name, .. }
            | ClipOp::AttrMutate { who, trait_name, .. } => {
                tracks.push(format!("attr:{who}.{trait_name}"));
            }
            ClipOp::Reveal { fact, witnesses } => {
                tracks.push(format!("prov:{fact}"));
                for w in witnesses {
                    tracks.push(format!("char:{w}"));
                }
            }
            ClipOp::TellFact { from, to, fact } => {
                tracks.push(format!("prov:{fact}"));
                tracks.push(format!("char:{from}"));
                for rec in to {
                    tracks.push(format!("char:{rec}"));
                }
            }
            ClipOp::ShareNotes { from, to } => {
                tracks.push("prov:global_share".into());
                tracks.push(format!("char:{from}"));
                for rec in to {
                    tracks.push(format!("char:{rec}"));
                }
            }
            ClipOp::KnowRef { who, fact } => {
                tracks.push(format!("prov:{fact}"));
                tracks.push(format!("char:{who}"));
            }
        }
    }
    tracks.sort_unstable();
    tracks.dedup();
    tracks
}

/// True incremental NLE slice analysis:
///   1. Loads cached clip fingerprints + prior diagnostics (`novelc-incremental-cache.v2`).
///   2. Computes exact transitive connected-component closure (`recheck_slice`) over shared
///      entity/setup/event/branch/loop tracks for all dirty clips.
///   3. Re-analyzes ONLY `recheck_slice` (0 clips if unchanged!) and merges with cached
///      diagnostics for clean components — guaranteeing identical diagnostics to full analysis.
#[allow(dead_code)]
pub fn analyze_timeline_incremental(
    clips: Vec<Clip>,
    cache_path: &Path,
) -> Result<(TimelineReport, IncrementalDiff), String> {
    analyze_timeline_incremental_with_options(clips, cache_path, AnalyzeOptions::default())
}

pub fn analyze_timeline_incremental_with_options(
    clips: Vec<Clip>,
    cache_path: &Path,
    opts: AnalyzeOptions,
) -> Result<(TimelineReport, IncrementalDiff), String> {
    let t0 = Instant::now();
    let mut prev_hashes: HashMap<String, String> = HashMap::new();
    let mut prev_diags: Vec<NleDiagnostic> = Vec::new();
    let mut cache_hit = false;

    if cache_path.exists() {
        let raw = fs::read_to_string(cache_path)
            .map_err(|e| format!("failed to read cache {}: {e}", cache_path.display()))?;
        if let Ok(parsed) = parse_json(&raw) {
            if let Some(entries) = parsed.get("clips").and_then(JsonVal::as_obj) {
                for (k, v) in entries {
                    if let Some(s) = v.as_str() {
                        prev_hashes.insert(k.clone(), s.to_string());
                    }
                }
            }
            if let Some(d_arr) = parsed.get("diagnostics").and_then(JsonVal::as_arr) {
                for d in d_arr {
                    let pass = d.get("pass").and_then(JsonVal::as_str).unwrap_or("");
                    let severity = d.get("severity").and_then(JsonVal::as_str).unwrap_or("ERROR");
                    let clip_id = d.get("clip_id").and_then(JsonVal::as_str).unwrap_or("");
                    let source_file = d.get("source_file").and_then(JsonVal::as_str).unwrap_or("");
                    let md_line = d.get("md_line").and_then(JsonVal::as_i64).unwrap_or(0) as usize;
                    let message = d.get("message").and_then(JsonVal::as_str).unwrap_or("");
                    let detail = d.get("detail").and_then(JsonVal::as_str).unwrap_or("");
                    prev_diags.push(NleDiagnostic {
                        pass: Cow::Owned(pass.to_string()),
                        severity: Cow::Owned(severity.to_string()),
                        clip_id: clip_id.to_string(),
                        source_file: source_file.to_string(),
                        md_line,
                        message: message.to_string(),
                        detail: detail.to_string(),
                    });
                }
            }
            // Only trust cached diagnostics when schema is v2
            let schema = parsed.get("schema").and_then(JsonVal::as_str).unwrap_or("");
            cache_hit = schema == "novelc-incremental-cache.v2";
        }
    }

    let mut cur_map: BTreeMap<String, String> = BTreeMap::new();
    let mut unchanged_clips: Vec<String> = Vec::new();
    let mut dirty_clips: Vec<String> = Vec::new();

    for c in &clips {
        let fp = format!("{:016x}", clip_fingerprint(c));
        cur_map.insert(c.clip_id.clone(), fp.clone());
        match prev_hashes.get(&c.clip_id) {
            Some(old) if cache_hit && old == &fp => unchanged_clips.push(c.clip_id.clone()),
            _ => dirty_clips.push(c.clip_id.clone()),
        }
    }

    let mut removed_clips: Vec<String> = prev_hashes
        .keys()
        .filter(|k| !cur_map.contains_key(*k))
        .cloned()
        .collect();
    removed_clips.sort();

    // Fast path 0: 100% cache hit (0 dirty, 0 removed) -> skip track indexing, analysis, and cache rewrite
    if cache_hit && dirty_clips.is_empty() && removed_clips.is_empty() {
        let error_count = prev_diags.iter().filter(|d| d.severity == "ERROR").count();
        let warn_count = prev_diags.iter().filter(|d| d.severity == "WARN").count();
        let report = TimelineReport {
            clips,
            diagnostics: prev_diags,
            error_count,
            warn_count,
            elapsed_us: t0.elapsed().as_micros(),
        };
        let diff = IncrementalDiff {
            cache_hit: true,
            used_slice_fast_path: true,
            unchanged_clips,
            dirty_clips,
            removed_clips,
            affected_tracks: Vec::new(),
            recheck_slice: Vec::new(),
        };
        return Ok((report, diff));
    }

    let mut clip_tracks: Vec<Vec<String>> = Vec::with_capacity(clips.len());
    let mut track_to_clips: HashMap<String, Vec<usize>> = HashMap::new();
    for (idx, c) in clips.iter().enumerate() {
        let mut trs = clip_touched_tracks(c);
        trs.push(format!("branch_member:{}", c.clip_id));
        for tr in &trs {
            track_to_clips.entry(tr.clone()).or_default().push(idx);
        }
        clip_tracks.push(trs);
    }

    // Exact transitive connected-component BFS closure over shared tracks
    let clip_idx_by_id: HashMap<String, usize> = clips
        .iter()
        .enumerate()
        .map(|(i, c)| (c.clip_id.clone(), i))
        .collect();
    let mut in_slice: Vec<bool> = vec![false; clips.len()];
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut affected_tracks_set: BTreeSet<String> = BTreeSet::new();

    for dcid in &dirty_clips {
        if let Some(&idx) = clip_idx_by_id.get(dcid) {
            if !in_slice[idx] {
                in_slice[idx] = true;
                queue.push_back(idx);
            }
        }
    }
    // Also couple loop interior clips: if a loop spans fabula indices [a..=b], couple them
    let mut has_loop_in_graph = false;
    for c in &clips {
        if c.ops
            .iter()
            .any(|l| matches!(l.op, ClipOp::LoopStart { .. } | ClipOp::LoopBack { .. }))
        {
            has_loop_in_graph = true;
            break;
        }
    }

    while let Some(u) = queue.pop_front() {
        for tr in &clip_tracks[u] {
            if !tr.starts_with("branch_member:") {
                affected_tracks_set.insert(tr.clone());
            }
            if let Some(neighbors) = track_to_clips.get(tr) {
                for &v in neighbors {
                    if !in_slice[v] {
                        in_slice[v] = true;
                        queue.push_back(v);
                    }
                }
            }
        }
    }

    let recheck_indices: Vec<usize> = (0..clips.len()).filter(|&i| in_slice[i]).collect();
    let recheck_slice: Vec<String> = recheck_indices
        .iter()
        .map(|&i| clips[i].clip_id.clone())
        .collect();

    let can_use_slice_fast_path = cache_hit
        && removed_clips.is_empty()
        && !has_loop_in_graph
        && recheck_indices.len() < clips.len();

    let report = if can_use_slice_fast_path && recheck_indices.is_empty() {
        // 0 dirty clips: O(1) cache hit!
        let mut diags = prev_diags;
        sort_diagnostics(&mut diags, &clip_idx_by_id, &clips);
        let error_count = diags.iter().filter(|d| d.severity == "ERROR").count();
        let warn_count = diags.iter().filter(|d| d.severity == "WARN").count();
        TimelineReport {
            clips,
            diagnostics: diags,
            error_count,
            warn_count,
            elapsed_us: t0.elapsed().as_micros(),
        }
    } else if can_use_slice_fast_path {
        // Re-analyze ONLY the dirty connected component subgraph (preserving global `@distance` rules)!
        let slice_set: HashSet<&str> = recheck_slice.iter().map(String::as_str).collect();
        let mut slice_clips: Vec<Clip> = recheck_indices.iter().map(|&i| clips[i].clone()).collect();
        let mut dist_ops: Vec<LocatedOp> = Vec::new();
        for c in &clips {
            if !slice_set.contains(c.clip_id.as_str()) {
                for lop in &c.ops {
                    if matches!(lop.op, ClipOp::Distance { .. }) {
                        dist_ops.push(lop.clone());
                    }
                }
            }
        }
        if !dist_ops.is_empty() {
            slice_clips.push(Clip {
                clip_id: "__global_distance_rules".into(),
                source_file: String::new(),
                discourse_index: usize::MAX,
                story_start: i64::MIN,
                story_end: i64::MIN,
                location: String::new(),
                focalizer: FocalizerMode::Unspecified,
                md_start_line: 0,
                md_end_line: 0,
                ops: dist_ops,
            });
        }
        let slice_report = analyze_timeline_with_options(slice_clips, opts);

        let mut merged_diags: Vec<NleDiagnostic> = prev_diags
            .into_iter()
            .filter(|d| !slice_set.contains(d.clip_id.as_str()))
            .collect();
        merged_diags.extend(slice_report.diagnostics);
        sort_diagnostics(&mut merged_diags, &clip_idx_by_id, &clips);

        let error_count = merged_diags.iter().filter(|d| d.severity == "ERROR").count();
        let warn_count = merged_diags.iter().filter(|d| d.severity == "WARN").count();
        TimelineReport {
            clips,
            diagnostics: merged_diags,
            error_count,
            warn_count,
            elapsed_us: t0.elapsed().as_micros(),
        }
    } else {
        let mut full = analyze_timeline_with_options(clips, opts);
        full.elapsed_us = t0.elapsed().as_micros();
        full
    };

    // Persist v2 incremental cache (fingerprints + diagnostics)
    let mut out = String::new();
    out.push_str("{\n  \"schema\": \"novelc-incremental-cache.v2\",\n  \"clips\": {\n");
    let total = cur_map.len();
    for (i, (cid, fp)) in cur_map.iter().enumerate() {
        let comma = if i + 1 < total { "," } else { "" };
        out.push_str(&format!(
            "    \"{}\": \"{}\"{comma}\n",
            json_esc(cid),
            json_esc(fp)
        ));
    }
    out.push_str("  },\n  \"diagnostics\": [\n");
    let dtotal = report.diagnostics.len();
    for (i, d) in report.diagnostics.iter().enumerate() {
        let comma = if i + 1 < dtotal { "," } else { "" };
        out.push_str(&format!(
            "    {{\"pass\": \"{}\", \"severity\": \"{}\", \"clip_id\": \"{}\", \"source_file\": \"{}\", \"md_line\": {}, \"message\": \"{}\", \"detail\": \"{}\"}}{comma}\n",
            json_esc(&d.pass),
            json_esc(&d.severity),
            json_esc(&d.clip_id),
            json_esc(&d.source_file),
            d.md_line,
            json_esc(&d.message),
            json_esc(&d.detail),
        ));
    }
    out.push_str("  ]\n}\n");

    if let Some(parent) = cache_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    fs::write(cache_path, out).map_err(|e| e.to_string())?;

    let diff = IncrementalDiff {
        cache_hit,
        used_slice_fast_path: can_use_slice_fast_path,
        unchanged_clips,
        dirty_clips,
        removed_clips,
        affected_tracks: affected_tracks_set.into_iter().collect(),
        recheck_slice,
    };
    Ok((report, diff))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_tmp_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("novelc_test_{tag}_{nanos}.json"))
    }

    #[test]
    fn cold_open_flashback_passes_fabula_def_use() {
        let md = r#"
<!-- @cast Hana, Rin -->
<!-- @clip cold_open [100..110] @ Studio -->
<!-- @focalize close: Hana -->
<!-- @use Hana: kyoto_stub -->
<!-- @rely Hana: rin_wanted_to_stay -->
<!-- @fire Hana -> recital_duet -->
<!-- @scene_break -->

<!-- @clip flashback_station [10..20] @ Kyoto Station -->
<!-- @focalize close: Hana -->
<!-- @hold Rin: kyoto_stub -->
<!-- @transfer kyoto_stub: Rin -> Hana -->
<!-- @claim Hana: rin_wanted_to_stay [unreliable] -->
<!-- @foreshadow recital_duet -->
<!-- @scene_break -->

<!-- @clip climax_rehearsal [50..60] @ Practice Room -->
<!-- @focalize close: Hana -->
<!-- @upgrade Hana: rin_wanted_to_stay [told] -->
<!-- @scene_break -->
"#;
        let clips = parse_segmented_timeline(md);
        let rep = analyze_timeline(clips);
        assert_eq!(rep.error_count, 0, "Unexpected errors: {:?}", rep.diagnostics);
        assert_eq!(rep.warn_count, 1);
    }

    #[test]
    fn detects_nle_track_collision_mortality_taint_and_liveness() {
        let md = r#"
<!-- @cast Alice, Bob -->
<!-- @clip scene_late [90..100] @ Harbor -->
<!-- @present Alice -->
<!-- @scene_break -->

<!-- @clip scene_a [10..25] @ Kyoto Station -->
<!-- @present Alice -->
<!-- @claim Alice: secret_plan [unreliable] -->
<!-- @foreshadow locker_key -->
<!-- @scene_break -->

<!-- @clip scene_b [20..30] @ Osaka Studio -->
<!-- @present Alice -->
<!-- @rely Alice: secret_plan -->
<!-- @scene_break -->

<!-- @clip scene_death [60..65] @ Bridge -->
<!-- @die Alice -->
<!-- @scene_break -->
"#;
        let clips = parse_segmented_timeline(md);
        let rep = analyze_timeline(clips);
        let passes: Vec<&str> = rep.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"NLE TRACK COLLISION / BILOCATION"), "{passes:?}");
        assert!(passes.contains(&"FABULA MORTALITY VIOLATION"), "{passes:?}");
        assert!(passes.contains(&"EPISTEMIC TAINT FLOW VIOLATION"), "{passes:?}");
        assert!(passes.contains(&"LIVENESS / UNRESOLVED SETUP"), "{passes:?}");
        assert_eq!(rep.error_count, 4);
    }

    #[test]
    fn reordering_discourse_track_keeps_fabula_invariant() {
        let md = r#"
<!-- @cast Hana, Rin -->
<!-- @clip cold_open [100..110] @ Studio -->
<!-- @use Hana: ticket -->
<!-- @fire Hana -> duet -->
<!-- @scene_break -->

<!-- @clip origin [10..20] @ Station -->
<!-- @hold Hana: ticket -->
<!-- @foreshadow duet -->
<!-- @scene_break -->
"#;
        let clips = parse_segmented_timeline(md);
        let rep1 = analyze_timeline(clips.clone());
        assert_eq!(rep1.error_count, 0);
        assert_eq!(rep1.warn_count, 1);

        let reordered =
            reorder_discourse_track(clips, &["origin".into(), "cold_open".into()]).unwrap();
        let rep2 = analyze_timeline(reordered);
        assert_eq!(rep2.error_count, 0);
        assert_eq!(rep2.warn_count, 0);
    }

    #[test]
    fn branching_cfg_clean_allows_exclusive_overlap_and_must_reach_merge() {
        let md = r#"
<!-- @cast Hana, Rin -->
<!-- @clip intro_station [10..20] @ Kyoto Station -->
<!-- @focalize close: Hana -->
<!-- @hold Hana: train_pass -->
<!-- @foreshadow reunion_bell -->
<!-- @branch harbor_choice: take_ferry | stay_in_kyoto -->
<!-- @scene_break -->

<!-- @clip take_ferry [50..60] @ Harbor -->
<!-- @present Hana -->
<!-- @hold Hana: brass_key -->
<!-- @claim Hana: harbor_is_safe [told] -->
<!-- @scene_break -->

<!-- @clip stay_in_kyoto [50..60] @ Kyoto Station -->
<!-- @present Hana -->
<!-- @hold Hana: brass_key -->
<!-- @claim Hana: harbor_is_safe [observed] -->
<!-- @scene_break -->

<!-- @clip epilogue_merge [80..90] @ Conservatory -->
<!-- @merge harbor_choice -->
<!-- @use Hana: brass_key -->
<!-- @rely Hana: harbor_is_safe -->
<!-- @fire Hana -> reunion_bell -->
<!-- @scene_break -->
"#;
        let clips = parse_segmented_timeline(md);
        let rep = analyze_timeline(clips);
        assert_eq!(rep.error_count, 0, "{:?}", rep.diagnostics);
    }

    #[test]
    fn branching_cfg_broken_catches_may_dead_missing_item_and_ungrounded_claim() {
        let md = r#"
<!-- @cast Hana, Rin -->
<!-- @clip intro_station [10..20] @ Kyoto Station -->
<!-- @branch harbor_choice: take_ferry | stay_in_kyoto -->
<!-- @scene_break -->

<!-- @clip take_ferry [50..60] @ Harbor -->
<!-- @hold Hana: brass_key -->
<!-- @claim Hana: harbor_is_safe [observed] -->
<!-- @die Rin -->
<!-- @scene_break -->

<!-- @clip stay_in_kyoto [50..60] @ Kyoto Station -->
<!-- @present Hana -->
<!-- @present Rin -->
<!-- @scene_break -->

<!-- @clip epilogue_merge [80..90] @ Conservatory -->
<!-- @merge harbor_choice -->
<!-- @use Hana: brass_key -->
<!-- @rely Hana: harbor_is_safe -->
<!-- @speak Rin -> Hana -->
<!-- @scene_break -->
"#;
        let clips = parse_segmented_timeline(md);
        let rep = analyze_timeline(clips);
        let passes: Vec<&str> = rep.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"CFG BRANCH DATAFLOW :: ITEM NOT GUARANTEED ON ALL BRANCHES"));
        assert!(passes.contains(
            &"CFG BRANCH DATAFLOW :: EPISTEMIC CLAIM NOT GROUNDED ON ALL BRANCHES"
        ));
        assert!(passes.contains(&"CFG BRANCH DATAFLOW :: MAY-BE-DEAD AFTER MERGE"));
        assert_eq!(rep.error_count, 3, "{:?}", rep.diagnostics);
    }

    #[test]
    fn timeloop_cfg_clean_carries_epistemic_memory_across_death_reset() {
        let md = r#"
<!-- @cast Subaru -->
<!-- @clip checkpoint [20..30] @ Alley -->
<!-- @loop alley_loop [carry: epistemic:Subaru] -->
<!-- @hold Subaru: pocket_knife -->
<!-- @use Subaru: pocket_knife -->
<!-- @rely Subaru: ambush_from_roof -->
<!-- @scene_break -->

<!-- @clip ambush [30..40] @ Alley -->
<!-- @claim Subaru: ambush_from_roof [observed] -->
<!-- @die Subaru -->
<!-- @loop_back alley_loop -->
<!-- @scene_break -->

<!-- @clip aftermath [50..60] @ Inn -->
<!-- @present Subaru -->
<!-- @rely Subaru: ambush_from_roof -->
<!-- @use Subaru: pocket_knife -->
<!-- @scene_break -->
"#;
        let clips = parse_segmented_timeline(md);
        let rep = analyze_timeline(clips);
        assert_eq!(rep.error_count, 0, "{:?}", rep.diagnostics);
    }

    #[test]
    fn timeloop_cfg_broken_catches_physical_reset_and_non_looper_memory_leak() {
        let md = r#"
<!-- @cast Subaru, Rem -->
<!-- @clip checkpoint [20..30] @ Alley -->
<!-- @loop alley_loop [carry: epistemic:Subaru] -->
<!-- @use Subaru: stolen_amulet -->
<!-- @rely Rem: ambush_from_roof -->
<!-- @rely Subaru: never_learned -->
<!-- @scene_break -->

<!-- @clip ambush [30..40] @ Alley -->
<!-- @hold Subaru: stolen_amulet -->
<!-- @claim Subaru: ambush_from_roof [observed] -->
<!-- @claim Rem: ambush_from_roof [observed] -->
<!-- @loop_back alley_loop -->
<!-- @scene_break -->
"#;
        let clips = parse_segmented_timeline(md);
        let rep = analyze_timeline(clips);
        let passes: Vec<&str> = rep.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"TIME-LOOP PHYSICAL RESET VIOLATION"), "{passes:?}");
        assert!(passes.contains(&"TIME-LOOP MEMORY LEAK (NON-LOOPER)"), "{passes:?}");
        assert!(passes.contains(&"EPISTEMIC TAINT FLOW VIOLATION"), "{passes:?}");
        assert_eq!(rep.error_count, 3, "{:?}", rep.diagnostics);
    }

    #[test]
    fn otio_round_trip_import_detects_edited_overlap_collision() {
        let md = r#"
<!-- @cast Hana -->
<!-- @clip clip_a [10..20] @ Kyoto Station -->
<!-- @present Hana -->
<!-- @scene_break -->

<!-- @clip clip_b [30..40] @ Harbor -->
<!-- @present Hana -->
<!-- @scene_break -->
"#;
        let clips = parse_segmented_timeline(md);
        let rep = analyze_timeline(clips.clone());
        assert_eq!(rep.error_count, 0);

        let otio_path = unique_tmp_path("otio_roundtrip");
        export_otio_json(&rep, "test.md", &otio_path).unwrap();

        let raw = fs::read_to_string(&otio_path).unwrap();
        let edited = raw.replace("\"value\": 30,", "\"value\": 15,");
        assert_ne!(raw, edited);
        fs::write(&otio_path, edited).unwrap();

        let imported = apply_otio_cut_list(clips, &otio_path).unwrap();
        let _ = fs::remove_file(&otio_path);

        assert_eq!(imported[1].story_start, 15);
        assert_eq!(imported[1].story_end, 25);
        let rep2 = analyze_timeline(imported);
        let passes: Vec<&str> = rep2.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"NLE TRACK COLLISION / BILOCATION"), "{passes:?}");
        assert_eq!(rep2.error_count, 1);
    }

    #[test]
    fn incremental_slice_matches_full_analysis_differentially() {
        let md_v1 = r#"
<!-- @cast Hana, Kenji -->
<!-- @clip clip_a [10..20] @ Kyoto Station -->
<!-- @hold Hana: brass_key -->
<!-- @scene_break -->

<!-- @clip clip_b [30..40] @ Cafe -->
<!-- @present Kenji -->
<!-- @claim Kenji: rumor [unreliable] -->
<!-- @scene_break -->

<!-- @clip clip_c [50..60] @ Conservatory -->
<!-- @use Hana: brass_key -->
<!-- @scene_break -->
"#;
        let cache_path = unique_tmp_path("inc_diff_cache");

        // Run 1: cold
        let clips1 = parse_segmented_timeline(md_v1);
        let (rep1, d1) = analyze_timeline_incremental(clips1, &cache_path).unwrap();
        assert!(!d1.cache_hit);
        assert_eq!(rep1.error_count, 0);

        // Run 2: warm unchanged -> fast path with 0 clips rechecked
        let clips2 = parse_segmented_timeline(md_v1);
        let (rep2, d2) = analyze_timeline_incremental(clips2, &cache_path).unwrap();
        assert!(d2.cache_hit);
        assert!(d2.used_slice_fast_path);
        assert_eq!(d2.recheck_slice.len(), 0);
        assert_eq!(rep2.diagnostics, rep1.diagnostics);

        // Run 3: inject a bug strictly inside Kenji's subplot (clip_b)
        let md_v2 = md_v1.replace(
            "<!-- @claim Kenji: rumor [unreliable] -->",
            "<!-- @claim Kenji: rumor [unreliable] -->\n<!-- @rely Kenji: rumor -->",
        );
        let clips3 = parse_segmented_timeline(&md_v2);
        let full_rep3 = analyze_timeline(clips3.clone());
        let (inc_rep3, d3) = analyze_timeline_incremental(clips3, &cache_path).unwrap();
        let _ = fs::remove_file(&cache_path);

        assert!(d3.used_slice_fast_path);
        assert_eq!(d3.dirty_clips, vec!["clip_b"]);
        assert_eq!(d3.recheck_slice, vec!["clip_b"]);
        assert_eq!(inc_rep3.error_count, 1);
        assert_eq!(inc_rep3.diagnostics, full_rep3.diagnostics);
    }

    #[test]
    fn multi_chapter_directory_links_cross_chapter_ownership() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("novelc_chapters_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("01_ch1.md"),
            "<!-- @clip ch1_open [10..20] @ Station -->\n<!-- @hold Hana: pass -->\n<!-- @scene_break -->\n",
        )
        .unwrap();
        fs::write(
            dir.join("02_ch2.md"),
            "<!-- @clip ch2_gate [30..40] @ Gate -->\n<!-- @use Hana: pass -->\n<!-- @scene_break -->\n",
        )
        .unwrap();

        let clips = parse_segmented_timeline_path(&dir).unwrap();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[0].source_file, "01_ch1.md");
        assert_eq!(clips[1].source_file, "02_ch2.md");
        let rep = analyze_timeline(clips);
        assert_eq!(rep.error_count, 0, "{:?}", rep.diagnostics);
    }

    #[test]
    fn spatial_distance_requires_established_transit_mechanism() {
        let md_broken = r#"
<!-- @clip shire [10..20] @ Shire -->
<!-- @distance Shire <-> Mordor: 30 -->
<!-- @present Frodo -->
<!-- @scene_break -->

<!-- @clip mordor [25..35] @ Mordor -->
<!-- @present Frodo -->
<!-- @scene_break -->
"#;
        let rep = analyze_timeline(parse_segmented_timeline(md_broken));
        let passes: Vec<&str> = rep.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"SPATIAL-TEMPORAL TRAVEL VIOLATION"), "{passes:?}");
        assert_eq!(rep.error_count, 1);

        // Unestablished transit mechanism triggers Deus Ex Machina error!
        let md_unest = md_broken.replace(
            "<!-- @present Frodo -->\n<!-- @scene_break -->\n",
            "<!-- @transit Frodo: magic_wings -->\n<!-- @present Frodo -->\n<!-- @scene_break -->\n",
        );
        let rep_unest = analyze_timeline(parse_segmented_timeline(&md_unest));
        let passes_u: Vec<&str> = rep_unest.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(
            passes_u.contains(&"UNESTABLISHED MECHANISM / DEUS EX MACHINA"),
            "{passes_u:?}"
        );

        // Establishing the mechanism earlier satisfies both distance and capability checks
        let md_ok = md_unest.replace(
            "<!-- @distance Shire <-> Mordor: 30 -->",
            "<!-- @distance Shire <-> Mordor: 30 -->\n<!-- @establish magic_wings -->",
        );
        let rep_ok = analyze_timeline(parse_segmented_timeline(&md_ok));
        assert_eq!(rep_ok.error_count, 0, "{:?}", rep_ok.diagnostics);
    }

    #[test]
    fn concurrent_self_supports_forbid_and_allow_colocate_modes() {
        let md_forbid_ok = r#"
<!-- @clip past_hut [100..110] @ Hut -->
<!-- @present Alice -->
<!-- @scene_break -->

<!-- @clip future_forest [100..110] @ Forest -->
<!-- @concurrent_self Alice: forbid_colocate -->
<!-- @present Alice -->
<!-- @scene_break -->
"#;
        assert_eq!(analyze_timeline(parse_segmented_timeline(md_forbid_ok)).error_count, 0);

        let md_forbid_collide = md_forbid_ok.replace("@ Forest", "@ Hut");
        let rep = analyze_timeline(parse_segmented_timeline(&md_forbid_collide));
        let passes: Vec<&str> = rep.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"CONCURRENT SELF-COLLISION VIOLATION"), "{passes:?}");
        assert_eq!(rep.error_count, 1);

        // allow_colocate permits past and future selves in the same room (e.g., Primer / Tenet)
        let md_allow_collide = md_forbid_collide.replace("forbid_colocate", "allow_colocate");
        assert_eq!(analyze_timeline(parse_segmented_timeline(&md_allow_collide)).error_count, 0);
    }

    #[test]
    fn revive_requires_established_mechanism_and_destroy_forbids_reuse() {
        let md_clean = r#"
<!-- @clip khazad_dum [10..20] @ Cavern -->
<!-- @establish spirit_return -->
<!-- @die Sage -->
<!-- @hold Courier: artifact -->
<!-- @scene_break -->

<!-- @clip return_clip [50..60] @ Forest -->
<!-- @revive Sage: spirit_return -->
<!-- @present Sage -->
<!-- @scene_break -->

<!-- @clip volcano [90..100] @ Crater -->
<!-- @destroy Courier: artifact -->
<!-- @scene_break -->
"#;
        assert_eq!(analyze_timeline(parse_segmented_timeline(md_clean)).error_count, 0);

        let md_unest_revive = md_clean.replace("<!-- @establish spirit_return -->\n", "");
        let rep_u = analyze_timeline(parse_segmented_timeline(&md_unest_revive));
        let passes_u: Vec<&str> = rep_u.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes_u.contains(&"UNESTABLISHED MECHANISM / DEUS EX MACHINA"), "{passes_u:?}");

        let md_reuse = format!(
            "{md_clean}\n<!-- @clip epilogue [110..120] @ City -->\n<!-- @use Courier: artifact -->\n<!-- @scene_break -->\n"
        );
        let rep = analyze_timeline(parse_segmented_timeline(&md_reuse));
        let passes: Vec<&str> = rep.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"FABULA ARTIFACT DESTRUCTION VIOLATION"), "{passes:?}");
        assert_eq!(rep.error_count, 1);
    }

    #[test]
    fn pass6_catches_dracula_mod7_calendar_and_red_headed_league_delta_and_age_and_trait_drift() {
        // Real Dracula (1897) mod-7 calendar bug: Aug 6 = Sat & Sep 22 = Thu, vs Oct 31 = Wed!
        let md_cal = r#"
<!-- @clip whitby_storm [10..20] @ Whitby -->
<!-- @calendar_anchor 08-06 = Saturday -->
<!-- @scene_break -->

<!-- @clip london_shock [20..30] @ London -->
<!-- @calendar_anchor 09-22 = Thursday -->
<!-- @scene_break -->

<!-- @clip veresti_arrival [30..40] @ Veresti -->
<!-- @calendar_anchor 10-31 = Wednesday -->
<!-- @scene_break -->
"#;
        let rep_cal = analyze_timeline(parse_segmented_timeline(md_cal));
        let passes: Vec<&str> = rep_cal.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"CALENDAR MOD-7 CONTRADICTION"), "{passes:?}");
        assert_eq!(rep_cal.error_count, 1);

        // Real Sherlock Holmes (The Red-Headed League, 1891) duration bug + age + trait drift
        let md_multi = r#"
<!-- @clip rhl_open [10..20] @ Baker Street -->
<!-- @calendar_anchor 1890-10-09 = Monday -->
<!-- @date_delta 1890-04-27 -> 1890-10-09 == 2 months -->
<!-- @age Watson @ 1888 = 36 -->
<!-- @attr Alice.eyes = green -->
<!-- @scene_break -->

<!-- @clip rhl_later [30..40] @ Baker Street -->
<!-- @age Watson @ 1890 = 42 -->
<!-- @attr Alice.eyes = brown -->
<!-- @scene_break -->
"#;
        let rep_m = analyze_timeline(parse_segmented_timeline(md_multi));
        let pm: Vec<&str> = rep_m.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(pm.contains(&"CALENDAR WEEKDAY MISMATCH"), "{pm:?}");
        assert!(pm.contains(&"CALENDAR DURATION CONTRADICTION"), "{pm:?}");
        assert!(pm.contains(&"CHARACTER AGE DRIFT VIOLATION"), "{pm:?}");
        assert!(pm.contains(&"CHARACTER ATTRIBUTE DRIFT VIOLATION"), "{pm:?}");
        assert_eq!(rep_m.error_count, 4);

        // Pre-1582 Julian date (543-03-21 = Saturday), unsigned reversed delta, and color synonyms must NOT false-positive
        let md_clean_nuance = r#"
<!-- @clip nuance [10..20] @ Abbey -->
<!-- @calendar_anchor 0543-03-21 = Saturday -->
<!-- @date_delta 1816-07-30 -> 1815-02-28 == 17 months -->
<!-- @attr Fantine.hair = blond -->
<!-- @attr Fantine.hair = golden -->
<!-- @attr Dolokhov.hair = curly -->
<!-- @attr Dolokhov.hair = fair -->
<!-- @scene_break -->
"#;
        let rep_n = analyze_timeline(parse_segmented_timeline(md_clean_nuance));
        assert_eq!(rep_n.error_count, 0, "{:?}", rep_n.diagnostics);
    }

    #[test]
    fn shared_borrow_read_allows_non_owner_read_and_catches_use_after_destroy() {
        let md_ok = r#"
<!-- @clip c1 [10..20] @ Study -->
<!-- @hold Holmes: pink_notepaper -->
<!-- @borrow_read Watson: pink_notepaper -->
<!-- @scene_break -->
"#;
        assert_eq!(analyze_timeline(parse_segmented_timeline(md_ok)).error_count, 0);

        let md_uaf = format!(
            "{md_ok}\n<!-- @clip c2 [30..40] @ Hearth -->\n<!-- @destroy Holmes: pink_notepaper -->\n<!-- @borrow_read Watson: pink_notepaper -->\n<!-- @scene_break -->\n"
        );
        let rep = analyze_timeline(parse_segmented_timeline(&md_uaf));
        let passes: Vec<&str> = rep.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"FABULA ARTIFACT DESTRUCTION VIOLATION"), "{passes:?}");
        assert_eq!(rep.error_count, 1);
    }

    #[test]
    fn strict_moves_only_allows_implicit_first_hold_and_catches_use_after_move_and_destroy() {
        let md = r#"
<!-- @clip c1 [10..20] @ Hall -->
<!-- @transfer chapel_key: VanHelsing -> Arthur -->
<!-- @scene_break -->

<!-- @clip c2 [30..40] @ Chapel -->
<!-- @use Arthur: chapel_key -->
<!-- @scene_break -->
"#;
        // Default strict mode flags missing prior `@hold` on both `@transfer` and `@use`
        assert_eq!(analyze_timeline(parse_segmented_timeline(md)).error_count, 2);
        // `strict_moves_only` accepts implicit first-mention transfer cleanly
        let opts = AnalyzeOptions { strict_moves_only: true };
        assert_eq!(
            analyze_timeline_with_options(parse_segmented_timeline(md), opts).error_count,
            0
        );

        // True use-after-move (`VanHelsing` still uses `chapel_key` after giving it to `Arthur`) IS caught!
        let md_uam = format!(
            "{md}\n<!-- @clip c3 [50..60] @ Crypt -->\n<!-- @use VanHelsing: chapel_key -->\n<!-- @scene_break -->\n"
        );
        let rep = analyze_timeline_with_options(parse_segmented_timeline(&md_uam), opts);
        let passes: Vec<&str> = rep.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"FABULA DEF-USE / OWNERSHIP VIOLATION"), "{passes:?}");
        assert_eq!(rep.error_count, 1);
    }

    #[test]
    fn pass7_provenance_tracks_reveal_tell_share_notes_and_catches_unreachable_leak() {
        let md_clean = r#"
<!-- @clip c1 [10..20] @ Castle -->
<!-- @reveal boxes_at_carfax: Jonathan -->
<!-- @scene_break -->

<!-- @clip c2 [30..40] @ Exeter -->
<!-- @tell_fact Jonathan -> Mina: boxes_at_carfax -->
<!-- @share_notes Mina -> Seward, VanHelsing -->
<!-- @scene_break -->

<!-- @clip c3 [50..60] @ Carfax -->
<!-- @know_ref VanHelsing: boxes_at_carfax -->
<!-- @scene_break -->
"#;
        assert_eq!(analyze_timeline(parse_segmented_timeline(md_clean)).error_count, 0);

        let md_leak = r#"
<!-- @clip c1 [10..20] @ Castle -->
<!-- @reveal secret_vault_code: Jonathan -->
<!-- @scene_break -->

<!-- @clip c2 [30..40] @ London -->
<!-- @know_ref Seward: secret_vault_code -->
<!-- @scene_break -->
"#;
        let rep = analyze_timeline(parse_segmented_timeline(md_leak));
        let passes: Vec<&str> = rep.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"EPISTEMIC PROVENANCE VIOLATION"), "{passes:?}");
        assert!(rep.diagnostics[0].detail.contains("UNREACHABLE"), "{:?}", rep.diagnostics);
        assert_eq!(rep.error_count, 1);
    }

    #[test]
    fn pass6_yearless_mod7_resets_across_new_year_and_ignores_unbound_alphanumeric_labels() {
        // Nov 18 (Mon, e.g. 1811) -> Aug 2 (Mon, e.g. 1813): month/day rolled backward across New Year -> clean
        let md_rollover = r#"
<!-- @clip c1 [10..20] @ Autumn -->
<!-- @calendar_anchor 11-18 = Monday -->
<!-- @scene_break -->

<!-- @clip c2 [30..40] @ SummerNextYear -->
<!-- @calendar_anchor 08-02 = Monday -->
<!-- @calendar_anchor ch003_today = Saturday -->
<!-- @scene_break -->
"#;
        assert_eq!(analyze_timeline(parse_segmented_timeline(md_rollover)).error_count, 0);

        // Within the same calendar year (Jul 11 = Sat -> Aug 31 = Sat), Mod-7 contradiction MUST still fire!
        let md_same_year = r#"
<!-- @clip c1 [10..20] @ July -->
<!-- @calendar_anchor 07-11 = Saturday -->
<!-- @scene_break -->

<!-- @clip c2 [30..40] @ August -->
<!-- @calendar_anchor 08-31 = Saturday -->
<!-- @scene_break -->
"#;
        let rep = analyze_timeline(parse_segmented_timeline(md_same_year));
        let passes: Vec<&str> = rep.diagnostics.iter().map(|d| d.pass.as_ref()).collect();
        assert!(passes.contains(&"CALENDAR MOD-7 CONTRADICTION"), "{passes:?}");
        assert_eq!(rep.error_count, 1);
    }

    #[test]
    fn pass2_and_pass6_require_fsm_causal_replay_and_chronological_anachronism() {
        // 1. `@require_fsm` catches invalid state (e.g. acting after graduation or using pockets while unclothed)
        let md_fsm_bad = r#"
<!-- @clip c1 [10..20] @ Deck -->
<!-- @fsm attire: clothed -->
<!-- @transition attire: clothed -> unclothed -->
<!-- @require_fsm attire: clothed -->
<!-- @scene_break -->
"#;
        let rep_fsm = analyze_timeline(parse_segmented_timeline(md_fsm_bad));
        assert_eq!(rep_fsm.error_count, 1);
        assert_eq!(rep_fsm.diagnostics[0].pass, "FABULA STATE MACHINE VIOLATION");

        // 2. `@replay_reverse` catches LIFO causal-order violation (e.g. James before Lily when Lily died later)
        let md_replay_bad = r#"
<!-- @clip c1 [10..20] @ Hollow -->
<!-- @die James -->
<!-- @die Lily -->
<!-- @scene_break -->
<!-- @clip c2 [30..40] @ Graveyard -->
<!-- @replay_reverse deaths: James, Lily -->
<!-- @scene_break -->
"#;
        let rep_bad = analyze_timeline(parse_segmented_timeline(md_replay_bad));
        assert_eq!(rep_bad.error_count, 1);
        assert_eq!(rep_bad.diagnostics[0].pass, "CAUSAL ORDER / REPLAY VIOLATION");

        let md_replay_ok = md_replay_bad.replace("James, Lily", "Lily, James");
        assert_eq!(analyze_timeline(parse_segmented_timeline(&md_replay_ok)).error_count, 0);

        // 3. `@available` + `@clip_date` catches chronological anachronism (e.g. PlayStation in Aug 1994)
        let md_anach = r#"
<!-- @clip c1 [10..20] @ Privet -->
<!-- @available playstation >= 1994-12-03 -->
<!-- @clip_date 1994-08-01 -->
<!-- @hold Dudley: playstation -->
<!-- @scene_break -->
"#;
        let rep_an = analyze_timeline(parse_segmented_timeline(md_anach));
        assert_eq!(rep_an.error_count, 1);
        assert_eq!(rep_an.diagnostics[0].pass, "CALENDAR ANACHRONISM VIOLATION");

        let md_anach_ok = md_anach.replace("1994-08-01", "1995-09-29");
        assert_eq!(analyze_timeline(parse_segmented_timeline(&md_anach_ok)).error_count, 0);
    }
}
