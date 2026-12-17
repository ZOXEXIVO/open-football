//! A coach's forecast can change. Only the job and share agreed by the
//! parties are booked against future fixtures.
use super::{
    ArrivalCandidate, ArrivalProjection, Country, InternalOptions, LoanFootballBoard, LoanPromise,
    PersonalTermsOffer, PlacementRequest, PlayerSquadStatus, PromisedSquadStatus, ScoutView,
};
use crate::club::player::mind::objective::loans::LoanDuty;
use crate::club::player::transfer::LevelFloor;
use crate::club::staff::goalkeeping::{
    GoalkeepingDepartment, KeeperCoachAuthority, KeeperRoomPlan,
};
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::loan::LoanTerm;
use crate::transfers::squad::vacancies::Vacancies;
use chrono::NaiveDate;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoanJob {
    pub duty: LoanDuty,
    pub term: LoanTerm,
    pub forecast: f32,
}

impl LoanJob {
    /// Compare the new forecast with both parts of the old promise. A
    /// deputy can count only ties the keeper department would allocate.
    fn delivers(self, original: Self, share: f32, minimum: u16, fixtures: u16, cup: u16) -> bool {
        let available = if self.duty == LoanDuty::Deputy {
            cup.min(fixtures)
        } else {
            (self.forecast * f32::from(fixtures)).floor() as u16
        };
        self.duty == original.duty
            && self.term.end == original.term.end
            && self.forecast + f32::EPSILON >= share
            && minimum > 0
            && available >= minimum
    }

    pub(crate) fn level(self, floor: LevelFloor, request: Option<PlacementRequest>) -> LevelFloor {
        let consent = request
            .filter(|r| r.approved(self.duty, self.term))
            .and_then(|r| r.preference);
        floor.for_loan(consent, self.duty, self.term)
    }

    fn promise(self, fixtures: u16, cup: u16, home: f32) -> Option<(f32, u16)> {
        if fixtures == 0 {
            return None;
        }
        let share = match self.duty {
            LoanDuty::Starter if self.forecast >= 0.5 => self.forecast.min(0.70),
            LoanDuty::Rotation if self.forecast >= 0.25 => self.forecast.min(0.40),
            LoanDuty::InjuryCover if self.forecast >= 0.25 => self.forecast.min(0.70),
            LoanDuty::Deputy if cup > 0 && cup <= fixtures => f32::from(cup) / f32::from(fixtures),
            _ => return None,
        };
        let minimum = if self.duty == LoanDuty::Deputy {
            cup
        } else {
            (share * f32::from(fixtures)).floor() as u16
        };
        (share <= self.forecast + f32::EPSILON && share > home && minimum > 0)
            .then_some((share, minimum))
    }
}

