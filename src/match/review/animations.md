# Player animation review

Open `artifacts/animated-review/review.html` in the local workspace. The left side shows revision `65f487ca1`. The right side uses the revised poses. Both cameras follow the same players at the same match time. The native preview uses simplified kits, turf and shadows. The recording and clips are local, ignored files.

Use the arrow keys to step through contact. The speed control defaults to half speed.

| Clip | What to watch |
| --- | --- |
| Run signal | 108 looks back and raises the near arm while running into space. |
| First touch | 104 opens the receiving boot and draws it back before passing. |
| Carry | 106 pushes the ball ahead with the stride and catches up to it. |
| Tackle | 105 shields the ball while 208 reaches in and recovers at 47.15 s. |
| Interception | 106 adjusts his feet under pressure from 207. |
| Shot | 109 turns toward the target, transfers weight and strikes at 83.69 s. |

Most actions use player and ball tracks. A standing tackle requires a recorded `TacklingBall` event. The viewer keeps the recorded player positions, so very close challenges can still show overlapping limbs.

## Repeat the movement check

Run from `src/match` with a decompressed recording. The example uses the local clip source.

```powershell
$env:MATCH_REPLAY = (Resolve-Path ../../artifacts/animated-review/chunk.json).Path
$env:MATCH_REVIEW_DIR = (New-Item -ItemType Directory -Force ../../artifacts/animated-review/check).FullName
$env:MATCH_AT = 3000
$env:MATCH_SPAN = 90
cargo test --locked --release --lib measure_movement_review -- --ignored --nocapture
```

The check samples all 22 players at 60 fps. It flags sudden changes in joint velocity during ordinary running and standing. The thresholds are 1,500 rad/s² for hips, knees and ankles and 250 rad/s² for other joints. Each flagged joint counts once per frame. The check excludes strikes, jumps, dives and ball handling. Review those actions in the clips and contact tests.

The results below cover seconds 3 through 93 of one saved match. Slip is the horizontal speed of a boot within 2 cm of the turf on consecutive frames. The standing category includes slow steps up to 1.5 m/s.

| Measure | Before | After |
| --- | ---: | ---: |
| Flagged joint samples | 1,105 | 658 |
| Shoulders and elbows | 980 | 607 |
| Hips, knees and ankles | 58 | 19 |
| Head and trunk | 47 | 11 |
| Wrists | 20 | 21 |
| Running slip, 95th percentile | 15.16 mm/s | 14.61 mm/s |
| Standing slip, 95th percentile | 1.49 mm/s | 1.07 mm/s |
