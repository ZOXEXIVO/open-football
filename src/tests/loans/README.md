# Loan census

Run the ignored test alone. It installs process-wide worker pools and observation hooks. For example, in PowerShell

```powershell
cargo test -p open_football --profile fast --features match-stub tests::loans
$exe = Get-ChildItem target/fast/build/open_football/*/out/*.exe | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$env:LOAN_BUILD = (Get-FileHash -LiteralPath $exe.FullName).Hash
$env:LOAN_SEED = '17'
$env:LOAN_WORKERS = '8'
$env:LOAN_DAYS = '215'
$env:LOAN_COUNTRIES = '765,771,776'
$env:LOAN_CHECKS = 'full'
& $exe.FullName --ignored --exact tests::loans::shipped_loan_market --nocapture > target/loans.log
python -B src/tests/loans/report.py --test
python -B src/tests/loans/report.py target/loans.log
```

Use `all` for the shipped international market. Use `deals` to skip the detailed candidate census and `off` for a decision control with no observers. Each complete log produces run, club and league TSVs plus a talks table if negotiations opened. Windows overlap. Filter to a single window type and use `complete=1` for comparisons. The detailed set holds at most 64 × 131,072 identities over the run and reports when distinct counts become lower bounds. A check can recur and a pairing can pass through several decisions. Examples are bounded per decision and route. The weakest component of a failed joint price is descriptive. Only an explicit refusal is a refusal.

## Three-country diagnosis before corrections

Base `0973707a0` with measurement changes, fast match-stub executable SHA-256 `54A1A4D4F1A7D7A20DFEC5672C29A610DF52CD80B128EC210795D7A618E9E4BB`. England, Germany and Italy, seed 17, eight workers, 1 August 2026 through 3 March 2027 inclusive. This starts mid-window and omits trading partners. All three windows in the generated tables are incomplete.

| Decision | Checks | Distinct player, owner and borrower triples |
|---|---:|---:|
| Loan scans and broadcasts | 28,164,184 | 1,015,829 |
| Parent closed | 478,912 | 44,786 |
| No registration place | 13,148,872 | 433,080 |
| No projected role | 13,700,231 | 695,973 |
| Role projected | 679,617 | 90,457 |
| Fee room exhausted | 614 | 265 |
| Wage room exhausted | 156,484 | 13,603 |
| Joint score passes | 11,158 | 5,521 |

The distinct set did not truncate. There were 5,621 advertised listings for 5,393 player–parent pairs, plus 775 synthetic listings. The scans and broadcasts produced 1,394 approaches and opened 1,389 negotiations. Shortlists opened 1,386 more. Across all routes the 2,775 negotiations involved 2,264 triples. There were 1,314 importance refusals, 268 other seller refusals, 266 borrower withdrawals, 263 player refusals, 255 price refusals before agreement, 230 unrecorded reasons and one failed medical. Of 178 agreements, six failed reservation and 172 matched one borrower registration each. No talks remained open. Only five spells had ended.

### Cases

- **Repeat defect.** Market 776, talks 1 and 2. On 3 August Lecce (1141) offered player 2000374818 to Sassuolo (3800256). On 4 August the parent called him too important. The listing route reopened the same day at the same zero fee and 74,649 annual contribution. Both proposed shares were under 0.01%. This pairing had six broadcasts and twelve listing approaches. Across the trace, 223 bids followed a refusal by at most one day, including 166 importance refusals and 34 transitions between broadcast and listing. The short interval alone cannot prove unchanged circumstances.
- **Request defect.** On 14 August Barnet (605) skipped right-back request 2 at minimum 76 before testing a player. The line check used the minimum as a hypothetical arrival. This happened 8,599 times across all roles. The trace cannot say how many would have passed the remaining checks.
- **Binding restrictions.** On 1 August player 2000175081 of 2247 failed the place check at 935 (36 main players) and the separate football projection at 899. These are different failures. Market 765 talk 2152 for 2000366395 failed its medical on 1 February 2027.
- **Needs further evidence.** Market 765 talk 4 for 2000189651 at 656 was withdrawn on 14 August at medical. Market 776 talk 488 for 2000295883 at 1181 failed reservation on 9 January despite a zero fee. The generic price code does not establish a cash shortage. Market 765 talk 93 for 2000110071 closed without a reason on 20 August.
- **U18 opportunities.** Six of eight players younger than 18 went to a lower tier. Player 2000582006, age 16, signed on 6 September and played 1,852 minutes in 23 appearances by cutoff. Keeper 2000560976, also 16, went down a tier on 26 August and had zero minutes in 34 eligible matches. Both spells remained open.

## Reading the evidence