impl LoanFootballBoard<'_> {
    pub(super) fn possible_deputy(&self, r: PlacementRequest, home: f32) -> Option<u8> {
        let term = LoanTerm {
            start: self.date,
            end: self.term.end?,
        };
        if !r.position.is_goalkeeper() || !r.approved(LoanDuty::Deputy, term) {
            return None;
        }
        let mut jobs = Vacancies::read(self.country, self.team, self.term, self.date);
        for b in &self.reserved {
            jobs.reserve(b.role);
        }
        let share = f32::from(jobs.cup) / f32::from(self.fixtures_in_term().max(1));
        (jobs.open(LoanDuty::Deputy, r.position) && share > home).then_some((share * 100.) as u8)
    }

    fn keeper_order(&self, candidate: ArrivalCandidate) -> Option<KeeperRoomPlan> {
        let scout = ScoutView::for_brief(&self.club.transfer_plan, candidate.id, self.date, None);
        let confidence = scout
            .confidence
            .or_else(|| {
                candidate.evidence?[TacticalDuty::Defend.index()]
                    .for_shirt()
                    .map(|r| r.confidence)
            })
            .unwrap_or_default();
        let mut room = self.club.keeper_room(self.date);
        let mut plan = self.team.staffs.keeper_plan().cloned().unwrap_or_default();
        // Another agreed arrival is an attainable alternative. An entry on a
        // shopping list cannot, by itself, displace the current deputy.
        for n in self
            .country
            .transfer_market
            .incoming_for(self.club.id, candidate.id)
        {
            if n.shirt_term().overlaps(self.term)
                && let Some(other) = n
                    .current_offer
                    .personal_terms
                    .as_ref()
                    .and_then(|t| t.arrival_assessment)
                && other.position.is_goalkeeper()
            {
                let view =
                    ScoutView::for_brief(&self.club.transfer_plan, other.id, self.date, None);
                room.consider(
                    self.team.id,
                    other.id,
                    other.age,
                    other.level,
                    view.confidence.unwrap_or_default(),
                );
            }
        }
        room.consider(
            self.team.id,
            candidate.id,
            candidate.age,
            candidate.level,
            confidence,
        );
        let authority = KeeperCoachAuthority::read(
            self.team.staffs.goalkeeper_coach(),
            self.team.staffs.head_coach(),
            plan.credibility(),
        );
        plan.commit(
            GoalkeepingDepartment::review(&room, &plan, authority, self.date)?,
            self.date,
        );
        Some(plan)
    }

    /// Before the draw a full season in a home-and-away league already
    /// carries two games per opponent. No dates can yet be allocated to
    /// shorter spells, and no cup progression is implied.
    fn preseason_league_games(&self) -> Option<u16> {
        let league = self.country.league(self.team.league_id?)?;
        let end = self.term.end?;
        if league.friendly
            || league.is_cup
            || league.settings.split_season
            || league.settings.next_season_end(self.date)? != end
        {
            return None;
        }
        let calendar = league.settings.season_calendar();
        let (open, _) = calendar.playing_window(calendar.season_of(end).opening_year as u16);
        if self.date >= open
            || league
                .schedule
                .tours
                .iter()
                .flat_map(|t| &t.items)
                .any(|g| {
                    let day = g.date.date();
                    open <= day && day <= end
                })
        {
            return None;
        }
        let opponents = self
            .country
            .clubs
            .iter()
            .filter_map(|club| club.teams.main())
            .filter(|t| t.id != self.team.id && t.league_id == Some(league.id))
            .count();
        Some((opponents * 2) as u16)
    }

    fn fixtures_in_term(&self) -> u16 {
        let mut dates = Vec::new();
        let mut add = |day| {
            if day > self.date
                && self.term.end.is_some_and(|end| day < end)
                && !dates.contains(&day)
            {
                dates.push(day);
            }
        };
        let league = self.team.league_id.and_then(|id| self.country.league(id));
        for competition in league
            .into_iter()
            .chain(self.country.domestic_cup.as_ref().map(|c| &c.league))
        {
            for item in competition.schedule.tours.iter().flat_map(|t| &t.items) {
                if item.result.is_none()
                    && (item.home_team_id == self.team.id || item.away_team_id == self.team.id)
                {
                    add(item.date.date());
                }
            }
        }
        for f in self
            .team
            .fixture_window
            .domestic
            .upcoming
            .iter()
            .chain(&self.team.fixture_window.continental.upcoming)
        {
            add(f.date);
        }
        (dates.len() as u16).max(self.preseason_league_games().unwrap_or_default())
    }

    pub(super) fn work(
        &self,
        candidate: ArrivalCandidate,
        request: PlacementRequest,
        home: f32,
    ) -> Option<PersonalTermsOffer> {
        let jobs = Vacancies::read(self.country, self.team, self.term, self.date);
        if let Some(offer) = self.project_job(candidate, request, home, jobs) {
            return Some(offer);
        }
        let end = jobs.relief[request.position.position_group().index()]?;
        if end >= self.term.end?
            || !request.approved(
                LoanDuty::InjuryCover,
                LoanTerm {
                    start: self.date,
                    end,
                },
            )
        {
            return None;
        }
        let mut shorter = Self::new(self.country, self.club, self.team, self.date, end);
        shorter.reserved = ArrivalProjection::reservations(
            self.country,
            self.club.id,
            candidate.id,
            self.date,
            shorter.term,
        );
        shorter.project_job(
            candidate,
            request,
            home,
            Vacancies::read(self.country, self.team, shorter.term, self.date),
        )
    }

    fn project_job(
        &self,
        candidate: ArrivalCandidate,
        request: PlacementRequest,
        home: f32,
        mut jobs: Vacancies,
    ) -> Option<PersonalTermsOffer> {
        let term = LoanTerm {
            start: self.date,
            end: self.term.end?,
        };
        let fixtures = self.fixtures_in_term();
        if fixtures == 0 || candidate.level == 0 {
            return None;
        }
        for b in &self.reserved {
            jobs.reserve(b.role);
        }
        let keeper = candidate.position.is_goalkeeper();
        let order = if keeper {
            Some(self.keeper_order(candidate)?)
        } else {
            None
        };
        let mut role = self.shirts().project(
            candidate.for_placement(Some(request)),
            PlayerSquadStatus::FirstTeamRegular,
            0..self.days,
            &self.reserved,
            true,
            None,
        )?;
        let mut duty = if role.share >= 0.50
            && (keeper
                || matches!(
                    role.status,
                    PlayerSquadStatus::FirstTeamRegular | PlayerSquadStatus::KeyPlayer
                )) {
            LoanDuty::Starter
        } else {
            LoanDuty::Rotation
        };
        let i = role.position.position_group().index();
        if !InternalOptions::needed(
            self.country,
            self.club,
            candidate,
            role.position,
            self.date,
            self.term,
        ) {
            return None;
        }
        let relief = jobs.relief[i].is_some_and(|back| term.end <= back)
            && request.approved(LoanDuty::InjuryCover, term);
        if relief {
            duty = LoanDuty::InjuryCover;
        } else if let Some(plan) = order {
            if plan.number_one() == Some(candidate.id) {
                duty = LoanDuty::Starter;
                role.share = role.share.min(plan.glove_share(candidate.id)?);
            } else if plan.credible_deputy() == Some(candidate.id) {
                let reach = plan.deputy_competition()?.reach;
                jobs.cup = Vacancies::ties(self.country, self.team.id, self.term, reach);
                duty = LoanDuty::Deputy;
                role.status = PlayerSquadStatus::MainBackupPlayer;
                role.share = plan.glove_share(candidate.id)?.min(1. - jobs.held[i]);
            } else {
                return None;
            }
        }
        if !jobs.open(duty, role.position)
            || !request.approved(duty, term)
            || !request.fits(role.position)
        {
            return None;
        }
        let job = LoanJob {
            duty,
            term,
            forecast: role.share,
        };
        let (share, minimum) = job.promise(fixtures, jobs.cup, home)?;
        if share + jobs.held[i]
            > role.position.position_group().typical_starters() as f32 + f32::EPSILON
        {
            return None;
        }
        role.share = share;
        Some(PersonalTermsOffer {
            loan_job: Some(job),
            loan_end: Some(term.end),
            placement_request: Some(request),
            home_share: Some(home),
            arrival_assessment: Some(candidate),
            development_loan: true,
            squad_status_promise: PromisedSquadStatus::of_status(&role.status),
            playing_time: Some(role),
            loan_expected_fixtures: Some(fixtures),
            loan_min_appearances: Some(minimum),
            ..Default::default()
        })
    }
}

