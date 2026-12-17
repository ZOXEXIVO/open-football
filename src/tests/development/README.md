# Player skill development census

See [the calibration and season results](results.md) for before-and-after comparisons.

Run the ignored application test alone. The random stream, worker pools, opening date and training observer are process-wide. The following PowerShell commands start from the repository root with the shipped database. Use a fresh output directory per process and per build.

```powershell
cargo test --profile fast --features match-stub --bin open_football tests::development
$exe = Get-ChildItem target/fast/build/open_football/*/out/*.exe |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
$env:SKILL_COUNTRY = '771'
$env:SKILL_SEED = '17'
$env:SKILL_WORKERS = '4'
$env:SKILL_DAYS = '1461'
$env:SKILL_MODE = 'detail'
$env:SKILL_OUT = 'target/development/base-771'
& $exe.FullName --ignored --exact tests::development::development_census --nocapture
python -B src/tests/development/report.py detail $env:SKILL_OUT
python -B src/tests/development/seasons.py $env:SKILL_OUT
```

With a custom Cargo target directory, replace `target` in the executable lookup. The test binary also appears on the final line of `cargo test --no-run`. Run the following variants from the same binary.

| Mode | Population | Settings |
| --- | --- | --- |
| `detail` | Denmark 764, Germany 771, Switzerland 798 | One country per process, four workers, seeds 17, 17, 29 respectively. Repeat all three with 43. |
| `annual` | Full international world | Clear `$env:SKILL_COUNTRY` with `$null`, set 16 workers and seed 17. This omits the detailed training observer and interval snapshots. |
| `paired` | 764, 765, 771, 776, 798 | One country per process, four workers and seed 17 except 29 for 798. This uses the opening squads and four 52-week blocks of prescribed work. |

Read the five paired runs together, supplying the output directories as arguments. The second command groups the country simulations. Run it for each set of seeds and builds before using `--match`. The latter accepts alternating before and after directories for one or more countries. It compares regulars who had identical profiles on opening day and reports changes in selection. Use Python 3.11 or later.

```powershell
python -B src/tests/development/report.py paired --check target/development/p764 target/development/p765 target/development/p771 target/development/p776 target/development/p798
python -B src/tests/development/seasons.py target/development/base-764 target/development/base-771 target/development/base-798
python -B src/tests/development/seasons.py --match target/development/base-771 target/development/changed-771
python -B src/tests/development/world.py target/development/base-world
python -B src/tests/development/world.py target/development/changed-world
python -B src/tests/development/seasons.py --match --first-year target/development/base-world target/development/changed-world
python -B src/tests/development/test_report.py
cargo test -p core --profile fast --features match-stub --lib growth_table -- --ignored --nocapture
```

## High-potential careers

Run both ignored tests in one process with a single test thread. The first table uses the same 18-year-old players in seven combinations of senior minutes, coaching, facilities and competition level. The second follows committed regulars and unused players until age 36. These tests run the daily player systems on prescribed schedules in a `match-stub` build. Selection, transfers and match results are simulated separately in the country and world runs.

```powershell
cargo test --locked -p core --profile fast --features match-stub --lib -- --ignored --test-threads=1 --nocapture high_potential_peak_table high_potential_skill_table | Set-Content -Encoding utf8 target/potential.txt
python -B src/tests/development/potential.py target/potential.txt
python -B src/tests/development/potential.py --peak target/potential.txt
```

The academy skill generator supplies the role, noise, keeper archetypes and age cap using seed 17. The test scales that profile to a specified opening CA, with neutral maturation timing, no prior football and a January birthday. The age labels are July snapshots. Healthy players train with the seasonal plan, starters play every senior fixture, rotation players start every other one and unused players only train. Injury rolls heal immediately for equal exposure. The peak comparison measures CA weekly from actual skills and checks the value against the stored CA.

For outfielders the focal skills by position are marking (DC), tackling (DL), passing (DM and MC), crossing (ML), technique (AMC), dribbling (AMR) and finishing (ST). For keepers the focus is reflexes. `new16` counts players with any new 16 in their own technical or keeper attributes. `gain4` counts players gaining at least four raw points in any one of those attributes. `best_gain` is the median of each player's largest gain. A dash in the age columns means that nobody reached that level.

