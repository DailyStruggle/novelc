#![forbid(unsafe_code)]
#![deny(unused_variables)]
#![deny(dead_code)]

use story_macro::chapter;

fn main() {
    chapter! {
        Cast: Harry, Ron, Neville, Draco, Dumbledore, Voldemort.
        Secret: the Horcrux in Gringotts.
        Suspects: Quirrell, Snape, Malfoy.

        Foreshadow the Sword of Gryffindor.
        Foreshadow the Red Herring Locket.

        Dumbledore held the Elder Wand.
        Dumbledore discovered the Horcrux in Gringotts.
        Dumbledore told Harry about the Horcrux in Gringotts.
        Harry told Ron about the Horcrux in Gringotts.

        Dumbledore bound Harry with the Body Bind.
        Body Bind still held Harry.

        Draco disarmed Dumbledore of the Elder Wand.
        Dumbledore died.

        Harry disarmed Draco of the Elder Wand.
        Harry used the Elder Wand.

        Ron acted on the Horcrux in Gringotts.
        Neville fired the Sword of Gryffindor.
        Dismiss the Red Herring Locket.

        Voldemort spoke to Harry.

        Resolve suspects: Quirrell => guilty, Snape => innocent, Malfoy => coerced.
    }
    println!("chapter! macro compiled cleanly: 0 continuity, lifetime, epistemic, or Chekhov's Gun errors.");
}
