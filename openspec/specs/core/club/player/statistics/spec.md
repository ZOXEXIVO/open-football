# core/club/player/statistics Specification

## Purpose

Give the player and recruiting clubs an attributable record of his official senior football, including the first few appearances of a spell still in progress.

## Requirements

### Requirement: An official appearance belongs to the side that fielded the player

A confirmed start or entry as a substitute in a senior club league, domestic cup or continental cup SHALL contribute one appearance for the side that fielded the player as soon as the result is applied. The record SHALL distinguish starts from substitute appearances and retain known minutes, the competition, the period and the standing of that side at the time. Reapplying the same result SHALL yield one appearance. An unused bench place, a friendly, an age-group fixture or an international cap SHALL contribute zero club appearances to this record.

#### Scenario: An academy player comes on twice for Madrid

- **WHEN** an 18-year-old registered with Real Madrid's youth side comes on for the first team for eight minutes in the league and three minutes in a cup tie
- **THEN** his current record shows two Real Madrid first-team substitute appearances, eleven minutes and both competitions before a move or season end

#### Scenario: Starting and making the bench

- **WHEN** he starts a continental cup tie, is substituted after 60 minutes and spends the next match on the bench
- **THEN** the two fixtures add one first-team start and 60 minutes

#### Scenario: A B team playing senior opposition

- **WHEN** he plays for Castilla in a senior league and then plays a first-team friendly
- **THEN** his official record names Castilla and its division, and his Real Madrid first-team count is zero

#### Scenario: A substitute has no rating

- **WHEN** the official result confirms that he came on in stoppage time, with zero completed minutes or no individual rating, and that result is delivered twice
- **THEN** he has one used-substitute appearance, with only the minutes actually recorded

### Requirement: A player's evidence survives each change of spell

The player's record SHALL account once for the active spell, earlier spells in the same season and completed seasons. A loan SHALL attribute football to the borrower. A release, free signing, permanent move, loan return or season rollover SHALL preserve what was known at the time of play. Older records SHALL contribute the senior appearances they substantiate, with unknown minutes, side or level identified as such. Membership, nationality and an assumed debut SHALL supply zero evidence of named first-team appearances.

#### Scenario: Loan, release and signing in the same season

- **WHEN** a player makes two cup appearances for his parent and starts six league matches for a borrower, then returns, is released and signs elsewhere
- **THEN** all three clubs can read two parent appearances and six borrower starts from his public career record, with the same totals after season rollover

#### Scenario: A career imported without minutes

- **WHEN** an older record documents two substitute appearances for a known first team in a specified season and omits the minutes
- **THEN** the evidence supports those two appearances with unknown minutes and season-level dating, and carries less certainty about his involvement than a timed match record

#### Scenario: Only the academy or employer is known

- **WHEN** an unattached player's history names a famous former employer but supplies no senior appearances
- **THEN** the employer remains part of his career history and supplies zero verified first-team appearances

#### Scenario: An imported season gives appearances without a role

- **WHEN** an older season row documents two senior appearances and gives neither the split between starts and substitutions nor the minutes
- **THEN** the record reports two appearances with unknown involvement, and gives the player only the credit those facts support

### Requirement: Continental experience identifies the tournament and the football played

For a senior continental club fixture the record SHALL retain the competition, fielding side, fixture date, participation and known minutes. It SHALL preserve the round and opponent or standard of opposition when the fixture supplies them. The tournament record SHALL describe a subset of the player's official appearances. Qualification by his club, registration for the tournament and watching from the bench SHALL each yield zero appearances.

#### Scenario: An 18-year-old appears in both legs of a Europa League tie

- **WHEN** a teenager plays the last ten minutes of the first leg of a Europa League quarter-final for his borrower, starts and plays 65 minutes in the return leg, and the second result is applied twice
- **THEN** his career shows two Europa League quarter-final appearances for that borrower, one start and 75 minutes, contributing exactly two appearances to his senior total