### Starting from the shipped players

To repeat the seven paths with recorded age-18 profiles, set `SKILL_PROFILES` to an absolute path to the annual census. The test reads the first snapshot only. It keeps squad players with skill-derived CA from 90 to 150 inclusive. The position and every raw skill come from the snapshot. The test sets PA to 200, derives maturation timing from the new CA/PA ratio and uses the same July start, January birthday, zero prior football and controlled circumstances as the academy comparison. Professionalism and ambition are 12. Determination and work rate come from the profile.

```powershell
$env:SKILL_PROFILES = (Resolve-Path target/development/base-world/players.txt).Path
try {
    cargo test --locked -p core --profile fast --features match-stub --lib high_potential_skill_table -- --ignored --nocapture | Set-Content -Encoding utf8 target/loaded.txt
} finally {
    $env:SKILL_PROFILES = $null
}
python -B src/tests/development/potential.py --loaded target/loaded.txt
```

`started16` counts players who already had a displayed 16 in the relevant family at 18. `displayed16` counts everyone with a 16 or higher at the snapshot. A player with a 16 at 18 can also contribute to `new16` by developing a different skill to 16. `first16` counts players with no opening 16 and at least one at the snapshot. `over3` counts players gaining more than three raw points in any one relevant skill.

## Reading a run

`world.py` checks a four-season annual run. Its reference is the opening database as loaded. Position groups use the engine's `position_group` mapping. The unused comparison requires zero minutes in the growth ledger, including youth football and friendlies. Age and club filters use the start of each interval and require squad membership at both ends. The 500 leading main teams are ranked by opening database world reputation with team ID breaking ties. For role profiles at ages 24–29 the reference is the opening attributes of year-one regulars. The closing comparison uses year-four regulars. The spread ratio divides the closing mean of the per-attribute standard deviations by its opening counterpart. Interpret rare positions with care.

- `run.txt` identifies the executable and embedded database by Rust byte hashes. `ticks.txt` carries cumulative matches, missing details, elapsed and simulation seconds and peak sampled resident bytes. Memory is sampled on day one, weekly and at the end. Below 1 GB available or at 30 GB resident the run stops. A complete four-season run ends on the morning of 1 August 2030. The closing signature covers lineup and minute decisions and end-of-run squads, contracts and ability.
- `players.txt` stores all opening and anniversary values in registry order. `stints.txt` identifies the fixture and tick date, match standard, team, start, used substitutes, bench, shirt and minutes. A missing statistic uses reconstructable minutes when possible. A missing official stint leaves the annual band unknown. July, transfers and loans leave the player ID and its totals intact.
- For the four-year skill comparison, `seasons.py` and `world.py` follow everyone initially aged 17–22 with five snapshots, complete stints and at least 5,400 senior minutes in total. The second row per group requires 30 points or more between opening skill-derived CA and PA. A group with no qualifying player has no row. The annual change in recorded CA (`ca_change`) can differ from the change calculated from skills (`scored_change`), particularly in the first year.
- `annual.txt` joins consecutive snapshots. A regular has at least 1,800 non-friendly main-team minutes, rotation starts at 700, youth requires at least 15 friendly-flagged appearances and fringe covers the remaining positive minutes or friendly appearances. The summaries require a club at both ends. The annual loan flag requires at least half the weekly samples.
- `population.txt` compares current ability divided by potential by age and position for club squads with potential of at least 110. The console reports the share near potential for each potential band, including those below 110. The 30-appearance comparisons count league appearances in seasons three and four, using closing age. The first qualifying season for each opening keeper aged 17 or younger is tracked from year one.
- `sources.txt` and the first 16 fields in `intervals.txt` read the ledger between two mornings. The five sources are family totals. A day includes its sessions and all matches. The interval since the preceding qualifying appearance includes intervening work. Its endpoints are mornings **after** non-friendly main-team appearances of 75 minutes or longer. Summaries restrict these pairs to 14 days apart. Read the match contribution on the final date from that day's row. Missing ledger history is marked `?`.
- `intervals.txt` retains present skills only. Each comma-separated field contains the key, two raw values, two displayed values, delivered repetitions, opening practice and match limits and the mature target. The last four fields count present, flat and visibly improved skills and sum their changes. Goalkeeper distribution uses its own keys. Readiness is excluded. `practice.txt` compares the actual delivery date and team with both the planned match flag and the observed fixture. `issues.txt` flags multiple appearances, missing players and unknown minutes.
- `distribution.txt` separates raw stalls, small positive gains below 0.10, visible increases and declines. A flat family requires every present attribute to be unchanged. Work and room refer to the opening limits. A skill with no known practice and only family-level match evidence has unknown exposure. A ceiling can move during the interval. Use the stints and individual histories to investigate a case.
- `paired.txt` records full-precision growth and whole-rating changes in the most heavily weighted present technical or keeper skill. The last registry entry wins a tie. A copy trains weekly at quality 1 with 0.04 repetitions (0.08 when doubled), plays at its own standard on the following day in the first 34 weeks, or omits one of these inputs. The comparison keeps recorded squad players aged 17–22 who have at least 15 points of potential above their opening skill-derived ability. The acceptance sample excludes selected skills starting at 18 or higher. `paired-difference.txt` records the full-minus-short differences for each player. Omit `--check` when measuring the original rules.

