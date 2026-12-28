# Goal netting

## Rectangular goals

On 28 December 2026 we replayed a fresh match with both rear corners raised from 1.15 m to crossbar height (2.44 m). The goal remains 1.9 m deep. The side edges stay level while the cords sag slightly between the supports.

Open `artifacts/wasm-broadcast-c88b41b8/goal-net.html` locally to compare the same finish from two angles, before contact and through recoil. The stills pair `6e27e77b` and `391d01ef` with the same player animation. The seven-second TV clip uses `107fc21f`, the build verified against the web host. The captures and recordings are ignored by Git.

In Chrome at 60 frames per second, the shot at 1080370 ms moved the back, sides and roof. The first mesh update arrived on frame 208 of the clip starting at 1077000 ms. The last arrived on frame 293. A separate shot at 859710 ms crossed outside the post and curved behind it. Checking the crossing point reduced net position uploads on that miss from 21 to zero.

## Connected net

On 21 December 2026 the [staged viewer](README.md) at release `97479019` was compared with the stronger ripple in `c75b091b`. Open `artifacts/improve-wasm-goal-netting/motion.html` locally for synchronized playback of three stadium angles and seven match clips. The ten-second video in `connected/whole-net.mp4` under that directory shows two angles at one-third speed. The captures and builds are local and ignored by Git.

Watch the far corner and the cord running across the back of the roof. The ball first pushes a pocket into the back. The pull spreads along the joined cords, the sides bow, then the whole net swings back past its hanging position. The posts, bar, ground line and two rear suspension points stay fixed. The rest of the seams move with the fabric.

### Driven shot in the stadium example

We measured displacement along the length of the pitch from the resting positions in the WebGL buffers. The same 60 fps sequence ran at full and reduced detail. The contact patch reaches its deepest point at frame 114. Measurements below cover frames 123 through 199, after the ball comes free.

| Measurement | Previous | Connected |
| --- | ---: | ---: |
| Most back vertices over 5 cm from rest at once, out of 1,449 | 79 (5.5%) | 1,150 (79.4%) |
| Outward and return travel at the centre of one side | 0 / 0 cm | +13.1 / −8.6 cm |
| Outward and return travel at the centre of the other side | 0 / 0 cm | +14.0 / −8.4 cm |
| Outward and return travel at the centre of the roof | 0 / 0 cm | +35.9 / −17.3 cm |

On the return swing at frame 142, 65% of the back was still more than 5 cm from rest. All four faces regained their resting positions by frame 196. Both detail settings produced identical vertex positions. Revisiting 121, 114, 106 and 166 out of order reproduced all four panel checksums, using the settled net for the pre-impact frame.

### Match replay

We compared 65 steps of 30 ms for each of the seven shots listed below on both the full-detail page and the reduced-detail worker. The angled shot at 3095900 ms now pulls the rear seam with it, so the two faces continue to cup the ball as it passes the resting corner. The net stays still on both misses. The recording still determines the ball path.

All 910 camera matrices matched and the largest difference in displayed ball position was under 0.004 mm. The scoreboard crop matched exactly in all goal frames. The wide miss on the worker differed by at most three levels out of 255 per colour channel. Each goal played one net sound per pass. Neither miss triggered a sound. The net upload counts and depth measurements repeated across all 490 steps after seeking. Pausing produced no further net writes.

### Desktop cost during motion

In the 1280 × 720 WebGL stadium example on the desktop GPU, each build ran one warmup pass and five measured passes. Each pass sampled frames 112 through 195 for a total of 420 frames per detail setting. Both builds maintained 60 fps with a 16.9 ms 95th percentile frame interval. Median time in the JavaScript call to draw the scene rose from 0.7 to 1.0 ms at full detail and from 0.7 to 0.9 ms at reduced detail. This measures the cost of submitting the scene, excluding later GPU work. No physical handheld was connected.

## Earlier weave and ripple comparison

