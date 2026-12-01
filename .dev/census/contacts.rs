use super::clubs::ClubSeasons;
use super::speakers::SpeakerWatch;
use chrono::NaiveDate;
use core::Person;
use core::transfers::deal::pitch::PitchResponse;
use core::transfers::deal::{
    CompletedTransfer, NegotiationPhase, NegotiationRejectionReason, NegotiationStatus,
    TransferNegotiation, TransferType,
};
use core::transfers::market::{TransferListingOrigin, TransferListingStatus, TransferListingType};
use core::{Country, SimulatorData};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub(super) type Invitation = (u32, u32, u32, u32, NaiveDate);
type NegotiationKey = (u32, u32, NaiveDate);
type PreContractKey = (u32, u32, u32, u32, Option<u32>, NaiveDate);
type MoveKey = (u32, u32, u32, bool);

struct Episode {
    player: u32,
    buyer: u32,
    opened: NaiveDate,
    reason: String,
    ground: Option<String>,
    invitation: Option<Invitation>,
    eligible: Option<bool>,
    age: u8,
    prior_spells: Option<usize>,
    refused: bool,
    agreed: bool,
    ended: bool,
    registered: bool,
    reply: Option<PitchResponse>,
    requested_clarity: bool,
}

#[derive(Default)]
struct Counts {
    talks: usize,
    eligible: usize,
    eligibility_unknown: usize,
    pitched: usize,
    refused: usize,
    agreed: usize,
    unresolved: usize,
    registered: usize,
    accepted_pitch: usize,
    declined_pitch: usize,
    ordinary_terms: usize,
    requested_clarity: usize,
}