## Before the change

The application baseline used build `cf8b4553d8821238`, database `c2a6a9a6173bda56` (SHA-256 `1D7D6266008E24D73A18F1C914BEBA79030BAAC9CE3F34EE65370CCA7C3165C2`) and the checkout based on `1baedf534` with concurrent loan work. Each domestic run completed 1,461 consecutive days with no failed continents, missing results, missing stints or unreconciled family totals at 0.0001 precision. Denmark had 24 clubs and 2,192 matches, Germany 36 and 5,036, Switzerland 22 and 1,860. Local tables and binaries were saved in `target/tmp/skill-probe-1217` with prefix `base-`. Generate fresh tables with the commands above.

The original external probe and this application run chose different lineups. Treat the application runs as the reference for the comparisons below. The five controlled groups reproduced all 7,553 opening profiles and the original growth counts. The following examples show why the country comparison also tracks minutes.

| Player | Senior minutes in successive seasons | Net change in the relevant skills |
| --- | --- | --- |
| 2000180889, German right-back | 108, 0, 0, 0 | All four years flat. The earlier probe gave him 11,144 minutes. |
| 2000423323, German centre-back | 2,735, 0, 979, 0 | Flat in year one. The first technical gain was 0.023 in year three. |
| 2000175080, German keeper | 3,060, 180, 90, 0 | Flat in year one despite his recorded ability rising by six. |
| 2000111044, Swiss keeper | 1,980, 2,160, 2,070, 1,830 | Flat in the first two years. No displayed increase in four years. |

### Fixture discrepancy

The delivered sessions on fixture dates are real. In Denmark, Germany and Switzerland respectively, 55,283, 126,674 and 46,396 player-days included a session with the team the player represented in a match that day, even though its training plan read `match_day=false`. A further 2,786, 8,701 and 2,730 involved different teams. The date on every recorded stint matched its tick. Both sessions and matches contributed positive skill-family gains on 33,490, 61,284 and 25,663 player-days respectively. The planner skips work when supplied the actual fixture date. The discrepancy in its schedule inputs is separate from the growth rule.

| Date | Player | Team | Fixture | Sessions | Session gain | Match gain |
| --- | --- | --- | --- | ---: | ---: | ---: |
| 2026-08-01 | 2000258843 | 932443 | League | 2 | 0.00143 | 0.00223 |
| 2026-08-28 | 2001041554 | 94100008 | Friendly | 3 | 0.00503 | 0.00321 |
| 2026-08-01 | 49055181 | 137904 | League | 2 | 0.00315 | 0.01861 |
