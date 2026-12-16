# Match movement and pitch review

Measured on 16 December 2026 against the starting viewer at `dcd8be2fe741`. Both versions used the same recordings. The starting worktree already contained changes outside the viewer. This comparison uses saved playback data and makes no assumptions about a newly simulated match.

## Matched playback

Open `artifacts/improve-match-visualization-realism/review.html` in the local workspace to step through the paired clips. The media, camera driver, logs and measurement scripts live alongside it in the ignored review directory. The captures use the [embedded and standalone host steps](README.md).

For repeatable camera comparisons, isolated copies of both viewer builds accepted fixed time steps and lens positions. Each frame recorded the time, last event, player positions and detail levels, camera matrix, raw and displayed ball, possession, contact and reception. The production builds used for the desktop measurements had no camera or clock override.

| WebGL view | Recorded time in ms | What to watch |
| --- | --- | --- |
| Broadcast | 3000–8000 | Pass from 108 through 104 to 107 |
| Run | 3770–5410 / 5430 | Opposite arm drive and wrist reversal on 209 |
| First touch and reverse angle | 4900–6660 | 104 receives, changes direction and plays the ball. The reverse view covers the foreground crossing by 209. |
| Keeper | 270540–272820 / 272840 | 200 spills at 270930, opens the free arm, lands at 271130 and gathers at 272100 |
| Paused pitch pan | 5300 | 50 camera positions from 0.5 m at the goalmouth to 25.5 m above the field |

The embedded and standalone hosts each ran on the worker at 1× and the page at 0.5×. The worker used transverse style 6 and plain style 11 at high upkeep. Page runs used longitudinal style 7 and default style 0 at low upkeep. The runner and reverse angle used the embedded worker and standalone page. Where two end times are given, the second is for slow motion. The pitch stayed paused throughout the pan. All views were 1920 × 1080 at four samples. The native captures also compared the run, turn and reception at 1× and 0.5× and the keeper from three directions at 1× and 0.25×.

Across 20 paired WebGL sequences, the 1,814 frame pairs contained 32,684 matching player positions. Camera matrices, detail levels, playhead times, event data, possession, contact and reception matched. Raw ball positions matched throughout. All 833 free-ball and 114 held-ball pictures had identical displayed positions. In 95 of the 867 frames with the ball following a player's foot, the existing drawing correction followed the changed pose by up to 5.92 mm.

After two seconds of warm-up, the largest local rotation differences from 60 fps at 1× were 6.220° at the shoulder, 3.800° at the elbow and 1.633° at the wrist. The five-player fixture sampled both arms at 30, 60 and 120 fps and 0.25×, 0.5×, 1× and 2×. No sampled frame required a stride-cap exclusion. Mirrored deflections kept their recorded side and met the 5 cm glove tolerance. The escape variant showed no second gather.

The overhead dump covered the default and all twenty home fields. The shared mesh edges matched on both tiers. The moving views showed straight cuts, visible short tufts and fixed paint and wear, with no visible traveling bands or grid at distance. The plain field kept its grain without alternating bands.

## Desktop measurements

Windows, Chrome 159.0.8154.59, GeForce RTX 4090, ANGLE D3D11. Each cold visit used a fresh headless browser over loopback HTTP, the same large 22-player fixture and portrait delays, the embedded page at 1920 × 1080, the full crowd, four samples and a 4096² shadow map. Each visit warmed up for five seconds and played for 60 seconds at 1×. It then paused for six seconds, sought to 794510, 3043250, 794510 and 0 ms, moved the camera for one second and resized to 1366 × 768 and back.

The table reports per-metric medians from three cold visits per build and path. Frame timing uses successive screen draws. Frame rate counts rendered scene frames per elapsed second, rounded to the nearest whole number. The pause check counts scene redraws over the last 2.3 seconds of the pause. A logged update of 0.00 ms is below the diagnostic display resolution.

| Measurement | Page before | Page after | Worker before | Worker after |
| --- | ---: | ---: | ---: | ---: |
| Ready (ms) | 3,018.0 | 2,815.3 | 3,146.6 | 2,809.5 |
| Frames per second | 60 | 60 | 60 | 60 |
| Median frame (ms) | 16.7 | 16.7 | 16.7 | 16.7 |
| 95th percentile frame (ms) | 17.1 | 17.2 | 17.3 | 17.2 |
| Playing update (ms) | 0.50 | 0.50 | 0.60 | 0.50 |
| Still update (ms) | 0.00 | 0.00 | 0.00 | 0.00 |
| Still scene redraws | 0 | 0 | 0 | 0 |
| Peak committed Wasm (bytes) | 67,108,864 | 67,108,864 | 67,108,864 | 67,108,864 |
| Peak held assets (bytes) | 296,928,319 | 296,928,319 | 296,928,252 | 296,928,252 |

Both paths met the 60 fps target. Frame medians were unchanged and the largest p95 increase was 0.1 ms, within 5%. Median startup fell by 6.7% on the page and 10.7% in the worker. Neither memory peak increased. Startup and both memory peaks were also below the [pre-replacement desktop measurements](reference.md), which used Chrome 158. All still updates stayed below one third of the playing cost.

**Physical handheld measurements were unavailable.** No physical handheld was connected. The desktop results establish no mobile frame rate, startup or memory result.

## Follow-up on player movement and anatomy

The second comparison starts at `cd8a5d629`. Open `artifacts/player-movement/review.html` locally for synchronized before and after clips with frame stepping. The running turn starts at 26100 ms on player 101, the sprint at 12800 ms on 209 and the reception at 4580 ms on 104. A separate controlled drill moves the ball around a stationary player to isolate the pivot. The final clip shows the updated players from the match camera.

All 494 WebGL frame pairs matched on time, camera, detail level, events, possession, recorded ball position and the 8,948 visible player positions. The viewer adjusts the displayed ball to meet the animated boot. The largest change to that correction was 57 cm during a carry and 8 cm around a reception with no active carrier. The replay data stayed unchanged.

The existing `measure_movement_review` test sampled the same 22-player recording from 3000 to 27000 ms at 60 fps. Slip measures horizontal speed between consecutive frames with a sole below 2 cm. The two versions have different contact counts because the timing of the stride changed.

| Measurement | Before | After |
| --- | ---: | ---: |
| Joint acceleration samples above the review thresholds | 727 | 245 |
| Shoulder samples above threshold | 544 | 183 |
| Knee samples above threshold | 0 | 9 |
| Running slip, 95th percentile | 5.87 cm/s | 1.21 cm/s |
| Standing slip, 95th percentile | 1.46 cm/s | 0.54 cm/s |

The cadence fixture kept joint differences within 5.71° across the twelve playback combinations above. The separate support test measured at most 1.54 cm of drift over 3,080 held soles. A 60-second run of the production viewer on each desktop rendering path averaged 60 fps, with 95th percentile frame times of 17.2 ms on the worker and 17.1 ms on the page. Both stopped redrawing when paused. These are single desktop runs.
