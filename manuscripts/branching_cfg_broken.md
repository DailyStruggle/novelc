# Broken Branching CFG (Must-Reach / May-Be-Dead Dataflow Violations After Merge)

<!-- @cast Hana, Rin -->

## Setup Clip

<!-- @clip intro_station [10..20] @ Kyoto Station -->
<!-- @focalize close: Hana -->
<!-- @branch harbor_choice: take_ferry | stay_in_kyoto -->
At the fork in the concourse, the story splits into two mutually exclusive branches.

<!-- @scene_break -->

## Branch A: Take the Ferry (Acquires `brass_key` and `harbor_is_safe`, but Rin dies!)

<!-- @clip take_ferry [50..60] @ Harbor -->
<!-- @focalize close: Hana -->
<!-- @hold Hana: brass_key -->
<!-- @claim Hana: harbor_is_safe [observed] -->
<!-- @die Rin -->
In the storm at the harbor, Hana retrieved the brass key, but Rin was lost to the tide.

<!-- @scene_break -->

## Branch B: Stay in Kyoto (Rin survives, but Hana NEVER acquires `brass_key` or `harbor_is_safe`!)

<!-- @clip stay_in_kyoto [50..60] @ Kyoto Station -->
<!-- @focalize close: Hana -->
<!-- @present Hana -->
<!-- @present Rin -->
Staying at the station, both Hana and Rin waited out the storm safely without visiting the harbor.

<!-- @scene_break -->

## Post-Merge Epilogue (BUG: Uses `brass_key`, relies on `harbor_is_safe`, AND has Rin speak unconditionally!)

<!-- @clip epilogue_merge [80..90] @ Conservatory -->
<!-- @merge harbor_choice -->
<!-- @focalize close: Hana -->
<!-- @use Hana: brass_key -->
<!-- @rely Hana: harbor_is_safe -->
<!-- @speak Rin -> Hana -->
Back at the conservatory, Hana unlocked the door with the brass key while Rin spoke beside her.

<!-- @scene_break -->
