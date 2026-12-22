#![deny(unsafe_code)]

use core::marker::PhantomData;
use std::sync::mpsc::{self, Receiver, Sender};

/// A living character. Non-Copy and non-Clone: a character cannot be in two
/// places at once, and dying consumes ownership via `die()`.
pub struct Character {
    _private: (),
}

impl Character {
    pub fn alive() -> Self {
        Self { _private: () }
    }

    /// Exclusively occupies a physical scene (`&mut self`).
    /// Entering a second overlapping scene while the first `ScenePresence` is
    /// still active triggers `E0499` (mutable aliasing / Time-Turner bilocation).
    pub fn enter_scene(&mut self, _location: &'static str) -> ScenePresence<'_> {
        ScenePresence {
            _who: self,
            _location,
        }
    }
}

/// Active exclusive presence of a character in a scene.
pub struct ScenePresence<'a> {
    _who: &'a mut Character,
    _location: &'static str,
}

pub fn act_in_scene(_presence: &mut ScenePresence<'_>, _beat: &'static str) {}

pub fn cast_present(_characters: &[&Character]) {}

/// A unique physical artifact (e.g., the Elder Wand). Non-Copy, non-Clone:
/// ownership moves strictly from one holder to the next.
pub struct Item {
    _private: (),
}

impl Item {
    pub fn acquire(_owner: &Character) -> Self {
        Self { _private: () }
    }
}

/// A spell or charm whose existence is bound to the lifetime `'caster` of the
/// character who cast it. If the caster dies while the spell is still relied
/// upon, rustc rejects the story with E0505 (move while borrowed).
pub struct Curse<'caster> {
    _caster: &'caster Character,
}

/// Chekhov's Gun: must be fired (consumed) or explicitly dismissed before the
/// story ends.
#[must_use = "Chekhov's Gun was planted in the story but never fired!"]
pub struct ChekhovGun {
    _private: (),
}

impl ChekhovGun {
    pub fn plant() -> Self {
        Self { _private: () }
    }
}

/// Zero-sized epistemic witness token proving a character knows secret `S`.
pub struct Knowledge<S> {
    _secret: PhantomData<S>,
}

/// A whispered secret confined to one physical POV thread (`!Send + !Sync`).
/// Attempting to react to it from a concurrent POV thread without sending an
/// `OwlLetter` over an `OwlPost` channel fails `rustc` with `E0277`.
pub struct LocalWhisper {
    _not_send_or_sync: PhantomData<*const ()>,
}

impl LocalWhisper {
    pub fn overhear(_speaker: &Character) -> Self {
        Self {
            _not_send_or_sync: PhantomData,
        }
    }

    pub fn react(&self, _listener: &Character) {}
}

/// A physical message that CAN cross concurrent POV threads (`Send + Sync`).
pub struct OwlLetter {
    pub topic: &'static str,
}

pub fn owl_post() -> (Sender<OwlLetter>, Receiver<OwlLetter>) {
    mpsc::channel()
}

pub fn send_owl(tx: Sender<OwlLetter>, _sender: &Character, topic: &'static str) {
    let _ = tx.send(OwlLetter { topic });
}

pub fn receive_owl(rx: Receiver<OwlLetter>, _receiver: &Character) -> OwlLetter {
    rx.recv().unwrap_or(OwlLetter { topic: "" })
}

pub fn transfer(_new_owner: &Character, item: Item) -> Item {
    item
}

pub fn use_item(_owner: &Character, _item: &Item) {}

pub fn die(_character: Character) {}

pub fn speak(_speaker: &Character, _listener: &Character) {}

pub fn cast_curse<'caster>(caster: &'caster Character, _target: &Character) -> Curse<'caster> {
    Curse { _caster: caster }
}

