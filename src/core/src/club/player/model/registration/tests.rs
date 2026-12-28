use super::*;
use crate::PlayerContractProposal;
use crate::handlers::AcceptContractHandler;
use crate::transfers::tests::kit::{TestDate, TestPlayer};

#[test]
fn the_age_when_he_signs_limits_professional_terms() {
    let signing = TestDate::on(2026, 1, 1);
    let adult = TestDate::on(2027, 1, 1);
    let mut p = TestPlayer::new(1).on(signing).age(17).build();
    p.birth_date = TestDate::on(2009, 1, 1);
    p.playing_record.employment = EmploymentRules::for_code("gb");
    assert!(!p.permits_contract(signing.pred_opt().unwrap(), 1));
    let offer = |years| PlayerContractProposal::basic(30_000, years, 10, 0, 0, None);
    p.contract = None;
    AcceptContractHandler::process(&mut p, offer(5), signing);
    assert!(p.contract.is_none());
    AcceptContractHandler::process(&mut p, offer(3), signing);
    let expiry = p.contract.as_ref().unwrap().expiration;
    assert!(!p.permits_contract(adult.pred_opt().unwrap(), 5));
    assert!(p.permits_contract(adult, 5));
    assert_eq!(p.contract.as_ref().unwrap().expiration, expiry);
    AcceptContractHandler::process(&mut p, offer(5), adult);
    assert!(p.contract.as_ref().unwrap().expiration > expiry);
}

#[test]
fn minor_approval_is_specific_to_the_date_registration_and_club() {
    let day = TestDate::on(2026, 1, 1);
    let mut player = TestPlayer::new(1).on(day).age(17).build();
    player.birth_date = TestDate::on(2009, 1, 1);
    player.country_id = 2;
    player.record_registration(40, 1, day);
    assert!(!player.cleared_to_register(Some(1), 2, 90, day));
    player.playing_record.close(day.succ_opt().unwrap());
    assert!(!player.cleared_to_register(None, 2, 90, day));
    player.playing_record.approvals.push(ClearanceRecord {
        player_id: 1,
        club_id: 90,
        association: AssociationId::Domestic(2),
        approved_on: day,
        through: day,
        source: "minor approval".into(),
    });
    assert!(player.cleared_to_register(None, 2, 90, day));
    assert!(!player.cleared_to_register(None, 2, 99, day));
    assert!(!player.cleared_to_register(None, 2, 90, day.succ_opt().unwrap()));
    assert!(player.cleared_to_register(None, 2, 99, TestDate::on(2027, 1, 1)));
}
