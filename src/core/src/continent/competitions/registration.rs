//! Continental lists live for one edition. A domestic squad transfer does
//! not change a player's employment spell, but a return from loan does.
use super::{CompetitionStage, CompetitionTier, ContinentalCompetitions};
use crate::club::player::events::discipline::CompetitionFamily;
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::statistics::StuckCareerScan;
use crate::club::staff::perception::SeniorRole;
use crate::league::simulation::matchday::MatchdayCommitments;
use crate::r#match::squad::selection::helpers::PlayerAvailability;
use crate::r#match::squad::selection::model::{
    EligibilityDecision, EligibilityEvaluator, FixtureEligibility,
};
use crate::{Club, Country, Person, Player, Team};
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
}

impl Review {
    fn eligible(self, p: &Player, club: u32, slug: &str, day: NaiveDate) -> bool {
        !p.is_retired()
            && !p
                .contract_loan
                .as_ref()
                .is_some_and(|loan| loan.expiration < day)
            && !p.cup_tied_for(self.competition, Some(self.edition), Some(club), slug, day)
    }

    fn supersedes(self, other: Self) -> bool {
        self.competition == other.competition
            && (self.edition, self.knockout) > (other.edition, other.knockout)
    }

    pub(super) fn new(tier: &CompetitionTier, edition: u16, stage: CompetitionStage) -> Self {
        let knockout = !matches!(
            stage,
            CompetitionStage::NotStarted
                | CompetitionStage::Qualifying
                | CompetitionStage::GroupStage
        );
        Self {
            competition: tier.slug(),
            edition,
            knockout,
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
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ContinentalSquads {
    entries: Vec<ContinentalSquad>,
    pub(crate) next: Option<Review>,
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
    ) {
        if !CareerComparison::enabled() {
            return;
        }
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
                let review = Review::new(&tier, year, tie.stage);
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

impl Club {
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
            None => ContinentalSquad::select(self, main, review, day),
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
}

impl Candidate {
    fn read(player: &Player, side: &Team, main: &Team, date: NaiveDate) -> Self {
        let role = player.position();
        let declared_keeper = role.is_goalkeeper()
            && main.staffs.keeper_plan().is_some_and(|plan| {
                plan.number_one() == Some(player.id) || plan.deputy() == Some(player.id)
            });
        let level = SeniorRole::read(player, role, main, date).level(main, role);
        Self {
            place: Place::of(player),
            group: role.position_group().index(),
            declared_keeper,
            first_team: side.id == main.id,
            level: level.unwrap_or_default(),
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
    const LIMIT: usize = 25;
    // Leave four flexible places once the lines of the side have cover.
    const COVER: [usize; 4] = [3, 7, 7, 4];

    pub(crate) fn edition(&self) -> u16 {
        self.review.edition
    }

    pub(crate) fn covers(&self, player: &Player) -> bool {
        self.cover.contains(&Place::of(player))
    }

    pub(crate) fn admits(&self, player: &Player) -> bool {
        self.registered(player) || self.covers(player)
    }

    fn registered(&self, player: &Player) -> bool {
        // A loan joins the borrower's list on arrival, including between
        // submission dates. It never uses a permanent member's place.
        if let Some(loan) = &player.contract_loan {
            return loan.loan_to_club_id == Some(self.club)
                && loan.started.is_none_or(|day| day <= self.matchday)
                && self.matchday <= loan.expiration;
        }
        let place = Place::of(player);
        self.senior.contains(&place) || self.youth.contains(&place)
    }

    fn select(club: &Club, main: &Team, review: Review, day: NaiveDate) -> Self {
        let mut youth = Vec::new();
        let mut candidates = Vec::new();
        for (side, p) in club.teams.players_by_side() {
            if p.is_on_loan() || !review.eligible(p, club.id, &main.slug, day) {
                continue;
            }
            if p.age(day) <= 21
                && StuckCareerScan::club_tenure_days(p, day).is_some_and(|days| days >= 730)
            {
                youth.push(Place::of(p));
            } else {
                candidates.push(Candidate::read(p, side, main, day));
            }
        }
        candidates.sort_unstable_by_key(|p| Reverse(p.rank()));
        let mut remaining = Self::COVER;
        let mut senior = Vec::with_capacity(Self::LIMIT);
        for p in &candidates {
            if remaining[p.group] > 0 {
                senior.push(p.place);
                remaining[p.group] -= 1;
            }
        }
        for p in &candidates {
            if senior.len() == Self::LIMIT {
                break;
            }
            if !senior.contains(&p.place) {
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
        let mut keepers = 0usize;
        let mut outfield = 0usize;
        let mut spare = Vec::new();
        for (side, p) in club.teams.players_by_side() {
            if unavailable.contains(&p.id)
                || !self.review.eligible(p, club.id, &main.slug, self.matchday)
                || !PlayerAvailability::is_available(p, false)
                || !matches!(
                    EligibilityEvaluator::evaluate(p, &fixture, self.matchday, false),
                    EligibilityDecision::Eligible | EligibilityDecision::SoftLimited { .. }
                )
            {
                continue;
            }
            if self.admits(p) {
                if p.positions.is_goalkeeper() {
                    keepers += 1;
                } else {
                    outfield += 1;
                }
            } else if !p.is_on_loan() {
                spare.push((side, p));
            }
        }
        if keepers > 0 && outfield >= 10 {
            return;
        }
        spare.sort_by_cached_key(|(side, p)| {
            Reverse(Candidate::read(p, side, main, self.matchday).rank())
        });
        for (_, p) in spare {
            if p.positions.is_goalkeeper() {
                if keepers > 0 {
                    continue;
                }
                keepers += 1;
            } else {
                if outfield >= 10 {
                    continue;
                }
                outfield += 1;
            }
            self.cover.push(Place::of(p));
        }
    }
}

#[cfg(test)]
mod tests;