- The run table gives seed, mode, workers, executable digest and exact dates. The talks table keeps the last state per market and negotiation, the opening date, final observed terms, any agreement date and the separate diagnostic decision. The log retains intermediate phases. A price code at reservation alone cannot explain a withdrawal. The residual shortlist label identifies approaches outside the instrumented scans and broadcasts.
- Each counted loan had one player in the borrower's squads at receipt, a borrower contract matching the end date, a parent contract and the expected owner. The report checks both clubs and the player against the final negotiation, counts moves without a negotiation ID separately and rejects inconsistent totals. Identical receipts share a registration key. Later spells for the same player count separately. `signed` and `loan_players` count distinct people per receiving club and window. The league totals sum those club counts.
- The club table includes every participating club even when there were no arrivals. It checks the receiving division at registration, then groups that club's summer and season business by the division after promotion at the 3 September checkpoint. Snapshots of main squad size, payroll, loan stock, young players, promises, keepers, fee reservations and wage budget use the last club observation by that checkpoint, usually 1 September. `active_opening` uses the start of the window. These are stocks, separate from new signings.
- The annual comparison uses all incoming spells in June–May. The market census uses August–July. Summer runs 1 June through 3 September inclusive and counts known first-team arrivals. Outbound includes all squads. Non-main sources include reserve and B teams. Some original sender teams were missing in the baseline. The corrected probe reads the parent team from the loan contract when available. `under18` uses age on the registration date. `u18_squad` uses the sending team. A drop in tier requires two ranked divisions of the same country. These counts can overlap.
- Usage follows each cohort to the end of its loan or the run cutoff, including matches after its signing window. Closed, observed spells supply appearances with positive minutes, starts and minutes in competitive first-team fixtures. Eligible means available for selection. Zero eligible fixtures, eligible but unused, missing observations and open loans are separate. Among zero-eligibility spells, `no_team_fixtures` counts those without an observed borrower match from the day after signing through the end of the spell, when the club has fixture coverage and the run has no missing games. Non-main minutes are separate too. The promise comparison uses the contracted minimum appearances against observed first-team appearances. Injuries, early returns and fixture counts can explain a shortfall. `youth_minutes` and `youth_games` cover non-loanees aged 21 or younger and competitive first-team fixtures in the window.
- [UEFA European Club Talent and Competition Landscape, September 2026](https://cdn.vev.design/private/aTCxVXgBbmVvmw45NvpIseApVuy2/3d37u0-uefa-european-club-talent-and-competition-landscape-september-2026.pdf#page=29) gives summer 2026 senior signings on page 29 and 2025/26 outbound and inbound loan averages and usage on pages 46–47. See also page 110. `report.py` records the rates. For each comparison, multiply each rate by the participating clubs in that division that year and divide the sum by the total club observations. Scotland is missing from the simulation. The same June–May cut is used for summer-calendar countries. Calendar years, competition schedules, junior coverage and the simplified match mode all limit comparability.

## Regression coverage

| Scenario | Evidence |
|---|---|
| Repeated observations, disabled observer and negotiation identity | `daily_looks_share_a_pair_but_do_not_create_talks`, `observing_repeated_loan_scans_preserves_the_offer_registration_and_next_draws` |
| Pending offers, failed agreements and receipts | `agreement_alone_is_not_delivery_and_ids_are_local`, `test_receipts_and_unsettled_talks` |
| Paid loans, internal moves, promotions, repeats, zero and missing usage | `loan_audit_a16_counts_external_registrations_only`, `test_arrivals_and_membership` |
| Hidden ability, incomplete evidence, a new report and its expiry | `loan_evidence_survives_hidden_changes`, `loan_pricing_uses_the_assessed_minutes_and_the_parent_can_offer_a_starting_shirt` |
| Right-back vacancy, full squad, overlapping commitments, inadequate wages | `a_full_defensive_group_can_borrow_an_u18_right_back_for_the_lower_division`, `a_borrower_without_wage_room_cannot_claim_a_funded_clubs_target` |
| Development, senior cover and player preference | `lower_tier_right_back_can_register_from_the_u18s_or_as_senior_cover`, `a_division_under_his_floor_is_not_football_he_plays` |
| Refusal across routes, new cover, other parties and expiry | `new_first_team_need_stops_a_parent_invitation_until_cover_or_expiry` |
| New acquisitions, inherited youth plans and loan returns | `same_window_signing_is_protected_before_the_owner_or_borrower_calls`, `a_pathway_for_an_existing_u18_player_is_not_a_new_purchase`, `returning_to_the_parent_does_not_make_an_u18_a_new_purchase` |
| Agreed shirt still available or taken before delivery, refund and replay | `a_paid_loan_keeps_its_shirt_or_refunds_the_reservation_if_an_arrival_takes_it`, `replaying_an_agreed_loan_keeps_its_registration_and_fee_settled_once` |

## Three-country replay after corrections

Same countries, dates, seed and workers. Final fast match-stub executable SHA-256 `37DF606EE45AC52EA2FFBFD22B7077BDCD25DD60A19CF86780A5AC988B1A3431`. A first replay (`A35229FE…`) found another mismatch. On 26 and 28 August 2026 Newcastle turned down player 2000570153 at the same 127,887 contribution and 80% share. A new teammate could change cover while leaving a recent signing commitment intact. The signing test failed on that build. All searches now check the owner's registration calendar before asking. A recorded return to the same parent does not establish a purchase. The owner can still open a development pathway for an acquisition.

| Measure | Before | Final |
|---|---:|---:|
| Evaluations | 28,164,184 | 66,479,034 |
| Distinct triples evaluated | 1,015,829 | 1,289,773 |
| Negotiations / distinct triples | 2,775 / 2,264 | 2,433 / 2,378 |
| Importance refusals | 1,314 | 12 |
| Next-day or same-day attempts after failure | 223 | 10 |
| Agreements / reservations lost / delivery failures | 178 / 6 / 0 | 594 / 10 / 15 |
| Registered / closed at cutoff | 172 / 5 | 569 / 27 |
| Under 18 / moved down domestically | 8 / 6 | 74 / 52 |

The final scans no longer skip whole requests on a group count. There were 682,196 distinct triples with insufficient evidence and 347,497 below the brief. Projected roles covered 117,086 triples and 20,004 passed joint pricing. Evaluation work increased. These overlapping sets cannot be added. Nine of the ten rapid reattempts followed an unrecorded reason and one a failed medical. None followed an importance refusal. The original Lecce pairing never opened. The remaining 12 importance decisions were fresh sporting assessments, including goalkeeper 2000452464 on 22 August 2026. A changed role stopped talk 765/2 on 18 August. Talk 776/449 failed reservation on 6 January 2027 despite a zero fee. Talk 776/23 failed delivery on 22 August 2026. These two records do not establish which individual condition failed. Nine of the fifteen delivery failures had a changed role, schedule or commitment at the final check. The other six remain unclassified.

The 52 younger players moving down included 50 from U18 squads. Another 49 aged 18 or older also went down from those squads. Arsenal’s 16-year-old 2000582006 joined Barnet on 28 August 2026, first played on 12 September and reached 2,496 minutes in 33 appearances and 30 starts. At West Bromwich Albion, Arsenal’s 16-year-old 2000581936 made 29 starts while Bournemouth’s 16-year-old 2000580014, signed on 26 August, was unused in 36 eligible matches. Both deals were still active. The 215-day trace leaves 542 loans open.

An intermediate full-world check (build `69950BE5…`) caught a contract failure on 30 June 2027, talk 791/1930 for player 58039316 from Krasnodar to Rubin. The borrower had a loan record but the parent ownership assertion failed. The new regression `parent_contract_lost_before_registration_cancels_the_loan_and_returns_the_fee` reproduced a registration after the contract was removed. It now checks a missing, due or expired contract, both rosters, the fee refund and the history. Two cross-border test fixtures and the loan history fixture now supply a valid parent contract for successful moves.

The next build (`1E18CB18…`) recorded the missing rights and withdrew talk 791/1930 on the same day. Its full-market fixture check reproduced a 7–15 December 2026 loan for 16-year-old 2000588044 from the second tier to Deportivo Merlo in the third. The borrower played on 5 December and then on 6 February. A weekly estimate still promised one appearance. `a_lower_division_must_have_fixtures_left_for_an_u18_loan` failed before the correction. The projection now reads the published league programme plus known cup dates, uses the workload estimate for unpublished programmes or longer terms and rechecks the remaining opportunities against the agreement at delivery.

## Verification

- The final core transfer, negotiation, coach projection and squad status filters passed 1,242 tests by default and 1,243 with `match-stub`. The latter also ran three fast census tests in the application, with the shipped simulation ignored by default and executed separately. Both Python report tests passed.
- `cargo test --workspace` passed 7,251 tests with no failures. The 27 ignored cases cover 14 core calibration, selection, size and diagnostic tests, one baseline regenerator, three database audits or selection tests, the career journey and eight web previews or media fixtures. This command excludes the feature-gated census. Regression failures found during development included hidden pending levels and option values, youth assignment on delivery, protection blocking the owner's own pathway, and invitations to bid on protected acquisitions. The final focused and workspace runs passed.
- `cargo build --workspace` succeeded. The web build printed its match viewer size. There were no compiler or Clippy warnings. `cargo test -p core --test function_structure` passed 13 tests and skipped the baseline regenerator. Strict OpenSpec validation passed.
