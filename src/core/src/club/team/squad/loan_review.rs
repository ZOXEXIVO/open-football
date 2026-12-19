//! Follow up temporary loan assessments during the ordinary squad-plan review.
use crate::club::staff::perception::{CoachProfile, FootballObserver, RoleAssessment};
use crate::r#match::squad::selection::TacticalDuty;
use crate::{StaffStatus, Team};
use chrono::NaiveDate;

impl Team {
    /// A missed visit stays due. Neither a review nor its absence alters the
    /// agreed share, the appearance clause or any recorded omissions.
    pub(crate) fn review_loan_arrivals(&mut self, date: NaiveDate) -> bool {
        let mut changed = false;
        for player in self.players.iter_mut() {
            let Some(loan) = player.contract_loan.as_ref() else {
                continue;
            };
            let Some((offered, _)) = loan.loan_arrival_assessment else {
                continue;
            };
            let start = loan.started.unwrap_or(offered);
            if loan.loan_to_club_id != Some(self.club_id)
                || date < start.max(offered)
                || loan.loan_review_due.is_some_and(|due| date < due)
            {
                continue;
            }
            if loan.arrival_grade(self.club_id, date).is_some()
                && let Some(role) = &loan.loan_playing_time
            {
                let position = role.position;
                let lead = if position.is_goalkeeper() {
                    self.staffs.goalkeeping_lead()
                } else {
                    self.staffs.social_head_coach()
                };
                let reading = lead
                    .filter(|s| {
                        s.id != 0
                            && s.contract.as_ref().is_some_and(|c| {
                                matches!(c.status, StaffStatus::Active) && date < c.expired
                            })
                    })
                    .and_then(|staff| {
                        let profile = CoachProfile::from_staff(staff);
                        RoleAssessment::loan_review(
                            player,
                            position,
                            TacticalDuty::for_shirt(position, self.tactics.as_ref()),
                            FootballObserver::Coach {
                                staff,
                                profile: &profile,
                                club: Some(self.club_id),
                                team: Some(self.id),
                            },
                            start,
                            date,
                        )
                    });
                if reading.is_none() {
                    player
                        .contract_loan
                        .as_mut()
                        .unwrap()
                        .plan_loan_review(date);
                    continue;
                }
            }
            // Both a positive and a negative reading retire the fallback.
            // Selection reads current evidence itself, never a copied grade.
            let contract = player.contract_loan.as_mut().unwrap();
            contract.loan_arrival_assessment = None;
            contract.loan_drills_confirmed = false;
            contract.loan_review_due = None;
            changed = true;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::training::SessionReport;
    use crate::club::player::training::observation::TrainingPlace;
    use crate::club::staff::coach::projection::BorrowerPlayingTime;
    use crate::r#match::squad::selection::scoring::ScoringEngine;
    use crate::transfers::tests::kit::{TestDate, TestPlayer, TestTeam};
    use crate::{PlayerClubContract, PlayerPositionType, PlayerSquadStatus, StaffClubContract};
    use crate::{StaffPosition, StaffStub, TrainingType};
    use chrono::Duration;

    const ROLE: PlayerPositionType = PlayerPositionType::DefenderCenter;
    struct Borrower;

    impl Borrower {
        fn team() -> Team {
            let date = TestDate::today();
            let mut player = TestPlayer::new(73).age(19).position(ROLE).fit().build();
            let mut loan =
                PlayerClubContract::new_loan(5000, date + Duration::days(120), 9, 90, 12)
                    .starting_on(date);
            loan.loan_min_appearances = Some(6);
            loan.loan_playing_time = Some(BorrowerPlayingTime {
                position: ROLE,
                position_slot: 0,
                share: 0.7,
                status: PlayerSquadStatus::FirstTeamRegular,
            });
            loan.loan_arrival_assessment = Some((date, 103));
            loan.plan_loan_review(date);
            player.contract_loan = Some(loan);
            let mut coach = StaffStub::build();
            coach.id = 54;
            coach.contract = Some(StaffClubContract::new(
                40_000,
                date + Duration::days(540),
                StaffPosition::Manager,
                StaffStatus::Active,
            ));
            let mut team = TestTeam::new(41).club_id(12).players(vec![player]).build();
            team.staffs.staffs.push(coach);
            team
        }

        fn training(team: &mut Team, grade: f32, count: usize, local: bool) {
            let player = team.players.find_mut(73).unwrap();
            for i in 0..count {
                player.training_history.record_session(&SessionReport {
                    drill: None,
                    registration: player.registration,
                    date: TestDate::today() + Duration::days((i / 2) as i64),
                    place: TrainingPlace {
                        club: Some(if local { 12 } else { 9 }),
                        team: Some(41),
                    },
                    session: TrainingType::Defending,
                    ordinal: i % 2,
                    coach: 54,
                    position: ROLE,
                    grade,
                });
            }
        }

        fn loan(team: &Team) -> &PlayerClubContract {
            let loan = team
                .players
                .find(73)
                .unwrap()
                .contract_loan
                .as_ref()
                .unwrap();
            assert_eq!(loan.loan_min_appearances, Some(6));
            assert_eq!(loan.loan_playing_time.as_ref().unwrap().share, 0.7);
            loan
        }

        fn reading(team: &Team, date: NaiveDate) -> Option<u8> {
            let player = team.players.find(73).unwrap();
            let coach = team.staffs.head_coach();
            let mut engine = ScoringEngine::from_staff(coach);
            engine.prepare(&[player], coach, team.club_id, team.id, date);
            engine
                .reading_for(player, ROLE, TacticalDuty::Defend)
                .for_shirt()
                .map(|r| r.level.round() as u8)
        }
    }

    #[test]
    fn reliable_local_work_can_raise_or_lower_the_grade_without_rewriting_the_job() {
        let day = TestDate::today();
        for grade in [1.0, 20.0] {
            let mut team = Borrower::team();
            Borrower::training(&mut team, grade, 1, true);
            assert_eq!(Borrower::reading(&team, day), Some(103));
            assert!(!team.review_loan_arrivals(day + Duration::days(7)));
            assert_eq!(
                Borrower::loan(&team).loan_review_due,
                Some(day + Duration::days(14))
            );
            Borrower::training(&mut team, grade, 32, true);
            let date = day + Duration::days(16);
            let current = Borrower::reading(&team, date).unwrap();
            assert_eq!(current > 103, grade > 10.);
            team.revise_coach_squad_plan(date, None);
            assert!(Borrower::loan(&team).loan_arrival_assessment.is_none());
            assert!(Borrower::loan(&team).loan_review_due.is_none());
            assert_eq!(Borrower::reading(&team, date), Some(current));
            assert_eq!(team.players.find(73).unwrap().statistics.total_games(), 0);
        }
    }

    #[test]
    fn a_youth_appearance_does_not_hide_the_borrowers_review_from_selection() {
        use crate::TeamType;
        use crate::club::player::statistics::TestDisplay;
        use crate::r#match::PlayerMatchEndStats;

        let day = TestDate::today();
        let date = day + Duration::days(16);
        for grade in [1.0, 20.0] {
            let mut team = Borrower::team();
            let player = team.players.find_mut(73).unwrap();
            let line = PlayerMatchEndStats::neutral(ROLE.position_group(), 20, 6.7);
            TestDisplay::record_for_team(
                player,
                day - Duration::days(14),
                ROLE,
                &line,
                TeamType::U18,
            );
            Borrower::training(&mut team, grade, 32, true);
            assert!(team.review_loan_arrivals(date));
            assert!(Borrower::loan(&team).loan_arrival_assessment.is_none());
            let player = team.players.find(73).unwrap();
            let coach = team.staffs.head_coach();
            let mut engine = ScoringEngine::from_staff(coach);
            engine.prepare(&[player], coach, team.club_id, team.id, date);
            let reading = |slot| {
                engine
                    .reading_for(player, slot, TacticalDuty::Defend)
                    .for_shirt()
                    .filter(|r| r.confidence >= 0.20)
            };
            let current = reading(ROLE).expect("selection must see the borrower's own review");
            assert_eq!(current.level > 103., grade > 10.);
            assert!(reading(PlayerPositionType::DefenderLeft).is_none());
            assert!(Borrower::loan(&team).loan_arrival_assessment.is_none());
        }
    }

    #[test]
    fn a_mixed_training_programme_matters_when_the_report_expires_before_kickoff() {
        use crate::TeamType;
        use crate::club::player::statistics::TestDisplay;
        use crate::r#match::PlayerMatchEndStats;

        let day = TestDate::today();
        let date = day + Duration::days(90);
        for (local, current) in [(true, true), (true, false), (false, true)] {
            let mut team = Borrower::team();
            let player = team.players.find_mut(73).unwrap();
            let line = PlayerMatchEndStats::neutral(ROLE.position_group(), 20, 6.7);
            TestDisplay::record_for_team(
                player,
                day - Duration::days(14),
                ROLE,
                &line,
                TeamType::U18,
            );
            for i in 0..40 {
                player.training_history.record_session(&SessionReport {
                    drill: None,
                    registration: player.registration + u32::from(!current),
                    date: date - Duration::days(i / 2),
                    place: TrainingPlace {
                        club: Some(if local { 12 } else { 9 }),
                        team: Some(41),
                    },
                    session: if i % 8 == 0 {
                        TrainingType::Defending
                    } else {
                        TrainingType::Passing
                    },
                    ordinal: (i % 2) as usize,
                    coach: 54,
                    position: ROLE,
                    grade: 15.0,
                });
            }
            assert!(team.review_loan_arrivals(date));
            let player = team.players.find(73).unwrap();
            let coach = team.staffs.head_coach();
            let mut engine = ScoringEngine::from_staff(coach);
            engine.prepare(&[player], coach, team.club_id, team.id, date);
            let read = engine
                .reading_for(player, ROLE, TacticalDuty::Defend)
                .for_shirt();
            assert_eq!(
                read.is_some_and(|r| r.confidence >= 0.20),
                local && current,
                "{read:?}"
            );
        }
    }

    #[test]
    fn a_missed_observation_or_missing_coach_leaves_review_due_until_expiry() {
        let day = TestDate::today();
        for no_staff in [false, true] {
            let mut team = Borrower::team();
            Borrower::training(&mut team, 20., 32, no_staff);
            if no_staff {
                team.staffs.staffs.clear();
            }
            assert!(!team.review_loan_arrivals(day + Duration::days(16)));
            assert_eq!(
                Borrower::loan(&team).loan_review_due,
                Some(day + Duration::days(23))
            );
            assert_eq!(
                Borrower::reading(&team, day + Duration::days(16)),
                Some(103)
            );
            assert!(!team.review_loan_arrivals(day + Duration::days(41)));
            assert_eq!(
                Borrower::loan(&team).loan_review_due,
                Some(day + Duration::days(42))
            );
            let expired = day + Duration::days(43);
            assert!(team.review_loan_arrivals(expired));
            assert!(Borrower::loan(&team).loan_review_due.is_none());
            assert_eq!(Borrower::reading(&team, expired), None);
            assert!(!team.review_loan_arrivals(expired));
        }
    }
}
