# novelc

`novelc` compiles novels to Rust and runs `rustc` as a static continuity verifier. Characters, physical artifacts, spells, secrets, POV timelines, and plot payoffs are lowered into Rust ownership, lifetimes, traits, `const` assertions, and module visibility rules so narrative defects fail to compile.

The workspace uses only the Rust standard library and declares no external crates in `Cargo.toml`. `novelc check` lowers Markdown directive comments to Rust, invokes `rustc --emit=metadata` (skipping LLVM codegen; roughly 75 ms per check), and maps compiler diagnostics back to Markdown line numbers and prose lines.

This is a response to a "rewrite all of harry potter books in rust" meme, representing the worst type of "fan", just because it's possible and it being possible is funny.

## Quick Start

To run the seven-crate Harry Potter chronicle:

```bash
cargo run -p book7_deathly_hallows
```

To print the raw `rustc` diagnostics for all sixteen `compile_fail` plot-hole and universal-IR doctests (`E0382`, `E0505`, `E0499`, `E0308`, `E0080`, `E0603`, `E0599`, `E0425`, `E0277`):

```bash
cargo test --workspace --doc -- --show-output
```

To run the Markdown prefilter against clean and broken drafts (fantasy mechanics, public-domain *Carmilla*, and dual-POV slow-burn drafts):

```bash
cargo run -p novelc -- demo
```

To run the non-linear NLE segmented clip dataflow analyzer (supporting single files or multi-chapter directories, cold opens, flashbacks, branching `@branch`/`@merge` DAGs, cyclic `@loop`/`@loop_back` time-loop fixed-point CFGs, `--reorder` cut reordering, OpenTimelineIO `Timeline.1` round-trip via `--export-otio` / `--from-otio`, incremental connected-component slice caching via `--incremental-cache`, and `--json` output):

```bash
cargo run -p novelc -- timeline manuscripts/nonlinear_cold_open.md --export-otio target/cold_open.otio.json --incremental-cache target/cold_open.cache.json
cargo run -p novelc -- timeline manuscripts/nonlinear_cold_open.md --from-otio target/cold_open.otio.json
cargo run -p novelc -- timeline manuscripts/nonlinear_cold_open.md --reorder flashback_kyoto,parallel_cafe,climax_practice,cold_open
cargo run -p novelc -- timeline manuscripts/nonlinear_broken_nle.md
cargo run -p novelc -- timeline manuscripts/branching_cfg_clean.md
cargo run -p novelc -- timeline manuscripts/branching_cfg_broken.md
cargo run -p novelc -- timeline manuscripts/timeloop_cfg_clean.md
cargo run -p novelc -- timeline manuscripts/timeloop_cfg_broken.md
cargo run -p novelc -- timeline manuscripts/series_harry_potter
cargo run -p novelc -- timeline manuscripts/series_lotr
```

To run the 6-genre Project Gutenberg universal-IR benchmark, the 5-suite empirical scaling/saga benchmark, and the zero-directive raw-prose perturbation benchmark:

```bash
python3 benchmarks/bench_gutenberg_corpus.py
python3 benchmarks/bench_metrics.py
python3 benchmarks/bench_raw_prose_honest.py
```

To auto-annotate an untagged raw Markdown draft locally (`extract_prose.py`) or run the deterministic-first continuity scanner (`discover_anomalies.py` + `deterministic_scan.py`), which scans 100% of a manuscript without an LLM by default and reserves loopback Ollama strictly for opt-in verification (`--llm-verify`, 1 call per flagged diagnostic) or deep semantic extraction (`--llm-enrich`):