impl LoanPromise {
    pub(crate) fn plan(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        development: bool,
        until: NaiveDate,
        date: NaiveDate,
        request: Option<PlacementRequest>,
        home: f32,
    ) -> Option<PersonalTermsOffer> {
        let Some(request) = request.filter(|r| r.preference.is_some()) else {
            return Self::terms(country, buyer, candidate, development, until, date);
        };
        let club = country.club(buyer)?;
        let mut board = LoanFootballBoard::new(country, club, club.teams.main()?, date, until);
        board.reserved =
            ArrivalProjection::reservations(country, buyer, candidate.id, date, board.term);
        board.work(candidate, request, home)
    }

    pub(super) fn honours(
        country: &Country,
        buyer: u32,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
    ) -> Option<bool> {
        let job = terms.loan_job?;
        let minimum = terms.loan_min_appearances?;
        let original = terms.playing_time.as_ref()?;
        let now = Self::plan(
            country,
            buyer,
            terms.arrival_assessment?,
            true,
            job.term.end,
            date,
            terms.placement_request,
            terms.home_share.unwrap_or_default(),
        );
        Some(now.is_some_and(|current| {
            current.loan_job.is_some_and(|j| {
                j.delivers(
                    job,
                    original.share,
                    minimum,
                    current.loan_expected_fixtures.unwrap_or_default(),
                    current.loan_min_appearances.unwrap_or_default(),
                )
            }) && current.playing_time.is_some_and(|r| {
                r.position == original.position && r.position_slot == original.position_slot
            })
        }))
    }
}
