# `novelc`

**Compile fiction with `rustc`. Treat the borrow checker as a continuity editor.**

Started by taking the *"Rewrite All of Harry Potter in Rust"* meme completely seriously, `novelc` is a zero-dependency Rust workspace that turns `rustc`'s type checker, borrow checker, lifetime checker, `const` evaluator, `Send`/`Sync` auto-traits, module visibility, and lints into a deterministic **editorial prefilter** for novels.

- **Zero external crates.** Compiles offline with standard `rustc` + `cargo`.
- **~75 ms per check.** Runs `rustc --emit=metadata` without LLVM codegen and maps compiler errors back to exact Markdown lines and prose sentences.
- **Includes all 7 Harry Potter books as a compiling 8-crate Rust workspace** (`book1` -> `book7`) where Books 1, 3, 5, 6, and 7 are `#![forbid(unsafe_code)]`, the only `unsafe` blocks in the entire saga are Voldemort's Dark Magic, and **plot holes are verified `compile_fail` doctests**.

---

## Quick Start

```bash
# 1. Compile and execute all 7 books of Harry Potter as a single typed causal chain
cargo run -p book7_deathly_hallows

# 2. See rustc reject 7 Harry Potter plot holes (E0382, E0505, E0499, E0308, E0080, E0603, E0599)
cargo test --workspace --doc -- --show-output

# 3. Run the Markdown editorial prefilter demo (1 clean draft + 3 broken drafts)
cargo run -p novelc -- demo

# 4. Run the prose proc-macro (`chapter! { ... }`) and social-circle typestate examples
cargo run -p prose-macros --bin canon_clean
cargo run -p prose-macros --bin social_circle_typestate
```

---

## How Rust Subsystems Map to Editorial Checks

| Rust Mechanism | Literary Role | Plot Hole Caught by `rustc` |
|---|---|---|
| Move semantics (`!Copy`, `!Clone`) | Unique artifacts & living characters | Using an item after giving it away; dead characters speaking (`E0382`) |
| Lifetimes (`'caster`) & NLL | Spells, disguises & scoped effects | A curse remaining active after its caster dies (`E0505`) |
| Aliasing XOR Mutability (`&mut T`) | Physical presence / Time-Turner | A character acting simultaneously in two rooms (`E0499`) |
| Zero-sized proof tokens (`Knowledge<S>`) | Epistemic logic ("who knows what?") | Acting on a secret nobody ever told that character (`E0425`) |
| Distinct linear types (`Destroyed<H>`) | Uncheatable checklist (7 Horcruxes) | Destroying the Diary twice (`E0382`) or forgetting Nagini (`E0308`) |
| `Drop` bomb (`UnbreakableVow`) | Binding magical oath | Dropping an unfulfilled vow kills the binder at runtime |
| `#[deny(unused_variables)]` + `#[must_use]` | Chekhov's Gun | Planting a setup in Act 1 and forgetting to fire or dismiss it |
| Exhaustive `match` | Mysteries & prophecies | Forgetting to account for a suspect (`E0004`) |
| `std::thread::scope` + `!Sync` `LocalWhisper` | Multi-POV timelines | Cross-continent telepathy without an `mpsc` Owl channel (`E0277`) |
| Module visibility (`pub` vs private) | Series spoiler & DM boundaries | Book 2 referencing a Book 7 twist kept private in Book 1 (`E0603`) |
| `const` evaluation (`assert!`) | Age Line, Oulipo & pacing limits | 16-year-old entering the Goblet, lipogram violations, overcrowded scenes (`E0080`) |
| `#![deny(unsafe_code)]` | Realism & Dark Magic quarantine | Unjustified Deus Ex Machina / retcons / unreliable narrators |

---

## The 7-Book Harry Potter Workspace (`showcase/harry-potter/`)

Each book is a Rust crate that consumes the previous book's exported `Canon` struct and emits the next:

