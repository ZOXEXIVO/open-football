# Broadcast pace review

The viewer now uses the original side camera shown in the “Before” clips. The “After” measurements below include the experimental camera and describe that comparison only.

Open `artifacts/wasm-broadcast-c88b41b8/review.html` in the local workspace. The clips show a wing run from 0:03 and a goal sequence from 37:18. Press Space to pause, use the arrows to step one frame at a time, or press B to switch versions. Each clip uses the same recording, 60 Hz timestamps, test kits and names in both WASM builds. The recordings, logs and videos are local, ignored files.

## Why play looked slow

The original 1× clock already followed real time. At a 2 m/s jog, the old animation covered roughly 93 cm per step. The recovering leg hung in the air and the camera moved along the pitch with 80% of the action. That left little movement relative to the frame, especially when tracking a runner.

The new forward jog uses about 72 cm per step at that pace. The feet still advance by distance travelled. The camera moves along the pitch with 12% of the action, pans into continuous passes and adjusts the lens for the wings. It gives the goalkeeper and runners more room on a cross. A placement or gap in the recording stops the camera from looking ahead.

## Measurements

On 28 December 2026 both builds used one new match generated with `dev_match record 14 14`. The baseline includes the local animation work present before these changes. I compared 17,970 frames from the opening five minutes at 1600 × 900. Each row below uses matching outfield players and timestamps.

| Median | Before | After |
| --- | ---: | ---: |
| Forward jog at 1.7–2.1 m/s | 2.09 steps/s | 2.61 steps/s |
| Forward jog at 2.1–2.5 m/s | 2.34 steps/s | 2.94 steps/s |
| Sprint at 5.7–7.2 m/s | 4.23 steps/s | 4.23 steps/s |
| Movement on screen near the ball | 77.4 px/s | 118.2 px/s |

Cadence uses the change in stride phase during steady forward movement. Screen speed includes the camera pan. It covers 29,548 pairs of samples visible in both views, within 8 m of the ball and moving at 1.5–9 m/s. All 395,340 player positions on the pitch matched. The ball follows the same recorded track. Its drawn position can change when a boot or glove meets it.

A separate 30 Hz check followed the full match ball track at ten combinations of speed and viewport, from 0.5× to 16×. The ball stayed inside the screen margins in every sampled in-play frame. Narrow screens prioritize keeping the ball visible over showing the full goal.

In desktop Chrome on a GeForce RTX 4090, the page and worker each replayed 36.09 seconds of recorded events in 36.06 seconds, with a median 60 fps. These timings exclude loading and the team introductions. Older recordings were outside this comparison.

## Watching a match

During normal 1× desktop play the controls fade after three seconds of inactivity and the clock moves to the score panel. Moving the pointer brings the controls back. All players on the pitch keep their floating surnames in external views, even when the controls fade. Player POV hides surnames for both teams. Touch input, manual camera control, other speeds and diagnostic modes keep the controls available. The development viewer keeps its state labels when enabled.

Run the viewer tests from `src/match` with `cargo test --locked --release --lib`. The [embedding checks](README.md#verify-the-embedded-viewer) compare the release files with the files served by the web host.
