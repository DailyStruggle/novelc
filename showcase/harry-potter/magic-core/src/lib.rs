//! # `magic-core`: The Laws of Magic as Rust's Type System
//!
//! Every canon violation below is a verified `compile_fail` doctest. Run
//! `cargo test --workspace --doc -- --show-output` to see `rustc` reject each plot hole:
//!
//! ## Plot Hole 1: Stealing the Elder Wand from the wrong owner (`E0382`)
//! ```compile_fail,E0382
//! use magic_core::{ElderWand, Wizard, disarm};
//! let dumbledore = Wizard::new("Dumbledore");
//! let draco = Wizard::new("Draco");
//! let voldemort = Wizard::new("Voldemort");
//! let wand_of_dumbledore = ElderWand::forge(&dumbledore);
//! let _wand_of_draco = disarm(&draco, wand_of_dumbledore);
//! // Voldemort tries to claim allegiance from Dumbledore after Draco already moved it:
//! let _wand_of_voldemort = disarm(&voldemort, wand_of_dumbledore);
//! ```
//!
//! ## Plot Hole 2: Body-Bind curse outliving Dumbledore's death (`E0505`)
//! ```compile_fail,E0505
//! use magic_core::{Wizard, avada_kedavra, cast_body_bind};
//! let dumbledore = Wizard::new("Dumbledore");
//! let harry = Wizard::new("Harry");
//! let snape = Wizard::new("Snape");
//! let curse = cast_body_bind(&dumbledore, &harry);
//! avada_kedavra(&snape, dumbledore);
//! curse.still_holds(&harry);
//! ```
//!
//! ## Plot Hole 3: Naive Time-Turner mutable bilocation (`E0499`)
//! ```compile_fail,E0499
//! use magic_core::Wizard;
//! let mut harry = Wizard::new("Harry");
//! let mut past = harry.enter_scene("Hospital Wing");
//! let mut future = harry.enter_scene("Forbidden Forest");
//! past.act("watching");
//! future.act("casting Patronus");
//! ```
//!
//! ## Plot Hole 4: Cheating Horcrux destruction by destroying the Diary twice (`E0382`)
//! ```compile_fail,E0382
//! use magic_core::{UnbrokenHorcruxes, destroy_horcrux};
//! let h = UnbrokenHorcruxes::forge();
//! let _first = destroy_horcrux(h.diary, "Tom Riddle's Diary");
//! let _cheat = destroy_horcrux(h.diary, "Destroying the Diary a second time");
//! ```
//!
//! ## Plot Hole 5: Killing Voldemort while Nagini is still alive (`E0308`)
//! ```compile_fail,E0308
//! use magic_core::{UnbrokenHorcruxes, destroy_horcrux, prove_all_horcruxes_destroyed};
//! let h = UnbrokenHorcruxes::forge();
//! let d1 = destroy_horcrux(h.diary, "Diary");
//! let d2 = destroy_horcrux(h.ring, "Ring");
//! let d3 = destroy_horcrux(h.locket, "Locket");
//! let d4 = destroy_horcrux(h.cup, "Cup");
//! let d5 = destroy_horcrux(h.diadem, "Diadem");
//! let d6 = destroy_horcrux(h.scar, "Scar");
//! // Forgot to destroy Nagini -- tries passing `h.nagini` instead of `Destroyed<Nagini>`:
//! let _ = prove_all_horcruxes_destroyed(d1, d2, d3, d4, d5, d6, h.nagini);
//! ```
//!
//! ## Plot Hole 6: Age Line bypass with const generics (`E0080`)
//! ```compile_fail
//! use magic_core::{Wizard, enter_goblet_of_fire};
//! let fred = Wizard::new("Fred Weasley");
//! let _ = enter_goblet_of_fire::<16>(&fred);
//! ```
//!
//! ## Plot Hole 7: Skipping Triwizard tasks straight to the cup (`E0599`)
//! ```compile_fail,E0599
//! use magic_core::{Wizard, enter_goblet_of_fire};
//! let cedric = Wizard::new("Cedric");
//! let contract = enter_goblet_of_fire::<17>(&cedric);
//! // Cannot touch the Triwizard Cup before completing Task 1 and Task 2:
//! let _ = contract.touch_triwizard_cup();
//! ```

