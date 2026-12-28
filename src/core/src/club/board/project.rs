use super::{
    BoardContext, ClubBoard, LongTermGoal, SeasonTargets, SupporterEvent, VisionYouthFocus,
};
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Milestone {
    StayUp,
    AcademyMinutes(u8),
    Finish(u8),
    ReachPlayoff(u8),
    ContinentalPlace(u8),
    WinTitle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tenure {
    pub manager: Option<u32>,
    pub started: NaiveDate,
    pub reviewed_on: NaiveDate,
}

#[derive(Clone, Debug)]
pub struct ProjectReview {
    pub target: Milestone,
    pub due: NaiveDate,
    pub reviewed_on: NaiveDate,
    pub responsible: Tenure,
    pub position: u8,
    pub youth_percent: u8,
    pub completed: bool,
}

#[derive(Default, Debug, Clone)]
pub struct SportingProject {
    pub plan: Vec<Milestone>,
    pub reviews: Vec<ProjectReview>,
    pub tenures: Vec<Tenure>,
    pub due: Option<NaiveDate>,
    pub current: usize,
    pub youth_percent: u8,
    pub credibility: f32,
}

impl SportingProject {
    pub fn observe(
        &mut self,
        ctx: &BoardContext,
        targets: &SeasonTargets,
        youth: VisionYouthFocus,
        goal: Option<LongTermGoal>,
    ) {
        let Some(deadline) = ctx.races.deadline else {
            return;
        };
        if let Some(current) = self
            .tenures
            .last_mut()
            .filter(|t| t.manager == ctx.manager_id)
        {
            current.reviewed_on = ctx.date;
        } else {
            self.tenures.push(Tenure {
                manager: ctx.manager_id,
                started: ctx.date,
                reviewed_on: ctx.date,
            });
        }
        if self.reviews.last().is_some_and(|r| r.due >= deadline) {
            return;
        }
        self.youth_percent = (ctx.u21_minutes_share * 100.0).round() as u8;
        if self.due.is_some() {
            return;
        }
        self.due = Some(deadline);
        let promoted = ctx.newly_promoted && ctx.races.safety.is_some();
        let survival =
            promoted || (goal == Some(LongTermGoal::Survive) && ctx.races.safety.is_some());
        // Keep completed steps when moving divisions. Replace an obsolete
        // promotion or survival target with a real route at this level.
        let pending = self.plan.get(self.current);
        let obsolete = match pending {
            None => true,
            Some(Milestone::StayUp) => !survival,
            Some(Milestone::ReachPlayoff(cut) | Milestone::ContinentalPlace(cut)) => ctx
                .races
                .qualification
                .is_none_or(|line| line.places != *cut),
            Some(Milestone::WinTitle) => ctx.races.title.is_none(),
            Some(Milestone::Finish(position)) => *position > ctx.league_size,
            Some(Milestone::AcademyMinutes(_)) => false,
        };
        if !obsolete && !promoted {
            return;
        }
        self.plan.truncate(self.current);
        if survival {
            self.plan.push(Milestone::StayUp);
        }
        if survival || youth == VisionYouthFocus::DevelopYouth {
            self.plan.push(Milestone::AcademyMinutes(15));
        }
        if targets.expected_position > 2 || ctx.races.title.is_none() {
            self.plan
                .push(Milestone::Finish(targets.expected_position.max(1)));
        }
        if let Some(line) = ctx.races.qualification {
            self.plan.push(if ctx.races.continental {
                Milestone::ContinentalPlace(line.places)
            } else {
                Milestone::ReachPlayoff(line.places)
            });
        }
        if ctx.races.title.is_some() {
            self.plan.push(Milestone::WinTitle);
        }
    }

    fn settle(
        &mut self,
        date: NaiveDate,
        position: u8,
        stayed_up: bool,
        champion: bool,
    ) -> Option<SupporterEvent> {
        let target = *self.plan.get(self.current)?;
        let responsible = *self.tenures.last()?;
        let due = self.due.take()?;
        let completed = match target {
            Milestone::StayUp => stayed_up,
            Milestone::AcademyMinutes(percent) => self.youth_percent >= percent,
            Milestone::Finish(rank)
            | Milestone::ReachPlayoff(rank)
            | Milestone::ContinentalPlace(rank) => position <= rank,
            Milestone::WinTitle => champion,
        };
        self.reviews.push(ProjectReview {
            target,
            due,
            reviewed_on: date,
            responsible,
            position,
            youth_percent: self.youth_percent,
            completed,
        });
        self.current += usize::from(completed);
        self.credibility =
            (self.credibility * 0.65 + if completed { 0.45 } else { -0.45 }).clamp(-1.0, 1.0);
        Some(if !completed {
            SupporterEvent::MissedObjective
        } else if target == Milestone::StayUp {
            SupporterEvent::Survival
        } else {
            SupporterEvent::ProjectProgress
        })
    }

    /// A new manager inherits the club's achievements, but answers only
    /// for the steps reviewed during this tenure.
    pub fn manager_score(&self) -> f32 {
        let Some(tenure) = self.tenures.last() else {
            return 0.0;
        };
        self.reviews
            .iter()
            .rev()
            .take_while(|r| {
                r.responsible.started == tenure.started && r.responsible.manager == tenure.manager
            })
            .take(3)
            .map(|r| if r.completed { 4.0 } else { -5.0 })
            .sum()
    }

    pub fn appeal(&self, standing: f32) -> f32 {
        (standing + self.credibility * 0.08).clamp(0.0, 1.0)
    }
}

impl ClubBoard {
    pub(crate) fn settle_project(
        &mut self,
        date: NaiveDate,
        position: u8,
        stayed_up: bool,
        champion: bool,
    ) {
        // A newly promoted side keeps that status for one campaign. A
        // promotion awarded by this settlement belongs to the coming one.
        if self.promoted_on.is_some_and(|promotion| promotion < date) {
            self.promoted_on = None;
        }
        if let Some(event) = self.project.settle(date, position, stayed_up, champion) {
            self.style.close_season();
            self.pressure.apply_event(event);
            let backing = self.project.manager_score().round() as i32;
            self.confidence.level = (self.confidence.level + backing).clamp(0, 100);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::board::RaceGap;

    fn start(board: &mut ClubBoard, year: i32, manager: u32, promoted: bool, youth: f32) {
        let mut ctx = BoardContext::new();
        ctx.league_size = 20;
        ctx.newly_promoted = promoted;
        ctx.u21_minutes_share = youth;
        ctx.manager_id = Some(manager);
        ctx.date = NaiveDate::from_ymd_opt(year, 1, 1).unwrap();
        ctx.races.deadline = NaiveDate::from_ymd_opt(year, 5, 31);
        ctx.races.safety = Some(RaceGap {
            places: 17,
            ..Default::default()
        });
        ctx.races.title = Some(RaceGap {
            places: 1,
            ..Default::default()
        });
        let targets = SeasonTargets {
            expected_position: if promoted { 16 } else { 1 },
            ..Default::default()
        };
        board
            .project
            .observe(&ctx, &targets, VisionYouthFocus::Balanced, None);
    }

    #[test]
    fn a_short_first_season_ends_the_promoted_mandate() {
        let mut board = ClubBoard::new();
        let promotion = NaiveDate::from_ymd_opt(2026, 6, 7).unwrap();
        board.promoted_on = Some(promotion);
        board.settle_project(promotion, 1, true, true);
        assert_eq!(board.promoted_on, Some(promotion));
        board.settle_project(
            NaiveDate::from_ymd_opt(2027, 5, 24).unwrap(),
            13,
            true,
            false,
        );
        assert_eq!(board.promoted_on, None);
    }

    #[test]
    fn surviving_and_developing_youth_survive_a_change_of_manager() {
        let mut club = ClubBoard::new();
        let mut champions = ClubBoard::new();
        for board in [&mut club, &mut champions] {
            board.pressure.supporter_pressure = 30;
        }
        for year in 2026..=2027 {
            let date = NaiveDate::from_ymd_opt(year, 6, 1).unwrap();
            start(&mut club, year, year as u32, year == 2026, 0.2);
            start(&mut champions, year, 1, false, 0.2);
            for board in [&mut club, &mut champions] {
                board.settle_project(date, 16, true, false);
                board.settle_project(date, 16, true, false);
            }
        }
        let history = &club.project.reviews;
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].target, Milestone::StayUp);
        assert_eq!(history[1].target, Milestone::AcademyMinutes(15));
        assert_ne!(
            history[0].responsible.manager,
            history[1].responsible.manager
        );
        assert!(club.project.manager_score() > 0.0 && champions.project.manager_score() < 0.0);
        assert!(club.project.appeal(0.5) > champions.project.appeal(0.5));
        assert!(club.pressure.supporter_pressure < champions.pressure.supporter_pressure);
        assert!(club.confidence.level > champions.confidence.level);
        start(&mut champions, 2028, 2, false, 0.1);
        assert_eq!(champions.project.manager_score(), 0.0);
        assert!(champions.project.credibility < 0.0);
    }
}
