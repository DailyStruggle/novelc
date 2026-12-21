extern crate proc_macro;

use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

/// Compiles controlled-English narrative sentences into ownership-, lifetime-,
/// epistemic-, and exhaustiveness-checked Rust code, preserving source Spans
/// so `rustc` underlines the exact English words where plot holes occur.
#[proc_macro]
pub fn chapter(input: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = input.into_iter().collect();
    let mut sentences: Vec<Vec<TokenTree>> = Vec::new();
    let mut current: Vec<TokenTree> = Vec::new();

    for tt in tokens {
        if matches!(&tt, TokenTree::Punct(p) if p.as_char() == '.') {
            if !current.is_empty() {
                sentences.push(std::mem::take(&mut current));
            }
        } else {
            current.push(tt);
        }
    }
    if !current.is_empty() {
        sentences.push(current);
    }

    let mut out: Vec<TokenTree> = Vec::new();
    for sentence in sentences {
        compile_sentence(&sentence, &mut out);
    }
    out.into_iter().collect()
}

fn lower_word(tt: &TokenTree) -> Option<String> {
    match tt {
        TokenTree::Ident(id) => Some(id.to_string().to_lowercase()),
        _ => None,
    }
}

fn find_word(tokens: &[TokenTree], word: &str) -> Option<usize> {
    tokens
        .iter()
        .position(|t| lower_word(t).as_deref() == Some(word))
}

fn slug(tokens: &[TokenTree]) -> (String, Span) {
    let mut parts = Vec::new();
    let mut span = Span::call_site();
    let mut first = true;
    for t in tokens {
        if let TokenTree::Ident(id) = t {
            let s = id.to_string().to_lowercase();
            if s == "the" || s == "a" || s == "an" {
                continue;
            }
            if first {
                span = id.span();
                first = false;
            }
            parts.push(s);
        }
    }
    (parts.join("_"), span)
}

fn id(name: &str, span: Span) -> TokenTree {
    TokenTree::Ident(Ident::new(name, span))
}

fn p(ch: char, spacing: Spacing, span: Span) -> TokenTree {
    let mut punct = Punct::new(ch, spacing);
    punct.set_span(span);
    TokenTree::Punct(punct)
}

fn push_path(out: &mut Vec<TokenTree>, segs: &[&str], span: Span) {
    for seg in segs {
        out.push(p(':', Spacing::Joint, span));
        out.push(p(':', Spacing::Alone, span));
        out.push(id(seg, span));
    }
}

fn parens(inner: Vec<TokenTree>, span: Span) -> TokenTree {
    let mut g = Group::new(Delimiter::Parenthesis, inner.into_iter().collect());
    g.set_span(span);
    TokenTree::Group(g)
}

fn braces(inner: Vec<TokenTree>, span: Span) -> TokenTree {
    let mut g = Group::new(Delimiter::Brace, inner.into_iter().collect());
    g.set_span(span);
    TokenTree::Group(g)
}

fn ref_ident(name: &str, span: Span) -> Vec<TokenTree> {
    vec![p('&', Spacing::Alone, span), id(name, span)]
}

fn push_args(out: &mut Vec<TokenTree>, args: Vec<Vec<TokenTree>>, span: Span) {
    let mut inner = Vec::new();
    for (i, arg) in args.into_iter().enumerate() {
        if i > 0 {
            inner.push(p(',', Spacing::Alone, span));
        }
        inner.extend(arg);
    }
    out.push(parens(inner, span));
}

fn push_let(out: &mut Vec<TokenTree>, var: &str, var_span: Span, rhs: Vec<TokenTree>) {
    out.push(id("let", var_span));
    out.push(id(var, var_span));
    out.push(p('=', Spacing::Alone, var_span));
    out.extend(rhs);
    out.push(p(';', Spacing::Alone, var_span));
}

fn compile_error(msg: &str, span: Span, out: &mut Vec<TokenTree>) {
    out.push(id("compile_error", span));
    out.push(p('!', Spacing::Alone, span));
    let mut lit = Literal::string(msg);
    lit.set_span(span);
    out.push(parens(vec![TokenTree::Literal(lit)], span));
    out.push(p(';', Spacing::Alone, span));
}