#![deny(unsafe_code)]

use core::marker::PhantomData;
use std::sync::mpsc::{self, Receiver, Sender};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum House {
    Gryffindor,
    Slytherin,
    Ravenclaw,
    Hufflepuff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    FindWithoutUsing,
    SeizeForImmortality,
}

/// Exhaustive Prophecy: "Neither can live while the other survives."
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProphecyOutcome {
    HarrySurvives,
    VoldemortSurvives,
}

/// Non-Copy, non-Clone living wizard. Dying consumes ownership by value.
#[derive(Debug)]
pub struct Wizard {
    pub name: &'static str,
    pub house: Option<House>,
}

impl Wizard {
    pub fn new(name: &'static str) -> Self {
        Self { name, house: None }
    }

    pub fn sort(&mut self, trait_tag: &str) -> House {
        let house = match trait_tag {
            "brave" => House::Gryffindor,
            "ambitious" => House::Slytherin,
            "wise" => House::Ravenclaw,
            _ => House::Hufflepuff,
        };
        self.house = Some(house);
        house
    }

    /// Exclusive physical presence (`&mut self`): prevents simultaneous mutable bilocation.
    pub fn enter_scene(&mut self, location: &'static str) -> ScenePresence<'_> {
        ScenePresence {
            who: self,
            location,
        }
    }
}

pub struct ScenePresence<'a> {
    who: &'a mut Wizard,
    pub location: &'static str,
}

impl<'a> ScenePresence<'a> {
    pub fn act(&mut self, beat: &'static str) -> String {
        format!("{} @ {}: {}", self.who.name, self.location, beat)
    }
}

/// Trait required to open the Chamber of Secrets.
pub trait Parselmouth {
    fn speak_parseltongue(&self) -> &'static str;
}

/// A unique wand whose allegiance moves strictly on disarming (`!Copy`, `!Clone`).
#[derive(Debug)]
pub struct ElderWand {
    pub owner_name: &'static str,
}

impl ElderWand {
    pub fn forge(owner: &Wizard) -> Self {
        Self {
            owner_name: owner.name,
        }
    }
}

pub fn disarm(winner: &Wizard, mut wand: ElderWand) -> ElderWand {
    wand.owner_name = winner.name;
    wand
}

#[derive(Debug)]
pub struct HollyWand {
    pub intact: bool,
}

impl HollyWand {
    pub fn choose_wizard() -> Self {
        Self { intact: true }
    }

    pub fn snap(&mut self) {
        self.intact = false;
    }

    pub fn repair_with(&mut self, _elder: &ElderWand) {
        self.intact = true;
    }
}

/// Unique Philosopher's Stone (`!Copy`, `!Clone`).
#[derive(Debug)]
pub struct PhilosophersStone {
    _private: (),
}

pub struct MirrorOfErised {
    stone: Option<PhilosophersStone>,
}

impl MirrorOfErised {
    pub fn hide_stone() -> Self {
        Self {
            stone: Some(PhilosophersStone { _private: () }),
        }
    }

    pub fn look(&mut self, intent: Intent) -> Result<PhilosophersStone, &'static str> {
        match intent {
            Intent::FindWithoutUsing => self.stone.take().ok_or("Stone already claimed"),
            Intent::SeizeForImmortality => Err("The Mirror only shows you holding it, never gives it"),
        }
    }
}

/// Spell lifetime bound to `'caster`. Drops automatically when `'caster` dies.
pub struct BodyBindCurse<'caster> {
    _caster: &'caster Wizard,
}

impl<'caster> BodyBindCurse<'caster> {
    pub fn still_holds(&self, _target: &Wizard) {}
}

pub fn cast_body_bind<'c>(caster: &'c Wizard, _target: &Wizard) -> BodyBindCurse<'c> {
    BodyBindCurse { _caster: caster }
}

/// Consumes a living wizard by value.
pub fn avada_kedavra(_caster: &Wizard, victim: Wizard) -> String {
    format!("Avada Kedavra consumed {}", victim.name)
}

