//! # Book 1: The Philosopher's Stone
//!
//! Rust mechanisms: `#![forbid(unsafe_code)]`, ownership of `PhilosophersStone`,
//! exhaustive `House` sorting, `Result`-gated `MirrorOfErised`, and **private
//! spoiler boundaries** (Snape's true allegiance is non-`pub` and cannot be
//! imported by Books 2–6).
//!
//! ## Spoiler Boundary Check (`E0603`)
//! ```compile_fail,E0603
//! use book1_philosophers_stone::SnapeLovesLily;
//! let _ = SnapeLovesLily;
//! ```

#![forbid(unsafe_code)]

use magic_core::{
    ElderWand, HollyWand, House, Intent, MirrorOfErised, Parselmouth, UnbrokenHorcruxes, Wizard,
};

/// PRIVATE TWIST: Unreachable from Books 2–6 (`E0603`) until Pensieve reveal in Book 7.
#[allow(dead_code)]
struct SnapeLovesLily;

pub struct HarryPotter {
    pub wizard: Wizard,
    pub holly_wand: HollyWand,
}

impl Parselmouth for HarryPotter {
    fn speak_parseltongue(&self) -> &'static str {
        "Open."
    }
}

pub struct Book1Canon {
    pub harry: HarryPotter,
    pub ron: Wizard,
    pub hermione: Wizard,
    pub neville: Wizard,
    pub draco: Wizard,
    pub dumbledore: Wizard,
    pub snape: Wizard,
    pub elder_wand: ElderWand,
    pub horcruxes: UnbrokenHorcruxes,
    pub log: Vec<String>,
}

pub fn play_book1() -> Book1Canon {
    let mut log = Vec::new();
    let mut harry_w = Wizard::new("Harry Potter");
    let mut ron = Wizard::new("Ron Weasley");
    let mut hermione = Wizard::new("Hermione Granger");
    let mut neville = Wizard::new("Neville Longbottom");
    let mut draco = Wizard::new("Draco Malfoy");
    let dumbledore = Wizard::new("Albus Dumbledore");
    let snape = Wizard::new("Severus Snape");
    let quirrell = Wizard::new("Quirinus Quirrell");

    assert_eq!(harry_w.sort("brave"), House::Gryffindor);
    ron.sort("brave");
    hermione.sort("brave");
    neville.sort("brave");
    assert_eq!(draco.sort("ambitious"), House::Slytherin);

    let holly_wand = HollyWand::choose_wizard();
    let elder_wand = ElderWand::forge(&dumbledore);

    let mut mirror = MirrorOfErised::hide_stone();
    assert!(mirror.look(Intent::SeizeForImmortality).is_err());
    let stone = mirror
        .look(Intent::FindWithoutUsing)
        .expect("Harry wanted to find the Stone, not use it");

    drop(quirrell);
    drop(stone);

    log.push("Book 1: Sorted into Gryffindor; Mirror yielded Stone; Stone destroyed.".into());

    Book1Canon {
        harry: HarryPotter {
            wizard: harry_w,
            holly_wand,
        },
        ron,
        hermione,
        neville,
        draco,
        dumbledore,
        snape,
        elder_wand,
        horcruxes: UnbrokenHorcruxes::forge(),
        log,
    }
}
