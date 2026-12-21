# novelc

`novelc` compiles novels to Rust and runs `rustc` as a static continuity verifier. Characters, physical artifacts, spells, secrets, POV timelines, and plot payoffs are lowered into Rust ownership, lifetimes, traits, `const` assertions, and module visibility rules so narrative defects fail to compile.

The workspace uses only the Rust standard library and declares no external crates in `Cargo.toml`. `novelc check` lowers Markdown directive comments to Rust, invokes `rustc --emit=metadata` (skipping LLVM codegen; roughly 75 ms per check), and maps compiler diagnostics back to Markdown line numbers and prose lines.

This is a response to a "rewrite all of harry potter books in rust" meme, representing the worst type of "fan", just because it's possible and it being possible is funny.

## Quick Start

To run the seven-crate Harry Potter chronicle:

```bash
cargo run -p book7_deathly_hallows
```

To print the raw `rustc` diagnostics for all eight `compile_fail` plot-hole doctests (`E0382`, `E0505`, `E0499`, `E0308`, `E0080`, `E0603`, `E0599`):

```bash
cargo test --workspace --doc -- --show-output
```

To run the Markdown prefilter against one valid draft and three drafts with planted errors:

```bash
cargo run -p novelc -- demo
```

To run the `chapter!` proc-macro and social-circle typestate examples:

```bash
cargo run -p prose-macros --bin canon_clean
cargo run -p prose-macros --bin social_circle_typestate
```

## Compiler Checks and Narrative Mappings

| Rust Mechanism | Modeled Construct | Diagnostic Triggered on Violation |
|---|---|---|
| Move semantics (`!Copy`, `!Clone`) | Unique artifacts and living characters | `E0382`: using a transferred item or a deceased character |
| Lifetimes (`'caster`) and NLL | Spells and scoped effects | `E0505`: sustaining a spell after its caster is consumed |
| Exclusive mutable borrows (`&mut T`) | Physical scene presence / Time-Turner | `E0499`: simultaneous mutable presence in two scenes |
| Proof tokens (`Knowledge<S>`) | Character knowledge ("who knows what") | `E0425`: acting on a secret without a discovery or transfer token |
| Distinct linear types (`Destroyed<H>`) | Seven distinct Horcrux tokens | `E0382` on duplicate destruction; `E0308` if any token is missing |
| `Drop` assertion (`UnbreakableVow`) | Binding oath | Runtime panic if dropped without calling `.fulfill()` |
| `#![deny(unused_variables)]` and `#[must_use]` | Foreshadowing / Chekhov's Gun | Unused variable error if planted and neither fired nor dismissed |
| Exhaustive `match` | Mystery suspects and prophecy outcomes | `E0004`: omitted `Suspect` variant |
| `std::thread::scope` and `!Sync` `LocalWhisper` | Concurrent POV timelines | `E0277`: sharing a local whisper across threads without an `mpsc` channel |
| Module visibility (`pub` vs. private) | Series spoiler and private-DM boundaries | `E0603`: importing a private symbol from an earlier book or DM module |
| `const` evaluation (`assert!`) | Age Line, lipogram, word-count, and cast-size limits | `E0080`: failed compile-time assertion |
| `#![deny(unsafe_code)]` | Causal realism vs. explicit exceptions | Denied `unsafe` block unless `--allow-cheats` is passed |

## Seven-Book Harry Potter Workspace

The crates under `showcase/harry-potter/` form a linear dependency chain from `book1` through `book7`. Each crate takes the prior book's exported `Canon` struct and returns the next. Books 1, 3, 5, 6, and 7 declare `#![forbid(unsafe_code)]`; `unsafe` calls appear only in `magic_core::dark_magic` for Horcrux soul-splitting (`book2`), Confunding the Goblet of Fire (`book4`), and the graveyard resurrection (`book4`).

