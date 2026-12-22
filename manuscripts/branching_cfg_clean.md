# Branching Harbor Choice (Clean CFG + Must-Reach Dataflow Join)

<!-- @cast Hana, Rin -->

## Setup Clip (Shared Entry Basic Block)

<!-- @clip intro_station [10..20] @ Kyoto Station -->
<!-- @focalize close: Hana -->
<!-- @hold Hana: train_pass -->
<!-- @claim Hana: rin_left_a_note [observed] -->
<!-- @foreshadow reunion_bell -->
<!-- @branch harbor_choice: take_ferry | stay_in_kyoto -->
At the fork in the concourse, Hana faced two mutually exclusive paths.

<!-- @scene_break -->

## Branch A: Take the Ferry (Story Time 50..60 @ Harbor; Mutually Exclusive with Branch B)

<!-- @clip take_ferry [50..60] @ Harbor -->
<!-- @focalize close: Hana -->
<!-- @present Hana -->
<!-- @hold Hana: brass_key -->
<!-- @claim Hana: harbor_is_safe [told] -->
On the ferry pier, the harbor master handed Hana a brass key and confirmed the crossing was clear.

<!-- @scene_break -->

## Branch B: Stay in Kyoto (Story Time 50..60 @ Kyoto Station; Overlapping Story Time Allowed Across Exclusive Branches)

<!-- @clip stay_in_kyoto [50..60] @ Kyoto Station -->
<!-- @focalize close: Hana -->
<!-- @present Hana -->
<!-- @hold Hana: brass_key -->
<!-- @claim Hana: harbor_is_safe [observed] -->
Staying at the station, Hana found the spare brass key at the ticket counter and saw the harbor signal turn green.

<!-- @scene_break -->

## Post-Merge Epilogue (Must-Reach Join: Both Branches Guarantee `brass_key` & `harbor_is_safe`!)

<!-- @clip epilogue_merge [80..90] @ Conservatory -->
<!-- @merge harbor_choice -->
<!-- @focalize close: Hana -->
<!-- @use Hana: brass_key -->
<!-- @rely Hana: harbor_is_safe -->
<!-- @fire Hana -> reunion_bell -->
Whichever path Hana took, she arrived at the conservatory holding the brass key and knowing the harbor was safe as the reunion bell rang.

<!-- @scene_break -->
