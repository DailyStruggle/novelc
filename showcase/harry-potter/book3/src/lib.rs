//! # Book 3: The Prisoner of Azkaban
//!
//! Rust mechanisms: `#![forbid(unsafe_code)]`, Time-Turner borrow discipline
//! (non-overlapping `&mut` borrows via NLL so Past-Harry and Future-Harry never
//! trigger `E0499`), and `From` identity resolution (`Scabbers` -> `PeterPettigrew`).

#![forbid(unsafe_code)]

use book2_chamber_of_secrets::Book2Canon;
use magic_core::{
    Cup, Destroyed, Diadem, Diary, Locket, Nagini, Ring, ScarFragment, SwordOfGryffindor, Wizard,
};

pub struct Scabbers;
pub struct PeterPettigrew {
    pub escaped: bool,
}

impl From<Scabbers> for PeterPettigrew {
    fn from(_rat: Scabbers) -> Self {
        Self { escaped: true }
    }
}

pub struct Book3Canon {
    pub harry: book1_philosophers_stone::HarryPotter,
    pub ron: Wizard,
    pub hermione: Wizard,
    pub neville: Wizard,
    pub draco: Wizard,
    pub dumbledore: Wizard,
    pub snape: Wizard,
    pub sirius: Wizard,
    pub pettigrew: PeterPettigrew,
    pub elder_wand: magic_core::ElderWand,
    pub sword: SwordOfGryffindor,
    pub destroyed_diary: Destroyed<Diary>,
    pub ring: Ring,
    pub locket: Locket,
    pub cup: Cup,
    pub diadem: Diadem,
    pub scar: ScarFragment,
    pub nagini: Nagini,
    pub log: Vec<String>,
}

pub fn play_book3(mut prev: Book2Canon) -> Book3Canon {
    let scabbers = Scabbers;
    let pettigrew: PeterPettigrew = scabbers.into();
    let sirius = Wizard::new("Sirius Black");

    // Time-Turner: sequential non-overlapping `&mut` borrows satisfy borrowck (no E0499 UB!):
    {
        let mut past_harry = prev.harry.wizard.enter_scene("Black Lake (Past)");
        let _ = past_harry.act("collapsed under Dementors");
    }
    {
        let mut future_harry = prev.harry.wizard.enter_scene("Black Lake (Time-Turner)");
        let _ = future_harry.act("casts stag Patronus & frees Sirius on Buckbeak");
    }

    prev.log.push(
        "Book 3: Scabbers -> Pettigrew revealed; Time-Turner loop avoided &mut aliasing UB; Sirius escaped."
            .into(),
    );

    Book3Canon {
        harry: prev.harry,
        ron: prev.ron,
        hermione: prev.hermione,
        neville: prev.neville,
        draco: prev.draco,
        dumbledore: prev.dumbledore,
        snape: prev.snape,
        sirius,
        pettigrew,
        elder_wand: prev.elder_wand,
        sword: prev.sword,
        destroyed_diary: prev.destroyed_diary,
        ring: prev.ring,
        locket: prev.locket,
        cup: prev.cup,
        diadem: prev.diadem,
        scar: prev.scar,
        nagini: prev.nagini,
        log: prev.log,
    }
}