| Crate | Safety Attribute | Mechanisms Exercised |
|---|---|---|
| `book1_philosophers_stone` | `#![forbid(unsafe_code)]` | Exhaustive `House` sorting, `Result`-gated `MirrorOfErised`, private `SnapeLovesLily` struct (`E0603`) |
| `book2_chamber_of_secrets` | `unsafe` (`dark_magic`) | `Parselmouth` trait bound, `#[must_use]` `SwordOfGryffindor`, `Diary -> Destroyed<Diary>` |
| `book3_prisoner_of_azkaban` | `#![forbid(unsafe_code)]` | `From<Scabbers> for PeterPettigrew`, sequential `&mut` Time-Turner scopes |
| `book4_goblet_of_fire` | `unsafe` (`dark_magic`) | `const AGE >= 17` Age Line, `TriwizardContract<Task1 -> Task2 -> Task3 -> Completed>`, `BloodLifetimeTether` |
| `book5_order_of_the_phoenix` | `#![forbid(unsafe_code)]` | Private `order_of_the_phoenix` module, `std::thread::scope` Owl channel, `drop(sirius)`, `Knowledge<TheProphecy>` |
| `book6_half_blood_prince` | `#![forbid(unsafe_code)]` | `UnbreakableVow` drop assertion, `Ring -> Destroyed<Ring>`, `BodyBindCurse<'dumbledore>`, `ElderWand` moved to Draco |
| `book7_deathly_hallows` | `#![forbid(unsafe_code)]` | Five remaining distinct Horcrux proofs (`AllSevenDestroyed`), `ElderWand` moved to Harry, exhaustive `ProphecyOutcome` |

### Sample Diagnostics From `compile_fail` Doctests

Claiming `ElderWand` from Dumbledore after Draco already moved ownership (`E0382`):

```text
error[E0382]: use of moved value: `wand_of_dumbledore`
  --> magic-core/src/lib.rs:15:45
   |
13 | let _wand_of_draco = disarm(&draco, wand_of_dumbledore);
   |                                     ------------------ value moved here
15 | let _wand_of_voldemort = disarm(&voldemort, wand_of_dumbledore);
   |                                             ^^^^^^^^^^^^^^^^^^ value used here after move
```

Holding `BodyBindCurse` across Dumbledore's death (`E0505`):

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

Calling `prove_all_horcruxes_destroyed` while `Nagini` has not been converted to `Destroyed<Nagini>` (`E0308`):

```text
error[E0308]: mismatched types
  --> magic-core/src/lib.rs:58:72
   |
58 | let _ = prove_all_horcruxes_destroyed(d1, d2, d3, d4, d5, d6, h.nagini);
   |                                                               ^^^^^^^^ expected `Destroyed<Nagini>`, found `Nagini`
```

## Checking Markdown Manuscripts

`novelc` reads standard Markdown files containing HTML comment directives (`<!-- @... -->`):

```markdown
<!-- @cast Harry, Ron, Dumbledore -->
<!-- @foreshadow Sword of Gryffindor -->
<!-- @hold Dumbledore: Elder Wand -->
<!-- @transfer Elder Wand: Dumbledore -> Draco -->
<!-- @die Dumbledore -->
```

To check a manuscript in strict mode (`#![deny(unsafe_code)]`), audit `@cheat` directives with `--allow-cheats`, or inspect the generated Rust with `--dump-rs`:

```bash
cargo run -p novelc -- check manuscripts/clean_draft.md
cargo run -p novelc -- check manuscripts/broken_borrowck.md
cargo run -p novelc -- check manuscripts/broken_borrowck.md --allow-cheats --dump-rs
```

## External Claim-Graph Adapter

`adapters/atlas_to_rust.py` reads any SQLite `ast_claims` table (such as databases produced by `corpus-atlas`) and compiles it through two `rustc --emit=metadata` passes:

1. **Lens 1 (Type Coherence and Voice Quarantine):** Checks competing `SIRED_OR_CREATED` origins (`E0308`), opposing stances (`E0308`), and `IC_NARRATOR` or `UNCERTAIN_RUMOR` claims wrapped in `unsafe`.
2. **Lens 2 (Mortality and Consumption):** Maps `DESTROYED_OR_PURGED` and `DIABLERIZED` to value moves so later references or duplicate destructions fail with `E0382`.

To run the adapter against the public-domain Greek mythology fixture in `adapters/greek_myth_sample.py`:

```bash
python3 adapters/greek_myth_sample.py --out target/greek_myth.sqlite
python3 adapters/atlas_to_rust.py --db target/greek_myth.sqlite --allow-ic-narrators
```

## Copyright and License

The `showcase/harry-potter/` crates contain original Rust code and brief structural summaries for parody and demonstration of Rust's type system. No prose from the novels is included.

Licensed under the [MIT License](LICENSE).