#### Scenario: The squad reaches the Champions League final

- **WHEN** a player appeared in the group stage, was an unused substitute in the semi-final and travelled with the squad for the final
- **THEN** his record credits the group-stage appearance and identifies that as the furthest round in which he played

#### Scenario: The historical record identifies only the cup

- **WHEN** one older row documents two Copa Libertadores appearances without a round or minutes and another documents only two unspecified senior cup appearances
- **THEN** the first supports competition-specific experience with unknown round and minutes, and the second contributes only general senior cup evidence

### Requirement: A loan return records its cause and the parent spell it restores

When a player returns from loan, his record SHALL retain the scheduled end when known, effective return date, cause and the parent spell restored by that return. The cause SHALL distinguish contractual expiry, an agreed borrower return, a parent recall for persistent underuse, a parent recall for emergency cover and an editor cancellation. Each automated early return SHALL retain the initiating club, intended first-team role and evidence used at the time. For underuse this includes known eligible first-team opportunities, minutes played, any agreed share and the review dates. For an emergency this includes the uncovered position and fixture. A later evaluation of his performances SHALL remain separate. The association SHALL survive season rollover, squad changes and a later loan. A recorded return SHALL take precedence over inferred dates. A legacy record without the marker SHALL remain readable using the best recorded chronology.

A qualifying return SHALL place the parent above the final borrower row when they share the same latest campaign. A higher borrower season keeps priority over a lower return season, including while the parent is current. A return event alone SHALL NOT make a closed, empty parent registration visible, move a pre-loan appearance above the loan or give a later club the protection of the first career record.

#### Scenario: Return after a two-season loan

- **WHEN** a player spends two consecutive seasons on loan, returns to his parent and plays there in the same season as the final loan row
- **THEN** the return is recorded against the season it happened in
- **AND** the parent row sits above the final loan row, and both loan seasons remain adjacent

#### Scenario: Return without a parent appearance

- **WHEN** a player spends two consecutive seasons on loan and the restored parent spell closes with no official appearances in the campaign already represented by that loan
- **THEN** the return is recorded
- **AND** the empty return is hidden and any separate first career record survives
- **AND** the two loan seasons remain adjacent

#### Scenario: A pre-loan parent spell stays below the loan

- **WHEN** a player appears at the parent before a loan in that same campaign and has no current or played return in it
- **THEN** that spell keeps its real chronological place below the loan
- **AND** it is not mistaken for a return because its dates are close to the loan's end

#### Scenario: A recall is recorded as a recall

- **WHEN** a parent recalls a player before the loan's agreed end and the player appears for the parent in the final loan season
- **THEN** the record names the recall as the cause
- **AND** the parent row is placed above the loan without creating a future phantom loan season

#### Scenario: An empty recall does not extend the loan

- **WHEN** a player is recalled during a loan and the return campaign is represented by that loan and closes without a senior appearance at an established parent
- **THEN** the career retains the actual borrower campaigns without an extra parent return or any future loan season

#### Scenario: A legacy save without the marker still reads correctly

- **WHEN** a player's record was written before return causes and parent-spell origins were stored
- **THEN** the career history uses the existing chronological fallback to place the parent row
- **AND** reading the record does not drop or duplicate a loan season

#### Scenario: Cancellation followed by another loan on the same day

- **WHEN** a player returns from A through cancellation and leaves for B that day within the same campaign
- **THEN** the career records the cancellation of A and places B above A without an empty parent stop between them
- **AND** any later recall from B retains its own cause and cannot reorder A above B

#### Scenario: The same clubs arrange two loans

- **WHEN** a borrower returns a player for lack of minutes and the parent recalls him for emergency cover during a later loan to the same club
- **THEN** each registration keeps its own dates, decision and evidence even if both restore the same parent spell

#### Scenario: The player also played at youth level

- **WHEN** the player records five youth appearances and zero first-team minutes before an early return
- **THEN** his playing record retains the youth games while the decision records zero delivered first-team minutes

