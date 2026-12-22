# Broken Non-Linear Cut (4 Segmented NLE Dataflow Violations)

<!-- @cast Alice, Bob -->

## Cut 1: Flash-Forward (Story Time 90..100 — BUG: Alice already died at Story Time 60!)

<!-- @clip flash_forward [90..100] @ Harbor -->
<!-- @focalize close: Alice -->
<!-- @present Alice -->
<!-- @speak Alice -> Bob -->
At the harbor, Alice waved to Bob from the ferry railing.

<!-- @scene_break -->

## Cut 2: Scene A (Story Time 10..25 at Kyoto Station)

<!-- @clip station_morning [10..25] @ Kyoto Station -->
<!-- @focalize close: Alice -->
<!-- @present Alice -->
<!-- @claim Alice: courier_is_loyal [unreliable] -->
<!-- @foreshadow locker_key -->
Alice glanced at the brass locker key and suspected the courier was still loyal.

<!-- @scene_break -->

## Cut 3: Overlapping Scene B (Story Time 20..30 at Osaka Studio — BUG: NLE Track Collision + Taint Flow!)

<!-- @clip studio_overlap [20..30] @ Osaka Studio -->
<!-- @focalize close: Alice -->
<!-- @present Alice -->
<!-- @rely Alice: courier_is_loyal -->
At the overlapping hour in Osaka, Alice acted on her uncorroborated suspicion as established fact.

<!-- @scene_break -->

## Cut 4: Midpoint Death (Story Time 60..65 at Iron Bridge)

<!-- @clip bridge_midpoint [60..65] @ Iron Bridge -->
<!-- @die Alice -->
On the iron bridge, Alice did not survive the fall.

<!-- @scene_break -->
