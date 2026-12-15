//! Weekly permanent squad placements against the club's senior roles and playing squads.
//!
//! Cadence: weekly. Inputs: the club's teams, the senior standard and the coach's
//! plan. Decisions: promotions, surplus demotions, age-group returns and keeper
//! placements, collected by named steps and applied by `execute_moves`.

mod keepers;
mod places;

use places::FirstTeamPlaces;
use rustc_hash::FxHashSet;
use std::cmp::Reverse;

use chrono::NaiveDate;
use log::debug;

use crate::club::staff::perception::{AbilityEstimator, CoachProfile, SeniorRole, SeniorStandard};
use crate::r#match::squad::selection::{PitchLine, helpers::PlayerAvailability};
use crate::transfers::pipeline::{LoanOutReason, LoanOutStatus, TransferTrace};
use crate::{
    Club, Person, Player, PlayerFieldPositionGroup, PlayerPlan, PlayerStatusType, Team, TeamType,
};

use crate::club::tick::tick::ClubTickResult;
use crate::club::tick::tick::{ClubSystem, ClubTickContext};
use crate::system::{Cadence, SystemId, SystemMeta, SystemOutcome};

use super::action::{MoveReason, PendingMove};
use super::depth::{PromotionBar, SquadSize, YouthSquadDepth};
use super::promotion::{ProfessionalContractPromotion, PromotionEvidence};

struct AgeGroupCandidate<'a> {
    from: usize,
    player: &'a Player,
    progresses: bool,
    priority: (bool, u16, u8, usize, u32),
}

/// A player who clears the first team's bar, waiting on a place in his group.
struct PromotionCandidate {
    level: u8,
    backfill_only: bool,
    promote: PendingMove,
    /// Where he goes if the first team has no place for him this week.
    fallback: Option<PendingMove>,
}

impl Club {
    /// Reconcile the current first team, then fill its remaining shirts and
    /// return eligible players to development sides short of a matchday squad.
    pub(crate) fn rebalance_squads(&mut self, date: NaiveDate) {
        let Some(main_idx) = self.teams.main_index() else {
            return;
        };

        let (mut moves, blocked_keepers) = self.keeper_placements(main_idx, date);
        for (id, age) in blocked_keepers {
            self.offer_surplus(main_idx, id, age, true, date);
        }
        let standard = SeniorStandard::of(&self.teams.teams[main_idx], date);
        self.collect_surplus_demotions(date, main_idx, &standard, &mut moves);
        self.return_fringe_players(date, main_idx, &standard, &mut moves);
        let mut moved: FxHashSet<_> = moves.iter().map(|m| m.player_id).collect();
        self.execute_moves(date, main_idx, moves);

        let moves = self.progression_moves(date, main_idx, &mut moved);
        moved.extend(moves.iter().map(|m| m.player_id));
        self.execute_moves(date, main_idx, moves);
        let opportunities = self.development_moves(date, &mut moved);
        self.execute_moves(date, main_idx, opportunities);
        let mut assignments = Vec::new();
        self.collect_age_group_moves(date, main_idx, &mut moved, &mut assignments);
        self.execute_moves(date, main_idx, assignments);
        self.review_career_access(date);
    }

    fn progression_moves(
        &mut self,
        date: NaiveDate,
        main_idx: usize,
        moved: &mut FxHashSet<u32>,
    ) -> Vec<PendingMove> {
        let main = &self.teams.teams[main_idx];
        let standard = SeniorStandard::of(main, date);
        let bar = PromotionBar::from_standard(main, &standard);
        let coach = CoachProfile::from_staff(main.staffs.head_coach());
        let discount = PromotionEvidence::club_discount(&coach, &self.philosophy);
        let mut moves = Vec::new();
        let mut candidates = Vec::new();
        for (from, team) in self
            .teams
            .iter()
            .enumerate()
            .filter(|(_, t)| t.team_type != TeamType::Main)
        {
            for p in team.players.iter() {
                if moved.contains(&p.id) || p.move_is_agreed() {
                    continue;
                }
                let loan = p.statuses.has(PlayerStatusType::Loa);
                let listed = p.statuses.has(PlayerStatusType::Lst);
                let age = p.age(date);
                let fallback = team
                    .team_type
                    .development_age_cap()
                    .filter(|&cap| age > cap)
                    .and_then(|_| {
                        self.overage_move(from, team.team_type, p.id, age, loan || listed, main_idx)
                    });
                if fallback.as_ref().is_some_and(|m| m.to == main_idx) {
                    moves.extend(fallback);
                    continue;
                }
                let evidence = SeniorRole::read(p, p.position(), main, date);
                if p.positions.is_goalkeeper() || listed || !standard.admits(main, p, evidence, 15)
                {
                    moves.extend(fallback);
                    continue;
                }
                let group = p.position().position_group();
                let level = evidence.level(main, p.position()).unwrap_or_default();
                let floor = bar
                    .floor(group)
                    .saturating_sub(discount + PromotionEvidence::cameo_discount(p, main.id, date));
                let clear = level >= floor.saturating_add(SquadSize::PROMOTION_CLEAR_MARGIN)
                    || bar.main_short(group);
                if loan && !clear {
                    moves.extend(fallback);
                    continue;
                }
                candidates.push(PromotionCandidate {
                    level,
                    backfill_only: level < floor,
                    promote: PendingMove {
                        from,
                        to: main_idx,
                        player_id: p.id,
                        reason: MoveReason::PromotionReady,
                        clears_by_margin: clear,
                        withdraws_loan: loan,
                    },
                    fallback,
                });
            }
        }
        let graduates_to_main = moves.iter().any(|m| m.to == main_idx);
        moved.extend(moves.iter().map(|m| m.player_id));
        self.execute_moves(date, main_idx, moves);
        let mut moves = Vec::new();
        if !candidates.is_empty() {
            let standard = if graduates_to_main {
                SeniorStandard::of(&self.teams.teams[main_idx], date)
            } else {
                standard
            };
            self.admit_promotions(main_idx, date, candidates, &standard, &mut moves);
        }
        moves
    }

    /// Overage → the next youth tier he still fits, else a senior reserve.
    fn overage_move(
        &self,
        from: usize,
        team_type: TeamType,
        player_id: u32,
        age: u8,
        leaving: bool,
        main_idx: usize,
    ) -> Option<PendingMove> {
        let next = self
            .find_next_youth_team(team_type, age)
            .or_else(|| self.find_demotion_target(age));
        // Listed / loan-bound players are never parked on the main bench,
        // but a senior reserve is fine — they keep playing while the market
        // works. Clubs whose only non-main squads are league-less youth
        // teams leave such a player where he is; his exit is the market
        // listing itself. Anyone else too old for every youth tier lands on
        // the main bench only when the club has no reserve at all, where the
        // positional-surplus pass then loans or lists him.
        let to = if leaving {
            next?
        } else {
            next.unwrap_or(main_idx)
        };
        Some(PendingMove {
            from,
            to,
            player_id,
            reason: MoveReason::Overage,
            clears_by_margin: false,
            withdraws_loan: false,
        })
    }

    fn admit_promotions(
        &self,
        main_idx: usize,
        date: NaiveDate,
        mut candidates: Vec<PromotionCandidate>,
        standard: &SeniorStandard,
        moves: &mut Vec<PendingMove>,
    ) {
        let main = &self.teams.teams[main_idx];
        let mut places = FirstTeamPlaces::new(main, standard, date);
        let mut sizes: Vec<_> = self.teams.iter().map(|t| t.players.len()).collect();
        candidates.sort_by_key(|c| (c.backfill_only, Reverse(c.level), c.promote.player_id));
        for candidate in candidates {
            let m = candidate.promote;
            let source = &self.teams.teams[m.from];
            let p = source
                .players
                .find(m.player_id)
                .expect("promotion candidate");
            let allowed = (m.clears_by_margin || sizes[m.from] > SquadSize::MIN_YOUTH)
                && (!candidate.backfill_only || sizes[main_idx] < SquadSize::MIN_MAIN);
            if allowed
                && let Some(place) =
                    places.offer(p, candidate.level, candidate.backfill_only, |id| {
                        !moves
                            .iter()
                            .any(|m| m.from == main_idx && m.player_id == id)
                            && main.players.find(id).is_some_and(|incumbent| {
                                self.playing_destination(incumbent, date, moves).is_some()
                            })
                    })
            {
                if let Some(id) = places.occupant(place) {
                    let incumbent = main.players.find(id).expect("incumbent");
                    let to = self
                        .playing_destination(incumbent, date, moves)
                        .expect("eligible destination");
                    moves.push(PendingMove::development(main_idx, to, id));
                    sizes[main_idx] -= 1;
                    sizes[to] += 1;
                }
                places.fill(place);
                sizes[m.from] -= 1;
                sizes[main_idx] += 1;
                moves.push(m);
            } else if let Some(fallback) = candidate.fallback {
                sizes[fallback.from] -= 1;
                sizes[fallback.to] += 1;
                moves.push(fallback);
            }
        }
    }

    /// Phase 1b: positional-surplus demotion from the first team.
    ///
    /// Enforce a depth cap per position group on the main team. Players
    /// ranked beyond the cap — by the same observable level the promotion
    /// bar reads, so the two passes cannot disagree about who the worst man
    /// in a group is — are surplus: offer them out
    /// and push them down the progression so they can get match practice in
    /// reserve or youth football. Only the owner can also offer them out.
    fn collect_surplus_demotions(
        &mut self,
        date: NaiveDate,
        main_idx: usize,
        standard: &SeniorStandard,
        moves: &mut Vec<PendingMove>,
    ) {
        let main = &self.teams.teams[main_idx];
        let mut places = None;
        let mut surplus: Vec<(u32, u8)> = Vec::new();
        for group in PlayerFieldPositionGroup::ALL
            .into_iter()
            .filter(|g| *g != PlayerFieldPositionGroup::Goalkeeper)
        {
            let depth = group.main_depth_cap();
            if main
                .players
                .iter()
                .filter(|p| p.position().position_group() == group)
                .count()
                <= depth
            {
                continue;
            }
            let places = places.get_or_insert_with(|| FirstTeamPlaces::new(main, standard, date));
            let mut ranked: Vec<(u32, u8, u8, bool)> = self.teams.teams[main_idx]
                .players
                .iter()
                .filter(|p| p.position().position_group() == group)
                .map(|p| {
                    (
                        p.id,
                        standard.known(p.id).unwrap_or_default(),
                        p.age(date),
                        FirstTeamPlaces::protected(&self.teams.teams[main_idx], p, date),
                    )
                })
                .collect();
            ranked.sort_by_key(|r| (Reverse(places.holds(r.0)), Reverse(r.1), r.0));
            for (player_id, _, age, is_protected) in ranked.into_iter().skip(depth) {
                if is_protected {
                    continue;
                }
                surplus.push((player_id, age));
            }
        }

        for (player_id, age) in surplus {
            let demotion_target = self.teams.teams[main_idx]
                .players
                .find(player_id)
                .and_then(|p| self.playing_destination(p, date, moves));
            self.offer_surplus(main_idx, player_id, age, demotion_target.is_none(), date);
            if let Some(dest) = demotion_target {
                moves.push(PendingMove {
                    from: main_idx,
                    to: dest,
                    player_id,
                    reason: MoveReason::SurplusAtPosition,
                    clears_by_margin: false,
                    withdraws_loan: false,
                });
            }
        }
    }

