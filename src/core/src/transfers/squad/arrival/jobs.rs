//! A coach's forecast can change. Only the job and share agreed by the
//! parties are booked against future fixtures.
use super::{
    ArrivalCandidate, ArrivalProjection, BorrowerPlayingTime, Country, InternalOptions,
    LoanFootballBoard, LoanPromise, PersonalTermsOffer, PlacementRequest, PlayerSquadStatus,
    PromisedSquadStatus, ScoutView,
};
use crate::club::player::mind::objective::loans::LoanDuty;
use crate::club::player::transfer::LevelFloor;
use crate::club::staff::goalkeeping::{
    GoalkeepingDepartment, KeeperCoachAuthority, KeeperRoom, KeeperRoomPlan,
};
use crate::club::staff::perception::{CoachProfile, FootballObserver};
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::loan::LoanTerm;
use crate::transfers::loan::observation::LoanCondition;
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

#[derive(Clone, Copy)]
struct JobCapacity {
    fixtures: u16,
    eligible: u16,
    cup: u16,
}

impl JobCapacity {
    fn limit(self, job: LoanJob) -> f32 {
        if self.fixtures == 0 {
            return 0.;
        }
        let games = if job.duty == LoanDuty::Deputy {
            self.eligible.min(self.cup)
        } else {
            self.eligible
        };
        job.forecast
            .min(f32::from(games) / f32::from(self.fixtures))
    }
}

impl LoanJob {
    /// Compare the new forecast with both parts of the old promise. A
    /// deputy can count only ties the keeper department would allocate.
    fn delivers(self, original: Self, share: f32, minimum: u16, room: JobCapacity) -> bool {
        let limit = room.limit(self);
        self.duty == original.duty
            && self.term.end == original.term.end
            && limit + f32::EPSILON >= share
            && minimum > 0
            && limit + f32::EPSILON >= f32::from(minimum) / f32::from(room.fixtures)
    }

    pub(crate) fn level(self, floor: LevelFloor, request: Option<PlacementRequest>) -> LevelFloor {
        let consent = request
            .filter(|r| r.approved(self.duty, self.term))
            .and_then(|r| r.preference);
        floor.for_loan(consent, self.duty, self.term)
    }

    fn promise(self, room: JobCapacity, home: f32) -> Option<(f32, u16)> {
        let JobCapacity { fixtures, cup, .. } = room;
        if fixtures == 0 {
            return None;
        }
        let limit = room.limit(self);
        let share = match self.duty {
            LoanDuty::Starter if limit >= 0.5 => limit.min(0.70),
            LoanDuty::Rotation if limit >= 0.25 => limit.min(0.40),
            LoanDuty::InjuryCover if limit >= 0.25 => limit.min(0.70),
            LoanDuty::Deputy if cup > 0 && cup <= fixtures => f32::from(cup) / f32::from(fixtures),
            _ => return None,
        };
        let minimum = if self.duty == LoanDuty::Deputy {
            cup
        } else {
            (share * f32::from(fixtures)).floor() as u16
        };
        (share <= limit + f32::EPSILON && share > home && minimum > 0).then_some((share, minimum))
    }
}

