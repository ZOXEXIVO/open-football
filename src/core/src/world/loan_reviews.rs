//! Read both clubs before delivering any contact. A missed conversation
//! cannot carry a report, and a visit must be booked before the fixture.
use super::SimulatorData;
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::model::placement::{Contact, LoanBrief, LoanChallenge};
use crate::club::player::model::registration::LoanSpellId;
use crate::club::team::squad_life::MentorshipScorer;
use crate::country::result::CountryResult;
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::{HappinessEventType, Player, Staff, Team};
use chrono::{Datelike, NaiveDate, Weekday};
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Default)]
struct Appointments {
    calls: FxHashMap<u32, u8>,
    visits: FxHashSet<u32>,
}

struct Meeting {
    id: LoanSpellId,
    brief: Option<LoanBrief>,
    message: Option<Contact>,
}

impl SimulatorData {
    pub(super) fn review_placements(&mut self, day: NaiveDate) {
        if day.weekday() != Weekday::Mon || !CareerComparison::enabled() {
            return;
        }
        let mut schedule = Appointments::default();
        let meetings: Vec<_> = self
            .clubs()
            .flat_map(|c| c.teams.loanees())
            .filter_map(|(team, p)| schedule.stage(self, team, p, day))
            .collect();
        for meeting in meetings {
            if let Some(p) = self.player_mut(meeting.id.player)
                && p.loan_spell_id(meeting.id.borrower) == Some(meeting.id)
            {
                if let Some(brief) = meeting.brief {
                    p.open_placement(brief, meeting.id.borrower, day);
                }
                if let Some(contact) = meeting.message {
                    p.receive_loan_contact(contact);
                }
            }
        }
    }
}

impl Appointments {
    fn stage(
        &mut self,
        data: &SimulatorData,
        team: &Team,
        p: &Player,
        day: NaiveDate,
    ) -> Option<Meeting> {
        let id = p.loan_spell_id(team.club_id)?;
        if id.expires < day || id.started.is_some_and(|d| d > day) || id.owner == Some(team.club_id)
        {
            return None;
        }
        let home = id
            .owner
            .and_then(|id| data.club(id))
            .and_then(|c| c.teams.main());
        let manager = home.and_then(|t| t.staffs.social_head_coach());
        let mut meeting = Meeting {
            id,
            brief: None,
            message: None,
        };
        let imported;
        let loan = if let Some(current) = p.placement() {
            current
        } else {
            let brief = LoanBrief::read(
                p,
                home.map_or(0.0, |t| t.reputation.overall_score()),
                team.reputation.overall_score(),
            );
            meeting.brief = Some(brief);
            imported = LoanChallenge::new(p, brief, id, day);
            &imported
        };
        let Some(coach) = manager else {
            return meeting.brief.is_some().then_some(meeting);
        };
        let previous = loan.parent;
        if previous.last_attempt.is_some_and(|d| d >= day)
            || previous.speaker == Some(coach.id) && day < loan.review_on
        {
            return None;
        }
        let owner = id.owner?;
        let country = data.country_by_club(owner)?;
        let borrower = team.staffs.social_head_coach();
        let delivered = self.allocate(coach);
        let report = (delivered
            && borrower.is_some()
            && loan
                .practice
                .last_day
                .is_some_and(|d| (0..=21).contains(&(day - d).num_days())))
        .then_some(loan.practice);
        let visited = loan.games.last.filter(|date| {
            delivered
                && previous.speaker == Some(coach.id)
                && previous
                    .visit_from
                    .is_some_and(|start| start < *date && *date <= day)
        });
        let support = if delivered && borrower.is_some() {
            data.country_by_club(team.club_id)
                .and_then(|c| Self::support(team, p, loan, &c.code))
        } else {
            None
        };
        let share = ArrivalProjection::home_share(country, owner, p, day);
        let underuse = p.loan_involvement(day).is_some_and(|r| {
            if r.delivery.is_some() {
                loan.underused(day)
            } else {
                r.severity >= 0.18
            }
        });
        let willing = !p.player_attributes.is_injured
            && if underuse {
                p.happiness
                    .has_recent_event(&HappinessEventType::LoanRecallRequested, 60)
            } else {
                p.happiness.morale >= 55.0
            };
        meeting.message = Some(Contact {
            id,
            date: day,
            speaker: coach.id,
            borrower: borrower.map(|s| s.id),
            share,
            visited,
            report,
            underuse,
            can_recall: CountryResult::recall_window_open(p.contract_loan.as_ref()?, day),
            willing,
            support,
            delivered,
            arrange_visit: delivered && self.visits.insert(coach.id),
        });
        Some(meeting)
    }

    fn allocate(&mut self, coach: &Staff) -> bool {
        let count = self.calls.entry(coach.id).or_default();
        let capacity = 1 + coach.staff_attributes.mental.man_management / 5;
        if *count >= capacity {
            return false;
        }
        *count += 1;
        true
    }