/// RAII Drop-Bomb: breaking an Unbreakable Vow (dropping it without calling
/// `.fulfill()`) kills the binder via panic!
#[must_use = "An Unbreakable Vow must be fulfilled or the binder dies on drop"]
pub struct UnbreakableVow {
    pub binder: &'static str,
    fulfilled: bool,
}

impl UnbreakableVow {
    pub fn swear(binder: &'static str) -> Self {
        Self {
            binder,
            fulfilled: false,
        }
    }

    pub fn fulfill(mut self) {
        self.fulfilled = true;
    }
}

impl Drop for UnbreakableVow {
    fn drop(&mut self) {
        if !self.fulfilled {
            panic!("Unbreakable Vow broken: {} died!", self.binder);
        }
    }
}

/// Chekhov's Gun: must be drawn/used before the saga concludes.
#[must_use = "Chekhov's Gun was planted but never fired!"]
#[derive(Debug)]
pub struct SwordOfGryffindor {
    pub basilisk_venom_imbued: bool,
}

impl SwordOfGryffindor {
    pub fn pull_from_hat() -> Self {
        Self {
            basilisk_venom_imbued: false,
        }
    }

    pub fn slay_basilisk(&mut self) {
        self.basilisk_venom_imbued = true;
    }
}

// =========================================================================
// UNCHEATABLE 7-HORCRUX PROOF TOKENS
// Each Horcrux is a distinct non-Copy, non-Clone type. You cannot destroy
// the Diary 7 times -- every specific Horcrux must be individually consumed.
// =========================================================================

pub struct Diary {
    _private: (),
}
pub struct Ring {
    _private: (),
}
pub struct Locket {
    _private: (),
}
pub struct Cup {
    _private: (),
}
pub struct Diadem {
    _private: (),
}
pub struct ScarFragment {
    _private: (),
}
pub struct Nagini {
    _private: (),
}

pub struct UnbrokenHorcruxes {
    pub diary: Diary,
    pub ring: Ring,
    pub locket: Locket,
    pub cup: Cup,
    pub diadem: Diadem,
    pub scar: ScarFragment,
    pub nagini: Nagini,
}

impl UnbrokenHorcruxes {
    pub fn forge() -> Self {
        Self {
            diary: Diary { _private: () },
            ring: Ring { _private: () },
            locket: Locket { _private: () },
            cup: Cup { _private: () },
            diadem: Diadem { _private: () },
            scar: ScarFragment { _private: () },
            nagini: Nagini { _private: () },
        }
    }
}

#[must_use = "Horcrux destruction proof must be presented to make Voldemort mortal"]
pub struct Destroyed<H> {
    pub description: &'static str,
    _horcrux: PhantomData<H>,
}

pub fn destroy_horcrux<H>(_horcrux: H, description: &'static str) -> Destroyed<H> {
    Destroyed {
        description,
        _horcrux: PhantomData,
    }
}

