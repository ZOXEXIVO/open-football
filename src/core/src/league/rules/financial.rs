use super::{FFPCase, FFPSanction, LeagueRegulations};
use crate::league::{League, LeagueTable};
use crate::{Club, Country};
use chrono::{Datelike, Duration, Months, NaiveDate};
use std::mem::take;

#[derive(Clone, Debug)]
pub struct FinancialDecision {
    pub club: u32,
    pub team: u32,
    pub opened: NaiveDate,
    pub heard: NaiveDate,
    pub effective: NaiveDate,
    pub sanction: FFPSanction,
    pub applied_on: Option<NaiveDate>,
    pub points: u8,
    pub appeal: Option<(NaiveDate, bool)>,
}

impl Country {
    pub(crate) fn review_financial_cases(&mut self, today: NaiveDate) {
        for club in &mut self.clubs {
            if club
                .finance
                .registration_embargo
                .is_some_and(|(_, end)| today >= end)
            {
                club.finance.registration_embargo = None;
            }
        }
        let enabled = self.regulations.ffp_enabled;
        for league in &mut self.leagues.leagues {
            league.financial_review(&mut self.clubs, today, enabled);
        }
    }
}

impl League {
    pub(crate) fn financial_review(
        &mut self,
        clubs: &mut [Club],
        today: NaiveDate,
        country_enabled: bool,
    ) {
        if self.friendly || self.is_cup || !self.regulations.ffp_enrolled.unwrap_or(country_enabled)
        {
            return;
        }
        if today.day() == 1
            && self.final_table.is_none()
            && !self.awards_paid
            && self.seeding_table.is_none()
        {
            for club in clubs.iter() {
                if club.teams.main().is_some_and(|team| {
                    team.league_id == Some(self.id)
                        && self.table.rows.iter().any(|r| r.team_id == team.id)
                }) {
                    self.regulations.maybe_open_ffp_case(club, today);
                }
            }
        }
        let resolved = self.regulations.hear_cases(today, &mut self.table, clubs);
        if resolved
            .iter()
            .any(|c| matches!(c.sanction, FFPSanction::PointDeduction(_)))
        {
            self.schedule_decider(today);
            self.check_milestones_and_events(clubs, today);
        }
    }

    /// The competition keeps both the original decision and its appeal.
    /// No closed edition is rewritten by a later appeal.
    pub fn decide_financial_appeal(
        &mut self,
        club: &mut Club,
        date: NaiveDate,
        overturned: bool,
    ) -> bool {
        if self.final_table.is_some() || self.awards_paid {
            return false;
        }
        self.regulations
            .appeal(club, &mut self.table, date, overturned)
    }
}

impl LeagueRegulations {
    pub fn deficit_on(&self, club: &Club, today: NaiveDate) -> i64 {
        let start = today
            .checked_sub_months(Months::new(self.ffp_thresholds.window_months))
            .unwrap_or(NaiveDate::MIN);
        let accounts = &club.finance;
        // The snapshot at month-open represents the previous month.
        let prior: i64 = accounts
            .history
            .iter()
            .filter(|(date, _)| *date > start && *date <= today)
            .map(|(_, b)| b.outcome - b.income)
            .sum();
        prior + accounts.balance.outcome - accounts.balance.income
    }

    pub(crate) fn hear_cases(
        &mut self,
        date: NaiveDate,
        table: &mut LeagueTable,
        clubs: &mut [Club],
    ) -> Vec<FFPCase> {
        let mut applied = Vec::new();
        for mut case in take(&mut self.ffp_cases) {
            if case.applied {
                continue;
            }
            if date < case.hearing_date {
                self.ffp_cases.push(case);
                continue;
            }
            let decision = if let Some(d) = self
                .financial_decisions
                .iter_mut()
                .find(|d| d.club == case.club_id && d.opened == case.opened_date)
            {
                d
            } else {
                self.financial_decisions.push(FinancialDecision {
                    club: case.club_id,
                    team: case.team_id,
                    opened: case.opened_date,
                    heard: case.hearing_date,
                    effective: case.hearing_date
                        + Duration::days(self.ffp_thresholds.stay_days.max(0)),
                    sanction: case.sanction.clone(),
                    applied_on: None,
                    points: 0,
                    appeal: None,
                });
                self.financial_decisions.last_mut().unwrap()
            };
            if decision.appeal.is_some_and(|(_, won)| won) || decision.applied_on.is_some() {
                continue;
            }
            if date < decision.effective {
                self.ffp_cases.push(case);
                continue;
            }
            match case.sanction {
                FFPSanction::Warning => {}
                FFPSanction::PointDeduction(points) => {
                    if !table.rows.iter().any(|r| r.team_id == case.team_id) {
                        self.ffp_cases.push(case);
                        continue;
                    }
                    decision.points = table.apply_points_deduction(case.team_id, points);
                }
                FFPSanction::Fine(_) | FFPSanction::TransferBan => {
                    let Some(club) = clubs.iter_mut().find(|club| club.id == case.club_id) else {
                        self.ffp_cases.push(case);
                        continue;
                    };
                    if let FFPSanction::Fine(fine) = case.sanction {
                        club.finance.balance.push_outcome(i64::from(fine));
                    } else {
                        let until = decision.effective
                            + Duration::days(self.ffp_thresholds.embargo_days.max(1));
                        if date < until {
                            club.finance.registration_embargo = Some((decision.effective, until));
                        }
                    }
                }
            }
            decision.applied_on = Some(date);
            case.applied = true;
            self.ffp_history.push(case.clone());
            applied.push(case);
        }
        applied
    }

    pub(super) fn appeal(
        &mut self,
        club: &mut Club,
        table: &mut LeagueTable,
        date: NaiveDate,
        overturned: bool,
    ) -> bool {
        let Some(d) = self
            .financial_decisions
            .iter_mut()
            .rev()
            .find(|d| d.club == club.id)
        else {
            return false;
        };
        if d.appeal.is_some()
            || date < d.heard
            || (date - d.heard).num_days() > self.ffp_thresholds.appeal_days
        {
            return false;
        }
        if overturned && d.applied_on.is_some() {
            match d.sanction {
                FFPSanction::Warning => {}
                FFPSanction::Fine(amount) => club.finance.balance.push_outcome(-i64::from(amount)),
                FFPSanction::TransferBan => club.finance.registration_embargo = None,
                FFPSanction::PointDeduction(_) => {
                    let Some(row) = table.rows.iter_mut().find(|r| r.team_id == d.team) else {
                        return false;
                    };
                    row.points_deduction = row.points_deduction.saturating_sub(d.points);
                    table.resort();
                }
            }
        }
        if overturned
            && let Some(index) = self
                .ffp_cases
                .iter()
                .position(|c| c.opened_date == d.opened && c.club_id == d.club)
        {
            self.ffp_history.push(self.ffp_cases.remove(index));
        }
        d.appeal = Some((date, overturned));
        true
    }
}