#### Scenario: An older return has no specific reason

- **WHEN** an earlier record shows the loan ended before the agreed date with only a generic end marker
- **THEN** the record preserves the dates without assigning a club, sporting reason or editor action to the return

### Requirement: Career-history visibility is evidence-based

The career history SHALL preserve the earliest actual club registration in the player's whole recorded career, even with no senior appearances, fee or days before departure. Resolve it before hiding any rows. A squad without its own career identity, including youth or reserve squads, SHALL appear only under its club's main team. A senior B or Second team that has its own identity SHALL keep its own official games. A later owner, a return, a re-signing or a generated placeholder SHALL NOT inherit first-club protection.

The history SHALL retain the current club from registration, each genuine loan and every spell with an official senior appearance. A start or an appearance as a substitute in a senior league, domestic cup or continental cup qualifies. An unused substitute, youth game, friendly or international cap does not.

A visible loan SHALL hide the corresponding parent's redundant zero-appearance registration, even when it covers most of the campaign, carries a paid fee or records a free signing. The first registration and the actual current club remain protected. The relationship SHALL follow the move or the recorded career sequence. Sharing a season number SHALL NOT establish it. An omitted parent fee SHALL NOT appear on the borrower or change the transfer history.

The career SHALL keep at least one entry for each season supported by a real registration. A discarded placeholder cannot be the only representative of such a season. In a completed season with only permanent registrations and no official games, the last real club SHALL represent the season, with the first career club also protected if distinct. A longer earlier stay SHALL NOT displace the final club.

In a season with senior play, a paid or explicitly free permanent signing SHALL keep its own row even for a short stay, subject to the loan and buyout rules. An empty prior stay without a new signing SHALL NOT earn a second row merely through time at the club. The career SHALL preserve an internal quiet season between records of the same club when there is no intervening departure. A confirmed period without a club SHALL NOT add a club or free-agent row.

A recorded loan with missing dates SHALL remain visible even when the player made appearances elsewhere that season. A future agreement or a known automatic placeholder SHALL NOT count as a real registration. A confirmed same-day cancellation SHALL preserve the loan.

#### Scenario: A paid or free signing followed immediately by a loan

- **WHEN** a player with a previous season at Torino joins Juventus for €2M or on a free transfer, plays no official games for Juventus and goes on loan to Bari in the same campaign
- **THEN** the history shows the Bari loan followed by Torino without an empty Juventus row
- **AND** the transfer record keeps the signing terms

#### Scenario: Long empty parent spell on either side of the loan

- **WHEN** an established parent has no official games and holds the player's registration at home for 60% of the season before a loan or after a return
- **THEN** the closed season shows the borrower without an extra parent registration in either case

#### Scenario: Zero-appearance parent return beside a loan

- **WHEN** a player's empty return to his parent is now historical, there was no official senior appearance and the loan represents that campaign
- **THEN** the return row is hidden
- **AND** the loan represents the season without removing an earlier first club

#### Scenario: One official appearance keeps the parent row

- **WHEN** the player returns from a loan and makes one official senior appearance for his parent in the same season
- **THEN** the parent row is shown above the loan
- **AND** the appearance prevents the row from being hidden as an empty registration

#### Scenario: Debut registration beside a loan

- **WHEN** the first record is a parent registration and the player leaves immediately on a loan in that same campaign without a senior appearance
- **THEN** the first club remains once below the loan at zero appearances, both before and after the first season closes
- **AND** an empty registration of that club in another loan campaign receives no such protection

#### Scenario: Quiet season without a loan

- **WHEN** the player only has a short permanent registration in a season and makes no official appearance there
- **THEN** the season remains visible with one zero-appearance record, even when the duration is unknown or less than 40%

#### Scenario: An established player spends the season at two clubs without a game

