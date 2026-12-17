//! Which first-team work can still be offered in this registration period.
//! The index screens for a possible job. The borrower then runs its own
//! department review with the candidate and the actual outstanding offers.
use crate::club::player::mind::objective::loans::LoanDuty;
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::club::staff::goalkeeping::KeeperCoachAuthority;
use crate::league::DomesticCup;
use crate::transfers::deal::offer::ArrivalTerm;
use crate::{Country, PlayerFieldPositionGroup as Group, PlayerPositionType, Team};
use chrono::{Duration, NaiveDate};

#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Vacancies {
    pub held: [f32; Group::COUNT],
    pub starter: bool,
    pub deputy: bool,
    pub cup: u16,
    pub relief: [Option<NaiveDate>; Group::COUNT],
}

impl Vacancies {
    pub fn reserve(&mut self, role: &BorrowerPlayingTime) {
        self.held[role.position.position_group().index()] += role.share;
        if role.position.is_goalkeeper() {
            if role.share >= 0.5 {
                self.starter = true;
            } else {
                self.deputy = true;
            }
        }
    }

    pub fn read(country: &Country, team: &Team, term: ArrivalTerm, today: NaiveDate) -> Self {
        let mut jobs = Self::default();
        for p in team.players.iter() {
            if let Some(loan) = &p.contract_loan
                && loan.expiration > term.start
                && let Some(role) = &loan.loan_playing_time
            {
                jobs.reserve(role);
            }
            if !p.player_attributes.is_injured {
                continue;
            }
            let back =
                today + Duration::days(i64::from(p.player_attributes.days_until_available()));
            let shirt = team.staffs.head_coach().squad_plan.entry(p.id);
            let first = team
                .staffs
                .keeper_plan()
                .is_some_and(|k| k.number_one() == Some(p.id));
            if back > term.start && (first || shirt.is_some_and(|s| s.share >= 0.5)) {
                let i = p.position().position_group().index();
                jobs.relief[i] = jobs.relief[i].max(Some(back));
            }
        }
        let plan = team.staffs.keeper_plan();
        let authority = KeeperCoachAuthority::read(
            team.staffs.goalkeeper_coach(),
            team.staffs.head_coach(),
            plan.map_or(0., |p| p.credibility()),
        );
        let reach = plan
            .and_then(|p| p.deputy_competition())
            .map_or(authority.cup_reach, |c| c.reach);
        if plan.and_then(|p| p.credible_deputy()).is_none() {
            jobs.cup = Self::ties(country, team.id, term, reach, |_| true);
        }
        jobs
    }

    /// Only actual drawn, unplayed ties for this team can be promised.
    pub fn ties(
        country: &Country,
        team: u32,
        term: ArrivalTerm,
        reach: f32,
        available: impl Fn(NaiveDate) -> bool,
    ) -> u16 {
        let Some(cup) = &country.domestic_cup else {
            return 0;
        };
        let rounds = DomesticCup::bracket_rounds(&country.clubs);
        let mut dates = Vec::new();
        for tour in &cup.league.schedule.tours {
            let progress = if rounds <= 1 {
                1.0
            } else {
                (tour.num.saturating_sub(1) as f32) / f32::from(rounds - 1)
            };
            if progress > reach + f32::EPSILON {
                continue;
            }
            for item in &tour.items {
                let day = item.date.date();
                if item.result.is_none()
                    && (item.home_team_id == team || item.away_team_id == team)
                    && item.home_team_id != 0
                    && item.away_team_id != 0
                    && day > term.start
                    && term.end.is_none_or(|end| day < end)
                    && available(day)
                    && !dates.contains(&day)
                {
                    dates.push(day);
                }
            }
        }
        dates.len() as u16
    }

    pub fn open(&self, job: LoanDuty, position: PlayerPositionType) -> bool {
        let i = position.position_group().index();
        let free = position.position_group().typical_starters() as f32 - self.held[i];
        match job {
            LoanDuty::Deputy => {
                position.is_goalkeeper() && !self.deputy && self.cup > 0 && free > 0.
            }
            LoanDuty::InjuryCover => self.relief[i].is_some() && free > 0.,
            LoanDuty::Rotation => !position.is_goalkeeper() && free >= 0.25,
            LoanDuty::Starter => (!position.is_goalkeeper() || !self.starter) && free >= 0.5,
        }
    }
}