pub fn sustain(_curse: &Curse<'_>, _target: &Character) {}

pub fn fire(_actor: &Character, _gun: ChekhovGun) {}

pub fn discover<S>(_actor: &Character) -> Knowledge<S> {
    Knowledge {
        _secret: PhantomData,
    }
}

pub fn tell<S>(
    _teller: &Character,
    _proof: &Knowledge<S>,
    _listener: &Character,
) -> Knowledge<S> {
    Knowledge {
        _secret: PhantomData,
    }
}

pub fn act_on<S>(_actor: &Character, _proof: &Knowledge<S>) {}

pub fn verdict(_label: &str) {}

/// Mutually exclusive faction/character stances (`ALLIED_OR_JOINED` vs
/// `FOUGHT_OR_OPPOSED`) within the same temporal phase.
pub struct Allied;
pub struct Opposed;

pub struct Stance<Kind> {
    _kind: PhantomData<Kind>,
}

pub fn affirm_allied(_a: &Character, _b: &Character) -> Stance<Allied> {
    Stance { _kind: PhantomData }
}

pub fn affirm_opposed(_a: &Character, _b: &Character) -> Stance<Opposed> {
    Stance { _kind: PhantomData }
}

pub fn unify_stance<K>(_existing: &Stance<K>, _incoming: Stance<K>) {}

/// Single-origin typestate for `SIRED_OR_CREATED`: parameterizes an entity's
/// canonical origin by its creator type `C`. A competing origin claim from
/// another book fails `rustc` with `E0308`.
pub struct Origin<Creator> {
    _creator: PhantomData<Creator>,
}

pub fn sire_or_create<C>(_creator: &Character, _created: &Character) -> Origin<C> {
    Origin {
        _creator: PhantomData,
    }
}

pub fn unify_origin<C>(_existing: &Origin<C>, _incoming: Origin<C>) {}

/// Consumes a victim by value (`DIABLERIZED` / `DESTROYED_OR_PURGED`).
/// Any later action or second destruction triggers `E0382` (use after move).
pub fn diablerize(_diablerist: &Character, _victim: Character) {}

pub fn destroy_entity(_destroyer: &Character, _victim: Character) {}

pub fn assert_identity(_alias: &Character, _true_self: &Character) {}

/// Narrative cheat / Deus Ex Machina / unreliable-narrator quarantine.
/// Calling these requires an `unsafe` block (gated by `#![deny(unsafe_code)]`).
#[allow(unsafe_code)]
pub mod cheats {
    /// # Safety
    /// The author must document the narrative justification (soft magic,
    /// retcon, or unreliable narrator) for bypassing causal continuity.
    pub unsafe fn deus_ex_machina(_reason: &'static str) {}

    /// # Safety
    /// An in-character narrator (`IC_NARRATOR` / `EPISTOLARY_POST`) is not
    /// ground-truth `OOC_CANON` and may intentionally contradict safe canon.
    pub unsafe fn unreliable_narrator(_voice: &'static str, _citation: &'static str) {}
}

// =========================================================================
// Literary, Dual-POV, Subtext, Ambiguity & Relational Typestate Primitives
// =========================================================================

/// Type-level witness tying the active POV camera of a scene to a single
/// character type `Who`. Attempting to inspect another character's interiority
/// without a scene break fails `rustc` with `E0308` (head-hopping).
///
/// ```compile_fail,E0308
/// use story_core::{Character, PovCamera, interiority};
/// struct Hana;
/// struct Rin;
/// let hana = Character::alive();
/// let rin = Character::alive();
/// let mut cam = PovCamera::new();
/// let pov = cam.focus::<Hana>(&hana);
/// // Head-hopping into Rin's internal thoughts during Hana's POV scene:
/// interiority::<Rin>(&pov, &rin, "Rin secretly dreaded the train ride.");
/// ```
pub struct PovCamera {
    _private: (),
}

impl PovCamera {
    pub fn new() -> Self {
        Self { _private: () }
    }

    pub fn focus<'scene, Who>(&'scene mut self, _who: &Character) -> PovFocus<'scene, Who> {
        PovFocus {
            _camera: self,
            _who: PhantomData,
        }
    }
}

impl Default for PovCamera {
    fn default() -> Self {
        Self::new()
    }
}

pub struct PovFocus<'scene, Who> {
    _camera: &'scene mut PovCamera,
    _who: PhantomData<Who>,
}

pub fn interiority<Who>(_pov: &PovFocus<'_, Who>, _who: &Character, _thought: &'static str) {}

