# Player skill development census

See [the calibration and season results](results.md) for before-and-after comparisons. The Rust tests below generate raw observations. The published results include summaries calculated separately. The project keeps the raw-data instructions and the comparison methods.

## Replaying a lower-division goalkeeper career

[The goalkeeper comparison](results.md#goalkeeper-development-on-loan) uses the frozen country 776 opening for Raffaele Huli, checked in as `career_tests/huli.json`. His public history supplies the appearances and average ratings. The test approximates each appearance with a full start, evenly spaced across the ordinary calendar. Coaching, opposition strength, facilities, match dates and minutes are controlled inputs. No historical training log is available from the public profile.

```powershell
cargo test -p core --profile fast --features match-stub --lib -- club::player::development::career_tests::balance::keepers:: --nocapture --test-threads=1
```

For the five-panel check use the latest core test runner, called `keeper-core.exe` here. Reuse the reference inputs from [the group comparison](#replaying-separate-potential-and-judgement). A test process reads one country and uses its opening seed. Keep the executable, reports and related hidden values local.

```powershell
$env:RAYON_NUM_THREADS = '14'
foreach ($id in 764,765,771,776,798) {
    $env:SKILL_OPENINGS = "$base/reference-$id/openings.jsonl"
    $out = "$base/keeper-$id-loans.txt"
    if (Test-Path $out) { throw "Existing report $out" }
    & "$base/keeper-core.exe" keeper_loan_table --ignored --nocapture --test-threads=1 |
        Set-Content -Encoding ascii $out
    if ($LASTEXITCODE) { throw "Failed panel $id" }
}
$env:SKILL_OPENINGS = $null
$env:RAYON_NUM_THREADS = $null
```

Join rows by country, ID, treatment and anniversary. `craft` sums signed gains from the 13 keeper attributes and `judgement` sums the eight football judgement gains. `visible` counts keeper skills that crossed at least one whole rating. All three compare against the original opening. Subtract consecutive readings for a single season's raw gain. Compare each keeper with his own training-only and better-supported copies before counting wins. Use the same opening, career, prescribed and season commands below with `keeper` as the model name for the latest build.

For season comparisons include non-generated keepers with a club at both anniversaries and at least 1,800 senior minutes in the intervening year. The young subgroup is aged 17–22 with scored CA below PA on the first date. Require at least one sampled week on loan for the loan subgroup. The minutes cover the whole season and may include other clubs. Pair only records qualifying in both builds by scope, date, ID, age, position and PA. For each record sum the signed changes in the 13 keeper skills and the eight judgement skills separately. Count a visible keeper improvement once if any of the 13 ratings crosses upwards through an integer. Retain players whose ratings decline, and report players with no remaining keeper allocation separately.

## Replaying separate potential and judgement

[The comparison](results.md#separate-potential-and-judgement-through-experience) uses three pairs of application and core test executables. Use a fresh directory as `$base`. Save test binaries as `$base/<name>.exe` and `$base/<name>-core.exe`. Build from the repository root with the same embedded database for each version. The first command builds the application census and the second builds the career runner. Select the test artifact's `executable` from the Cargo JSON. A different toolchain can change the binary fingerprint.

```powershell
cargo test --profile fast --features match-stub --bin open_football --no-run --message-format=json-render-diagnostics
cargo test --profile fast --features match-stub -p core --lib --no-run --message-format=json-render-diagnostics
```

- `reference` uses production code at `346c9f070` with the fixed judgement selection and summary in `career_tests/balance.rs` and `career_tests/milestones.rs`. Keep that test instrumentation independent of the later group balances. When using the original uninstrumented career reports, derive the reference selection from opening position weights and targets as below. Keep one row per starter with `id`, `role` and `judgement` (an array of index and target pairs).
- `groups` uses the independent shares and pace. Use the original match access for judgement by retaining the input limit in `Strengths::experienced` in the comparison checkout. The measured intermediate build predates that method.
- `final` labels the earlier comparison with the judgement adjustment, before keeper relief. To reconstruct that intermediate model omit the call to `keeper_limit` in the comparison checkout. The latest model is `keeper`. All comparisons here are simulations. The player page is a separate save.

Follow [the opening procedure](#reproducing-the-attribute-profile-comparison) with names `reference`, `groups` and `final`. Save each zero-day world to `$base/$model-opening`. Leave `SKILL_REFERENCE` unset. Supply the archived `profiles-497c72303/base-$id` folder as `SKILL_PANEL` for **each** paired run. Save the output in `$base/$model-$id`. Verify identity and opening fields by ID, including position, ratings, bank, timing and PA. Keep the historical `curves/measure-$id/panel.txt` selection for the separate [prescribed drills](#judgement-mentoring-and-peak-age). Without those older panels label a newly selected cohort separately.

### Ordinary careers and a single-player check

Use the revised cases from the reference world, the original checked-in cases and five reference panels as separate inputs. No case is added to a country total. Each later build takes the reference key list from the starter in the matching report. These JSON lines contain hidden diagnostic values. Keep them out of public player responses.

```powershell
$env:RAYON_NUM_THREADS = '14'
$env:SKILL_PANEL = $null
foreach ($model in 'reference','groups','final') {
    foreach ($id in 'cases','original',764,765,771,776,798) {
        $env:SKILL_OPENINGS = switch ($id) {
            'cases' { "$base/reference-opening/cases.jsonl" }
            'original' { 'src/core/src/club/player/development/career_tests/reported.jsonl' }
            default { "$base/reference-$id/openings.jsonl" }
        }
        $env:SKILL_JUDGEMENT = if ($model -ne 'reference') { "$base/reference-$id-ordinary.jsonl" }
        $out = "$base/$model-$id-ordinary"
        $env:SKILL_MILESTONES = "$out.jsonl"
        if (Test-Path $env:SKILL_MILESTONES) { throw "Existing report $out" }
        & "$base/$model-core.exe" ordinary_balance_table --ignored --nocapture --test-threads=1 |
            Set-Content -Encoding ascii "$out.txt"
        if ($LASTEXITCODE) { throw "Career failed for $out" }
    }
}
$env:SKILL_JUDGEMENT = $null
$env:SKILL_OPENINGS = 'src/core/src/club/player/development/career_tests/raipan.json'
$env:SKILL_MILESTONES = "$base/case-check.jsonl"
if (Test-Path $env:SKILL_MILESTONES) { throw 'Existing case' }
& "$base/final-core.exe" ordinary_balance_table --ignored --nocapture --test-threads=1
if ($LASTEXITCODE) { throw 'Case failed' }
$env:SKILL_OPENINGS = $null
$env:SKILL_MILESTONES = $null
$env:RAYON_NUM_THREADS = $null
```

The revised Raipan check can also run alone using the final core binary and `raipan.json`. To verify both that case and the reference selection from the preceding commands, run the following in PowerShell with Python 3. The `keys` field uses weights strictly above the mean of positive opening position weights. Average raw changes per player before taking the median. Preserve zero gains and report missing years separately.

```powershell
@'
from pathlib import Path
from statistics import median, mean
from collections import defaultdict
import json, sys

base = Path(sys.argv[1])
groups = defaultdict(list)
seen = set()
for country in (764, 765, 771, 776, 798):
    for line in open(base / f"reference-{country}-ordinary.jsonl"):
        if '"role":"Starter"' not in line:
            continue
        p = json.loads(line)
        assert p["id"] not in seen
        seen.add(p["id"])
        keys = [i for i in p["keys"] if i in (15, 17, 18, 19, 23, 24, 25, 26)
                and 0 < p["opening"][i] < 9
                and 0 < p["targets"][i] - p["opening"][i] <= 1]
        assert keys == [i for i, target in p["judgement"]]
        if keys:
            gains = p["years"]["4"]["gain"]
            groups[p["position"] == "Goalkeeper"].append(
                (len(keys), mean(gains[i] for i in keys)))
assert len(seen) == 7553
for keeper, rows in groups.items():
    counts, means = zip(*rows)
    print(keeper, len(rows), sum(counts), round(median(means), 4))
for line in open(base / "case-check.jsonl"):
    p = json.loads(line)
    if p["role"] == "Starter":
        print(p["id"], p["official"], *[round(p["years"]["4"]["gain"][i], 4)
                                         for i in (23, 19, 2)])
'@ | python -B - $base
```

- A `judgement` text row gives country, ID, position, role, anniversary, count and mean gain. In the JSON, `judgement` fixes the original target for each selected index. Each anniversary has its own `targets`, `training`, `matches`, signed raw `gain`, whole-rating `displayed` change and optional `judgement_mean`. An empty selection has no mean. `Unused` still trains. Official minutes exclude friendlies.
- `groups` and `pace` give remaining ability and available pace at the reading in unrounded CA units. Read each array in order of outfield technique, goalkeeping, judgement, other mental attributes, explosive attributes, then strength and stamina. A missing field or null is unknown. The five maturation families in `sources.txt` still measure signed skill points. Match readiness is condition.
- Repeat [the peak runs](#separate-openings-from-learning) for all three models with `SKILL_RATINGS=1`, `SKILL_LOW_START=1` and fresh `SKILL_MILESTONES` files. Use seed 17 and then 43 with varied timing. Pair `ratings` and `reserves` by ID, PA, path and age. Difference the two ages for each player before taking medians. Keep misses in the denominator of PA attainment. Repeat [the three remaining tables and matched seasons](#matched-seasons-for-the-attribute-profile-comparison) with `final` in place of `combined`. Clear all replay variables before running the censuses.
- For a short observation check use the same country, seed and ten days twice, with `SKILL_MODE=annual` and then `detail`. In the second process set `SKILL_TRACE=929773,2000545054,12095603,12094900,27025520` for country 764 and seed 17. Compare `players.txt`, `stints.txt`, `balances.txt`, `sources.txt` and the printed decision signature. Clear `SKILL_TRACE` before longer runs.
- Read `events.txt` by source and group. Compare opening, primary and played positions. The usable amount reflects current prices. Compare requested cost with available pace, lifetime room and the PA check. A key may have several reasons separated by `+`. Raw movement can include restoration, while only new highs incur cost. A question mark means no observation or no applicable stage. Annual balances alone cannot identify the cause of an individual stall.

## Reproducing the attribute profile comparison

Run each ignored test in a separate process. Keep the same database, date and test instrumentation throughout. Use fresh output names. The [measured comparison](results.md#attribute-profiles-on-1-august-2026) started at `497c72303`. For the instrumented baseline use the original `SkillBlueprint::fitted` and set `SkillAgeProfile.technical_taper` to zero for all ages in the test checkout. For generation alone restore the age-dependent taper. Preserve each application's test executable as `base.exe` and `gen.exe` in the output directory. With both changes enabled save `combined.exe`. Use the build commands and executable discovery in [the panel procedure](#freeze-the-openings-and-replay-the-daily-calendar). Save the core test executables for the original and revised development as `base-core.exe` and `combined-core.exe`. Build the core comparison with `cargo test -p core --profile fast --features match-stub --lib -- career_tests::milestones::` so the comparison uses the same feature set on both sides.

```powershell
$root = 'target/development/profiles'
$ids = 764,765,771,776,798
foreach ($version in 'base','gen','combined') {
    $env:SKILL_MODE = 'profiles'
    $env:SKILL_COUNTRY = $null
    $env:SKILL_PANEL = $null
    $env:SKILL_DAYS = '0'
    $env:SKILL_SEED = '17'
    $env:SKILL_WORKERS = '16'
    $env:SKILL_REFERENCE = if ($version -ne 'base') { "$root/base" }
    $env:SKILL_OUT = "$root/$version"
    & "$root/$version.exe" --ignored --exact tests::development::development_census --nocapture
    if ($LASTEXITCODE) { throw "Opening failed for $version" }

    $env:SKILL_REFERENCE = $null
    $env:SKILL_MODE = 'paired'
    $env:SKILL_WORKERS = '4'
    foreach ($id in $ids) {
        $env:SKILL_COUNTRY = "$id"
        $env:SKILL_SEED = if ($id -eq 798) { '29' } else { '17' }
        $env:SKILL_PANEL = if ($version -ne 'base') { "$root/base-$id" }
        $env:SKILL_OUT = "$root/$version-$id"
        & "$root/$version.exe" --ignored --exact tests::development::development_census --nocapture
        if ($LASTEXITCODE) { throw "Panel failed for $version $id" }
    }
}
$env:SKILL_PANEL = $null
$env:SKILL_COUNTRY = $null
```

Check `run.txt` for database `c2a6a9a6173bda56`. The two world records in `cases.jsonl` use the ordinary replay format with country 0. Keep them outside the panel totals. In particular Adžić already occurs in 776. The original filter selects the 7,553 players once. `SKILL_PANEL` reuses that list even if a revised opening crosses the 15-point gap threshold.

- `stages.txt` distinguishes the original source, unscaled estimate, first fit, overlay, missing-slot adjustment and final value. Check the stage labels and actual values together. The 36 source fields exclude readiness and keeper duplicates.
- `profiles.txt` has the three abilities, potential, ranges and continuous costs for every opening. Subtract raw CA from PA for the budget. Subtract PA from retained cost to measure projected excess. Keep players already at PA and players whose present slots cannot score PA outside the affordability test. Run `cargo test -p database --profile fast --lib blueprint_audit -- --ignored --nocapture` for an independent opening and 1,000 academy draws.
- `ranges.txt` counts players by source, exact age, position, CA band and coverage. The median averages the centre pair and p90 is the observation at one-based rank ⌈0.9n⌉. Use recorded CA for imports and scored CA for generated players. Separate ratings ≥18 by provenance. Key ratings have weight strictly above the mean of positive weights at that position.
- Run `cargo test -p database --profile fast --lib calibrate_technical_taper -- --ignored --nocapture` on calibration IDs before examining the paired errors. `masked.txt` gives the mean absolute error per complete outfielder after hiding the ratings. `errors.txt` requires the reference and compares the same records and masks. Average the individual errors within each band. IDs divisible by five are held out. `floor.txt` costs a separate change to copies of complete records. Neither experiment supplies a player's actual data.

### Separate openings from learning

For the [keeper and physical limits follow-up](results.md#follow-up-on-keeper-development-and-individual-physical-limits), replay the same five `gen` panels with the core from `64c9fae37` and the new core, using distinct model names. Use seed 17 and fixed timing for the peak comparison. No season census is needed for these tables. Select keepers by opening position and count each starter once at the first 90% milestone. For net keeper progress, sum the 13 signed keeper gains for each player before taking the median. For Pace and Strength, group by each raw opening rating below 7 or at least 14 and read year four on that same set. For the age curves, select `ratings` rows for the ideal path and take medians by position group and age, excluding the target row.

```powershell
$env:RAYON_NUM_THREADS = '14'
foreach ($model in 'base','combined') {
    foreach ($source in 'base','gen') {
        foreach ($id in @('cases') + $ids) {
            $inputDir = if ($id -eq 'cases') { $source } else { "$source-$id" }
            $file = if ($id -eq 'cases') { 'cases' } else { 'openings' }
            $env:SKILL_OPENINGS = "$root/$inputDir/$file.jsonl"
            $out = "$root/$model-$inputDir-ordinary"
            $env:SKILL_MILESTONES = "$out.jsonl"
            if (Test-Path -LiteralPath $env:SKILL_MILESTONES) { throw "Existing report $out" }
            & "$root/$model-core.exe" ordinary_balance_table --ignored --nocapture --test-threads=1 |
                Set-Content -Encoding ascii "$out.txt"
            if ($LASTEXITCODE) { throw "Career failed for $out" }
        }
    }
    $env:SKILL_OPENINGS = $null
    $env:SKILL_LOW_START = '1'
    $env:SKILL_RATINGS = '1'
    foreach ($seed in 17,43) {
        $env:SKILL_PEAK_SEED = "$seed"
        $env:SKILL_VARY_TIMING = if ($seed -eq 43) { '1' }
        $out = "$root/$model-peak-$seed"
        $env:SKILL_MILESTONES = "$out.jsonl"
        if (Test-Path -LiteralPath $env:SKILL_MILESTONES) { throw "Existing report $out" }
        & "$root/$model-core.exe" high_potential_peak_table --ignored --nocapture --test-threads=1 |
            Set-Content -Encoding ascii "$out.txt"
        if ($LASTEXITCODE) { throw "Peak comparison failed for $out" }
    }
    $env:SKILL_MILESTONES = $null
    $env:SKILL_LOW_START = $null
    $env:SKILL_RATINGS = $null
    $env:SKILL_VARY_TIMING = $null
    $env:SKILL_PEAK_SEED = $null
}
$env:RAYON_NUM_THREADS = $null
```

Each JSON line appends one career. Join by ID and role for ordinary players and by ID, PA and path for ideal and other synthetic careers. Arrays follow `SkillKey::ALL` in zero-based order. For the ordinary comparison retain the baseline membership of each skill band, including 7 ≤ opening < 16 for key skills. Compare the opening, initial target and actual gain separately. Use the first and fourth calendar anniversaries in `years`. A changed limit need not indicate a changed target.

Use the opening position, targets and trainable key skills with a gap of at least one throughout each career. The first Monday observation reaching each threshold includes the actual values, current targets, training and match limits, cumulative minutes and gains. Divide each gain by its original gap, clamp to 0–1 and average over that player's eligible skills. Compare paired changes in those means. Count players with at least three quarters of those skills closing half their gaps. Report empty sets, missed weeks and unreached milestones separately. The JSON peak is the first tied observation. For peak timing use the median age of all tied weeks per player in the text output. The sensitivity run changes both seed and timing.

### Matched seasons for the attribute profile comparison

In the same output parent, keep `reference.exe` built on the unmodified checkout and `combined.exe` from the last step. Use the same command to save `development.exe` with revised targets and the original generation taper of zero. Include `'development'` in the opening loop to check the original world's raw inputs and the prescribed comparisons independently of the generator. Compare the five pairs of `openings.jsonl` files byte for byte, first base against development and then gen against combined. Keep the original `measure-*` judgement selection for the historical thresholds. The original source for those exclusions predates the weak-skill changes. Recomputing eligibility with a new target changes that population.

Run the remaining three career tables on the saved executables. Use [the season function](#judgement-mentoring-and-peak-age) with the output parent from this comparison. Each call creates a new process. Wait for one full world to finish before starting the next.

```powershell
$base = $root
foreach ($model in 'base','combined') {
    foreach ($test in 'career_pace_table','growth_table','high_potential_skill_table') {
        & "$root/$model-core.exe" --ignored --nocapture --test-threads=1 $test |
            Set-Content -Encoding ascii "$root/$model-$test.txt"
        if ($LASTEXITCODE) { throw "Failed $model $test" }
    }
}
foreach ($model in 'reference','combined') {
    Invoke-DevelopmentCensus $model annual "$model-world" $null 17
    foreach ($repeat in $false,$true) {
        foreach ($country in 764,771,798) {
            $seed = if ($repeat) { 43 } elseif ($country -eq 798) { 29 } else { 17 }
            Invoke-DevelopmentCensus $model detail "$model-season-$country-$seed" $country $seed
        }
    }
}
```

Check for 1,461 consecutive days through 1 August 2030, five August readings, missing matches, missing minutes, duplicate IDs and gaps in `sources.txt` and `issues.txt`. A memory stop or an incomplete year is a partial run. Leave the 30,000,000,000 byte process limit and system headroom check in place. The earlier interrupted `world-paced` run has a different output parent.

Use the opening age and position of each interval. Require a club at both ends, complete minutes and at least 1,800 senior minutes in the interval for regulars. For the four-year youth comparison require age 17–22 at entry, all five observations and 5,400 total senior minutes. Report population counts before matching. Match recorded players by country scope, ID, year, age, primary position and PA. Exclude generated IDs from the matched outcomes. Use the 14 general technical attributes for outfielders and the 13 keeper attributes for keepers. Sum the signed changes for net growth, count exact flat profiles and any increase in displayed ratings separately. Minutes are actual non-friendly senior minutes. In the annual world, limits and work inside the interval are unobserved.

## Comparing weaknesses with strengths

The [ordinary career results](results.md#practice-across-the-whole-profile) use the same opening players as the prescribed drills. A prescribed drill goes straight to development. Only an ordinary squad or academy session can share repetitions. An observed season also includes selection decisions, injuries and moves.

### Freeze the openings and replay the daily calendar

Run these commands from the repository root in a fresh PowerShell session. Keep the executable and the output directories from each version you want to compare. For a before-and-after comparison, export the panel once with the observation code in place and the original development rules. Keep using that input for every career replay. The application exports the same fields under the new rules.

```powershell
$base = 'target/development/rounded'
$ids = 764,765,771,776,798
cargo test --profile fast --features match-stub --bin open_football tests::development
$app = Get-ChildItem target/fast/build/open_football/*/out/open_football-*.exe |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
$env:SKILL_MODE = 'paired'
$env:SKILL_WORKERS = '4'
foreach ($id in $ids) {
    $env:SKILL_COUNTRY = "$id"
    $env:SKILL_SEED = if ($id -eq 798) { '29' } else { '17' }
    $env:SKILL_OUT = "$base/panel-$id"
    & $app.FullName --ignored --exact tests::development::development_census --nocapture
    if ($LASTEXITCODE) { throw "Census failed for $id" }
}

cargo test -p core --profile fast --lib -- career_tests::balance:: --nocapture --test-threads=1
$core = Get-ChildItem target/fast/build/core/*/out/core-*.exe |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
$env:RAYON_NUM_THREADS = '20'
foreach ($id in $ids) {
    $env:SKILL_OPENINGS = "$base/panel-$id/openings.jsonl"
    & $core.FullName ordinary_balance_table --ignored --nocapture --test-threads=1 |
        Set-Content -Encoding ascii "$base/ordinary-$id.txt"
    if ($LASTEXITCODE) { throw "Replay failed for $id" }
}
$env:RAYON_NUM_THREADS = $null
$env:SKILL_OPENINGS = $null
```

Each JSON line records a real squad player from 1 August 2026 before any trial. Require age 17 through 22 and at least 15 points between potential and skill-derived ability. Verify IDs, position and opening values against the paired files. Preserve the full position list, birth date, raw attributes, character, maturation timing, football bank, potential, stored ability and recalculated ability. The separate `SKILL_PROFILES` reader has a different age and ability filter.

Each player starts three independent careers at the average club with coaching 11, facilities 0.50, fitting senior opposition, rating 7 and no individual plan or time lost to injury. Starters play 90 senior minutes, substitutes 25 and unused players train without playing. The calendar also schedules friendlies. Official minutes exclude them. Read the opening, first and fourth anniversaries on the same calendar date. A missing or duplicate reading fails the replay and identifies the player, role and year.

- Pool the five files by role, year and group. Each `balance` row records one player's opening position, age, ability gap, minutes and group. The opening bands are 0 < value < 6 and 14 ≤ value < 17. Keep each membership fixed. Use outfield technique or keeper craft, the eight judgement skills and physical skills including explosive attributes. Omit readiness, absent values and the other six mental skills.
- Read weak counts in order as present, practised, zero positional weight, gained at least 0.10, exactly flat and crossed a whole rating. The next fields give the strength count, each band's mean raw gain and their difference. An empty band gives a dash for the difference. Count empty bands separately. Include unworked and blocked skills. Compute medians and the fraction above zero from individual differences, with one vote per player. For breadth, filter paired technical rows to three or more weak skills and count those with at least three gains of 0.10.
- `wing` rows give the Marking and Dribbling comparison for every outfield position meeting those bands. Use the position column to restrict to wide roles if needed. The seed and executable fingerprint precede the rows. The paired application's `run.txt` identifies the database.
- For the prescribed trials, use the original `measure-<country>/panel.txt` judgement exclusions described below. Keep all selected technical or keeper skills below 18. Verify both pairs of reports against the original IDs and openings. Use the career grid, peak and low-start commands below and run `cargo test -p core --profile fast --lib -- --ignored --nocapture career_pace_table` for the pace checks.

### Check the work received in a simulated season

Use the application command below with country 771, seed 17, four workers and `SKILL_DAYS=365`. Compare the first complete annual interval from each build. For an observation control, repeat ten days in separate directories with `SKILL_MODE=annual` and `detail`. Compare the decisions fingerprint and `players.txt` byte for byte.

In detail mode each skill in `intervals.txt` now appends retained ordinary repetitions, repetitions given, repetitions received and individual additions after the two observations. Delivered repetitions equal retained plus received plus additions. The original group drill equals retained plus given. A booked specialist can deliver the original drill or an addition. The last column of `practice.txt` counts those deliveries once. It adds no repetitions. The opening target and limits describe the snapshot. Use the observed limits, proposals and settled amounts to diagnose actual work. Annual-only observations and older files leave unavailable fields unknown.

## Running the season census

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
| `profiles` | [Opening provenance and projections](#reproducing-the-attribute-profile-comparison) | Use the whole world, zero days, seed 17 and 16 workers. Set `SKILL_REFERENCE` to an earlier profiles directory to compare hidden-rating errors. |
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
