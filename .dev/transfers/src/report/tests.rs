use super::TransferCensusReport;
use super::event::Event;

struct Fixture(TransferCensusReport);

impl Fixture {
    fn new() -> Self {
        let mut f = Self(TransferCensusReport::default());
        for line in [
            "association club=10 country=1 code=uy",
            "association club=20 country=2 code=ar",
            "opening_player player=33 club=20 expiry=None parent=None due=None",
            "advice day=2027-07-26 buyer=10 player=33 source=ScoutNetwork staff=7 kind=HiddenGem filed=true",
        ] {
            f.add(line);
        }
        f
    }
    fn add(&mut self, body: &str) {
        self.0.observe(&Event::from_body(body).unwrap()).unwrap();
    }
    fn close(&mut self, day: &str) {
        self.0
            .pursuits
            .close_day(day.parse().unwrap(), &self.0.registry);
    }
}

#[test]
fn a_staff_tip_retains_its_source_on_a_retried_paid_cover_registration() {
    let mut f = Fixture::new();
    for day in ["2027-07-26", "2027-07-27"] {
        f.add(&format!("intake day={day} buyer=10 player=33 filed=2027-07-26 request=Some(9) decision=no_allocation"));
    }
    f.add(
        "intake day=2027-07-29 buyer=10 player=33 filed=2027-07-26 request=Some(9) decision=seed",
    );
    f.add("shortlist day=2027-07-29 buyer=10 player=33 request=9 decision=Available");
    f.add("hearing day=2027-07-30 buyer=10 player=33 request=9 decision=Approved");
    f.close("2027-07-31");
    let terms = "buyer=10 player=33 seller=20 request=Some(9) phase=medical status=Accepted loan=false reason=signing_reason_depth_cover";
    f.add("settlement day=2027-08-01 buyer=10 seller=20 player=33 negotiation=Some(4) decision=execution_failed");
    f.add(&format!(
        "talk day=2027-08-01 opened=2027-07-30 negotiation=4 {terms}"
    ));
    f.close("2027-08-01");
    assert!(f.0.pursuits.leads[0].registration.is_none());
    assert_eq!(
        f.0.pursuits.leads[0].decisions["settlement"],
        "execution_failed"
    );
    f.add(&format!(
        "talk day=2027-08-05 opened=2027-08-02 negotiation=5 {terms}"
    ));
    for _ in 0..2 {
        f.add("registration day=2027-08-05 buyer=10 player=33 seller=20 kind=permanent fee=25000 reason=signing_reason_depth_cover");
    }
    f.close("2027-08-05");
    let lead = &f.0.pursuits.leads[0];
    let movement = lead.registration.unwrap();
    assert_eq!(f.0.registry.moves.len(), 1);
    assert_eq!(
        f.0.registry.moves[&movement].reason,
        "signing_reason_depth_cover"
    );
    assert_eq!(
        (lead.source.as_str(), lead.route),
        ("ScoutNetwork", "foreign")
    );
    assert_eq!(
        (Event::season(lead.day), Event::season(movement.day)),
        (2026, 2027)
    );
    assert_eq!(f.0.pursuits.outstanding.0.values().sum::<u64>(), 1);
    let no_allocation =
        f.0.pursuits
            .decisions
            .0
            .iter()
            .find(|(k, _)| k.last().is_some_and(|s| s == "no_allocation"))
            .unwrap();
    assert_eq!(*no_allocation.1, 1);
}

#[test]
fn simultaneous_accepted_talks_cannot_claim_the_same_paid_history_row() {
    let mut f = Fixture::new();
    f.add(
        "intake day=2027-07-26 buyer=10 player=33 filed=2027-07-26 request=Some(9) decision=seed",
    );
    f.add("settlement day=2027-07-29 buyer=10 seller=20 player=33 negotiation=Some(1) decision=execution_failed");
    for (negotiation, request) in [(1, 8), (2, 9), (3, 10)] {
        f.add(&format!("talk day=2027-07-29 opened=2027-07-28 buyer=10 seller=20 player=33 negotiation={negotiation} request=Some({request}) phase=medical status=Accepted loan=false reason=signing_reason_depth_cover"));
    }
    f.add("registration day=2027-07-29 buyer=10 seller=20 player=33 kind=permanent fee=12500 reason=signing_reason_depth_cover");
    f.close("2027-07-29");
    assert_eq!(f.0.pursuits.registered.len(), 1);
    assert!(f.0.pursuits.leads[0].registration.is_some());
    assert_eq!(
        f.0.pursuits
            .talks
            .values()
            .filter(|t| t.stages.contains("registered"))
            .count(),
        1
    );
}

#[test]
fn same_day_sources_are_distinct_and_a_terminal_candidate_is_not_open() {
    let mut f = Fixture::new();
    f.add("advice day=2027-07-26 buyer=10 player=33 source=HeadCoach staff=8 kind=HiddenGem filed=true");
    f.add("intake day=2027-07-26 buyer=10 player=33 source=ScoutNetwork staff=7 filed=2027-07-26 request=Some(9) decision=seed");
    f.add("shortlist day=2027-07-26 buyer=10 player=33 request=9 decision=NegotiationFailed");
    f.close("2027-07-31");
    assert!(f.0.pursuits.leads[0].stages.contains_key("shortlist"));
    assert!(!f.0.pursuits.leads[1].stages.contains_key("intake"));
    let (keys, n) = f.0.pursuits.outstanding.0.first_key_value().unwrap();
    assert_eq!(keys.last().unwrap(), "awaiting_intake");
    assert_eq!(*n, 1);
}
