//! # Book 5: The Order of the Phoenix
//!
//! Rust mechanisms: `#![forbid(unsafe_code)]`, `SCOPE_GROUP_DM` module visibility
//! (`mod order_of_the_phoenix`), multi-POV `std::thread::scope` + `owl_post()`
//! channel, `Sirius` consumed by the Veil (`drop`), and `Knowledge<TheProphecy>`.

#![forbid(unsafe_code)]

use book4_goblet_of_fire::Book4Canon;
use magic_core::{
    discover, owl_post, tell, BloodLifetimeTether, Cup, Destroyed, Diadem, Diary, Knowledge,
    Locket, Nagini, Ring, ScarFragment, SwordOfGryffindor, Wizard,
};

pub struct TheProphecy;

mod order_of_the_phoenix {
    pub(super) fn brief_harry_via_owl(tx: std::sync::mpsc::Sender<&'static str>) {
        let _ = tx.send("Keep your mind closed; the Ministry refuses to listen.");
    }
}

pub struct Book5Canon {
    pub harry: book1_philosophers_stone::HarryPotter,
    pub ron: Wizard,
    pub hermione: Wizard,
    pub neville: Wizard,
    pub draco: Wizard,
    pub dumbledore: Wizard,
    pub snape: Wizard,
    pub voldemort: Wizard,
    pub blood_tether: BloodLifetimeTether,
    pub harry_knows_prophecy: Knowledge<TheProphecy>,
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

pub fn play_book5(mut prev: Book4Canon) -> Book5Canon {
    let (tx, rx) = owl_post();
    let owl_msg = std::thread::scope(|s| {
        s.spawn(move || order_of_the_phoenix::brief_harry_via_owl(tx));
        let handle = s.spawn(move || rx.recv().unwrap_or(""));
        handle.join().unwrap()
    });
    assert!(!owl_msg.is_empty());

    drop(prev.sirius);

    let dumbledore_knows = discover::<TheProphecy>(&prev.dumbledore);
    let harry_knows_prophecy = tell(&prev.dumbledore, &dumbledore_knows, &prev.harry.wizard);

    prev.log.push(
        "Book 5: Order communicated via Owl channel; Sirius fell through the Veil; Prophecy transferred to Harry."
            .into(),
    );

    Book5Canon {
        harry: prev.harry,
        ron: prev.ron,
        hermione: prev.hermione,
        neville: prev.neville,
        draco: prev.draco,
        dumbledore: prev.dumbledore,
        snape: prev.snape,
        voldemort: prev.voldemort,
        blood_tether: prev.blood_tether,
        harry_knows_prophecy,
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
