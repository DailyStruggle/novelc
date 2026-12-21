use book1_philosophers_stone::play_book1;
use book2_chamber_of_secrets::play_book2;
use book3_prisoner_of_azkaban::play_book3;
use book4_goblet_of_fire::play_book4;
use book5_order_of_the_phoenix::play_book5;
use book6_half_blood_prince::play_book6;
use book7_deathly_hallows::play_book7;

fn main() {
    let epilogue = play_book7(play_book6(play_book5(play_book4(play_book3(
        play_book2(play_book1()),
    )))));

    println!("================================================================");
    println!("  HARRY POTTER IN RUST :: 7-CRATE COMPILE-VERIFIED CHRONICLE");
    println!("================================================================");
    for line in &epilogue.log {
        println!("  * {line}");
    }
    println!(
        "\nDistinct Horcrux Destruction Proofs ({}/7):",
        epilogue.destroyed_horcruxes.len()
    );
    for (i, h) in epilogue.destroyed_horcruxes.iter().enumerate() {
        println!("  {}. {h}", i + 1);
    }
    println!(
        "\nProphecy: {:?} | Holly Wand Repaired: {} | Pensieve: {} ({})",
        epilogue.outcome,
        epilogue.holly_wand_repaired,
        epilogue.princes_tale.patronus,
        epilogue.princes_tale.word
    );
    println!("All was well.");
}