impl LoanFootballBoard<'_> {
    /// Only the registered squad and the calendar are fixed for the round.
    /// Pending offers reserve their shares on a fresh copy for each player.
    fn vacancies(&self) -> Vacancies {
        *self
            .reviewed
            .unwrap_or(&self.local)
            .vacancies
            .get_or_init(|| Vacancies::read(self.country, self.team, self.term, self.date))
    }

    // A regular of our standard may not displace the current starter.
    // Where a free upgrade is on offer we can spend a visit to find out.
    // This is the least work worth investigating, never an offered share.
    pub(super) fn scout_for_depth(
        &self,
        candidate: ArrivalCandidate,
        request: PlacementRequest,
        home: f32,
    ) -> Option<u8> {
        let end = self.term.end?;
        if request.position.is_goalkeeper() || !self.funded(request.support, 0.) {
            return None;
        }
        let term = LoanTerm {
            start: self.term.start,
            end,
        };
        let rotation = request.preference.is_none() || request.approved(LoanDuty::Rotation, term);
        let (duty, share) = if rotation {
            (LoanDuty::Rotation, 0.25)
        } else {
            (LoanDuty::Starter, 0.50)
        };
        if self.remaining_fixtures() * share < 1.0 || share <= home || share < request.minimum {
            return None;
        }
        let mut jobs = self.vacancies();
        for b in &self.reserved {
            jobs.reserve(b.role);
        }
        self.team
            .tactics()
            .positions()
            .iter()
            .any(|&p| candidate.roles.can_play(p) && request.fits(p) && jobs.open(duty, p))
            .then_some((share * 100.) as u8)
    }

    pub(super) fn possible_deputy(&self, r: PlacementRequest, home: f32) -> Option<u8> {
        let term = LoanTerm {
            start: self.date,
            end: self.term.end?,
        };
        if !r.position.is_goalkeeper() || !r.approved(LoanDuty::Deputy, term) {
            return None;
        }
        let mut jobs = self.vacancies();
        for b in &self.reserved {
            jobs.reserve(b.role);
        }
        let share = f32::from(jobs.cup) / f32::from(self.fixtures_in_term().max(1));
        (jobs.open(LoanDuty::Deputy, r.position) && share > home).then_some((share * 100.) as u8)
    }

    /// A full depth chart can contain a contestable shirt. Compare the
    /// incumbent to this team's regular standard without inserting a
    /// fictional player into its keeper order.
    pub(super) fn contestable(&self, r: PlacementRequest, regular: u8, home: f32) -> Option<u8> {
        let term = LoanTerm {
            start: self.term.start,
            end: self.term.end?,
        };
        let position = r.position;
        let mut jobs = self.vacancies();
        for b in &self.reserved {
            jobs.reserve(b.role);
        }
        if let Some(back) = jobs.relief[position.position_group().index()] {
            let short = LoanTerm {
                end: back.min(term.end),
                ..term
            };
            if jobs.open(LoanDuty::InjuryCover, position)
                && r.approved(LoanDuty::InjuryCover, short)
                && home < 0.5
                && self
                    .programme()
                    .dates
                    .iter()
                    .any(|g| g.day > 0 && g.day < ArrivalProjection::offset(self.date, short.end))
            {
                return Some(50);
            }
        }
        if !position.is_goalkeeper()
            || !jobs.open(LoanDuty::Starter, position)
            || !r.accepts(position, 0.5, home)
            || self.programme().dates.len() < 2
        {
            return None;
        }
        let first = self.team.staffs.keeper_plan()?.number_one()?;
        let starter = self.team.players.find(first)?;
        if starter.is_force_match_selection || starter.player_attributes.is_injured {
            return None;
        }
        // A season with no public appearances yet tells the club nothing
        // new about its own keepers. Use the same staff assessments as the
        // eventual selection review, cached for this round of invitations.
        let best = self
            .reviewed
            .unwrap_or(&self.local)
            .keeper_level
            .get_or_init(|| {
                self.club
                    .keeper_room(self.date)
                    .iter()
                    .filter(|p| p.team_id == self.team.id && !p.is_injured)
                    .map(|p| p.level)
                    .max()
            });
        best.is_some_and(|level| level > 0 && level < regular)
            .then_some(50)
    }

    /// The selection review interprets the recorded performances through
    /// the goalkeeping lead. A scout's grade cannot displace an incumbent
    /// when the same displays would leave the order unchanged on arrival.
    fn compare_keeper(&self, room: &mut KeeperRoom, candidate: ArrivalCandidate) {
        let profile = self
            .team
            .staffs
            .goalkeeping_lead()
            .map(CoachProfile::from_staff);
        let observer = profile
            .as_ref()
            .map_or(FootballObserver::Public, |profile| {
                FootballObserver::Staff {
                    profile,
                    club: Some(self.club.id),
                    team: None,
                }
            });
        let reading = candidate.evidence.and_then(|roles| {
            roles[TacticalDuty::Defend.index()]
                .observed_by(observer, candidate.id)
                .for_shirt()
        });
        let scout = ScoutView::for_brief(&self.club.transfer_plan, candidate.id, self.date, None);
        let (level, confidence) = reading.map_or((candidate.level, 0.), |r| {
            (
                candidate.level.min(r.level.round() as u8),
                scout
                    .confidence
                    .map_or(r.confidence, |c| c.min(r.confidence)),
            )
        });
        room.consider(
            self.team.id,
            candidate.id,
            candidate.age,
            level,
            confidence,
            reading.is_none() && candidate.access.private && candidate.access.confirmed,
        );
    }

    fn keeper_order(&self, candidate: ArrivalCandidate) -> Option<KeeperRoomPlan> {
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
                self.compare_keeper(&mut room, other);
            }
        }
        self.compare_keeper(&mut room, candidate);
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

    /// A player without a negotiated alternative can compete only for
    /// the normal first-team job. An incumbent stays in place unless
    /// the department chooses the recruit on its own evidence.
    pub(super) fn starting_keeper(
        &self,
        candidate: ArrivalCandidate,
        brief: PlayerSquadStatus,
        start: u16,
    ) -> Option<BorrowerPlayingTime> {
        let previous = self.team.staffs.keeper_plan();
        let promoted = previous
            .and_then(|p| p.number_one())
            .filter(|&id| id != candidate.id)
            .and_then(|_| self.keeper_order(candidate))
            .filter(|p| p.number_one() == Some(candidate.id))
            .and_then(|p| p.glove_share(candidate.id));
        let mut role = self.shirts().project(
            candidate,
            brief,
            start..self.days,
            &self.reserved,
            Some(self.programme()),
            previous.filter(|_| promoted.is_none()),
        )?;
        if let Some(share) = promoted {
            role.share = role.share.min(share);
        }
        Some(role)
    }

    fn fixtures_in_term(&self) -> u16 {
        self.programme().count()
    }

    fn capacity(&self, candidate: ArrivalCandidate, cup: u16) -> JobCapacity {
        let run = self.programme();
        let dated = run
            .dates
            .iter()
            .enumerate()
            .filter(|(index, game)| candidate.access.eligible(run, game, *index))
            .count() as u16;
        JobCapacity {
            fixtures: run.count(),
            eligible: dated + run.undated,
            cup,
        }
    }

    fn deputy_ties(&self, candidate: ArrivalCandidate, reach: f32) -> u16 {
        let run = self.programme();
        let private = candidate.access.private
            && candidate
                .evidence
                .and_then(|r| r[TacticalDuty::Defend.index()].for_shirt())
                .is_none_or(|r| r.confidence < 0.20);
        Vacancies::ties(self.country, self.team.id, self.term, reach, |date| {
            let day = ArrivalProjection::offset(self.date, date);
            run.dates.iter().enumerate().any(|(i, game)| {
                game.day == day
                    && candidate.access.eligible(run, game, i)
                    && (!private || candidate.access.supported(self.date, day))
            })
        })
    }

    pub(super) fn work(
        &self,
        candidate: ArrivalCandidate,
        request: PlacementRequest,
        home: f32,
    ) -> Option<PersonalTermsOffer> {
        let jobs = self.vacancies();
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

    /// Use the same coach, competition and existing commitments for a new
    /// offer and an agreed job. Only the former needs a preferred duty.
    fn forecast(
        &self,
        candidate: ArrivalCandidate,
        request: PlacementRequest,
        mut jobs: Vacancies,
        agreed: Option<LoanDuty>,
    ) -> Result<(BorrowerPlayingTime, LoanJob, Vacancies), LoanCondition> {
        use LoanCondition::*;
        let term = LoanTerm {
            start: self.term.start,
            end: self.term.end.ok_or(Expired)?,
        };
        for b in &self.reserved {
            jobs.reserve(b.role);
        }
        let keeper = candidate.position.is_goalkeeper();
        let order = if keeper {
            Some(self.keeper_order(candidate).ok_or(Duty)?)
        } else {
            None
        };
        let start = ArrivalProjection::offset(self.date, term.start);
        let mut role = self
            .shirts()
            .project(
                candidate.for_placement(Some(request)),
                PlayerSquadStatus::FirstTeamRegular,
                start..self.days,
                &self.reserved,
                Some(self.programme()),
                None,
            )
            .ok_or(Projection)?;
        let i = role.position.position_group().index();
        // The coach has already projected a share against the actual squad.
        // Only a paid move also needs to justify spending on this position.
        if agreed.is_none()
            && !self.funded(request.support, 0.)
            && !InternalOptions::needed(
                self.country,
                self.club,
                candidate,
                role.position,
                self.date,
                self.term,
            )
        {
            return Err(Projection);
        }
        let relief = jobs.relief[i].is_some_and(|back| term.end <= back)
            && agreed.map_or_else(
                || request.approved(LoanDuty::InjuryCover, term),
                |d| d == LoanDuty::InjuryCover,
            );
        let duty = if relief {
            LoanDuty::InjuryCover
        } else if let Some(plan) = order {
            if plan.number_one() == Some(candidate.id) {
                role.share = role.share.min(plan.glove_share(candidate.id).ok_or(Duty)?);
                LoanDuty::Starter
            } else if plan.credible_deputy() == Some(candidate.id) {
                let reach = plan.deputy_competition().ok_or(Duty)?.reach;
                jobs.cup = self.deputy_ties(candidate, reach);
                role.status = PlayerSquadStatus::MainBackupPlayer;
                role.share = plan
                    .glove_share(candidate.id)
                    .ok_or(Duty)?
                    .min(1. - jobs.held[i])
                    .min(f32::from(jobs.cup) / f32::from(self.fixtures_in_term().max(1)));
                LoanDuty::Deputy
            } else {
                return Err(Duty);
            }
        } else if agreed != Some(LoanDuty::Rotation)
            && role.share >= 0.50
            && matches!(
                role.status,
                PlayerSquadStatus::FirstTeamRegular | PlayerSquadStatus::KeyPlayer
            )
        {
            LoanDuty::Starter
        } else {
            LoanDuty::Rotation
        };
        // An existing job was approved on its original start date and
        // checked by PlacementRequest::check. Recheck the football here.
        if agreed.map_or_else(|| !request.approved(duty, term), |d| d != duty) {
            return Err(Duty);
        }
        if !request.fits(role.position) {
            return Err(Position);
        }
        if duty == LoanDuty::Deputy && jobs.cup == 0 {
            return Err(Fixtures);
        }
        if !jobs.open(duty, role.position) {
            return Err(Commitment);
        }
        let job = LoanJob {
            duty,
            term,
            forecast: role.share,
        };
        Ok((role, job, jobs))
    }

    fn project_job(
        &self,
        candidate: ArrivalCandidate,
        request: PlacementRequest,
        home: f32,
        jobs: Vacancies,
    ) -> Option<PersonalTermsOffer> {
        let fixtures = self.fixtures_in_term();
        if fixtures == 0 || candidate.level == 0 {
            return None;
        }
        let (mut role, job, jobs) = self.forecast(candidate, request, jobs, None).ok()?;
        let i = role.position.position_group().index();
        let (share, minimum) = job.promise(self.capacity(candidate, jobs.cup), home)?;
        if share + jobs.held[i]
            > role.position.position_group().typical_starters() as f32 + f32::EPSILON
        {
            return None;
        }
        role.share = share;
        Some(PersonalTermsOffer {
            loan_job: Some(job),
            loan_end: Some(job.term.end),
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
            return Self::terms(country, buyer, candidate, development, until, date, home);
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
        start: NaiveDate,
    ) -> Result<(), LoanCondition> {
        use LoanCondition::*;
        let job = terms.loan_job.ok_or(Duty)?;
        let request = terms.placement_request.ok_or(Consent)?;
        PlacementRequest::check(Some(request), terms).ok_or(Requirement)?;
        let minimum = terms.loan_min_appearances.ok_or(Fixtures)?;
        let original = terms.playing_time.as_ref().ok_or(Position)?;
        let mut candidate = terms.arrival_assessment.ok_or(Position)?;
        let club = country.club(buyer).ok_or(Squad)?;
        let team = club.teams.main().ok_or(Squad)?;
        if start < job.term.start || start >= job.term.end {
            return Err(Expired);
        }
        // Equivalent places compete independently in BorrowerShirts. Keep
        // the position fixed and let the coach find a deliverable place.
        candidate.roles.retain(|p| p == original.position);
        if !candidate.roles.can_play(original.position)
            || !team.tactics().positions().contains(&original.position)
        {
            return Err(Position);
        }
        let mut board = LoanFootballBoard::new(country, club, team, date, job.term.end);
        board.term.start = start;
        board.reserved =
            ArrivalProjection::reservations(country, buyer, candidate.id, date, board.term);
        let fixtures = board.fixtures_in_term();
        if fixtures < minimum {
            return Err(Fixtures);
        }
        let jobs = Vacancies::read(country, team, board.term, date);
        let group = original.position.position_group();
        let mut held = jobs;
        for b in &board.reserved {
            held.reserve(b.role);
        }
        if original.share + held.held[group.index()]
            > group.typical_starters() as f32 + f32::EPSILON
        {
            return Err(Commitment);
        }
        let (_, current, capacity) = board.forecast(candidate, request, jobs, Some(job.duty))?;
        if current.forecast + f32::EPSILON < original.share {
            return Err(Forecast);
        }
        current
            .delivers(
                job,
                original.share,
                minimum,
                board.capacity(candidate, capacity.cup),
            )
            .then_some(())
            .ok_or(Fixtures)
    }
}
