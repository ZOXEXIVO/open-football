//! Continental lists live for one edition. A domestic squad transfer does
//! not change a player's employment spell, but a return from loan does.
use super::{CompetitionStage, CompetitionTier, ContinentalCompetitions};
use crate::club::player::events::discipline::CompetitionFamily;
use crate::club::player::model::registration::{
    ListDecision, NextSubmission, Submission, TrainingCredit,
};
use crate::club::staff::perception::SeniorRole;
use crate::competitions::rules::{FootballRules, Registration};
use crate::competitions::{AssociationId, CompetitionId, EditionId, TeamLevel};
use crate::league::simulation::matchday::MatchdayCommitments;
use crate::r#match::squad::selection::helpers::PlayerAvailability;
use crate::r#match::squad::selection::model::{
    EligibilityDecision, EligibilityEvaluator, FixtureEligibility,
};
use crate::{Club, Country, Player, Team};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;
use std::cmp::Reverse;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    player: u32,
    spell: u32,
}

impl Place {
    fn of(player: &Player) -> Self {
        Self {
            player: player.id,
            spell: player.registration,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Review {
    competition: &'static str,
    edition: u16,
    knockout: bool,
    identity: EditionId,
    rule: Registration,
    revision: u8,
}

impl Review {
    pub(super) fn for_stage(
        tier: &CompetitionTier,
        year: u16,
        stage: CompetitionStage,
        rules: &FootballRules,
    ) -> Self {
        let mut review = Self::new(tier, year, stage);
        if let Some(profile) = rules.club(review.identity.competition, year) {
            review.rule = profile.registration;
            review.identity.profile_version = profile.version;
        }
        review
    }

    /// An opening invitation cannot rely on a future signing or renewal.
    /// Count keepers in every squad, including potential List B players.
    pub(super) fn has_keeper_cover(self, club: &Club, day: NaiveDate) -> bool {
        if !matches!(self.rule, Registration::Uefa { .. }) {
            return true;
        }
        let Some(main) = club.teams.main() else {
            return false;
        };
        club.teams
            .players_by_side()
            .filter(|(_, p)| {
                p.position().is_goalkeeper()
                    && (p.is_on_loan() || p.contract.as_ref().is_some_and(|c| c.expiration > day))
                    && self.eligible(p, club.id, &main.slug, day)
            })
            .take(ContinentalSquad::UEFA_TOTAL_KEEPERS)
            .count()
            == ContinentalSquad::UEFA_TOTAL_KEEPERS
    }

    fn loan_allows(p: &Player, club: u32, day: NaiveDate) -> bool {
        p.contract_loan.as_ref().is_none_or(|loan| {
            loan.loan_to_club_id.is_none_or(|id| id == club)
                && loan.started.is_none_or(|start| start <= day)
                && day <= loan.expiration
        })
    }

    fn eligible(self, p: &Player, club: u32, slug: &str, day: NaiveDate) -> bool {
        !p.is_retired()
            && Self::loan_allows(p, club, day)
            && (self.waives_prior_appearance()
                || !p.cup_tied_for(self.competition, Some(self.edition), Some(club), slug, day))
    }

    fn supersedes(self, other: Self) -> bool {
        self.competition == other.competition
            && (self.edition, self.revision) > (other.edition, other.revision)
    }

    fn waives_prior_appearance(self) -> bool {
        self.knockout && matches!(self.rule, Registration::Uefa { .. })
    }

    fn limits(self) -> (usize, usize, usize, usize) {
        match self.rule {
            Registration::Uefa {
                senior,
                local,
                club_trained,
                amendments,
            } => (
                usize::from(senior),
                usize::from(senior - local),
                usize::from(senior - club_trained),
                usize::from(amendments),
            ),
            Registration::Libertadores => (
                50,
                50,
                50,
                match self.revision {
                    2 => 5,
                    3 | 4 => 3,
                    _ => 0,
                },
            ),
            _ => (usize::MAX, usize::MAX, usize::MAX, usize::MAX),
        }
    }

    pub(super) fn new(tier: &CompetitionTier, edition: u16, stage: CompetitionStage) -> Self {
        let knockout = !matches!(
            stage,
            CompetitionStage::NotStarted
                | CompetitionStage::Qualifying
                | CompetitionStage::GroupStage
        );
        let cup = tier == &CompetitionTier::CopaLibertadores;
        let revision = if cup {
            match stage {
                CompetitionStage::RoundOf32 | CompetitionStage::RoundOf16 => 2,
                CompetitionStage::QuarterFinals => 3,
                CompetitionStage::SemiFinals | CompetitionStage::Final => 4,
                _ => 1,
            }
        } else if knockout {
            2
        } else {
            1
        };
        Self {
            competition: tier.slug(),
            edition,
            knockout,
            identity: EditionId {
                competition: CompetitionId::Continental(tier.league_id()),
                association: AssociationId::Confederation(if cup { 3 } else { 1 }),
                level: TeamLevel::Senior,
                start_year: edition,
                profile_version: 1,
            },
            rule: if cup {
                Registration::Libertadores
            } else {
                Registration::Uefa {
                    senior: 25,
                    local: 8,
                    club_trained: 4,
                    amendments: 3,
                }
            },
            revision,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ContinentalSquad {
    club: u32,
    review: Review,
    matchday: NaiveDate,
    senior: Vec<Place>,
    youth: Vec<Place>,
    cover: Vec<Place>,
    keeper_minimum_met: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ContinentalSquads {
    entries: Vec<ContinentalSquad>,
    pub(crate) next: Option<Review>,
    approvals: Vec<KeeperApproval>,
}

impl ContinentalSquads {
    /// Only a published tie can support a pitch. Emergency permission
    /// cannot be promised when recruiting a new arrival.
    pub(crate) fn open_to_signing(&self) -> Option<bool> {
        let next = self.next?;
        Some(
            !self
                .entries
                .iter()
                .any(|e| e.review == next || e.review.supersedes(next)),
        )
    }

    pub(crate) fn for_match(&self, competition: &str, day: NaiveDate) -> Option<&ContinentalSquad> {
        self.entries
            .iter()
            .find(|list| list.review.competition == competition && list.matchday == day)
    }

    pub(crate) fn admits_on(&self, player: &Player, date: NaiveDate) -> bool {
        self.entries
            .iter()
            .any(|list| list.matchday == date && list.admits(player))
    }

    fn put(&mut self, list: ContinentalSquad) {
        self.entries
            .retain(|old| old.review.competition != list.review.competition);
        self.entries.push(list);
    }
}

impl ContinentalCompetitions {
    pub(crate) fn register_matchday(
        &self,
        countries: &mut [Country],
        day: NaiveDate,
        commitments: &MatchdayCommitments,
        rules: &FootballRules,
    ) {
        let competitions = [
            (
                CompetitionTier::ChampionsLeague,
                self.champions_league.season_year,
                &self.champions_league.matches,
            ),
            (
                CompetitionTier::EuropaLeague,
                self.europa_league.season_year,
                &self.europa_league.matches,
            ),
            (
                CompetitionTier::ConferenceLeague,
                self.conference_league.season_year,
                &self.conference_league.matches,
            ),
            (
                CompetitionTier::CopaLibertadores,
                self.copa_libertadores.season_year,
                &self.copa_libertadores.matches,
            ),
        ];
        for (tier, year, matches) in competitions {
            let mut fixtures = FxHashMap::default();
            for tie in matches
                .iter()
                .filter(|m| m.date == day && m.result.is_none())
            {
                let review = Review::for_stage(&tier, year, tie.stage, rules);
                fixtures.insert(tie.home_team, (review, tie.away_team));
                fixtures.insert(tie.away_team, (review, tie.home_team));
            }
            if fixtures.is_empty() {
                continue;
            }
            for club in countries.iter_mut().flat_map(|c| &mut c.clubs) {
                if let Some(&(review, opponent)) = fixtures.get(&club.id) {
                    club.submit_continental_squad(review, opponent, day, commitments);
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct KeeperApproval {
    pub edition: EditionId,
    pub club: u32,
    pub replacement: u32,
    pub injured: u32,
    pub from: NaiveDate,
    pub through: NaiveDate,
    pub source: String,
}

impl Club {
    pub fn approve_continental_keeper(&mut self, approval: KeeperApproval) -> bool {
        if approval.club != self.id
            || approval.from > approval.through
            || approval.source.trim().is_empty()
            || approval.replacement == approval.injured
        {
            return false;
        }
        self.continental_squads.approvals.push(approval);
        true
    }

    fn submit_continental_squad(
        &mut self,
        review: Review,
        opponent: u32,
        day: NaiveDate,
        commitments: &MatchdayCommitments,
    ) {
        let Some(main) = self.teams.main() else {
            return;
        };
        let current = self
            .continental_squads
            .entries
            .iter()
            .find(|s| s.review.competition == review.competition);
        if current.is_some_and(|s| s.review.supersedes(review) || day < s.matchday) {
            return;
        }
        let existing = current.filter(|s| s.review == review);
        let mut list = match existing {
            Some(current) => current.clone(),
            None => ContinentalSquad::select(
                self,
                main,
                review,
                day,
                current.filter(|s| s.review.edition == review.edition),
            ),
        };
        list.matchday = day;
        list.emergency_cover(self, main, opponent, commitments);
        if existing.is_none() {
            list.report_decisions(self);
        }
        self.continental_squads.put(list);
    }
}

struct Candidate {
    place: Place,
    group: usize,
    declared_keeper: bool,
    first_team: bool,
    level: u8,
    club_trained: bool,
    local: bool,
}

impl Candidate {
    fn keeper(&self) -> bool {
        self.group == 0
    }

    fn read(player: &Player, side: &Team, main: &Team, date: NaiveDate) -> Self {
        let role = player.position();
        let declared_keeper = role.is_goalkeeper()
            && main.staffs.keeper_plan().is_some_and(|plan| {
                plan.number_one() == Some(player.id) || plan.deputy() == Some(player.id)
            });
        let level = SeniorRole::read(player, role, main, date).level(main, role);
        let history = &player.playing_record;
        let club_trained = history
            .training(player.birth_date, date, true, |s| s.club == main.club_id)
            == TrainingCredit::Qualified;
        let local = club_trained
            || history.current().is_some_and(|active| {
                history.training(player.birth_date, date, true, |s| {
                    s.association == active.association
                }) == TrainingCredit::Qualified
            });
        Self {
            place: Place::of(player),
            group: role.position_group().index(),
            declared_keeper,
            first_team: side.id == main.id,
            level: level.unwrap_or_default(),
            club_trained,
            local,
        }
    }

    fn rank(&self) -> (bool, u16, bool, Reverse<u32>) {
        let level = u16::from(self.level) + if self.first_team { 8 } else { 0 };
        (
            self.declared_keeper,
            level,
            self.first_team,
            Reverse(self.place.player),
        )
    }
}

impl ContinentalSquad {
    #[cfg(test)]
    const LIMIT: usize = 25;
    // Leave four flexible places once the lines of the side have cover.
    const COVER: [usize; 4] = [3, 7, 7, 4];
    const UEFA_LIST_A_KEEPERS: usize = 2;
    const UEFA_TOTAL_KEEPERS: usize = 3;

    pub(crate) fn waives_prior_appearance(&self) -> bool {
        self.review.waives_prior_appearance()
    }

    pub(super) fn valid(&self) -> bool {
        self.keeper_minimum_met
    }

    pub(crate) fn identity(&self) -> EditionId {
        self.review.identity
    }

    pub(crate) fn edition(&self) -> u16 {
        self.review.edition
    }

    pub(crate) fn covers(&self, player: &Player) -> bool {
        self.cover.contains(&Place::of(player))
    }

    pub(crate) fn admits(&self, player: &Player) -> bool {
        (self.keeper_minimum_met && self.registered(player)) || self.covers(player)
    }

    fn registered(&self, player: &Player) -> bool {
        if !Review::loan_allows(player, self.club, self.matchday) {
            return false;
        }
        let place = Place::of(player);
        self.senior.contains(&place) || self.youth.contains(&place)
    }

    fn select(
        club: &Club,
        main: &Team,
        review: Review,
        day: NaiveDate,
        previous: Option<&Self>,
    ) -> Self {
        let europe = matches!(review.rule, Registration::Uefa { .. });
        let cutoff = NaiveDate::from_ymd_opt(i32::from(review.edition) - 21, 1, 1).unwrap();
        let mut youth = Vec::new();
        let mut candidates = Vec::new();
        let mut youth_keepers = Vec::new();
        for (side, p) in club.teams.players_by_side() {
            if !review.eligible(p, club.id, &main.slug, day) {
                continue;
            }
            if europe
                && p.birth_date >= cutoff
                && p.playing_record.current().is_some_and(|active| {
                    p.playing_record
                        .list_b(club.id, active.association, p.birth_date, day)
                })
            {
                if p.position().is_goalkeeper() {
                    youth_keepers.push(Candidate::read(p, side, main, day));
                } else {
                    youth.push(Place::of(p));
                }
            } else {
                candidates.push(Candidate::read(p, side, main, day));
            }
        }
        let required = if europe {
            Self::allocate_keepers(&mut candidates, youth_keepers, &mut youth)
        } else {
            0
        };
        candidates.sort_unstable_by_key(|p| Reverse(p.rank()));
        // The unrestricted places can run out before the positional cover
        // targets are met. Submit the mandatory keepers against the same
        // quotas and amendment limit before ranking the rest of the squad.
        let mut priority = candidates.iter().filter(|p| p.keeper()).take(required);
        let mut remaining = Self::COVER;
        let mut senior = Vec::new();
        let (limit, open, outside, changes) = review.limits();
        let (mut foreign, mut external, mut added) = (0, 0, 0);
        let mut keepers = 0;
        for fill in [false, true] {
            for p in priority.by_ref().chain(&candidates) {
                let new = previous.is_some_and(|list| !list.senior.contains(&p.place));
                if senior.len() == limit
                    || senior.contains(&p.place)
                    || (!fill && remaining[p.group] == 0)
                    || (new && added >= changes)
                    || (!p.local && foreign >= open)
                    || (!p.club_trained && external >= outside)
                {
                    continue;
                }
                foreign += usize::from(!p.local);
                external += usize::from(!p.club_trained);
                added += usize::from(new);
                keepers += usize::from(p.keeper());
                if !fill {
                    remaining[p.group] -= 1;
                }
                senior.push(p.place);
            }
        }
        Self {
            club: club.id,
            review,
            matchday: day,
            senior,
            youth,
            cover: Vec::new(),
            keeper_minimum_met: keepers >= required,
        }
    }

    /// A List B keeper can take a senior place if the club needs him
    /// there. Only a keeper left on List B can cover the third place.
    fn allocate_keepers(
        candidates: &mut Vec<Candidate>,
        mut youth_keepers: Vec<Candidate>,
        youth: &mut Vec<Place>,
    ) -> usize {
        let seniors = candidates.iter().filter(|p| p.keeper()).count();
        youth_keepers.sort_unstable_by_key(|p| Reverse(p.rank()));
        let promote = Self::UEFA_LIST_A_KEEPERS
            .saturating_sub(seniors)
            .min(youth_keepers.len());
        candidates.extend(youth_keepers.drain(..promote));
        if youth_keepers.is_empty() {
            Self::UEFA_TOTAL_KEEPERS
        } else {
            youth.extend(youth_keepers.into_iter().map(|p| p.place));
            Self::UEFA_LIST_A_KEEPERS
        }
    }

    fn report_decisions(&self, club: &mut Club) {
        let Some(main) = club.teams.main_mut() else {
            return;
        };
        for player in main.players.iter_mut() {
            if self
                .review
                .eligible(player, club.id, &main.slug, self.matchday)
            {
                let decision = if self.youth.contains(&Place::of(player)) {
                    ListDecision::Youth
                } else if self.registered(player) {
                    ListDecision::Senior
                } else {
                    ListDecision::OutsideQuota
                };
                player.playing_record.decisions.push(Submission {
                    edition: self.review.identity,
                    club: club.id,
                    registration: player.registration,
                    effective: self.matchday,
                    next: (!self.registered(player)).then_some(
                        match (self.review.rule, self.review.revision) {
                            (_, 1) => NextSubmission::Knockout,
                            (Registration::Libertadores, 2) => NextSubmission::QuarterFinals,
                            (Registration::Libertadores, 3) => NextSubmission::SemiFinals,
                            _ => NextSubmission::NextEdition,
                        },
                    ),
                    decision,
                });
                player
                    .mind
                    .career
                    .continental_review(self.registered(player));
            }
        }
    }

    fn emergency_cover(
        &mut self,
        club: &Club,
        main: &Team,
        opponent: u32,
        commitments: &MatchdayCommitments,
    ) {
        self.cover.clear();
        let fixture = FixtureEligibility {
            competition: Some(self.review.identity.competition),
            team_id: main.id,
            club_id: Some(self.club),
            team_slug: main.slug.clone(),
            opponent_club_id: Some(opponent),
            family: CompetitionFamily::Continental,
            cup_slug: Some(self.review.competition.into()),
            cup_edition: Some(self.edition()),
            ..Default::default()
        };
        let unavailable = commitments.spoken_for(club, main.id);
        for approval in &club.continental_squads.approvals {
            if approval.edition != self.review.identity
                || approval.from > self.matchday
                || approval.through < self.matchday
            {
                continue;
            }
            let injured = club.teams.players_by_side().any(|(_, p)| {
                p.id == approval.injured
                    && p.positions.is_goalkeeper()
                    && p.player_attributes.is_injured
                    && self.registered(p)
            });
            if !injured {
                continue;
            }
            if let Some((_, player)) = club.teams.players_by_side().find(|(_, p)| {
                p.id == approval.replacement
                    && p.positions.is_goalkeeper()
                    && !unavailable.contains(&p.id)
                    && self.review.eligible(p, club.id, &main.slug, self.matchday)
                    && PlayerAvailability::is_available(p, false)
                    && matches!(
                        EligibilityEvaluator::evaluate(p, &fixture, self.matchday, false),
                        EligibilityDecision::Eligible | EligibilityDecision::SoftLimited { .. }
                    )
            }) {
                self.cover.push(Place::of(player));
            }
        }
    }
}

#[cfg(test)]
mod tests;