On 21 December 2026 the [staged viewer](README.md) at `0491467cc` (release `82ceba24`) was compared with the goal netting changes (`fa410efa`). Open `artifacts/improve-wasm-goal-netting/review.html` locally for synchronized before and after frames. The same directory contains a nine-second comparison video in `netting.mp4` and the builds, camera settings, traces and per-visit measurements. It is ignored by Git.

### Matched stadium views

The WebGL example used the large fixture’s venue and a 1280 × 720 canvas. Each build ran the same sequence at full and reduced detail on the desktop GPU. The close camera was at (57.6, 1.22, −1.7) looking at (53, 1.05, 0.2).

| View | Frames at each detail setting | What to look for |
| --- | --- | --- |
| Behind the goal | 100–199 at 60 fps | The ball first deflects the back at 112, reaches maximum depth at 114 and rolls away. Compare the nearest crossings with the ones farther across the back. |
| Side, oblique, front and opposite end | 10 frames per view | Look through the side and back together, then follow the slope down from the bar. |
| Moving camera at each end | 80 frames per goal with the ball held at 100 | Move around the corner from behind the back, then pull out to a wide view. Both builds used identical view matrices. |

The old texture placed four openings inside each 12 cm repeat. The new weave has 60 openings across the 7.25 m back. Near the camera, the strands have lighter centres and the crossing is slightly thicker. The gaps stay clear through two layers, so the ball is visible even as the mesh bends. The roof dips between its supports and the back bows out a little. The base stays on the grass.

The first version of the edging used thin cylinders. They left bright, broken lines during the reduced-detail pullback. Sampling a single cord from the filtered texture kept the joins continuous up close and softened them along with the rest of the weave at distance. Neither final pan showed the earlier dots or conspicuous moving bands.

Revisiting 121, 114 and 166 out of order reproduced the same back-panel vertex buffer checksums at each detail setting. The checksum returned to the resting value at 187 and stayed there through 199, matching the rewind to 106. All four repeated reduced-detail images matched pixel for pixel. At full detail only 106 differed, by at most four levels per colour channel.

### Stronger ripple

The follow-up release `c75b091b` increases wave amplitude by 20%. The slow-motion comparison is in `ripple/oscillations.mp4` under the same local directory. From frame 123 after the ball came free, the largest measured displacement from rest rose from 6.04 cm to 7.25 cm at both detail settings. The pocket reached the same depth at 114 and the net returned to rest at 187 in both builds. The replay and performance tables below describe the initial comparison.

### Earlier replay checks

The comparison used 65 frames at 30 ms intervals for each of seven clips on both paths. The page used full detail and the worker used the handheld override on the same desktop. Both captured at 1280 × 720. The first four clips below use the large recording. The last three replace the ball track with a controlled path and set the matching goal list.

| Shot | Reference time (ms) | First net upload relative to reference | Observation |
| --- | ---: | ---: | --- |
| Driven finish | 794510 | +120 ms | The back responds low down after the goal line crossing. |
| Low finish at the other end | 1139180 | +120 ms | The pocket follows the ball along the ground. |
| High finish | 2086150 | 0 ms | The sloping roof yields, recoils and settles. |
| Angled finish | 3095900 | +90 ms | Both adjoining panels respond. The rear corner limitation is described below. |
| Soft roll | 1139180 | +450 ms | The shallower indentation appears later and remains as the ball rests. |
| Outside a post | 794510 | None | Neither goal moves. |
| Over the crossbar | 1139180 | None | Neither goal moves. |

The two releases agreed on the camera matrices for all 910 pairs. Displayed ball coordinates agreed exactly during net movement and to within 0.0005 mm across the whole comparison. After a seek, the largest difference from the first pass was 0.008 mm during a kick, also present in the baseline. The updated net upload counts and maximum absolute x coordinates matched on all 490 repeated steps. No net writes occurred while paused.