| Crate | Safety | Rust Mechanisms Exercised |
|---|---|---|
| `book1_philosophers_stone` | `#![forbid(unsafe_code)]` | Exhaustive `House` sorting, `Result`-gated `MirrorOfErised`, private `SnapeLovesLily` spoiler (`E0603`) |
| `book2_chamber_of_secrets` | `unsafe` (Horcrux #1) | `Parselmouth` trait bound, `#[must_use]` basilisk-imbued `SwordOfGryffindor`, `Diary -> Destroyed<Diary>` |
| `book3_prisoner_of_azkaban` | `#![forbid(unsafe_code)]` | `From<Scabbers> for PeterPettigrew`, Time-Turner non-overlapping `&mut` borrows via NLL |
| `book4_goblet_of_fire` | `unsafe` (Confundus + Ritual) | `const AGE >= 17` Age Line, `TriwizardContract<Task1 -> Task2 -> Task3 -> Completed>`, `BloodLifetimeTether` |
| `book5_order_of_the_phoenix` | `#![forbid(unsafe_code)]` | `SCOPE_GROUP_DM` module visibility, `std::thread::scope` Owl channel, `drop(sirius)`, `Knowledge<TheProphecy>` |
| `book6_half_blood_prince` | `#![forbid(unsafe_code)]` | `UnbreakableVow` RAII drop-bomb, `Ring -> Destroyed<Ring>`, `BodyBindCurse<'dumbledore>` + Draco moves `ElderWand` |
| `book7_deathly_hallows` | `#![forbid(unsafe_code)]` | Remaining 5 distinct Horcrux proofs (`AllSevenDestroyed`), `ElderWand` `Draco -> Harry`, exhaustive `ProphecyOutcome` |

### Sample Compiler Errors Caught on Plot Holes

**Voldemort stealing the Elder Wand from Dumbledore after Draco disarmed him (`E0382`):**
```text
error[E0382]: use of moved value: `wand_of_dumbledore`
  --> magic-core/src/lib.rs:15:45
   |
13 | let _wand_of_draco = disarm(&draco, wand_of_dumbledore);
   |                                     ------------------ value moved here
15 | let _wand_of_voldemort = disarm(&voldemort, wand_of_dumbledore);
   |                                             ^^^^^^^^^^^^^^^^^^ value used here after move
```

**Body-Bind curse still holding Harry after Dumbledore dies (`E0505`):**
```text
error[E0505]: cannot move out of `dumbledore` because it is borrowed
  --> magic-core/src/lib.rs:25:23
   |
24 | let curse = cast_body_bind(&dumbledore, &harry);
   |                            ----------- borrow of `dumbledore` occurs here
25 | avada_kedavra(&snape, dumbledore);
   |                       ^^^^^^^^^^ move out of `dumbledore` occurs here
26 | curse.still_holds(&harry);
   | ----- borrow later used here
```

**Trying to defeat Voldemort while Nagini is still alive (`E0308`):**
```text
error[E0308]: mismatched types
  --> magic-core/src/lib.rs:58:72
   |
58 | let _ = prove_all_horcruxes_destroyed(d1, d2, d3, d4, d5, d6, h.nagini);
   |                                                               ^^^^^^^^ expected `Destroyed<Nagini>`, found `Nagini`
```

---

## Using `novelc` on Your Own Markdown Manuscripts

Write normal Markdown and add invisible HTML comment directives (`<!-- @... -->`):

```markdown
<!-- @cast Harry, Ron, Dumbledore -->
<!-- @foreshadow Sword of Gryffindor -->
<!-- @hold Dumbledore: Elder Wand -->
<!-- @transfer Elder Wand: Dumbledore -> Draco -->
<!-- @die Dumbledore -->
```

Then run:

```bash
cargo run -p novelc -- check manuscripts/clean_draft.md
cargo run -p novelc -- check manuscripts/broken_borrowck.md
cargo run -p novelc -- check manuscripts/broken_borrowck.md --allow-cheats --dump-rs
```

`novelc` lowers the manuscript to Rust, invokes `rustc --emit=metadata`, and prints a structured editorial report mapping every compiler error back to the exact Markdown line and prose sentence.

---

## External Corpus Adapter (`adapters/atlas_to_rust.py`)

`novelc` stays pure zero-dependency Rust. For large multi-book prose archives or LLM-extracted claim graphs (such as `corpus-atlas` `ast_claims` SQLite databases), `adapters/atlas_to_rust.py` compiles any `ast_claims` table through two `rustc` lenses:

1. **Lens 1 (Type Coherence & Voice Quarantine):** Competing `SIRED_OR_CREATED` origins (`E0308`), opposing stances (`E0308`), and `IC_NARRATOR` / `UNCERTAIN_RUMOR` claims quarantined in `unsafe`.
2. **Lens 2 (Mortality & Consumption Borrow Check):** `DESTROYED_OR_PURGED` / `DIABLERIZED` moving entities by value (`E0382`).

Test it immediately with the included public-domain Greek Mythology fixture:

```bash
python3 adapters/greek_myth_sample.py --out target/greek_myth.sqlite
python3 adapters/atlas_to_rust.py --db target/greek_myth.sqlite --allow-ic-narrators
```

---

## Note on Parody & Attribution

The Harry Potter showcase contains only original Rust code and brief structural plot summaries created for parody and educational demonstration of Rust's type system. No copyrighted prose from the novels is included.

Licensed under the [MIT License](LICENSE).
