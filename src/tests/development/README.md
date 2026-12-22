# Player skill development census

See [the calibration and season results](results.md) for before-and-after comparisons. The Rust tests below generate raw observations. The published results include summaries calculated separately. The project keeps the raw-data instructions and the comparison methods.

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
```

With a custom Cargo target directory, replace `target` in the executable lookup. The test binary also appears on the final line of `cargo test --no-run`. Run the following variants from the same binary.

| Mode | Population | Settings |
| --- | --- | --- |
| `detail` | Denmark 764, Germany 771, Switzerland 798 | One country per process, four workers, seeds 17, 17, 29 respectively. Repeat all three with 43. |
| `annual` | Full international world | Clear `$env:SKILL_COUNTRY` with `$null`, set 16 workers and seed 17. This omits the detailed training observer and interval snapshots. |
| `paired` | 764, 765, 771, 776, 798 | One country per process, four workers and seed 17 except 29 for 798. This uses the opening squads and four 52-week blocks of prescribed work. |

Compare the five paired runs together. Match players by ID and opening profile across builds. Report changes in selection separately from changes among regulars in both runs. The following test prints the ordinary career tables.

```powershell
cargo test -p core --profile fast --features match-stub --lib growth_table -- --ignored --nocapture
```

## High-potential careers

Run both ignored tests in one process with a single test thread. The first table uses the same 18-year-old players in seven combinations of senior minutes, coaching, facilities and competition level. The second follows committed regulars and unused players until age 36. These tests run the daily player systems on prescribed schedules in a `match-stub` build. Selection, transfers and match results are simulated separately in the country and world runs.

```powershell
cargo test --locked -p core --profile fast --features match-stub --lib -- --ignored --test-threads=1 --nocapture high_potential_peak_table high_potential_skill_table | Set-Content -Encoding utf8 target/potential.txt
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
```

`started16` counts players who already had a displayed 16 in the relevant family at 18. `displayed16` counts everyone with a 16 or higher at the snapshot. A player with a 16 at 18 can also contribute to `new16` by developing a different skill to 16. `first16` counts players with no opening 16 and at least one at the snapshot. `over3` counts players gaining more than three raw points in any one relevant skill.

## Reading a run

Compare a four-season annual run against the opening database as loaded. Position groups use the engine's `position_group` mapping. The unused comparison requires zero minutes in the growth ledger, including youth football and friendlies. Age and club filters use the start of each interval and require squad membership at both ends. The 500 leading main teams are ranked by opening database world reputation with team ID breaking ties. For role profiles at ages 24–29 the reference is the opening attributes of year-one regulars. The closing comparison uses year-four regulars. The spread ratio divides the closing mean of the per-attribute standard deviations by its opening counterpart. Interpret rare positions with care.

- `run.txt` identifies the executable and embedded database by Rust byte hashes. `ticks.txt` carries cumulative matches, missing details, elapsed and simulation seconds and peak sampled resident bytes. Memory is sampled on day one, weekly and at the end. Below 1 GB available or at 30 GB resident the run stops. A complete four-season run ends on the morning of 1 August 2030. The closing signature covers lineup and minute decisions and end-of-run squads, contracts and ability.
- `players.txt` stores all opening and anniversary values in registry order. `stints.txt` identifies the fixture and tick date, match standard, team, start, used substitutes, bench, shirt and minutes. A missing statistic uses reconstructable minutes when possible. A missing official stint leaves the annual band unknown. July, transfers and loans leave the player ID and its totals intact.
- For the four-year skill comparison, follow everyone initially aged 17–22 with five snapshots, complete stints and at least 5,400 senior minutes in total. The second row per group requires 30 points or more between opening skill-derived CA and PA. A group with no qualifying player has no row. The annual change in recorded CA (`ca_change`) can differ from the change calculated from skills (`scored_change`), particularly in the first year.
- Join consecutive snapshots. A regular has at least 1,800 non-friendly main-team minutes, rotation starts at 700, youth requires at least 15 friendly-flagged appearances and fringe covers the remaining positive minutes or friendly appearances. The summaries require a club at both ends. The annual loan flag requires at least half the weekly samples.
- Compare current ability divided by potential by age and position for club squads with potential of at least 110. Report the share near potential for each potential band, including those below 110. The 30-appearance comparisons count league appearances in seasons three and four, using closing age. The first qualifying season for each opening keeper aged 17 or younger is tracked from year one.
- `sources.txt` and the fields through the last source in `intervals.txt` read the ledger between two mornings. The six signed sources are family totals. The report reads the header and treats mentoring in old five-source files as unknown. A day includes its sessions and all matches. The interval since the preceding qualifying appearance includes intervening work. Its endpoints are mornings **after** non-friendly main-team appearances of 75 minutes or longer. Summaries restrict these pairs to 14 days apart. Read the match contribution on the final date from that day's row. Missing ledger history is marked `?`.
- `intervals.txt` retains present skills only. Each comma-separated field contains the key, two raw values, two displayed values, delivered repetitions, opening practice and match limits and the mature target. The last four fields count present, flat and visibly improved skills and sum their changes. Goalkeeper distribution uses its own keys. Readiness is excluded. `practice.txt` compares the actual delivery date and team with both the planned match flag and the observed fixture. `issues.txt` flags multiple appearances, missing players and unknown minutes.
- Separate raw stalls, small positive gains below 0.10, visible increases and declines. A flat family requires every present attribute to be unchanged. The two limits in each skill record refer to the opening. The optional work observations below distinguish a moving ceiling from a lack of work. Legacy intervals without that observer cannot identify individual match exposure. Use the stints and individual histories to investigate a case.
- `paired.txt` records full-precision growth and whole-rating changes in the most heavily weighted present technical or keeper skill. The last registry entry wins a tie. A copy trains weekly at quality 1 with 0.04 repetitions (0.08 when doubled), plays at its own standard on the following day in the first 34 weeks, or omits one of these inputs. The comparison keeps recorded squad players aged 17–22 who have at least 15 points of potential above their opening skill-derived ability. The acceptance sample excludes selected skills starting at 18 or higher.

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

## Judgement, mentoring and peak age

Keep three copies of the test executable from the build command above. Save the original as `before.exe`, the build with just the extra observations and comparison panels as `measure.exe`, and the revised build as `paced.exe`. Use the same embedded database for all three. The first two builds predate the change to development. The revised executable includes the adjustment for low skill values and the rate limit on earned ability. Use the saved baseline files when working from an already revised checkout. Run one process per country. The mental and technical trials use separate copies of each player, so mental repetitions never prepare the technical sample for a match.

```powershell
$base = 'target/development/curves'
$ids = 764,765,771,776,798
function Invoke-DevelopmentCensus($build, $mode, $folder, $country, $seed) {
    $env:SKILL_COUNTRY = $country
    $env:SKILL_SEED = $seed
    $env:SKILL_WORKERS = if ($country) { '4' } else { '16' }
    $env:SKILL_DAYS = '1461'
    $env:SKILL_MODE = $mode
    $env:SKILL_OUT = "$base/$folder"
    & "$base/$build.exe" --ignored --exact tests::development::development_census --nocapture
    if ($LASTEXITCODE) { throw "Census failed in $folder" }
}
foreach ($build in 'measure','paced') {
    foreach ($country in $ids) {
        $seed = if ($country -eq 798) { 29 } else { 17 }
        Invoke-DevelopmentCensus $build paired "$build-$country" $country $seed
    }
}
```

- `panel.txt` freezes each recorded squad member aged 17–22 with at least 15 points of room above the opening ability scored from skills. Choose the most heavily weighted present judgement skill with a positive position weight. The last registry entry wins a tie. Record the opening target and the reason for any exclusion. The response sample requires an opening value below 18 and at least 0.50 room. For paired comparisons, keep the pre-change inclusion decisions. Verify identity, position, selected skill and opening values. Report changed targets and eligibility separately, including excluded players. `paired-mental.txt` retains **all** selected keys. Pair 90 minutes plus practice with each of the other treatments by ID and week.
- Join consecutive August snapshots by player ID. A regular player-season (`regular_with_club`) needs a club at both ends, complete minutes and at least 1,800 senior minutes. The status column describes playing time alone. The four-year group needs all five readings, known minutes and at least 5,400 total senior minutes. It includes all opening ages. `Body` combines explosive and other lasting physical skills for display only. Reconcile those two groups independently to the ledger. Family rise means at least one increase, flat means all present values unchanged and percentiles use the signed net. Visible rises count whole ratings, separately from arrows since July or later entry.
- Detailed intervals append a count of matches with positive positional weight and two observations per skill, practice first. A dash means no positive work of that type. Each observation contains colon-separated counts of work, blocked attempts, exhausted targets and exhausted ability budgets, followed by proposed and settled gains, minimum and maximum applicable limit, last mature target, last remaining ability and a count of positive proposals reduced by the development rate limit. Counts can overlap. Older observations lack that last field and show unknown pace effects. An offset means the actual net was below the sum of settled practice and match gains. Other sources remain known only at family precision. Annual-only runs do not observe individual work.
- For each player, the peak age is the median age of all Mondays tied for their best rounded ability from skills. The near-peak count includes each week at or above 98% of that best. A zero first-at-PA age denotes a miss. `open` means the last week still held the best score. These are personal maxima, distinct from ratings in individual matches.

Use the default core features to reproduce the fixed measurements. The ordinary comparison uses the nine PA 150 starters at the average club. The five 18-season paths start at 55% of PA with maximum professionalism and ambition, rating 8 and the same academy draw for each copy. Only the ideal path fits opposition to each player throughout, with coaching 20 and full facilities. The bench path has the strong club’s coaching and no starts. Random injuries heal immediately.

```powershell
cargo test --locked --profile fast -p core --lib -- --ignored --test-threads=1 --nocapture growth_table high_potential_peak_table high_potential_skill_table | Set-Content -Encoding utf8 "$base/paced-full.txt"
$env:SKILL_PEAK_SEED = '43'
$env:SKILL_VARY_TIMING = '1'
try {
    cargo test --locked --profile fast -p core --lib -- --ignored --nocapture high_potential_peak_table | Set-Content -Encoding utf8 "$base/sensitivity.txt"
} finally {
    $env:SKILL_PEAK_SEED = $null
    $env:SKILL_VARY_TIMING = $null
}
```

Set just `SKILL_VARY_TIMING` to draw maturation offsets with seed 17. Omit both variables for the neutral seed-17 panel.

### High individual ratings

To see what players actually achieve in individual attributes, use the same seven-season log as above. The longer comparison also needs the first world snapshot. It uses the 216 academy profiles on each of the five paths. With `SKILL_PROFILES` set, it adds recorded 18-year-olds with a skill-derived CA of 90–150, retaining their original skills, position **and PA**. Use only a completed opening snapshot. A world in progress is sufficient after its first tick.

```powershell
$env:SKILL_RATINGS = '1'
$env:SKILL_PROFILES = (Resolve-Path "$base/world-before/players.txt").Path
try {
    cargo test --locked --profile fast -p core --lib -- --ignored --test-threads=1 --nocapture high_potential_peak_table | Set-Content -Encoding utf8 "$base/paced-ratings.txt"
} finally {
    $env:SKILL_RATINGS = $null
    $env:SKILL_PROFILES = $null
}
```

The recorded copies have professionalism and ambition 12, their original Determination and Work Rate, no prior banked football and the same January birthday. The ideal club gives them coaching 20, full facilities, starts against opposition at their own level and rating 8. The average club gives regular starts or no appearances. All three paths remove random injury downtime. These are controlled opportunities for the same people. Real selection and injury histories are in the separate country and world runs.

Each row counts players within one family. `Focus` uses the one positional skill listed above. `start18` counts players who already had an 18 in the family. `reached18` counts those with at least one 18 at the stated reading. `new18` requires a particular skill to rise from below 18 to at least 18 even if another skill started that high. The same rules apply to 16, 19 and 20. A raw 19.999 still reads 19. The `near20` column counts players who brought a skill from below 19.99 into [19.99, 20) without any new 20 in that family. `gain4` requires a gain of at least four raw points in one skill. `best` takes each skill’s highest observed July reading, including the opening. `target` reports the projection at full maturity before ageing. It is an opportunity, never proof that the player achieved that value. The report excludes readiness and absent skills.

### First-season and multi-season development speed

Run this on the revised core. It takes 72 age-18 players on the same ideal schedule as the fixed peak table. For each person tested at CA 110, change PA on a copy before drawing the blueprint. For the other starting CAs, use PA 200 and the same academy streams. The CA 1 group starts with every present lasting skill at 5. All 648 careers run to age 30.

```powershell
cargo test --locked --profile fast -p core --lib -- --ignored --test-threads=1 --nocapture career_pace_table | Set-Content -Encoding utf8 "$base/pace-paced.txt"
```

`gain19` is the median change from 18 to 19. `max_annual` is the largest one-year move in the twelve seasons. Each annual score comes from actual skills. The checks compare year-one gains for the same people when varying PA. The comparison before the pace limit used the same test with the adjusted projection and the original work rate.

### Starting at five

Use seed 17 and the ideal calendar. Take the eight academy profiles per position used for the PA 200 peak comparison. Rescore starting ability and draw the blueprint after each edit. The `all` case puts every present lasting skill at 5. The `single` cases reset only the positional skill, Decisions or Pace, each in a fresh copy. The `focused` case repeats the Decisions case with a mental development plan. A player's initial actual ability changes when the starting profile changes. Professionalism and ambition remain 20. Setting every skill to 5 also changes Determination and Work Rate.

```powershell
$env:SKILL_LOW_START = '1'
try {
    cargo test --locked --profile fast -p core --lib -- --ignored --test-threads=1 --nocapture high_potential_peak_table | Set-Content -Encoding utf8 "$base/paced-five.txt"
} finally {
    $env:SKILL_LOW_START = $null
}
```

When the pre-adjustment `five.txt` is available, pair observations by player ID, skill, position and opening CA. Calculate the median difference in raw and displayed personal bests. Set `SKILL_LOW_START=1` during the full career run to include these observations in `paced-full.txt`.

Each line counts one reading per profile for one skill. `primary` denotes the positional attribute used in the other career comparisons. The best ability is measured weekly, the best attribute each July. `within_0.10` counts skills whose own best came within 0.10 of their individual full-maturity target. A low target can yield a small gain even when the skill reaches it.

### Reproducing the first world anniversary

The revised run ended on day 688. Only day 365 had a complete pair of annual snapshots. Use the existing annual files for this comparison. The following PowerShell commands create a separate folder containing the two complete snapshots, the annual source ledger and exactly the matching tick interval. The raw run stays intact. A fresh comparison can use the same annual configuration with `SKILL_DAYS=365` instead.

```powershell
$year = "$base/world-paced-year1"
New-Item -ItemType Directory -Force -Path $year | Out-Null
Copy-Item -LiteralPath "$base/world-paced/players.txt","$base/world-paced/sources.txt" -Destination $year
Get-Content "$base/world-paced/ticks.txt" -TotalCount 366 | Set-Content -Encoding ascii "$year/ticks.txt"
```

Use the first-year regular player IDs in both builds to count zero and positive Decisions changes. The longer comparison below requires a separate complete world run. Keep its output in a fresh directory.

### Four-season comparisons

Use the function and output parent defined above. Run the two worlds sequentially. The annual run uses 16 country workers, one Rayon thread and no training observer. Compare `run.txt` fingerprints, the opening player count and the identical profile counts before interpreting the comparisons. The final row of `ticks.txt` gives the match count, missing results, elapsed seconds, simulation seconds and largest sampled resident set in bytes.

```powershell
Invoke-DevelopmentCensus before annual world-before $null 17
Invoke-DevelopmentCensus paced annual world-paced $null 17

foreach ($repeat in $false,$true) {
    foreach ($label in 'before','paced') {
        $build = if ($label -eq 'before') { 'measure' } else { 'paced' }
        foreach ($country in 764,771,798) {
            $seed = if ($repeat) { 43 } elseif ($country -eq 798) { 29 } else { 17 }
            $name = "restricted-$label-$country-$seed"
            Invoke-DevelopmentCensus $build detail $name $country $seed
        }
    }
}
```

For each snapshot, check every present lasting attribute against the 1–20 scale, including players who never appeared. For players with five snapshots and 5,400 minutes, compare opening and closing values by opening age and PA. Use the endpoint in place of a career maximum.

In the restricted runs, sum counts by sample, role, family and key across the three countries within a seed set. A player can appear in both sets. The paired comparisons use identical opening profiles, and a player-season can qualify for the regular sample in only one build. The separate `lost` and `new` counts show this selection effect. Match each year by country and player ID to compare mental, technical and keeper gains. Keep the annual-only world data separate from the detailed domestic runs.