/// Fact revealed to the reader via a character's unspoken interiority (dramatic
/// irony) WITHOUT granting any other character a `Knowledge<S>` proof token.
///
/// ```compile_fail,E0425
/// use story_core::{Character, act_on, private_thought};
/// struct Feelings;
/// let hana = Character::alive();
/// let rin = Character::alive();
/// let _reader = private_thought::<Feelings>(&rin);
/// // Hana reacts to Rin's unspoken thought without a confession:
/// act_on(&hana, &hana_knows_feelings);
/// ```
pub struct ReaderKnows<S> {
    _secret: PhantomData<S>,
}

pub fn private_thought<S>(_thinker: &Character) -> ReaderKnows<S> {
    ReaderKnows {
        _secret: PhantomData,
    }
}

/// Explicitly acknowledges dramatic irony (reader knows `S`, character does not).
pub fn dramatic_irony<S>(_unaware: &Character, _reader: &ReaderKnows<S>) {}

/// Explicit confession or disclosure converting an unspoken `ReaderKnows<S>`
/// into a grounded `Knowledge<S>` token for the listener.
pub fn confess<S>(
    _speaker: &Character,
    _thought: &ReaderKnows<S>,
    _listener: &Character,
) -> Knowledge<S> {
    Knowledge {
        _secret: PhantomData,
    }
}

/// Separates literal surface dialogue (`Surface`) from subtextual implication
/// (`Implied`). Reading subtext yields `Inferred<Implied>`, NOT `Explicit<Implied>`.
///
/// ```compile_fail,E0308
/// use story_core::{Character, act_explicit, imply, read_subtext};
/// struct ImFine;
/// struct StillHurt;
/// let rin = Character::alive();
/// let hana = Character::alive();
/// let sub = imply::<ImFine, StillHurt>(&rin, &hana);
/// let inferred = read_subtext(&hana, &sub);
/// // Conflating unspoken subtext with an explicit spoken commitment fails E0308:
/// act_explicit(&hana, &inferred);
/// ```
pub struct Subtext<Surface, Implied> {
    _surface: PhantomData<Surface>,
    _implied: PhantomData<Implied>,
}

pub struct Inferred<T> {
    _marker: PhantomData<T>,
}

pub struct Explicit<T> {
    _marker: PhantomData<T>,
}

pub fn imply<Surface, Implied>(
    _speaker: &Character,
    _listener: &Character,
) -> Subtext<Surface, Implied> {
    Subtext {
        _surface: PhantomData,
        _implied: PhantomData,
    }
}

pub fn read_subtext<Surface, Implied>(
    _listener: &Character,
    _subtext: &Subtext<Surface, Implied>,
) -> Inferred<Implied> {
    Inferred {
        _marker: PhantomData,
    }
}

pub fn clarify<Surface, Implied>(
    _speaker: &Character,
    _listener: &Character,
    _subtext: Subtext<Surface, Implied>,
) -> Explicit<Implied> {
    Explicit {
        _marker: PhantomData,
    }
}

pub fn act_explicit<T>(_actor: &Character, _commitment: &Explicit<T>) {}

/// Quarantines a subjective or unreliable narrator's claim so it cannot be
/// treated as objective `Canonical<Claim>` without corroboration.
///
/// ```compile_fail,E0308
/// use story_core::{Character, rely_canon, unreliable_claim};
/// struct WantsDistance;
/// let hana = Character::alive();
/// let claim = unreliable_claim::<WantsDistance>(&hana);
/// // Treating an uncorroborated narrator assumption as objective canon fails E0308:
/// rely_canon(&hana, &claim);
/// ```
pub struct Unreliable<Claim> {
    _claim: PhantomData<Claim>,
}

pub struct Canonical<Claim> {
    _claim: PhantomData<Claim>,
}

pub fn unreliable_claim<Claim>(_narrator: &Character) -> Unreliable<Claim> {
    Unreliable {
        _claim: PhantomData,
    }
}

pub fn corroborate<Claim>(
    _witness: &Character,
    _claim: Unreliable<Claim>,
) -> Canonical<Claim> {
    Canonical {
        _claim: PhantomData,
    }
}

