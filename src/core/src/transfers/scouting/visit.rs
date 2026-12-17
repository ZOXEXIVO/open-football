//! One borrowed scout or manager, one specific question about a loan.
use crate::club::staff::perception::{CoachProfile, RoleAssessment, RoleReading};
use crate::club::team::training::TeamTraining;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::loan::PlacementRequest;
use crate::transfers::pipeline::{ClubTransferPlan, TransferRequest};
use crate::{Club, Player, PlayerPositionType, Staff, Team, TrainingType};
use chrono::{Duration, NaiveDate};
use std::cmp::Reverse;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Work {
    Match,
    Drill(usize, TrainingType),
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
    pub scheduled: NaiveDate,
    pub reviewed: bool,
    pub answered: bool,
    replacement: bool,
    pub fee: u32,
    pub wage: u32,
    work: Work,
    reading: Option<RoleReading>,
    priority: u8,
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
        let (scheduled, work) = if let Some(game) = next {
            (game, Work::Match)
        } else {
            (1..=14).find_map(|days| {
                let date = day + Duration::days(days);
                let (ordinal, drill) = TeamTraining::invited_session(team, p, date, |drill| {
                    Self::relevant(job.position, job.duty, drill)
                })?;
                Some((date, Work::Drill(ordinal, drill)))
            })?
        };
        Some(Self {
            player: p.id,
            owner: team.club_id,
            team: team.id,
            registration: p.registration,
            borrower: 0,
            observer: 0,
            invited: day,
            scheduled,
            work,
            position: job.position,
            duty: job.duty,
            wage,
            fee,
            reviewed: false,
            answered: false,
            replacement: false,
            reading: None,
            priority: 0,
            established_at_stronger_club: false,
        })
    }

    pub(crate) fn live(&self, date: NaiveDate) -> bool {
        (0..=28).contains(&(date - self.invited).num_days())
    }

    /// Keep the original question, registration, observer and permission.
    /// A drill on the last day is too late to read before the window closes.
    pub(crate) fn replace_miss(
        &mut self,
        borrower: &Club,
        p: &Player,
        team: &Team,
        day: NaiveDate,
        close: NaiveDate,
    ) -> bool {
        let deadline = close.min(self.invited + Duration::days(28));
        if self.replacement
            || !self.reviewed
            || self.assessed()
            || self.answered
            || day <= self.scheduled
            || day >= deadline
            || borrower.id != self.borrower
            || !self.same_registration(p, team)
            || !borrower
                .teams
                .main()
                .is_some_and(|t| t.staffs.find_scouts().iter().any(|s| s.id == self.observer))
            || borrower
                .transfer_plan
                .scout_match_assignments
                .iter()
                .any(|a| a.scout_staff_id == self.observer)
            || borrower
                .transfer_plan
                .loan_visits
                .iter()
                .any(|v| v.observer == self.observer && !v.reviewed && v.live(day))
        {
            return false;
        }
        for days in 1..(deadline - day).num_days() {
            let date = day + Duration::days(days);
            if let Some((ordinal, drill)) = TeamTraining::invited_session(team, p, date, |drill| {
                Self::relevant(self.position, self.duty, drill)
            }) {
                self.scheduled = date;
                self.work = Work::Drill(ordinal, drill);
                self.reviewed = false;
                self.replacement = true;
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

    fn rank(&self) -> (Reverse<u8>, u64, Reverse<bool>, u32, u32) {
        (
            Reverse(self.priority),
            u64::from(self.wage) + u64::from(self.fee),
            Reverse(self.established_at_stronger_club),
            self.player,
            self.owner,
        )
    }

    pub(crate) fn book(mut self, club: &mut Club, priority: u8) -> bool {
        let Some(main) = club.teams.main() else {
            return false;
        };
        let plan = &mut club.transfer_plan;
        if plan
            .loan_visits
            .iter()
            .any(|v| v.player == self.player && v.live(self.invited))
        {
            return false;
        }
        self.borrower = club.id;
        self.priority = priority;
        let mut scouts = main.staffs.find_scouts();
        scouts.sort_by_key(|s| s.id);
        let mut replacement = None;
        for scout in &scouts {
            let id = scout.id;
            if plan
                .scout_match_assignments
                .iter()
                .any(|a| a.scout_staff_id == id)
            {
                continue;
            }
            if let Some((i, other)) = plan
                .loan_visits
                .iter()
                .enumerate()
                .find(|(_, v)| v.observer == id && !v.reviewed && v.live(self.invited))
            {
                if other.invited == self.invited
                    && other.rank() > self.rank()
                    && replacement.is_none_or(|(_, rank)| other.rank() > rank)
                {
                    replacement = Some((i, other.rank()));
                }
                continue;
            }
            if plan
                .loan_visits
                .iter()
                .filter(|v| !v.answered || v.assessed())
                .count()
                < 4 * scouts.len()
            {
                self.observer = id;
                plan.loan_visits.push(self);
                return true;
            }
        }
        if let Some((i, _)) = replacement {
            self.observer = plan.loan_visits[i].observer;
            plan.loan_visits[i] = self;
            return true;
        }
        false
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
        self.reading = self.observed(p, scout);
        true
    }

    pub(crate) fn assessed(&self) -> bool {
        self.reading.is_some()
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
