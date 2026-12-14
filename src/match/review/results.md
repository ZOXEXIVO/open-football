# Desktop replay comparison

Measured on 14 December 2026. **Physical handheld results remain unverified.** The desktop handheld override checks the crowd policy and sizing logic only. It supplies no measurements for device memory, mobile frame rate, touch ergonomics or thermal behavior.

## Matched builds

| | Saved release | Direct WebGL2 |
| --- | --- | --- |
| Viewer version | `20574cdb` | `370a46ce` |
| Base revision | `d8e6e8bbf22e583621821614223117e7f5562242` | `1562cf601e0492a1de852a28fa5833b7f4019c06` |
| Compressed Wasm SHA-256 | `978266941915f46027a0144d1c15d56f04b3429762e04e43289a9a535de8d980` | `1ad932a92c87b6e9347684de65674530af577e9aac6d607c41b85c76d9b47076` |
| Wasm after decompression, bytes | 21,756,478 | 2,161,560 |

The two base commits have the same Git tree. Each `build.json` records the working files by hash, including changes outside the base revision. Rust 1.100.0 compiled the locked release for `wasm32-unknown-unknown` with SIMD. Both builds used wasm-opt -Oz and gzip level 9. Separate staging, the web asset handler and the running development host returned identical viewer files within each build. The frozen manifest SHA-256 is `a2b3107244a9382d4a14ea17f9dbb9915128ed22ae60c061ea50dd27639657c9`.

Chrome 158.0.8127.108 ran headless on Windows 11 build 26300, Ryzen 9 9950X3D, RTX 4090, ANGLE D3D11. Each visit used a new browser and the embedded match page over loopback HTTP. The worker path transferred the canvas. The page path disabled transfer before navigation. Both used the same 22-player recording, portrait delays, broadcast camera, 1× playback, 1920 × 1080 at scale 1, four samples and a 4096 × 4096 sun shadow map. The scene used the default desktop detail selection and crowd.

## Encoded replay software

| Bytes per cold visit | Saved | WebGL2 |
| --- | ---: | ---: |
| Wasm | 7,073,566 | 1,008,629 |
| Bindings | 19,251 | 11,807 |
| Rendering host | 14,011 | 14,830 |
| Compile worker | 2,221 | 2,221 |
| Inline viewer scripts | 8,158 | 8,016 |
| Render worker, worker path only | 3,141 | 3,476 |
| **Page total** | **7,117,207** | **1,045,503** |
| **Worker total** | **7,120,348** | **1,048,979** |

The module shrank by 85.7%. Total replay software shrank by 85.3% on each path. The inventory includes calls made after ready. Recordings, player portraits, fixture data and the surrounding site are excluded. Inline scripts are measured separately at the same compression level. The comparison rejected a test case that shifted the saved bytes into a deferred script.

The separate repeat-visit test measured 2,331.2 ms on the page and 2,383.6 ms in the worker. Neither repeat transferred replay software again. The same test on the archived release fetched its 7,073,566-byte module again on both paths. That existing cache failure is recorded separately in `reference/warm.json`. These single visits are excluded from the cold medians.

## Cold visits

Ready starts at navigation and ends after the first complete view and the settling interval. Presentation timing starts five seconds later. Each visit then pauses, seeks to the goal, the substitution, the goal again and the start, flies the camera and resizes to 1366 × 768 and back. The two memory peaks cover the entire visit through those actions. The [original per-run data](reference.md) uses the same protocol.