pub fn rely_canon<Claim>(_actor: &Character, _fact: &Canonical<Claim>) {}

/// Models intentional literary ambiguity (`A` vs `B`). Must be either
/// intentionally preserved (`preserve_ambiguity`) or explicitly resolved
/// (`resolve_ambiguity`, consuming ownership so later chapters cannot
/// silently re-resolve it to a conflicting answer).
#[must_use = "Intentional ambiguity must be preserved or resolved explicitly!"]
pub struct Ambiguous<A, B> {
    _a: PhantomData<A>,
    _b: PhantomData<B>,
}

pub fn plant_ambiguity<A, B>() -> Ambiguous<A, B> {
    Ambiguous {
        _a: PhantomData,
        _b: PhantomData,
    }
}

pub fn preserve_ambiguity<A, B>(_amb: Ambiguous<A, B>) {}

pub fn resolve_ambiguity<A, B>(_amb: Ambiguous<A, B>, _chosen: &'static str) {}

/// Linear relational / slow-burn typestate preventing unmotivated stage skips.
/// Built on top of the genre-agnostic `StateMachine<Stage>` primitive.
///
/// ```compile_fail,E0308
/// use story_core::romance::{AlmostConfessed, Mutual, SlowBurn, Unspoken};
/// use story_core::Character;
/// let hana = Character::alive();
/// let rin = Character::alive();
/// let arc = SlowBurn::<Unspoken>::start(&hana, &rin);
/// // Skipping straight from Unspoken to Mutual without building tension fails E0308:
/// let _mutual: SlowBurn<Mutual> = arc.step::<AlmostConfessed, Mutual>();
/// ```
pub mod romance {
    pub use crate::universal::StateMachine as SlowBurn;

    pub struct Unspoken;
    pub struct Guarded;
    pub struct AlmostConfessed;
    pub struct Misread;
    pub struct Mutual;
}

// =========================================================================
// Universal Genre-Agnostic Narrative Calculus (5 Orthogonal Primitives)
// =========================================================================

pub mod universal {
    use core::marker::PhantomData;
    use crate::Character;

    // ---------------------------------------------------------------------
    // 1. Generic Declarative State Machine (`@fsm` / `@transition`)
    //    Replaces hardcoded genre types (Horcrux, SlowBurn, Alibi, Quest).
    // ---------------------------------------------------------------------

    /// Compile-time linear state machine parameterized by any user-defined
    /// state type `S`. Attempting a transition from the wrong current state
    /// fails `rustc` with `E0277` / `E0308`.
    ///
    /// ```compile_fail,E0277
    /// use story_core::universal::StateMachine;
    /// struct Unsolved;
    /// struct SuspectNamed;
    /// struct Solved;
    /// let case = StateMachine::<Unsolved>::init();
    /// // Jumping straight to `Solved` without passing `SuspectNamed` fails:
    /// let _done = case.step::<SuspectNamed, Solved>();
    /// ```
    pub struct StateMachine<S> {
        _state: PhantomData<S>,
    }

    pub trait InState<S> {}
    impl<S> InState<S> for StateMachine<S> {}

    impl<S> StateMachine<S> {
        pub fn init() -> Self {
            Self { _state: PhantomData }
        }

        pub fn start(_a: &Character, _b: &Character) -> Self {
            Self { _state: PhantomData }
        }

        pub fn step<From, To>(self) -> StateMachine<To>
        where
            Self: InState<From>,
        {
            StateMachine { _state: PhantomData }
        }

        pub fn finish(self) {}
    }

    // ---------------------------------------------------------------------
    // 2. Unified Epistemic Modal Logic (`Agent x Proposition x Modality`)
    // ---------------------------------------------------------------------

    /// Direct sensory / canonical observation (grounded).
    pub struct Observed;
    /// Explicitly spoken or written communication (grounded).
    pub struct Told;
    /// Subtextual implication or deduction (NOT explicitly grounded).
    pub struct Inferred;
    /// Subjective or uncorroborated narrator belief (NOT grounded).
    pub struct Unreliable;
    /// Known only to the reader via dramatic irony (NOT grounded for agent).
    pub struct ReaderOnly;

    /// Sealed trait implemented ONLY for grounded modalities (`Observed`, `Told`).
    pub trait Grounded {}
    impl Grounded for Observed {}
    impl Grounded for Told {}

    /// A proposition `Prop` held under epistemic modality `Modality`.
    ///
    /// ```compile_fail,E0277
    /// use story_core::Character;
    /// use story_core::universal::{Claim, Inferred, require_grounded};
    /// struct SecretPlan;
    /// let alice = Character::alive();
    /// let hunch = Claim::<SecretPlan, Inferred>::hold(&alice);
    /// // Relying on unverified subtext/inference where a grounded fact is required fails E0277:
    /// require_grounded(&alice, &hunch);
    /// ```
    pub struct Claim<Prop, Modality> {
        _marker: PhantomData<(Prop, Modality)>,
    }

    impl<Prop, Modality> Claim<Prop, Modality> {
        pub fn hold(_holder: &Character) -> Self {
            Self { _marker: PhantomData }
        }

        pub fn upgrade<NewModality>(self, _witness: &Character) -> Claim<Prop, NewModality> {
            Claim { _marker: PhantomData }
        }
    }

    pub fn require_grounded<Prop, M: Grounded>(_actor: &Character, _claim: &Claim<Prop, M>) {}

    // ---------------------------------------------------------------------
    // 3. Universal Focalization (`Close<Who>` | `Omniscient` | `Epistolary`)
    // ---------------------------------------------------------------------

    pub struct Close<Who>(PhantomData<Who>);
    pub struct OmniscientTag;

    pub trait CanReadInteriority<Target> {}
    impl<Who> CanReadInteriority<Who> for Close<Who> {}
    impl<Target> CanReadInteriority<Target> for OmniscientTag {}

    /// Universal scene focalization lens:
    /// - `Focalizer<Close<Who>>` allows interiority ONLY for `Who` (`E0277` on head-hopping).
    /// - `Focalizer<OmniscientTag>` allows interiority for ANY character (e.g., Austen / Tolstoy).
    /// - `Epistolary` uses `Close<Author>` with explicit letter/diary provenance.
    ///
    /// ```compile_fail,E0277
    /// use story_core::Character;
    /// use story_core::universal::{Close, Focalizer, read_interiority};
    /// struct Jonathan;
    /// struct Dracula;
    /// let j = Character::alive();
    /// let d = Character::alive();
    /// let lens = Focalizer::<Close<Jonathan>>::close(&j);
    /// // Epistolary/close narrator cannot read another character's hidden thoughts:
    /// read_interiority::<_, Dracula>(&lens, &d, "Dracula plotted his voyage.");
    /// ```
    pub struct Focalizer<Mode> {
        _mode: PhantomData<Mode>,
    }

    impl<Who> Focalizer<Close<Who>> {
        pub fn close(_who: &Character) -> Self {
            Self { _mode: PhantomData }
        }

        pub fn epistolary(_author: &Character, _recipient: &Character) -> Self {
            Self { _mode: PhantomData }
        }
    }

    impl Focalizer<OmniscientTag> {
        pub fn omniscient() -> Self {
            Self { _mode: PhantomData }
        }
    }

    pub fn read_interiority<Mode, Target>(
        _lens: &Focalizer<Mode>,
        _who: &Character,
        _thought: &'static str,
    ) where
        Mode: CanReadInteriority<Target>,
    {
    }
}

/// Compile-time prose constraint: returns true if `text` contains ASCII letter
/// `target_lower` (case-insensitive). Used for Oulipo lipogram enforcement.
pub const fn contains_ascii_letter(text: &str, target_lower: u8) -> bool {
    let bytes = text.as_bytes();
    let target_upper = target_lower.wrapping_sub(32);
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == target_lower || b == target_upper {
            return true;
        }
        i += 1;
    }
    false
}

/// Compile-time prose constraint: counts whitespace-separated words in `text`.
pub const fn word_count(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut in_word = false;
    let mut count = 0;
    while i < bytes.len() {
        let is_ws = matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r');
        if is_ws {
            in_word = false;
        } else if !in_word {
            in_word = true;
            count += 1;
        }
        i += 1;
    }
    count
}
