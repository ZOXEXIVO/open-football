# Match integrity tests

The regular engine tests run one match and inject an unexplained rebound,
a high touch by a grounded player and a non-finite velocity into a separate
test. The observer only exists in test builds of the full engine.

## Run a batch

Run from the repository root in PowerShell. Use the fast profile for full
length matches. The debug profile uses shorter periods.

```powershell
$env:MATCH_AUDIT_DIR = Join-Path (Get-Location) 'target/match-integrity'
$env:MATCH_AUDIT_FIRST = '0'
$env:MATCH_AUDIT_COUNT = '48'
cargo test --locked -p core --profile fast --lib audit_seeded_matches -- --ignored --nocapture
```

By default the batch plays fixtures 0 through 15 and prints a summary for
each. The directory is optional. When set, `fixture-N.json` contains the
seed, skill levels, counters, first two examples per failing rule and the
serialized match report. Repeating an index replaces its file. The batch
reports all failed fixture indices at the end.

To reproduce a failure, set `MATCH_AUDIT_FIRST` to its zero-based index
and `MATCH_AUDIT_COUNT` to `1`. Use the same build, features and engine
settings. The index selects both lineups, tactics, weather, pitch and
competition format. The seed alone does not specify those inputs.

## Read a report

- Each tick lasts 10 ms. The observer samples before the ball moves, after
  ball physics and after player events. It checks player and ball bounds
  during breaks too. The clock check reconciles playing time, dead time,
  added time and any extra periods.
- For open play, the observer advances an unowned ball from the same
  position, velocity and spin using the engine's flight, turf and goal
  frame equations. A departure needs a reachable player. A carried ball
  has separate checks for dribbling. Restart placement, net motion and
  celebrations are excluded from free flight.
- `contacts` counts changes explained by players across the two phases of
  a tick. `headers` counts outfield contacts above standing head reach.
  `header_entries` counts transitions to heading under high balls, even
  if the player misses. `jumps` counts departures from the ground, including
  keeper hops. These are separate counters and can differ.
- `peak` and `max_lift` are metres. `fastest` and `fastest_run` are metres
  per second. Diagnostic positions use eight horizontal units per metre
  and metres for height.
- `own_box_passes` counts passes struck in the passer's own penalty area.
  `within_box_outfield` requires two outfield players in that area at the
  kick. `within_box_defenders` counts the subset involving two backs,
  excluding holding midfielders. `within_box_defenders_completed`
  counts those delivered to the intended player.
- `across_own_goal` counts targets in the same box across the pitch's
  centre axis. `square_in_own_box` measures sideways launches with
  effectively zero longitudinal speed. `own_box_interceptions` counts
  opponents gaining the ball within two seconds before it leaves the
  area. Use the same fixture indices and build profile for comparisons.
- The result checks cover the score, shootout, participants, substitutions,
  tactics, cards, chances, physical reports and statistics. The equal and
  mismatched synthetic sides exercise different situations. The tests
  check internal consistency and physical reach. They do not establish
  league scoring rates or independently validate the aerodynamic equations.
