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
) -> (String, HashMap<usize, SourceLine>, Vec<CheatRecord>) {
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

    let mut in_pov_scope = false;
    let mut in_pov_thread = false;
    let mut const_idx: usize = 0;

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
                        format!("{indent}let mut {var} = story_core::Character::alive();"),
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

    if in_pov_thread {
        code.push("        });".into());
    }
    if in_pov_scope {
        code.push("    });".into());
    }
    code.push("}".into());

    (code.join("\n"), line_map, cheats)
}

fn classify_error(header: &str) -> &'static str {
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

    let (rs_code, line_map, cheats) = lower_markdown(&md_text, allow_cheats);
    if dump_rs {
        println!("{rs_code}");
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
            let category = classify_error(line).to_string();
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

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let root = find_workspace_root();

    if args.get(1).map(String::as_str) == Some("demo") {
        let demos = [
            "manuscripts/clean_draft.md",
            "manuscripts/broken_borrowck.md",
            "manuscripts/broken_pov_telepathy.md",
            "manuscripts/broken_epistemic.md",
        ];
        for rel in demos {
            let p = root.join(rel);
            let _ = check_manuscript(&root, &p, false, false, false);
            println!();
        }
        println!("Tip: Run `cargo test --workspace --doc -- --show-output` to see raw rustc plot-hole diagnostics for the 7-book Harry Potter workspace.");
        return ExitCode::SUCCESS;
    }

    if args.len() < 3 || args[1] != "check" {
        eprintln!("Usage:");
        eprintln!("  novelc check <manuscript.md> [--allow-cheats] [--dump-rs] [--summary-only]");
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
