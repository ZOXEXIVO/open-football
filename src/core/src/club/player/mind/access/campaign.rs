//! An owner's competitive season. A guest is credited to the side that
//! fielded him, even when his contract and league row belong elsewhere.
use crate::club::player::statistics::{AppearanceCompetition, AppearanceEvidence};
use crate::{Player, TeamType};
use chrono::NaiveDate;
use rustc_hash::FxHashSet;
mod coverage;
pub(crate) use coverage::{CampaignDates, Exposure};
pub use coverage::{CampaignRecord, Coverage, Decision, NextAction};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SideUse {
    pub league: u16,
    pub domestic: u16,
    pub continental: u16,
    pub starts: u16,
    pub minutes: u32,
}

impl SideUse {
    pub fn games(self) -> u16 {
        self.league + self.domestic + self.continental
    }

    fn record(&mut self, row: &AppearanceEvidence) {
        use AppearanceCompetition::*;
        let games = match row.context.competition {
            Some(League) => &mut self.league,
            Some(DomesticCup) => &mut self.domestic,
            Some(ContinentalCup) => &mut self.continental,
            _ => return,
        };
        *games += 1;
        self.starts += row.starts.unwrap_or(0).min(1);
        self.minutes += row.minutes.unwrap_or_default();
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CampaignUse {
    pub home: SideUse,
    pub loan: SideUse,
    pub other: SideUse,
    pub youth: u16,
    pub uncertain: bool,
}

impl CampaignUse {
    pub fn unused(self) -> bool {
        !self.uncertain && self.home.games() == 0 && self.loan.games() == 0
    }

    pub fn read(p: &Player, owner: u32, first: NaiveDate, last: NaiveDate) -> Self {
        let dates = first..=last;
        let mut usage = Self::default();
        let mut seen = FxHashSet::default();
        let youth = p.public_appearances(last).filter(|r| r.competitive_youth());
        for row in p.career_appearance_evidence().chain(youth) {
            let c = &row.context;
            if row.appearances == 0
                || c.national_side.is_some()
                || !c.date.is_some_and(|d| dates.contains(&d))
            {
                continue;
            }
            let (Some(side), Some(team), Some(club), Some(id)) =
                (c.team_type, c.team_id, c.club_id, c.fixture_id.as_deref())
            else {
                usage.uncertain = true;
                continue;
            };
            if !seen.insert((team, &c.competition_slug, id)) {
                continue;
            }
            if side.is_youth() {
                usage.youth += 1;
            } else if side != TeamType::Main {
                usage.other.record(row);
            } else if club == owner {
                usage.home.record(row);
            } else if row.is_loan {
                usage.loan.record(row);
            } else {
                usage.uncertain = true;
            }
        }
        usage
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NationalTeamLevel;
    use crate::club::player::statistics::{AppearanceContext, NationalAppearanceSide, TeamInfo};
    use crate::transfers::tests::kit::{TestDate, TestPlayer};
    use std::sync::Arc;

    fn game(id: &str, team: TeamType, kind: AppearanceCompetition) -> AppearanceEvidence {
        AppearanceEvidence {
            context: Arc::new(AppearanceContext {
                fixture_id: Some(id.into()),
                date: Some(TestDate::today()),
                season: 2026,
                cup_edition: None,
                club_id: Some(1),
                national_side: None,
                team_id: Some(10 + team as u32),
                team_type: Some(team),
                side: TeamInfo {
                    name: "Side".into(),
                    slug: "side".into(),
                    reputation: 5000,
                    league_name: "Division".into(),
                    league_slug: "division".into(),
                },
                competition: Some(kind),
                competition_slug: "division".into(),
                round: None,
                opponent_team_id: None,
                opponent_reputation: None,
                league_reputation: None,
                standard: None,
            }),
            position: None,
            performance: None,
            appearances: 1,
            starts: Some(1),
            minutes: Some(90),
            is_loan: false,
        }
    }

    #[test]
    fn actual_side_and_competition_survive_duplicate_application_and_guest_use() {
        use AppearanceCompetition::*;
        let mut p = TestPlayer::new(1).build();
        let date = TestDate::today();
        let mut bench = game("unused", TeamType::Main, League);
        bench.appearances = 0;
        let mut cap = game("cap", TeamType::Main, League);
        Arc::make_mut(&mut cap.context).national_side = Some(NationalAppearanceSide {
            country: 3,
            opponent: 4,
            level: NationalTeamLevel::Senior,
        });
        for row in [
            bench,
            cap,
            game("warmup", TeamType::Main, Friendly),
            game("reserves", TeamType::B, League),
            game("youth", TeamType::U18, Friendly),
        ] {
            p.statistics.add_appearance_evidence(row);
        }
        let prior = CampaignUse::read(&p, 1, date, date);
        assert!(prior.unused());
        assert_eq!((prior.other.starts, prior.youth), (1, 1));
        for (id, kind) in [
            ("guest", League),
            ("cup", DomesticCup),
            ("europe", ContinentalCup),
        ] {
            let row = game(id, TeamType::Main, kind);
            assert!(p.statistics.add_appearance_evidence(row.clone()));
            assert!(!p.statistics.add_appearance_evidence(row));
        }
        let mut entry = game("added_time", TeamType::Main, DomesticCup);
        entry.starts = Some(0);
        entry.minutes = Some(0);
        p.statistics.add_appearance_evidence(entry);
        let mut loan = game("loan", TeamType::Main, ContinentalCup);
        loan.is_loan = true;
        Arc::make_mut(&mut loan.context).club_id = Some(2);
        p.statistics.add_appearance_evidence(loan);
        let usage = CampaignUse::read(&p, 1, date, date);
        assert_eq!(
            (
                usage.home.league,
                usage.home.domestic,
                usage.home.continental
            ),
            (1, 2, 1)
        );
        assert_eq!(
            (usage.home.starts, usage.home.minutes, usage.loan.starts),
            (3, 270, 1)
        );
        assert!(!usage.unused());
    }
}
