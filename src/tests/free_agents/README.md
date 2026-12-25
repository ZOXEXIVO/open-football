# Free-agent market comparison

The test starts the shipped world on 1 August 2026. A complete run advances 1,096 days to 1 August 2029. Each season ends after the 31 July tick. The second season includes leap day. The test stops on an incomplete day, continent panic, repeated registration, missing registration history or an unexplained pool exit.

## Reproducing the comparison

Run the following from the workspace root on Windows. The two executables must contain the same database, observer and unrelated changes. Build the baseline before changing recruitment and copy the executable printed by Cargo. Repeat after changing recruitment, naming the second copy `revised.exe`. The binaries, source snapshots and raw logs of this comparison live under the ignored `target/fa` directory.

```powershell
cargo test -p open_football --profile fast --features match-stub --bin open_football --no-run
# After saving the two builds in target/fa, use a fresh directory prefix for each run.
./src/tests/free_agents/run.ps1 -Executable target/fa/base.exe -Arm base
./src/tests/free_agents/run.ps1 -Executable target/fa/revised.exe -Arm revised
python src/tests/free_agents/compare.py target/fa/base-recruitment target/fa/revised-recruitment 1096
python src/tests/free_agents/compare.py profile target/fa/base-profile target/fa/revised-profile
```

For a short observer check, run the script with `-Arm smoke -Modes recruitment,control -Days 7`. Compare the two printed decision and finance hashes and the next draw. Annual recruitment reports use the same comparison command with 365 or 731 in place of 1096. For a repeat timing pair, supply a fresh prefix, use `-Modes timing,profile` and reverse the order of the binaries.

| Setting | Value |
|---|---|
| Source | `c0330eed71faedcb29721513406e604aac4b50b0` plus workspace edits |
| Toolchain | rustc 1.100.0 (0ef1bc386), x86_64-pc-windows-msvc, fast profile, match-stub |
| Machine | AMD Ryzen 9 9950X3D, 16 physical cores, 32 logical processors, 64 GiB installed |
| World | Seed 17, one generation worker, 16 match workers, recordings disabled |
| Recruitment | One global Rayon worker, 16 seeded country lanes, observation enabled, profiler off |
| Timing | 16 global Rayon workers, ordinary country processing, no observer, OF_PERFORMANCE unset |
| Profiling | Same scheduling as timing with OF_PERFORMANCE=1, counters flushed each anniversary |

### SHA-256 fingerprints

| Artifact | Digest |
|---|---|
| Shipped database | `338d6e47bf13ea24aacce4c8fd227d7ec6590e1c634ab2473f636b45de526bd9` |
| Cargo.lock | `5abb34e554e4afc1629ff2f60a4a2fccc128861267314d8ee0e2a513f5385e9b` |
| Baseline executable | `7bc42273c619a06d32e1520f4ee3d2c3eb20cba44b3c252d328ab37355563102` |
| Revised executable | `b05865506dbe2509771c3326725c92774f4e589876ea9e092a6fbcba1cb093cf` |
| Baseline source overlay | `1b5508839ce98f1e668b63fca066f09c773aa6f4f265cede2fc9767675099638` |
| Revised source overlay | `ef428005afdc5bc9569befdeea82d2c0b87a0ae682e7812737dd2a4ddeacbd6f` |

The overlay hashes cover the sorted changed and new source files at build time, concatenating each repository-relative path with forward slashes and its raw contents. The same in-progress country processing, academy release and international settlement work was present in both builds.

## How to read the results

The opening cohort includes all 4,184 unattached players. Each later entry starts a distinct spell on the day the player reaches the pool. International buyers can see him on the following day. Unknown release dates stay unknown. A zero-fee transfer only counts after pool registration and confirmation in the buying country's history. Domestic moves before the sweep and pre-contracts are excluded.

The first offer is a concrete direct proposal or the start of personal terms. Repeated offers by the same club count once per spell in the bidder totals. The events file preserves buyer, day, wage, role, duration and route. The initial obstacle is the first available daily market explanation. A zero public level means there was no measured public performance at entry. The open-session assessment is used only in the free-agent market.

Each horizon uses spells with enough calendar follow-up for that comparison. Subtract the denominator from the cohort size for the incomplete count. Waits are medians among players who reached the stated event. First-team usage counts competitive appearances and minutes at the signing club before any subsequent pool entry. Late signings have less opportunity to play. The matched later comparison pairs player ID and entry day, so different release dates do not constitute a match.

The timing run measures only simulation ticks. It samples resident memory on day one, weekly and at each anniversary. Whole-run rates and percentiles use all individual ticks. Profiler readings use summed CPU time divided by summed wall time. The six wall-time buckets are below 2, 2–4, 4–8, 8–16, 16–24 and at least 24 busy cores. Worker-stage totals and slowest items measure workload and imbalance. Only the phase samples measure the observed parallel width. Ordinary scheduling can change subsequent draws.