    fn offer_surplus(&mut self, main: usize, id: u32, age: u8, no_place: bool, date: NaiveDate) {
        let Some(p) = self.teams.teams[main].players.find_mut(id) else {
            return;
        };
        if p.is_on_loan() {
            return;
        }
        // The country listing pass owns the badge and market row.
        if age >= 30 && no_place {
            if let Some(contract) = &mut p.contract
                && !contract.is_transfer_listed
            {
                contract.is_transfer_listed = true;
                TransferTrace::list(p, date, "rebalance_squads", "surplus_squad");
                p.decision_history.add(
                    date,
                    "dec_transfer_listed".into(),
                    "dec_reason_surplus_squad".into(),
                    "dec_decided_board".into(),
                );
            }
        } else if !p.statuses.has(PlayerStatusType::Loa)
            && !p.statuses.has(PlayerStatusType::Lst)
            && !p.statuses.has(PlayerStatusType::Req)
            && !p
                .contract
                .as_ref()
                .is_some_and(|contract| contract.is_transfer_listed)
            && !self
                .transfer_plan
                .loan_out_candidates
                .iter()
                .any(|c| c.player_id == id && c.status != LoanOutStatus::Completed)
        {
            self.on_pathway_loan_staged(id, LoanOutReason::Surplus, date);
        }
    }

    fn return_fringe_players(
        &self,
        date: NaiveDate,
        main_idx: usize,
        standard: &SeniorStandard,
        moves: &mut Vec<PendingMove>,
    ) {
        let main = &self.teams.teams[main_idx];
        let tactics = main.tactics();
        for p in main
            .players
            .iter()
            .filter(|p| !p.positions.is_goalkeeper() && SeniorRole::developmental(p, date))
        {
            if p.move_is_agreed()
                || FirstTeamPlaces::senior_job(main, p, date)
                || moves.iter().any(|m| m.player_id == p.id)
            {
                continue;
            }
            if standard
                .known(p.id)
                .is_some_and(|level| level.saturating_add(20) >= standard.at(p.position()))
            {
                continue;
            }
            let Some(line) = PitchLine::of(p.position()) else {
                continue;
            };
            let alternatives = main
                .players
                .iter()
                .filter(|other| {
                    other.id != p.id
                        && line.covered_in(other, &tactics)
                        && !moves
                            .iter()
                            .any(|m| m.from == main_idx && m.player_id == other.id)
                        && PlayerAvailability::is_available(other, false)
                        && standard.known(other.id).is_some_and(|level| {
                            level.saturating_add(20) >= standard.at(other.position())
                        })
                })
                .count();
            let needed = tactics
                .positions()
                .iter()
                .filter(|s| PitchLine::of(**s) == Some(line))
                .count();
            if alternatives < needed.max(1) {
                continue;
            }
            if let Some(to) = self.playing_destination(p, date, moves) {
                moves.push(PendingMove {
                    from: main_idx,
                    to,
                    player_id: p.id,
                    reason: MoveReason::DevelopmentMinutes,
                    clears_by_margin: false,
                    withdraws_loan: false,
                });
            }
        }
    }

