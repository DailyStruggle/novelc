//! # Book 4: The Goblet of Fire
//!
//! Rust mechanisms: compile-time `const AGE >= 17` Age Line (`enter_goblet_of_fire`),
//! `unsafe` Confundus bypass for 14-year-old Harry, `Task1 -> Task2 -> Task3 -> Completed`
//! `TriwizardContract` typestate, and `unsafe` graveyard resurrection returning
//! `BloodLifetimeTether`.

use book3_prisoner_of_azkaban::Book3Canon;
use magic_core::{
    avada_kedavra, dark_magic, enter_goblet_of_fire, BloodLifetimeTether, Cup, Destroyed, Diadem,
    Diary, Locket, Nagini, Ring, ScarFragment, SwordOfGryffindor, Wizard,
};

pub struct Book4Canon {
    pub harry: book1_philosophers_stone::HarryPotter,
    pub ron: Wizard,
    pub hermione: Wizard,
    pub neville: Wizard,
    pub draco: Wizard,
    pub dumbledore: Wizard,
    pub snape: Wizard,
    pub sirius: Wizard,
    pub voldemort: Wizard,
    pub blood_tether: BloodLifetimeTether,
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

pub fn play_book4(mut prev: Book3Canon) -> Book4Canon {
    let cedric = Wizard::new("Cedric Diggory");

    // Cedric (17) passes the compile-time const Age Line and completes all 3 tasks:
    let cedric_done = enter_goblet_of_fire::<17>(&cedric)
        .complete_dragon_task()
        .complete_lake_task()
        .touch_triwizard_cup();

    // Harry (14) could only enter via `unsafe` Confundus dark magic, then completes all 3 tasks:
    let harry_done = unsafe { dark_magic::confund_goblet_for_fourth_school(&prev.harry.wizard) }
        .complete_dragon_task()
        .complete_lake_task()
        .touch_triwizard_cup();
    let _ = (cedric_done.champion, harry_done.champion);

    assert!(prev.pettigrew.escaped);
    let (voldemort, blood_tether) =
        unsafe { dark_magic::graveyard_resurrection(&prev.harry.wizard) };

    let _ = avada_kedavra(&voldemort, cedric);

    prev.log.push(
        "Book 4: Const Age Line bypassed via unsafe Confundus; all 3 Triwizard tasks completed; Cedric consumed; Voldemort reborn with BloodLifetimeTether."
            .into(),
    );

    Book4Canon {
        harry: prev.harry,
        ron: prev.ron,
        hermione: prev.hermione,
        neville: prev.neville,
        draco: prev.draco,
        dumbledore: prev.dumbledore,
        snape: prev.snape,
        sirius: prev.sirius,
        voldemort,
        blood_tether,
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
