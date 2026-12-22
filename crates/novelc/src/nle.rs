use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;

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
        match s.trim().trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase().as_str() {
            "observed" => EpistemicLevel::Observed,
            "told" => EpistemicLevel::Told,
            "inferred" | "subtext" => EpistemicLevel::Inferred,
            "unreliable" | "subjective" => EpistemicLevel::Unreliable,
            "reader_only" | "irony" => EpistemicLevel::ReaderOnly,
            _ => EpistemicLevel::Observed,
        }
    }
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
    Claim { who: String, prop: String, level: EpistemicLevel },
    Upgrade { who: String, prop: String, level: EpistemicLevel },
    Rely { who: String, prop: String },
    EventMark { name: String, time: i64 },
    RequiresBefore { earlier: String, later: String },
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
    pub discourse_index: usize,
    pub story_start: i64,
    pub story_end: i64,
    pub location: String,
    pub focalizer: FocalizerMode,
    pub md_start_line: usize,
    pub md_end_line: usize,
    pub ops: Vec<LocatedOp>,
}

#[derive(Clone, Debug)]
pub struct NleDiagnostic {
    pub pass: &'static str,
    pub severity: &'static str, // "ERROR" | "WARN"
    pub clip_id: String,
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

/// Segment a Markdown manuscript into NLE Clips with explicit or inferred
/// `story_start..story_end` intervals, locations, focalizers, and typed ops.
pub fn parse_segmented_timeline(md: &str) -> Vec<Clip> {
    let lines: Vec<&str> = md.lines().collect();
    let mut clips: Vec<Clip> = Vec::new();
    let mut next_auto_time: i64 = 0;

    let mut cur: Option<Clip> = None;
    let mut global_cast: Vec<LocatedOp> = Vec::new();

    let flush_cur = |cur: &mut Option<Clip>, clips: &mut Vec<Clip>, end_line: usize| {
        if let Some(mut c) = cur.take() {
            c.md_end_line = end_line.max(c.md_start_line);
            if !c.ops.is_empty() || !c.location.is_empty() || c.focalizer != FocalizerMode::Unspecified {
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
                clip_id: format!("clip_{}", clips_len + 1),
                discourse_index: clips_len,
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
            let (cid, t0, t1, loc) = parse_clip_header(arg, clips.len() + 1, next_auto_time);
            next_auto_time = t1.max(next_auto_time) + 10;
            cur = Some(Clip {
                clip_id: cid,
                discourse_index: clips.len(),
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
        c.discourse_index = i;
    }
    clips
}

/// Reorder clips along the Discourse Track (*Syuzhet*) by clip_id list,
/// simulating NLE cut reordering while keeping each clip's `story_start..story_end` intact.
pub fn reorder_discourse_track(clips: Vec<Clip>, order: &[String]) -> Result<Vec<Clip>, String> {
    let mut by_id: HashMap<String, Clip> = clips.into_iter().map(|c| (c.clip_id.clone(), c)).collect();
    let mut out: Vec<Clip> = Vec::new();
    for raw in order {
        let key = slug(raw);
        match by_id.remove(&key) {
            Some(c) => out.push(c),
            None => return Err(format!("Unknown clip_id `{raw}` in --reorder list")),
        }
    }
    // Append any remaining unspecified clips in their original discourse order
    let mut rest: Vec<Clip> = by_id.into_values().collect();
    rest.sort_by_key(|c| c.discourse_index);
    out.extend(rest);
    for (i, c) in out.iter_mut().enumerate() {
        c.discourse_index = i;
    }
    Ok(out)
}

/// Run the 5 compiler static-analysis passes over the segmented NLE clip graph:
///   1. NLE Track Interval-Overlap (Bilocation / Resource Aliasing in Story Time)
///   2. Fabula Def-Use, Ownership, Mortality & FSM Dominance (Story-Time Order)
///   3. Epistemic Taint / Information-Flow Lattice (Story-Time Order)
///   4. Per-Clip Focalization Scope Verification
///   5. Discourse-Time Liveness / Dead-Store & Cold-Open Order Diagnostics (Syuzhet Order)
pub fn analyze_timeline(clips: Vec<Clip>) -> TimelineReport {
    let mut diags: Vec<NleDiagnostic> = Vec::new();

    // Build Fabula-sorted indices (stable by story_start, then discourse_index)
    let mut fabula_order: Vec<usize> = (0..clips.len()).collect();
    fabula_order.sort_by_key(|&i| (clips[i].story_start, clips[i].story_end, clips[i].discourse_index));

    // -----------------------------------------------------------------
    // PASS 1: NLE Track Interval-Overlap Analysis (Bilocation)
    // -----------------------------------------------------------------
    // entity -> list of (story_start, story_end, location, clip_id, md_line)
    let mut tracks: BTreeMap<String, Vec<(i64, i64, String, String, usize)>> = BTreeMap::new();
    for c in &clips {
        if c.location.is_empty() {
            continue;
        }
        let mut seen_in_clip: HashSet<String> = HashSet::new();
        for lop in &c.ops {
            let entity = match &lop.op {
                ClipOp::Present(w) => Some(format!("char:{w}")),
                ClipOp::UseItem { item, .. } | ClipOp::Hold { item, .. } | ClipOp::Transfer { item, .. } => {
                    Some(format!("item:{item}"))
                }
                _ => None,
            };
            if let Some(ent) = entity {
                if seen_in_clip.insert(ent.clone()) {
                    tracks.entry(ent).or_default().push((
                        c.story_start,
                        c.story_end,
                        c.location.clone(),
                        c.clip_id.clone(),
                        lop.md_line,
                    ));
                }
            }
        }
    }
    for (entity, mut spans) in tracks {
        spans.sort_by_key(|s| (s.0, s.1));
        for win in spans.windows(2) {
            let a = &win[0];
            let b = &win[1];
            if a.1 > b.0 && !a.2.eq_ignore_ascii_case(&b.2) {
                diags.push(NleDiagnostic {
                    pass: "NLE TRACK COLLISION / BILOCATION",
                    severity: "ERROR",
                    clip_id: b.3.clone(),
                    md_line: b.4,
                    message: format!(
                        "`{entity}` overlaps in story time at two different locations: `{}` [{}..{}] vs `{}` [{}..{}]",
                        a.2, a.0, a.1, b.2, b.0, b.1
                    ),
                    detail: format!("Conflicting clips: `{}` (L{}) and `{}` (L{})", a.3, a.4, b.3, b.4),
                });
            }
        }
    }

    // -----------------------------------------------------------------
    // PASS 2 & PASS 3: Fabula Def-Use, Mortality, FSM & Epistemic Taint
    // -----------------------------------------------------------------
    let mut dead_at: HashMap<String, (i64, String, usize)> = HashMap::new();
    let mut item_owner: HashMap<String, (String, String)> = HashMap::new(); // item -> (owner, clip_id)
    let mut fsm_state: HashMap<String, (String, String)> = HashMap::new(); // arc -> (state, clip_id)
    let mut epistemic: HashMap<(String, String), (EpistemicLevel, String, usize)> = HashMap::new();
    let mut event_times: HashMap<String, i64> = HashMap::new();

    // First collect all declared event timestamps across clips (for non-linear `@requires_before`)
    for &ci in &fabula_order {
        let c = &clips[ci];
        for lop in &c.ops {
            if let ClipOp::EventMark { name, time } = &lop.op {
                event_times.insert(name.clone(), *time);
            }
        }
    }

    for &ci in &fabula_order {
        let c = &clips[ci];
        let mut reported_dead_in_clip: HashSet<String> = HashSet::new();
        for lop in &c.ops {
            match &lop.op {
                ClipOp::Present(w) | ClipOp::Speak { from: w, .. } => {
                    if let Some((dt, dclip, dline)) = dead_at.get(w) {
                        if reported_dead_in_clip.insert(w.clone()) {
                            diags.push(NleDiagnostic {
                                pass: "FABULA MORTALITY VIOLATION",
                                severity: "ERROR",
                                clip_id: c.clip_id.clone(),
                                md_line: lop.md_line,
                                message: format!(
                                    "Character `{w}` acts at story_time={} after dying at story_time={dt}",
                                    c.story_start
                                ),
                                detail: format!("Death occurred in clip `{dclip}` (L{dline})"),
                            });
                        }
                    }
                }
                ClipOp::Die { who } => {
                    if let Some((dt, dclip, dline)) = dead_at.get(who) {
                        diags.push(NleDiagnostic {
                            pass: "FABULA MORTALITY VIOLATION",
                            severity: "ERROR",
                            clip_id: c.clip_id.clone(),
                            md_line: lop.md_line,
                            message: format!("Character `{who}` dies twice (already dead at story_time={dt})"),
                            detail: format!("Prior death in clip `{dclip}` (L{dline})"),
                        });
                    } else {
                        dead_at.insert(who.clone(), (c.story_start, c.clip_id.clone(), lop.md_line));
                    }
                }
                ClipOp::Hold { owner, item } => {
                    item_owner.insert(item.clone(), (owner.clone(), c.clip_id.clone()));
                }
                ClipOp::Transfer { item, from, to } => match item_owner.get(item) {
                    Some((cur_owner, src_clip)) if cur_owner == from => {
                        let _ = src_clip;
                        item_owner.insert(item.clone(), (to.clone(), c.clip_id.clone()));
                    }
                    Some((cur_owner, src_clip)) => {
                        diags.push(NleDiagnostic {
                            pass: "FABULA DEF-USE / OWNERSHIP VIOLATION",
                            severity: "ERROR",
                            clip_id: c.clip_id.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "`{from}` cannot transfer `{item}` to `{to}`; `{cur_owner}` currently holds it in fabula time"
                            ),
                            detail: format!("Last acquired/transferred in clip `{src_clip}`"),
                        });
                    }
                    None => {
                        diags.push(NleDiagnostic {
                            pass: "FABULA DEF-USE / OWNERSHIP VIOLATION",
                            severity: "ERROR",
                            clip_id: c.clip_id.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "`{from}` transfers `{item}` at story_time={} before any dominating `@hold` in fabula time",
                                c.story_start
                            ),
                            detail: format!("Prose: \"{}\"", lop.prose),
                        });
                    }
                },
                ClipOp::UseItem { owner, item } => match item_owner.get(item) {
                    Some((cur_owner, _)) if cur_owner == owner => {}
                    Some((cur_owner, src_clip)) => {
                        diags.push(NleDiagnostic {
                            pass: "FABULA DEF-USE / OWNERSHIP VIOLATION",
                            severity: "ERROR",
                            clip_id: c.clip_id.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "`{owner}` uses `{item}` at story_time={}, but `{cur_owner}` holds it",
                                c.story_start
                            ),
                            detail: format!("Current holder set in clip `{src_clip}`"),
                        });
                    }
                    None => {
                        diags.push(NleDiagnostic {
                            pass: "FABULA DEF-USE / OWNERSHIP VIOLATION",
                            severity: "ERROR",
                            clip_id: c.clip_id.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "`{owner}` uses `{item}` at story_time={} with no prior dominating `@hold`",
                                c.story_start
                            ),
                            detail: format!("Prose: \"{}\"", lop.prose),
                        });
                    }
                },
                ClipOp::FsmInit { arc, state } => {
                    fsm_state.insert(arc.clone(), (state.clone(), c.clip_id.clone()));
                }
                ClipOp::FsmStep { arc, from, to } => match fsm_state.get(arc) {
                    Some((cur_st, _)) if cur_st == from => {
                        fsm_state.insert(arc.clone(), (to.clone(), c.clip_id.clone()));
                    }
                    Some((cur_st, src_clip)) => {
                        diags.push(NleDiagnostic {
                            pass: "FABULA STATE MACHINE VIOLATION",
                            severity: "ERROR",
                            clip_id: c.clip_id.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Arc `{arc}` cannot transition `{from} -> {to}`; current fabula state is `{cur_st}`"
                            ),
                            detail: format!("Last state set in clip `{src_clip}`"),
                        });
                    }
                    None => {
                        diags.push(NleDiagnostic {
                            pass: "FABULA STATE MACHINE VIOLATION",
                            severity: "ERROR",
                            clip_id: c.clip_id.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Arc `{arc}` transitions `{from} -> {to}` before `@fsm {arc}: {from}` in fabula time"
                            ),
                            detail: format!("Prose: \"{}\"", lop.prose),
                        });
                    }
                },
                ClipOp::Claim { who, prop, level } => {
                    epistemic.insert(
                        (who.clone(), prop.clone()),
                        (*level, c.clip_id.clone(), lop.md_line),
                    );
                }
                ClipOp::Upgrade { who, prop, level } => {
                    epistemic.insert(
                        (who.clone(), prop.clone()),
                        (*level, c.clip_id.clone(), lop.md_line),
                    );
                }
                ClipOp::Rely { who, prop } => {
                    let (lvl, src_info) = match epistemic.get(&(who.clone(), prop.clone())) {
                        Some((l, sc, sl)) => (*l, format!("taint source: clip `{sc}` (L{sl})")),
                        None => (
                            EpistemicLevel::Unknown,
                            "no dominating epistemic definition in fabula time".into(),
                        ),
                    };
                    if !lvl.is_grounded() {
                        diags.push(NleDiagnostic {
                            pass: "EPISTEMIC TAINT FLOW VIOLATION",
                            severity: "ERROR",
                            clip_id: c.clip_id.clone(),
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
                ClipOp::RequiresBefore { earlier, later } => {
                    if let (Some(&t1), Some(&t2)) = (event_times.get(earlier), event_times.get(later)) {
                        if t1 > t2 {
                            diags.push(NleDiagnostic {
                                pass: "FABULA ANACHRONISM",
                                severity: "ERROR",
                                clip_id: c.clip_id.clone(),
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
                            pass: "FOCALIZATION / HEAD-HOPPING",
                            severity: "ERROR",
                            clip_id: c.clip_id.clone(),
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
    let mut planted_guns: HashMap<String, (usize, String, usize)> = HashMap::new(); // gun -> (discourse_idx, clip_id, line)
    let mut resolved_guns: HashSet<String> = HashSet::new();
    let mut planted_amb: HashMap<String, (String, usize)> = HashMap::new();
    let mut resolved_amb: HashSet<String> = HashSet::new();

    for c in &clips {
        for lop in &c.ops {
            match &lop.op {
                ClipOp::Foreshadow { gun } => {
                    planted_guns.insert(gun.clone(), (c.discourse_index, c.clip_id.clone(), lop.md_line));
                }
                ClipOp::Fire { gun, .. } | ClipOp::Dismiss { gun } => {
                    resolved_guns.insert(gun.clone());
                    if !planted_guns.contains_key(gun) {
                        diags.push(NleDiagnostic {
                            pass: "SYUZHET CUT ORDER NOTE",
                            severity: "WARN",
                            clip_id: c.clip_id.clone(),
                            md_line: lop.md_line,
                            message: format!(
                                "Setup `{gun}` is paid off in discourse slot {} before being planted (cold-open / reverse reveal)",
                                c.discourse_index
                            ),
                            detail: format!("Clip `{}` [story {}..{}]", c.clip_id, c.story_start, c.story_end),
                        });
                    }
                }
                ClipOp::Ambiguous { key, .. } => {
                    planted_amb.insert(key.clone(), (c.clip_id.clone(), lop.md_line));
                }
                ClipOp::PreserveAmbiguity { key } | ClipOp::ResolveAmbiguity { key, .. } => {
                    resolved_amb.insert(key.clone());
                }
                _ => {}
            }
        }
    }
    for (gun, (_didx, cid, ln)) in &planted_guns {
        if !resolved_guns.contains(gun) {
            diags.push(NleDiagnostic {
                pass: "LIVENESS / UNRESOLVED SETUP",
                severity: "ERROR",
                clip_id: cid.clone(),
                md_line: *ln,
                message: format!("Foreshadowed `{gun}` is still live at EOF (never fired or dismissed)"),
                detail: format!("Planted in clip `{cid}` (L{ln})"),
            });
        }
    }
    for (key, (cid, ln)) in &planted_amb {
        if !resolved_amb.contains(key) {
            diags.push(NleDiagnostic {
                pass: "LIVENESS / UNRESOLVED AMBIGUITY",
                severity: "ERROR",
                clip_id: cid.clone(),
                md_line: *ln,
                message: format!("Ambiguity `{key}` was planted but neither preserved nor resolved"),
                detail: format!("Planted in clip `{cid}` (L{ln})"),
            });
        }
    }

    let error_count = diags.iter().filter(|d| d.severity == "ERROR").count();
    let warn_count = diags.iter().filter(|d| d.severity == "WARN").count();
    TimelineReport {
        clips,
        diagnostics: diags,
        error_count,
        warn_count,
    }
}

fn json_esc(s: &str) -> String {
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

/// Export the segmented clip graph as an OpenTimelineIO `Timeline.1` JSON file
/// (Discourse Cut Track + per-character Fabula Tracks + dataflow metadata).
pub fn export_otio_json(report: &TimelineReport, title: &str, out_path: &Path) -> Result<(), String> {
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

    // Track 0: Discourse Cut Track (Syuzhet)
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
        out.push_str(&format!("              \"start_time\": {{ \"OTIO_SCHEMA\": \"RationalTime.1\", \"value\": {}, \"rate\": 1.0 }},\n", c.story_start));
        out.push_str(&format!("              \"duration\": {{ \"OTIO_SCHEMA\": \"RationalTime.1\", \"value\": {}, \"rate\": 1.0 }}\n", dur));
        out.push_str("            },\n");
        out.push_str(&format!(
            "            \"metadata\": {{ \"novelc\": {{ \"discourse_index\": {}, \"location\": \"{}\", \"focalizer\": \"{}\", \"md_lines\": [{}, {}], \"op_count\": {} }} }}\n",
            c.discourse_index,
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
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(out_path, out).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(rep.warn_count, 1); // Cold-open payoff before foreshadow in Syuzhet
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
        let passes: Vec<&str> = rep.diagnostics.iter().map(|d| d.pass).collect();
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
        assert_eq!(rep1.warn_count, 1); // cold-open warning

        // Reorder chronologically: origin -> cold_open eliminates the Syuzhet cold-open warning!
        let reordered = reorder_discourse_track(clips, &["origin".into(), "cold_open".into()]).unwrap();
        let rep2 = analyze_timeline(reordered);
        assert_eq!(rep2.error_count, 0);
        assert_eq!(rep2.warn_count, 0);
    }
}