```bash
python3 adapters/extract_prose.py path/to/raw_chapter.md --check
python3 adapters/extract_prose.py path/to/raw_chapter.md --offline --check
python3 adapters/discover_anomalies.py path/to/novel.txt
python3 adapters/discover_anomalies.py path/to/novel.txt --llm-verify --model gemma4:31b
python3 adapters/discover_anomalies.py path/to/novel.txt --mode ownership --llm-enrich --prefilter --rustc --model gemma4:31b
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
| Type-level POV witness (`PovFocus<'scene, Who>`) | Strict close-third / dual-POV camera focus | `E0308`: head-hopping into another character's thoughts mid-scene |
| Reader vs. character scope (`ReaderKnows<S>` vs. `Knowledge<S>`) | Dramatic irony and unspoken interiority | `E0425`: reacting to another character's unspoken private thought |
| Wrapper separation (`Subtext<S, I>` -> `Inferred<I>` vs. `Explicit<I>`) | Implication vs. spoken commitment | `E0308`: treating unspoken subtext as an explicit spoken promise |
| Quarantine type (`Unreliable<C>` vs. `Canonical<C>`) | Unreliable narrator assumptions | `E0308`: relying on an uncorroborated narrator claim as objective canon |
| Linear ambiguity (`#[must_use] Ambiguous<A, B>`) | Intentional literary ambiguity | Unused warning or `E0382` on contradicting a prior resolution |
| Relational / generic state machine (`StateMachine<S>`, `@fsm` / `@transition`) | Any multi-stage arc (mystery, romance, alliance, quest) | `E0277` / `E0308`: skipping or mis-ordering state transitions |
| Unified epistemic modal lattice (`Claim<P, M>`, `@claim` / `@upgrade` / `@rely`) | `Observed`, `Told`, `Inferred`, `Unreliable`, `ReaderOnly` | `E0277`: relying on ungrounded subtext, assumption, or dramatic irony |
| Universal focalization (`Focalizer<Close<W> \| OmniscientTag>`, `@focalize`) | Close 1st/3rd, omniscient, or epistolary (`Author -> Recipient`) | `E0277` / `E0308`: head-hopping outside allowed focalization scope |
| Dual-timeplane NLE clip dataflow (`novelc timeline`, `@clip [t0..t1] @ loc`) | Non-linear cold opens, flashbacks, parallel cuts, OTIO export/import, incremental slice cache | Track collision (bilocation), fabula def-use/mortality, epistemic taint, dead setups |
| Branching CFG meet lattice (`@branch <grp>: a \| b`, `@merge <grp>`) | Interactive fiction, parallel routes, mutually exclusive branches | Post-merge may-be-dead character, missing item, diverged FSM, ungrounded epistemic path |
| Cyclic time-loop fixed-point (`@loop <name> [carry: ...]`, `@loop_back`) | Time-loop fiction with epistemic carry vs. physical reset | Physical contraband across reset, non-looper memory leak, never-learned secret |
| Spatial-temporal travel bounds & capability gating (`@distance`, `@establish`, `@transit`) | Cross-continent travel bounds vs. previously established transport mechanisms | Impossible travel below `@distance` or unestablished deus-ex-machina `@transit` |
| Concurrent-self overlap policy (`@concurrent_self <who>: forbid_colocate\|allow_colocate`) | Time-loop / clone self-overlap rules across distinct or shared locations | Same-location self-collision when `forbid_colocate` is declared |
| Capability-gated revival & permanent destruction (`@revive`, `@destroy`) | Revival requiring established mechanism; permanent artifact consumption | Unestablished revival, duplicate destruction, or post-destruction reuse |
| Calendar SAT, duration delta, age & trait drift (`@date_bind`, `@calendar_anchor`, `@date_delta`, `@age`, `@attr`) | Gregorian / Julian / mod-7 calendar consistency, elapsed duration math, linear aging, immutable traits | Weekday mismatch, mod-7 calendar conflict, duration contradiction, age/trait drift |
| Shared borrow & information-flow provenance (`@borrow_read`, `--strict-moves-only`, `@reveal`, `@tell_fact`, `@share_notes`, `@know_ref`) | Non-owner shared reads (`&Item`), implicit-first-hold raw-prose move checking, and who-could-know reachability | Post-destruction read (use-after-free), use-after-move, unreachable epistemic provenance leak |
| `#![deny(unsafe_code)]` | Causal realism vs. explicit exceptions | Denied `unsafe` block unless `--allow-cheats` is passed |

## Scope: Structural Invariants vs. Literary Craft

`rustc` verifies explicit structural invariants declared in code or `<!-- @... -->` directives (POV boundaries, knowledge leaks, ownership, timelines, subtext-vs-explicit distinctions, unreliable-narrator quarantine, and payoff tracking). Prose cadence, voice, thematic resonance, and unannotated nuance remain with human editors; unannotated prose produces a `0 @directives` notice rather than a false clean pass unless run through `adapters/extract_prose.py` or tagged explicitly.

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
<!-- @cast Hana, Rin -->
<!-- @arc_start Hana & Rin: Unspoken -->
<!-- @scene_pov Hana -->
<!-- @unreliable Hana: rin_wants_distance -->
<!-- @imply Rin -> Hana: im_fine => still_hurt_about_kyoto -->
<!-- @ambiguous train_goodbye: hesitation | relief -->
<!-- @scene_break -->
<!-- @scene_pov Rin -->
<!-- @private_thought Rin: feelings_for_hana -->
<!-- @dramatic_irony Hana: feelings_for_hana -->
```

To check a manuscript in strict mode (`#![deny(unsafe_code)]`), audit `@cheat` directives with `--allow-cheats`, or inspect the generated Rust with `--dump-rs`:

```bash
cargo run -p novelc -- check manuscripts/clean_draft.md
cargo run -p novelc -- check manuscripts/carmilla_ch5_pg10007.md
cargo run -p novelc -- check manuscripts/slowburn_yuri_clean.md
cargo run -p novelc -- check manuscripts/slowburn_yuri_broken.md
cargo run -p novelc -- check manuscripts/broken_borrowck.md --allow-cheats --dump-rs
```

`manuscripts/carmilla_ch5_pg10007.md` contains verbatim public-domain prose from Chapter V of J. Sheridan Le Fanu's *Carmilla* (1872, Project Gutenberg eBook #10007), demonstrating `@scene_pov`, `@imply`, `@unreliable`, `@private_thought`, `@dramatic_irony`, `@ambiguous`, and `@transfer` on classic gothic sapphic fiction.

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

The `showcase/harry-potter/` crates and `manuscripts/series_harry_potter/` + `manuscripts/series_lotr/` multi-chapter NLE graphs contain original Rust code and brief structural directive graphs for demonstration of static continuity analysis. No prose from copyrighted novels is included.

Licensed under the [MIT License](LICENSE).
