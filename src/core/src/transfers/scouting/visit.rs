//! One borrowed scout or manager, one specific question about a loan.
use crate::club::staff::perception::{CoachProfile, RoleAssessment, RoleReading};
use crate::club::team::fitness::fixture_window::TeamFixtureWindow;
use crate::club::team::training::TeamTraining;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::loan::{LoanEnquiry, PlacementRequest};
use crate::transfers::pipeline::{ClubTransferPlan, TransferRequest};
use crate::{Club, Country, Player, PlayerPositionType, Staff, Team, TrainingType};
use chrono::{Duration, NaiveDate};
use rustc_hash::FxHashMap;
use std::cmp::Reverse;
use std::mem::replace;

#[cfg(test)]
mod tests;

/// One borrowing club's match watches for this review. A standing
/// assignment reserves the scout on match dates, including youth games.
#[derive(Default)]
pub(crate) struct ScoutFixtures {
    watched: FxHashMap<(u32, u32), TeamFixtureWindow>,
}

impl ScoutFixtures {
    pub(crate) fn for_club(country: &Country, borrower: u32, day: NaiveDate) -> Self {
        let mut fixtures = Self::default();
        if let Some(club) = country.club(borrower) {
            for a in &club.transfer_plan.scout_match_assignments {
                let key = (a.target_club_id, a.target_team_id);
                if let Some(team) = country.club(key.0).and_then(|c| c.teams.find(key.1))
                    && team
                        .fixture_window
                        .refreshed
                        .is_some_and(|d| (0..=1).contains(&(day - d).num_days()))
                {
                    fixtures
                        .watched
                        .entry(key)
                        .or_insert_with(|| team.fixture_window.clone());
                }
            }
        }
        fixtures
    }