- **WHEN** a player with Torino in his previous season spends 70% of the next at Torino and 30% at Milan after a free transfer, plays at neither and leaves Milan
- **THEN** only Milan with zero games and the free transfer represents that season
- **AND** the previous Torino season remains unchanged

#### Scenario: A paid stay without a match precedes a permanent sale

- **WHEN** Torino's former player spends either 10% or 60% of a season at Juventus after a €2M purchase and plays no games before joining Milan for €3M and playing ten times with no loan
- **THEN** Milan with ten and its fee appears before Juventus with zero and its own fee, followed by the previous Torino season

#### Scenario: A short free signing outside a loan

- **WHEN** Juventus signs an established player for free, keeps him for 10% of the season without an appearance and sells him to Milan where he plays ten games
- **THEN** the table shows Milan with ten and Juventus with zero and a free-transfer label, then the previous Torino season

#### Scenario: A continuing club without a signing or appearances

- **WHEN** an established player spends the first 60% of a new campaign at Torino without appearing, then transfers to Milan and plays ten games without a loan
- **THEN** Milan represents that campaign and the previous Torino season remains visible with no extra empty Torino row

#### Scenario: A missing year at the same club

- **WHEN** Juventus is recorded in 2025/26 and 2027/28 with no move, release or loan between them
- **THEN** the history includes Juventus 2026/27 with zero games and no new fee
- **AND** a documented loan covering that year would represent the season instead

#### Scenario: The player was without a club for a season

- **WHEN** Juventus releases the player after 2025/26, he is unattached for all of 2026/27 and Milan signs him for free in 2027/28
- **THEN** Milan 2027/28 precedes Juventus 2025/26 with no entry in between

#### Scenario: A recorded loan lacks dates

- **WHEN** an older record contains Juventus with eighteen games and a Bari loan with zero in the same season and the loan has no dates, transfer event or contract
- **THEN** both records survive with the loan flag on Bari and the career total remains eighteen
- **AND** missing dates alone do not prove a zero-day placeholder

#### Scenario: A dropped loan does not erase the season

- **WHEN** a known automatic zero-day placeholder or a short, empty continuation of an earlier loan is dropped and only the real parent registration remains for the season
- **THEN** the parent row is the season's sole record and is shown

#### Scenario: An established player moves to another parent

- **WHEN** a player already has a career record at A and a later parent B lends him without a senior appearance at B that campaign
- **THEN** the redundant registration at B stays hidden even if it is the only entry for B
- **AND** this also applies if the later parent is A again after a permanent departure

#### Scenario: A loan starts before the first match

- **WHEN** a player is registered with a borrower today with no games or elapsed days and has already played for the parent in the same campaign
- **THEN** the active borrower is visible with zero appearances and a loan flag above the parent
- **AND** a real short spell ended by a recall remains visible even if the player never appeared

#### Scenario: A current return becomes a historical registration

- **WHEN** a previously established player has returned and is currently registered at the parent before his first game back in the same campaign
- **THEN** the current registration appears above the finished loan
- **AND** when this campaign closes with no senior appearance the redundant registration disappears and the loan remains

#### Scenario: A loan is registered and cancelled on the same day

- **WHEN** a confirmed loan to Bari begins and ends on the same day and the player is already back at Juventus with eight appearances
- **THEN** the table shows Juventus with eight followed by Bari on loan with zero
- **AND** an unregistered agreement or automatic placeholder alone cannot create a loan

#### Scenario: An older career has incomplete loan data

- **WHEN** the earliest career record identifies the first club in the same campaign as its first loan but the loan lacks a parent link or dates
- **THEN** the recorded first club still appears once below the loan

#### Scenario: An imported career begins on loan

- **WHEN** the only known record is a borrower and no evidence names a previous club
- **THEN** the history shows the borrower without inventing a parent

#### Scenario: The initial registration was lost at season end

- **WHEN** the first documented move identifies a previously registered youth player leaving his first club on loan and the closing season no longer has a separate parent row
- **THEN** the history restores that documented first club and its departure campaign once, with zero senior appearances
- **AND** the restoration contributes no fee or extra match

