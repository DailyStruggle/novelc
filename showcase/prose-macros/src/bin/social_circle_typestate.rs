//! Demonstrates social-circle / temporal-stream typestates (`Proposed -> Agreed -> Crossed -> Repaired`)
//! and DM/channel visibility scoping (`private` vs `pub(super)` vs `pub`) enforced by `rustc`.

#![forbid(unsafe_code)]

use core::marker::PhantomData;

pub struct Proposed;
pub struct Agreed;
pub struct Crossed;
pub struct Repaired;

pub struct BoundaryContract<State> {
    pub topic: &'static str,
    _state: PhantomData<State>,
}

impl BoundaryContract<Proposed> {
    pub fn propose(topic: &'static str) -> Self {
        Self { topic, _state: PhantomData }
    }
    pub fn agree(self) -> BoundaryContract<Agreed> {
        BoundaryContract { topic: self.topic, _state: PhantomData }
    }
}

impl BoundaryContract<Agreed> {
    pub fn cross(self, _incident: &'static str) -> BoundaryContract<Crossed> {
        BoundaryContract { topic: self.topic, _state: PhantomData }
    }
}

impl BoundaryContract<Crossed> {
    pub fn repair(self, _accountability: &'static str) -> BoundaryContract<Repaired> {
        BoundaryContract { topic: self.topic, _state: PhantomData }
    }
}

mod dm_alice_bob {
    pub(super) struct PrivateConfession;
    #[allow(dead_code)]
    struct StrictlyPrivateDmSecret;

    pub fn alice_tells_bob_in_dm() -> PrivateConfession {
        let _ = StrictlyPrivateDmSecret;
        PrivateConfession
    }
}

pub mod public_channel {
    pub struct PublicAnnouncement;
}

fn main() {
    let pact = BoundaryContract::propose("disclosure_timing")
        .agree()
        .cross("hid_letter_from_partner")
        .repair("acknowledged_and_rebuilt_trust");
    let _ = pact.topic;
    let _handed_off = dm_alice_bob::alice_tells_bob_in_dm();
    let _public = public_channel::PublicAnnouncement;
    println!("Social-circle typestate and DM visibility verified cleanly.");
}
