# Early loan returns

## Results

**Early returns fell from 10.76 to 0.52 per 100 loans.** Across both seeds, clubs ended 578 of 5,372 loans early under the original rules and 28 of 5,367 under the new rules. Returns within 60 days fell from 71 to zero. Median time on loan before an early return rose from 202 to 237.5 days. The simulation has no 60-day ban or quota.

The original rules produced nine early returns on 28 October 2026. All nine came from the borrower's surplus review. The revised rules produced none that day. These are simulated examples. The date alone cannot establish who ended a particular historical loan.

### Loans observed

Each run started with 216 clubs, 13,136 registered players and 4,184 free agents. The last column counts loans still active on 1 August 2029. Each had an agreed end outside the observation window.

| Build | Seed | All moves | New loans | Agreed end in window | Still active |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline | 17 | 6,846 | 3,058 | 2,690 | 368 |
| Baseline | 29 | 6,815 | 3,055 | 2,682 | 373 |
| Revised | 17 | 6,724 | 3,039 | 2,677 | 362 |
| Revised | 29 | 6,902 | 3,069 | 2,690 | 379 |

For baseline seed 17 all 9,906 records matched the observer-off control exactly after allowing for line order. They included 6,846 moves, 3,058 contracts, the final date and draw, and the next three draws. One loan in each build closed before its agreed end without an observed return decision. Both remain in the denominator only.

### Early returns by reason

Each rate uses all loans in that seed with an agreed end inside the window. Days show the median with the range in parentheses. Home use counts spells with at least one senior appearance, followed by total appearances and minutes. A player can appear in more than one spell.

| Build | Seed | Decision | Returns | Per 100 | By day 60 | Days | Played at home | Games | Minutes |
| --- | ---: | --- | ---: | ---: | ---: | --- | ---: | ---: | ---: |
| Baseline | 17 | Borrower surplus | 89 | 3.31 | 4 | 149 (51–275) | 31 | 188 | 6,909 |
| Baseline | 17 | Parent, playing time | 157 | 5.84 | 14 | 223 (45–300) | 55 | 233 | 9,589 |
| Baseline | 17 | Parent, squad depth | 60 | 2.23 | 18 | 175.5 (30–282) | 44 | 241 | 11,910 |
| Baseline | 17 | **All** | **306** | **11.38** | **36** | 197 (30–300) | 130 | 662 | 28,408 |
| Baseline | 29 | Borrower surplus | 69 | 2.57 | 3 | 149 (53–294) | 12 | 51 | 2,276 |
| Baseline | 29 | Parent, playing time | 136 | 5.07 | 15 | 220.5 (39–293) | 50 | 225 | 9,168 |
| Baseline | 29 | Parent, squad depth | 67 | 2.50 | 17 | 208 (30–295) | 47 | 226 | 10,868 |
| Baseline | 29 | **All** | **272** | **10.14** | **35** | 205.5 (30–295) | 109 | 502 | 22,312 |
| Revised | 17 | Agreed borrower release | 1 | 0.04 | 0 | 155 | 1 | 16 | 1,167 |
| Revised | 17 | Parent, playing time | 12 | 0.45 | 0 | 251 (170–311) | 5 | 22 | 856 |
| Revised | 17 | Parent, emergency | 0 | 0.00 | 0 | — | 0 | 0 | 0 |
| Revised | 17 | **All** | **13** | **0.49** | **0** | 251 (155–311) | 6 | 38 | 2,023 |
| Revised | 29 | Agreed borrower release | 1 | 0.04 | 0 | 152 | 1 | 20 | 1,779 |
| Revised | 29 | Parent, playing time | 14 | 0.52 | 0 | 237.5 (178–299) | 6 | 36 | 2,205 |
| Revised | 29 | Parent, emergency | 0 | 0.00 | 0 | — | 0 | 0 | 0 |
| Revised | 29 | **All** | **15** | **0.56** | **0** | 236 (152–299) | 7 | 56 | 3,984 |

### What happened after the return

