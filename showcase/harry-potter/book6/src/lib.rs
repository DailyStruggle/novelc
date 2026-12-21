//! # Book 6: The Half-Blood Prince
//!
//! Rust mechanisms:
//! - `#![forbid(unsafe_code)]`
//! - `UnbreakableVow` RAII drop-bomb (must be `.fulfill()`ed or Snape dies on drop!)
//! - Horcrux #2 (`Ring -> Destroyed<Ring>`)
//! - Pensieve epistemic transfer (`Knowledge<HorcruxHunt>`)
//! - Astronomy Tower borrow-checker sequence: `BodyBindCurse<'dumbledore>` drops
//!   via NLL the exact instant `avada_kedavra(dumbledore)` runs, right after
//!   Draco moves `ElderWand`.

#![forbid(unsafe_code)]

use book5_order_of_the_phoenix::{Book5Canon, TheProphecy};
use magic_core::{
    avada_kedavra, cast_body_bind, destroy_horcrux, disarm, discover, tell, BloodLifetimeTether,
    Cup, Destroyed, Diadem, Diary, ElderWand, Knowledge, Locket, Nagini, Ring, ScarFragment,
    SwordOfGryffindor, UnbreakableVow, Wizard,
};

pub struct HorcruxHunt;

pub struct Book6Canon {
    pub harry: book1_philosophers_stone::HarryPotter,
    pub ron: Wizard,
    pub hermione: Wizard,
    pub neville: Wizard,
    pub draco: Wizard,
    pub snape: Wizard,
    pub voldemort: Wizard,
    pub blood_tether: BloodLifetimeTether,
    pub harry_knows_prophecy: Knowledge<TheProphecy>,
    pub harry_knows_horcruxes: Knowledge<HorcruxHunt>,
    pub elder_wand_of_draco: ElderWand,
    pub sword: SwordOfGryffindor,
    pub destroyed_diary: Destroyed<Diary>,
    pub destroyed_ring: Destroyed<Ring>,
    pub locket: Locket,
    pub cup: Cup,
    pub diadem: Diadem,
    pub scar: ScarFragment,
    pub nagini: Nagini,
    pub log: Vec<String>,
}

pub fn play_book6(mut prev: Book5Canon) -> Book6Canon {
    // Spinner's End: Snape swears an Unbreakable Vow (RAII drop-bomb!).
    let unbreakable_vow = UnbreakableVow::swear(prev.snape.name);

    // Dumbledore destroys Marvolo Gaunt's Ring (Horcrux #2):
    let destroyed_ring = destroy_horcrux(prev.ring, "Marvolo Gaunt's Ring");

    // Pensieve lessons transfer Horcrux knowledge to Harry:
    let d_knows = discover::<HorcruxHunt>(&prev.dumbledore);
    let harry_knows_horcruxes = tell(&prev.dumbledore, &d_knows, &prev.harry.wizard);

    // Astronomy Tower: Body-Bind borrows `&dumbledore`, active ONLY while Dumbledore lives:
    let body_bind = cast_body_bind(&prev.dumbledore, &prev.harry.wizard);
    body_bind.still_holds(&prev.harry.wizard);

    // Draco disarms Dumbledore -> Elder Wand ownership MOVES to Draco:
    let elder_wand_of_draco = disarm(&prev.draco, prev.elder_wand);
    assert_eq!(elder_wand_of_draco.owner_name, "Draco Malfoy");

    // Snape consumes `dumbledore` and fulfills the Unbreakable Vow (disarming the drop-bomb):
    let _ = avada_kedavra(&prev.snape, prev.dumbledore);
    unbreakable_vow.fulfill();

    prev.log.push(
        "Book 6: Horcrux #2 (Ring) consumed; Draco moved ElderWand; Snape fulfilled UnbreakableVow drop-bomb; BodyBind dropped via RAII."
            .into(),
    );

    Book6Canon {
        harry: prev.harry,
        ron: prev.ron,
        hermione: prev.hermione,
        neville: prev.neville,
        draco: prev.draco,
        snape: prev.snape,
        voldemort: prev.voldemort,
        blood_tether: prev.blood_tether,
        harry_knows_prophecy: prev.harry_knows_prophecy,
        harry_knows_horcruxes,
        elder_wand_of_draco,
        sword: prev.sword,
        destroyed_diary: prev.destroyed_diary,
        destroyed_ring,
        locket: prev.locket,
        cup: prev.cup,
        diadem: prev.diadem,
        scar: prev.scar,
        nagini: prev.nagini,
        log: prev.log,
    }
}
