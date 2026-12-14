# Desktop reference, 14 December 2026

The original viewer at `d8e6e8bbf22e583621821614223117e7f5562242` produced release `20574cdb`. Rust 1.100.0, the locked release build, wasm-opt -Oz and gzip level 9 produced the same bytes through both hosts. The compressed Wasm SHA-256 is `978266941915f46027a0144d1c15d56f04b3429762e04e43289a9a535de8d980`. The frozen input manifest digest is `a2b3107244a9382d4a14ea17f9dbb9915128ed22ae60c061ea50dd27639657c9`.

Chrome 158.0.8127.108 ran headless with hardware rendering on Windows 11 build 26300, Ryzen 9 9950X3D and RTX 4090 via ANGLE D3D11. Each cold visit used a fresh browser, loopback HTTP, the embedded page, a 1920 × 1080 surface at scale 1, the large recording with 22 players at 1× and performance diagnostics enabled. All runs used the roomy tier, four samples and a 4096 × 4096 shadow map. Each measured 3,600 frames in 60 seconds after five seconds of warmup, then exercised pause, seeks across chunks, camera motion and a resize to 1366 × 768 and back.

| Visit | Ready ms | Peak committed Wasm bytes | Peak reported assets bytes | Median frame ms | p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Worker 1 | 9221.2 | 194510848 | 398041272 | 16.7 | 18.0 |
| Worker 3 | 9243.7 | 215941120 | 398041272 | 16.7 | 17.6 |
| Worker 5 | 9187.6 | 232259584 | 398041272 | 16.6 | 17.5 |
| **Worker median** | **9221.2** | **215941120** | **398041272** | **16.7** | **17.6** |
| Page 2 | 8978.3 | 192741376 | 398041272 | 16.7 | 17.5 |
| Page 4 | 9101.0 | 192741376 | 398041272 | 16.7 | 17.4 |
| Page 6 | 8978.0 | 192741376 | 398041272 | 16.7 | 17.3 |
| **Page median** | **8978.3** | **192741376** | **398041272** | **16.7** | **17.4** |

The module cost 7,073,566 encoded bytes and its bindings cost 19,251 bytes. Replay software including page scripts cost 7,120,348 bytes on the worker path and 7,117,207 on the page path. Both paths sustained 60 fps. The median update cost was 0.60 ms playing and 0.20 ms still. The independent WebGL allocation trace peaked at 488,222,572 bytes on each visit. It includes driver resources outside the eight reported categories and overlaps with those categories.

## Existing issues and evidence limits

- The worker prints a missing canvas diagnostic during the page focus check. It draws successfully. No session lost its context, reloaded or downgraded. Worker committed memory varied by 37,748,736 bytes. Check variation before interpreting a small difference.
- Physical handheld results are unverified. These measurements cover the desktop only.
- The [review instructions](README.md) identify the local evidence. `reference/desktop/report.json` contains the settings and per-run summaries. Visit directories retain raw allocations, presentation times, progress, browser output, transfer inventory and actions. `visuals/` holds separate deterministic captures. Repeating the opening, small ground, clips and empty case reproduced the same sampled positions, camera and events.

## Ordered native player comparisons

The native harness runs the motion passes in the order specified by the design. Its results are separate from the desktop captures. In the archived browser build, the nested recording systems ran without an explicit order. The first 40 ms step in the substitution capture repeated the preceding positions. The four incoming players were first visible at 3,042,330 ms. Sampling the recording at the advanced clock puts that frame at 3,042,290 ms. Keep both timestamps for the end-to-end review.

The original native rehearsal and the indexed squad produced identical local transforms over eight seconds of the large fixture. The 481-frame fingerprint was `85d49c45d33c190c`. With a pause and forward and backward seeks, all 399,600 joint matrices across chunks 0, 7 and 9 had zero maximum absolute error. The eight motion, contact, strike, ball, cut, facing, pause and stride reports matched per chunk after accounting for map order, harness timing and the change in what gets counted as a transform write. No joints moved in any of the 120 paused frames.

The separate roster rehearsal uses the original scales, positions, state tracks and goal reactions at 40 ms intervals. It compares every visible player by ID and every joint by limb and side. The native reference comes from the original viewer with a test-only driver in the local stadium review copy.

| Sequence | First time in ms | Frames | Joint matrices | Maximum absolute error |
|---|---:|---:|---:|---:|
| Goal | 792910 | 100 | 37000 | 0 |
| Substitution approach | 3038450 | 110 | 41540 | 0 |
| Simultaneous changes | 3042850 | 263 | 113090 | 0 |

The local `rehearsal/` directory holds decompressed chunks, `joints-*.bin`, `ordered-*.json` and the per-chunk reports. To rerun `joint_trace`, point `MATCH_REPLAY` at a chunk and `MATCH_RIG_TRACE` at its binary. For `reference_poses`, set `MATCH_POSE_DIR` to the absolute path of `rehearsal/`. Run the selected test with `cargo test --manifest-path src/match/Cargo.toml --locked --lib -- <test> --ignored --nocapture`.

The 16× report retains raw frame-to-frame differences across discontinuities. The largest jumps in chunks 7 and 9 occurred when the recording reset the stride, once and six times respectively. Across those jumps the phase differences reached 133.472° and 158.400°. From the actual start of each stride step, the maximum excess over a quarter turn was 0.000000834 radians across the three chunks, within the existing 0.00001 radian test tolerance. A separate continuous sprint fixture exercises the limit at 30, 60 and 120 fps.

## Desktop player rendering

The isolated stadium review uses four players from the large fixture. The `figures` case renders six camera and pose combinations per player at each of the full, spare and far cuts. The 72 pairs in `stadium/figures/` show the running pass, extended dive, gloves, sleeve seams and cuffs, curved printing and four strips. The largest mean absolute channel difference in the interior was 0.91 on the 0–255 scale. Shading differed on some forearms and shirt folds. The lettering followed the chest, and the garments stayed connected. The coverage shader uses the screen-space width of the alpha transition when multisampling.

In the WebGL example, both desktop paths held at most four portrait requests and arrivals combined. Six portraits attached on separate frames, including a delayed retry. The failed player's rendered image was unchanged. Corresponding page and worker images hashed identically. Each replacement released the prior face bytes, and dropping the players returned the category to zero. A new roster received no late attachment. The results in `portraits/` also record the projected-size detail counts across both hysteresis bands.