type ListedKey = (u32, u32, NaiveDate, &'static str);

struct Listed {
    age: Option<u8>,
    completed_spells: Option<usize>,
    talked: bool,
    moved: bool,
}

#[derive(Default)]
pub(super) struct ContactCensus {
    listed: BTreeMap<ListedKey, Listed>,
    current: HashMap<(u32, u32), ListedKey>,
    previous: HashMap<(u32, u32), ListedKey>,
    episodes: BTreeMap<NegotiationKey, Episode>,
    pre_contracts: BTreeMap<PreContractKey, Episode>,
    pre_contract_cursors: HashMap<u32, usize>,
    agreed_pre_contracts: HashMap<MoveKey, PreContractKey>,
    registrations: HashMap<MoveKey, Option<NegotiationKey>>,
    participants: BTreeSet<u32>,
    promises: BTreeMap<(Invitation, NaiveDate, String), (String, String)>,
    speakers: SpeakerWatch,
}

impl ContactCensus {
    pub(super) fn begin_day(&mut self) {
        self.previous = std::mem::take(&mut self.current);
    }

    pub(super) fn listings(&mut self, data: &SimulatorData, country: &Country, date: NaiveDate) {
        for listing in &country.transfer_market.listings {
            if listing.origin == TransferListingOrigin::SyntheticUnsolicited
                || (listing.listed_date != date
                    && !matches!(
                        listing.status,
                        TransferListingStatus::Available | TransferListingStatus::InNegotiation
                    ))
            {
                continue;
            }
            let kind = match listing.listing_type {
                TransferListingType::Loan => "loan",
                TransferListingType::Transfer => "sale",
                TransferListingType::EndOfContract => "expiring",
            };
            let key = (
                listing.player_id,
                listing.club_id,
                listing.listed_date,
                kind,
            );
            self.current
                .insert((listing.player_id, listing.club_id), key);
            self.listed.entry(key).or_insert_with(|| {
                let p = data.player(listing.player_id);
                Listed {
                    age: p.map(|p| p.age(listing.listed_date)),
                    completed_spells: p.map(|p| p.statistics_history.completed_loans.len()),
                    talked: false,
                    moved: false,
                }
            });
        }
    }

    pub(super) fn moved(&mut self, row: &CompletedTransfer) {
        let (player, owner) = (row.player_id, row.from_club_id);
        if row.reason.key == "pre_contract"
            && let Some(key) =
                self.agreed_pre_contracts
                    .remove(&(player, owner, row.to_club_id, false))
            && let Some(episode) = self.pre_contracts.get_mut(&key)
        {
            episode.registered = true;
        }
        self.registrations.insert(
            (
                player,
                owner,
                row.to_club_id,
                matches!(row.transfer_type, TransferType::Loan(_)),
            ),
            None,
        );
        if let Some(key) = self
            .current
            .get(&(player, owner))
            .or_else(|| self.previous.get(&(player, owner)))
            && let Some(row) = self.listed.get_mut(key)
        {
            row.moved = true;
        }
    }

    pub(super) fn observe(
        &mut self,
        data: &SimulatorData,
        country: &Country,
        n: &TransferNegotiation,
    ) {
        let key = (country.id, n.id, n.created_date);
        let seller = (n.player_id, n.selling_club_id);
        if let Some(listing) = self
            .current
            .get(&seller)
            .or_else(|| self.previous.get(&seller))
            && listing.2 <= n.created_date
            && let Some(row) = self.listed.get_mut(listing)
        {
            row.talked = true;
        }
        let view = self.episodes.entry(key).or_insert_with(|| Episode {
            player: n.player_id,
            buyer: n.buying_club_id,
            opened: n.created_date,
            reason: n.reason.key.clone(),
            ground: None,
            invitation: None,
            eligible: None,
            age: n.player_age,
            prior_spells: data
                .player(n.player_id)
                .map(|p| p.statistics_history.completed_loans.len()),
            agreed: false,
            refused: false,
            ended: false,
            registered: false,
            reply: None,
            requested_clarity: false,
        });
        for terms in std::iter::once(&n.current_offer)
            .chain(n.counter_offers.iter().rev())
            .filter_map(|offer| offer.personal_terms.as_ref())
        {
            if let Some(eligible) = terms.pitch_eligible {
                view.eligible = Some(eligible || view.eligible == Some(true));
            }
            if let Some(pitch) = &terms.pitch
                && view.ground.is_none()
            {
                let ground = format!("{:?}", pitch.ground);
                println!(
                    "pathway recruitment-contact opened={} country={} negotiation={} player={} buyer={} manager={} opening={} on={} until={} ground={ground} claim={:?} importance={} credibility={} affinity={}",
                    n.created_date,
                    country.id,
                    n.id,
                    n.player_id,
                    n.buying_club_id,
                    pitch.manager_id,
                    pitch.opening_id,
                    pitch.proposed_on,
                    pitch.until,
                    pitch.claim,
                    pitch.importance,
                    pitch.credibility,
                    pitch.affinity
                );
                self.participants.insert(n.player_id);
                let invitation = (
                    pitch.player_id,
                    pitch.manager_id,
                    pitch.club_id,
                    pitch.opening_id,
                    pitch.proposed_on,
                );
                self.speakers.record(pitch.club_id, pitch.manager_id);
                view.invitation = Some(invitation);
                view.ground = Some(ground);
            }
        }
        view.refused |= matches!(
            n.rejection_reason,
            Some(
                NegotiationRejectionReason::PlayerRejectedPersonalTerms
                    | NegotiationRejectionReason::SalaryDemandsUnmet
            )
        );
        view.agreed |= matches!(n.phase, NegotiationPhase::MedicalAndFinalization { .. })
            || n.status == NegotiationStatus::Accepted;
        view.ended |= matches!(
            n.status,
            NegotiationStatus::Accepted | NegotiationStatus::Expired | NegotiationStatus::Rejected
        );
        view.reply = n.pitch_replies.last().map(|r| r.response).or(view.reply);
        view.requested_clarity |= n
            .pitch_replies
            .iter()
            .any(|r| r.response == PitchResponse::RequestedClarity);
        if n.status == NegotiationStatus::Accepted
            && let Some(chosen) = self.registrations.get_mut(&(
                n.player_id,
                n.selling_club_id,
                n.buying_club_id,
                n.is_loan,
            ))
            && chosen.is_none_or(|prior| prior.2 < n.created_date)
        {
            *chosen = Some(key);
        }
    }

    pub(super) fn observe_promises(&mut self, data: &SimulatorData, date: NaiveDate) {
        self.speakers.observe(data, date);
        for (_, key) in self.registrations.drain() {
            if let Some(episode) = key.and_then(|k| self.episodes.get_mut(&k)) {
                episode.registered = true;
            }
        }
        for &id in &self.participants {
            let Some(p) = data.player(id) else { continue };
            for pledge in &p.decision_history.recruitment_pledges {
                let pitch = &pledge.pitch;
                let invitation = (
                    id,
                    pitch.manager_id,
                    pitch.club_id,
                    pitch.opening_id,
                    pitch.proposed_on,
                );
                let key = (invitation, pledge.signed_on, format!("{:?}", pitch.claim));
                if pledge.outcome.is_none() || pledge.reviewed_on == Some(date) {
                    let place = data.player_with_team(id).map(|(_, t)| (t.club_id, t.id));
                    self.speakers.pledge(
                        invitation,
                        pledge.signed_on,
                        date,
                        place,
                        pledge.outcome.is_some(),
                    );
                }
                let status = pledge
                    .outcome
                    .as_ref()
                    .map_or_else(|| "Unresolved".to_owned(), |o| format!("{o:?}"));
                let row = (format!("{:?}", pitch.ground), status);
                if self.promises.get(&key) != Some(&row) {
                    println!(
                        "pathway promise player={id} manager={} club={} opening={} proposed={} signed={} reviewed={:?} ground={} outcome={}",
                        pitch.manager_id,
                        pitch.club_id,
                        pitch.opening_id,
                        pitch.proposed_on,
                        pledge.signed_on,
                        pledge.reviewed_on,
                        row.0,
                        row.1
                    );
                    self.promises.insert(key, row);
                }
            }
        }
    }

    pub(super) fn pre_contract_contacts(&mut self, data: &SimulatorData, country: &Country) {
        let contacts = &country.transfer_market.pre_contract_contacts;
        let previous = self
            .pre_contract_cursors
            .insert(country.id, contacts.len())
            .unwrap_or(0);
        let first = if previous <= contacts.len() {
            previous
        } else {
            0
        };
        for offer in &contacts[first..] {
            let key = (
                country.id,
                offer.from_club_id,
                offer.to_club_id,
                offer.player_id,
                offer.opening_id,
                offer.proposed_on,
            );
            if self.pre_contracts.contains_key(&key) {
                continue;
            }
            let player = data.player(offer.player_id);
            let invitation = offer.pitch.map(|p| {
                (
                    offer.player_id,
                    p.manager_id,
                    p.club_id,
                    p.opening_id,
                    p.proposed_on,
                )
            });
            if let Some(id) = invitation {
                self.participants.insert(offer.player_id);
                self.speakers.record(id.2, id.1);
            }
            if let Some(pitch) = &offer.pitch {
                println!(
                    "pathway recruitment-contact route=pre_contract opened={} country={} player={} buyer={} manager={} opening={} until={} ground={:?} claim={:?} importance={} credibility={} affinity={} reply={:?}",
                    offer.proposed_on,
                    country.id,
                    offer.player_id,
                    offer.to_club_id,
                    pitch.manager_id,
                    pitch.opening_id,
                    pitch.until,
                    pitch.ground,
                    pitch.claim,
                    pitch.importance,
                    pitch.credibility,
                    pitch.affinity,
                    offer.response
                );
            }
            if let Some(listing) = self
                .current
                .get(&(offer.player_id, offer.from_club_id))
                .or_else(|| self.previous.get(&(offer.player_id, offer.from_club_id)))
                && listing.2 <= offer.proposed_on
                && let Some(row) = self.listed.get_mut(listing)
            {
                row.talked = true;
            }
            if offer.agreed {
                self.agreed_pre_contracts.insert(
                    (offer.player_id, offer.from_club_id, offer.to_club_id, false),
                    key,
                );
            }
            self.pre_contracts.insert(
                key,
                Episode {
                    player: offer.player_id,
                    buyer: offer.to_club_id,
                    opened: offer.proposed_on,
                    reason: "pre_contract".to_owned(),
                    ground: offer.pitch.map(|p| format!("{:?}", p.ground)),
                    invitation,
                    eligible: Some(offer.pitch_eligible),
                    age: offer.player_age,
                    prior_spells: player.map(|p| p.statistics_history.completed_loans.len()),
                    refused: !offer.agreed,
                    agreed: offer.agreed,
                    ended: true,
                    registered: false,
                    reply: offer.response,
                    requested_clarity: offer.response == Some(PitchResponse::RequestedClarity),
                },
            );
        }
    }

    pub(super) fn report(&self, clubs: &ClubSeasons) {
        self.speakers.report();
        let mut listed = BTreeMap::<_, (usize, usize, usize)>::new();
        for (key, row) in &self.listed {
            let cell = listed
                .entry((key.3, row.age, row.completed_spells.map(|n| n.min(3))))
                .or_default();
            cell.0 += 1;
            cell.1 += usize::from(row.talked);
            cell.2 += usize::from(row.moved);
        }
        for ((kind, age, prior), (population, talked, moved)) in listed {
            println!(
                "pathway listed-candidates kind={kind} age={age:?} prior_completed_loans_capped_at_three={prior:?} listed={population} reached_negotiation={talked} moved={moved}"
            );
        }
        let mut cells: BTreeMap<_, Counts> = BTreeMap::new();
        let mut accepted = HashSet::new();
        let mut approached = HashSet::new();
        let episodes = || self.episodes.values().chain(self.pre_contracts.values());
        for e in episodes() {
            let age = match e.age {
                0 => "unknown".to_owned(),
                17..=36 => e.age.to_string(),
                1..=16 => "under17".to_owned(),
                _ => "37plus".to_owned(),
            };
            let repeats = match e.prior_spells {
                Some(0) => "none",
                Some(1) => "one",
                Some(2) => "two",
                Some(_) => "three_plus",
                None => "unknown",
            };
            let ground = e.ground.as_deref().unwrap_or("ordinary");
            let cell = cells
                .entry((
                    ground,
                    e.reason.as_str(),
                    clubs.context(e.buyer, e.opened),
                    age,
                    repeats,
                ))
                .or_default();
            cell.talks += 1;
            cell.eligible += usize::from(e.eligible == Some(true));
            cell.eligibility_unknown += usize::from(e.eligible.is_none());
            cell.pitched += usize::from(e.ground.is_some());
            cell.refused += usize::from(e.refused);
            cell.agreed += usize::from(e.agreed);
            cell.unresolved += usize::from(!e.ended && !e.agreed);
            cell.registered += usize::from(e.registered);
            cell.accepted_pitch += usize::from(e.reply == Some(PitchResponse::Accepted));
            cell.declined_pitch += usize::from(e.reply == Some(PitchResponse::Declined));
            cell.ordinary_terms += usize::from(e.reply == Some(PitchResponse::OrdinaryTerms));
            cell.requested_clarity += usize::from(e.requested_clarity);
            if let Some(invitation) = e.invitation {
                approached.insert(invitation);
                if e.reply == Some(PitchResponse::Accepted) {
                    accepted.insert(invitation);
                }
                println!(
                    "pathway pitch-outcome player={} club={} opened={} ordinary_reason={} motive={ground} player_refused={} personal_terms_accepted={} pitch_reply={:?} requested_clarity={} registered={} resolved={}",
                    e.player,
                    e.buyer,
                    e.opened,
                    e.reason,
                    e.refused,
                    e.agreed,
                    e.reply,
                    e.requested_clarity,
                    e.registered,
                    e.ended
                );
            }
        }
        for ((ground, reason, context, age, prior), c) in cells {
            println!(
                "pathway approaches ground={ground} reason={reason} context={context} age={age} prior_loans={prior} negotiations={} eligible={} eligibility_unknown={} pitched={} player_refused={} accepted_terms={} unresolved={} registered={} accepted_pitch={} declined_pitch={} ordinary_terms={} requested_clarity={}",
                c.talks,
                c.eligible,
                c.eligibility_unknown,
                c.pitched,
                c.refused,
                c.agreed,
                c.unresolved,
                c.registered,
                c.accepted_pitch,
                c.declined_pitch,
                c.ordinary_terms,
                c.requested_clarity
            );
        }
        let mut outcomes = BTreeMap::new();
        let mut totals = BTreeMap::from([
            ("Kept", 0usize),
            ("Missed", 0),
            ("Withdrawn", 0),
            ("Renegotiated", 0),
            ("Unobservable", 0),
            ("Unresolved", 0),
        ]);
        for ((invitation, _, _), (ground, status)) in &self.promises {
            let context = clubs.context(invitation.2, invitation.4);
            *outcomes.entry((ground, context, status)).or_insert(0usize) += 1;
            *totals.entry(status.as_str()).or_default() += 1;
        }
        let recorded: HashSet<_> = self.promises.keys().map(|(p, _, _)| *p).collect();
        for ((ground, context, status), count) in outcomes {
            println!(
                "pathway promise-outcomes ground={ground} context={context} outcome={status} count={count} recorded_pledges={}",
                self.promises.len()
            );
        }
        for (status, count) in totals {
            println!(
                "pathway all-promise-outcomes outcome={status} count={count} recorded_pledges={}",
                self.promises.len()
            );
        }
        println!(
            "pathway contact-denominators negotiations={} pitched_talks={} unique_invitations={} accepted_pitches={} recorded_pledges={} accepted_without_record={} market_negotiations={} pre_contract_approaches={} ordinary_talks={} eligible_talks={} eligibility_unknown={} registered_after_invitation={}",
            self.episodes.len() + self.pre_contracts.len(),
            episodes().filter(|e| e.ground.is_some()).count(),
            approached.len(),
            accepted.len(),
            self.promises.len(),
            accepted.difference(&recorded).count(),
            self.episodes.len(),
            self.pre_contracts.len(),
            episodes().filter(|e| e.ground.is_none()).count(),
            episodes().filter(|e| e.eligible == Some(true)).count(),
            episodes().filter(|e| e.eligible.is_none()).count(),
            episodes()
                .filter(|e| e.ground.is_some() && e.registered)
                .count()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::league::LeagueCollection;
    use core::shared::{Currency, CurrencyValue};
    use core::transfers::deal::pitch::{PitchClaim, PitchGround, PitchReply, RecruitmentPitch};
    use core::transfers::deal::{PersonalTermsOffer, TransferOffer};
    use core::transfers::market::PreContractContact;
    use core::{GlobalCompetitions, PlayerPositionType};

    struct Fixture;

    impl Fixture {
        fn world() -> (NaiveDate, SimulatorData, Country) {
            let date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
            let data = SimulatorData::new(
                date.and_hms_opt(12, 0, 0).unwrap(),
                Vec::new(),
                GlobalCompetitions::new(Vec::new()),
            );
            let country = Country::builder()
                .id(1)
                .code("CC".into())
                .slug("cc".into())
                .name("Test".into())
                .continent_id(1)
                .clubs(Vec::new())
                .leagues(LeagueCollection::new(Vec::new()))
                .build()
                .unwrap();
            (date, data, country)
        }
    }

    #[test]
    fn a_counter_and_then_a_player_refusal_keep_one_attributed_episode() {
        let (date, data, country) = Fixture::world();
        let offer = TransferOffer {
            personal_terms: Some(PersonalTermsOffer {
                pitch_eligible: Some(true),
                pitch: Some(RecruitmentPitch {
                    manager_id: 9,
                    club_id: 34,
                    team_id: 34,
                    player_id: 99,
                    opening_id: 4,
                    coaching: None,
                    proposed_on: date,
                    until: date,
                    ground: PitchGround::Reunion,
                    claim: PitchClaim::Compete(PlayerPositionType::Striker),
                    importance: 0.8,
                    credibility: 0.7,
                    affinity: 0.9,
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let pitch = offer.personal_terms.as_ref().unwrap().pitch.unwrap();
        let mut n = TransferNegotiation::new(8, 99, 0, 12, 34, offer, date, 0.3, 0.5, 26, 0.5);
        n.counter_offer(TransferOffer::default());
        n.pitch_replies.push(PitchReply {
            pitch,
            response: PitchResponse::RequestedClarity,
            date,
        });
        let mut census = ContactCensus::default();
        census.observe(&data, &country, &n);
        n.reject_with_reason(NegotiationRejectionReason::PlayerRejectedPersonalTerms);
        n.pitch_replies.push(PitchReply {
            pitch,
            response: PitchResponse::Declined,
            date,
        });
        census.observe(&data, &country, &n);
        let row = &census.episodes[&(1, 8, date)];
        assert_eq!(census.episodes.len(), 1);
        assert_eq!(row.ground.as_deref(), Some("Reunion"));
        assert_eq!(row.eligible, Some(true));
        assert_eq!(row.prior_spells, None);
        assert_eq!(row.reply, Some(PitchResponse::Declined));
        assert!(row.refused && row.requested_clarity && !row.agreed && !row.registered);
    }

    #[test]
    fn direct_precontract_counts_once_and_registers_on_the_actual_bosman_move() {
        let (date, data, mut country) = Fixture::world();
        country
            .transfer_market
            .pre_contract_contacts
            .push(PreContractContact {
                player_id: 99,
                from_club_id: 12,
                to_club_id: 34,
                player_age: 28,
                proposed_on: date,
                opening_id: Some(4),
                pitch_eligible: true,
                pitch: None,
                response: None,
                agreed: true,
                annual_wage: 200_000,
                promised_role: None,
            });
        let mut census = ContactCensus::default();
        census.pre_contract_contacts(&data, &country);
        census.pre_contract_contacts(&data, &country);
        assert_eq!(census.pre_contracts.len(), 1);
        let key = (country.id, 12, 34, 99, Some(4), date);
        let row = &census.pre_contracts[&key];
        assert!(row.agreed && !row.registered && row.ground.is_none());
        assert_eq!(row.eligible, Some(true));
        let mut arrival = CompletedTransfer::new(
            99,
            String::new(),
            12,
            1,
            String::new(),
            34,
            String::new(),
            date.succ_opt().unwrap(),
            CurrencyValue::new(0.0, Currency::Usd),
            TransferType::Free,
        );
        arrival.reason.key = "pre_contract".to_owned();
        census.moved(&arrival);
        assert!(census.pre_contracts[&key].registered);
    }
}