fn compile_sentence(s: &[TokenTree], out: &mut Vec<TokenTree>) {
    let head = match s.first().and_then(lower_word) {
        Some(w) => w,
        None => return,
    };
    let head_span = s[0].span();

    if head == "cast" && matches!(s.get(1), Some(TokenTree::Punct(p)) if p.as_char() == ':') {
        for tt in &s[2..] {
            if let TokenTree::Ident(who) = tt {
                let name = who.to_string().to_lowercase();
                let sp = who.span();
                let mut rhs = Vec::new();
                push_path(&mut rhs, &["story_core", "Character", "alive"], sp);
                push_args(&mut rhs, vec![], sp);
                push_let(out, &name, sp, rhs);
            }
        }
        return;
    }

    if head == "secret" && matches!(s.get(1), Some(TokenTree::Punct(p)) if p.as_char() == ':') {
        let (sec, sp) = slug(&s[2..]);
        let ty_name = format!("Secret_{sec}");
        let attr_inner = vec![
            id("allow", sp),
            parens(vec![id("non_camel_case_types", sp)], sp),
        ];
        let mut attr_g = Group::new(Delimiter::Bracket, attr_inner.into_iter().collect());
        attr_g.set_span(sp);
        out.push(p('#', Spacing::Alone, sp));
        out.push(TokenTree::Group(attr_g));
        out.push(id("struct", sp));
        out.push(id(&ty_name, sp));
        out.push(p(';', Spacing::Alone, sp));
        return;
    }

    if head == "suspects" && matches!(s.get(1), Some(TokenTree::Punct(p)) if p.as_char() == ':') {
        let attr_inner = vec![
            id("allow", head_span),
            parens(vec![id("dead_code", head_span)], head_span),
        ];
        let mut attr_g = Group::new(Delimiter::Bracket, attr_inner.into_iter().collect());
        attr_g.set_span(head_span);
        out.push(p('#', Spacing::Alone, head_span));
        out.push(TokenTree::Group(attr_g));
        out.push(id("enum", head_span));
        out.push(id("Suspect", head_span));
        let mut variants = Vec::new();
        for tt in &s[2..] {
            if let TokenTree::Ident(who) = tt {
                variants.push(TokenTree::Ident(who.clone()));
                variants.push(p(',', Spacing::Alone, who.span()));
            }
        }
        out.push(braces(variants, head_span));
        return;
    }

    if head == "resolve" && s.get(1).and_then(lower_word).as_deref() == Some("suspects") {
        let colon = match s
            .iter()
            .position(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ':'))
        {
            Some(idx) => idx,
            None => {
                compile_error("Expected ':' after 'Resolve suspects'", head_span, out);
                return;
            }
        };
        let body = &s[colon + 1..];
        let mut arms = Vec::new();
        let mut i = 0;
        while i < body.len() {
            if let TokenTree::Ident(variant) = &body[i] {
                let vspan = variant.span();
                if i + 3 < body.len() {
                    if let TokenTree::Ident(verdict_id) = &body[i + 3] {
                        arms.push(id("Suspect", vspan));
                        arms.push(p(':', Spacing::Joint, vspan));
                        arms.push(p(':', Spacing::Alone, vspan));
                        arms.push(TokenTree::Ident(variant.clone()));
                        arms.push(p('=', Spacing::Joint, vspan));
                        arms.push(p('>', Spacing::Alone, vspan));
                        push_path(&mut arms, &["story_core", "verdict"], verdict_id.span());
                        let mut lit = Literal::string(&verdict_id.to_string());
                        lit.set_span(verdict_id.span());
                        push_args(
                            &mut arms,
                            vec![vec![TokenTree::Literal(lit)]],
                            verdict_id.span(),
                        );
                        arms.push(p(',', Spacing::Alone, vspan));
                        i += 4;
                        continue;
                    }
                }
            }
            i += 1;
        }
        out.push(id("let", head_span));
        out.push(id("_", head_span));
        out.push(p('=', Spacing::Alone, head_span));
        out.push(p('|', Spacing::Alone, head_span));
        out.push(id("suspect", head_span));
        out.push(p(':', Spacing::Alone, head_span));
        out.push(id("Suspect", head_span));
        out.push(p('|', Spacing::Alone, head_span));
        out.push(id("match", head_span));
        out.push(id("suspect", head_span));
        out.push(braces(arms, head_span));
        out.push(p(';', Spacing::Alone, head_span));
        return;
    }

    if head == "foreshadow" {
        let (gun, sp) = slug(&s[1..]);
        let var = format!("chekhov_{gun}");
        let mut rhs = Vec::new();
        push_path(&mut rhs, &["story_core", "ChekhovGun", "plant"], sp);
        push_args(&mut rhs, vec![], sp);
        push_let(out, &var, sp, rhs);
        return;
    }

    if head == "dismiss" {
        let (gun, sp) = slug(&s[1..]);
        let var = format!("chekhov_{gun}");
        push_path(out, &["core", "mem", "drop"], sp);
        push_args(out, vec![vec![id(&var, sp)]], sp);
        out.push(p(';', Spacing::Alone, sp));
        return;
    }

    if let (Some(still_idx), Some(held_idx)) = (find_word(s, "still"), find_word(s, "held")) {
        if held_idx == still_idx + 1 {
            let (spell, sp) = slug(&s[..still_idx]);
            let (target, tsp) = slug(&s[held_idx + 1..]);
            push_path(out, &["story_core", "sustain"], sp);
            push_args(out, vec![ref_ident(&spell, sp), ref_ident(&target, tsp)], sp);
            out.push(p(';', Spacing::Alone, sp));
            return;
        }
    }

    let actor = head;
    let actor_span = head_span;
    let verb = match s.get(1).and_then(lower_word) {
        Some(v) => v,
        None => {
            compile_error("Unrecognized sentence form", actor_span, out);
            return;
        }
    };

    match verb.as_str() {
        "held" => {
            let (item, isp) = slug(&s[2..]);
            let var = format!("{item}_held_by_{actor}");
            let mut rhs = Vec::new();
            push_path(&mut rhs, &["story_core", "Item", "acquire"], isp);
            push_args(&mut rhs, vec![ref_ident(&actor, actor_span)], isp);
            push_let(out, &var, isp, rhs);
        }
        "disarmed" => {
            if let Some(of_idx) = find_word(s, "of") {
                let (old_owner, _) = slug(&s[2..of_idx]);
                let (item, isp) = slug(&s[of_idx + 1..]);
                let old_var = format!("{item}_held_by_{old_owner}");
                let new_var = format!("{item}_held_by_{actor}");
                let mut rhs = Vec::new();
                push_path(&mut rhs, &["story_core", "transfer"], isp);
                push_args(
                    &mut rhs,
                    vec![ref_ident(&actor, actor_span), vec![id(&old_var, isp)]],
                    isp,
                );
                push_let(out, &new_var, isp, rhs);
            } else {
                compile_error("Expected 'of the <Item>' after 'disarmed <Owner>'", actor_span, out);
            }
        }
        "took" => {
            if let Some(from_idx) = find_word(s, "from") {
                let (item, isp) = slug(&s[2..from_idx]);
                let (old_owner, _) = slug(&s[from_idx + 1..]);
                let old_var = format!("{item}_held_by_{old_owner}");
                let new_var = format!("{item}_held_by_{actor}");
                let mut rhs = Vec::new();
                push_path(&mut rhs, &["story_core", "transfer"], isp);
                push_args(
                    &mut rhs,
                    vec![ref_ident(&actor, actor_span), vec![id(&old_var, isp)]],
                    isp,
                );
                push_let(out, &new_var, isp, rhs);
            } else {
                compile_error("Expected 'from <OldOwner>' in 'took ... from ...'", actor_span, out);
            }
        }
        "used" => {
            let (item, isp) = slug(&s[2..]);
            let var = format!("{item}_held_by_{actor}");
            push_path(out, &["story_core", "use_item"], isp);
            push_args(
                out,
                vec![ref_ident(&actor, actor_span), ref_ident(&var, isp)],
                isp,
            );
            out.push(p(';', Spacing::Alone, isp));
        }
        "died" => {
            push_path(out, &["story_core", "die"], actor_span);
            push_args(out, vec![vec![id(&actor, actor_span)]], actor_span);
            out.push(p(';', Spacing::Alone, actor_span));
        }
        "spoke" => {
            if let Some(to_idx) = find_word(s, "to") {
                let (listener, lsp) = slug(&s[to_idx + 1..]);
                push_path(out, &["story_core", "speak"], actor_span);
                push_args(
                    out,
                    vec![ref_ident(&actor, actor_span), ref_ident(&listener, lsp)],
                    actor_span,
                );
                out.push(p(';', Spacing::Alone, actor_span));
            } else {
                compile_error("Expected 'to <Listener>' after 'spoke'", actor_span, out);
            }
        }
        "bound" => {
            if let Some(with_idx) = find_word(s, "with") {
                let (target, tsp) = slug(&s[2..with_idx]);
                let (spell, ssp) = slug(&s[with_idx + 1..]);
                let mut rhs = Vec::new();
                push_path(&mut rhs, &["story_core", "cast_curse"], ssp);
                push_args(
                    &mut rhs,
                    vec![ref_ident(&actor, actor_span), ref_ident(&target, tsp)],
                    ssp,
                );
                push_let(out, &spell, ssp, rhs);
            } else {
                compile_error("Expected 'with the <Spell>' after 'bound <Target>'", actor_span, out);
            }
        }
        "fired" => {
            let (gun, gsp) = slug(&s[2..]);
            let var = format!("chekhov_{gun}");
            push_path(out, &["story_core", "fire"], gsp);
            push_args(
                out,
                vec![ref_ident(&actor, actor_span), vec![id(&var, gsp)]],
                gsp,
            );
            out.push(p(';', Spacing::Alone, gsp));
        }
        "discovered" => {
            let (sec, ssp) = slug(&s[2..]);
            let ty = format!("Secret_{sec}");
            let var = format!("{actor}_knows_{sec}");
            let mut rhs = Vec::new();
            push_path(&mut rhs, &["story_core", "discover"], ssp);
            rhs.push(p(':', Spacing::Joint, ssp));
            rhs.push(p(':', Spacing::Alone, ssp));
            rhs.push(p('<', Spacing::Alone, ssp));
            rhs.push(id(&ty, ssp));
            rhs.push(p('>', Spacing::Alone, ssp));
            push_args(&mut rhs, vec![ref_ident(&actor, actor_span)], ssp);
            push_let(out, &var, ssp, rhs);
        }
        "told" => {
            if let Some(about_idx) = find_word(s, "about") {
                let (listener, lsp) = slug(&s[2..about_idx]);
                let (sec, ssp) = slug(&s[about_idx + 1..]);
                let teller_proof = format!("{actor}_knows_{sec}");
                let listener_proof = format!("{listener}_knows_{sec}");
                let mut rhs = Vec::new();
                push_path(&mut rhs, &["story_core", "tell"], ssp);
                push_args(
                    &mut rhs,
                    vec![
                        ref_ident(&actor, actor_span),
                        ref_ident(&teller_proof, ssp),
                        ref_ident(&listener, lsp),
                    ],
                    ssp,
                );
                push_let(out, &listener_proof, lsp, rhs);
            } else {
                compile_error("Expected 'about <Secret>' after 'told <Listener>'", actor_span, out);
            }
        }
        "acted" => {
            if let Some(on_idx) = find_word(s, "on") {
                let (sec, ssp) = slug(&s[on_idx + 1..]);
                let proof = format!("{actor}_knows_{sec}");
                push_path(out, &["story_core", "act_on"], ssp);
                push_args(
                    out,
                    vec![ref_ident(&actor, actor_span), ref_ident(&proof, ssp)],
                    ssp,
                );
                out.push(p(';', Spacing::Alone, ssp));
            } else {
                compile_error("Expected 'on <Secret>' after 'acted'", actor_span, out);
            }
        }
        _ => {
            compile_error(
                &format!("Unknown narrative verb '{verb}'"),
                s[1].span(),
                out,
            );
        }
    }
}
