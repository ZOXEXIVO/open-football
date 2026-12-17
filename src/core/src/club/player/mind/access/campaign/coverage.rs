use super::CampaignUse;
use crate::club::player::mind::access::CareerHistory;
use crate::{Player, PlayerPositionType};
use chrono::NaiveDate;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Coverage {
    Complete,
    Partial,
    Unknown,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CampaignDates {
    pub year: i32,
    pub first: NaiveDate,
    pub last: NaiveDate,
    pub fixtures: u16,
    pub missing: bool,
    pub closed: bool,
}

impl CampaignDates {
    pub fn first(year: i32, day: NaiveDate) -> Self {
        Self {
            year,
            first: day,
            last: day,
            fixtures: 1,
            missing: false,
            closed: false,
        }
    }

    pub fn played(&mut self, day: NaiveDate, recorded: bool) {
        if day > self.last {
            self.last = day;
            self.fixtures += 1;
            self.closed = false;
        }
        self.missing |= !recorded;
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Exposure {
    year: i32,
    last: Option<NaiveDate>,
    fixtures: u16,
    available: u16,
    missing: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct CampaignRecord {
    pub year: i32,
    pub first: NaiveDate,
    pub last: NaiveDate,
    pub fixtures: u16,
    pub available: u16,
    pub coverage: Coverage,
    pub usage: CampaignUse,
    pub reviewed: Option<NaiveDate>,
    pub decision: Option<Decision>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    pub action: NextAction,
    pub due: NaiveDate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextAction {
    CheckRecord,
    Recover,
    ReviewContract,
    ReviewSpell,
    ReviewChoice,
    Cover(PlayerPositionType, Option<u32>),
    SeniorReserve,
    Trial(PlayerPositionType),
    SeekLoan,
    InTalks,
    Played,
}

impl CampaignRecord {
    pub fn needs_games(self) -> bool {
        matches!(self.coverage, Coverage::Complete | Coverage::Unavailable) && self.usage.unused()
    }
}

impl Exposure {
    fn coverage(
        self,
        dates: CampaignDates,
        since: Option<NaiveDate>,
        use_: CampaignUse,
    ) -> Coverage {
        if since.is_some_and(|d| d > dates.first) {
            return Coverage::Partial;
        }
        if since.is_none()
            || dates.missing
            || use_.uncertain
            || self.missing
            || self.fixtures != dates.fixtures
            || self.last != Some(dates.last)
        {
            return Coverage::Unknown;
        }
        if self.available == 0 {
            Coverage::Unavailable
        } else {
            Coverage::Complete
        }
    }
}

impl Player {
    pub(crate) fn account_for_season(
        &mut self,
        owner: u32,
        day: NaiveDate,
        dates: CampaignDates,
        available: bool,
        missing: bool,
    ) {
        let h = &mut self.mind.career.history;
        if h.owner != owner {
            let since = self
                .contract
                .as_ref()
                .and_then(|c| c.started)
                .filter(|d| *d <= day);
            *h = CareerHistory {
                owner,
                since: since.or((day == dates.first).then_some(day)),
                ..Default::default()
            };
        }
        let exposure = &mut h.exposure;
        if dates.year != exposure.year {
            *exposure = Exposure {
                year: dates.year,
                ..Default::default()
            };
        }
        exposure.missing |= missing;
        if day == dates.last && exposure.last != Some(day) {
            exposure.last = Some(day);
            exposure.fixtures += 1;
            exposure.available += u16::from(available);
        }
        if !dates.closed
            || h.campaign
                .is_some_and(|c| c.year == dates.year && c.last >= dates.last)
        {
            return;
        }
        let observed = *exposure;
        let since = h.since;
        let usage = CampaignUse::read(self, owner, dates.first, dates.last);
        let coverage = observed.coverage(dates, since, usage);
        self.mind.career.history.campaign = Some(CampaignRecord {
            year: dates.year,
            first: dates.first,
            last: dates.last,
            fixtures: dates.fixtures,
            available: observed.available,
            coverage,
            usage,
            reviewed: None,
            decision: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::league::{DayMonthPeriod, SeasonCalendar};
    use crate::transfers::tests::kit::{TestDate, TestPlayer};
    use chrono::Duration;

    #[test]
    fn actual_fixtures_bracket_ownership_and_availability_across_local_calendars() {
        for (start, end) in [(8, 5), (3, 11)] {
            let calendar = SeasonCalendar::new(
                &DayMonthPeriod::new(1, start, 31, 12),
                &DayMonthPeriod::new(1, 1, 25, end),
            );
            let (first, last) = calendar.playing_window(2026);
            assert_eq!(calendar.season_of(last).opening_year, 2026);
            let mut dates = CampaignDates::first(2026, first);
            let mut idle = TestPlayer::new(1)
                .contract_until(5000, TestDate::on(2030, 1, 1))
                .build();
            idle.account_for_season(3, first, dates, false, false);
            idle.begin_registration();
            let mut injured = idle.clone();
            let mut changed = idle.clone();
            let mut late = idle.clone();
            late.mind.career.history.since = Some(first + Duration::days(120));
            let mut unknown = idle.clone();
            unknown.mind.career.history.exposure = Exposure::default();
            dates.played(last, true);
            dates.closed = true;
            for (p, owner, fit, result) in [
                (&mut idle, 3, true, Coverage::Complete),
                (&mut injured, 3, false, Coverage::Unavailable),
                (&mut changed, 4, true, Coverage::Partial),
                (&mut late, 3, true, Coverage::Partial),
                (&mut unknown, 3, true, Coverage::Unknown),
            ] {
                if owner == 4 {
                    p.contract.as_mut().unwrap().started = Some(last);
                }
                p.account_for_season(owner, last, dates, fit, false);
                p.statistics = Default::default();
                p.account_for_season(owner, last, dates, fit, false);
                let record = p.mind.career.history.campaign.unwrap();
                assert_eq!(record.coverage, result);
                assert_eq!(record.fixtures, 2);
                assert_eq!(
                    record.needs_games(),
                    matches!(result, Coverage::Complete | Coverage::Unavailable)
                );
            }
        }
    }
}