    /// Rank playing sides by the competition for this player's role after pending moves.
    fn playing_destination(
        &self,
        player: &Player,
        date: NaiveDate,
        moves: &[PendingMove],
    ) -> Option<usize> {
        let group = player.position().position_group();
        let level = AbilityEstimator::observable_level(player);
        self.teams
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.team_type != TeamType::Main
                    && t.has_playing_programme(date)
                    && t.team_type.accepts_development_age(player.birth_date, date)
            })
            .filter_map(|(i, t)| {
                let peers = t
                    .players
                    .iter()
                    .filter(|p| !moves.iter().any(|m| m.from == i && m.player_id == p.id))
                    .chain(
                        moves
                            .iter()
                            .filter(|m| m.to == i)
                            .filter_map(|m| self.teams.teams[m.from].players.find(m.player_id)),
                    )
                    .filter(|p| {
                        p.position().position_group() == group
                            && AbilityEstimator::observable_level(p) >= level
                    });
                let mut same_role = 0;
                let mut same_group = 0;
                for peer in peers {
                    same_group += 1;
                    same_role += usize::from(peer.position() == player.position());
                }
                let rank = (
                    same_role,
                    same_group,
                    t.team_type.development_age_cap().unwrap_or(u8::MAX),
                    t.id,
                );
                (same_group < YouthSquadDepth::keep_for(group)).then_some((rank, i))
            })
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, i)| i)
    }

    /// Fill a development side's vacancies from squads with cover to spare.
    fn collect_age_group_moves(
        &self,
        date: NaiveDate,
        main_idx: usize,
        moving: &mut FxHashSet<u32>,
        moves: &mut Vec<PendingMove>,
    ) {
        let teams = &self.teams.teams;
        let mut size: Vec<usize> = teams.iter().map(|t| t.players.len()).collect();
        let mut lines: Vec<_> = teams
            .iter()
            .map(|t| {
                let mut depth = [0usize; PlayerFieldPositionGroup::COUNT];
                for p in t.players.iter() {
                    depth[p.position().position_group().index()] += 1;
                }
                depth
            })
            .collect();
        for (home_idx, home) in teams.iter().enumerate() {
            if !home.team_type.is_youth() || !home.has_playing_programme(date) {
                continue;
            }
            let short = size[home_idx] < SquadSize::YOUTH_MATCHDAY;
            for candidate in self.age_group_candidates(home_idx, main_idx, short, moving, date) {
                let from = candidate.from;
                let player_id = candidate.player.id;
                let position = candidate.player.position();
                let group = position.position_group();
                let progresses = candidate.progresses;
                let role_reserved = moves.iter().any(|m| {
                    m.to == home_idx
                        && teams[m.from]
                            .players
                            .find(m.player_id)
                            .is_some_and(|p| p.position() == position)
                });
                if progresses
                    && (!teams[from].players.iter().any(|p| {
                        p.id != player_id && p.position() == position && !moving.contains(&p.id)
                    }) || role_reserved)
                {
                    continue;
                }
                if size[home_idx] >= SquadSize::YOUTH_MATCHDAY
                    && (!progresses
                        || home
                            .players
                            .iter()
                            .any(|p| p.position() == position && !moving.contains(&p.id)))
                {
                    continue;
                }
                let plays = teams[from].has_playing_programme(date);
                if (plays && lines[from][group.index()] <= 1)
                    || lines[home_idx][group.index()] >= YouthSquadDepth::keep_for(group)
                    || size[from] <= Self::age_group_source_floor(&teams[from], date)
                {
                    continue;
                }
                moves.push(PendingMove {
                    from,
                    to: home_idx,
                    player_id,
                    reason: MoveReason::AgeGroup,
                    clears_by_margin: false,
                    withdraws_loan: false,
                });
                moving.insert(player_id);
                lines[from][group.index()] -= 1;
                lines[home_idx][group.index()] += 1;
                size[from] -= 1;
                size[home_idx] += 1;
            }
        }
    }

    fn age_group_candidates(
        &self,
        home_idx: usize,
        main_idx: usize,
        short: bool,
        moving: &FxHashSet<u32>,
        date: NaiveDate,
    ) -> Vec<AgeGroupCandidate<'_>> {
        let home = &self.teams.teams[home_idx];
        let mut candidates = Vec::new();
        for (from, donor) in self
            .teams
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != home_idx && *i != main_idx)
        {
            let progresses = donor.team_type.is_youth()
                && donor.team_type.seniority() > home.team_type.seniority();
            let plays = donor.has_playing_programme(date);
            for player in donor.players.iter() {
                if player.move_is_agreed()
                    || (player.positions.is_goalkeeper()
                        && !plays
                        && (!home.fixture_window.development.upcoming.is_empty()
                            || !home.fixture_window.domestic.upcoming.is_empty()))
                    || moving.contains(&player.id)
                    || !home
                        .team_type
                        .accepts_development_age(player.birth_date, date)
                {
                    continue;
                }
                let position = player.position();
                let level = AbilityEstimator::observable_level(player);
                let priority = if progresses {
                    if !short
                        && home
                            .players
                            .iter()
                            .any(|p| p.position() == position && !moving.contains(&p.id))
                    {
                        continue;
                    }
                    let evidence = SeniorRole::read(player, position, home, date);
                    let competition = home
                        .players
                        .iter()
                        .filter(|p| p.position() == position)
                        .map(AbilityEstimator::observable_level)
                        .min()
                        .unwrap_or(1);
                    if evidence
                        .level(home, position)
                        .is_none_or(|read| read < competition)
                    {
                        continue;
                    }
                    (0, u8::MAX - level)
                } else if short && self.find_youth_team_for_age(player.age(date)) == Some(home_idx)
                {
                    (player.statistics.total_games(), level)
                } else {
                    continue;
                };
                candidates.push(AgeGroupCandidate {
                    from,
                    player,
                    progresses,
                    priority: (plays, priority.0, priority.1, from, player.id),
                });
            }
        }
        candidates.sort_by_key(|c| c.priority);
        candidates
    }

    /// Size a squad keeps while handing boys back to their age group: its
    /// own matchday needs when it plays, nothing when it does not.
    fn age_group_source_floor(team: &Team, date: NaiveDate) -> usize {
        if !team.has_playing_programme(date) {
            0
        } else if team.team_type.is_own_team() {
            SquadSize::MIN_MAIN
        } else {
            SquadSize::YOUTH_MATCHDAY
        }
    }

    fn execute_moves(&mut self, date: NaiveDate, main_idx: usize, moves: Vec<PendingMove>) {
        for m in moves {
            self.apply_pending_move(&m, main_idx, date, self.id);
        }
    }

    fn apply_pending_move(
        &mut self,
        m: &PendingMove,
        main_idx: usize,
        date: NaiveDate,
        club_id: u32,
    ) -> bool {
        let from_info = self.teams.teams[m.from].history_info();
        let to_info = self.teams.teams[m.to].history_info();
        let from_senior = self.teams.teams[m.from].team_type.is_own_team();
        let to_senior = self.teams.teams[m.to].team_type.is_own_team();

        let Some(mut player) = self.teams.teams[m.from].players.take_player(&m.player_id) else {
            return false;
        };
        if m.reason == MoveReason::DevelopmentMinutes && m.to != main_idx {
            self.restore_home_role(&mut player, date);
        } else if m.withdraws_loan && !player.is_on_loan() && !self.placement_committed(&player) {
            self.withdraw_loan_for_promotion(&mut player, club_id, date);
        }
        if TransferTrace::is(m.player_id) {
            TransferTrace::line(
                m.player_id,
                "squad",
                format!(
                    "move={} from={} to={} clears_by_margin={}",
                    m.reason.label(),
                    self.teams.teams[m.from].name,
                    self.teams.teams[m.to].name,
                    m.clears_by_margin,
                ),
            );
        }
        // Upgrade youth contract to full when promoting to main.
        if m.to == main_idx {
            ProfessionalContractPromotion::upgrade(
                &mut player,
                date,
                self.teams.teams[main_idx].reputation.world,
            );
            // Career-defining promotion to senior football. Long cooldown
            // (effectively one-shot per spell) keeps the event scarce — a
            // player who yo-yos between reserve and main shouldn't get a
            // fresh "breakthrough" each bounce.
            if m.reason == MoveReason::PromotionReady {
                player.on_youth_breakthrough(date);
            }
        }

        // Close the previous spell and open one on the destination team so
        // future official matches accumulate against the team the player
        // actually plays for. Without this, B-team appearances kept being
        // recorded under the Main row.
        if let Some(listing) = self.teams.teams[m.from].transfer_list.take(player.id) {
            self.teams.teams[m.to].transfer_list.add(listing);
        }
        player.on_intra_club_move(&from_info, &to_info, from_senior, to_senior, date);
        player.decision_history.add_move(
            date,
            &from_info.name,
            &to_info.name,
            0.0,
            m.reason.decision(),
        );

        debug!(
            "squad rebalance: {} (CA={}, age={}) {} → {} ({})",
            player.full_name,
            player.player_attributes.current_ability,
            player.age(date),
            from_info.name,
            to_info.name,
            m.reason.label(),
        );
        self.teams.teams[m.to].players.add(player);
        true
    }

    fn withdraw_loan_for_promotion(&mut self, player: &mut Player, club_id: u32, date: NaiveDate) {
        // A club does not loan out the boy who has just become first-team
        // ready. The badge goes, the candidate row goes, and the country pass
        // is told to pull his live loan listing — otherwise the row keeps
        // advertising a player the club has just promoted.
        player.statuses.remove(PlayerStatusType::Loa);
        // The stage is the same decision as the badge and the row: a boy the
        // club has just promoted is not still staged for a loan.
        let promoted = player.pathway_stage().promoted();
        player.on_pathway_advanced(club_id, promoted, PlayerPlan::SHORT_REVIEW_DAYS, date);
        player.decision_history.add(
            date,
            "dec_loan_withdrawn".to_string(),
            "dec_reason_promoted_instead".to_string(),
            "dec_decided_board".to_string(),
        );
        self.transfer_plan
            .loan_out_candidates
            .retain(|c| c.player_id != player.id);
        if !self.transfer_plan.loan_withdrawals.contains(&player.id) {
            self.transfer_plan.loan_withdrawals.push(player.id);
        }
        if TransferTrace::is(player.id) {
            TransferTrace::line(
                player.id,
                "squad",
                "promotion=granted loan_intent=withdrawn reason=promoted_instead",
            );
        }
    }

    /// Find the next youth team in progression (U18→U19→U20→U21→U23)
    /// that exists in this club and can accept a player of the given age.
    fn find_next_youth_team(&self, current_type: TeamType, player_age: u8) -> Option<usize> {
        let progression = TeamType::YOUTH_PROGRESSION;

        let current_pos = progression.iter().position(|t| *t == current_type)?;

        for next_type in &progression[current_pos + 1..] {
            // Skip a tier the player has already outgrown (graduate-out age),
            // so an overage player lands on the youngest tier that still fits
            // — or, if too old for all of them, `None` falls through to a
            // senior squad at the call site.
            let age_ok = match next_type.development_age_cap() {
                Some(cap) => player_age <= cap,
                None => true,
            };
            if age_ok && let Some(idx) = self.teams.index_of_type(*next_type) {
                return Some(idx);
            }
        }

        None
    }

    /// Best non-main destination for a demoted main-team player.
    /// Adult teams (Reserve, B) come first so surplus seniors keep
    /// playing competitive matches; absent those, fall back to the
    /// youth team that fits the player's age.
    fn find_demotion_target(&self, age: u8) -> Option<usize> {
        for t in [TeamType::Reserve, TeamType::B, TeamType::Second] {
            if let Some(idx) = self.teams.index_of_type(t) {
                return Some(idx);
            }
        }
        self.find_youth_team_for_age(age)
    }

    /// Find the best-fitting youth team for a player of the given age.
    /// Returns the youngest team the player is eligible for.
    pub(crate) fn find_youth_team_for_age(&self, player_age: u8) -> Option<usize> {
        let targets: [(TeamType, u8); 5] = [
            (TeamType::U18, 18),
            (TeamType::U19, 19),
            (TeamType::U20, 20),
            (TeamType::U21, 21),
            (TeamType::U23, 23),
        ];

        for (team_type, max_age) in targets {
            if player_age <= max_age
                && let Some(idx) = self.teams.index_of_type(team_type)
            {
                return Some(idx);
            }
        }
        None
    }
}

/// Weekly permanent squad placements.
///
/// Inputs: the club's teams, the senior standard and the coach's squad plan.
/// Decisions: promotions, surplus demotions, age-group returns and keeper
/// placements, each collected as a named step and executed by `execute_moves`.
pub(crate) struct RebalanceSystem;

impl SystemMeta for RebalanceSystem {
    fn id(&self) -> SystemId {
        SystemId::new("squad.rebalance")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Weekly
    }
}

impl ClubSystem for RebalanceSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        club.rebalance_squads(ctx.date());
        SystemOutcome::new(0, 1)
    }
}

#[cfg(test)]
mod promotion_evidence_tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::player::statistics::TestDisplay;
    use crate::r#match::PlayerMatchEndStats;
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, Player,
        PlayerAttributes, PlayerClubContract, PlayerCollection, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, StaffCollection, TeamBuilder, TeamCollection,
        TeamReputation, TrainingSchedule,
    };
    use chrono::{Datelike, NaiveTime};

    struct Fx;

    impl Fx {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
        }

        fn schedule() -> TrainingSchedule {
            TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            )
        }

        fn player(id: u32, position: PlayerPositionType, ability: u8, age: u8) -> Player {
            let date = Self::date();
            let attrs = PlayerAttributes {
                current_ability: ability,
                potential_ability: ability,
                condition: 10_000,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("T".to_string(), format!("P{id}")))
                .birth_date(NaiveDate::from_ymd_opt(date.year() - age as i32, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::flat_for_ability(ability))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position,
                        level: 18,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(PlayerClubContract::new(
                    20_000,
                    NaiveDate::from_ymd_opt(2029, 6, 30).unwrap(),
                )))
                .build()
                .unwrap();
            TestDisplay::at_level(&mut player, date, ability);
            player
        }

        /// 22 seniors at observable ~120, groups inside both the minimum
        /// depth and the surplus caps, so neither the depth-gap floor nor
        /// the demotion pass interferes with the promotion bar under test.
        fn main_roster() -> Vec<Player> {
            let mut players = Vec::new();
            let mut id = 100u32;
            let push = |pos: PlayerPositionType, n: usize, id: &mut u32, out: &mut Vec<Player>| {
                for _ in 0..n {
                    out.push(Self::player(*id, pos, 120, 27));
                    *id += 1;
                }
            };
            push(PlayerPositionType::Goalkeeper, 2, &mut id, &mut players);
            push(PlayerPositionType::DefenderCenter, 8, &mut id, &mut players);
            push(
                PlayerPositionType::MidfielderCenter,
                3,
                &mut id,
                &mut players,
            );
            push(PlayerPositionType::MidfielderLeft, 2, &mut id, &mut players);
            push(
                PlayerPositionType::MidfielderRight,
                1,
                &mut id,
                &mut players,
            );
            push(PlayerPositionType::Striker, 6, &mut id, &mut players);
            players
        }

        /// U19 squad of twelve: the candidate plus eleven fillers far
        /// below any promotion bar, keeping the squad-minimum guard open.
        fn u19_roster(candidate: Player) -> Vec<Player> {
            let mut players = vec![candidate];
            let mut id = 300u32;
            for _ in 0..4 {
                players.push(Self::player(id, PlayerPositionType::DefenderCenter, 50, 17));
                id += 1;
            }
            for _ in 0..4 {
                players.push(Self::player(
                    id,
                    PlayerPositionType::MidfielderCenter,
                    50,
                    17,
                ));
                id += 1;
            }
            for _ in 0..3 {
                players.push(Self::player(id, PlayerPositionType::Striker, 50, 17));
                id += 1;
            }
            players
        }

        fn club(candidate: Player) -> Club {
            let main = TeamBuilder::new()
                .id(10)
                .league_id(Some(1))
                .club_id(100)
                .name("Main".to_string())
                .slug("main".to_string())
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(Self::main_roster()))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(500, 500, 500))
                .training_schedule(Self::schedule())
                .build()
                .unwrap();
            let u19 = TeamBuilder::new()
                .id(19)
                .league_id(None)
                .club_id(100)
                .name("U19".to_string())
                .slug("u19".to_string())
                .team_type(TeamType::U19)
                .players(PlayerCollection::new(Self::u19_roster(candidate)))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(300, 300, 300))
                .training_schedule(Self::schedule())
                .build()
                .unwrap();
            Club::new(
                100,
                "Club".to_string(),
                Location::new(1),
                ClubFinances::new(10_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![main, u19]),
                ClubFacilities::default(),
            )
        }

        fn on_team(club: &Club, team_idx: usize, id: u32) -> bool {
            club.teams.teams[team_idx]
                .players
                .players
                .iter()
                .any(|p| p.id == id)
        }
    }

    /// The staged pipeline converging: a near-senior U19 midfielder who
    /// has already collected senior cameos (official appearances while
    /// youth-rostered) clears the discounted promotion bar and moves up.
    #[test]
    fn senior_cameos_accelerate_promotion() {
        let mut candidate = Fx::player(1, PlayerPositionType::MidfielderCenter, 112, 17);
        let shirt = candidate.position();
        for day in 1..=5 {
            let at = Fx::date() - chrono::Duration::days(day * 5);
            let line = PlayerMatchEndStats::neutral(shirt.position_group(), 40, 8.5);
            TestDisplay::fixture(
                &mut candidate,
                at,
                shirt,
                &line,
                TeamType::Main,
                &format!("guest-{day}"),
                10,
                false,
            );
        }
        let mut club = Fx::club(candidate);

        club.rebalance_squads(Fx::date());

        assert!(
            Fx::on_team(&club, 0, 1),
            "senior-cameo evidence promotes the near-level prospect to the first team"
        );
    }

    /// The same prospect without a single senior appearance stays in the
    /// academy — the bar only comes down on evidence.
    #[test]
    fn no_cameo_evidence_keeps_prospect_in_the_academy() {
        let candidate = Fx::player(1, PlayerPositionType::MidfielderCenter, 112, 17);
        let mut club = Fx::club(candidate);

        club.rebalance_squads(Fx::date());

        assert!(
            !Fx::on_team(&club, 0, 1),
            "without cameo evidence the promotion bar holds"
        );
        assert!(Fx::on_team(&club, 1, 1), "the prospect stays with the U19s");
    }

    /// A repeated weekly review on unchanged evidence moves nobody.
    #[test]
    fn a_second_rebalance_on_unchanged_evidence_moves_nobody() {
        let mut club = Fx::club(Fx::player(1, PlayerPositionType::MidfielderCenter, 50, 17));
        club.rebalance_squads(Fx::date());
        let before: Vec<usize> = club
            .teams
            .teams
            .iter()
            .map(|team| team.players.len())
            .collect();
        club.rebalance_squads(Fx::date());
        let after: Vec<usize> = club
            .teams
            .teams
            .iter()
            .map(|team| team.players.len())
            .collect();

        assert_eq!(before, after);
    }
}
#[cfg(test)]
mod rebalance_patience_tests {
    //! The weekly rebalance's positional-surplus demotion (Phase 1b) must
    //! honour the signing plan: a player the club bought weeks ago is not
    //! the surplus body, however he ranks against the depth cap — that
    //! bought-then-loan-listed churn is exactly what the patience gate
    //! exists to stop.

