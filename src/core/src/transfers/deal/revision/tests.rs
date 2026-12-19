use super::*;
use crate::club::player::mind::objective::loans::{LoanDuty, LoanPreference};
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::transfers::deal::NegotiationStatus;
use crate::transfers::loan::{LoanJob, LoanTerm, PlacementRequest};
use crate::transfers::pipeline::LoanOutReason;
use crate::transfers::tests::kit::{TestDate, TestPlayer, TestTeam};
use crate::{PlayerPositionType, PlayerSquadStatus};
use chrono::Duration;

struct Talks;
impl Talks {
    fn open(date: NaiveDate) -> TransferNegotiation {
        let player = TestPlayer::new(77)
            .position(PlayerPositionType::Goalkeeper)
            .contract_until(100_000, date + Duration::days(900))
            .fit()
            .build();
        let team = TestTeam::new(1).club_id(1).build();
        let mut request =
            PlacementRequest::recommend(&team, &player, LoanOutReason::NeedsGameTime, date)
                .unwrap();
        request.preference = Some(LoanPreference {
            preferred: LoanDuty::Starter,
            alternative: Some(LoanDuty::Deputy),
            short_cover: true,
            offered: date,
            expires: date + Duration::days(30),
            through: date + Duration::days(365),
            lower_division: None,
        });
        request.owner_allows_alternatives = true;
        let end = date + Duration::days(210);
        let role = BorrowerPlayingTime {
            position: player.position(),
            position_slot: 0,
            status: PlayerSquadStatus::FirstTeamRegular,
            share: 0.70,
        };
        let terms = PersonalTermsOffer {
            loan_end: Some(end),
            borrower_wage: Some(40_000),
            loan_match_fee: Some(100),
            playing_time: Some(role),
            home_share: Some(0.),
            loan_expected_fixtures: Some(30),
            loan_min_appearances: Some(21),
            placement_request: Some(request),
            loan_job: Some(LoanJob {
                duty: LoanDuty::Starter,
                term: LoanTerm { start: date, end },
                forecast: 0.9,
            }),
            ..Default::default()
        };
        let mut offer = TransferOffer::default().with_personal_terms(terms);
        offer.offering_club_id = 2;
        offer.offered_date = date;
        offer.base_fee.amount = 75_000.;
        let mut talk = TransferNegotiation::new(10, 77, 0, 1, 2, offer, date, 0.8, 0.4, 22, 0.3);
        talk.is_loan = true;
        talk.player_stage_inclination = 0.317;
        talk.phase = NegotiationPhase::PersonalTerms {
            started: date,
            round: 0,
        };
        talk
    }

    fn change(talk: &TransferNegotiation, reason: LoanRevision) -> TransferOffer {
        let mut offer = talk.current_offer.clone();
        let terms = offer.personal_terms.as_mut().unwrap();
        let job = terms.loan_job.as_mut().unwrap();
        match reason {
            LoanRevision::Relief => {
                offer.base_fee.amount = 0.;
                terms.full_retention = true;
                terms.loan_match_fee = Some(0);
                terms.borrower_wage = Some(0);
            }
            LoanRevision::Shorter => {
                job.term.end = job.term.start + Duration::days(63);
                job.duty = LoanDuty::InjuryCover;
                terms.loan_end = Some(job.term.end);
                terms.loan_expected_fixtures = Some(8);
                terms.loan_min_appearances = Some(5);
            }
            LoanRevision::Minutes => unreachable!("dedicated keeper job"),
            LoanRevision::Duty => {
                job.duty = LoanDuty::Deputy;
                job.forecast = 0.1;
                let role = terms.playing_time.as_mut().unwrap();
                role.status = PlayerSquadStatus::MainBackupPlayer;
                role.share = 2. / 30.;
                terms.loan_min_appearances = Some(2);
            }
        }
        offer
    }
}

