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
