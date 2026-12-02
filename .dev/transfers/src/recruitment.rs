use chrono::NaiveDate;
use core::transfers::deal::{NegotiationPhase, NegotiationStatus};
use core::transfers::pipeline::ShortlistCandidateStatus;
use core::{Country, SimulatorData};
use database::DatabaseEntity;
use std::collections::HashMap;

type Place = (u32, u32, u32);
type ListState = (ShortlistCandidateStatus, bool, &'static str);

#[derive(Default)]
pub(super) struct RecruitmentCensus {
    lists: HashMap<Place, ListState>,
    talks: HashMap<(u32, u32, NaiveDate), (&'static str, u8, NegotiationStatus)>,
}

impl RecruitmentCensus {
    pub fn at_opening(data: &SimulatorData, db: &DatabaseEntity) -> Self {
        if let Some(odb) = &db.players_odb {
            for record in odb.records() {
                log::debug!(target: "recruitment_census",
                    "import player={} owner={} birth={} expiry={:?} borrower={:?} due={:?}",
                    record.id, record.club_id, record.birth_date,
                    record.contract.as_ref().map(|c| c.expiration),
                    record.loan.as_ref().map(|l| l.to_club_id),
                    record.loan.as_ref().map(|l| l.expiration));
            }
        }
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            for club in &country.clubs {
                log::debug!(target: "recruitment_census",
                    "association club={} country={} code={}", club.id, country.id, country.code);
                for p in club.teams.iter().flat_map(|t| t.players.iter()) {
                    log::debug!(target: "recruitment_census",
                        "opening_player player={} club={} expiry={:?} parent={:?} due={:?}",
                        p.id, club.id, p.contract.as_ref().map(|c| c.expiration),
                        p.contract_loan.as_ref().and_then(|l| l.loan_from_club_id),
                        p.contract_loan.as_ref().map(|l| l.expiration));
                }
            }
        }
        Self::default()
    }

    pub fn observe(&mut self, data: &SimulatorData, day: NaiveDate) {
        let mut current = HashMap::with_capacity(self.lists.len());
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            self.negotiations(country, day);
            for club in &country.clubs {
                let plan = &club.transfer_plan;
                for list in &plan.shortlists {
                    let request = list.transfer_request_id;
                    let reason = plan
                        .transfer_requests
                        .iter()
                        .find(|r| r.id == request)
                        .map_or("unknown", |r| r.reason.as_signing_reason_key());
                    for (i, candidate) in list.candidates.iter().enumerate() {
                        let key = (club.id, request, candidate.player_id);
                        let state = (
                            candidate.status.clone(),
                            i == list.current_pursuit_index,
                            reason,
                        );
                        if self.lists.remove(&key).as_ref() != Some(&state) {
                            log::debug!(target: "recruitment_census",
                                "shortlist day={day} buyer={} player={} request={request} decision={:?} current={} reason={reason}",
                                club.id, candidate.player_id, state.0, state.1);
                        }
                        current.insert(key, state);
                    }
                }
            }
        }
        for &(buyer, request, player) in self.lists.keys() {
            log::debug!(target: "recruitment_census",
                "shortlist day={day} buyer={buyer} player={player} request={request} decision=closed");
        }
        self.lists = current;
    }

    fn negotiations(&mut self, country: &Country, day: NaiveDate) {
        for n in country.transfer_market.negotiations.values() {
            let (phase, round) = match n.phase {
                NegotiationPhase::InitialApproach { .. } => ("approach", 0),
                NegotiationPhase::ClubNegotiation { round, .. } => ("fee", round),
                NegotiationPhase::PersonalTerms { round, .. } => ("terms", round),
                NegotiationPhase::MedicalAndFinalization { .. } => ("medical", 0),
            };
            let key = (country.id, n.id, n.created_date);
            let state = (phase, round, n.status.clone());
            if self.talks.get(&key) == Some(&state) {
                continue;
            }
            self.talks.insert(key, state);
            log::debug!(target: "recruitment_census",
                "talk day={day} opened={} buyer={} player={} seller={} negotiation={} request={:?} phase={phase} round={round} status={:?} rejection={:?} loan={} reason={}",
                n.created_date, n.buying_club_id, n.player_id, n.selling_club_id,
                n.id, n.shortlist_request_id, n.status, n.rejection_reason, n.is_loan, n.reason.key);
        }
    }
}
