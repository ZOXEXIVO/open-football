use crate::Player;
use crate::club::player::development::SkillKey;
use crate::club::player::mind::ProfessionalMind;
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::mind::professional::PracticeExample;
use chrono::NaiveDate;

impl PracticeExample {
    pub(crate) fn remaining(self, day: NaiveDate) -> f32 {
        if day < self.observed {
            return 0.0;
        }
        let days = (day - self.observed).num_days() as f32;
        f32::from(self.salience) / 100.0 * 2.0_f32.powf(-days / 155.0)
    }

    fn reinforce(&mut self, fresh: Self) {
        if fresh.observed <= self.observed {
            return;
        }
        let retained = self.remaining(fresh.observed);
        let impact = fresh.remaining(fresh.observed);
        let gain = 0.3 * impact * (1.0 - retained);
        self.salience = ((retained + gain).max(impact) * 100.0).round() as u8;
        self.contacts = self.contacts.saturating_add(1);
        self.standard = fresh.standard;
        self.observed = fresh.observed;
        self.team = fresh.team;
        if fresh
            .helped
            .is_some_and(|date| self.helped.is_none_or(|old| date > old))
        {
            self.helped = fresh.helped;
            self.help = self.help.saturating_add(1).min(5);
        }
    }
}

impl ProfessionalMind {
    pub(crate) fn remember_practice(&mut self, example: PracticeExample) {
        if !CareerComparison::enabled() {
            return;
        }
        for prior in self.examples.iter_mut().flatten() {
            if prior.teammate == example.teammate
                && prior.skill == example.skill
                && prior.club == example.club
            {
                prior.reinforce(example);
                return;
            }
        }
        let value =
            |entry: &Option<PracticeExample>| entry.map_or(-1.0, |e| e.remaining(example.observed));
        if let Some(slot) = self
            .examples
            .iter_mut()
            .min_by(|a, b| value(a).total_cmp(&value(b)))
            && example.remaining(example.observed) > value(slot)
        {
            *slot = Some(example);
        }
    }

    pub(crate) fn seek_help(&self, teammate: u32, day: NaiveDate) -> f32 {
        self.examples
            .iter()
            .flatten()
            .filter(|e| e.teammate == teammate && e.help >= 2)
            .map(|e| e.remaining(day) * (f32::from(e.help) / 3.0).min(1.0))
            .fold(0.0, f32::max)
    }

    pub(crate) fn peer_progress(&self, club: u32, day: NaiveDate) -> bool {
        self.examples.iter().flatten().any(|e| {
            e.club == club
                && e.breakthrough
                    .is_some_and(|date| (0..=35).contains(&(day - date).num_days()))
        })
    }
}

impl Player {
    pub(crate) fn example_for(&self, day: NaiveDate) -> Option<PracticeExample> {
        let priority = |e: &PracticeExample| {
            let gap = f32::from(e.standard) - self.skill_level(e.skill);
            e.remaining(day) * (gap / 5.0).clamp(0.0, 1.0)
        };
        self.mind
            .professional
            .examples
            .iter()
            .flatten()
            .copied()
            .filter(|e| priority(e) > 0.24)
            .max_by(|a, b| priority(a).total_cmp(&priority(b)))
    }

    pub(crate) fn same_route(&self, club: u32, day: NaiveDate) -> bool {
        self.mind.professional.peer_progress(club, day) && !self.happiness.is_established_starter
    }

    pub(crate) fn practice_target(&self, day: NaiveDate) -> Option<SkillKey> {
        let aim = self.mind.career.objective?;
        if day < aim.chosen || day > aim.review {
            return None;
        }
        match aim.measure {
            Measure::Work(skill) => Some(skill),
            _ => None,
        }
    }
}

use super::SessionReport;
use crate::club::player::development::SessionWork;
use crate::club::player::mind::objective::Measure;

impl Player {
    pub(crate) fn attended_work(&mut self, report: &SessionReport, work: &SessionWork) {
        self.record_plan_drill(report, work);
        if report.coach != 0 && work.total_reps() > 0.0 {
            self.practise_position(report.date, &report.session, report.grade);
        }
        self.record_loan_drill(report, work);
        if let Some(aim) = &mut self.mind.career.objective
            && let Measure::Work(skill) = aim.measure
            && report.place.club == Some(aim.club)
            && work.reps(skill) > 0.0
            && (aim.chosen..=aim.review).contains(&report.date)
        {
            aim.progress = aim.progress.saturating_add(1);
        }
    }
}
