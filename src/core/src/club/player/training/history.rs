use super::observation::TrainingPlace;
use crate::{PlayerPositionType, PlayerSkills, TrainingType};
use chrono::{NaiveDate, NaiveDateTime};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug)]
pub struct DrillReport {
    pub effort: f32,
    pub focus: f32,
    pub execution: f32,
}

#[derive(Debug, Clone)]
pub struct SessionReport {
    pub drill: Option<DrillReport>,
    pub registration: u32,
    pub date: NaiveDate,
    pub place: TrainingPlace,
    pub session: TrainingType,
    pub ordinal: usize,
    pub coach: u32,
    pub position: PlayerPositionType,
    pub grade: f32,
}

impl SessionReport {
    fn same_session(&self, other: &Self) -> bool {
        self.registration == other.registration
            && self.date == other.date
            && self.place == other.place
            && self.ordinal == other.ordinal
    }
}

#[derive(Debug, Clone)]
pub struct PlayerTrainingHistory {
    records: Vec<TrainingRecord>,
    reports: VecDeque<SessionReport>,
    private: Vec<(NaiveDate, usize)>,
}

impl Default for PlayerTrainingHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerTrainingHistory {
    #[cfg(test)]
    pub(crate) fn record_session(&mut self, report: &SessionReport) {
        self.file_session(report);
    }

    pub fn new() -> Self {
        PlayerTrainingHistory {
            records: Vec::new(),
            reports: VecDeque::new(),
            private: Vec::new(),
        }
    }

    pub fn add_record(&mut self, record: TrainingRecord) {
        self.records.push(record);
    }

    /// Sequential individual training can deliver the same drill twice in one day.
    /// Team schedules supply their own session ordinal when assembling the results.
    pub(super) fn next_individual_ordinal(&self, date: NaiveDate) -> usize {
        self.reports
            .iter()
            .rev()
            .skip_while(|report| report.date > date)
            .take_while(|report| report.date == date)
            .filter(|report| report.place == TrainingPlace::default())
            .map(|report| report.ordinal)
            .max()
            .map_or(0, |ordinal| ordinal + 1)
    }

    /// Keep a rolling file of individual deliveries in chronological order.
    /// Returning true means other session effects have already been applied.
    pub(super) fn file_session(&mut self, report: &SessionReport) -> bool {
        if self
            .reports
            .back()
            .is_some_and(|last| last.date >= report.date)
        {
            if let Some(previous) = self
                .reports
                .iter_mut()
                .rev()
                .find(|r| r.same_session(report))
            {
                previous.clone_from(report);
                return true;
            }
            let at = self.reports.partition_point(|r| r.date <= report.date);
            self.reports.insert(at, report.clone());
        } else {
            self.reports.push_back(report.clone());
        }
        if self.reports.len() > 32 {
            self.reports.pop_front();
        }
        false
    }

    pub(super) fn record_private(&mut self, r: &SessionReport) {
        self.private
            .retain(|(day, _)| (r.date - *day).num_days() < 7);
        self.private.push((r.date, r.ordinal));
    }

    pub(crate) fn shared_work(
        &self,
        other: &Self,
        team: u32,
        since: NaiveDate,
        day: NaiveDate,
    ) -> Option<NaiveDate> {
        self.session_reports()
            .rev()
            .take_while(|r| r.date >= since)
            .filter(|r| {
                r.place.team == Some(team)
                    && r.date <= day
                    && r.drill.is_some()
                    && !self.private.contains(&(r.date, r.ordinal))
            })
            .find_map(|r| {
                other
                    .session_reports()
                    .rev()
                    .take_while(|s| s.date >= r.date)
                    .any(|s| {
                        s.date == r.date
                            && s.place == r.place
                            && s.ordinal == r.ordinal
                            && s.coach == r.coach
                            && s.session == r.session
                            && s.drill.is_some()
                            && !other.private.contains(&(s.date, s.ordinal))
                    })
                    .then_some(r.date)
            })
    }

    pub fn session_reports(&self) -> impl DoubleEndedIterator<Item = &SessionReport> {
        self.reports.iter()
    }

    pub fn get_latest_record(&self) -> Option<&TrainingRecord> {
        self.records.last()
    }

    pub fn weeks_since_last_training(&self, now: NaiveDate) -> u32 {
        let mut weeks_since_last_training: u32 = 0;

        if let Some(last_training_record) = self.records.last() {
            let duration = now.signed_duration_since(last_training_record.date.date());
            weeks_since_last_training = duration.num_weeks() as u32;
        }

        weeks_since_last_training
    }

    pub fn records(&self) -> &[TrainingRecord] {
        &self.records
    }
}

#[derive(Debug, Clone)]
pub struct TrainingRecord {
    date: NaiveDateTime,
    pub skills: PlayerSkills,
}
