//! Who the club sends out on loan, and why.
//!
//! Three routes, all of them about a player who is not going to play here
//! this season: the positional surplus of a squad that only fields one side a
//! week, the boy who is ready for men's football but blocked, and the keeper
//! the goalkeeping department has asked to be given a season elsewhere. The
//! monthly utilization audit dispatches all three and owns what happens to
//! the decisions afterwards.

use crate::club::tick::tick::ClubTickResult;
use crate::club::tick::tick::{ClubSystem, ClubTickContext};
use crate::system::{Cadence, SystemId, SystemMeta, SystemOutcome};
use chrono::NaiveDate;
use std::cmp::Reverse;

use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::loan::agreement::ParentWillingness;
use crate::transfers::loan::guard::LoanAssetGuard;
use crate::transfers::pipeline::LoanOutReason;
use crate::transfers::squad::LevelBand;
use crate::{Club, ClubLevelAnchor, Person, PlayerFieldPositionGroup, PlayerStatusType, Team};

use super::decision::SquadDecision;
use super::depth::{KeeperLoanView, PromotionBar, YouthDevelopmentLoanPolicy, YouthSquadDepth};

/// The club's loan-out sweep, squad by squad.
pub(crate) struct LoanSweep;

impl LoanSweep {
    /// Collect development loan-outs for one non-competing squad (a youth
    /// side, or any non-main team without a league) by positional surplus.
    /// Such a side fields and rotates roughly one match a week, so it needs
    /// only so many per position; the rest are blocked depth that develops
    /// better playing senior football on loan. Keeps the best `keep` by the
    /// coach-observable level (visible skill + training — youth football
    /// produces no official ratings) and loans the remainder. Players already on
    /// loan / listed, or without a contract, are left alone. Contract type is
    /// deliberately not checked: this is the one path that loans both
    /// full-time and youth-contract prospects out.
    pub(crate) fn positional_surplus(
        club: &Club,
        team: &Team,
        team_idx: usize,
        date: NaiveDate,
        keepers: &KeeperLoanView,
        out: &mut Vec<SquadDecision>,
    ) {
        for group in PlayerFieldPositionGroup::ALL {
            let keep = YouthSquadDepth::keep_for(group);
            let mut active: Vec<(u32, u8, bool)> = team
                .players
                .iter()
                .filter(|p| {
                    p.position().position_group() == group
                        && !p.is_on_loan()
                        && p.contract.is_some()
                        && !p.statuses.has(PlayerStatusType::Lst)
                        && !p.statuses.has(PlayerStatusType::Loa)
                })
                .map(|p| {
                    (
                        p.id,
                        AbilityEstimator::observable_level(p),
                        // A first-team-calibre player registered on a youth
                        // or league-less side is not "surplus depth" there
                        // — he is the club's own starter, filed in the
                        // wrong squad, and the weekly rebalance is about to
                        // promote him. He still COUNTS toward the squad's
                        // depth (he is on this roster today); he is simply
                        // never the body that leaves.
                        LoanAssetGuard::willingness_for(club, p, date).score
                            < ParentWillingness::ENTERTAINS,
                    )
                })
                .collect();
            if active.len() <= keep {
                continue;
            }
            // Keep the best `keep` by observable level; the rest are surplus.
            active.sort_by_key(|a| Reverse(a.1));
            for (player_id, _, protected) in active.into_iter().skip(keep) {
                // A keeper the goalkeeping department is building around
                // is not surplus, however many keepers sit on this roster.
                if !protected && !keepers.protects(player_id) {
                    out.push(SquadDecision::loan(
                        team_idx,
                        player_id,
                        SquadDecision::YOUNG_DEVELOP,
                        LoanOutReason::BlockedByDepth,
                    ));
                }
            }
        }
    }

    /// Keepers the goalkeeping department has asked to be sent out for
    /// minutes.
    ///
    /// The depth-based passes cannot reach these men. A twenty-one-year-old
    /// third choice on the reserve side is not positional surplus (the group
    /// is not over-depth), is not below the promotion floor by enough to be
    /// a blocked youth-team prospect, and plays league football so the idle
    /// sweep never sees him — and he is nonetheless a keeper with three men
    /// in front of him and a career going nowhere. That is the standard
    /// route in real football and it was the one route the club could not
    /// choose deliberately.
    pub(crate) fn keeper_department(
        club: &Club,
        team: &Team,
        team_idx: usize,
        keepers: &KeeperLoanView,
        out: &mut Vec<SquadDecision>,
    ) {
        for player in team.players.iter() {
            if !keepers.wants_out(player.id) {
                continue;
            }
            if player.is_on_loan()
                || player.contract.is_none()
                || player.statuses.has(PlayerStatusType::Lst)
                || player.statuses.has(PlayerStatusType::Loa)
                || out.iter().any(|d| d.player_id == player.id)
            {
                continue;
            }
            let band_target =
                keepers
                    .aim(player.id)
                    .zip(club.teams.main())
                    .map(|(standard, main)| {
                        let anchor =
                            ClubLevelAnchor::for_reputation(main.reputation.overall_score());
                        let here = LevelBand::of(
                            AbilityEstimator::observable_level(player),
                            PlayerFieldPositionGroup::Goalkeeper,
                            &anchor,
                        );
                        LevelBand::below_standard(here, main.playing_standard - standard)
                    });
            out.push(
                SquadDecision::loan(
                    team_idx,
                    player.id,
                    SquadDecision::YOUNG_DEVELOP,
                    LoanOutReason::NeedsFirstTeamMinutes,
                )
                .aimed_at(band_target),
            );
        }
    }