    use super::*;
    use crate::PlayerFieldPositionGroup;
    use crate::academy::ClubAcademy;
    use crate::club::board::mandate::{MandateAuthor, MandatePurpose, SigningMandate};
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::player::statistics::TestDisplay;
    use crate::competitions::global::GlobalCompetitions;
    use crate::continent::Continent;
    use crate::country::result::transfers::{DeferredTransfer, TransferExecutor};
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::transfers::deal::offer::PromisedSquadStatus;
    use crate::transfers::tests::kit::{TestClub, TestCountry};
    use crate::world::SimulatorData;
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, PathwayStage, PersonAttributes,
        Player, PlayerAttributes, PlayerClubContract, PlayerCollection, PlayerPlan, PlayerPlanRole,
        PlayerPosition, PlayerPositionType, PlayerPositions, PlayerSkills, StaffCollection,
        TeamBuilder, TeamCollection, TeamReputation, TrainingSchedule,
    };
    use chrono::{Datelike, Duration, NaiveTime};

    struct Fx;

    impl Fx {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
        }

        fn schedule() -> TrainingSchedule {
            TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            )
        }

        fn player(id: u32, position: PlayerPositionType, ability: u8, age: u8) -> Player {
            let date = Self::date();
            let attrs = PlayerAttributes {
                current_ability: ability,
                potential_ability: ability,
                condition: 10_000,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("T".to_string(), format!("P{id}")))
                .birth_date(NaiveDate::from_ymd_opt(date.year() - age as i32, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::flat_for_ability(ability))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position,
                        level: 18,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(PlayerClubContract::new(
                    20_000,
                    NaiveDate::from_ymd_opt(2029, 6, 30).unwrap(),
                )))
                .build()
                .unwrap();
            TestDisplay::at_level(&mut player, date, ability);
            player
        }

        /// Main roster with TEN central midfielders — one beyond the
        /// group's depth cap of 9 — where the tenth (id 1, lowest CA) is
        /// the natural demotion candidate. Other groups stay inside caps.
        fn overloaded_main(tenth_midfielder: Player) -> Vec<Player> {
            let mut players = vec![tenth_midfielder];
            let mut id = 100u32;
            let push =
                |pos: PlayerPositionType, n: usize, ca: u8, id: &mut u32, out: &mut Vec<Player>| {
                    for _ in 0..n {
                        out.push(Self::player(*id, pos, ca, 27));
                        *id += 1;
                    }
                };
            push(
                PlayerPositionType::Goalkeeper,
                2,
                120,
                &mut id,
                &mut players,
            );
            push(
                PlayerPositionType::DefenderCenter,
                8,
                120,
                &mut id,
                &mut players,
            );
            push(
                PlayerPositionType::MidfielderCenter,
                9,
                120,
                &mut id,
                &mut players,
            );
            push(PlayerPositionType::Striker, 5, 120, &mut id, &mut players);
            players
        }

        fn club(tenth_midfielder: Player) -> Club {
            let main = TeamBuilder::new()
                .id(10)
                .league_id(Some(1))
                .club_id(100)
                .name("Main".to_string())
                .slug("main".to_string())
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(Self::overloaded_main(
                    tenth_midfielder,
                )))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(500, 500, 500))
                .training_schedule(Self::schedule())
                .build()
                .unwrap();
            let reserve_players: Vec<Player> = (300..312)
                .map(|id| Self::player(id, PlayerPositionType::MidfielderCenter, 50, 22))
                .collect();
            let reserve = TeamBuilder::new()
                .id(20)
                .league_id(Some(2))
                .club_id(100)
                .name("Reserve".to_string())
                .slug("reserve".to_string())
                .team_type(TeamType::Reserve)
                .players(PlayerCollection::new(reserve_players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(300, 300, 300))
                .training_schedule(Self::schedule())
                .build()
                .unwrap();
            Club::new(
                100,
                "Club".to_string(),
                Location::new(1),
                ClubFinances::new(10_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![main, reserve]),
                ClubFacilities::default(),
            )
        }

        fn on_main(club: &Club, id: u32) -> Option<&Player> {
            club.teams.teams[0]
                .players
                .players
                .iter()
                .find(|p| p.id == id)
        }

        /// The tenth midfielder at another club (50), and this club (100)
        /// waiting for him with its midfield already at the depth cap.
        fn world_before_signing() -> SimulatorData {
            let mut buyer = Self::club(Self::player(
                1,
                PlayerPositionType::MidfielderCenter,
                100,
                27,
            ));
            let arriving = buyer.teams.teams[0].players.take_player(&1);
            let seller = TestClub::new(50)
                .players(arriving.into_iter().collect())
                .build();
            let country = TestCountry::new(1).clubs(vec![buyer, seller]).build();
            SimulatorData::new(
                Self::date().and_hms_opt(12, 0, 0).unwrap(),
                vec![Continent::new(
                    1,
                    "Europe".to_string(),
                    vec![country],
                    Vec::new(),
                )],
                GlobalCompetitions::new(Vec::new()),
            )
        }
    }

    #[test]
    fn overdepth_veteran_without_plan_is_demoted_and_loan_listed() {
        // Control: the tenth midfielder with no signing plan ranks outside
        // the depth cap and takes the normal surplus route.
        let mut club = Fx::club(Fx::player(1, PlayerPositionType::MidfielderCenter, 100, 27));

        club.rebalance_squads(Fx::date());

        assert!(
            Fx::on_main(&club, 1).is_none(),
            "the unprotected over-depth midfielder is demoted off the main squad"
        );
    }

    #[test]
    fn an_overdepth_player_can_seek_a_later_placement_with_playing_time() {
        for loans_used in [0, 3] {
            let mut lent = Fx::player(1, PlayerPositionType::MidfielderCenter, 100, 27);
            let mut plan = PlayerPlan::from_existing(
                PlayerPlanRole::CompeteForStarting,
                PathwayStage::Rotation,
                PlayerFieldPositionGroup::Midfielder,
                27,
                Fx::date(),
            );
            plan.loans_used = loans_used;
            lent.plan = Some(plan);
            let mut club = Fx::club(lent);

            club.rebalance_squads(Fx::date());

            assert!(
                club.transfer_plan
                    .loan_out_candidates
                    .iter()
                    .any(|c| c.player_id == 1),
                "after {loans_used} spells"
            );
        }
    }

    #[test]
    fn overdepth_man_the_club_is_picking_stays_on_main() {
        let mut starter = Fx::player(1, PlayerPositionType::MidfielderCenter, 100, 27);
        starter.happiness.starter_ratio = 0.9;
        starter.happiness.appearances_tracked = 30;
        let mut club = Fx::club(starter);

        club.rebalance_squads(Fx::date());

        let kept = Fx::on_main(&club, 1).expect("a depth count does not take him off the side");
        assert!(!kept.statuses.has(PlayerStatusType::Loa));
        assert!(
            club.transfer_plan
                .loan_out_candidates
                .iter()
                .all(|c| c.player_id != 1)
        );
    }

    #[test]
    fn overdepth_new_signing_with_active_plan_stays_on_main() {
        // The same tenth midfielder, but signed three weeks ago: his plan
        // is active, so he is neither demoted nor loan-listed — the squad
        // simply runs deep until the club has actually evaluated him.
        let mut signing = Fx::player(1, PlayerPositionType::MidfielderCenter, 100, 27);
        signing.plan = Some(PlayerPlan::from_mandate(
            SigningMandate::new(
                MandatePurpose::Starter,
                PlayerFieldPositionGroup::Midfielder,
                27,
                Fx::date() - Duration::days(21),
                MandateAuthor::Manager,
            )
            .with_money(2_000_000.0, 0.0),
            Fx::date() - Duration::days(21),
        ));
        let mut club = Fx::club(signing);

        club.rebalance_squads(Fx::date());

        let kept = Fx::on_main(&club, 1)
            .expect("a signing inside his evaluation window stays on the main squad");
        assert!(
            !kept.statuses.has(PlayerStatusType::Loa),
            "a signing inside his evaluation window must not be loan-listed"
        );
    }

    #[test]
    fn overdepth_editor_signing_is_not_chosen_as_surplus() {
        // The same tenth midfielder, moved in by an editor's hand. Nobody
        // negotiated the move, but it still writes the buying club's own
        // plan, so he arrives inside its evaluation window like any signing.
        let date = Fx::date();
        let mut data = Fx::world_before_signing();
        let transfer = DeferredTransfer::unnegotiated(
            1,
            1,
            50,
            1,
            100,
            1_000_000.0,
            5_000,
            Some(PromisedSquadStatus::MainBackupPlayer),
        );
        assert!(TransferExecutor::editor_transfer(
            &mut data, &transfer, date
        ));

        let club = data
            .country_mut(1)
            .and_then(|country| country.clubs.iter_mut().find(|c| c.id == 100))
            .unwrap();
        assert!(
            Fx::on_main(club, 1).is_some_and(|p| p.signing_protection_active(date)),
            "the hand-moved signing carries the buyer's plan"
        );

        let main_idx = club.teams.main_index().unwrap();
        let mut moves = Vec::new();
        let standard = SeniorStandard::of(&club.teams.teams[main_idx], date);
        club.collect_surplus_demotions(date, main_idx, &standard, &mut moves);

        assert!(
            moves.iter().all(|m| m.player_id != 1),
            "ranked past the depth cap, he is still not the surplus body"
        );
        assert!(
            club.transfer_plan
                .loan_out_candidates
                .iter()
                .all(|c| c.player_id != 1),
            "and no loan is staged for him"
        );
    }
}

