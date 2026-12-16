# Natural turf and goalmouth wear

The 16 December 2026 comparison uses the staged viewer at `cd8a5d629` (release `d25f27b6`) and the same viewer with the pitch changes (`3c5cb158`). Both replay the same recordings. The starting viewer includes the player movement changes described in [the earlier review](realism.md).

Open `artifacts/render-natural-turf-and-goalmouth-wear/review.html` locally for side-by-side frames and synchronized clips. The ignored directory also holds both builds, manifests with hashes, camera settings, traces and per-visit measurements.

The visual captures use isolated builds with fixed camera positions and playback steps. The timing runs use the [staged releases](README.md) with the normal camera and clock. The local server reused the baseline HTML and served each build’s own compressed bindings and Wasm. The embedded host test confirmed that the application served the staged files byte for byte. The host scripts and CSS were identical across builds. Only the version query parameters and loader byte count differed in the exported HTML.

## Matched WebGL views

| View | Recording time in ms | What to compare |
| --- | ---: | --- |
| Sideline | 124080 | The 1446 × 720 crop at (237, 116) reproduces the open-grass framing between midfield and the box. |
| Both goals | 5300 | The gantry is 18 m high. Compare the wear inside the posts with the smaller mark at each penalty spot. |
| Low angle and overhead | 5300 | Follow the transition from intact blades to dry stems and soil under the goal shadow. |
| Paused pan | 5300 | The camera rises from 0.5 m to 25.5 m over 50 frames. |
| Keeper | 270540–272820 / 272840 | Player 200 spills the ball, lands and gathers it. The page plays at half speed. |
| Broadcast pass | 3000–8000 | Players 108, 104 and 107 cross the mown bands at normal speed. |

The embedded worker used transverse style 6 at high upkeep, the standalone worker plain 11 at high upkeep, the standalone page longitudinal 7 at low upkeep and the embedded page default 0 at low upkeep. Each ran the keeper action and paused pan at both quality settings. The desktop rendered at 1920 × 1080 with four samples. The constrained tier rendered at 1334 × 750 with FXAA on the same desktop. Additional stills reversed the upkeep levels and covered intermediate upkeep on styles 6 and 11, warm olive 15 and cool bluegrass 14.

In the 960 × 156 strip of open grass starting at (480, 644), the average absolute green-channel difference between adjacent pixels fell by 46–54% across the 16 settings. The warm and cool fields retained their distinct colours. The broader variation crossed the straight mowing passes, and the plain field stayed unstriped.

Both goals showed separate scuffs with grass between them. The high-upkeep scuffs were fainter under the east stand shadow. At low upkeep the centres exposed matte soil, with dry stems around the edges. The paint, net shadows, boots and ball remained distinct. No new shimmer or travelling highlights were visible in the pans. A cross-check compared luminance at fixed pitch points projected into consecutive JPEG frames. The median absolute luminance change fell on every step of all eight pans. This measure includes compression and changes in viewing angle.

The 169 still pairs and 18 paired sequences contained 1,497 matching frame traces and 15,882 matching player positions. Time, lens, player detail, events, possession, contact, reception and both recorded and displayed ball positions agreed. For each of the 16 field setups on each build, the 1100 × 530 goalmouth crop was pixel-identical before and after a seek to 124080 ms and back.

All 25 updated startups had the grass colour, normal and nine-level detail map bound before the first screen draw. Only the opaque pitch used the detail map. Its 256² RGBA mip chain cost 349,524 bytes. The startup samples sometimes differed by another 108,800 bytes, the size of one kit sheet loaded on demand. After playback, pause and the final resize, the increase in `Held::Sheets` was exactly 349,524 bytes on every paired visit.

## Desktop measurements

Windows 11, Chrome 159.0.8154.59, GeForce RTX 4090, ANGLE D3D11. Each cold visit used a fresh headless browser over loopback HTTP, the same embedded page, large 22-player recording, portrait delays, style 6, full crowd, 1920 × 1080 at scale 1, four samples and a 4096² shadow map. After five seconds of warmup, the viewer played for 60 seconds at 1× and paused for six seconds. The driver sought to 794510, 3043250, 794510 and 0 ms, moved the camera for one second and resized to 1366 × 768 and back.

Each column reports the per-metric median of three visits. FPS counts scene frames per elapsed second, rounded to the nearest integer. Frame times use successive screen draws. The pause check counts redraws over the final 2.3 seconds. A logged 0.00 ms is below the diagnostic display resolution.

| Measurement | Page before | Page after | Worker before | Worker after |
| --- | ---: | ---: | ---: | ---: |
| Ready (ms) | 3,482.9 | 3,651.5 | 4,143.0 | 3,788.2 |
| Frames per second | 60 | 60 | 60 | 60 |
| Median frame (ms) | 16.7 | 16.7 | 16.7 | 16.7 |
| 95th percentile frame (ms) | 17.2 | 17.3 | 17.0 | 17.3 |
| Playing update (ms) | 0.95 | 0.90 | 1.00 | 0.80 |
| Paused update (ms) | 0.00 | 0.00 | 0.00 | 0.00 |
| Paused redraws | 0 | 0 | 0 | 0 |
| Peak committed Wasm (bytes) | 67,108,864 | 67,108,864 | 67,108,864 | 67,108,864 |
| Peak reported scene assets (bytes) | 296,995,527 | 297,345,051 | 296,995,460 | 297,344,984 |

Both paths met the desktop target. The largest increase in 95th percentile frame time was 1.8% on the worker. Page startup rose 4.8% and worker startup fell 8.6%. Peak scene bytes increased 0.12% on both paths. Cold ready time and both memory peaks were below the [pre-replacement desktop measurements](reference.md), which used Chrome 158.

The machine also ran other builds during the comparison. The raw results in `desktop.json` retain all visits, including a 517.4 ms frame on the baseline worker that lowered that visit to 59.445 fps. Treat small startup differences with caution.

**Physical handheld verification remains open.** No phone or tablet was connected. The constrained desktop captures cover appearance only. Task 4.3 still needs three matched runs of each build on the reference handheld for each supported rendering path.