| Visit | Ready ms | Committed Wasm peak, bytes | Held peak, bytes | Frames | fps | Median ms | p95 ms | Worst ms | Update playing / still, ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Worker 1 | 2766.0 | 67,108,864 | 296,928,315 | 3,599 | 60 | 16.7 | 17.2 | 33.6 | 0.50 / 0.00 |
| Worker 3 | 2738.9 | 67,108,864 | 296,928,315 | 3,600 | 60 | 16.7 | 17.2 | 17.8 | 0.50 / 0.00 |
| Worker 5 | 2800.5 | 67,108,864 | 296,928,315 | 3,595 | 60 | 16.7 | 17.2 | 33.6 | 0.50 / 0.00 |
| Page 2 | 2803.8 | 67,108,864 | 296,928,322 | 3,600 | 60 | 16.7 | 17.2 | 17.8 | 0.50 / 0.00 |
| Page 4 | 2838.3 | 67,108,864 | 296,928,322 | 3,600 | 60 | 16.7 | 17.2 | 18.0 | 0.60 / 0.00 |
| Page 6 | 2783.1 | 67,108,864 | 296,928,322 | 3,600 | 60 | 16.7 | 17.2 | 18.6 | 0.50 / 0.00 |

| Three-run median | Page saved | Page WebGL2 | Worker saved | Worker WebGL2 |
| --- | ---: | ---: | ---: | ---: |
| Ready, ms | 8978.3 | 2803.8 | 9221.2 | 2766.0 |
| Committed Wasm peak, bytes | 192,741,376 | 67,108,864 | 215,941,120 | 67,108,864 |
| Held peak, bytes | 398,041,272 | 296,928,322 | 398,041,272 | 296,928,315 |
| WebGL allocation peak, bytes | 488,222,572 | 268,575,744 | 488,222,572 | 269,518,944 |
| Frames per second | 60 | 60 | 60 | 60 |
| Frame median, ms | 16.7 | 16.7 | 16.7 | 16.7 |
| Frame p95, ms | 17.4 | 17.2 | 17.6 | 17.2 |
| Playing update, ms | 0.60 | 0.50 | 0.60 | 0.50 |
| Still update, ms | 0.20 | 0.00 | 0.20 | 0.00 |

Median ready time fell by 68.8% on the page and 70.0% in the worker. Peak committed Wasm fell by 65.2% and 68.9% respectively. The held peak fell by 25.4% on both paths. Each result clears the original 10% startup and memory limits. Median and p95 frame times stay within the 5% allowance. Still update work stays below a third of playing work.

Across the six visits, Wasm instantiation ended 583 to 655 ms after navigation. All four program links started by 677 ms. The first canvas presentation came at 2465 to 2557 ms, followed by the squad progress signal at 2484 to 2577 ms. The raw traces record shader link calls, scene construction, uploads, presentation and ready separately.

No path lost a context, reloaded, lowered quality or linked another graphics program after ready. Update timing is logged to 0.01 ms. A displayed 0.00 means the measured median is below that resolution. The worst single frame appears in the table alongside the median and p95. The frame-rate comparison rounds the measured frames per elapsed second to the nearest whole number.

The reference exposed eight counters in linear memory. Its manifest pins their offset to the old module. The replacement exposes those categories and the high-water mark directly. Both are sampled on graphics changes and presentation and verified against the ready notification. The WebGL trace accounts independently for buffers, textures and attachments. It overlaps the other categories and must stay separate. The viewer also charges two four-byte canvas planes and the recording. The peak is the highest simultaneous total across the visit.

| Held category at the first worker ready event, bytes | Saved | WebGL2 |
| --- | ---: | ---: |
| Crowd | 118,216,704 | 36,451,392 |
| Ground | 23,258,736 | 19,194,860 |
| Sheets | 19,239,360 | 20,476,352 |
| Squad | 30,367,112 | 30,403,432 |
| Faces | 4,632,232 | 4,632,232 |
| Stage | 116,121,600 | 99,565,568 |
| Recording | 8,329,664 | 8,329,664 |
| Shadows | 67,108,864 | 67,108,864 |
| **Simultaneous total** | **387,274,272** | **286,162,364** |

Shared spectator geometry retains all 18,042 spectators in the large fixture. The stage includes a reusable full-resolution caption texture costing 8,294,400 bytes at 1080p. It allows linear blending without redrawing the paused stadium. The initial 64 MiB reservation was retained. No visit required linear memory growth on this desktop. The browser checks compare the live allocation total with the ready bill at the same instant. Later samples include portrait replacement and resizing.

## Visual and interaction review

