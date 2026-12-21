//! # Book 7: The Deathly Hallows
//!
//! Rust mechanisms:
//! - `#![forbid(unsafe_code)]`
//! - Uncheatable 7-Horcrux proof tokens (`Destroyed<Diary>..Destroyed<Nagini>`)
//! - Book 2's basilisk-imbued `SwordOfGryffindor` Chekhov's Gun finally fired
//! - Pensieve reveal exposes Book 1's hidden motivation (`Always.`)
//! - `ElderWand` moves `Draco -> Harry`, proving Voldemort's fatal ownership mistake
//! - `defeat_mortal_voldemort` compiles ONLY with `AllSevenDestroyed`

#![forbid(unsafe_code)]

use book6_half_blood_prince::Book6Canon;
use magic_core::{
    avada_kedavra, defeat_mortal_voldemort, destroy_horcrux, disarm,
    prove_all_horcruxes_destroyed, ProphecyOutcome,
};

pub struct ThePrincesTale {
    pub patronus: &'static str,
    pub word: &'static str,
}

pub struct Epilogue {
    pub outcome: ProphecyOutcome,
    pub holly_wand_repaired: bool,
    pub destroyed_horcruxes: [&'static str; 7],
    pub princes_tale: ThePrincesTale,
    pub log: Vec<String>,
}

pub fn play_book7(mut prev: Book6Canon) -> Epilogue {
    let _ = (&prev.harry_knows_prophecy, &prev.harry_knows_horcruxes);
    assert!(prev.sword.basilisk_venom_imbued);

    prev.harry.holly_wand.snap();

    // Horcrux #3: Slytherin's Locket (Ron + Sword of Gryffindor)
    let destroyed_locket = destroy_horcrux(prev.locket, "Slytherin's Locket (Ron + Sword)");

    // Malfoy Manor: Harry physically disarms Draco -> Elder Wand ownership MOVES to Harry!
    let elder_wand_of_harry = disarm(&prev.harry.wizard, prev.elder_wand_of_draco);
    assert_eq!(elder_wand_of_harry.owner_name, "Harry Potter");

    // Horcrux #4: Hufflepuff's Cup (Hermione + Basilisk Fang)
    let destroyed_cup = destroy_horcrux(prev.cup, "Hufflepuff's Cup (Hermione + Fang)");

    // Horcrux #5: Ravenclaw's Diadem (Fiendfyre)
    let destroyed_diadem = destroy_horcrux(prev.diadem, "Ravenclaw's Diadem (Fiendfyre)");

    // Shrieking Shack: Snape dies; Pensieve reveals Book 1's private motivation.
    let _ = avada_kedavra(&prev.voldemort, prev.snape);
    let princes_tale = ThePrincesTale {
        patronus: "Silver Doe",
        word: "Always.",
    };

    // Forbidden Forest: Voldemort destroys Horcrux #6 (Harry's scar); Book 4's BloodLifetimeTether saves Harry.
    assert_eq!(prev.blood_tether.anchor, "Harry Potter");
    let destroyed_scar =
        destroy_horcrux(prev.scar, "Harry's Scar Fragment (Voldemort's own curse)");

    // Courtyard: Neville fires Book 2's Sword of Gryffindor to destroy Horcrux #7 (Nagini).
    let _ = (&prev.neville, &prev.sword);
    let destroyed_nagini = destroy_horcrux(prev.nagini, "Nagini (Neville + Sword of Gryffindor)");

    // Assemble the uncheatable proof that all 7 DISTINCT Horcruxes were consumed:
    let all_seven = prove_all_horcruxes_destroyed(
        prev.destroyed_diary,
        prev.destroyed_ring,
        destroyed_locket,
        destroyed_cup,
        destroyed_diadem,
        destroyed_scar,
        destroyed_nagini,
    );
    let destroyed_horcruxes = all_seven.log;

    // Great Hall Climax: ONLY compiles with `AllSevenDestroyed`!
    let outcome = defeat_mortal_voldemort(&prev.harry.wizard, prev.voldemort, all_seven);

    match outcome {
        ProphecyOutcome::HarrySurvives => {
            prev.harry.holly_wand.repair_with(&elder_wand_of_harry);
        }
        ProphecyOutcome::VoldemortSurvives => {
            unreachable!("Elder Wand refused to kill its true owner")
        }
    }

    prev.log.push(
        "Book 7: All 7 distinct Horcrux proofs verified; Snape's Pensieve ('Always.'); ElderWand moved to Harry; Voldemort defeated; holly wand repaired. All was well."
            .into(),
    );

    Epilogue {
        outcome,
        holly_wand_repaired: prev.harry.holly_wand.intact,
        destroyed_horcruxes,
        princes_tale,
        log: prev.log,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use book1_philosophers_stone::play_book1;
    use book2_chamber_of_secrets::play_book2;
    use book3_prisoner_of_azkaban::play_book3;
    use book4_goblet_of_fire::play_book4;
    use book5_order_of_the_phoenix::play_book5;
    use book6_half_blood_prince::play_book6;

    #[test]
    fn full_seven_book_saga_compiles_and_resolves_prophecy() {
        let epilogue = play_book7(play_book6(play_book5(play_book4(play_book3(
            play_book2(play_book1()),
        )))));
        assert_eq!(epilogue.outcome, ProphecyOutcome::HarrySurvives);
        assert!(epilogue.holly_wand_repaired);
        assert_eq!(epilogue.destroyed_horcruxes.len(), 7);
        assert_eq!(epilogue.princes_tale.word, "Always.");
    }
}