#### Scenario: Overlapping seasons do not make a club the parent

- **WHEN** another club has an independently qualifying registration or an official senior appearance in a campaign overlapping the loan
- **THEN** the presence of that loan does not suppress the other club's row or transfer its figures to the borrower

### Requirement: Club history follows the campaigns and order of actual spells

Each club's history SHALL use the local campaign of the historical division. For a loan use the borrower's league. For a return or onward move use the destination's league. A change of division or squad within the borrowing club SHALL NOT end the loan.

The table SHALL always sort by descending campaign opening year, including active registrations. Within a season the history SHALL keep adjacent campaigns of the same loan together where possible, then use the actual order of qualifying visits, newest first. If preserving adjacency would violate descending seasons or discard official play, the season order and official rows SHALL take priority. Within the loan campaign, senior teams with official appearances SHALL keep their own figures. A B or Second team follows the first team if both played. If only that secondary side played, it represents the loan without an empty first-team duplicate.

The current borrower SHALL be visible immediately. A loan registered after the receiving league's playing window belongs to the upcoming campaign. An unplayed loan still running at the close with less than 30% of the season remaining on arrival SHALL carry into the next campaign without an additional closing row. When a continuing loan ends, an unplayed final campaign covering less than 40% of its playing window SHALL be omitted if the earlier loan campaign remains. At exactly 30% remaining on arrival or exactly 40% covered on departure, the respective campaign stays visible. Neither rule removes a completed standalone loan, an empty middle year or any official contribution.

The history SHALL combine repeated visits to the same team in the same campaign, division and loan or permanent status. Each resulting row SHALL take the place of its latest qualifying visit. A loan and a permanent spell with appearances SHALL remain distinct, each with its own competition details. When the same borrower buys the player in that campaign and he has no permanent appearance there, one loan row SHALL represent the club, including when it is still current. That row SHALL carry the completed purchase amount or explicit free signing once if known. This exception SHALL NOT move a fee paid by another club onto the loan. An empty closed return cannot change the position of earlier appearances.

The same dated career facts SHALL produce the same ordered rows and statistics before and after a routine snapshot or repeat read. The history SHALL count every official contribution once and SHALL NOT create a club, fee, appearance or future loan season from a gap, an expired registration or a second snapshot. An older record lacking a league calendar or exact dates SHALL retain its documented campaign and use a deterministic chronological fallback.

#### Scenario: A loan starts between seasons

- **WHEN** a player with fifteen Juventus games in 2026/27 joins Bari on 10 June in a league whose matches ended in May and which has yet to roll over
- **THEN** Bari 2027/28 on loan with zero appears immediately before Juventus 2026/27 with fifteen
- **AND** closing the prior season adds no 2026/27 Bari row

#### Scenario: A late arrival continues into the next season

- **WHEN** a player joins Bari on loan with 10% of the season left, makes no official appearance there before the close and stays on loan for twelve games the next season
- **THEN** the loan appears once in the new campaign and the fifteen Juventus games stay in the closing campaign
- **AND** a real appearance before the close would keep both borrower campaigns

#### Scenario: A short empty continuation ends after rollover

- **WHEN** a loan with fifteen games in 2026/27 ends ten days into 2027/28 without another game and the player then plays seven times for his parent
- **THEN** the history shows the parent 2027/28 with seven and the borrower 2026/27 with fifteen without an empty borrower season in between
- **AND** an official appearance in the new borrower campaign would keep that campaign

#### Scenario: The later spell has the lower opening year

- **WHEN** a player leaves a calendar-year club in March 2027 for a loan at an August-to-May club during 2026/27 and remains there for 2027/28
- **THEN** the order is the visible former club 2027/28, borrower 2027/28, then borrower 2026/27
- **AND** the opening year of the former club cannot split the borrower rows