The visual probe copies the release sources after verifying their hashes, then adds a controlled clock and end-of-frame trace. Both browser paths use the same 40 ms steps and events. The output pairs put the archived viewer on the left. The full set covers 662 samples per path across nine sequences. The raw images and component differences retain the original timing. The page and worker traces and still hashes matched on all nine sequences. The development harness also repeated the opening on both paths and the small, clipped and empty scenes on the page. There are 63 paired stills, 20 paired clips and 23 trace comparisons.

- **Opening, small ground and empty pitch.** The flight sequence keeps the pitch lines, turf wear, board lettering and stands in view. The notice has a dark background where it crosses the halfway line.
- **Lineup and substitution.** Sleeves and shirt printing follow the players through the face pass, touchline shot and return to broadcast. The two cameras select the same detail at equivalent positions. Individual lit pixels and glyph placement can differ. The first probe allowed real time to advance the idle animation while players assembled. That introduced a 1.7 cm wrist difference between paths. Freezing the lineup clock until the first commanded step removed it. The original measurements remain in `final/initial-lineup/`.
- **Goal and full time.** The keeper's dive, moving net, supporters, score flash and final 3–2 card were visible on both paths. The fixed camera and close-up [stadium and player checks](reference.md) cover net movement, garment seams, shirt printing and portraits separately.
- **Clip transition.** At 799,510 ms the next step jumps to 1,134,180 ms. The archived shot remains at the previous goal, then sweeps across the field. The ordered frame switches to the new location under the cut fade and keeps the controls visible. This follows the playback rule for skipped time.
- **Clock and position differences.** The original browser sampled some transforms before advancing the playhead. The new viewer samples the advanced time. In the substitution approach four incoming players appear at 3,042,290 ms, one 40 ms step before the old picture. The ordinary same-index roster comparison therefore fails here. The fixed-offset check keeps every raw playhead, step and event comparison and verifies the next reference shot against the actual ball, camera, lens, player positions and detail ranks. The raw comparison reports each timing difference. Camera differences at changes of shot can be large in the unshifted data.
- **Ordered replay.** Driving both native rehearsals in the prescribed order produced zero maximum component error in 191,630 joint matrices over 473 samples, with maximum camera error below 0.000002. All 60 lineup camera samples also matched within that tolerance.

## Host behavior and checks

Both hosts ran six playback checks on each of the two rendering paths. Uncapped playback ranged from 59.67 to 60.02 fps and the 24 fps option ranged from 23.93 to 24.29 fps in these short checks. The longest observed loader repaint gap in the uncapped checks was 216 ms on the page and 17 ms in the worker. After a resize and a distant scrub, returning to kickoff and clicking Richter tightened the shot and showed the focus ring. The reset control restored the original lens. The paused checks saw no stadium redraws during the 2.3-second still interval.

The 16 lifecycle checks cover unavailable graphics contexts, failed shader links, context loss and history restoration. The host checks also exercise fallback before transfer, failure after transfer, serial linking, no recording and a disabled squad. The final native suite passed 518 viewer tests, four builder tests, 328 web tests and 13 structure checks. The Wasm library passed Clippy. Both workspace builds and the standalone development host built with staging enabled. The standalone development host still prints its existing lint and unused-dependency warnings.

## Saved measurements and rollback

The local evidence lives under `artifacts/replace-bevy-replay-renderer`. The two staged manifests are `reference/build.json` and `final/build.json`. Their `desktop/` folders hold the three runs per path, browser logs, phase times, allocation samples, raw presentation timestamps and per-asset inventories. The directory `final/pairs/` holds stills, clips and trace reports. The separate `final-probe/` and corrected `lineup-probe/` were used only for captures. The clock correction affects lineup assembly alone.

All 16 recording checks passed. Both browser paths opened the large, small, clipped and empty fixtures on both releases. See `final/recordings/` for screenshots, requested recording URLs and response hashes. Rollback uses the complete archived page, host scripts, bindings and Wasm together. The same fixture manifest supplies both releases. No data migration or runtime renderer switch is required.