/// Only constructible once ALL SEVEN distinct Horcrux destruction proofs exist.
pub struct AllSevenDestroyed {
    pub log: [&'static str; 7],
}

pub fn prove_all_horcruxes_destroyed(
    d1: Destroyed<Diary>,
    d2: Destroyed<Ring>,
    d3: Destroyed<Locket>,
    d4: Destroyed<Cup>,
    d5: Destroyed<Diadem>,
    d6: Destroyed<ScarFragment>,
    d7: Destroyed<Nagini>,
) -> AllSevenDestroyed {
    AllSevenDestroyed {
        log: [
            d1.description,
            d2.description,
            d3.description,
            d4.description,
            d5.description,
            d6.description,
            d7.description,
        ],
    }
}

/// Only compiles when `AllSevenDestroyed` proves every distinct Horcrux is gone!
pub fn defeat_mortal_voldemort(
    _winner: &Wizard,
    voldemort: Wizard,
    _proof: AllSevenDestroyed,
) -> ProphecyOutcome {
    let _ = voldemort;
    ProphecyOutcome::HarrySurvives
}

// =========================================================================
// TRIWIZARD CONTRACT TYPESTATE (Task1 -> Task2 -> Task3 -> Completed)
// =========================================================================

pub struct Task1Dragon;
pub struct Task2BlackLake;
pub struct Task3Maze;
pub struct CompletedTournament;

#[must_use = "Entering the Goblet of Fire creates a binding magical contract"]
pub struct TriwizardContract<Stage> {
    pub champion: &'static str,
    _stage: PhantomData<Stage>,
}

impl TriwizardContract<Task1Dragon> {
    pub fn complete_dragon_task(self) -> TriwizardContract<Task2BlackLake> {
        TriwizardContract {
            champion: self.champion,
            _stage: PhantomData,
        }
    }
}

impl TriwizardContract<Task2BlackLake> {
    pub fn complete_lake_task(self) -> TriwizardContract<Task3Maze> {
        TriwizardContract {
            champion: self.champion,
            _stage: PhantomData,
        }
    }
}

impl TriwizardContract<Task3Maze> {
    pub fn touch_triwizard_cup(self) -> TriwizardContract<CompletedTournament> {
        TriwizardContract {
            champion: self.champion,
            _stage: PhantomData,
        }
    }
}

/// Const-generic Age Line enforced at compile time!
pub fn enter_goblet_of_fire<const AGE: u8>(wizard: &Wizard) -> TriwizardContract<Task1Dragon> {
    const {
        assert!(AGE >= 17, "Age Line rejected underage wizard (must be >= 17)");
    }
    TriwizardContract {
        champion: wizard.name,
        _stage: PhantomData,
    }
}

/// Zero-sized epistemic witness token proving a wizard knows secret `S`.
pub struct Knowledge<S> {
    _secret: PhantomData<S>,
}

pub fn discover<S>(_who: &Wizard) -> Knowledge<S> {
    Knowledge {
        _secret: PhantomData,
    }
}

pub fn tell<S>(_from: &Wizard, _proof: &Knowledge<S>, _to: &Wizard) -> Knowledge<S> {
    Knowledge {
        _secret: PhantomData,
    }
}

/// Blood protection lifetime tether created when Voldemort takes Harry's blood in Book 4.
#[derive(Debug)]
pub struct BloodLifetimeTether {
    pub anchor: &'static str,
}

/// Owl Post channel for concurrent POV threads.
pub fn owl_post() -> (Sender<&'static str>, Receiver<&'static str>) {
    mpsc::channel()
}

/// Dark magic / plot-rule violations live strictly inside `unsafe` blocks!
#[allow(unsafe_code)]
pub mod dark_magic {
    use core::marker::PhantomData;

    use super::{BloodLifetimeTether, Task1Dragon, TriwizardContract, Wizard};

    /// # Safety
    /// Splitting a `!Clone` soul violates single-owner safety and risks creating
    /// an accidental 7th Horcrux raw pointer inside a living infant.
    pub unsafe fn split_soul_into_horcrux(vessel: &'static str) -> &'static str {
        vessel
    }

    /// # Safety
    /// Confunding the Goblet of Fire bypasses the compile-time `AGE >= 17` const check.
    pub unsafe fn confund_goblet_for_fourth_school(
        wizard: &Wizard,
    ) -> TriwizardContract<Task1Dragon> {
        TriwizardContract {
            champion: wizard.name,
            _stage: PhantomData,
        }
    }

    /// # Safety
    /// Rebuilding Voldemort's body with Harry's blood creates an unintended lifetime tether.
    pub unsafe fn graveyard_resurrection(harry: &Wizard) -> (Wizard, BloodLifetimeTether) {
        (
            Wizard::new("Lord Voldemort"),
            BloodLifetimeTether { anchor: harry.name },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "Unbreakable Vow broken")]
    fn dropping_unfulfilled_unbreakable_vow_kills_binder() {
        let _vow = UnbreakableVow::swear("Severus Snape");
    }

    #[test]
    fn fulfilling_unbreakable_vow_disarms_drop_bomb() {
        let vow = UnbreakableVow::swear("Severus Snape");
        vow.fulfill();
    }
}