#### Scenario: A league game later in spring has a smaller season label

- **WHEN** a player has eighteen Östersund games in 2026, plays five more there in spring 2027 and joins Bari for eight games on loan in the final weeks of its 2026/27 season
- **THEN** the order is Östersund 2027/28 with five, Bari 2026/27 on loan with eight and Östersund 2026/27 with eighteen
- **AND** the Italian games keep their actual dates and division

#### Scenario: A return crosses calendars in the opposite direction

- **WHEN** a player on loan for the 2026 and 2027 calendar-year seasons is recalled in March 2027 after two cup appearances in the new campaign and appears at the parent during 2026/27
- **THEN** both while the parent is current and after departure the order is borrower 2027/28, borrower 2026/27, restored parent 2026/27, then the previous parent season if present
- **AND** the unused remainder of the agreed term produces no later borrower row

#### Scenario: A loan ends close to the continuation threshold

- **WHEN** an existing loan ends with no games in its last campaign after covering 35% of the local playing window
- **THEN** only the earlier loan campaign remains alongside the restored parent season
- **AND** at 40% or more the final borrower campaign stays visible even without games

#### Scenario: Rollover is missed or processed twice

- **WHEN** the player remains on loan for three campaigns and the middle campaign has no games and a delayed, missed or repeated snapshot
- **THEN** the borrower is represented exactly once per campaign in order, including the empty middle campaign
- **AND** the first and last campaigns keep their own recorded figures and no parent or affiliate fills the gap

#### Scenario: A club changes division while the loan continues

- **WHEN** a borrower is promoted between two seasons of an uninterrupted loan
- **THEN** both borrower rows remain adjacent with the respective divisions and the loan flag

#### Scenario: One senior team plays in two divisions in a campaign

- **WHEN** Bari plays eight games with the player in Serie B and then six in Serie A during the same campaign
- **THEN** the player has a Serie A row with six followed by a Serie B row with eight
- **AND** each competition breakdown follows its own division and the two rows contribute fourteen games

#### Scenario: Only a senior second team fields the loanee

- **WHEN** an uninterrupted loan includes a season with two senior appearances for the borrower's B team and none for the first team
- **THEN** that season is represented by the B team with two, its own division and the loan flag
- **AND** a youth-only season instead gives the main club one loan row at zero senior appearances

#### Scenario: A loan crosses August within one campaign

- **WHEN** a February-to-December borrower fields the player in the league in March and in a domestic cup in August before a September cancellation
- **THEN** the career shows one borrower campaign with both appearances and two competition lines
- **AND** neither the cancellation nor a later season rollover splits those figures

#### Scenario: A club is visited twice in one campaign

- **WHEN** a player makes four appearances for the parent, plays on loan and then makes six more appearances for the same parent in the same division and campaign
- **THEN** one parent row with ten appearances sits above the loan and its competition lines count each appearance once

#### Scenario: A return cannot move earlier games forward

- **WHEN** a player makes four appearances for the parent before a loan and the campaign closes with no official appearance after the return
- **THEN** the row for the four earlier appearances stays below that loan

#### Scenario: A current return changes the position of earlier games temporarily

- **WHEN** a player has four Juventus games, eight for Bari on loan and no Juventus games since returning to the same campaign
- **THEN** while he is currently at Juventus the table shows Juventus with four followed by Bari on loan with eight
- **AND** the closed campaign shows Bari with eight followed by the four Juventus games from before the loan

#### Scenario: A borrower buys the player in the same campaign

- **WHEN** a player makes eight appearances on loan at Bari and five more as a permanent Bari player in the same division and season after a €2M purchase
- **THEN** the permanent Bari row shows the fee and five appearances, followed by the Bari loan row with eight
- **AND** their official competitions sum to thirteen appearances, even if the same competition was played in both spells

#### Scenario: A buyout before the first permanent appearance

