use super::*;
use crate::player::events::{PlayerEventFeed, PlayerEventsCounter};
use crate::{EventI18nManager, I18nManager};
use LoanReturnReason::*;
use core::PlayerDecision;
use core::club::player::PlayerUsage;
use core::club::player::happiness::{CompletedLoanSpell, LoanReturnReason, MinutesReview};
use core::club::player::model::placement::HomeRole;

pub(super) struct LoanStory;

impl LoanStory {
    const PARENT: &str = "Home & Co";
    const BORROWER: &str = "Club <B>";

    pub(super) fn review() -> MinutesReview {
        MinutesReview {
            role: HomeRole {
                position: PlayerPositionType::Goalkeeper,
                slot: 0,
                fixture: observation_date(19),
                share: 0.6,
                away_share: 0.1,
            },
            discussed: observation_date(7),
            reviewed: observation_date(15),
            total: PlayerUsage {
                eligible: 9,
                tracked: true,
                ..Default::default()
            },
            subsequent: PlayerUsage {
                eligible: 3,
                tracked: true,
                ..Default::default()
            },
        }
    }

    pub(super) fn add(
        world: &mut SimulatorData,
        registration: u32,
        decision: Option<LoanReturnReason>,
    ) {
        let start = observation_date(1);
        let end = observation_date(28);
        let date = if matches!(decision, Some(EndOfSpell)) {
            end
        } else {
            observation_date(16)
        };
        let p = &mut world.free_agents[0];
        let mut receipt = CompletedTransfer::new(
            p.id,
            "Seb Nava".into(),
            11,
            110,
            Self::PARENT.into(),
            13,
            Self::BORROWER.into(),
            start,
            CurrencyValue::new(42000.0, Currency::Usd),
            TransferType::Loan(end),
        )
        .with_reason(TransferReason::key("signing_reason_manual"));
        receipt.loan_registration = Some(registration);
        let mut spell = p.loan_spell_record(date);
        // All of this football was with the U18s.
        spell.appearances = 5;
        spell.minutes = 380;
        p.statistics_history
            .completed_loans
            .push(CompletedLoanSpell {
                registration,
                scheduled_end: Some(end),
                returned: decision,
                parent_seq: Some(8),
                parent_club_id: 11,
                borrower_club_id: 13,
                started: Some(start),
                ended: date,
                promised_share: Some(0.75),
                assessment: None,
                role_trust: None,
                settling: None,
                spell,
            });
        if let Some(reason) = decision {
            let recall = matches!(reason, Recall(_) | Emergency { .. });
            p.decision_history.items.push(PlayerDecision {
                date,
                loan_registration: Some(registration),
                decision: if recall {
                    "dec_loan_recalled"
                } else {
                    "dec_loan_returned"
                }
                .into(),
                movement: format!("{} → {}", Self::BORROWER, Self::PARENT),
                decided_by: String::new(),
            });
        }
        world.continents[0].countries[0]
            .transfer_market
            .transfer_history
            .push(receipt);
    }

    pub(super) fn assert_page(body: &str, tr: &I18n) {
        let usage = tr
            .t("loan_back_usage")
            .replace("{minutes}", "0")
            .replace("{games}", "9");
        let promised = tr.t("loan_back_share").replace("{share}", "75");
        let term = tr
            .t("loan_term_end")
            .replace("{date}", &tr.format_date(observation_date(28)));
        for phrase in [
            usage.as_str(),
            promised.as_str(),
            term.as_str(),
            tr.t("pos_goalkeeper"),
        ] {
            assert!(body.contains(phrase), "{} missing {phrase}", tr.lang);
        }
        assert_eq!(body.matches(&usage).count(), 1);
        assert!(body.contains("Club &#60;B&#62;") || body.contains("Club &lt;B&gt;"));
        assert!(!body.contains("Club <B>") && !body.contains("loan_back_"));
        assert!(!body.contains("{minutes}") && !body.contains("{club}"));
    }
}