#[test]
fn replies_reserve_a_day_for_each_remaining_stage_without_extending_consent() {
    let date = TestDate::today();
    for (days, loan, job, expedited) in [
        (4, true, true, true),
        (3, true, true, true),
        (4, false, true, false),
        (4, true, false, false),
        (30, true, true, false),
    ] {
        let mut talk = Talks::open(date);
        talk.is_loan = loan;
        let deadline = date + Duration::days(days);
        let terms = talk.current_offer.personal_terms.as_mut().unwrap();
        if !job {
            terms.loan_job = None;
        }
        terms
            .placement_request
            .as_mut()
            .unwrap()
            .preference
            .as_mut()
            .unwrap()
            .expires = deadline;
        let first = date + Duration::days(1);
        talk.advance_to_club_negotiation(first);
        if !expedited {
            assert!(talk.phase_expiry >= first + Duration::days(2));
            continue;
        }
        assert_eq!(talk.phase_expiry, date + Duration::days(2));
        talk.advance_to_personal_terms(talk.phase_expiry);
        assert_eq!(talk.phase_expiry, date + Duration::days(3));
        talk.advance_to_medical(talk.phase_expiry);
        assert_eq!(talk.phase_expiry, date + Duration::days(4));
        let terms = talk.current_offer.personal_terms.as_ref().unwrap();
        let request = terms.placement_request.unwrap();
        assert_eq!(request.preference.unwrap().expires, deadline);
        let delivery = LoanTerm {
            start: talk.phase_expiry,
            end: terms.loan_end.unwrap(),
        };
        assert_eq!(request.approved(LoanDuty::Starter, delivery), days >= 4);
    }
}

#[test]
fn one_revision_reopens_the_clubs_and_preserves_the_clock_and_disposition() {
    let date = TestDate::today();
    for reason in [
        LoanRevision::Relief,
        LoanRevision::Shorter,
        LoanRevision::Duty,
    ] {
        let mut talk = Talks::open(date);
        let deadline = (talk.phase_expiry, talk.expiry_date);
        let counter = Talks::change(&talk, reason);
        assert!(talk.revise_loan(reason, counter, date));
        assert!(matches!(
            talk.phase,
            NegotiationPhase::ClubNegotiation { round: 2, .. }
        ));
        assert_eq!(talk.player_stage_inclination, 0.317);
        assert_eq!((talk.phase_expiry, talk.expiry_date), deadline);
        assert_eq!(talk.id, 10);
        assert!(talk.reserves_arrival());
        assert_eq!(talk.registration_fee, None);
        assert_eq!(talk.status, NegotiationStatus::Countered);
        if reason == LoanRevision::Relief {
            assert_eq!(talk.negotiated_asking(Some(75_000.)), 0.);
        }
        let second = Talks::change(&talk, LoanRevision::Shorter);
        assert!(!talk.revise_loan(LoanRevision::Shorter, second, date));
        assert_eq!(talk.counter_offers.len(), 1);
        assert!(
            talk.counter_offers[0].changes_player_terms(&talk.current_offer)
                || reason == LoanRevision::Relief
        );
        talk.invite_player(date, date.succ_opt().unwrap());
        assert!(matches!(
            talk.phase,
            NegotiationPhase::PersonalTerms { round: 0, .. }
        ));
        talk.advance_to_medical(date.succ_opt().unwrap());
        let late = Talks::change(&talk, LoanRevision::Duty);
        assert!(!talk.revise_loan(LoanRevision::Duty, late, date));
        assert_eq!(talk.counter_offers.len(), 1);
        assert_eq!(talk.expiry_date, deadline.1);
    }
}

#[test]
fn a_final_reply_an_empty_term_or_a_spent_round_cannot_be_revised() {
    let day = TestDate::today();
    for problem in 0..8 {
        let mut talk = Talks::open(day);
        let mut offer = Talks::change(&talk, LoanRevision::Duty);
        match problem {
            0 => talk.accept(),
            1 => talk.reject(),
            2 => talk.expiry_date = day,
            6 => talk.advance_to_medical(day),
            7 => talk.registration_fee = Some(75_000.),
            3 => {
                talk.phase = NegotiationPhase::ClubNegotiation {
                    started: day,
                    round: 3,
                }
            }
            4 => {
                offer
                    .personal_terms
                    .as_mut()
                    .unwrap()
                    .loan_expected_fixtures = Some(0)
            }
            _ => {
                offer
                    .personal_terms
                    .as_mut()
                    .unwrap()
                    .placement_request
                    .as_mut()
                    .unwrap()
                    .owner_allows_alternatives = false
            }
        }
        assert!(!talk.revise_loan(LoanRevision::Duty, offer, day));
        assert!(talk.counter_offers.is_empty());
    }
}
