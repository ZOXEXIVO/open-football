# Simulation profile

Run `cargo profile-simulation` at the repository root to profile five seasons
from 1 August 2026 through 31 July 2031. The command enables the
`profile-simulation` and `match-stub` features in a release build.
The stub generates results from squads. Dispatch times include sending
fixtures to the stub and collecting results. The match engine stays idle.

The runner adds allocation counters to the simulation profiler. Ordinary
debug and release builds omit both the simulator and match counters.
`cargo profile-match` runs an independent benchmark of the match tick loop.

## Choose a workload

| Variable | Default | Effect |
|---|---|---|
| `OF_DAYS` | Five seasons | Simulate this many days |
| `OF_DOMESTIC` | All clubs | Keep clubs and leagues for the listed country slugs |
| `RAYON_NUM_THREADS` | Rayon default | Set the number of worker threads |

All associations remain available for international play. In PowerShell,
run the following in a fresh session to select the four domestic pyramids
used in the five-season comparison.

```powershell
$env:OF_DOMESTIC = "switzerland,belgium,netherlands,portugal"
$env:RAYON_NUM_THREADS = "16"
cargo profile-simulation
```

To run the 14-day full database workload in the same session, change the settings.

```powershell
Remove-Item Env:OF_DOMESTIC
$env:OF_DAYS = "14"
$env:RAYON_NUM_THREADS = "32"
cargo profile-simulation
```

The historical measurements below used the `fast` build with LTO disabled
and line tables enabled. For the same compiler settings, use
`CARGO_PROFILE_FAST_LTO=off` and `CARGO_PROFILE_FAST_DEBUG=line-tables-only`
with `cargo run --locked --profile fast -p database --example profile-simulation --features profile-simulation,match-stub`.

## Read the report

The runner pins seed 17 and uses the normal Rayon pool. Each worker has its
own random stream, so schedules can change individual outcomes. It checks for
panicked continents and skipped days. Each `through=` line gives cumulative
counts up to the start of the named day. Timing covers daily simulation calls
and excludes generation. Requested bytes include the new size of each
reallocation and measure cumulative allocator traffic. They do not measure
resident memory.

Each annual report covers one season. Nested phases and worker stages overlap,
so adding their times or allocation counts would double count work.

* **Simulation phase** shows elapsed time and process CPU time. `Cores` is
  CPU time divided by elapsed time. Windows updates the CPU clock in coarse
  steps, so use a longer run when comparing short phases.
* **Worker stage** sums elapsed time across calls. `Sum/max` divides that
  sum by the longest call. This ratio describes how work is distributed.
* **Wall time by busy-core count** groups sampled time by CPU utilization.

The allocation columns count calls in millions and memory requested in MiB.

## Five seasons with 136 clubs and 226 associations

These runs used 16 Rayon workers on Windows with a Ryzen 9 9950X3D. They
completed all 1,826 days. Other builds ran during parts of both traces.
Wall time decreased by 7.3% overall, with three slower seasons. Treat that
timing as an observation on a shared machine.

| Season | Seconds before | Seconds after | Allocations before (M) | Allocations after (M) | Requested before (GiB) | Requested after (GiB) |
|---|---:|---:|---:|---:|---:|---:|
| 2026–27 | 100.3 | 87.4 | 1,084.1 | 538.4 | 588.8 | 255.7 |
| 2027–28 | 225.8 | 124.2 | 1,175.4 | 647.1 | 830.5 | 320.1 |
| 2028–29 | 128.2 | 138.8 | 984.5 | 606.3 | 693.3 | 310.4 |
| 2029–30 | 129.5 | 165.7 | 828.1 | 521.0 | 566.6 | 269.8 |
| 2030–31 | 101.3 | 118.9 | 812.9 | 520.2 | 531.0 | 274.5 |
| **Total** | **685.2** | **635.0** | **4,885.0** | **2,833.1** | **3,210.2** | **1,430.5** |

Allocations fell by 42.0% and requested bytes by 55.4%. Reallocations
dropped from 826.3 million to 673.8 million. The runs returned 24,098 and
24,142 match results respectively. Profiled CPU time fell from 5,664 to
5,417 seconds. Country processing took 70% of elapsed time after the changes.
World snapshots took 23%, including 15% for loan placement reviews. Committing
loan contacts in order accounted for about 3% of elapsed time.

## First 14 days with all 2,075 clubs

The full database runs used 32 Rayon workers. They ran consecutively and
returned 2,897 and 2,899 match results. Country processing averaged 22.6
busy logical processors after the changes. The whole tick averaged 19.1.

| Metric | Before | After | Reduction |
|---|---:|---:|---:|
| Daily simulation calls, total seconds | 42.67 | 40.18 | 5.8% |
| Profiled CPU seconds | 865.84 | 766.27 | 11.5% |
| Allocations (M) | 1,180.09 | 198.57 | 83.2% |
| Reallocations (M) | 68.28 | 40.25 | 41.1% |
| Requested (GiB) | 185.80 | 111.15 | 40.2% |

Worker stages attribute allocations to the thread in the scope. A nested
Rayon job can execute on a different worker. Use the process counters above
to compare total allocator traffic.

## What changed

* Loan screening now divides the playing time for up to 16 players per
  position on the stack. Larger groups use a heap buffer. Only changes to a
  lineup or a reservation invalidate the available share between fixtures.
* Each worker reuses its outfield assignment table. A depth chart scores
  each player and position once, then keeps the unassigned rows in player
  order. Daily player, team and club ticks skip discarded diagnostic reports.
* The normal country queue uses indexed Rayon work stealing. The optional
  seeded scheduler uses a concurrent FIFO and waits for earlier countries
  only when a job issues person IDs. The profiler merges worker records at
  report time. Workers register once and then record into separate buffers.
  Ordered decisions such as committing transfers remain serial.

For a control, the four-country workload ran for 14 days with one Rayon
worker. Both versions returned 146 match results and had the same call counts
in all 123 reported phases and stages. Allocations dropped from 30.92 million
to 13.91 million. The optimized run took 26.84 seconds with one worker and
3.54 seconds with 16 workers. Individual game outcomes can still differ.