#[cfg(test)]
mod overage_graduation_tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::player::statistics::TestDisplay;
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, Player,
        PlayerAttributes, PlayerClubContract, PlayerCollection, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, StaffCollection, TeamBuilder, TeamCollection,
        TeamReputation, TrainingSchedule,
    };
    use chrono::{Datelike, NaiveTime};

    struct Fx;

    impl Fx {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
        }

        fn schedule() -> TrainingSchedule {
            TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            )
        }

        fn player(id: u32, position: PlayerPositionType, ability: u8, age: u8) -> Player {
            let date = Self::date();
            let attrs = PlayerAttributes {
                current_ability: ability,
                potential_ability: ability,
                condition: 10_000,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("T".to_string(), format!("P{id}")))
                .birth_date(NaiveDate::from_ymd_opt(date.year() - age as i32, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::flat_for_ability(ability))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position,
                        level: 18,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(PlayerClubContract::new(
                    20_000,
                    NaiveDate::from_ymd_opt(2029, 6, 30).unwrap(),
                )))
                .build()
                .unwrap();
            TestDisplay::at_level(&mut player, date, ability);
            player
        }

        /// 22 seniors at observable ~120 — the main GK slots sit far above
        /// any promotion bar the candidate could clear, so only the overage
        /// path can move him.
        fn main_roster() -> Vec<Player> {
            let mut players = Vec::new();
            let mut id = 100u32;
            let push = |pos: PlayerPositionType, n: usize, id: &mut u32, out: &mut Vec<Player>| {
                for _ in 0..n {
                    out.push(Self::player(*id, pos, 120, 27));
                    *id += 1;
                }
            };
            push(PlayerPositionType::Goalkeeper, 2, &mut id, &mut players);
            push(PlayerPositionType::DefenderCenter, 8, &mut id, &mut players);
            push(
                PlayerPositionType::MidfielderCenter,
                6,
                &mut id,
                &mut players,
            );
            push(PlayerPositionType::Striker, 6, &mut id, &mut players);
            players
        }

        /// U20 squad: the overage keeper plus eleven age-appropriate fillers.
        fn u20_roster(candidate: Player) -> Vec<Player> {
            let mut players = vec![candidate];
            let mut id = 300u32;
            for _ in 0..4 {
                players.push(Self::player(id, PlayerPositionType::DefenderCenter, 50, 18));
                id += 1;
            }
            for _ in 0..4 {
                players.push(Self::player(
                    id,
                    PlayerPositionType::MidfielderCenter,
                    50,
                    18,
                ));
                id += 1;
            }
            for _ in 0..3 {
                players.push(Self::player(id, PlayerPositionType::Striker, 50, 18));
                id += 1;
            }
            players
        }

        /// Eleven senior reserves so the Second team is a valid demotion
        /// target (its own size never blocks an incoming move).
        fn second_roster() -> Vec<Player> {
            let mut players = Vec::new();
            for id in 500u32..511 {
                players.push(Self::player(id, PlayerPositionType::DefenderCenter, 70, 24));
            }
            players
        }

        fn team(id: u32, slug: &str, tt: TeamType, players: Vec<Player>) -> crate::Team {
            TeamBuilder::new()
                .id(id)
                .league_id(if tt == TeamType::U20 { None } else { Some(1) })
                .club_id(100)
                .name(slug.to_string())
                .slug(slug.to_string())
                .team_type(tt)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(400, 400, 400))
                .training_schedule(Self::schedule())
                .build()
                .unwrap()
        }

        fn club(candidate: Player, with_second: bool) -> Club {
            let mut teams = vec![
                Self::team(10, "main", TeamType::Main, Self::main_roster()),
                Self::team(20, "u20", TeamType::U20, Self::u20_roster(candidate)),
            ];
            if with_second {
                teams.push(Self::team(
                    80,
                    "second",
                    TeamType::Second,
                    Self::second_roster(),
                ));
            }
            Club::new(
                100,
                "Club".to_string(),
                Location::new(1),
                ClubFinances::new(10_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(teams),
                ClubFacilities::default(),
            )
        }

        fn team_idx_of(club: &Club, tt: TeamType) -> Option<usize> {
            club.teams.teams.iter().position(|t| t.team_type == tt)
        }

        fn on_team(club: &Club, tt: TeamType, id: u32) -> bool {
            Self::team_idx_of(club, tt)
                .map(|idx| {
                    club.teams.teams[idx]
                        .players
                        .players
                        .iter()
                        .any(|p| p.id == id)
                })
                .unwrap_or(false)
        }
    }

    /// The reported bug: a modest keeper too old for a talent promotion but
    /// past the U20 age cap must not rot in the youth squad forever. He
    /// graduates out — to the senior reserve when one exists.
    #[test]
    fn overage_keeper_graduates_out_of_u20_to_senior_reserve() {
        let candidate = Fx::player(1, PlayerPositionType::Goalkeeper, 50, 25);
        let mut club = Fx::club(candidate, /* with_second */ true);

        club.rebalance_squads(Fx::date());

        assert!(
            !Fx::on_team(&club, TeamType::U20, 1),
            "an overage keeper must not stay parked in the U20 squad"
        );
        assert!(
            Fx::on_team(&club, TeamType::Second, 1),
            "he graduates to the senior reserve where he plays competitive football"
        );
    }

    /// With no senior reserve, the overage player still leaves the youth
    /// squad — onto the main bench, where the surplus/loan machinery owns him.
    #[test]
    fn overage_keeper_leaves_u20_even_without_a_reserve() {
        let candidate = Fx::player(1, PlayerPositionType::Goalkeeper, 50, 25);
        let mut club = Fx::club(candidate, /* with_second */ false);

        club.rebalance_squads(Fx::date());

        assert!(
            !Fx::on_team(&club, TeamType::U20, 1),
            "with no reserve he still must not be stuck in the U20 squad"
        );
        assert!(
            Fx::on_team(&club, TeamType::Main, 1),
            "absent a reserve, he lands on the main roster for the surplus pass to route"
        );
    }
}

