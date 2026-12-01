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
