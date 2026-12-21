//! # Book 2: The Chamber of Secrets
//!
//! Rust mechanisms: `Parselmouth` trait bound, `#[must_use]` `SwordOfGryffindor`
//! (imbued with basilisk venom as a 5-book Chekhov's Gun), `unsafe` dark magic
//! Horcrux quarantine, and linear consumption of `Diary -> Destroyed<Diary>`.

use book1_philosophers_stone::Book1Canon;
use magic_core::{
    dark_magic, destroy_horcrux, Cup, Destroyed, Diadem, Diary, Locket, Nagini, Parselmouth, Ring,
    ScarFragment, SwordOfGryffindor,
};

pub struct Book2Canon {
    pub harry: book1_philosophers_stone::HarryPotter,
    pub ron: magic_core::Wizard,
    pub hermione: magic_core::Wizard,
    pub neville: magic_core::Wizard,
    pub draco: magic_core::Wizard,
    pub dumbledore: magic_core::Wizard,
    pub snape: magic_core::Wizard,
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

fn open_chamber<W: Parselmouth>(speaker: &W) -> &'static str {
    speaker.speak_parseltongue()
}

pub fn play_book2(mut prev: Book1Canon) -> Book2Canon {
    let _phrase = open_chamber(&prev.harry);

    let diary_label = unsafe { dark_magic::split_soul_into_horcrux("Tom Riddle's Diary") };

    let mut sword = SwordOfGryffindor::pull_from_hat();
    sword.slay_basilisk(); // Imbues sword with basilisk venom for Book 7!

    let destroyed_diary = destroy_horcrux(prev.horcruxes.diary, diary_label);

    prev.log.push(
        "Book 2: Chamber opened via Parselmouth; Sword imbued with venom; Horcrux #1 (Diary) consumed."
            .into(),
    );

    Book2Canon {
        harry: prev.harry,
        ron: prev.ron,
        hermione: prev.hermione,
        neville: prev.neville,
        draco: prev.draco,
        dumbledore: prev.dumbledore,
        snape: prev.snape,
        elder_wand: prev.elder_wand,
        sword,
        destroyed_diary,
        ring: prev.horcruxes.ring,
        locket: prev.horcruxes.locket,
        cup: prev.horcruxes.cup,
        diadem: prev.horcruxes.diadem,
        scar: prev.horcruxes.scar,
        nagini: prev.horcruxes.nagini,
        log: prev.log,
    }
}