#[cfg(test)]
mod promotion_guard_tests {
    //! WI-2: the two guards that kept four first-team players inside an
    //! eight-man U20 for months on end. `SquadSize::MIN_YOUTH` refused any
    //! non-overage promotion out of a squad already at eleven — which is
    //! exactly the state such a squad sits in — and a `Loa` badge closed
    //! the door for good the moment any loan intent landed on the player.

    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::player::statistics::TestDisplay;
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::transfers::pipeline::{
        LoanDestinationPreference, LoanOutCandidate, LoanOutReason, LoanOutStatus,
    };
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, Player,
        PlayerAttributes, PlayerClubContract, PlayerCollection, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, StaffCollection, TeamBuilder, TeamCollection,
        TeamReputation, TrainingSchedule,
    };
    use crate::{PathwayStage, PlayerFieldPositionGroup, PlayerPlan, PlayerPlanRole};
    use chrono::{Datelike, NaiveTime};

    struct Fx;

    impl Fx {
        /// Well clear of the main roster's promotion bar (~121) by more
        /// than [`SquadSize::PROMOTION_CLEAR_MARGIN`].
        const READY: u8 = 160;

        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
        }

        fn schedule() -> TrainingSchedule {
            TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            )
        }

        fn player(id: u32, position: PlayerPositionType, ability: u8, age: u8) -> Player {
            let date = Self::date();
            let attrs = PlayerAttributes {
                current_ability: ability,
                potential_ability: ability,
                condition: 10_000,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("T".to_string(), format!("P{id}")))
                .birth_date(NaiveDate::from_ymd_opt(date.year() - age as i32, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::flat_for_ability(ability))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position,
                        level: 18,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(PlayerClubContract::new(
                    20_000,
                    NaiveDate::from_ymd_opt(2029, 6, 30).unwrap(),
                )))
                .build()
                .unwrap();
            TestDisplay::at_level(&mut player, date, ability);
            player
        }

        /// 22 seniors at ~120 across the four groups, all inside the
        /// minimum depths, so the promotion bar is "better than the worst
        /// man here" rather than a depth-gap floor.
        fn main_roster() -> Vec<Player> {
            let mut players = Vec::new();
            let mut id = 100u32;
            let mut push = |pos: PlayerPositionType, n: usize| {
                for _ in 0..n {
                    players.push(Self::player(id, pos, 120, 27));
                    id += 1;
                }
            };
            push(PlayerPositionType::Goalkeeper, 2);
            push(PlayerPositionType::DefenderCenter, 8);
            push(PlayerPositionType::MidfielderCenter, 3);
            push(PlayerPositionType::MidfielderLeft, 2);
            push(PlayerPositionType::MidfielderRight, 1);
            push(PlayerPositionType::Striker, 6);
            players
        }

        /// The live-site picture: an eight-man U20, already under
        /// `SquadSize::MIN_YOUTH`.
        fn u20_roster(candidate: Player) -> Vec<Player> {
            let mut players = vec![candidate];
            for id in 300u32..307 {
                players.push(Self::player(id, PlayerPositionType::DefenderCenter, 50, 18));
            }
            players
        }

        fn club(candidate: Player) -> Club {
            let main = TeamBuilder::new()
                .id(10)
                .league_id(Some(1))
                .club_id(100)
                .name("Main".to_string())
                .slug("main".to_string())
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(Self::main_roster()))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(500, 500, 500))
                .training_schedule(Self::schedule())
                .build()
                .unwrap();
            let u20 = TeamBuilder::new()
                .id(20)
                .league_id(None)
                .club_id(100)
                .name("U20".to_string())
                .slug("u20".to_string())
                .team_type(TeamType::U20)
                .players(PlayerCollection::new(Self::u20_roster(candidate)))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(300, 300, 300))
                .training_schedule(Self::schedule())
                .build()
                .unwrap();
            Club::new(
                100,
                "Club".to_string(),
                Location::new(1),
                ClubFinances::new(10_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![main, u20]),
                ClubFacilities::default(),
            )
        }

        fn on_main(club: &Club, id: u32) -> bool {
            club.teams.teams[0]
                .players
                .players
                .iter()
                .any(|p| p.id == id)
        }

        fn find(club: &Club, id: u32) -> &Player {
            club.teams
                .teams
                .iter()
                .flat_map(|t| t.players.players.iter())
                .find(|p| p.id == id)
                .expect("player must stay somewhere in the club")
        }
    }

    #[test]
    fn an_eight_man_youth_squad_still_releases_a_first_team_ready_player() {
        let candidate = Fx::player(1, PlayerPositionType::MidfielderCenter, Fx::READY, 19);
        let mut club = Fx::club(candidate);
        assert!(club.teams.teams[1].players.len() < SquadSize::MIN_YOUTH);

        club.rebalance_squads(Fx::date());

        assert!(
            Fx::on_main(&club, 1),
            "fielding the youth side is the academy's job — it cannot veto a promotion"
        );
    }

    /// …but only when he clears the bar by the margin. A prospect who is
    /// merely at the bar is still held by the squad-size guard, which is
    /// what stops the youth side being emptied by ordinary churn.
    #[test]
    fn a_marginal_prospect_is_still_held_by_the_squad_minimum() {
        // One point over the worst senior in his group, nowhere near
        // `SquadSize::PROMOTION_CLEAR_MARGIN` clear of it.
        let candidate = Fx::player(1, PlayerPositionType::MidfielderCenter, 122, 19);
        let mut club = Fx::club(candidate);

        club.rebalance_squads(Fx::date());

        assert!(!Fx::on_main(&club, 1));
    }

    #[test]
    fn a_loan_intent_is_withdrawn_when_the_boy_is_promoted_instead() {
        let mut candidate = Fx::player(1, PlayerPositionType::MidfielderCenter, Fx::READY, 19);
        candidate.statuses.add(Fx::date(), PlayerStatusType::Loa);
        candidate.plan = Some(PlayerPlan::from_existing(
            PlayerPlanRole::Development,
            PathwayStage::LoanOut,
            PlayerFieldPositionGroup::Midfielder,
            19,
            Fx::date(),
        ));
        let mut club = Fx::club(candidate);
        club.transfer_plan
            .loan_out_candidates
            .push(LoanOutCandidate {
                placement: None,
                player_id: 1,
                reason: LoanOutReason::DevelopmentPathway,
                status: LoanOutStatus::Listed,
                loan_fee: 0.0,
                preferred_destination: LoanDestinationPreference::Any,
                from_pathway: false,
                band_target: None,
            });

        club.rebalance_squads(Fx::date());

        assert!(Fx::on_main(&club, 1), "promotion beats a loan intent");
        let promoted = Fx::find(&club, 1);
        assert!(
            !promoted.statuses.has(PlayerStatusType::Loa),
            "the badge goes with the intent"
        );
        assert!(club.transfer_plan.loan_out_candidates.is_empty());
        assert_eq!(
            promoted.pathway_stage(),
            PathwayStage::Rotation,
            "the stage is the same decision as the badge and the row"
        );
        assert_eq!(
            club.transfer_plan.loan_withdrawals,
            vec![1],
            "the country pass is told to pull the live listing"
        );
        assert!(
            promoted
                .decision_history
                .items
                .iter()
                .any(|d| d.decision == "dec_reason_promoted_instead"),
            "the withdrawal is recorded on the player"
        );
    }

    /// `Lst` keeps blocking. A sale is a decision the club has made about
    /// him; the first team is not where a listed player waits for it.
    #[test]
    fn a_transfer_listing_still_blocks_the_promotion() {
        let mut candidate = Fx::player(1, PlayerPositionType::MidfielderCenter, Fx::READY, 19);
        candidate.statuses.add(Fx::date(), PlayerStatusType::Lst);
        let mut club = Fx::club(candidate);

        club.rebalance_squads(Fx::date());

        assert!(!Fx::on_main(&club, 1));
        assert!(club.transfer_plan.loan_withdrawals.is_empty());
    }
}