    fn free(&self, plan: &ClubTransferPlan, id: u32, day: NaiveDate) -> bool {
        plan.scout_match_assignments
            .iter()
            .filter(|a| a.scout_staff_id == id)
            .all(|a| {
                a.last_attended != Some(day)
                    && self
                        .watched
                        .get(&(a.target_club_id, a.target_team_id))
                        .is_some_and(|window| window.clear_on(day))
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Work {
    Match,
    Drill(usize, TrainingType),
}

/// A higher-priority booking can take today's choice of date. Return
/// the other invitation intact so it gets the same chance at a later drill.
pub(crate) enum VisitBooking {
    Booked,
    Displaced(LoanVisit),
    Deferred(LoanVisit),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct VisitRank {
    priority: Reverse<u8>,
    cost: u64,
    requested: Reverse<bool>,
    established: Reverse<bool>,
    preference: (u16, u32),
}

#[derive(Debug, Clone)]
pub(crate) struct LoanVisit {
    pub player: u32,
    pub owner: u32,
    pub borrower: u32,
    pub observer: u32,
    pub team: u32,
    pub registration: u32,
    pub position: PlayerPositionType,
    pub duty: TacticalDuty,
    pub invited: NaiveDate,
    deadline: NaiveDate,
    pub scheduled: NaiveDate,
    pub reviewed: bool,
    pub answered: bool,
    replacement: bool,
    pub fee: u32,
    pub wage: u32,
    work: Work,
    first: Option<RoleReading>,
    reading: Option<RoleReading>,
    priority: u8,
    requested: bool,
    established_at_stronger_club: bool,
}

impl LoanVisit {
    pub(crate) fn relevant(
        position: PlayerPositionType,
        duty: TacticalDuty,
        drill: &TrainingType,
    ) -> bool {
        if position.is_goalkeeper() {
            return *drill == TrainingType::GoalkeeperTraining;
        }
        *drill != TrainingType::GoalkeeperTraining && RoleAssessment::relevant_drill(duty, drill)
    }

    pub(crate) fn proposed(
        p: &Player,
        team: &Team,
        job: PlacementRequest,
        day: NaiveDate,
        fee: u32,
        wage: u32,
    ) -> Option<Self> {
        let fixtures = &team.fixture_window;
        let next = fixtures
            .domestic
            .upcoming
            .iter()
            .chain(&fixtures.continental.upcoming)
            .chain(&fixtures.development.upcoming)
            .map(|f| f.date)
            .filter(|&d| d > day && d <= day + Duration::days(7))
            .min();
        // After an unused reserve game, offer an earlier training visit.
        // Otherwise the same bench place can waste a second scout trip.
        let omitted = p
            .development_games
            .iter()
            .flatten()
            .rev()
            .find(|g| {
                g.club == team.club_id
                    && g.team == team.id
                    && p.last_transfer_date.is_none_or(|d| d <= g.date)
                    && (0..=28).contains(&(day - g.date).num_days())
            })
            .is_some_and(|g| g.minutes == 0);
        let last = match next {
            Some(game) if omitted => (game - day).num_days() - 1,
            Some(_) => 0,
            None => 14,
        };
        let (scheduled, work) = (1..=last)
            .find_map(|days| {
                let date = day + Duration::days(days);
                let (ordinal, drill) = TeamTraining::invited_session(team, p, date, |drill| {
                    Self::relevant(job.position, job.duty, drill)
                })?;
                Some((date, Work::Drill(ordinal, drill)))
            })
            .or_else(|| next.map(|game| (game, Work::Match)))?;
        Some(Self {
            player: p.id,
            owner: team.club_id,
            team: team.id,
            registration: p.registration,
            borrower: 0,
            observer: 0,
            invited: day,
            deadline: day + Duration::days(28),
            scheduled,
            work,
            position: job.position,
            duty: job.duty,
            wage,
            fee,
            reviewed: false,
            answered: false,
            replacement: false,
            first: None,
            reading: None,
            priority: 0,
            requested: false,
            established_at_stronger_club: false,
        })
    }

    pub(crate) fn by(mut self, deadline: NaiveDate) -> Option<Self> {
        self.deadline = self.deadline.min(deadline);
        (self.scheduled < self.deadline).then_some(self)
    }

    pub(crate) fn live(&self, date: NaiveDate) -> bool {
        (0..=28).contains(&(date - self.invited).num_days()) && date <= self.deadline
    }

    /// A change of squad can interrupt the first trip. The borrower may
    /// ask again, but an answer or even a provisional grade ends this route.
    pub(crate) fn interrupted_until(&self, day: NaiveDate) -> Option<NaiveDate> {
        (self.live(day)
            && day < self.deadline
            && !self.reviewed
            && !self.answered
            && !self.replacement
            && self.first.is_none()
            && self.reading.is_none())
        .then_some(self.deadline)
    }

    /// Keep the original question, registration, observer and permission.
    /// A drill on the last day is too late to read before the window closes.
    pub(crate) fn replace_miss(
        &mut self,
        fixtures: &ScoutFixtures,
        borrower: &Club,
        p: &Player,
        team: &Team,
        day: NaiveDate,
        close: NaiveDate,
    ) -> bool {
        if self.replacement || self.assessed() || self.first.is_some() {
            return false;
        }
        self.replacement = self.next_session(fixtures, borrower, p, team, day, close);
        self.replacement
    }

    /// Keep a second appointment only when confirming the initial reading
    /// would change the job. The first exercise cannot count twice.
    pub(crate) fn confirm(
        &mut self,
        fixtures: &ScoutFixtures,
        borrower: &Club,
        p: &Player,
        team: &Team,
        day: NaiveDate,
        close: NaiveDate,
    ) -> bool {
        if self.first.is_some()
            || !self.assessed()
            || !self.fits(borrower, None)
            || !self.next_session(fixtures, borrower, p, team, day, close)
        {
            return false;
        }
        self.first = self.reading.take();
        true
    }

    fn next_session(
        &mut self,
        fixtures: &ScoutFixtures,
        borrower: &Club,
        p: &Player,
        team: &Team,
        day: NaiveDate,
        close: NaiveDate,
    ) -> bool {
        let deadline = close.min(self.deadline);
        if !self.reviewed
            || self.answered
            || day <= self.scheduled
            || day >= deadline
            || borrower.id != self.borrower
            || !self.same_registration(p, team)
            || !borrower
                .teams
                .main()
                .is_some_and(|t| t.staffs.find_scouts().iter().any(|s| s.id == self.observer))
        {
            return false;
        }
        for days in 1..(deadline - day).num_days() {
            let date = day + Duration::days(days);
            if borrower.transfer_plan.visiting(self.observer, date)
                || !fixtures.free(&borrower.transfer_plan, self.observer, date)
            {
                continue;
            }
            if let Some((ordinal, drill)) = TeamTraining::invited_session(team, p, date, |drill| {
                Self::relevant(self.position, self.duty, drill)
            }) {
                self.scheduled = date;
                self.work = Work::Drill(ordinal, drill);
                self.reviewed = false;
                return true;
            }
        }
        false
    }

    /// Two affordable invitations compete for the same observer. Sustained
    /// membership can justify looking first. Only the visit supplies a grade.
    pub(crate) fn with_parent_context(
        mut self,
        top_flight: bool,
        days: u16,
        parent: f32,
        borrower: f32,
    ) -> Self {
        self.established_at_stronger_club = top_flight && days >= 180 && parent > borrower;
        self
    }

    fn rank(&self) -> VisitRank {
        VisitRank {
            priority: Reverse(self.priority),
            cost: u64::from(self.wage) + u64::from(self.fee),
            requested: Reverse(self.requested),
            established: Reverse(self.established_at_stronger_club),
            preference: LoanEnquiry::preference(self.borrower, self.player, self.invited),
        }
    }

    /// Two players can have the same first training date. If an observer
    /// still has room, try a different session before deferring the second
    /// case. Keep a match visit tied to the actual fixture.
    pub(crate) fn later_drill(
        mut self,
        fixtures: &ScoutFixtures,
        club: &Club,
        p: &Player,
        team: &Team,
    ) -> Option<Self> {
        let plan = &club.transfer_plan;
        if self.match_visit()
            || self.reviewed
            || !self.same_registration(p, team)
            || plan
                .loan_visits
                .iter()
                .any(|v| v.player == p.id && v.live(self.invited))
        {
            return None;
        }
        let scouts: Vec<_> = club
            .teams
            .main()?
            .staffs
            .find_scouts()
            .into_iter()
            .map(|s| s.id)
            .filter(|&id| {
                (plan.visiting(id, self.scheduled) || !fixtures.free(plan, id, self.scheduled))
                    && Self::spare_capacity(plan, id, self.invited)
            })
            .collect();
        if scouts.is_empty() {
            return None;
        }
        let last = (self.invited + Duration::days(14)).min(self.deadline.pred_opt()?);
        for days in 1..=(last - self.scheduled).num_days() {
            let date = self.scheduled + Duration::days(days);
            if scouts
                .iter()
                .any(|&id| !plan.visiting(id, date) && fixtures.free(plan, id, date))
                && let Some((ordinal, drill)) =
                    TeamTraining::invited_session(team, p, date, |drill| {
                        Self::relevant(self.position, self.duty, drill)
                    })
            {
                self.scheduled = date;
                self.work = Work::Drill(ordinal, drill);
                return Some(self);
            }
        }
        None
    }

    /// An unanswered question still reserves its scout. Keep the assessment on file
    /// for the whole permission period, but only charge completed work for a week.
    fn spare_capacity(plan: &ClubTransferPlan, id: u32, day: NaiveDate) -> bool {
        plan.loan_visits
            .iter()
            .filter(|v| {
                v.observer == id
                    && (!v.answered || (v.assessed() && day - v.scheduled < Duration::weeks(1)))
            })
            .take(4)
            .count()
            < 4
    }

    /// Once every scout is occupied by earlier days' visits the diary
    /// cannot change during today's calls. Only today's bookings can be
    /// displaced, so a later caller cannot take one of those older slots.
    pub(crate) fn can_book(club: &Club, day: NaiveDate) -> bool {
        let plan = &club.transfer_plan;
        plan.loan_visits.iter().any(|v| v.invited == day)
            || club.teams.main().is_some_and(|team| {
                team.staffs
                    .find_scouts()
                    .iter()
                    .any(|s| Self::spare_capacity(plan, s.id, day))
            })
    }

    pub(crate) fn book(
        mut self,
        fixtures: &ScoutFixtures,
        club: &mut Club,
        priority: u8,
    ) -> VisitBooking {
        self.borrower = club.id;
        self.priority = priority;
        let plan = &club.transfer_plan;
        self.requested = plan
            .recent_enquiries
            .iter()
            .any(|q| q.matches_visit(plan, &self));
        self.reserve(fixtures, club, true)
    }

    fn reserve(
        mut self,
        fixtures: &ScoutFixtures,
        club: &mut Club,
        can_displace: bool,
    ) -> VisitBooking {
        let Some(main) = club.teams.main() else {
            return VisitBooking::Deferred(self);
        };
        let plan = &mut club.transfer_plan;
        if plan
            .loan_visits
            .iter()
            .any(|v| v.player == self.player && v.live(self.invited))
        {
            return VisitBooking::Deferred(self);
        }
        let mut scouts = main.staffs.find_scouts();
        scouts.sort_by_key(|s| s.id);
        let mut replacement = None;
        for scout in &scouts {
            let id = scout.id;
            if !fixtures.free(plan, id, self.scheduled) {
                continue;
            }
            if let Some((i, other)) = plan.loan_visits.iter().enumerate().find(|(_, v)| {
                v.observer == id
                    && v.scheduled == self.scheduled
                    && !v.reviewed
                    && v.live(self.invited)
            }) {
                if can_displace
                    && other.invited == self.invited
                    && other.rank() > self.rank()
                    && replacement.is_none_or(|(_, rank)| other.rank() > rank)
                {
                    replacement = Some((i, other.rank()));
                }
                continue;
            }
            // The scout can attend a different session on another date.
            // Keep the existing workload limit for open and assessed cases.
            if Self::spare_capacity(plan, id, self.invited) {
                self.observer = id;
                plan.loan_visits.push(self);
                return VisitBooking::Booked;
            }
        }
        if let Some((i, _)) = replacement {
            self.observer = plan.loan_visits[i].observer;
            return VisitBooking::Displaced(replace(&mut plan.loan_visits[i], self));
        }
        VisitBooking::Deferred(self)
    }

    /// Only a free slot may be used for a rescheduled drill. Do not start
    /// another round of displacements.
    pub(crate) fn book_free(self, fixtures: &ScoutFixtures, club: &mut Club) -> bool {
        self.borrower == club.id
            && !self.reviewed
            && !self.match_visit()
            && matches!(self.reserve(fixtures, club, false), VisitBooking::Booked)
    }

    pub(crate) fn same_registration(&self, player: &Player, team: &Team) -> bool {
        player.id == self.player
            && player.registration == self.registration
            && team.club_id == self.owner
            && team.id == self.team
    }

    /// The club may read only the exercise the visitor actually came for.
    fn observed(&self, p: &Player, scout: &Staff) -> Option<RoleReading> {
        let Work::Drill(ordinal, drill) = &self.work else {
            return None;
        };
        if !Self::relevant(self.position, self.duty, drill) {
            return None;
        }
        let session = p.training_history.session_reports().rev().find(|row| {
            row.registration == self.registration
                && row.date == self.scheduled
                && row.place.club == Some(self.owner)
                && row.place.team == Some(self.team)
                && row.ordinal == *ordinal
                && row.position == self.position
                && row.session == *drill
        })?;
        RoleAssessment::witnessed(
            session.drill?.execution,
            p.id,
            self.position,
            self.duty,
            &CoachProfile::from_staff(scout),
        )
    }

    pub(crate) fn attend(
        &mut self,
        borrower: &Club,
        p: &Player,
        team: &Team,
        today: NaiveDate,
    ) -> bool {
        if self.reviewed
            || !self.live(today)
            || self.invited >= self.scheduled
            || today <= self.scheduled
            || borrower.id != self.borrower
            || !self.same_registration(p, team)
        {
            return false;
        }
        let Some(scout) = borrower.teams.main().and_then(|t| {
            t.staffs
                .find_scouts()
                .into_iter()
                .find(|s| s.id == self.observer)
        }) else {
            return false;
        };
        self.reviewed = true;
        self.reading = self.observed(p, scout).map(|mut grade| {
            // Promise only the standard seen on both dates. A worse second
            // session lowers the estimate and a miss confirms nothing.
            if let Some(first) = self.first {
                grade.level = grade.level.min(first.level);
            }
            grade
        });
        true
    }

    pub(crate) fn assessed(&self) -> bool {
        self.reading.is_some()
    }

    /// A booked confirmation holds the first grade separately until the
    /// scout sees the second exercise. A missed return supplies no report.
    pub(crate) fn keep_without_vacancy(&self) -> bool {
        self.assessed() || (self.first.is_some() && !self.reviewed)
    }

    pub(crate) fn confirmed(&self) -> bool {
        self.first.is_some() && self.assessed()
    }

    pub(crate) fn initial_level(&self) -> Option<u8> {
        self.first
            .is_none()
            .then_some(self.reading?)
            .map(|r| r.level.round() as u8)
    }

    pub(crate) fn match_visit(&self) -> bool {
        self.work == Work::Match
    }

    pub(crate) fn fits(&self, club: &Club, request: Option<&TransferRequest>) -> bool {
        request.is_some()
            || club.teams.main().is_some_and(|t| {
                TacticalDuty::for_shirt(self.position, Some(&t.tactics())) == self.duty
            })
    }

    pub(crate) fn reading(
        &self,
        club: u32,
        player: u32,
        registration: u32,
        position: PlayerPositionType,
        request: Option<&TransferRequest>,
        day: NaiveDate,
    ) -> Option<RoleReading> {
        (self.borrower == club
            && self.player == player
            && self.registration == registration
            && self.position == position
            && self.live(day)
            && day > self.scheduled
            && request.is_none_or(|r| r.duty == self.duty && r.position == self.position))
        .then_some(self.reading)
        .flatten()
    }
}

impl ClubTransferPlan {
    pub(crate) fn visiting(&self, staff: u32, date: NaiveDate) -> bool {
        self.loan_visits
            .iter()
            .any(|v| v.observer == staff && v.scheduled == date && !v.reviewed)
    }
}