    fn support(team: &Team, p: &Player, loan: &LoanChallenge, language: &str) -> Option<u32> {
        let work = loan.practice;
        if work.days < 3
            || work.applied * 2 < work.days
            || work.executed * 2 >= work.days
            || p.speaks_local_language(language)
            || loan.parent.partner.is_some()
        {
            return None;
        }
        team.players
            .iter()
            .filter(|other| {
                other.id != p.id
                    && other.speaks_local_language(language)
                    && MentorshipScorer::languages_overlap(other, p)
            })
            .max_by(|a, b| {
                a.attributes
                    .professionalism
                    .total_cmp(&b.attributes.professionalism)
            })
            .map(|partner| partner.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::model::placement::PracticeReport;
    use crate::club::staff::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};
    use crate::competitions::global::GlobalCompetitions;
    use crate::continent::Continent;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestPlayer, TestTeam};
    use crate::{Country, PlayerClubContract, StaffCollection};
    use chrono::Duration;

    struct Abroad;
    impl Abroad {
        fn side(club: u32, player: Option<Player>) -> Country {
            let mut team = TestTeam::new(club * 10)
                .club_id(club)
                .players(player.into_iter().collect())
                .build();
            let mut manager = StaffStub::build();
            manager.id = club * 100;
            manager.contract = Some(StaffClubContract::new(
                1,
                NaiveDate::from_ymd_opt(2029, 7, 1).unwrap(),
                StaffPosition::Manager,
                StaffStatus::Active,
            ));
            team.staffs = StaffCollection::new(vec![manager]);
            let club_data = TestClub::new(club).teams(vec![team]).build();
            TestCountry::new(club).clubs(vec![club_data]).build()
        }
    }

    #[test]
    fn a_settled_loan_gets_a_minutes_discussion_without_a_player_complaint() {
        use crate::PlayerSquadStatus;
        use crate::club::player::PlayerUsage;
        use crate::club::player::model::placement::Intervention;
        use crate::club::staff::coach::projection::BorrowerPlayingTime;
        let start = NaiveDate::from_ymd_opt(2026, 8, 3).unwrap();
        let mut p = TestPlayer::new(45).age(19).fit().build();
        let mut contract =
            PlayerClubContract::new_loan(10_000, start + Duration::days(200), 1, 10, 2)
                .starting_on(start);
        contract.loan_playing_time = Some(BorrowerPlayingTime {
            position: p.position(),
            position_slot: 0,
            share: 0.6,
            status: PlayerSquadStatus::FirstTeamRegular,
        });
        contract.loan_min_appearances = Some(10);
        contract.loan_expected_fixtures = Some(10);
        p.contract_loan = Some(contract);
        p.happiness
            .loan_performance
            .get_or_insert_with(Default::default)
            .senior_usage = Some(PlayerUsage {
            eligible: 10,
            appearances: 10,
            minutes: 539,
            tracked: true,
            ..Default::default()
        });
        let countries = vec![Abroad::side(1, None), Abroad::side(2, Some(p))];
        let continent = Continent::new(1, "Europe".into(), countries, Vec::new());
        let today = start + Duration::days(70);
        let mut data = SimulatorData::new(
            today.and_hms_opt(12, 0, 0).unwrap(),
            vec![continent],
            GlobalCompetitions::new(vec![]),
        );
        assert!(
            data.player(45)
                .unwrap()
                .loan_involvement(today)
                .unwrap()
                .severity
                < 0.18
        );
        for _ in 0..2 {
            data.review_placements(today);
        }
        let parent = data.player(45).unwrap().placement().unwrap().parent;
        assert_eq!(parent.intervention, Some(Intervention::AskForMinutes));
        assert_eq!(parent.usage_review, Some(10));
    }

    #[test]
    fn both_countries_receive_only_the_report_that_was_sent_for_this_registration() {
        let start = NaiveDate::from_ymd_opt(2026, 8, 3).unwrap();
        let mut p = TestPlayer::new(45).age(19).fit().build();
        p.contract_loan = Some(
            PlayerClubContract::new_loan(10_000, start + Duration::days(200), 1, 10, 2)
                .starting_on(start),
        );
        let countries = vec![Abroad::side(1, None), Abroad::side(2, Some(p))];
        let continent = Continent::new(1, "Europe".into(), countries, Vec::new());
        let mut data = SimulatorData::new(
            start.and_hms_opt(12, 0, 0).unwrap(),
            vec![continent],
            GlobalCompetitions::new(vec![]),
        );
        data.review_placements(start);
        let loan = data.player_mut(45).unwrap().placement_mut().unwrap();
        assert_eq!(loan.parent.speaker, Some(100));
        assert_eq!(loan.parent.borrower, Some(200));
        loan.practice = PracticeReport {
            days: 8,
            applied: 8,
            executed: 6,
            coach: Some(200),
            last_day: Some(start + Duration::days(35)),
        };
        data.review_placements(start + Duration::days(35));
        assert!(
            data.player(45)
                .unwrap()
                .placement()
                .unwrap()
                .parent
                .report
                .is_none()
        );
        let due = start + Duration::days(42);
        data.review_placements(due);
        data.review_placements(due);
        let loan = data.player_mut(45).unwrap().placement_mut().unwrap();
        assert_eq!(loan.parent.received, Some(due));
        assert_eq!(loan.parent.report.unwrap().days, 8);
        loan.practice.days = 10;
        assert_eq!(loan.parent.report.unwrap().days, 8);
        data.player_mut(45).unwrap().begin_registration();
        assert!(data.player(45).unwrap().placement().is_none());
    }
}