The evidence checks passed for all 28 automated early returns. The parents recalled 26 players for persistent underuse. Borrowers initiated two agreed releases. Both releases and 11 of the recalls led to senior football at home. In the remaining 15 cases, the player made no senior appearance at home before the planned end, down from 339 cases in the baseline. No subsequent transfer was recorded for those 15 players during that interval. The review establishes an opportunity, and the coach still chooses the team.

For example, seed 17 produced the same left-back loan in both builds. Player `2000210532` went from club 686 to 945 on 26 August 2026 through 17 May 2027. Under the original rules the borrower sent him back on 28 October after seven eligible games without a minute. He played no senior football at home before the agreed end. Under the revised rules he stayed until 28 January, by which time he had played four minutes in 21 eligible games. The clubs then agreed to end the loan. He played 1,167 minutes in 16 first-team appearances at home before 17 May.

Two releases and no emergencies are too few to estimate their typical frequency. Controlled tests in [the return process](../../core/src/country/result/end_of_period.rs) exercise a successful agreed release, a permitted playing-time recall and an emergency recall for an uncovered position. They also check that the October loan stays in place, an available substitute prevents an emergency and two foreign borrowers cannot fill one opening twice.

## What counts

The census follows new loans registered from 1 August 2026 through 31 July 2029 in England, Germany and Italy. Each player registration counts once, including a loan recorded in two countries. For the rate denominator the agreed end must fall before 1 August 2029. A club can make more loans once its earlier decisions change, so the two builds can have different denominators.

The numerator counts only automated returns strictly before the agreed end. The baseline hook recorded the initiating branch while the decision was still available. It distinguished a borrower surplus return from a parent recall for minutes or a thin position group. The new hook reads the decision stored on the individual loan. It checks the parties, dates, parent career entry and the evidence for the route. Expiry, editor cancellation and a move directly to new ownership contribute no early return.

Elapsed days run from registration to actual return. The 60-day column includes day 60. Home use counts competitive senior appearances and minutes after the return and before the original end, stopping at departure or a new loan. Youth games stay separate. A projected opportunity does not guarantee a start.

## Reproduction

Both builds used the same match stub and eight country workers. The original executable came from `1baedf534077244ddeb57e3bd5995c2611f3eab1` with measurement hooks added before changing either decision. The second executable included the reviewed return rules and evidence checks. Later edits to the history links, page presentation and tests left these decision rules unchanged. Each process used a separate output file. The build hashes below identify the executables used for the measurements.

| Executable | Workspace version | SHA-256 |
| --- | --- | --- |
| Baseline | 1.9.390 | `CF5C51EBCB3CE0E68754704C06C262579F5E437B7CEB0C374D2C4259CE5D9287` |
| Reviewed returns | 1.9.395 | `91B1B7CA1B4516F3D5FF7FF04ED3D23677EAF4E23333DE0D2B38F4C4AC355A0B` |

Build each revision and copy its test binary to a distinct path. Set `$label` to `before` or `after` for the corresponding build.

```powershell
cargo test -p open_football --profile fast --features match-stub tests::loans
$binary = Get-ChildItem target/fast/build/open_football/*/out/open_football-*.exe |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
Copy-Item -LiteralPath $binary.FullName -Destination "target/loans-$label.exe"
$exe = Get-Item "target/loans-$label.exe"
$env:LOAN_BUILD = (Get-FileHash -LiteralPath $exe.FullName).Hash
$env:LOAN_WORKERS = '8'
$env:LOAN_DAYS = '1096'
$env:LOAN_COUNTRIES = '765,771,776'
$runs = @('17-full', '29-full')
if ($label -eq 'before') { $runs += '17-off' }
foreach ($run in $runs) {
    $env:LOAN_SEED, $env:LOAN_CHECKS = $run.Split('-')
    $log = Join-Path $exe.Directory.FullName "loans-$label-$run"
    $process = Start-Process -FilePath $exe.FullName -WindowStyle Hidden -PassThru -Wait `
        -RedirectStandardOutput "$log.log" -RedirectStandardError "$log.err" `
        -ArgumentList @('--ignored', '--exact', 'tests::loans::shipped_loan_market', '--nocapture')
    if ($process.ExitCode -ne 0) { throw "Census failed for $run" }
}
```