- **WHEN** Bari buys its loanee for €2M after eight official loan appearances and the player has yet to play for Bari as a permanent signing in that campaign
- **THEN** the history shows a single Bari row with the loan flag, purchase amount and eight appearances, with no second zero-appearance row
- **AND** a later permanent appearance in that campaign moves the purchase fee to the permanent row while the earlier loan keeps all eight appearances

#### Scenario: The permanent debut comes next season

- **WHEN** the player leaves 2026/27 with eight loan games and a €2M buyout at Bari and plays his first five permanent games in 2027/28
- **THEN** the 2027/28 row has five permanent games and no fee, followed by the 2026/27 loan with the purchase amount and eight games
- **AND** repeating a snapshot or viewing the history again cannot duplicate the fee or create an empty purchase row

#### Scenario: A repeat loan to the same team in one campaign

- **WHEN** a player makes eight appearances on loan at Bari, plays three games at Juventus, then returns on loan to Bari for four more in the same campaign and division
- **THEN** the history shows one Bari loan row with twelve appearances followed by Juventus with three
- **AND** both loans remain separate events in the transfer record

#### Scenario: Two borrowers with an empty stop at home

- **WHEN** an established Juventus player plays eight games on loan at Bari, returns without a match and goes to Palermo on loan for twelve games in the same campaign
- **THEN** Palermo with twelve precedes Bari with eight, both marked as loans
- **AND** Juventus remains visible in the previous season with no new empty row between the loans

### Requirement: Player statistics distinguish the competitions played

The player’s current-season club statistics SHALL combine contributions only when they belong to the same competition and kind. Competition identity SHALL survive changes of team, country, squad and loan status. Separate leagues SHALL retain separate figures even if they share a display name. Repeated spells in the same competition SHALL contribute to one season total for that competition. Each appearance and its statistics SHALL contribute exactly once, including when a closed spell and the live spell are both present.

#### Scenario: Two senior divisions and a return

- **WHEN** a player starts four games in one division, nine in a second division and two more in the first division in the same season
- **THEN** the first division records six starts and the second records nine
- **AND** a previous season’s games in either division contribute nothing

#### Scenario: The same competition for two clubs

- **WHEN** a player starts twice for one club and appears once as a substitute for another in the same league and season, with ratings of 6, 7 and 8
- **THEN** that league records two starts, one substitute appearance and a display average of 7.00
- **AND** career history keeps each club’s own games

#### Scenario: Two leagues have the same name

- **WHEN** a player starts in two different competitions both displayed as Premier League, with one clean sheet in the first and two goals conceded in the second
- **THEN** the player has two competition records, each with one start and only its own goalkeeper figures

### Requirement: Friendly and youth games retain their club and competition

The player’s record SHALL preserve each known friendly or youth competition within the club, campaign, historical division and loan or permanent spell it belongs to. When a squad has no separate career identity, the record SHALL associate its games with the club’s main registration and keep the competition the player appeared in. The breakdown SHALL retain the same contributions before and after transfer, loan return, season rollover or a repeat read. These games SHALL contribute zero official senior appearances and SHALL NOT make an otherwise hidden registration visible.

#### Scenario: A youth appearance has a recorded loan

- **WHEN** match records show two starts in the borrowing club’s U19 league during an active loan
- **THEN** the loan’s competition breakdown has two U19 starts even with zero senior games
- **AND** the owner and any permanent spell at the borrower receive none of those starts

#### Scenario: Multiple friendly competitions in one spell

- **WHEN** a player starts one U18 league match, appears once as a substitute in a different youth league and plays an unnamed preseason friendly in the same spell
- **THEN** the breakdown has a separate line for each youth league and one generic friendly line
- **AND** closing the spell preserves each line’s appearances and performance figures once

#### Scenario: Older records lack a reliable competition

- **WHEN** an earlier spell has an indivisible friendly total without a reliable competition identity and a later spell has two identified U19 games
- **THEN** the older total remains available once as unidentified friendly play and the U19 competition receives only the two known games