#[cfg(test)]
mod squad_balance_tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::contract::ContractType;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::player::plan::PlayerPlan;
    use crate::club::player::statistics::TestDisplay;
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, Player,
        PlayerAttributes, PlayerClubContract, PlayerCollection, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, StaffCollection, TeamBuilder, TeamCollection,
        TeamReputation, TrainingSchedule,
    };
    use crate::{MatchTacticType, Tactics};
    use chrono::{Datelike, Duration, NaiveTime};

    struct Fx;

    impl Fx {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
        }

        fn player(id: u32, position: PlayerPositionType, ability: u8, age: u8) -> Player {
            let date = Self::date();
            let attrs = PlayerAttributes {
                current_ability: ability,
                potential_ability: ability,
                condition: 10_000,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("T".to_string(), format!("P{id}")))
                .birth_date(NaiveDate::from_ymd_opt(date.year() - age as i32, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::flat_for_ability(ability))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position,
                        level: 18,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(PlayerClubContract::new(
                    20_000,
                    NaiveDate::from_ymd_opt(2029, 6, 30).unwrap(),
                )))
                .build()
                .unwrap();
            TestDisplay::at_level(&mut player, date, ability);
            player.statistics.played = player.statistics.appearance_evidence().len() as u16;
            player
        }

        fn many(
            first_id: u32,
            position: PlayerPositionType,
            n: u32,
            ability: u8,
            age: u8,
        ) -> Vec<Player> {
            (first_id..first_id + n)
                .map(|id| Self::player(id, position, ability, age))
                .collect()
        }

        /// Seniors at 120: two keepers, eight defenders, `mids` central
        /// midfielders and six strikers — 22 with six midfielders.
        fn main_roster(mids: u32) -> Vec<Player> {
            let mut players = Self::many(100, PlayerPositionType::Goalkeeper, 2, 120, 27);
            players.extend(Self::many(
                110,
                PlayerPositionType::DefenderCenter,
                8,
                120,
                27,
            ));
            players.extend(Self::many(
                130,
                PlayerPositionType::MidfielderCenter,
                mids - 2,
                120,
                27,
            ));
            players.push(Self::player(
                144,
                PlayerPositionType::MidfielderLeft,
                120,
                27,
            ));
            players.push(Self::player(
                145,
                PlayerPositionType::MidfielderRight,
                120,
                27,
            ));
            players.extend(Self::many(150, PlayerPositionType::Striker, 6, 120, 27));
            players
        }

        fn team(id: u32, tt: TeamType, league: bool, players: Vec<Player>) -> crate::Team {
            TeamBuilder::new()
                .id(id)
                .league_id(league.then_some(id))
                .club_id(100)
                .name(format!("{tt:?}"))
                .slug(format!("{tt:?}").to_lowercase())
                .team_type(tt)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(400, 400, 400))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap()
        }

        fn club(teams: Vec<crate::Team>) -> Club {
            Club::new(
                100,
                "Club".to_string(),
                Location::new(1),
                ClubFinances::new(10_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(teams),
                ClubFacilities::default(),
            )
        }

        fn size(club: &Club, tt: TeamType) -> usize {
            club.teams
                .teams
                .iter()
                .find(|t| t.team_type == tt)
                .map_or(0, |t| t.players.len())
        }
    }

    impl Fx {
        fn unknown(id: u32, position: PlayerPositionType) -> Player {
            let mut player = Self::player(id, position, 90, 18);
            player.statistics = Default::default();
            player
        }

        fn keeper_review(distorted: bool) -> Club {
            let mut main = Self::main_roster(4);
            let mut second: Vec<_> = (201..204)
                .map(|id| Self::unknown(id, PlayerPositionType::MidfielderCenter))
                .collect();
            let prospects = (300..if distorted { 306 } else { 302 })
                .map(|id| Self::unknown(id, PlayerPositionType::Goalkeeper));
            if distorted {
                let mut deputy = main.remove(1);
                deputy.statuses.add(Self::date(), PlayerStatusType::Lst);
                deputy.statuses.add(Self::date(), PlayerStatusType::Req);
                second.push(deputy);
                main.extend(prospects);
            } else {
                second.extend(prospects);
            }
            Self::club(vec![
                Self::team(10, TeamType::Main, true, main),
                Self::team(80, TeamType::Second, true, second),
                Self::team(21, TeamType::U21, true, Vec::new()),
                Self::team(19, TeamType::U19, true, Vec::new()),
            ])
        }

        fn gloves(club: &Club, index: usize) -> Vec<u32> {
            let mut ids: Vec<_> = club.teams.teams[index]
                .players
                .iter()
                .filter(|p| p.positions.is_goalkeeper())
                .map(|p| p.id)
                .collect();
            ids.sort_unstable();
            ids
        }
    }

    #[test]
    fn keeper_review_outfield_vacancies_stay_open() {
        let mut club = Fx::keeper_review(false);
        club.rebalance_squads(Fx::date());
        assert_eq!(Fx::gloves(&club, 0), vec![100, 101]);
        assert_eq!(Fx::size(&club, TeamType::Main), 20);
        assert!(club.teams.teams[1].players.find(201).is_some());
    }

    #[test]
    fn keeper_review_restores_listed_deputy_and_development_places() {
        let mut club = Fx::keeper_review(true);
        club.rebalance_squads(Fx::date());
        assert_eq!(Fx::gloves(&club, 0), vec![100, 101]);
        for index in 1..4 {
            assert_eq!(Fx::gloves(&club, index).len(), 2);
        }
        let deputy = club.teams.teams[0].players.find(101).unwrap();
        assert!(deputy.statuses.has(PlayerStatusType::Req));
        assert!(deputy.statuses.has(PlayerStatusType::Lst));
    }

    #[test]
    fn administrative_review_keeps_the_listed_deputy_and_moves_the_surplus_keeper() {
        use crate::PlayerSquadStatus;
        let mut club = Fx::keeper_review(false);
        let date = Fx::date();
        let main = &mut club.teams.teams[0];
        main.players
            .add(Fx::player(549, PlayerPositionType::Goalkeeper, 111, 28));
        main.players
            .add(Fx::player(550, PlayerPositionType::Goalkeeper, 63, 24));
        for id in 600..606 {
            main.players
                .add(Fx::player(id, PlayerPositionType::Striker, 115, 27));
        }
        for id in [101, 550] {
            let p = main.players.find_mut(id).unwrap();
            p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotNeeded;
            p.statuses.add(date, PlayerStatusType::Lst);
        }
        club.teams.teams[1].players.take_player(&300);
        club.teams.manage_critical_squad_moves(date);
        assert!(club.teams.teams[0].players.find(101).is_some());
        assert!(club.teams.teams[1].players.find(550).is_some());
    }

    #[test]
    fn a_third_keeper_keeps_his_available_reserve_football_across_reviews() {
        let date = Fx::date();
        let mut club = Fx::keeper_review(false);
        club.teams.teams[1].players.take_player(&300);
        let main = &mut club.teams.teams[0];
        main.players
            .add(Fx::player(551, PlayerPositionType::Goalkeeper, 115, 24));
        main.players
            .add(Fx::unknown(552, PlayerPositionType::Goalkeeper));
        for week in 0..3 {
            club.rebalance_squads(date + chrono::Duration::weeks(week));
            assert_eq!(Fx::gloves(&club, 0), vec![100, 101, 551]);
            assert_eq!(Fx::gloves(&club, 1), vec![301]);
        }
    }

    #[test]
    fn a_registered_third_keeper_keeps_his_place_without_match_minutes() {
        let mut club = Fx::keeper_review(false);
        club.teams.teams[0]
            .players
            .add(Fx::unknown(702, PlayerPositionType::Goalkeeper));
        for week in 0..3 {
            let day = Fx::date() + chrono::Duration::weeks(week);
            club.teams.manage_critical_squad_moves(day);
            club.rebalance_squads(day);
            assert_eq!(Fx::gloves(&club, 0), vec![100, 101, 702]);
            assert_eq!(Fx::gloves(&club, 1), vec![300, 301]);
        }
    }

    #[test]
    fn surplus_adults_join_the_reserves_even_between_seasons_and_when_two_keepers_are_there() {
        let date = Fx::date();
        let mut main = Fx::main_roster(6);
        for (id, level) in [(700, 112), (701, 85), (702, 77)] {
            main.push(Fx::player(id, PlayerPositionType::Goalkeeper, level, 26));
        }
        let reserve = Fx::many(800, PlayerPositionType::Goalkeeper, 2, 60, 25);
        let mut club = Fx::club(vec![
            Fx::team(10, TeamType::Main, true, main),
            Fx::team(80, TeamType::Reserve, false, reserve),
            Fx::team(19, TeamType::U19, true, vec![]),
        ]);
        for week in 0..3 {
            let review = date + chrono::Duration::weeks(week);
            club.teams.manage_critical_squad_moves(review);
            club.rebalance_squads(review);
            assert_eq!(Fx::gloves(&club, 0), vec![100, 101, 700]);
            assert_eq!(Fx::gloves(&club, 1), vec![701, 702, 800, 801]);
            assert!(Fx::gloves(&club, 2).is_empty());
        }
    }

    #[test]
    fn a_single_team_club_can_list_a_genuine_surplus_veteran_once() {
        let mut club = Fx::keeper_review(false);
        club.teams.teams.truncate(1);
        club.teams.teams[0]
            .players
            .add(Fx::player(554, PlayerPositionType::Goalkeeper, 108, 27));
        club.teams.teams[0]
            .players
            .add(Fx::player(553, PlayerPositionType::Goalkeeper, 65, 34));
        for week in 0..2 {
            club.rebalance_squads(Fx::date() + chrono::Duration::weeks(week));
            let main = &club.teams.teams[0];
            assert!(
                main.players
                    .find(553)
                    .unwrap()
                    .contract
                    .as_ref()
                    .unwrap()
                    .is_transfer_listed
            );
            assert!(
                !main
                    .players
                    .find(101)
                    .unwrap()
                    .contract
                    .as_ref()
                    .unwrap()
                    .is_transfer_listed
            );
        }
    }

    #[test]
    fn three_full_backs_compete_for_one_cover_shirt() {
        use PlayerPositionType::{DefenderLeft, DefenderRight};
        let mut main = Fx::main_roster(6);
        for (i, player) in main[2..6].iter_mut().enumerate() {
            *player = Fx::player(
                player.id,
                if i < 2 { DefenderLeft } else { DefenderRight },
                if i == 1 { 85 } else { 158 },
                27,
            );
        }
        let mut club = Fx::club(vec![
            Fx::team(10, TeamType::Main, true, main),
            Fx::team(
                80,
                TeamType::Second,
                true,
                Fx::many(501, DefenderLeft, 3, 153, 20),
            ),
        ]);
        club.rebalance_squads(Fx::date());
        let roster = |club: &Club| {
            let mut ids: Vec<_> = club.teams.teams[0].players.iter().map(|p| p.id).collect();
            ids.sort_unstable();
            ids
        };
        let ids = roster(&club);
        assert_eq!(ids.iter().filter(|id| **id >= 501).count(), 1);
        assert!(
            ids.contains(&110) && !ids.contains(&111) && ids.contains(&112) && ids.contains(&113)
        );
        club.rebalance_squads(Fx::date());
        assert_eq!(roster(&club), ids);
    }

    #[test]
    fn keeper_registrations_survive_monthly_and_weekly_reviews() {
        use crate::shared::{Currency, CurrencyValue};
        use crate::{HappinessEventType, LoanSpellRecord, LoanSpellVerdict, TransferItem};
        let date = Fx::date();
        let mut club = Fx::keeper_review(true);
        club.teams.teams[1].transfer_list.add(TransferItem::new(
            101,
            CurrencyValue::new(250_000.0, Currency::Usd),
        ));
        club.rebalance_squads(date);
        let snapshot = |club: &Club| {
            let mut rows: Vec<_> = club
                .teams
                .iter()
                .flat_map(|t| {
                    t.players
                        .iter()
                        .filter(|p| p.positions.is_goalkeeper())
                        .map(move |p| {
                            (
                                p.id,
                                t.id,
                                p.statuses.has(PlayerStatusType::Lst),
                                p.statistics_history.items.len()
                                    + p.statistics_history.current.len(),
                                p.happiness
                                    .recent_events
                                    .iter()
                                    .filter(|e| {
                                        e.event_type == HappinessEventType::YouthBreakthrough
                                    })
                                    .count(),
                            )
                        })
                })
                .collect();
            rows.sort_unstable();
            rows
        };
        let placed = snapshot(&club);
        assert!(placed.iter().all(|row| row.4 == 0));
        assert_eq!(
            club.teams.teams[0].transfer_list.items()[0].amount.amount,
            250_000.0
        );
        assert!(!club.teams.teams[1].transfer_list.contains(101));
        let spell = LoanSpellRecord {
            verdict: LoanSpellVerdict::Peripheral,
            eligible_fixtures: 20,
            minutes: 0,
            playing_standard: None,
            starts: 0,
            appearances: 0,
            goals: 0,
            assists: 0,
            average_rating: None,
            days: 100,
            clean_sheets: 0,
            conceded: 0,
            is_goalkeeper: true,
        };
        club.on_loanee_returned(101, &spell, 0.1, 0.0, date, None);
        for week in 1..=6 {
            let day = date + chrono::Duration::weeks(week);
            if week == 5 {
                club.review_goalkeeping_department(day);
                club.review_pathways(day);
                club.audit_squad_utilization(day);
                club.trim_positional_surplus(day);
            }
            club.teams.manage_critical_squad_moves(day);
            club.rebalance_squads(day);
            assert_eq!(snapshot(&club), placed, "week {week}");
            let deputy = club.teams.teams[0].players.find(101).unwrap();
            assert!(deputy.statuses.has(PlayerStatusType::Req));
            assert!(!deputy.statuses.has(PlayerStatusType::Loa));
        }
    }

    #[test]
    fn an_earned_academy_promotion_opens_one_job_and_records_one_breakthrough() {
        let mut club = Fx::keeper_review(false);
        let main = &mut club.teams.teams[0];
        *main.players.find_mut(100).unwrap() =
            Fx::player(100, PlayerPositionType::Goalkeeper, 160, 30);
        let keeper = Fx::player(350, PlayerPositionType::Goalkeeper, 151, 18);
        club.teams.teams[3].players.add(keeper);
        club.teams.teams[3]
            .players
            .add(Fx::unknown(351, PlayerPositionType::Goalkeeper));
        for _ in 0..2 {
            club.rebalance_squads(Fx::date());
            let p = club.teams.teams[0]
                .players
                .find(350)
                .expect("academy deputy");
            assert_eq!(
                p.happiness
                    .recent_events
                    .iter()
                    .filter(|e| e.event_type == crate::HappinessEventType::YouthBreakthrough)
                    .count(),
                1
            );
            assert!(club.teams.teams[3].players.find(351).is_some());
        }
        let mut main_only = Fx::keeper_review(true);
        main_only.teams.teams.truncate(1);
        let ids = Fx::gloves(&main_only, 0);
        main_only.rebalance_squads(Fx::date());
        assert_eq!(Fx::gloves(&main_only, 0), ids);
    }

    /// Spartak's day-one shape: the second team holds forty boys of U19 age
    /// while the U19 cannot name a side. The U19 takes its own age group back.
    #[test]
    fn a_short_youth_side_takes_its_age_group_back_from_the_second_team() {
        let mut second = Fx::many(500, PlayerPositionType::DefenderCenter, 16, 55, 18);
        second.extend(Fx::many(
            520,
            PlayerPositionType::MidfielderCenter,
            16,
            55,
            18,
        ));
        second.extend(Fx::many(540, PlayerPositionType::Striker, 8, 55, 18));
        let mut u19 = Fx::many(300, PlayerPositionType::Goalkeeper, 2, 55, 17);
        u19.extend(Fx::many(
            310,
            PlayerPositionType::MidfielderCenter,
            4,
            55,
            17,
        ));
        let mut club = Fx::club(vec![
            Fx::team(10, TeamType::Main, true, Fx::main_roster(6)),
            Fx::team(80, TeamType::Second, true, second),
            Fx::team(19, TeamType::U19, true, u19),
        ]);

        club.rebalance_squads(Fx::date());

        assert_eq!(Fx::size(&club, TeamType::U19), SquadSize::YOUTH_MATCHDAY);
        assert_eq!(Fx::size(&club, TeamType::Second), 40 - 12);
    }

    /// A second team that is itself down to a matchday squad keeps it.
    #[test]
    fn the_second_team_never_drops_below_its_own_matchday_squad() {
        let second = Fx::many(500, PlayerPositionType::DefenderCenter, 23, 55, 18);
        let u19 = Fx::many(300, PlayerPositionType::MidfielderCenter, 6, 55, 17);
        let mut club = Fx::club(vec![
            Fx::team(10, TeamType::Main, true, Fx::main_roster(6)),
            Fx::team(80, TeamType::Second, true, second),
            Fx::team(19, TeamType::U19, true, u19),
        ]);

        club.rebalance_squads(Fx::date());

        assert_eq!(Fx::size(&club, TeamType::Second), SquadSize::MIN_MAIN);
        assert_eq!(Fx::size(&club, TeamType::U19), 7);
    }

    /// A U21 that plays no fixtures has nothing to fill, and its boys are
    /// the first handed back to a U19 that does.
    #[test]
    fn a_league_less_squad_gives_its_boys_to_the_one_that_plays() {
        let u21 = Fx::many(700, PlayerPositionType::MidfielderCenter, 5, 50, 15);
        let u19 = Fx::many(300, PlayerPositionType::DefenderCenter, 6, 55, 17);
        let mut club = Fx::club(vec![
            Fx::team(10, TeamType::Main, true, Fx::main_roster(6)),
            Fx::team(21, TeamType::U21, false, u21),
            Fx::team(19, TeamType::U19, true, u19),
        ]);

        club.rebalance_squads(Fx::date());

        assert_eq!(Fx::size(&club, TeamType::U21), 0);
        assert_eq!(Fx::size(&club, TeamType::U19), 11);
    }

    /// A first team one midfielder short opens one place, not a door: the
    /// best candidate fills it and the rest stay where they play.
    #[test]
    fn a_hole_in_the_first_team_takes_one_man_not_every_youth_above_the_gap_floor() {
        let second = Fx::many(500, PlayerPositionType::MidfielderCenter, 22, 111, 22);
        let mut club = Fx::club(vec![
            Fx::team(10, TeamType::Main, true, Fx::main_roster(5)),
            Fx::team(80, TeamType::Second, true, second),
        ]);
        let main_before = Fx::size(&club, TeamType::Main);

        club.rebalance_squads(Fx::date());

        assert_eq!(Fx::size(&club, TeamType::Main), main_before + 1);
    }
    #[test]
    fn winger_moves_to_u20_and_back_as_senior_evidence_changes() {
        let date = Fx::date();
        for borrowed in [false, true] {
            for forced in [false, true] {
                let mut main = Fx::main_roster(6);
                let mut winger = Fx::player(700, PlayerPositionType::MidfielderRight, 45, 19);
                winger.statistics = Default::default();
                winger.is_force_match_selection = forced;
                if borrowed {
                    winger.contract.as_mut().unwrap().contract_type = ContractType::Youth;
                    let since = date - Duration::days(28);
                    let mut plan =
                        PlayerPlan::from_graduation(winger.position().position_group(), since);
                    plan.owner = Some(50);
                    winger.plan = Some(plan);
                    winger.contract_loan = Some(
                        PlayerClubContract::new_loan(1234, date + Duration::days(180), 50, 51, 100)
                            .starting_on(since)
                            .with_loan_match_fee(543)
                            .with_loan_wage_contribution(40),
                    );
                }
                let agreed = format!(
                    "{:?}",
                    (&winger.contract, &winger.contract_loan, &winger.plan)
                );
                main.push(winger);
                let mut club = Fx::club(vec![
                    Fx::team(10, TeamType::Main, true, main),
                    Fx::team(18, TeamType::U18, true, Vec::new()),
                    Fx::team(
                        20,
                        TeamType::U20,
                        true,
                        Fx::many(400, PlayerPositionType::MidfielderRight, 2, 35, 19),
                    ),
                ]);
                club.teams.teams[0].tactics = Some(Tactics::new(MatchTacticType::T442));
                for (week, index) in [2, 2, 0, 0].into_iter().enumerate() {
                    let review = date + Duration::weeks(week as i64);
                    if index == 0 && club.teams.teams[0].players.take_player(&145).is_some() {
                        let p = club.teams.teams[2].players.find_mut(700).unwrap();
                        TestDisplay::at_level(p, review, 165);
                    }
                    club.rebalance_squads(review);
                    club.review_youth_contracts(review);
                    let p = club.teams.teams[index]
                        .players
                        .find(700)
                        .unwrap_or_else(|| {
                            panic!(
                                "expected {index}, borrowed={borrowed}, forced={forced}, got {:?}",
                                club.teams.find_team_with_player(700).map(|t| t.team_type)
                            )
                        });
                    assert_eq!(p.is_force_match_selection, forced);
                    assert_eq!(p.is_on_loan(), borrowed);
                    if borrowed {
                        assert_eq!(
                            agreed,
                            format!("{:?}", (&p.contract, &p.contract_loan, &p.plan))
                        );
                        assert!(
                            !p.statuses.has(PlayerStatusType::Loa)
                                && !p.statuses.has(PlayerStatusType::Lst)
                        );
                        assert!(
                            !club
                                .transfer_plan
                                .loan_out_candidates
                                .iter()
                                .any(|c| c.player_id == p.id)
                        );
                    }
                    let entries: Vec<_> = p
                        .decision_history
                        .items
                        .iter()
                        .filter(|e| e.decision.starts_with("dec_squad_"))
                        .collect();
                    assert_eq!(entries.len(), if week < 2 { 1 } else { 2 });
                    assert_eq!(entries[0].date, date);
                    assert_eq!(
                        entries[0].movement,
                        format!(
                            "{} → {}",
                            club.teams.teams[0].name, club.teams.teams[2].name
                        )
                    );
                    if week >= 2 {
                        assert_eq!(entries[1].date, date + Duration::weeks(2));
                        assert_eq!(entries[1].decision, "dec_squad_senior_promotion");
                    }
                }
            }
        }
    }

    #[test]
    fn covered_u18_winger_can_take_an_open_u20_shirt() {
        let date = Fx::date();
        for borrowed in [false, true] {
            let mut u18 = Fx::many(500, PlayerPositionType::DefenderCenter, 17, 40, 17);
            u18.extend(Fx::many(
                600,
                PlayerPositionType::MidfielderRight,
                2,
                65,
                17,
            ));
            if borrowed {
                u18[17].contract_loan = Some(PlayerClubContract::new_loan(
                    1234,
                    date + Duration::days(180),
                    50,
                    51,
                    100,
                ));
            }
            let mut club = Fx::club(vec![
                Fx::team(10, TeamType::Main, true, Fx::main_roster(6)),
                Fx::team(18, TeamType::U18, true, u18),
                Fx::team(
                    20,
                    TeamType::U20,
                    true,
                    Fx::many(475, PlayerPositionType::DefenderCenter, 7, 45, 19),
                ),
            ]);
            for _ in 0..2 {
                club.rebalance_squads(date);
                assert!(club.teams.teams[2].players.contains(600));
                assert!(club.teams.teams[1].players.contains(601));
            }
        }
    }

    #[test]
    fn borrowed_keepers_hold_senior_duty_or_move_for_development() {
        let date = Fx::date();
        let mut main = Fx::main_roster(6);
        main.extend([
            Fx::unknown(300, PlayerPositionType::Goalkeeper),
            Fx::unknown(301, PlayerPositionType::Goalkeeper),
        ]);
        for p in main.iter_mut().filter(|p| [101, 300, 301].contains(&p.id)) {
            p.contract_loan = Some(PlayerClubContract::new_loan(
                1000,
                date + Duration::days(180),
                50,
                51,
                100,
            ));
        }
        let mut club = Fx::club(vec![
            Fx::team(10, TeamType::Main, true, main),
            Fx::team(20, TeamType::U20, true, Vec::new()),
        ]);
        for _ in 0..2 {
            club.rebalance_squads(date);
            assert!(club.teams.teams[0].players.contains(101));
            assert!(
                Fx::gloves(&club, 1)
                    .iter()
                    .any(|id| [300, 301].contains(id))
            );
        }
    }
}
