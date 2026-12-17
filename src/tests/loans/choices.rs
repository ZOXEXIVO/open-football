//! An approach is not a decision on personal terms. Keep negotiation IDs
//! local to a market and log the player's frozen information separately.
use chrono::NaiveDate;
use simulator_core::transfers::deal::{
    NegotiationPhase, NegotiationRejectionReason, NegotiationStatus, TransferNegotiation,
};
use simulator_core::transfers::gate::options::PlayerOptions;
use simulator_core::transfers::gate::{Decision, PursuitAction};
use simulator_core::transfers::loan::observation::LoanCheck;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Choices {
    purchases: BTreeMap<(u32, u32), (NegotiationStatus, &'static str)>,
}

struct Choice {
    date: NaiveDate,
    market: u32,
    id: u32,
    player: u32,
    owner: u32,
    buyer: u32,
    foreign: bool,
    loan: bool,
    stage: &'static str,
    result: &'static str,
    cause: String,
    options: PlayerOptions,
    home: Option<f32>,
    away: Option<f32>,
    end: Option<NaiveDate>,
    fixtures: Option<u16>,
    rights: &'static str,
    wage: Option<u32>,
    round: Option<u8>,
    role: String,
}

impl Choice {
    fn print(self) {
        let v = self.options;
        let other = v.other(self.buyer);
        let kind = if self.loan { "loan" } else { "purchase" };
        let rival = other.map_or("none", |j| if j.loan { "loan" } else { "purchase" });
        let home = self.home.or_else(|| v.known.map(|_| v.home));
        println!(
            "choice {} {} {} {} {} {} {kind} {} {} {} {} {:?} {} {} {} {home:?} {:?} {:?} {:?} {} {:?} {rival} {} {:?} {:?} {:?} {}",
            self.date,
            self.market,
            self.id,
            self.player,
            self.owner,
            self.buyer,
            self.foreign,
            self.stage,
            self.result,
            self.cause,
            v.known,
            v.age,
            v.waiting,
            v.windows,
            self.away,
            self.end,
            self.fixtures,
            self.rights,
            v.expires,
            other.map_or(0, |j| j.buyer),
            other.map(|j| j.expected()),
            self.wage,
            self.round,
            self.role,
        );
    }

    fn terms(
        day: NaiveDate,
        market: u32,
        n: &TransferNegotiation,
        round: Option<u8>,
        wage: Option<u32>,
    ) -> Self {
        let options = n.staged_stance.map(|s| s.options).unwrap_or_default();
        let offer = &n.current_offer;
        let terms = offer.personal_terms.as_ref();
        let role = terms.and_then(|t| t.playing_time.as_ref());
        let shares = terms.and_then(|t| t.home_share);
        let end = terms.and_then(|t| t.loan_end);
        let result = if n.rejection_reason
            == Some(NegotiationRejectionReason::PlayerRejectedPersonalTerms)
        {
            "refused"
        } else if n.status == NegotiationStatus::Expired {
            "expired"
        } else if !n.status.is_active() {
            "withdrawn"
        } else if matches!(n.phase, NegotiationPhase::MedicalAndFinalization { .. }) {
            "accepted"
        } else {
            "revised"
        };
        let rights = if !n.is_loan {
            "permanent"
        } else if offer.loan_future_fee().is_some_and(|(_, binding)| binding) {
            "binding"
        } else if options.protected(day, end, false) {
            if offer.loan_future_fee().is_some() {
                "optional"
            } else {
                "protected"
            }
        } else {
            "unsecured"
        };
        Self {
            date: day,
            market,
            id: n.id,
            player: n.player_id,
            owner: n.selling_club_id,
            buyer: n.buying_club_id,
            foreign: n.selling_country_id.is_some(),
            loan: n.is_loan,
            stage: "terms",
            result,
            cause: match result {
                "expired" => "ExpiredTerm".into(),
                "withdrawn" => n
                    .rejection_reason
                    .as_ref()
                    .map(|r| format!("{r:?}"))
                    .unwrap_or_else(|| "unknown".into()),
                _ => n
                    .terms_refusal_cause
                    .map_or_else(|| "unknown".into(), |c| format!("{c:?}")),
            },
            options,
            home: if n.is_loan { shares } else { None },
            away: if n.is_loan {
                role.map(|r| r.share)
            } else {
                shares.or_else(|| role.map(|r| r.share))
            },
            end,
            fixtures: terms.and_then(|t| t.loan_expected_fixtures),
            rights,
            wage: wage.or(n.opening_salary),
            round,
            role: format!("{:?}", role.map(|r| r.position)),
        }
    }
}

impl Choices {
    pub fn install() {
        assert!(Decision::install(Self::record));
    }

    fn record(decision: Decision<'_>) {
        match decision {
            Decision::Negotiation {
                date,
                market,
                talk,
                round,
                previous_wage,
            } => Choice::terms(date, market, talk, round, previous_wage),
            Decision::Approach {
                date,
                market,
                buyer,
                target,
                terms,
                assessment,
            } => Choice {
                date,
                market,
                id: 0,
                player: target.player_id,
                owner: target.club_id,
                buyer,
                foreign: target.country_id != market,
                loan: terms.is_loan,
                stage: "approach",
                result: if assessment.reaches(PursuitAction::Negotiate.needs()) {
                    "passed"
                } else {
                    "blocked"
                },
                cause: assessment
                    .blocking_reason
                    .map_or_else(|| "unknown".into(), |c| format!("{c:?}")),
                options: target.options,
                home: None,
                away: None,
                end: None,
                fixtures: None,
                rights: "unknown",
                wage: None,
                round: None,
                role: "None".into(),
            },
            Decision::Placement(look, inputs, check) => {
                let minutes = inputs.minutes;
                let end = minutes.job.map(|j| j.term.end);
                Choice {
                    date: look.date,
                    market: 0,
                    id: 0,
                    player: look.player,
                    owner: look.parent,
                    buyer: look.borrower,
                    foreign: inputs.foreign,
                    loan: true,
                    stage: "placement",
                    result: if check == LoanCheck::Priced {
                        "passed"
                    } else {
                        "blocked"
                    },
                    cause: format!("{check:?}"),
                    options: inputs.options,
                    home: Some(minutes.home),
                    away: Some(minutes.away),
                    end,
                    fixtures: None,
                    rights: if inputs.options.protected(look.date, end, false) {
                        "protected"
                    } else {
                        "unknown"
                    },
                    wage: None,
                    round: None,
                    role: format!("{:?}", minutes.job.map(|j| j.duty)),
                }
            }
        }
        .print();
    }

    pub fn purchase(&mut self, market: u32, n: &TransferNegotiation, day: NaiveDate) {
        let phase = match n.phase {
            NegotiationPhase::InitialApproach { .. } => "approach",
            NegotiationPhase::ClubNegotiation { .. } => "club",
            NegotiationPhase::PersonalTerms { .. } => "terms",
            NegotiationPhase::MedicalAndFinalization { .. } => "medical",
        };
        let key = (market, n.id);
        if self
            .purchases
            .get(&key)
            .is_some_and(|(s, p)| s == &n.status && *p == phase)
        {
            return;
        }
        self.purchases.insert(key, (n.status.clone(), phase));
        println!(
            "purchase_stage {day} {market} {} {} {} {} {phase} {:?} {:?}",
            n.id, n.player_id, n.selling_club_id, n.buying_club_id, n.status, n.rejection_reason
        );
    }
}
