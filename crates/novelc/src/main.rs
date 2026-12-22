mod nle;

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

#[derive(Clone, Debug)]
struct SourceLine {
    md_line: usize,
    prose: String,
    tag: String,
}

#[derive(Clone, Debug)]
struct CheatRecord {
    md_line: usize,
    reason: String,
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
    for prefix in ["the_", "a_", "an_"] {
        if let Some(rest) = out.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    out
}

fn escape_rust_str(s: &str) -> String {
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

fn next_prose_paragraph(lines: &[&str], start_idx: usize) -> (String, usize) {
    let mut buf = Vec::new();
    let mut first_line = start_idx + 1;
    let mut started = false;
    for (offset, raw) in lines.iter().enumerate().skip(start_idx + 1) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            if started {
                break;
            }
            continue;
        }
        if trimmed.starts_with("<!--") || trimmed.starts_with('#') {
            if started {
                break;
            }
            continue;
        }
        if !started {
            first_line = offset + 1;
            started = true;
        }
        buf.push(trimmed);
    }
    (buf.join(" "), first_line)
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

fn emit_line(
    code: &mut Vec<String>,
    line_map: &mut HashMap<usize, SourceLine>,
    stmt: String,
    md_line: usize,
    prose: &str,
    tag: &str,
) {
    let snippet: String = prose.chars().take(72).collect();
    let full = format!("{stmt} // [L{md_line}] {snippet}");
    code.push(full);
    let rs_line = code.len();
    line_map.insert(
        rs_line,
        SourceLine {
            md_line,
            prose: prose.to_string(),
            tag: tag.to_string(),
        },
    );
}

fn lower_markdown(
    md: &str,
    allow_cheats: bool,
) -> (String, HashMap<usize, SourceLine>, Vec<CheatRecord>, usize) {
    let lines: Vec<&str> = md.lines().collect();
    let mut code: Vec<String> = Vec::new();
    let mut line_map: HashMap<usize, SourceLine> = HashMap::new();
    let mut cheats: Vec<CheatRecord> = Vec::new();

    if allow_cheats {
        code.push("#![allow(unsafe_code)]".into());
    } else {
        code.push("#![deny(unsafe_code)]".into());
    }
    code.push("#![deny(unused_variables)]".into());
    code.push("#![deny(dead_code)]".into());
    code.push("#![allow(unused_mut)]".into());
    code.push("extern crate story_core;".into());
    code.push("fn main() {".into());
    code.push("    let mut __pov_camera = story_core::PovCamera::new();".into());
    code.push("    let _ = &mut __pov_camera;".into());

    let mut in_pov_scope = false;
    let mut in_pov_thread = false;
    let mut in_scene_pov = false;
    let mut use_universal_focalizer = false;
    let mut const_idx: usize = 0;
    let mut directive_count: usize = 0;
    let mut active_arcs: Vec<String> = Vec::new();
    let mut declared_tags: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut reader_thoughts: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut current_story_time: i64 = 0;
    let mut event_times: HashMap<String, i64> = HashMap::new();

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
        directive_count += 1;

        let prose = nearest_prose(&lines, idx);
        let indent = if in_pov_thread {
            "            "
        } else if in_pov_scope {
            "        "
        } else {
            "    "
        };

        let (cmd, arg) = match directive.split_once(char::is_whitespace) {
            Some((c, a)) => (c.trim(), a.trim()),
            None => (directive.trim(), ""),
        };

        match cmd {
            "cast" => {
                for who in arg.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    let var = slug(who);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!(
                            "{indent}#[allow(non_camel_case_types, dead_code)] struct CharTag_{var}; let mut {var} = story_core::Character::alive();"
                        ),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "secret" => {
                let sec = slug(arg);
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!("{indent}#[allow(non_camel_case_types)] struct Secret_{sec};"),
                    md_line,
                    &prose,
                    directive,
                );
            }
            "suspects" => {
                let variants: Vec<String> = arg
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .collect();
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!(
                        "{indent}#[allow(dead_code)] enum Suspect {{ {} }}",
                        variants.join(", ")
                    ),
                    md_line,
                    &prose,
                    directive,
                );
            }
            "resolve_suspects" => {
                let mut arms = Vec::new();
                for pair in arg.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if let Some((who, verdict)) = pair.split_once("=>") {
                        arms.push(format!(
                            "Suspect::{} => story_core::verdict(\"{}\")",
                            who.trim(),
                            escape_rust_str(verdict.trim())
                        ));
                    }
                }
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!(
                        "{indent}let _ = |s: Suspect| match s {{ {} }};",
                        arms.join(", ")
                    ),
                    md_line,
                    &prose,
                    directive,
                );
            }
            "foreshadow" => {
                let gun = slug(arg);
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!("{indent}let chekhov_{gun} = story_core::ChekhovGun::plant();"),
                    md_line,
                    &prose,
                    directive,
                );
            }
            "fire" => {
                if let Some((who, gun)) = arg.split_once("->") {
                    let actor = slug(who);
                    let gun_var = format!("chekhov_{}", slug(gun));
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::fire(&{actor}, {gun_var});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "dismiss" => {
                let gun_var = format!("chekhov_{}", slug(arg));
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!("{indent}core::mem::drop({gun_var});"),
                    md_line,
                    &prose,
                    directive,
                );
            }
            "hold" => {
                if let Some((owner, item)) = arg.split_once(':') {
                    let o = slug(owner);
                    let it = slug(item);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}let {it}_held_by_{o} = story_core::Item::acquire(&{o});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "transfer" => {
                if let Some((item, route)) = arg.split_once(':') {
                    if let Some((old_o, new_o)) = route.split_once("->") {
                        let it = slug(item);
                        let old = slug(old_o);
                        let new = slug(new_o);
                        emit_line(
                            &mut code,
                            &mut line_map,
                            format!(
                                "{indent}let {it}_held_by_{new} = story_core::transfer(&{new}, {it}_held_by_{old});"
                            ),
                            md_line,
                            &prose,
                            directive,
                        );
                    }
                }
            }
            "use" => {
                if let Some((owner, item)) = arg.split_once(':') {
                    let o = slug(owner);
                    let it = slug(item);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::use_item(&{o}, &{it}_held_by_{o});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "die" => {
                let who = slug(arg);
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!("{indent}story_core::die({who});"),
                    md_line,
                    &prose,
                    directive,
                );
            }
            "speak" => {
                if let Some((a, b)) = arg.split_once("->") {
                    let s = slug(a);
                    let l = slug(b);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::speak(&{s}, &{l});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "bind" => {
                if let Some((spell, route)) = arg.split_once(':') {
                    if let Some((caster, target)) = route.split_once("->") {
                        let sp = slug(spell);
                        let c = slug(caster);
                        let t = slug(target);
                        emit_line(
                            &mut code,
                            &mut line_map,
                            format!("{indent}let {sp} = story_core::cast_curse(&{c}, &{t});"),
                            md_line,
                            &prose,
                            directive,
                        );
                    }
                }
            }
            "still_held" => {
                if let Some((spell, target)) = arg.split_once("->") {
                    let sp = slug(spell);
                    let t = slug(target);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::sustain(&{sp}, &{t});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "discover" => {
                if let Some((who, sec)) = arg.split_once(':') {
                    let w = slug(who);
                    let s = slug(sec);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!(
                            "{indent}let {w}_knows_{s} = story_core::discover::<Secret_{s}>(&{w});"
                        ),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "tell" => {
                if let Some((route, sec)) = arg.split_once(':') {
                    if let Some((teller, listener)) = route.split_once("->") {
                        let t = slug(teller);
                        let l = slug(listener);
                        let s = slug(sec);
                        emit_line(
                            &mut code,
                            &mut line_map,
                            format!(
                                "{indent}let {l}_knows_{s} = story_core::tell(&{t}, &{t}_knows_{s}, &{l});"
                            ),
                            md_line,
                            &prose,
                            directive,
                        );
                    }
                }
            }
            "act_on" => {
                if let Some((who, sec)) = arg.split_once(':') {
                    let w = slug(who);
                    let s = slug(sec);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::act_on(&{w}, &{w}_knows_{s});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "enter" => {
                if let Some((binding, rest)) = arg.split_once(':') {
                    if let Some((who, place)) = rest.split_once("->") {
                        let b = slug(binding);
                        let w = slug(who);
                        let p = escape_rust_str(place.trim());
                        emit_line(
                            &mut code,
                            &mut line_map,
                            format!("{indent}let mut {b} = {w}.enter_scene(\"{p}\");"),
                            md_line,
                            &prose,
                            directive,
                        );
                    }
                }
            }
            "in_scene" => {
                if let Some((binding, beat)) = arg.split_once(':') {
                    let b = slug(binding);
                    let bt = escape_rust_str(beat.trim());
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::act_in_scene(&mut {b}, \"{bt}\");"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "scene_cast" => {
                if let Some((limit_part, cast_part)) = arg.split_once(':') {
                    let limit: usize = limit_part
                        .split_whitespace()
                        .last()
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(5);
                    let members: Vec<String> = cast_part
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(slug)
                        .collect();
                    let count = members.len();
                    const_idx += 1;
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!(
                            "{indent}const _SCENE_LIMIT_{const_idx}: () = assert!({count} <= {limit}, \"Overcrowded scene: {count} active characters exceeds max {limit}\"); let _ = _SCENE_LIMIT_{const_idx};"
                        ),
                        md_line,
                        &prose,
                        directive,
                    );
                    let refs: Vec<String> = members.iter().map(|m| format!("&{m}")).collect();
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::cast_present(&[{}]);", refs.join(", ")),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "whisper" => {
                if let Some((name, who)) = arg.split_once(':') {
                    let n = slug(name);
                    let w = slug(who);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}let {n} = story_core::LocalWhisper::overhear(&{w});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "react_whisper" => {
                if let Some((name, who)) = arg.split_once(':') {
                    let n = slug(name);
                    let w = slug(who);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}{n}.react(&{w});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "owl_channel" => {
                let ch = slug(arg);
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!("{indent}let ({ch}_tx, {ch}_rx) = story_core::owl_post();"),
                    md_line,
                    &prose,
                    directive,
                );
            }
            "owl_send" => {
                if let Some((ch, rest)) = arg.split_once(':') {
                    if let Some((who, msg)) = rest.split_once("->") {
                        let c = slug(ch);
                        let w = slug(who);
                        let m = escape_rust_str(msg.trim().trim_matches('"'));
                        emit_line(
                            &mut code,
                            &mut line_map,
                            format!("{indent}story_core::send_owl({c}_tx, &{w}, \"{m}\");"),
                            md_line,
                            &prose,
                            directive,
                        );
                    }
                }
            }
            "owl_recv" => {
                if let Some((ch, rest)) = arg.split_once(':') {
                    if let Some((who, binding)) = rest.split_once("->") {
                        let c = slug(ch);
                        let w = slug(who);
                        let b = slug(binding);
                        emit_line(
                            &mut code,
                            &mut line_map,
                            format!(
                                "{indent}let {b} = story_core::receive_owl({c}_rx, &{w}); let _ = {b}.topic;"
                            ),
                            md_line,
                            &prose,
                            directive,
                        );
                    }
                }
            }
            "pov_split" => {
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!("{indent}std::thread::scope(|__pov_scope| {{"),
                    md_line,
                    &prose,
                    directive,
                );
                in_pov_scope = true;
            }
            "pov" => {
                if in_pov_thread {
                    code.push("        });".into());
                }
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!("        __pov_scope.spawn(|| {{ // POV: {arg}"),
                    md_line,
                    &prose,
                    directive,
                );
                in_pov_thread = true;
            }
            "pov_join" => {
                if in_pov_thread {
                    code.push("        });".into());
                    in_pov_thread = false;
                }
                if in_pov_scope {
                    code.push("    });".into());
                    in_pov_scope = false;
                }
            }
            "cheat" => {
                let reason = arg.trim_matches('"').to_string();
                cheats.push(CheatRecord {
                    md_line,
                    reason: reason.clone(),
                });
                let esc = escape_rust_str(&reason);
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!(
                        "{indent}unsafe {{ story_core::cheats::deus_ex_machina(\"{esc}\"); }}"
                    ),
                    md_line,
                    &prose,
                    directive,
                );
            }
            "lipogram" => {
                let letter = arg
                    .chars()
                    .find(|c| c.is_ascii_alphabetic())
                    .unwrap_or('e')
                    .to_ascii_lowercase();
                let (para, para_line) = next_prose_paragraph(&lines, idx);
                let esc = escape_rust_str(&para);
                const_idx += 1;
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!(
                        "{indent}const _LIPO_{const_idx}: () = assert!(!story_core::contains_ascii_letter(\"{esc}\", b'{letter}'), \"Oulipo lipogram violation: forbidden letter '{letter}' appeared in paragraph\"); let _ = _LIPO_{const_idx};"
                    ),
                    para_line,
                    &para,
                    directive,
                );
            }
            "max_words" => {
                let limit: usize = arg.parse().unwrap_or(50);
                let (para, para_line) = next_prose_paragraph(&lines, idx);
                let esc = escape_rust_str(&para);
                const_idx += 1;
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!(
                        "{indent}const _WORDS_{const_idx}: () = assert!(story_core::word_count(\"{esc}\") <= {limit}, \"Pacing violation: paragraph exceeded max_words limit of {limit}\"); let _ = _WORDS_{const_idx};"
                    ),
                    para_line,
                    &para,
                    directive,
                );
            }
            "scene_pov" => {
                if in_scene_pov {
                    code.push(format!("{indent}core::mem::drop(__active_pov);"));
                }
                let who = slug(arg);
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!("{indent}let __active_pov = __pov_camera.focus::<CharTag_{who}>(&{who}); let _ = &__active_pov;"),
                    md_line,
                    &prose,
                    directive,
                );
                in_scene_pov = true;
                use_universal_focalizer = false;
            }
            "focalize" => {
                if in_scene_pov {
                    code.push(format!("{indent}core::mem::drop(__active_pov);"));
                }
                let low = arg.to_ascii_lowercase();
                if low == "omniscient" {
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}let __active_pov = story_core::universal::Focalizer::<story_core::universal::OmniscientTag>::omniscient(); let _ = &__active_pov;"),
                        md_line,
                        &prose,
                        directive,
                    );
                    in_scene_pov = true;
                    use_universal_focalizer = true;
                } else if let Some((mode, rest)) = arg.split_once(':') {
                    let m = mode.trim().to_ascii_lowercase();
                    if m == "epistolary" {
                        if let Some((auth, recip)) = rest.split_once("->") {
                            let a = slug(auth);
                            let r = slug(recip);
                            emit_line(
                                &mut code,
                                &mut line_map,
                                format!("{indent}let __active_pov = story_core::universal::Focalizer::<story_core::universal::Close<CharTag_{a}>>::epistolary(&{a}, &{r}); let _ = &__active_pov;"),
                                md_line,
                                &prose,
                                directive,
                            );
                            in_scene_pov = true;
                            use_universal_focalizer = true;
                        }
                    } else {
                        let w = slug(rest);
                        emit_line(
                            &mut code,
                            &mut line_map,
                            format!("{indent}let __active_pov = story_core::universal::Focalizer::<story_core::universal::Close<CharTag_{w}>>::close(&{w}); let _ = &__active_pov;"),
                            md_line,
                            &prose,
                            directive,
                        );
                        in_scene_pov = true;
                        use_universal_focalizer = true;
                    }
                }
            }
            "scene_break" => {
                if in_scene_pov {
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}core::mem::drop(__active_pov);"),
                        md_line,
                        &prose,
                        directive,
                    );
                    in_scene_pov = false;
                    use_universal_focalizer = false;
                }
            }
            "interiority" => {
                if let Some((who, thought)) = arg.split_once(':') {
                    let w = slug(who);
                    let th = escape_rust_str(thought.trim());
                    let call = if use_universal_focalizer {
                        format!(
                            "{indent}story_core::universal::read_interiority::<_, CharTag_{w}>(&__active_pov, &{w}, \"{th}\");"
                        )
                    } else {
                        format!(
                            "{indent}story_core::interiority::<CharTag_{w}>(&__active_pov, &{w}, \"{th}\");"
                        )
                    };
                    emit_line(&mut code, &mut line_map, call, md_line, &prose, directive);
                }
            }
            "fsm" => {
                if let Some((arc_name, init_state)) = arg.split_once(':') {
                    let a = slug(arc_name);
                    let st = slug(init_state);
                    let var = format!("fsm_{a}");
                    let decl = if declared_tags.insert(format!("FsmState_{st}")) {
                        format!("#[allow(non_camel_case_types, dead_code)] struct FsmState_{st}; ")
                    } else {
                        String::new()
                    };
                    active_arcs.push(var.clone());
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}{decl}let {var} = story_core::universal::StateMachine::<FsmState_{st}>::init();"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "transition" => {
                if let Some((arc_name, trans)) = arg.split_once(':') {
                    if let Some((from_s, to_s)) = trans.split_once("->") {
                        let a = slug(arc_name);
                        let fs = slug(from_s);
                        let ts = slug(to_s);
                        let var = format!("fsm_{a}");
                        let mut decls = String::new();
                        if declared_tags.insert(format!("FsmState_{fs}")) {
                            decls.push_str(&format!("#[allow(non_camel_case_types, dead_code)] struct FsmState_{fs}; "));
                        }
                        if declared_tags.insert(format!("FsmState_{ts}")) {
                            decls.push_str(&format!("#[allow(non_camel_case_types, dead_code)] struct FsmState_{ts}; "));
                        }
                        emit_line(
                            &mut code,
                            &mut line_map,
                            format!("{indent}{decls}let {var} = {var}.step::<FsmState_{fs}, FsmState_{ts}>();"),
                            md_line,
                            &prose,
                            directive,
                        );
                    }
                }
            }
            "claim" => {
                if let Some((who, rest)) = arg.split_once(':') {
                    let w = slug(who);
                    let (prop_raw, mod_raw) = match rest.trim().rsplit_once(char::is_whitespace) {
                        Some((p, m)) => (p.trim(), m.trim().trim_matches(|c| c == '[' || c == ']')),
                        None => (rest.trim(), "observed"),
                    };
                    let p = slug(prop_raw);
                    let modality = match mod_raw.to_ascii_lowercase().as_str() {
                        "observed" => "Observed",
                        "told" => "Told",
                        "inferred" | "subtext" => "Inferred",
                        "unreliable" | "subjective" => "Unreliable",
                        "reader_only" | "irony" => "ReaderOnly",
                        _ => "Observed",
                    };
                    let decl = if declared_tags.insert(format!("Prop_{p}")) {
                        format!("#[allow(non_camel_case_types, dead_code)] struct Prop_{p}; ")
                    } else {
                        String::new()
                    };
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!(
                            "{indent}{decl}let {w}_claim_{p} = story_core::universal::Claim::<Prop_{p}, story_core::universal::{modality}>::hold(&{w}); let _ = &{w}_claim_{p};"
                        ),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "upgrade" => {
                if let Some((who, rest)) = arg.split_once(':') {
                    let w = slug(who);
                    let (prop_raw, mod_raw) = match rest.trim().rsplit_once(char::is_whitespace) {
                        Some((p, m)) => (p.trim(), m.trim().trim_matches(|c| c == '[' || c == ']')),
                        None => (rest.trim(), "observed"),
                    };
                    let p = slug(prop_raw);
                    let modality = match mod_raw.to_ascii_lowercase().as_str() {
                        "told" => "Told",
                        _ => "Observed",
                    };
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!(
                            "{indent}let {w}_claim_{p} = {w}_claim_{p}.upgrade::<story_core::universal::{modality}>(&{w}); let _ = &{w}_claim_{p};"
                        ),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "rely" => {
                if let Some((who, prop_raw)) = arg.split_once(':') {
                    let w = slug(who);
                    let p = slug(prop_raw);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::universal::require_grounded(&{w}, &{w}_claim_{p});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "story_time" => {
                if let Ok(t) = arg.trim().parse::<i64>() {
                    current_story_time = t;
                }
            }
            "event" => {
                let (ev_name, ev_t) = if let Some((name, t_str)) = arg.split_once('@') {
                    (slug(name), t_str.trim().parse::<i64>().unwrap_or(current_story_time))
                } else {
                    (slug(arg), current_story_time)
                };
                event_times.insert(ev_name.clone(), ev_t);
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!("{indent}const _EV_TIME_{ev_name}: i64 = {ev_t}; let _ = _EV_TIME_{ev_name};"),
                    md_line,
                    &prose,
                    directive,
                );
            }
            "requires_before" => {
                if let Some((earlier, later)) = arg.split_once("->") {
                    let e1 = slug(earlier);
                    let e2 = slug(later);
                    let t1 = event_times.get(&e1).copied().unwrap_or(current_story_time);
                    let t2 = event_times.get(&e2).copied().unwrap_or(current_story_time);
                    const_idx += 1;
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!(
                            "{indent}const _FABULA_{const_idx}: () = assert!({t1} <= {t2}, \"Fabula anachronism: `{e1}` (t={t1}) must precede `{e2}` (t={t2})\"); let _ = _FABULA_{const_idx};"
                        ),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "private_thought" => {
                if let Some((who, sec)) = arg.split_once(':') {
                    let w = slug(who);
                    let s = slug(sec);
                    let decl = if declared_tags.insert(format!("Secret_{s}")) {
                        format!("#[allow(non_camel_case_types, dead_code)] struct Secret_{s}; ")
                    } else {
                        String::new()
                    };
                    reader_thoughts.insert(s.clone());
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!(
                            "{indent}{decl}let __reader_knows_{s} = story_core::private_thought::<Secret_{s}>(&{w}); let _ = &__reader_knows_{s};"
                        ),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "dramatic_irony" => {
                if let Some((who, sec)) = arg.split_once(':') {
                    let w = slug(who);
                    let s = slug(sec);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::dramatic_irony(&{w}, &__reader_knows_{s});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "confess" => {
                if let Some((route, sec)) = arg.split_once(':') {
                    if let Some((speaker, listener)) = route.split_once("->") {
                        let sp = slug(speaker);
                        let li = slug(listener);
                        let s = slug(sec);
                        let stmt = if reader_thoughts.contains(&s) {
                            format!(
                                "{indent}let {li}_knows_{s} = story_core::confess(&{sp}, &__reader_knows_{s}, &{li}); let _ = &{li}_knows_{s};"
                            )
                        } else {
                            let decl = if declared_tags.insert(format!("Secret_{s}")) {
                                format!("#[allow(non_camel_case_types, dead_code)] struct Secret_{s}; ")
                            } else {
                                String::new()
                            };
                            format!(
                                "{indent}{decl}let {li}_knows_{s} = story_core::tell(&{sp}, &story_core::discover::<Secret_{s}>(&{sp}), &{li}); let _ = &{li}_knows_{s};"
                            )
                        };
                        emit_line(
                            &mut code,
                            &mut line_map,
                            stmt,
                            md_line,
                            &prose,
                            directive,
                        );
                    }
                }
            }
            "imply" => {
                if let Some((route, meaning)) = arg.split_once(':') {
                    if let Some((speaker, listener)) = route.split_once("->") {
                        if let Some((surface, implied)) = meaning.split_once("=>") {
                            let sp = slug(speaker);
                            let li = slug(listener);
                            let sf = slug(surface);
                            let im = slug(implied);
                            let mut decls = String::new();
                            if declared_tags.insert(format!("Surface_{sf}")) {
                                decls.push_str(&format!("#[allow(non_camel_case_types, dead_code)] struct Surface_{sf}; "));
                            }
                            if declared_tags.insert(format!("Implied_{im}")) {
                                decls.push_str(&format!("#[allow(non_camel_case_types, dead_code)] struct Implied_{im}; "));
                            }
                            emit_line(
                                &mut code,
                                &mut line_map,
                                format!(
                                    "{indent}{decls}let subtext_{im} = story_core::imply::<Surface_{sf}, Implied_{im}>(&{sp}, &{li}); let _ = &subtext_{im};"
                                ),
                                md_line,
                                &prose,
                                directive,
                            );
                        }
                    }
                }
            }
            "read_subtext" => {
                if let Some((who, implied)) = arg.split_once(':') {
                    let w = slug(who);
                    let im = slug(implied);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!(
                            "{indent}let {w}_signal_{im} = story_core::read_subtext(&{w}, &subtext_{im}); let _ = &{w}_signal_{im};"
                        ),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "clarify" => {
                if let Some((route, implied)) = arg.split_once(':') {
                    if let Some((speaker, listener)) = route.split_once("->") {
                        let sp = slug(speaker);
                        let li = slug(listener);
                        let im = slug(implied);
                        emit_line(
                            &mut code,
                            &mut line_map,
                            format!(
                                "{indent}let {li}_signal_{im} = story_core::clarify(&{sp}, &{li}, subtext_{im});"
                            ),
                            md_line,
                            &prose,
                            directive,
                        );
                    }
                }
            }
            "act_explicit" => {
                if let Some((who, implied)) = arg.split_once(':') {
                    let w = slug(who);
                    let im = slug(implied);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::act_explicit(&{w}, &{w}_signal_{im});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "unreliable" => {
                if let Some((who, claim)) = arg.split_once(':') {
                    let w = slug(who);
                    let cl = slug(claim);
                    let decl = if declared_tags.insert(format!("Claim_{cl}")) {
                        format!("#[allow(non_camel_case_types, dead_code)] struct Claim_{cl}; ")
                    } else {
                        String::new()
                    };
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!(
                            "{indent}{decl}let claim_{cl} = story_core::unreliable_claim::<Claim_{cl}>(&{w}); let _ = &claim_{cl};"
                        ),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "corroborate" => {
                if let Some((witness, claim)) = arg.split_once(':') {
                    let w = slug(witness);
                    let cl = slug(claim);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!(
                            "{indent}let claim_{cl} = story_core::corroborate(&{w}, claim_{cl});"
                        ),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "rely_canon" => {
                if let Some((who, claim)) = arg.split_once(':') {
                    let w = slug(who);
                    let cl = slug(claim);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::rely_canon(&{w}, &claim_{cl});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "ambiguous" => {
                if let Some((key, opts)) = arg.split_once(':') {
                    if let Some((opt_a, opt_b)) = opts.split_once('|') {
                        let k = slug(key);
                        let a = slug(opt_a);
                        let b = slug(opt_b);
                        emit_line(
                            &mut code,
                            &mut line_map,
                            format!(
                                "{indent}#[allow(non_camel_case_types, dead_code)] struct AmbA_{k}_{a}; #[allow(non_camel_case_types, dead_code)] struct AmbB_{k}_{b}; let amb_{k} = story_core::plant_ambiguity::<AmbA_{k}_{a}, AmbB_{k}_{b}>();"
                            ),
                            md_line,
                            &prose,
                            directive,
                        );
                    }
                }
            }
            "preserve_ambiguity" => {
                let k = slug(arg);
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!("{indent}story_core::preserve_ambiguity(amb_{k});"),
                    md_line,
                    &prose,
                    directive,
                );
            }
            "resolve_ambiguity" => {
                if let Some((key, chosen)) = arg.split_once("=>") {
                    let k = slug(key);
                    let c = escape_rust_str(chosen.trim());
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}story_core::resolve_ambiguity(amb_{k}, \"{c}\");"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "arc_start" => {
                if let Some((pair, stage)) = arg.split_once(':') {
                    if let Some((a_raw, b_raw)) = pair.split_once('&') {
                        let a = slug(a_raw);
                        let b = slug(b_raw);
                        let st = stage.trim();
                        let var = format!("arc_{a}_{b}");
                        active_arcs.push(var.clone());
                        emit_line(
                            &mut code,
                            &mut line_map,
                            format!(
                                "{indent}let {var} = story_core::romance::SlowBurn::<story_core::romance::{st}>::start(&{a}, &{b});"
                            ),
                            md_line,
                            &prose,
                            directive,
                        );
                    }
                }
            }
            "arc_step" => {
                if let Some((pair, trans)) = arg.split_once(':') {
                    if let Some((a_raw, b_raw)) = pair.split_once('&') {
                        if let Some((from_s, to_s)) = trans.split_once("->") {
                            let a = slug(a_raw);
                            let b = slug(b_raw);
                            let var = format!("arc_{a}_{b}");
                            let fs = from_s.trim();
                            let ts = to_s.trim();
                            emit_line(
                                &mut code,
                                &mut line_map,
                                format!(
                                    "{indent}let {var} = {var}.step::<story_core::romance::{fs}, story_core::romance::{ts}>();"
                                ),
                                md_line,
                                &prose,
                                directive,
                            );
                        }
                    }
                }
            }
            "present" => {
                for who in arg.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    let w = slug(who);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}let _ = &{w};"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "destroy" => {
                if let Some((who, item)) = arg.split_once(':') {
                    let w = slug(who);
                    let it = slug(item);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}core::mem::drop({it}_held_by_{w});"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "borrow_read" => {
                if let Some((reader, _item)) = arg.split_once(':') {
                    let r = slug(reader);
                    emit_line(
                        &mut code,
                        &mut line_map,
                        format!("{indent}let _ = &{r};"),
                        md_line,
                        &prose,
                        directive,
                    );
                }
            }
            "clip" | "location" | "distance" | "establish" | "transit" | "concurrent_self"
            | "revive" | "branch" | "merge" | "loop" | "loop_back" | "calendar_anchor"
            | "date_bind" | "date_delta" | "age" | "attr" | "mutate_attr" | "reveal"
            | "tell_fact" | "share_notes" | "know_ref" | "require_fsm" | "record"
            | "replay_reverse" | "replay_forward" | "available" | "clip_date" => {
                // Analyzed by `novelc timeline` (NLE/CFG/Pass-6/Pass-7 solver); no-op in linear `novelc check`
            }
            _ => {
                emit_line(
                    &mut code,
                    &mut line_map,
                    format!("{indent}compile_error!(\"Unknown editorial tag @{cmd}\");"),
                    md_line,
                    &prose,
                    directive,
                );
            }
        }
    }

    if in_scene_pov {
        code.push("    core::mem::drop(__active_pov);".into());
    }
    if in_pov_thread {
        code.push("        });".into());
    }
    if in_pov_scope {
        code.push("    });".into());
    }
    for var in active_arcs {
        code.push(format!("    {var}.finish();"));
    }
    code.push("}".into());

    (code.join("\n"), line_map, cheats, directive_count)
}

fn classify_error(header: &str, tag: Option<&str>) -> &'static str {
    if let Some(t) = tag {
        if t.starts_with("interiority") && (header.contains("E0308") || header.contains("E0277")) {
            return "HEAD-HOPPING / FOCALIZATION VIOLATION (wrong scene POV holder)";
        }
        if t.starts_with("rely_canon") && header.contains("E0308") {
            return "UNRELIABLE NARRATOR QUARANTINE (uncorroborated claim treated as canon)";
        }
        if t.starts_with("rely ") && header.contains("E0277") {
            return "UNGROUNDED EPISTEMIC RELIANCE (Inferred / Unreliable / ReaderOnly treated as grounded)";
        }
        if t.starts_with("act_explicit") && header.contains("E0308") {
            return "SUBTEXT vs EXPLICIT CONFLATION (inferred cue treated as spoken promise)";
        }
        if (t.starts_with("arc_step") || t.starts_with("transition"))
            && (header.contains("E0277") || header.contains("E0308"))
        {
            return "STATE MACHINE TRANSITION ERROR (skipped or invalid arc stage)";
        }
        if t.starts_with("requires_before") && header.contains("E0080") {
            return "FABULA ANACHRONISM (story-time causality violation)";
        }
    }
    if header.contains("E0499") {
        "TIMELINE / BILOCATION (mutable aliasing)"
    } else if header.contains("E0505") || header.contains("E0597") {
        "LIFETIME / MAGIC RULE (outlived source)"
    } else if header.contains("E0382") {
        "CONTINUITY / OWNERSHIP (use after move or death)"
    } else if header.contains("E0425") || header.contains("E0308") {
        "EPISTEMIC LEAK (acting on unknown secret)"
    } else if header.contains("E0277") {
        "MULTI-POV TELEPATHY (!Send/!Sync thread leak)"
    } else if header.contains("E0004") {
        "UNRESOLVED MYSTERY (non-exhaustive match)"
    } else if header.contains("E0080") {
        "PROSE / PACING CONSTRAINT (const assert)"
    } else if header.contains("unused variable") {
        "CHEKHOV'S GUN / DANGLING THREAD"
    } else if header.contains("unsafe") {
        "DEUS EX MACHINA / NARRATIVE CHEAT"
    } else {
        "EDITORIAL DIAGNOSTIC"
    }
}

fn find_workspace_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(&manifest)
        .to_path_buf()
}

fn check_manuscript(
    root: &Path,
    md_path: &Path,
    allow_cheats: bool,
    dump_rs: bool,
    show_raw_trace: bool,
) -> bool {
    let md_text = match fs::read_to_string(md_path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("novelc: failed to read {}: {e}", md_path.display());
            return false;
        }
    };

    let (rs_code, line_map, cheats, directive_count) = lower_markdown(&md_text, allow_cheats);
    if dump_rs {
        println!("{rs_code}");
    }
    if directive_count == 0 {
        let md_name = md_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("manuscript.md");
        println!("================================================================");
        println!("  NOVELC EDITORIAL PREFILTER :: {md_name}");
        println!("================================================================");
        println!("NOTICE: 0 `@` editorial directives found in {md_name}.");
        println!("Raw prose is not checked until annotated with `<!-- @... -->` tags.");
        println!("Tip: Run `python3 adapters/extract_prose.py {}` to auto-extract directives locally.", md_path.display());
        return true;
    }

    let gen_dir = root.join("target").join("novelc-gen");
    if let Err(e) = fs::create_dir_all(&gen_dir) {
        eprintln!("novelc: failed to create {}: {e}", gen_dir.display());
        return false;
    }

    let build_status = Command::new("cargo")
        .args(["build", "-p", "story-core", "-q"])
        .current_dir(root)
        .status();
    if !matches!(build_status, Ok(s) if s.success()) {
        eprintln!("novelc: failed to build story-core");
        return false;
    }

    let rlib = root.join("target").join("debug").join("libstory_core.rlib");
    let gen_rs = gen_dir.join("manuscript_lowered.rs");
    let gen_rmeta = gen_dir.join("manuscript_lowered.rmeta");
    if let Err(e) = fs::write(&gen_rs, &rs_code) {
        eprintln!("novelc: failed to write generated rust: {e}");
        return false;
    }

    let output = match Command::new("rustc")
        .arg("--edition=2021")
        .arg("--crate-type=bin")
        .arg("--emit=metadata")
        .arg("--color=never")
        .arg("--extern")
        .arg(format!("story_core={}", rlib.display()))
        .arg("-o")
        .arg(&gen_rmeta)
        .arg(&gen_rs)
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            eprintln!("novelc: failed to invoke rustc: {e}");
            return false;
        }
    };

    let stderr = String::from_utf8_lossy(&output.stderr);
    let md_name = md_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("manuscript.md");

    println!("================================================================");
    println!("  NOVELC EDITORIAL PREFILTER :: {md_name}");
    println!(
        "  Mode: {}",
        if allow_cheats {
            "PERMISSIVE (cheats audited)"
        } else {
            "STRICT REALISM (#![deny(unsafe_code)])"
        }
    );
    println!("================================================================");

    if output.status.success() {
        println!("PASS: 0 compiler-detected continuity, epistemic, or constraint errors.");
        if !cheats.is_empty() {
            println!("\n--- NARRATIVE CHEAT AUDIT (unsafe blocks allowed) ---");
            for c in &cheats {
                println!("  * {md_name}:L{} :: \"{}\"", c.md_line, c.reason);
            }
        }
        println!("Status: READY FOR HUMAN EDITOR.");
        return true;
    }

    let mut findings: Vec<(String, Option<SourceLine>, String)> = Vec::new();
    let stderr_lines: Vec<&str> = stderr.lines().collect();
    for i in 0..stderr_lines.len() {
        let line = stderr_lines[i];
        if line.starts_with("error") && !line.starts_with("error: aborting due to") {
            let mut mapped: Option<SourceLine> = None;
            if let Some(loc_line) = stderr_lines.get(i + 1) {
                if let Some(pos) = loc_line.find("manuscript_lowered.rs:") {
                    let after = &loc_line[pos + "manuscript_lowered.rs:".len()..];
                    if let Some(num_str) = after.split(':').next() {
                        if let Ok(rs_ln) = num_str.parse::<usize>() {
                            mapped = line_map.get(&rs_ln).cloned();
                        }
                    }
                }
            }
            let category = classify_error(line, mapped.as_ref().map(|s| s.tag.as_str())).to_string();
            findings.push((category, mapped, line.to_string()));
        }
    }

    println!("REJECTED BEFORE HUMAN EDITOR ({} issue(s) found):\n", findings.len());
    for (idx, (cat, mapped, header)) in findings.iter().enumerate() {
        if let Some(src) = mapped {
            println!("{}. [{}] {}:L{}", idx + 1, cat, md_name, src.md_line);
            println!("   Prose: \"{}\"", src.prose);
            println!("   Tag:   @{}", src.tag);
            println!("   Rustc: {}", header);
        } else {
            println!("{}. [{}]", idx + 1, cat);
            println!("   Rustc: {}", header);
        }
    }

    if show_raw_trace {
        println!("\n--- RAW RUSTC DIAGNOSTIC TRACE ---\n");
        let gen_rs_str = gen_rs.display().to_string();
        let cleaned = stderr.replace(&gen_rs_str, "manuscript_lowered.rs");
        print!("{cleaned}");
    }

    false
}

fn print_timeline_json(
    target_name: &str,
    report: &nle::TimelineReport,
    inc_diff: Option<&nle::IncrementalDiff>,
) {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str(&format!("  \"target\": \"{}\",\n", nle::json_esc(target_name)));
    out.push_str(&format!("  \"clips\": {},\n", report.clips.len()));
    out.push_str(&format!("  \"errors\": {},\n", report.error_count));
    out.push_str(&format!("  \"warnings\": {},\n", report.warn_count));
    out.push_str(&format!("  \"elapsed_us\": {},\n", report.elapsed_us));
    if let Some(d) = inc_diff {
        out.push_str(&format!(
            "  \"incremental\": {{\"cache_hit\": {}, \"used_slice_fast_path\": {}, \"unchanged\": {}, \"dirty\": {}, \"removed\": {}, \"recheck_slice\": {}, \"affected_tracks\": {}}},\n",
            d.cache_hit,
            d.used_slice_fast_path,
            d.unchanged_clips.len(),
            d.dirty_clips.len(),
            d.removed_clips.len(),
            d.recheck_slice.len(),
            d.affected_tracks.len()
        ));
    } else {
        out.push_str("  \"incremental\": null,\n");
    }
    out.push_str("  \"diagnostics\": [\n");
    for (i, d) in report.diagnostics.iter().enumerate() {
        let comma = if i + 1 < report.diagnostics.len() { "," } else { "" };
        out.push_str(&format!(
            "    {{\"severity\": \"{}\", \"pass\": \"{}\", \"clip_id\": \"{}\", \"source_file\": \"{}\", \"md_line\": {}, \"message\": \"{}\", \"detail\": \"{}\"}}{comma}\n",
            nle::json_esc(&d.severity),
            nle::json_esc(&d.pass),
            nle::json_esc(&d.clip_id),
            nle::json_esc(&d.source_file),
            d.md_line,
            nle::json_esc(&d.message),
            nle::json_esc(&d.detail),
        ));
    }
    out.push_str("  ]\n}\n");
    print!("{out}");
}

fn run_timeline_cmd(args: &[String]) -> ExitCode {
    if args.len() < 3 {
        eprintln!("Usage: novelc timeline <manuscript.md|chapters_dir/> [--reorder clip1,clip2,...] [--from-otio in.otio.json] [--export-otio out.otio.json] [--incremental-cache cache.json] [--strict-moves-only] [--json]");
        return ExitCode::from(2);
    }
    let md_path = PathBuf::from(&args[2]);
    let as_json = args.iter().any(|a| a == "--json");
    let opts = nle::AnalyzeOptions {
        strict_moves_only: args.iter().any(|a| a == "--strict-moves-only"),
    };
    let mut clips = match nle::parse_segmented_timeline_path(&md_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("novelc timeline: {e}");
            return ExitCode::from(1);
        }
    };
    if let Some(pos) = args.iter().position(|a| a == "--from-otio") {
        let Some(otio_in) = args.get(pos + 1) else {
            eprintln!("novelc timeline: --from-otio requires a file path");
            return ExitCode::from(2);
        };
        let in_p = PathBuf::from(otio_in);
        match nle::apply_otio_cut_list(clips, &in_p) {
            Ok(imported) => clips = imported,
            Err(e) => {
                eprintln!("novelc timeline: OTIO import failed: {e}");
                return ExitCode::from(2);
            }
        }
    }
    if let Some(pos) = args.iter().position(|a| a == "--reorder") {
        if let Some(order_str) = args.get(pos + 1) {
            let order: Vec<String> = order_str
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .collect();
            match nle::reorder_discourse_track(clips, &order) {
                Ok(reordered) => clips = reordered,
                Err(e) => {
                    eprintln!("novelc timeline: {e}");
                    return ExitCode::from(2);
                }
            }
        }
    }

    let (report, inc_diff) = if let Some(pos) = args.iter().position(|a| a == "--incremental-cache") {
        let Some(cache_str) = args.get(pos + 1) else {
            eprintln!("novelc timeline: --incremental-cache requires a file path");
            return ExitCode::from(2);
        };
        let cache_p = PathBuf::from(cache_str);
        match nle::analyze_timeline_incremental_with_options(clips, &cache_p, opts) {
            Ok((rep, diff)) => (rep, Some(diff)),
            Err(e) => {
                eprintln!("novelc timeline: incremental cache error: {e}");
                return ExitCode::from(1);
            }
        }
    } else {
        (nle::analyze_timeline_with_options(clips, opts), None)
    };

    let md_name = md_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("manuscript.md");

    if let Some(pos) = args.iter().position(|a| a == "--export-otio") {
        if let Some(otio_out) = args.get(pos + 1) {
            let out_p = PathBuf::from(otio_out);
            if let Err(e) = nle::export_otio_json(&report, md_name, &out_p) {
                eprintln!("novelc timeline: OTIO export failed: {e}");
                return ExitCode::from(1);
            }
            if !as_json {
                println!("Exported OpenTimelineIO clip graph: {}", out_p.display());
            }
        }
    }

    if as_json {
        print_timeline_json(md_name, &report, inc_diff.as_ref());
        return if report.error_count == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }

    println!("================================================================");
    println!("  NOVELC NLE SEGMENTED DATAFLOW ANALYZER :: {md_name}");
    println!(
        "  Clips: {} | Errors: {} | Syuzhet Notes: {} | Analysis: {} us",
        report.clips.len(),
        report.error_count,
        report.warn_count,
        report.elapsed_us
    );
    println!("================================================================");
    println!("Discourse Track (Syuzhet -> Fabula intervals):");
    for c in &report.clips {
        let loc = if c.location.is_empty() { "-" } else { c.location.as_str() };
        println!(
            "  [{:02}] {:20} | story=[{}..{}] | loc={:<18} | ops={}",
            c.discourse_index,
            c.clip_id,
            c.story_start,
            c.story_end,
            loc,
            c.ops.len()
        );
    }

    if let Some(diff) = &inc_diff {
        println!(
            "\nIncremental Dirty-Slice Cache ({}, fast_path={}): unchanged={} | dirty={} | removed={} | recheck_slice={}",
            if diff.cache_hit { "warm" } else { "cold" },
            diff.used_slice_fast_path,
            diff.unchanged_clips.len(),
            diff.dirty_clips.len(),
            diff.removed_clips.len(),
            diff.recheck_slice.len()
        );
        if !diff.dirty_clips.is_empty() {
            println!("  Dirty clips:     {}", diff.dirty_clips.join(", "));
        }
        if !diff.affected_tracks.is_empty() {
            println!("  Affected tracks: {}", diff.affected_tracks.join(", "));
        }
        if !diff.recheck_slice.is_empty() {
            println!("  Recheck slice:   {}", diff.recheck_slice.join(", "));
        }
    }

    if report.diagnostics.is_empty() {
        println!("\nPASS: 0 NLE track collisions, fabula def-use errors, epistemic taint leaks, or unresolved setups.");
        return ExitCode::SUCCESS;
    }

    println!();
    for (idx, d) in report.diagnostics.iter().enumerate() {
        let src = if d.source_file.is_empty() {
            md_name
        } else {
            d.source_file.as_str()
        };
        println!(
            "{}. [{} :: {}] {} ({}:L{})",
            idx + 1,
            d.severity,
            d.pass,
            d.clip_id,
            src,
            d.md_line
        );
        println!("   {}", d.message);
        println!("   {}", d.detail);
    }

    if report.error_count == 0 {
        println!("\nPASS (with {} syuzhet note(s)).", report.warn_count);
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let root = find_workspace_root();

    if args.get(1).map(String::as_str) == Some("demo") {
        let demos = [
            "manuscripts/clean_draft.md",
            "manuscripts/carmilla_ch5_pg10007.md",
            "manuscripts/slowburn_yuri_clean.md",
            "manuscripts/slowburn_yuri_broken.md",
            "manuscripts/broken_borrowck.md",
            "manuscripts/broken_pov_telepathy.md",
            "manuscripts/broken_epistemic.md",
        ];
        for rel in demos {
            let p = root.join(rel);
            let _ = check_manuscript(&root, &p, false, false, false);
            println!();
        }
        println!("Tip: Run `cargo run -p novelc -- timeline manuscripts/nonlinear_cold_open.md` for non-linear NLE clip dataflow analysis.");
        return ExitCode::SUCCESS;
    }

    if args.get(1).map(String::as_str) == Some("timeline") {
        return run_timeline_cmd(&args);
    }

    if args.len() < 3 || args[1] != "check" {
        eprintln!("Usage:");
        eprintln!("  novelc check <manuscript.md> [--allow-cheats] [--dump-rs] [--summary-only]");
        eprintln!("  novelc timeline <manuscript.md> [--reorder clip1,clip2,...] [--from-otio in.otio.json] [--export-otio out.otio.json] [--incremental-cache cache.json]");
        eprintln!("  novelc demo");
        return ExitCode::from(2);
    }

    let md_path = PathBuf::from(&args[2]);
    let allow_cheats = args.iter().any(|a| a == "--allow-cheats");
    let dump_rs = args.iter().any(|a| a == "--dump-rs");
    let summary_only = args.iter().any(|a| a == "--summary-only");

    if check_manuscript(&root, &md_path, allow_cheats, dump_rs, !summary_only) {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