The score display agreed across both builds. The 240 × 48 scoreboard crop matched exactly in all goal frames. The wide miss on the worker showed a maximum difference of three out of 255 per colour channel. A Web Audio probe counted one net sound per goal on the first pass and one more on replay. Neither miss triggered a sound.

**Previous rear corner limitation.** In the angled finish the recording puts the ball up to 39 cm past the back and 25 cm past the side simultaneously. From 3095990 to 3096530 ms the centre is outside the post limit. The earlier implementation held the rear seam in place, so the ball appeared detached until it returned within the post limit. The connected net addresses this case.

### Earlier desktop measurements

Windows 11, Chrome 159.0.8154.113, GeForce RTX 4090, ANGLE D3D11. Each cold visit opened a fresh browser on loopback HTTP. The large fixture used all 22 players, full crowd, field style 6, default broadcast camera, 1920 × 1080 at scale 1, four samples and a 4096² shadow map. After five seconds of warmup, playback ran for 60 seconds at 1×. The pause lasted six seconds. The driver counted redraws over the last 2.3 seconds, sought to 794510, 3043250, 794510 and 0 ms, moved the camera and resized to 1366 × 768 and back.

The host scripts matched byte for byte. The updated compressed Wasm grew from 1,044,875 to 1,046,930 bytes. The two page exports used different site stylesheets due to unrelated changes to player pages. The full playback runs used each release’s own export. Other builds ran on the same machine during some visits.

Each entry is the per-metric median of three visits. FPS is the number of scene frames per elapsed second, rounded to the nearest integer. A logged 0.00 ms is below the display resolution.

| Measurement | Page before | Page after | Worker before | Worker after |
| --- | ---: | ---: | ---: | ---: |
| Ready (ms) | 2,821.6 | 2,974.2 | 2,991.4 | 3,345.4 |
| Frames per second | 60 | 60 | 60 | 60 |
| Median frame (ms) | 16.7 | 16.7 | 16.7 | 16.7 |
| 95th percentile frame (ms) | 17.2 | 17.6 | 17.1 | 17.4 |
| Playing update (ms) | 0.70 | 0.70 | 0.70 | 0.70 |
| Paused update (ms) | 0.00 | 0.00 | 0.00 | 0.00 |
| Paused redraws | 0 | 0 | 0 | 0 |
| Peak committed Wasm (bytes) | 67,108,864 | 67,108,864 | 67,108,864 | 67,108,864 |
| Peak reported scene assets (bytes) | 297,334,347 | 297,637,451 | 297,334,280 | 297,637,384 |

Both paths met the 60 fps target. The largest increase in 95th percentile frame time was 2.3%, below the 5% limit. The peak reported scene assets grew by 303,104 bytes (0.10%) on each path, within the 10% allowance. Paused updates cost less than a third of playing updates.

The page took 5.4% longer to open. The worker took 11.8% longer, exceeding the 10% budget in this series. The slowest worker visit reached ready at 4,913.7 ms and spent 3,238 ms before the first viewer progress event.

#### Cold starts with identical page assets

A second series held the original HTML, stylesheet and host scripts fixed and varied only the compressed Wasm and its bindings. Each path used three cold visits per build, alternating which release opened first within a pair.

| Path | Median before (ms) | Median after (ms) | Change |
| --- | ---: | ---: | ---: |
| Page | 2,907.9 | 2,888.1 | −0.7% |
| Worker | 3,254.8 | 3,110.6 | −4.4% |

Both paths met the 10% startup limit in this series. The earlier worker slowdown did not repeat. The two series do not isolate a cause for the difference. Raw results are in `filtered/desktop.json` and `filtered/cold/summary.json` under the local comparison directory.

**Physical handheld measurements remain open.** No phone or tablet was connected. The reduced desktop captures check appearance only. The reference handheld still needs three visits per build on each supported path to check the 30 fps target, frame times, startup, memory and paused work.