    /// Age-based development loans for ONE youth squad: a youngster old enough
    /// for senior football (>= [`YouthDevelopmentLoanPolicy::SENIOR_LOAN_AGE`])
    /// who won't make the first team (observable level below the [`PromotionBar`]
    /// at his position) should go out on loan for minutes
    /// rather than stagnate in the youth side. Complements
    /// [`Self::positional_surplus`]: that one loans positional *surplus*
    /// (deep groups); this one loans *blocked but ready* youngsters even when
    /// the group is not over-depth. Never strips a group below the minimum it
    /// needs to field a match, never re-flags a player the surplus pass already
    /// took, and never touches a promotion-bound prospect (the rebalance
    /// promotes him) or an on-loan / listed / contract-less player.
    pub(crate) fn youth_development(
        club: &Club,
        team: &Team,
        team_idx: usize,
        bar: &PromotionBar,
        keepers: &KeeperLoanView,
        date: NaiveDate,
        out: &mut Vec<SquadDecision>,
    ) {
        for group in PlayerFieldPositionGroup::ALL {
            let floor = bar.floor(group);
            let min_field = YouthDevelopmentLoanPolicy::min_field(group);

            // Stay-eligible players in this group, excluding anyone the
            // surplus pass already flagged. (id, age, observable level).
            let active: Vec<(u32, u8, u8, bool)> = team
                .players
                .iter()
                .filter(|p| {
                    p.position().position_group() == group
                        && !p.is_on_loan()
                        && p.contract.is_some()
                        && !p.statuses.has(PlayerStatusType::Lst)
                        && !p.statuses.has(PlayerStatusType::Loa)
                        && !out.iter().any(|d| d.player_id == p.id)
                        // The keeper the first team has started travelling
                        // with is not stagnating in the youth side — he is
                        // exactly where the club decided to put him.
                        && !keepers.protects(p.id)
                })
                .map(|p| {
                    (
                        p.id,
                        p.age(date),
                        AbilityEstimator::observable_level(p),
                        // The boy who is already good enough to start for
                        // the first team is a promotion, not a development
                        // loan. He still counts toward the youth side's
                        // fielding minimum — he is on this roster today.
                        LoanAssetGuard::willingness_for(club, p, date).score
                            < ParentWillingness::ENTERTAINS,
                    )
                })
                .collect();

            let mut remaining = active.len();
            if remaining <= min_field {
                continue;
            }

            // Senior-ready youngsters below the first-team bar, oldest first
            // (most ready for senior football, least served by another year of
            // youth rotation). Loan them down to the fielding minimum.
            let mut candidates: Vec<(u32, u8)> = active
                .iter()
                .filter(|(_, age, level, parent_holds)| {
                    !parent_holds
                        && *age >= YouthDevelopmentLoanPolicy::SENIOR_LOAN_AGE
                        && *level < floor
                })
                .map(|(id, age, _, _)| (*id, *age))
                .collect();
            candidates.sort_by_key(|c| Reverse(c.1));

            for (player_id, _age) in candidates {
                if remaining <= min_field {
                    break;
                }
                out.push(SquadDecision::loan(
                    team_idx,
                    player_id,
                    SquadDecision::YOUNG_DEVELOP,
                    LoanOutReason::NeedsGameTime,
                ));
                remaining -= 1;
            }
        }
    }
}
/// Loan sweep and loan return.
///
/// Cadence: on demand (the transfer pipeline owns the window clock). Inputs:
/// squads, loan spells and the market. Decisions: loan-out and return
/// choices; application is `LoanSweep` and `Club::on_loanee_returned`.
pub(crate) struct LoanSystem;

impl SystemMeta for LoanSystem {
    fn id(&self) -> SystemId {
        SystemId::new("squad.loans")
    }

    fn cadence(&self) -> Cadence {
        Cadence::OnDemand
    }
}

impl ClubSystem for LoanSystem {
    fn run(
        &self,
        _club: &mut Club,
        _ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        // The sweep and return are invoked by the transfer pipeline; this
        // system is the trace entry point for that on-demand call.
        SystemOutcome::unchanged()
    }
}