#[test]
fn same_day_reloans_and_mirrors_keep_one_fee_and_decision_per_registration() {
    let mut world = monitoring_world();
    let review = LoanStory::review();
    for (id, why) in [
        (1, Cancellation),
        (3, Release(review)),
        (5, Recall(review)),
        (
            7,
            Emergency {
                role: review.role,
                absent: 55,
            },
        ),
        (9, EndOfSpell),
    ] {
        LoanStory::add(&mut world, id, Some(why));
    }
    let countries = &mut world.continents[0].countries;
    let mut foreign = monitoring_country(vec![]);
    foreign.id = 2;
    foreign.transfer_market.transfer_history =
        countries[0].transfer_market.transfer_history.clone();
    let mut active = foreign.transfer_market.transfer_history[0].clone();
    active.loan_registration = Some(11);
    active.from_club_id = 14;
    foreign.transfer_market.transfer_history.push(active);
    countries.push(foreign);
    let p = &world.free_agents[0];
    let chrome = I18nManager::new();
    let tr = chrome.for_lang("en");
    let rows = TransfersView::completed(&world, p, &tr);
    assert_eq!(rows.len(), 6);
    let text: Vec<_> = rows.iter().map(|r| r.loan.as_deref().unwrap()).collect();
    assert!(text[0].contains("Agreed end") && !text[0].contains("Returned"));
    assert!(text[1].contains("Loan completed") && !text[1].contains("early"));
    assert!(text[2].contains("Home & Co recalled") && text[2].contains("emergency cover"));
    assert!(text[3].contains("Home & Co recalled") && text[3].contains("0 min across 9"));
    assert!(text[4].contains("Club <B> proposed") && text[4].contains("75%"));
    assert!(text[5].contains("cancelled in the editor"));
    for row in &rows {
        assert_eq!(row.fee, FormattingUtils::format_money(42000.0));
        assert_eq!(row.reason, tr.t("signing_reason_manual"));
    }
    let events = EventI18nManager::new(&chrome).for_lang("en");
    let feed = PlayerEventFeed::build(p, &tr, &events, &world, "en", None);
    assert_eq!(feed.len(), PlayerEventsCounter::count(p));
    let cards: Vec<_> = feed
        .iter()
        .filter(|e| e.movement.as_deref() == Some("Club <B> → Home & Co"))
        .collect();
    assert_eq!(cards.len(), 5);
    for card in cards {
        assert!(card.is_decision && !card.is_positive && !card.is_negative);
        assert!(card.severity_tag.is_none() && card.severity_label.is_none());
        let detail = card.detail.as_deref().unwrap();
        assert_eq!(text.iter().filter(|&&s| s == detail).count(), 1);
        assert!(!detail.contains("380") && !detail.contains('{'));
    }
}

#[test]
fn direct_delivery_and_ambiguous_legacy_loans_do_not_acquire_an_invented_reason() {
    let mut world = monitoring_world();
    LoanStory::add(&mut world, 1, None);
    let tr = I18nManager::new().for_lang("en");
    let show = |world: &SimulatorData| {
        TransfersView::completed(world, &world.free_agents[0], &tr)[0]
            .loan
            .clone()
            .unwrap()
    };
    assert!(!show(&world).contains("Returned"));
    let receipt = &mut world.continents[0].countries[0]
        .transfer_market
        .transfer_history[0];
    receipt.loan_registration = None;
    let p = &mut world.free_agents[0];
    p.statistics_history.completed_loans[0].scheduled_end = None;
    p.decision_history.add_move(
        observation_date(16),
        "Club B",
        "Home",
        0.0,
        "dec_loan_returned",
    );
    let text = show(&world);
    assert!(text.contains("Returned early") && text.contains("Reason not recorded"));
    let spells = &mut world.free_agents[0].statistics_history.completed_loans;
    let mut other = spells[0];
    other.registration = 3;
    spells.push(other);
    assert!(!show(&world).contains("Returned"));
    let p = &world.free_agents[0];
    let loans = LoanReturns::new(&world, p, &tr);
    assert!(
        loans
            .event(p.decision_history.items.iter().next_back().unwrap())
            .is_none()
    );
}
