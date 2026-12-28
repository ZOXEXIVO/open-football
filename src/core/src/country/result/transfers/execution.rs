#[cfg(test)]
mod careers;
mod delivery;
mod editor;
mod retention;

pub use editor::LoanEditError;

use super::types::DeferredTransfer;
use crate::club::Person;
use crate::club::SquadDepartures;
use crate::club::board::mandate::{MandateExit, ProspectDestination, SigningMandate};
use crate::club::mind::organs::memory::{ActorRef, EpisodeKind};
use crate::club::mind::verdict::MindOption;
use crate::club::player::calculators::WageCalculator;
use crate::club::player::events::types::PlayingSquad;
use crate::club::player::events::{LoanCompletion, TransferCompletion};
use crate::club::player::language::Language;
use crate::club::player::model::player::SellOnObligation;
use crate::club::player::model::registration::EmploymentRules;
use crate::club::staff::SeparationCause;
use crate::club::staff::mind::StaffSubMind;
use crate::club::tick::{DepartedPlayer, DepartureKind};
use crate::league::League;
use crate::transfers::MarketLedgerUpdate;
use crate::transfers::TransferRoutePolicy;
use crate::transfers::TransferWindowManager;
use crate::transfers::deal::negotiation::NegotiationStatus;
#[cfg(test)]
use crate::transfers::deal::offer::PromisedSquadStatus;
use crate::transfers::deal::offer::{PersonalTermsOffer, TransferClause};
use crate::transfers::gate::fit::SquadRegistrationLimits;
use crate::transfers::loan::observation::{
    LoanCheck, LoanCondition, LoanLook, LoanPhase, LoanReview,
};
use crate::transfers::loan::{LoanLength, LoanOpening, LoanPipeline, LoanTerm};
use crate::transfers::market::{ClauseTrigger, TransferMarket};
use crate::transfers::pipeline::LoanOutReason;
use crate::transfers::pipeline::approach::ApproachPass;
use crate::transfers::squad::arrival::{ArrivalProjection, LoanPromise};
use crate::transfers::squad::development::{DevelopmentCapacity, DevelopmentMarket};
use crate::transfers::value::wage::OwnerEnvelopeReservations;
use crate::transfers::view::club::{ClubView, LoanRegistration};
use crate::transfers::view::world::MarketWorld;
use crate::world::SimulatorData;
use crate::{
    ChangeType, Club, ClubDirectionContext, ClubDirectionEvidence, ClubDirectionKind, ClubFinances,
    Country, NewSigningThreatContext, NewSigningThreatReason, Player, PlayerClubContract,
    PlayerFieldPositionGroup, PlayerPlan, PlayerPlanRole, PlayerSquadStatus, RelationshipChange,
    RivalThreatResponse, TeamInfo, TeamType,
};
use chrono::Duration;
use chrono::NaiveDate;
use log::debug;

use std::cell::OnceCell;

/// Stateless helpers for the transfer execution path — roster placement
/// and fee-structure math. Grouped on a unit struct (rather than free
/// functions) so the execution surface reads as one discoverable namespace.
pub(crate) struct TransferExecution;

impl TransferExecution {
    /// History identity of the squad a player physically occupies at
    /// `club_id` — own slug + league for a senior own team (Main/B/Second),
    /// the club's Main-team alias for a Reserve/youth squad (and as the
    /// fallback when the player isn't found on a roster team). Mirrors the
    /// seeder's `team_info_for`, so the spell a loan/transfer departs
    /// matches the one the player's history actually carries.
    ///
    /// Using the club Main team for a B/Second player would mark the wrong
    /// (Main) spell departed and leave the player's real reserve-squad spell
    /// active — the History projection then phantom-drops the genuinely new
    /// club. Core-side mirror of the web layer's `get_source_history_info`.
    fn resolve_history_source_info(
        country: &Country,
        club_id: u32,
        player_id: u32,
    ) -> Option<TeamInfo> {
        let club = country.clubs.iter().find(|c| c.id == club_id)?;
        let target = match club.teams.find_team_with_player(player_id) {
            Some(team) if team.team_type.is_own_team() => team,
            _ => club.first_team()?,
        };
        let (league_name, league_slug) =
            ExecutionLookup::selling_league_labels(country, target.league_id);
        Some(TeamInfo {
            name: target.name.clone(),
            slug: target.slug.clone(),
            reputation: target.reputation.world,
            league_name,
            league_slug,
        })
    }

    /// Add a player to a club's **Main** team. Resolves the main team by
    /// type (the main team is NOT guaranteed to be `teams[0]`); falls back
    /// to the first team only when no Main team exists so a signing is
    /// never silently dropped. Replaces the historical `teams.teams[0]`
    /// inserts, which landed arrivals on whatever squad happened to be
    /// first in the collection.
    pub(crate) fn add_to_main_team(club: &mut Club, player: Player) {
        let idx = club.teams.main_index().unwrap_or(0);
        if let Some(team) = club.teams.teams.get_mut(idx) {
            team.players.add(player);
        }
    }

    /// Install the agreed squad registration and introduce the signing to his senior manager.
    pub(crate) fn register_signing(
        club: &mut Club,
        player: Player,
        terms: Option<&PersonalTermsOffer>,
        date: NaiveDate,
    ) {
        let player_id = player.id;
        let signing_age = player.age(date);
        Self::place_registration(
            club,
            player,
            terms.and_then(PersonalTermsOffer::agreed_youth_team),
            date,
        );
        Self::welcome_signing(club, player_id, signing_age, date);
    }

    fn place_registration(
        club: &mut Club,
        mut player: Player,
        youth: Option<u32>,
        date: NaiveDate,
    ) {
        if let Some(list) = club.domestic_squad.as_ref() {
            list.record_arrival(&mut player, date);
        }
        if !player.is_on_loan()
            && let Some(plan) = &mut player.plan
        {
            let mandate = plan.mandate.for_owner(&club.philosophy);
            if mandate != plan.mandate {
                let shirt = plan.intention.shirt;
                let mut arrival = PlayerPlan::from_mandate(mandate, plan.started);
                arrival.intention.shirt = shirt;
                arrival.owner = Some(club.id);
                *plan = arrival;
            }
        }
        if let Some(index) =
            youth.and_then(|id| ClubView::youth_registration(club, id, player.birth_date, date))
        {
            club.teams.teams[index].players.add(player);
        } else {
            let keeper_loan = player.is_on_loan() && player.positions.is_goalkeeper();
            Self::add_to_main_team(club, player);
            if keeper_loan {
                club.review_keeper_loan(date);
            }
        }
    }

    fn welcome_signing(club: &mut Club, player_id: u32, signing_age: u8, date: NaiveDate) {
        let club_id = club.id;
        let manager_id = club
            .teams
            .main()
            .map(|team| team.staffs.head_coach().id)
            .unwrap_or(0);
        if manager_id == 0 {
            return;
        }

        // Somebody argued for him in a room he was not in, and that man
        // is now his sponsor. It matters later rather than now: a player
        // whose champion is sacked in November loses every assumption
        // underwriting his place, months before the successor has done
        // anything at all. Recorded here because this is the only site
        // that knows both the arrival and the man in the dugout.
        if let Some(signing) = club
            .teams
            .find_team_with_player_mut(player_id)
            .and_then(|team| team.players.find_mut(player_id))
        {
            signing
                .mind
                .professional
                .on_signed_by(ActorRef::staff(manager_id));
        }

        let Some(manager) = club
            .teams
            .main_mut()
            .and_then(|team| team.staffs.head_coach_mut())
        else {
            return;
        };
        if manager.id == 0 {
            return;
        }

        // Every arrival under him is a piece of the squad becoming his,
        // whatever he thought of it.
        manager.mind.ambition.signings = manager.mind.ambition.signings.saturating_add(1);

        // And the working relationship starts here. For most arrivals that
        // is a blank sheet; for the ones he has coached before it is not,
        // and the difference is what the reunion seeder is for.
        let opening = manager.player_joined_at(player_id, club_id, signing_age, date);
        if opening.is_reunion() {
            manager.remember(
                EpisodeKind::ReunitedWithAPlayerIKnow,
                ActorRef::player(player_id),
                date,
                club_id,
            );
        }

        // Whether he *wanted* him is a question only his judgement organ
        // can answer, and only about a player he has already formed a
        // view of. No view, no episode — a manager has no opinion to
        // record about a man he has never watched.
        let verdict = manager
            .mind
            .judgement
            .weigh(MindOption::SignThisPlayer(player_id), &manager.mind.organs);
        if verdict.is_empty() {
            return;
        }
        let kind = if verdict.net() >= 0.0 {
            EpisodeKind::SignedAPlayerIWanted
        } else {
            EpisodeKind::SignedAPlayerIDidNotWant
        };
        manager.remember(kind, ActorRef::player(player_id), date, club_id);
    }

    /// Upfront cash portion of a permanent transfer fee after carving out
    /// any installment tranches. Installments are a *payment structure*,
    /// not an additional surcharge: the headline `fee` is split into an
    /// upfront payment now plus deferred tranches that the daily settlement
    /// walk pays buyer → seller over time. Without this split the buyer
    /// paid the full fee at completion AND the tranches on top (~155% of
    /// the headline) — money creation on every structured deal. Loans (no
    /// installments) return the full fee unchanged.
    fn upfront_fee(transfer: &DeferredTransfer) -> f64 {
        // Loans carry no installments; cross-country deals pay the fee
        // upfront because the daily settlement walk runs on the buyer's
        // country market and can't route a deferred tranche to a foreign
        // seller (mirrors how cross-country sell-ons settle upfront).
        let settles_upfront =
            transfer.is_loan || transfer.selling_country_id != transfer.buying_country_id;
        TransferClause::upfront_after_installments(
            transfer.fee,
            settles_upfront,
            &transfer.offer_clauses,
        )
    }
}

/// Snapshot of a departing player's traits captured BEFORE they leave the
/// selling club. Drives the per-teammate social events (close-friend lost,
/// mentor departed) that fire on the leftover squad.
#[derive(Debug, Clone)]
struct DepartingPlayerInfo {
    id: u32,
    age: u8,
    country_id: u32,
    high_reputation: bool,
}

/// Snapshot of the post-transfer profile of an arriving player. Used by
/// the new-signing-threat pass on the buying club's existing roster so
/// the cross-country and within-country paths share one detection /
/// emit shape.
#[derive(Debug, Clone)]
pub(super) struct ArrivalThreatProfile {
    player_id: u32,
    position_group: PlayerFieldPositionGroup,
    ability: u8,
    age: u8,
    squad_status: PlayerSquadStatus,
    wage: u32,
}

impl ArrivalThreatProfile {
    pub(super) fn from_player(player: &Player, date: NaiveDate) -> Self {
        Self {
            player_id: player.id,
            position_group: player.position().position_group(),
            ability: player.player_attributes.current_ability,
            age: player.age(date),
            squad_status: player
                .contract
                .as_ref()
                .map(|c| c.squad_status.clone())
                .unwrap_or(PlayerSquadStatus::FirstTeamRegular),
            wage: player.contract.as_ref().map(|c| c.salary).unwrap_or(0),
        }
    }
}

/// Dressing-room reaction passes fired around a completed move — the
/// buying squad reads the arrival (threat / investment), the selling
/// squad reads the departure (direction concern). Grouped on a unit
/// struct per project convention.
pub(super) struct SquadReactionPass;

impl SquadReactionPass {
    /// Full dressing-room reception for ANY arrival — permanent buy,
    /// loan-in, or free-agent signing: compatriot integration in both
    /// directions, the direct-competition threat pass, and the
    /// squad-investment signal. The permanent-transfer paths always ran
    /// these; loan-ins and global free-agent signings used to install
    /// the player into a dressing room that never reacted.
    pub(super) fn arrival_reception(
        buying_club: &mut Club,
        player_id: u32,
        arrival_country_id: u32,
        club_country_id: u32,
        club_country_code: &str,
        arrival_threat: &ArrivalThreatProfile,
        fee: f64,
        date: NaiveDate,
    ) {
        // Compatriot pass on the buying club's existing roster: any
        // same-nationality teammate gets the integration boost, and the
        // arrival fires the reverse event when at least one compatriot
        // exists. Domestic moves where everyone shares the local
        // nationality are gated out inside `on_compatriot_joined`.
        let mut compatriot_present = false;
        for team in &mut buying_club.teams.teams {
            for existing in team.players.iter_mut() {
                if existing.id == player_id {
                    continue;
                }
                if existing.country_id != arrival_country_id {
                    continue;
                }
                compatriot_present = true;
                let lacks_lang = !Self::speaks_local_language(existing, club_country_code);
                existing.on_compatriot_joined(player_id, club_country_id, lacks_lang);
            }
        }
        if compatriot_present {
            let mut a_compatriot_id: Option<u32> = None;
            for team in &buying_club.teams.teams {
                if let Some(found) = team
                    .players
                    .players
                    .iter()
                    .find(|p| p.id != player_id && p.country_id == arrival_country_id)
                {
                    a_compatriot_id = Some(found.id);
                    break;
                }
            }
            if let Some(compatriot_id) = a_compatriot_id {
                for team in &mut buying_club.teams.teams {
                    if let Some(arrival) = team.players.iter_mut().find(|p| p.id == player_id) {
                        let lacks_lang = !Self::speaks_local_language(arrival, club_country_code);
                        arrival.on_compatriot_joined(compatriot_id, club_country_id, lacks_lang);
                        break;
                    }
                }
            }
        }

        Self::new_signing_threats(buying_club, arrival_threat, date);
        Self::squad_investment_signal(buying_club, arrival_threat, fee);
    }
    /// Walk the buying club's roster and fire `ThreatenedByNewSigning` for
    /// every same-position existing player who reads the new arrival as
    /// direct competition. Gated to avoid noise — only same positional
    /// group AND at least one sharp threat axis (status overlap, ability
    /// bump, wage shock, fringe status) qualifies.
    fn new_signing_threats(
        buying_club: &mut Club,
        arrival: &ArrivalThreatProfile,
        date: NaiveDate,
    ) {
        let club_id = buying_club.id;
        let signed_by = buying_club
            .teams
            .main()
            .map(|t| t.staffs.head_coach().id)
            .unwrap_or(0);
        for team in &mut buying_club.teams.teams {
            for existing in team.players.iter_mut() {
                if existing.id == arrival.player_id {
                    continue;
                }
                let existing_group = existing.position().position_group();
                if existing_group != arrival.position_group {
                    continue;
                }
                let existing_status = existing
                    .contract
                    .as_ref()
                    .map(|c| c.squad_status.clone())
                    .unwrap_or(PlayerSquadStatus::FirstTeamRegular);
                let existing_age = existing.age(date);
                let existing_ability = existing.player_attributes.current_ability;
                let existing_wage = existing.contract.as_ref().map(|c| c.salary).unwrap_or(0);

                let mut reasons: Vec<NewSigningThreatReason> = Vec::new();
                reasons.push(NewSigningThreatReason::SamePosition);
                if existing_status == arrival.squad_status {
                    reasons.push(NewSigningThreatReason::SimilarSquadStatus);
                }
                if arrival.ability as i32 >= existing_ability as i32 + 8 {
                    reasons.push(NewSigningThreatReason::HigherAbility);
                }
                if existing_wage > 0 && arrival.wage as f32 >= (existing_wage as f32) * 1.40 {
                    reasons.push(NewSigningThreatReason::LargerWageDeal);
                }
                if arrival.age + 3 <= existing_age {
                    reasons.push(NewSigningThreatReason::YoungerAndHighPotential);
                }
                if matches!(
                    existing_status,
                    PlayerSquadStatus::FirstTeamSquadRotation
                        | PlayerSquadStatus::MainBackupPlayer
                        | PlayerSquadStatus::DecentYoungster
                ) {
                    reasons.push(NewSigningThreatReason::AlreadyFringe);
                }

                let sharp = reasons.iter().any(|r| {
                    matches!(
                        r,
                        NewSigningThreatReason::SimilarSquadStatus
                            | NewSigningThreatReason::HigherAbility
                            | NewSigningThreatReason::LargerWageDeal
                            | NewSigningThreatReason::YoungerAndHighPotential
                            | NewSigningThreatReason::AlreadyFringe
                    )
                });
                if !sharp {
                    continue;
                }
                let primary = reasons
                    .iter()
                    .find(|r| !matches!(r, NewSigningThreatReason::SamePosition))
                    .copied()
                    .unwrap_or(NewSigningThreatReason::SamePosition);
                let mut ctx = NewSigningThreatContext::new(arrival.player_id, primary)
                    .with_player_status(existing_status.clone())
                    .with_rival_status(arrival.squad_status.clone())
                    .with_player_age(existing_age)
                    .with_rival_age(arrival.age);
                for r in reasons.iter().skip(1) {
                    ctx = ctx.with_reason(*r);
                }
                // A professional veteran meets his young replacement with a
                // mentorship bond instead of a grievance — warm the relation
                // toward the arrival so the adaptation mentor axis picks it up.
                let response = existing.on_new_signing_threat(ctx);

                // The manager has bought a man for his shirt. Filed
                // against the *coach*, not the club and not the arrival:
                // a player blames the man who decided he needed
                // replacing, and it is that standing account a change of
                // manager later wipes clean.
                if signed_by != 0 {
                    let mctx = existing.mind_context(date, Some(club_id));
                    existing.mind.remember(
                        EpisodeKind::ManagerSignedARival,
                        ActorRef::staff(signed_by),
                        &mctx,
                    );
                }

                // A professional veteran meets his young replacement with a
                // mentorship bond instead of a grievance — warm the relation
                // toward the arrival so the adaptation mentor axis picks it up.
                if response == RivalThreatResponse::Mentoring {
                    existing.relations.update_player_relationship(
                        arrival.player_id,
                        RelationshipChange::positive(ChangeType::MentorshipBond, 0.4),
                        date,
                    );
                    // And the boy remembers who helped him — the
                    // generational loop the succession fork depends on.
                    // Recorded on the older man's side as the choice he
                    // made; the arrival's side is filed below.
                    let mctx = existing.mind_context(date, Some(club_id));
                    existing.mind.remember(
                        EpisodeKind::MentorSupport,
                        ActorRef::player(arrival.player_id),
                        &mctx,
                    );
                }
            }
        }
    }

    /// Fire `EncouragedBySquadInvestment` on ambitious / senior teammates
    /// after a high-quality arrival. Treats CA ≥ 145 or a club-record fee
    /// as "meaningful" enough to count — a fringe depth signing doesn't
    /// fire the row. Cooldown on the emit path keeps the same window from
    /// double-firing if several quality arrivals land in a few days.
    fn squad_investment_signal(buying_club: &mut Club, arrival: &ArrivalThreatProfile, fee: f64) {
        let meaningful = arrival.ability >= 145 || fee >= 30_000_000.0;
        if !meaningful {
            return;
        }
        let evidence = if fee >= 50_000_000.0 {
            ClubDirectionEvidence::BoardInvestmentVisible
        } else {
            ClubDirectionEvidence::MeaningfulSigningArrived
        };
        for team in &mut buying_club.teams.teams {
            for existing in team.players.iter_mut() {
                if existing.id == arrival.player_id {
                    continue;
                }
                // Filter to players who actually care about squad direction
                // — ambitious or senior pros. Bench fillers don't read the
                // window like a Key Player does.
                let status = existing
                    .contract
                    .as_ref()
                    .map(|c| c.squad_status.clone())
                    .unwrap_or(PlayerSquadStatus::FirstTeamRegular);
                let cares = existing.attributes.ambition >= 14.0
                    || matches!(
                        status,
                        PlayerSquadStatus::KeyPlayer | PlayerSquadStatus::FirstTeamRegular
                    );
                if !cares {
                    continue;
                }
                let mut ctx = ClubDirectionContext::new(ClubDirectionKind::Encouragement)
                    .with_focal_player(arrival.player_id)
                    .with_evidence(evidence);
                if existing.attributes.ambition >= 15.0 {
                    ctx = ctx.with_evidence(ClubDirectionEvidence::HighAmbition);
                }
                if matches!(status, PlayerSquadStatus::KeyPlayer) {
                    ctx = ctx.with_evidence(ClubDirectionEvidence::HighInfluence);
                }
                existing.on_club_direction_encouragement(ctx);
            }
        }
    }

    /// True if the country's primary language(s) are met at functional fluency
    /// (proficiency >= 70). Used to gate CompatriotJoined: an integration boost
    /// from a same-nationality teammate matters most when the new arrival is
    /// linguistically isolated.
    fn speaks_local_language(player: &Player, country_code: &str) -> bool {
        let langs = Language::from_country_code(country_code);
        if langs.is_empty() {
            return true;
        }
        langs.iter().any(|l| {
            player
                .languages
                .iter()
                .any(|pl| pl.language == *l && (pl.is_native || pl.proficiency >= 70))
        })
    }
}

/// Moving a player, once both sides have agreed.
///
/// One executor per product — [`Self::permanent`] and [`Self::loan`] —
/// each generic over
/// [`MarketWorld`](crate::transfers::view::world::MarketWorld), so the
/// same code runs whether the caller holds one country (Phase A) or the
/// whole world (Phase C) — one executor per product, so the two reaches
/// cannot drift.
pub struct TransferExecutor;

#[derive(Clone, Copy)]
struct Registration<'a> {
    transfer: &'a DeferredTransfer,
    squad: PlayingSquad,
    in_place: Option<u32>,
}

impl<'a> Registration<'a> {
    fn arrival(transfer: &'a DeferredTransfer) -> Self {
        Self {
            transfer,
            squad: PlayingSquad::Joining,
            in_place: None,
        }
    }

    fn loan_back(transfer: &'a DeferredTransfer) -> Self {
        Self {
            transfer,
            squad: PlayingSquad::Continuing,
            in_place: None,
        }
    }

    fn place(self, club: &mut Club, player: Player, country_code: &str, date: NaiveDate) {
        let deal = self.transfer;
        let nationality = player.country_id;
        let threat = (self.squad == PlayingSquad::Joining)
            .then(|| ArrivalThreatProfile::from_player(&player, date));
        if self.squad == PlayingSquad::Joining {
            TransferExecution::register_signing(club, player, deal.personal_terms.as_ref(), date);
        } else if let Some(team) = self.in_place.and_then(|id| club.teams.find_mut(id)) {
            team.players.add(player);
        } else {
            TransferExecution::place_registration(club, player, None, date);
        }
        MarketLedgerUpdate::on_signing(
            club,
            deal.buying_country_id,
            deal.selling_country_id,
            nationality,
            date,
        );
        if let Some(threat) = threat {
            SquadReactionPass::arrival_reception(
                club,
                deal.player_id,
                nationality,
                deal.buying_country_id,
                country_code,
                &threat,
                if deal.is_loan { 0.0 } else { deal.fee },
                date,
            );
        }
    }
}

/// Newly failed registrations to compensate, the players who moved, and
/// which purchases need a development review after the interest sweep.
#[derive(Default)]
pub(crate) struct TransferMoves {
    pub(crate) failed: Vec<usize>,
    pub(crate) moved: Vec<u32>,
    pathways: Vec<(usize, u8)>,
}

impl TransferMoves {
    pub(super) fn needs_settlement(&self) -> bool {
        !self.pathways.is_empty() || !self.failed.is_empty()
    }
}

struct CrossCountryLoan {
    opening: LoanOpening,
    player: Player,
    from_info: TeamInfo,
    history_source_info: Option<TeamInfo>,
    term: LoanTerm,
    parent_league_reputation: u16,
    parent_team_id: u32,
    loan_fee: f64,
    buying_club_index: usize,
}

impl TransferExecutor {
    pub(super) fn claim_registration(
        data: &mut SimulatorData,
        country_id: u32,
        buyer: u32,
        player: u32,
        id: u32,
    ) -> bool {
        let Some(country) = data.country_mut(country_id) else {
            return false;
        };
        let Some(talk) = country.transfer_market.negotiations.get_mut(&id) else {
            return false;
        };
        if talk.player_id != player
            || talk.buying_club_id != buyer
            || talk.status != NegotiationStatus::Accepted
        {
            return false;
        }
        let Some(upfront) = talk.registration_fee.take() else {
            return false;
        };
        if let Some(club) = country.clubs.iter_mut().find(|c| c.id == buyer) {
            club.finance.refund_transfer_budget(upfront);
            club.transfer_plan.reserved = (club.transfer_plan.reserved - upfront).max(0.0);
        }
        true
    }

    /// Unified transfer execution — handles both domestic and cross-country.
    /// When selling_country_id == buying_country_id it's domestic (single country).
    /// When different, the player moves between countries.
    /// Returns true if the player was successfully placed at the buying club.
    fn move_player(data: &mut SimulatorData, transfer: &DeferredTransfer, date: NaiveDate) -> bool {
        let player_id = transfer.player_id;
        let selling_country_id = transfer.selling_country_id;
        let selling_club_id = transfer.selling_club_id;
        let buying_country_id = transfer.buying_country_id;
        let buying_club_id = transfer.buying_club_id;
        let is_loan = transfer.is_loan;

        // Safety: never transfer/loan a player to their own club
        if selling_club_id == buying_club_id {
            debug!(
                "Blocked self-transfer: club {} tried to {} player {} to itself",
                selling_club_id,
                if is_loan { "loan" } else { "transfer" },
                player_id
            );
            return false;
        }

        // Safety: can't loan a player who is already on loan
        if is_loan {
            // An earlier delivery in the same drain can have taken this shirt
            // since medical clearance. The buyer's own hold has been released.
            if let Some(reason) = Self::loan_obstacle(data, transfer, date) {
                Self::record_loan_obstacle(transfer, date, reason);
                return false;
            }
            let already_on_loan = data
                .player(player_id)
                .map(|p| p.is_on_loan())
                .unwrap_or(false);
            if already_on_loan {
                debug!("Blocked re-loan: player {} is already on loan", player_id);
                return false;
            }
        }

        // Country-pair route policy: this is the final chokepoint every AI
        // and stale-negotiation path flows through, so a closed route
        // (Russia ↔ Ukraine from 2022-02-24 onwards) is refused here even
        // if a prior gate let the transfer reach DeferredTransfer staging.
        // Domestic moves resolve into the same code path with
        // `selling_country_id == buying_country_id`, but the route policy
        // is symmetric and only matches cross-country pairs, so the
        // domestic case is automatically inert.
        if selling_country_id != buying_country_id {
            let selling_country_code = data
                .country(selling_country_id)
                .map(|c| c.code.clone())
                .unwrap_or_default();
            let buying_country_code = data
                .country(buying_country_id)
                .map(|c| c.code.clone())
                .unwrap_or_default();
            if !selling_country_code.is_empty()
                && !buying_country_code.is_empty()
                && TransferRoutePolicy::is_blocked(
                    &selling_country_code,
                    &buying_country_code,
                    date,
                )
            {
                debug!(
                    "Blocked by country-pair route policy: player {} from country {} ({}) to country {} ({}) on {} (is_loan={})",
                    player_id,
                    selling_country_id,
                    selling_country_code,
                    buying_country_id,
                    buying_country_code,
                    date,
                    is_loan
                );
                return false;
            }
        }
        // One executor per product, whatever the reach: this function
        // holds `&mut SimulatorData` on both branches, so a domestic
        // fork would buy nothing but drift.
        //
        // Both executors test first and touch nothing until the answer
        // is yes — remove the player, credit the seller and fire the
        // leaving squad's reactions before knowing the buyer can take
        // him, and a rollback leaves the dressing room having grieved a
        // departure that never happened.
        let moved = if is_loan {
            Self::loan(data, Registration::arrival(transfer), date)
        } else {
            Self::permanent(data, transfer, date)
        };
        if moved
            && let Some(id) = transfer.negotiation_id
            && let Some(country) = data.country_mut(buying_country_id)
        {
            if let Some(choice) = country
                .transfer_market
                .negotiations
                .get(&id)
                .and_then(|talk| talk.free_choice.as_deref())
                && choice.arrival.club == transfer.buying_club_id
                && !is_loan
            {
                choice.arrival.register(country, transfer.player_id, date);
            }
            OwnerEnvelopeReservations::settle(country, id);
        }
        moved
    }

    /// The handoff carries a copy of the signed package. A different wage
    /// split, approval or obligation needs a new agreement before delivery.
    fn same_loan(agreed: &PersonalTermsOffer, delivered: &PersonalTermsOffer) -> bool {
        agreed.loan_job == delivered.loan_job
            && agreed.placement_request == delivered.placement_request
            && agreed.playing_time == delivered.playing_time
            && agreed.loan_min_appearances == delivered.loan_min_appearances
            && agreed.loan_expected_fixtures == delivered.loan_expected_fixtures
            && agreed
                .loan_end
                .is_none_or(|end| delivered.loan_end == Some(end))
            && agreed.borrower_wage == delivered.borrower_wage
            && agreed.loan_start_bonus == delivered.loan_start_bonus
            && agreed.loan_match_fee == delivered.loan_match_fee
            && agreed.full_retention == delivered.full_retention
            && agreed.development_loan == delivered.development_loan
            && agreed.youth_team == delivered.youth_team
    }

    fn loan_obstacle(
        data: &SimulatorData,
        transfer: &DeferredTransfer,
        date: NaiveDate,
    ) -> Option<LoanCheck> {
        if let Some(id) = transfer.negotiation_id
            && let Some(country) = data.country(transfer.buying_country_id)
            && let Some(talk) = country.transfer_market.negotiations.get(&id)
        {
            let mut review = LoanReview::read(
                country,
                talk,
                date,
                date,
                LoanPhase::Registration,
                data.country(transfer.selling_country_id),
            );
            let offer = &talk.current_offer;
            if talk.selling_club_id != transfer.selling_club_id
                || !talk.is_loan
                || offer.base_fee.amount != transfer.fee
                || offer.agreed_future_fee() != transfer.loan_future_fee
                || offer.personal_terms.as_ref().is_some_and(|agreed| {
                    transfer.personal_terms.as_ref().is_none_or(|t| {
                        !Self::same_loan(agreed, t)
                            || !t.honours_retention(transfer.fee, &transfer.offer_clauses)
                    })
                })
            {
                review.charges = LoanCondition::Charges;
            }
            review.record();
            return review.veto().map(|(check, _, _)| check);
        }
        // Direct deliveries have no negotiation to read.
        let t = transfer.personal_terms.as_ref()?;
        if !t.honours_retention(transfer.fee, &transfer.offer_clauses)
            || t.full_retention
                && transfer
                    .loan_future_fee
                    .is_some_and(|(_, required)| required)
        {
            return Some(LoanCheck::TermsUnavailable);
        }
        t.playing_time.as_ref()?;
        let buyer = transfer.buying_club_id;
        if data.club(transfer.selling_club_id).is_none_or(|parent| {
            !LoanPromise::matches_parent(parent, buyer, transfer.player_id, t, date)
        }) {
            return Some(LoanCheck::ParentRightsLost);
        }
        data.country(transfer.buying_country_id)
            .is_none_or(|country| !ArrivalProjection::still_offered(country, buyer, t, date))
            .then_some(LoanCheck::RoleChanged)
    }

    fn record_loan_obstacle(transfer: &DeferredTransfer, date: NaiveDate, reason: LoanCheck) {
        if let Some(id) = transfer.negotiation_id {
            LoanLook::settlement(
                date,
                transfer.buying_country_id,
                id,
                transfer.player_id,
                transfer.selling_club_id,
                transfer.buying_club_id,
                reason,
            );
        }
    }

    fn claim_deal(data: &mut SimulatorData, transfer: &DeferredTransfer) -> bool {
        transfer.negotiation_id.is_none_or(|id| {
            Self::claim_registration(
                data,
                transfer.buying_country_id,
                transfer.buying_club_id,
                transfer.player_id,
                id,
            )
        })
    }

    /// Execute one deferred transfer end to end. The single-move entry point:
    /// it moves the player, sweeps the world for stale interest in him, and
    /// stages the development loan. The tick runs the same three steps split
    /// across the world drain — [`Self::move_all`], one sweep for everybody,
    /// [`Self::stage_pathways`].
    #[allow(dead_code)] // single-move form; the tick uses `move_all`
    pub(crate) fn one(
        data: &mut SimulatorData,
        transfer: &DeferredTransfer,
        date: NaiveDate,
    ) -> bool {
        if !Self::claim_deal(data, transfer) {
            return false;
        }
        let success = Self::move_player(data, transfer, date);
        if success {
            Self::review_single_arrival(data, transfer, date);
        }
        success
    }

    /// Confirming a permanent move in the editor grants international
    /// clearance for this registration only. The destination's contract
    /// rules and any existing pre-contract still apply.
    pub fn editor_transfer(
        data: &mut SimulatorData,
        transfer: &DeferredTransfer,
        date: NaiveDate,
    ) -> bool {
        let Some(player) = data.player(transfer.player_id) else {
            return false;
        };
        let Some(country) = data.country(transfer.buying_country_id) else {
            return false;
        };
        if transfer.is_loan
            || player.pending_pre_contract().is_some()
            || !Self::valid_contract(player, transfer, country, date)
        {
            return false;
        }
        let moved = Self::complete_permanent(data, Registration::arrival(transfer), date);
        if moved {
            Self::review_single_arrival(data, transfer, date);
        }
        moved
    }

    fn review_single_arrival(
        data: &mut SimulatorData,
        transfer: &DeferredTransfer,
        date: NaiveDate,
    ) {
        let level = DevelopmentLoanPathway::purchase_level(data, transfer, date);
        ApproachPass::cleanup_player_transfer_interest(data, transfer.player_id);
        if let Some(level) = level {
            DevelopmentLoanPathway::stage_after_purchase_global(
                data,
                &OnceCell::new(),
                transfer,
                level,
                date,
            );
        }
    }

    /// Move a tick's worth of deferred transfers for one country — the first
    /// of the three steps [`Self::one`] takes. The interest sweep and the
    /// development-loan staging wait for the world drain: the sweep walks the
    /// world ONCE for everybody who moved anywhere, and staging must follow
    /// it because the sweep completes every open listing for a player it is
    /// given, so a development loan listed before it ran would be cancelled.
    pub(crate) fn move_all(
        data: &mut SimulatorData,
        transfers: &[DeferredTransfer],
        date: NaiveDate,
    ) -> TransferMoves {
        let mut moves = TransferMoves::default();
        for (index, transfer) in transfers.iter().enumerate() {
            if !Self::claim_deal(data, transfer) {
                continue;
            }
            if Self::move_player(data, transfer, date) {
                moves.moved.push(transfer.player_id);
                if let Some(level) = DevelopmentLoanPathway::purchase_level(data, transfer, date) {
                    moves.pathways.push((index, level));
                }
            } else {
                moves.failed.push(index);
            }
        }
        moves
    }

    /// The last of the three steps, once the world sweep has run.
    pub(crate) fn stage_pathways(
        data: &mut SimulatorData,
        loanees: &OnceCell<DevelopmentMarket>,
        transfers: &[DeferredTransfer],
        moves: &TransferMoves,
        date: NaiveDate,
    ) {
        for &(index, level) in &moves.pathways {
            DevelopmentLoanPathway::stage_after_purchase_global(
                data,
                loanees,
                &transfers[index],
                level,
                date,
            );
        }
    }

    /// Undo the buyer/seller bookkeeping an agreed deal left behind when its
    /// execution then failed (squad full, lost race, route block at the final
    /// step). `resolve_medical` optimistically finalises both sides — listing
    /// Completed, request Fulfilled, candidate Signed, interest cleared — before
    /// the deferred executor runs; on failure that state must be rolled back or
    /// the player silently vanishes from the market and the buyer's need reads as
    /// met. The player himself is already back at his club (the roster move is
    /// reversed inside the executor), so this restores the surrounding market
    /// state to mirror a normal rejection.
    pub(crate) fn compensate_failure(data: &mut SimulatorData, transfer: &DeferredTransfer) {
        let player_id = transfer.player_id;
        if let Some(id) = transfer.negotiation_id
            && !data
                .country(transfer.buying_country_id)
                .is_some_and(|country| {
                    country
                        .transfer_market
                        .negotiations
                        .get(&id)
                        .is_some_and(|n| {
                            n.status == NegotiationStatus::Accepted
                                && n.player_id == player_id
                                && n.selling_club_id == transfer.selling_club_id
                                && n.buying_club_id == transfer.buying_club_id
                                && n.registration_fee.is_none()
                        })
                })
        {
            return;
        }

        // Seller side: the listing lives in the SELLING country. Reopen it so the
        // listed-player pipeline re-engages instead of dropping him.
        if let Some(seller_country) = data.country_mut(transfer.selling_country_id)
            && seller_country.clubs.iter().any(|club| {
                club.id == transfer.selling_club_id && club.teams.contains_player(player_id)
            })
        {
            seller_country
                .transfer_market
                .reopen_after_failed_execution(player_id, transfer.selling_club_id);
        }

        // Buyer side: the negotiation lives in the BUYING country (a foreign deal
        // is stored in the buyer's market). Flag the agreed-but-unexecuted deal
        // failed so scans and the prune stop treating it as live, then undo the
        // premature signed/fulfilled bookkeeping so the club keeps looking —
        // exactly the cleanup a normal rejection performs.
        if let Some(buying_country) = data.country_mut(transfer.buying_country_id) {
            if let Some(id) = transfer.negotiation_id
                && let Some(negotiation) = buying_country.transfer_market.negotiations.get_mut(&id)
            {
                negotiation.reject();
                if let Some(buyer) = buying_country.club_mut(transfer.buying_club_id) {
                    buyer.transfer_plan.forget_player(player_id);
                }
            }
            ApproachPass::on_negotiation_resolved(
                buying_country,
                transfer.buying_club_id,
                player_id,
                false,
            );
        }
    }

    // ============================================================
    // The executors — one per product, either reach
    // ============================================================

    fn take_from_seller<W: MarketWorld>(
        data: &mut W,
        registration: Registration<'_>,
        fee: f64,
        today: NaiveDate,
    ) -> Option<(Player, TeamInfo, Option<u32>, u32)> {
        let deal = registration.transfer;
        let player_id = deal.player_id;
        let is_loan = deal.is_loan;
        let country = data.country_mut(deal.selling_country_id)?;

        let window_closes = TransferWindowManager::for_country(country.id, &country.code, today)
            .current_window_dates(country.id, today)
            .map(|(_, closes)| closes);
        let selling_club = country
            .clubs
            .iter_mut()
            .find(|c| c.id == deal.selling_club_id)?;

        // What the club knew of him, read while it still has him.
        let departed = if registration.squad == PlayingSquad::Joining {
            let cause = if is_loan {
                SeparationCause::LoanedOutByMe
            } else {
                SquadDepartures::sale_cause(selling_club, player_id)
            };
            let departed =
                DepartedPlayer::read(selling_club, player_id, DepartureKind::Sold, today)
                    .map(|d| d.for_fee(fee).with_window(window_closes));
            SquadDepartures::notify(selling_club, player_id, cause, today);
            departed
        } else {
            None
        };

        let league_id = selling_club.teams.main().and_then(|t| t.league_id);

        let from_info = selling_club.teams.main().map(|main_team| TeamInfo {
            name: selling_club.name.clone(),
            slug: main_team.slug.clone(),
            reputation: main_team.reputation.world,
            league_name: String::new(),
            league_slug: String::new(),
        })?;

        // For loans: move to reserve first
        if is_loan {
            let main_idx = selling_club.teams.main_index();
            let reserve_idx = selling_club
                .teams
                .index_of_type(TeamType::Reserve)
                .or_else(|| selling_club.teams.index_of_type(TeamType::B))
                .or_else(|| selling_club.teams.index_of_type(TeamType::Second));
            if let (Some(mi), Some(ri)) = (main_idx, reserve_idx)
                && mi != ri
                && let Some(p) = selling_club.teams.teams[mi].players.take_player(&player_id)
            {
                selling_club.teams.teams[ri].players.add(p);
            }
        }

        let mut player = None;
        let mut parent_team_id: u32 = 0;
        for team in &mut selling_club.teams.teams {
            if let Some(p) = team.players.take_player(&player_id) {
                parent_team_id = team.id;
                player = Some(p);
                team.transfer_list.remove(player_id);
                break;
            }
        }

        // Only credit income when player was actually found and taken
        if let Some(sold) = player.as_ref() {
            // What the club's own money bought, closed at the moment it
            // stops owning him. A loan is not that moment: the club still
            // owns him, the mandate runs on and the book with it, so
            // closing one here would book the whole fee as a loss on a man
            // who is coming back.
            if !is_loan {
                selling_club.on_mandate_ended(sold, MandateExit::Sold(fee), today);
            }
            if is_loan {
                selling_club.finance.receive_loan_fee(fee);
            } else if let Some(departed) = departed.as_ref() {
                // The shirt is free and the money is in. The club's own
                // parts each react to the one fact: the plan moves the man
                // behind him up, the fee is booked, and the dressing room
                // is given a date to judge what the club did about it.
                selling_club.on_player_departed(departed);
            } else if registration.squad == PlayingSquad::Continuing {
                selling_club.record_sale_proceeds(fee);
            }
        }

        // Resolve league name
        let mut from_info = from_info;
        let (league_name, league_slug) = ExecutionLookup::selling_league_labels(country, league_id);
        from_info.league_name = league_name;
        from_info.league_slug = league_slug;

        player.map(|p| (p, from_info, league_id, parent_team_id))
    }

    pub(super) fn permanent<W: MarketWorld>(
        data: &mut W,
        transfer: &DeferredTransfer,
        date: NaiveDate,
    ) -> bool {
        // Installments defer part of the fee; only the upfront portion is paid
        // (and gated for affordability) at completion. See `upfront_fee` —
        // cross-country deals collapse to the full fee upfront.
        let upfront = TransferExecution::upfront_fee(transfer);

        let can_accept = Self::can_register(data, transfer, upfront, date);
        if !can_accept {
            debug!(
                "Transfer rejected before mutation: club {} cannot accept player {}",
                transfer.buying_club_id, transfer.player_id
            );
            return false;
        }

        if let Some(back) = transfer
            .personal_terms
            .as_ref()
            .and_then(|terms| terms.loan_back.as_ref())
        {
            return Self::register_loan_back(data, transfer, back, date);
        }
        Self::complete_permanent(data, Registration::arrival(transfer), date)
    }

    fn can_register<W: MarketWorld>(
        data: &W,
        transfer: &DeferredTransfer,
        upfront: f64,
        date: NaiveDate,
    ) -> bool {
        let Some(country) = data.country(transfer.buying_country_id) else {
            return false;
        };
        let Some(buyer) = country
            .clubs
            .iter()
            .find(|club| club.id == transfer.buying_club_id)
        else {
            return false;
        };
        if buyer
            .finance
            .registration_embargo
            .is_some_and(|(start, end)| start <= date && date < end)
        {
            return false;
        }
        let player = data
            .country(transfer.selling_country_id)
            .and_then(|country| {
                country
                    .clubs
                    .iter()
                    .find(|c| c.id == transfer.selling_club_id)
            })
            .and_then(|club| {
                club.teams
                    .iter()
                    .find_map(|team| team.players.find(transfer.player_id))
            });
        let Some(player) = player else { return false };
        if !Self::valid_terms(player, transfer, country, date) {
            return false;
        }
        if let Some(agreement) = player.pending_pre_contract() {
            return !transfer.is_loan
                && transfer.fee == 0.0
                && player.contract.is_none()
                && agreement.to_country_id == country.id
                && agreement.to_club_id == buyer.id
                && buyer.teams.main().is_some()
                && transfer.personal_terms.as_ref().is_some_and(|t| {
                    t.contract_years == Some(agreement.contract_years)
                        && t.annual_wage == Some(agreement.annual_wage)
                });
        }
        // A sale with an immediate loan back leaves the player on the
        // seller's roster. Another market may already have cleared a
        // medical with that club, which can no longer sell him. An actual
        // buyout is delivered from the parent via deliver_from_loan.
        if player.is_on_loan() {
            return false;
        }
        if transfer.is_loan {
            return buyer.teams.main().is_some()
                && (upfront <= 0.0 || buyer.finance.can_afford_transfer(upfront));
        }
        let youth = transfer
            .personal_terms
            .as_ref()
            .and_then(PersonalTermsOffer::agreed_youth_team);
        youth.is_none_or(|id| {
            ClubView::youth_registration(buyer, id, player.birth_date, date).is_some()
        }) && ClubView::can_accept_for(buyer, youth)
            && (upfront <= 0.0 || buyer.finance.can_afford_transfer(upfront))
            && !buyer.teams.teams.is_empty()
            && (youth.is_some()
                || !SquadRegistrationLimits::new(country.id, &country.regulations)
                    .count(buyer)
                    .would_block(player.country_id))
    }

    pub(crate) fn valid_terms(
        player: &Player,
        transfer: &DeferredTransfer,
        country: &Country,
        day: NaiveDate,
    ) -> bool {
        player.cleared_to_register(
            Some(transfer.selling_country_id),
            country.id,
            transfer.buying_club_id,
            day,
        ) && (transfer.is_loan || Self::valid_contract(player, transfer, country, day))
    }

    fn valid_contract(
        player: &Player,
        transfer: &DeferredTransfer,
        country: &Country,
        day: NaiveDate,
    ) -> bool {
        let terms = transfer.personal_terms.as_ref();
        let signing = player.pending_pre_contract().map_or(day, |a| a.agreed_on);
        let years = terms.and_then(|t| t.contract_years).unwrap_or(3);
        let rules = EmploymentRules::for_code(&country.code);
        rules.permits(player.registration_age(signing), years)
    }

    /// The permanent move itself, once whoever stated it has applied its own
    fn complete_permanent<W: MarketWorld>(
        data: &mut W,
        registration: Registration<'_>,
        date: NaiveDate,
    ) -> bool {
        let upfront = TransferExecution::upfront_fee(registration.transfer);
        let Some((player, from_info, history_source, selling_league_id)) =
            Self::take_permanent_from_seller(data, registration, upfront, date)
        else {
            return false;
        };
        Self::finish_cross_country_move(
            data,
            registration,
            player,
            &from_info,
            &history_source,
            selling_league_id,
            upfront,
            date,
        )
    }

    fn take_permanent_from_seller<W: MarketWorld>(
        data: &mut W,
        registration: Registration<'_>,
        upfront: f64,
        date: NaiveDate,
    ) -> Option<(Player, TeamInfo, TeamInfo, Option<u32>)> {
        let transfer = registration.transfer;
        let player_id = transfer.player_id;
        let selling_country_id = transfer.selling_country_id;
        let selling_club_id = transfer.selling_club_id;
        let departing = if registration.squad == PlayingSquad::Joining {
            Self::departing_player(data, selling_country_id, selling_club_id, player_id, date)
        } else {
            None
        };
        let history_source_info = data.country(selling_country_id).and_then(|country| {
            TransferExecution::resolve_history_source_info(country, selling_club_id, player_id)
        });
        let taken = Self::take_from_seller(data, registration, upfront, date);
        let Some((player, from_info, selling_league_id, _)) = taken else {
            debug!(
                "Transfer failed: player {} not found in country {}",
                player_id, selling_country_id
            );
            return None;
        };
        let history_source = history_source_info.unwrap_or_else(|| from_info.clone());
        Self::selling_side_reaction(data, selling_country_id, selling_club_id, &departing, date);
        Some((player, from_info, history_source, selling_league_id))
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_cross_country_move<W: MarketWorld>(
        data: &mut W,
        registration: Registration<'_>,
        player: Player,
        from_info: &TeamInfo,
        history_source: &TeamInfo,
        selling_league_id: Option<u32>,
        upfront: f64,
        date: NaiveDate,
    ) -> bool {
        let transfer = registration.transfer;
        let player_id = transfer.player_id;
        let selling_country_id = transfer.selling_country_id;
        let selling_club_id = transfer.selling_club_id;
        let buying_country_id = transfer.buying_country_id;
        let buying_club_id = transfer.buying_club_id;
        let fee = transfer.fee;

        let Some(buying_club_index) = data.country(buying_country_id).and_then(|country| {
            country
                .clubs
                .iter()
                .position(|club| club.id == buying_club_id)
        }) else {
            debug!(
                "Transfer failed: buying club {} not found in country {}",
                buying_club_id, buying_country_id
            );
            return Self::abort_cross_country_move(data, transfer, player, upfront);
        };
        let selling_league_reputation = data
            .country(selling_country_id)
            .map(|country| ExecutionLookup::selling_league_reputation(country, selling_league_id))
            .unwrap_or(0);
        let Some(buying_country) = data.country_mut(buying_country_id) else {
            return Self::abort_cross_country_move(data, transfer, player, upfront);
        };

        let (signing_bonus, obligations) = Self::register_at_buyer(
            buying_country,
            buying_club_index,
            transfer,
            registration,
            player,
            from_info,
            history_source,
            selling_league_reputation,
            upfront,
            date,
        );
        if let Some(seller) = data.club_mut(selling_club_id) {
            // The unconditional balance is a receivable. Its later cash
            // settlement does not create another sale.
            seller.finance.balance.income += (transfer.fee - upfront).max(0.0).round() as i64;
            seller.finance.record_player_sale(
                player_id,
                date,
                upfront.round() as i64,
                signing_bonus,
            );
            if let Some(credit) = seller
                .finance
                .registrations
                .purchases
                .iter_mut()
                .rev()
                .find(|r| r.player == player_id)
                .and_then(|r| r.disposal.as_mut())
                .filter(|d| d.date == date)
            {
                credit.proceeds = transfer.fee.round() as i64;
            }
        }
        Self::settle_cross_country_clauses(
            data,
            transfer,
            &obligations,
            fee,
            selling_club_id,
            buying_country_id,
            date,
        );
        debug!(
            "Transfer completed: player {} from country {} to country {} (fee: {})",
            player_id, selling_country_id, buying_country_id, fee
        );
        true
    }

    /// Hand the player back to the selling side after a lookup failure.
    fn abort_cross_country_move<W: MarketWorld>(
        data: &mut W,
        transfer: &DeferredTransfer,
        player: Player,
        upfront: f64,
    ) -> bool {
        ExecutionLookup::return_player(
            data,
            transfer.selling_country_id,
            transfer.selling_club_id,
            player,
            upfront,
            false,
        );
        false
    }

    /// Register the signing and install the player at the buyer. Returns the
    /// signing bonus the seller owes and the sell-on obligations still to be
    /// settled.
    #[allow(clippy::too_many_arguments)]
    fn register_at_buyer(
        buying_country: &mut Country,
        buying_club_index: usize,
        transfer: &DeferredTransfer,
        registration: Registration<'_>,
        mut player: Player,
        from_info: &TeamInfo,
        history_source: &TeamInfo,
        selling_league_reputation: u16,
        upfront: f64,
        date: NaiveDate,
    ) -> (i64, Vec<SellOnObligation>) {
        let to = ExecutionLookup::buying_club_info(buying_country, transfer.buying_club_id)
            .unwrap_or_else(ExecutionLookup::empty_team_info);
        let obligations = player.drain_sell_on_obligations();
        let signing_bonus = player
            .contract
            .as_mut()
            .map_or(0, |c| c.take_signing_bonus());
        let source_is_rival =
            buying_country.clubs[buying_club_index].is_rival(transfer.selling_club_id);

        player.register_transfer(
            TransferCompletion {
                from: from_info,
                history_source,
                to: &to,
                fee: transfer.fee,
                date,
                selling_club_id: transfer.selling_club_id,
                buying_club_id: transfer.buying_club_id,
                buying_country_id: buying_country.id,
                agreed_wage: transfer.agreed_annual_wage,
                buying_league_reputation: transfer.buying_league_reputation,
                selling_league_reputation,
                record_sell_on: transfer.sell_on_percentage,
                personal_terms: transfer.personal_terms.clone(),
                mandate: transfer.mandate,
                source_is_rival,
                record_decision: true,
                loan_buyout: registration.in_place.is_some(),
            },
            registration.squad,
        );

        player.playing_record.employment = EmploymentRules::for_code(&buying_country.code);
        player.record_registration(transfer.buying_club_id, buying_country.id, date);
        Self::install_at_buyer(
            buying_country,
            buying_club_index,
            player,
            registration,
            upfront,
            date,
        );
        (signing_bonus, obligations)
    }

    /// The borrower's league. A season on loan is played in the borrower's
    /// competition, whose calendar sets the term; the owner's calendar may
    /// turn over halfway through it (an Argentine parent's December close
    /// against an Italian borrower's May).
    fn borrower_league<'a, W: MarketWorld>(
        data: &'a W,
        transfer: &DeferredTransfer,
    ) -> Option<&'a League> {
        data.country(transfer.buying_country_id)?
            .club_league(transfer.buying_club_id)
    }

    /// The owner's league, the fallback only when the borrower cannot be
    /// resolved.
    fn owner_league<'a>(country: &'a Country, owner: &Club) -> Option<&'a League> {
        country.club_league(owner.id)
    }

    fn loan<W: MarketWorld>(data: &mut W, registration: Registration<'_>, date: NaiveDate) -> bool {
        let transfer = registration.transfer;
        if !Self::can_register(data, transfer, transfer.fee, date) {
            return false;
        }
        let Some(country) = data.country(transfer.selling_country_id) else {
            return false;
        };
        let Some(owner) = country
            .clubs
            .iter()
            .find(|c| c.id == transfer.selling_club_id)
        else {
            return false;
        };
        let player_id = transfer.player_id;
        let length = transfer
            .personal_terms
            .as_ref()
            .and_then(|terms| terms.loan_end)
            .map_or(LoanLength::Seasons(1), LoanLength::Until);
        let league =
            Self::borrower_league(data, transfer).or_else(|| Self::owner_league(country, owner));
        let Some(term) = LoanTerm::resolve(league, date, length) else {
            return false;
        };
        let permission = owner
            .teams
            .iter()
            .find_map(|team| team.players.find(player_id))
            .and_then(|p| {
                p.release_decision(owner.id, date)
                    .map(|r| r.approved() && !owner.transfer_plan.keeps_in_the_side(p, date))
            });
        if permission == Some(false) {
            Self::record_loan_obstacle(transfer, date, LoanCheck::ParentRightsLost);
            return false;
        }
        let development =
            permission == Some(true)
                || transfer
                    .personal_terms
                    .as_ref()
                    .is_some_and(|t| t.development_loan)
                || owner.transfer_plan.loan_out_candidates.iter().any(|c| {
                    c.player_id == player_id && c.reason == LoanOutReason::DevelopmentPathway
                });
        // Agreements and settlement both require independently signed coverage.
        let player = owner
            .teams
            .iter()
            .find_map(|team| team.players.find(player_id));
        if player.is_none_or(|p| !p.parent_covers_loan(date, term.end)) {
            Self::record_loan_obstacle(transfer, date, LoanCheck::ParentRightsLost);
            return false;
        }
        if development
            && !transfer.loan_future_fee.is_some_and(|(_, binding)| binding)
            && player
                .and_then(|p| p.contract.as_ref())
                .is_some_and(|c| c.expiration <= term.end + Duration::days(90))
        {
            return false;
        }
        Self::complete_loan(data, registration, term, date)
    }

    fn complete_loan<W: MarketWorld>(
        data: &mut W,
        registration: Registration<'_>,
        term: LoanTerm,
        date: NaiveDate,
    ) -> bool {
        let transfer = registration.transfer;
        if term.end <= date || transfer.selling_club_id == transfer.buying_club_id {
            return false;
        }
        let Some(buying_club_index) =
            data.country(transfer.buying_country_id)
                .and_then(|country| {
                    country.clubs.iter().position(|club| {
                        club.id == transfer.buying_club_id && !club.teams.teams.is_empty()
                    })
                })
        else {
            return false;
        };
        let Some(country) = data.country(transfer.selling_country_id) else {
            return false;
        };
        let Some(owner) = country
            .clubs
            .iter()
            .find(|club| club.id == transfer.selling_club_id)
        else {
            return false;
        };
        let Some(main) = owner.teams.main() else {
            return false;
        };
        let Some(player) = owner
            .teams
            .iter()
            .find_map(|team| team.players.find(transfer.player_id))
            .filter(|p| !p.is_on_loan())
        else {
            return false;
        };
        let opening = LoanOpening::read(country, owner, player, date);
        let parent_league_reputation =
            ExecutionLookup::selling_league_reputation(country, main.league_id);
        let history_source_info =
            TransferExecution::resolve_history_source_info(country, owner.id, transfer.player_id);
        let source_calendar = history_source_info.as_ref().and_then(|side| {
            country
                .leagues
                .leagues
                .iter()
                .find(|l| l.slug == side.league_slug)
                .map(|league| league.settings.season_calendar())
        });
        let loan_fee = transfer.fee;
        let Some((mut player, from_info, _, parent_team_id)) =
            Self::take_from_seller(data, registration, loan_fee, date)
        else {
            return false;
        };
        if let (Some(source), Some(calendar)) = (&history_source_info, source_calendar) {
            player
                .statistics_history
                .remember_calendar(&source.league_slug, calendar);
        }
        if let Some(league) = Self::borrower_league(data, transfer) {
            player
                .statistics_history
                .remember_calendar(&league.slug, league.settings.season_calendar());
        }
        let loan = CrossCountryLoan {
            opening,
            player,
            from_info,
            history_source_info,
            term,
            parent_league_reputation,
            parent_team_id,
            loan_fee,
            buying_club_index,
        };
        Self::finish_cross_country_loan(data, registration, loan, date)
    }

    fn finish_cross_country_loan<W: MarketWorld>(
        data: &mut W,
        registration: Registration<'_>,
        loan: CrossCountryLoan,
        date: NaiveDate,
    ) -> bool {
        let transfer = registration.transfer;
        let player_id = transfer.player_id;
        let selling_country_id = transfer.selling_country_id;
        let selling_club_id = transfer.selling_club_id;
        let buying_country_id = transfer.buying_country_id;
        let buying_club_id = transfer.buying_club_id;
        let Some(buying_country) = data.country_mut(buying_country_id) else {
            ExecutionLookup::return_player(
                data,
                selling_country_id,
                selling_club_id,
                loan.player,
                loan.loan_fee,
                true,
            );
            return false;
        };

        let mut player = loan.player;
        Self::complete_loan_move(
            buying_country,
            &mut player,
            registration,
            loan.loan_fee,
            loan.term,
            date,
            loan.parent_team_id,
            buying_club_id,
            loan.parent_league_reputation,
            &loan.from_info,
            loan.history_source_info,
        );
        loan.opening.register(&mut player, buying_club_id);
        let contract = player
            .contract_loan
            .as_ref()
            .map(|loan| LoanRegistration::new(&player, loan));
        let spell = player.loan_spell_id(buying_club_id);
        if let Some(id) = spell {
            buying_country.transfer_market.link_loan_receipt(id);
        }
        let borrower = &mut buying_country.clubs[loan.buying_club_index];
        borrower.finance.pay_loan_fee(loan.loan_fee);
        registration.place(borrower, player, &buying_country.code, date);
        TransferClauseScheduler::schedule_for_transfer(
            &mut buying_country.transfer_market,
            transfer,
            date,
        );
        if let Some(parent) = data.country_mut(selling_country_id) {
            if selling_country_id != buying_country_id
                && let Some(id) = spell
            {
                parent.transfer_market.link_loan_receipt(id);
            }
            parent
                .transfer_market
                .record_loan_registration(selling_club_id, player_id, contract);
        }
        if let Some(parent) = data.club_mut(selling_club_id)
            && let Some(spell) = parent.finance.development.active(player_id)
        {
            spell.loan_fees += loan.loan_fee as i64;
        }
        Self::record_parent_placement(
            data,
            selling_country_id,
            selling_club_id,
            buying_country_id,
            date,
        );
        debug!(
            "Loan completed: player {} from country {} to country {} (fee: {})",
            player_id, selling_country_id, buying_country_id, loan.loan_fee
        );
        true
    }

    /// Snapshot the departing player's social traits BEFORE removal, so the
    /// selling-country teammates can be ticked with `CloseFriendSold` /
    /// `MentorDeparted`. Same shape as the within-country path, just routed
    /// via the world since the player's home country is foreign here.
    fn departing_player<W: MarketWorld>(
        data: &W,
        selling_country_id: u32,
        selling_club_id: u32,
        player_id: u32,
        date: NaiveDate,
    ) -> Option<DepartingPlayerInfo> {
        // Snapshot the departing player's social traits BEFORE removal so the
        // selling-country teammates can be ticked with CloseFriendSold /
        // MentorDeparted. Same shape as the within-country path, just routed
        // via SimulatorData since the player's home country is foreign here.
        let departing: Option<DepartingPlayerInfo> = data
            .country(selling_country_id)
            .and_then(|c| c.clubs.iter().find(|club| club.id == selling_club_id))
            .and_then(|club| {
                club.teams.iter().find_map(|t| {
                    t.players
                        .iter()
                        .find(|p| p.id == player_id)
                        .map(|p| DepartingPlayerInfo {
                            id: p.id,
                            age: p.age(date),
                            country_id: p.country_id,
                            high_reputation: p.player_attributes.world_reputation >= 7000,
                        })
                })
            });

        departing
    }

    /// The player has been taken out of the squad; the teammates he leaves
    /// behind feel the departure.
    fn selling_side_reaction<W: MarketWorld>(
        data: &mut W,
        selling_country_id: u32,
        selling_club_id: u32,
        departing: &Option<DepartingPlayerInfo>,
        date: NaiveDate,
    ) {
        // Selling-side dressing-room pass: the player has been taken out of
        // the squad, the remaining teammates feel the departure.
        if let Some(info) = &departing
            && let Some(country) = data.country_mut(selling_country_id)
            && let Some(selling_club) = country.clubs.iter_mut().find(|c| c.id == selling_club_id)
        {
            for team in &mut selling_club.teams.teams {
                for teammate in team.players.iter_mut() {
                    if teammate.mentor_left(info.id, date, info.country_id) {
                        continue;
                    }
                    let bond = match teammate.relations.get_player(info.id) {
                        Some(rel) => rel.friendship,
                        None => continue,
                    };
                    let same_nat = teammate.country_id == info.country_id;
                    let teammate_age = teammate.age(date);
                    let is_mentor_break = info.age >= 30 && teammate_age <= 23 && bond >= 55.0;
                    if is_mentor_break {
                        teammate.on_mentor_departed(info.id, bond, same_nat);
                    } else if bond >= 65.0 {
                        teammate.on_close_friend_sold(
                            info.id,
                            bond,
                            same_nat,
                            info.high_reputation,
                        );
                    }
                }
            }
        }
    }

    /// Put him in the buyer's squad and pay for him. Indexed rather than
    /// re-searched: the slot was resolved before `complete_transfer` ran, and
    /// nothing between there and here resizes `clubs` — a fallible lookup at
    /// this point could drop the owned `player` on the floor.
    fn install_at_buyer(
        buying_country: &mut Country,
        buying_club_index: usize,
        player: Player,
        registration: Registration<'_>,
        upfront: f64,
        date: NaiveDate,
    ) {
        let transfer = registration.transfer;
        // Indexed rather than re-searched: the slot was resolved before
        // `complete_transfer` ran (see `buying_club_index`), and nothing
        // between there and here resizes `clubs`. A fallible lookup at
        // this point could drop the owned `player` on the floor.
        let buying_club = &mut buying_country.clubs[buying_club_index];
        // Only the upfront portion leaves now; deferred installment tranches
        // are paid over time by the settlement walk. Whether the club
        // could afford it was the caller's question — the market gates
        // it, an editor's move does not — so the purchase that happened
        // is booked either way, flooring the budget rather than vetoing.
        // Over the years the MANDATE says, so the club's books and the
        // book value under its own asking price are the same number
        // read from two places.
        buying_club.finance.buy_registration(
            transfer.player_id,
            date,
            transfer.fee,
            upfront,
            transfer
                .mandate
                .map(|m| m.amortisation_years)
                .unwrap_or(SigningMandate::DEFAULT_AMORTISATION_YEARS),
        );
        buying_club.transfer_plan.spent += transfer.fee;
        let agent = transfer
            .personal_terms
            .as_ref()
            .and_then(|t| t.agent_fee)
            .unwrap_or(0);
        buying_club.finance.development.acquire(
            transfer.player_id,
            date,
            player.mandate().copied(),
            Some(upfront as i64),
            i64::from(agent),
        );
        // Agent fee — a pure cash movement (not sale income), so it must not
        // perturb the transfer budget.
        if let Some(terms) = transfer.personal_terms.as_ref()
            && let Some(amount) = terms.agent_fee
            && amount > 0
        {
            buying_club.finance.adjust_cash(-(amount as f64));
        }
        registration.place(buying_club, player, &buying_country.code, date);
    }

    /// Settle obligations across countries: locate each beneficiary globally
    /// and credit them. The seller's finance was already incremented by the
    /// full fee in `take_player_from_selling_country`, so the share is
    /// debited from the seller too.
    #[allow(clippy::too_many_arguments)]
    fn settle_cross_country_clauses<W: MarketWorld>(
        data: &mut W,
        transfer: &DeferredTransfer,
        obligations: &[SellOnObligation],
        fee: f64,
        selling_club_id: u32,
        buying_country_id: u32,
        date: NaiveDate,
    ) {
        // Settle obligations across countries: locate each beneficiary globally
        // and credit them. The seller's finance was already incremented by the
        // full fee in `take_player_from_selling_country`, so we debit the share
        // from the seller too.
        for obligation in obligations {
            let payout = fee * obligation.percentage as f64;
            if payout <= 0.0 {
                continue;
            }
            if let Some(recipient) = data.club_mut(obligation.beneficiary_club_id) {
                recipient.finance.adjust_cash(payout);
                recipient.finance.development.sell_on(
                    transfer.player_id,
                    date,
                    true,
                    payout.round() as i64,
                );
                if let Some(seller) = data.club_mut(selling_club_id) {
                    seller.finance.adjust_cash(-payout);
                    seller.finance.development.sell_on(
                        transfer.player_id,
                        date,
                        false,
                        payout.round() as i64,
                    );
                }
            }
        }

        // Schedule future clauses on the BUYER's country market (where the
        // daily settlement walk runs against the buyer's club). A payout owed
        // to a foreign seller rides out on the Phase-C clause credits, so the
        // seller's country doesn't matter for bookkeeping — only the buyer's.
        if let Some(buying_country) = data.country_mut(buying_country_id) {
            TransferClauseScheduler::schedule_for_transfer(
                &mut buying_country.transfer_market,
                transfer,
                date,
            );
        }
    }

    /// Register the borrowing spell without changing parent terms.
    #[allow(clippy::too_many_arguments)]
    fn complete_loan_move(
        buying_country: &Country,
        player: &mut Player,
        registration: Registration<'_>,
        loan_fee: f64,
        term: LoanTerm,
        date: NaiveDate,
        parent_team_id: u32,
        buying_club_id: u32,
        parent_league_reputation: u16,
        from_info: &TeamInfo,
        history_source_info: Option<TeamInfo>,
    ) {
        let transfer = registration.transfer;
        let to_info = ExecutionLookup::buying_club_info(buying_country, buying_club_id);

        let to = to_info.unwrap_or_else(ExecutionLookup::empty_team_info);
        let borrower_score = buying_country
            .clubs
            .iter()
            .find(|c| c.id == buying_club_id)
            .and_then(|c| c.teams.main())
            .map(|t| t.reputation.world as f32 / 10_000.0)
            .unwrap_or(0.4);
        // What the parent actually decided this loan was FOR. A club
        // that staged him to be developed keeps paying most of the
        // wage; one shedding a surplus body pays a token; one that did
        // not arrange the move at all pays nothing. The purpose is
        // carried on his pathway, so nothing downstream has to
        // re-derive it from a birth year.
        let parent_desire = player.loan_subsidy();
        let loan_contract = ExecutionLookup::loan_contract(
            transfer,
            term.end,
            date,
            parent_team_id,
            player,
            borrower_score,
            parent_desire,
        );
        // Depart the player's actual squad spell; fall back to the parent
        // Main identity when the squad couldn't be resolved.
        let history_source = history_source_info.unwrap_or_else(|| from_info.clone());
        player.register_loan(
            LoanCompletion {
                from: from_info,
                history_source: &history_source,
                to: &to,
                loan_fee,
                date,
                loan_contract,
                borrowing_club_id: buying_club_id,
                borrowing_country_id: buying_country.id,
                parent_league_reputation,
            },
            registration.squad,
        );
        player.record_registration(buying_club_id, buying_country.id, date);
        if let Some(pitch) = transfer
            .personal_terms
            .as_ref()
            .and_then(|terms| terms.pitch)
        {
            let shared = player
                .contract_loan
                .as_ref()
                .is_some_and(|loan| loan.loan_playing_time.is_some());
            player.accept_recruitment_pitch(pitch, date, shared);
        }
    }

    /// The parent has placed a loanee in another country. Recorded on the
    /// lending club, where [`MarketLedgerUpdate::on_signing`] records the
    /// borrower's side of the same deal — a club that has men somewhere
    /// knows the place, and will send the next one.
    fn record_parent_placement<W: MarketWorld>(
        data: &mut W,
        selling_country_id: u32,
        selling_club_id: u32,
        buying_country_id: u32,
        date: NaiveDate,
    ) {
        if selling_country_id == buying_country_id {
            return;
        }
        if let Some(parent) = data
            .country_mut(selling_country_id)
            .and_then(|country| country.clubs.iter_mut().find(|c| c.id == selling_club_id))
        {
            parent.on_loanee_placed(buying_country_id, date);
        }
    }
}

// ============================================================
// Shared helpers
// ============================================================

/// The lookups every execution path shares: who the player is
/// leaving, what league that was, who is taking him, and — for a loan
/// — the contract and the date it runs to.
struct ExecutionLookup;

impl ExecutionLookup {
    /// Empty `TeamInfo` placeholder used as a fallback when club / league
    /// lookup fails partway through execution. Centralised so changes to
    /// `TeamInfo`'s shape don't have to be mirrored across four call sites.
    fn empty_team_info() -> TeamInfo {
        TeamInfo {
            name: String::new(),
            slug: String::new(),
            reputation: 0,
            league_name: String::new(),
            league_slug: String::new(),
        }
    }

    /// Look up the league reputation (0–10000) for the selling side.
    /// Friendly leagues are ignored — the player's competitive league is
    /// the one that defines their tier. Returns 0 when unresolved.
    fn selling_league_reputation(country: &Country, selling_league_id: Option<u32>) -> u16 {
        selling_league_id
            .and_then(|lid| country.league(lid))
            .and_then(|l| {
                if l.friendly {
                    country.leagues.leagues.iter().find(|ml| !ml.friendly)
                } else {
                    Some(l)
                }
            })
            .map(|l| l.reputation)
            .unwrap_or(0)
    }

    /// Resolve `(league_name, league_slug)` for the selling side of a transfer.
    /// Friendly leagues (preseason / exhibition fixtures) don't represent the
    /// player's actual competitive context, so we fall back to the country's
    /// first non-friendly league instead. Used to populate the `from.league_*`
    /// fields on `TeamInfo` once the player has been taken.
    fn selling_league_labels(
        country: &Country,
        selling_league_id: Option<u32>,
    ) -> (String, String) {
        selling_league_id
            .and_then(|lid| country.league(lid))
            .and_then(|l| {
                if l.friendly {
                    country.leagues.leagues.iter().find(|ml| !ml.friendly)
                } else {
                    Some(l)
                }
            })
            .map(|l| (l.name.clone(), l.slug.clone()))
            .unwrap_or_default()
    }

    fn buying_club_info(country: &Country, buying_club_id: u32) -> Option<TeamInfo> {
        let club = country.club(buying_club_id)?;
        let main_team = club.first_team()?;
        let (league_name, league_slug) = country
            .club_league(buying_club_id)
            .map(|league| (league.name.clone(), league.slug.clone()))
            .unwrap_or_default();
        Some(TeamInfo {
            name: main_team.name.clone(),
            slug: main_team.slug.clone(),
            reputation: main_team.reputation.world,
            league_name,
            league_slug,
        })
    }

    fn loan_contract(
        transfer: &DeferredTransfer,
        loan_end: NaiveDate,
        signing_date: NaiveDate,
        parent_team_id: u32,
        player: &Player,
        borrower_score: f32,
        parent_desire_to_develop: f32,
    ) -> PlayerClubContract {
        // Parent wage drives the loan split: borrower covers the majority,
        // parent keeps paying the rest of the player's existing contract.
        let parent_wage = player
            .contract
            .as_ref()
            .map(|c| c.salary)
            .or(transfer.agreed_annual_wage)
            .unwrap_or(1_000);
        // V2 split scales borrower share with their reputation/appetite and
        // softens it when the parent is loaning the player out for development
        // (a small parent club won't subsidise a Premier League borrower).
        let (borrower_wage, match_fee) = WageCalculator::loan_wage_split_v2(
            parent_wage,
            borrower_score,
            parent_desire_to_develop,
        );

        let borrower_wage = transfer
            .personal_terms
            .as_ref()
            .and_then(|terms| terms.borrower_wage)
            .unwrap_or(borrower_wage);
        let mut contract = PlayerClubContract::new_loan(
            borrower_wage,
            loan_end,
            transfer.selling_club_id,
            parent_team_id,
            transfer.buying_club_id,
        )
        // Stamp the day the spell began. Everything that judges a loan
        // reasons from elapsed time — the monthly playing-time audit gates
        // on `started` being present and silently skipped every real loan
        // while this was left `None`, and the club paper's loan column has
        // no way to say "two appearances in fourteen fixtures" without it.
        .starting_on(signing_date)
        .with_loan_recall(
            loan_end
                .checked_sub_signed(Duration::days(90))
                .unwrap_or(loan_end),
        );
        contract.set_loan_wage(borrower_wage, parent_wage);

        let match_fee = transfer
            .personal_terms
            .as_ref()
            .and_then(|terms| terms.loan_match_fee)
            .unwrap_or(match_fee);
        contract.loan_match_fee = (match_fee > 0).then_some(match_fee);

        if let Some(terms) = &transfer.personal_terms {
            if match_fee > 0
                && let Some(bonus) = terms.loan_start_bonus
            {
                contract
                    .loan_payments
                    .get_or_insert_with(Default::default)
                    .bonus = Some(bonus);
            }
            contract.loan_min_appearances = terms.loan_min_appearances;
            contract.loan_expected_fixtures = terms.loan_expected_fixtures;
            contract.loan_playing_time = terms.playing_time.clone();
            if let Some(candidate) = terms.arrival_assessment
                && let Some(offered) = candidate
                    .access
                    .private
                    .then_some(candidate.access.assessed)
                    .or_else(|| terms.loan_job.map(|j| j.term.start))
                && terms.playing_time.is_some()
                && candidate.level > 0
            {
                contract.loan_arrival_assessment = Some((offered, candidate.level));
                contract.loan_drills_confirmed =
                    candidate.access.private && candidate.access.confirmed;
                contract.plan_loan_review(signing_date);
            }
            if let Some(role) = terms.squad_status_promise {
                let status = role.as_squad_status();
                contract.squad_status = status.clone();
                contract.promised_squad_status = Some((status, signing_date));
            }
        }
        if let Some((future_fee, obligation)) = transfer.loan_future_fee {
            contract = contract.with_loan_future_fee(future_fee, obligation);
            if obligation && let Some(terms) = &transfer.personal_terms {
                contract
                    .loan_payments
                    .get_or_insert_with(Default::default)
                    .purchase = terms.annual_wage.zip(terms.contract_years);
            }
        }

        contract
    }

    fn return_player<W: MarketWorld>(
        data: &mut W,
        selling_country_id: u32,
        selling_club_id: u32,
        player: Player,
        credited_fee: f64,
        is_loan: bool,
    ) {
        if let Some(selling_country) = data.country_mut(selling_country_id)
            && let Some(selling_club) = selling_country
                .clubs
                .iter_mut()
                .find(|c| c.id == selling_club_id)
        {
            TransferExecution::add_to_main_team(selling_club, player);
            if is_loan {
                selling_club.finance.refund_loan_fee(credited_fee);
            } else {
                let share = ClubFinances::reinvest_share_for(&selling_club.philosophy);
                selling_club
                    .finance
                    .add_transfer_income_at(-credited_fee, share);
            }
        }
    }
}

/// Translates the offer's clause snapshot on a finalized transfer into
/// `PendingTransferClause` entries on the buying country's market. The
/// market settlement walk then resolves them daily (installments / date
/// triggers) or at end-of-season events (appearances / goals /
/// promotion). Loans don't pay installments — the loan-fee is a single
/// cash transfer, and any future-fee option/obligation is already
/// recorded on the contract — but loan bids DO carry appearance/goal
/// add-ons (Elite/Continental parents attach them at negotiation time),
/// and skipping the whole scheduler for loans made that promised money
/// phantom: it inflated the seller's bid ranking yet never existed to
/// pay. Performance add-ons are therefore scheduled for loans too, with
/// a loan-length expiry.
pub(crate) struct TransferClauseScheduler;

impl TransferClauseScheduler {
    pub(crate) fn schedule_for_transfer(
        market: &mut TransferMarket,
        transfer: &DeferredTransfer,
        date: NaiveDate,
    ) {
        let buyer = transfer.buying_club_id;
        let seller = transfer.selling_club_id;
        let player = transfer.player_id;
        // Performance add-ons fall away after 4 seasons for permanent
        // deals — long enough for realistic milestones, short enough to
        // keep the queue from accumulating forever on players who never
        // quite reach the threshold. A loan's add-ons can only be earned
        // while the loan runs, so they expire with the season.
        let addon_expiry_days: i64 = if transfer.is_loan { 400 } else { 365 * 4 };
        let addon_expiry = Some(
            date.checked_add_signed(Duration::days(addon_expiry_days))
                .unwrap_or(date),
        );

        let first = market.pending_clauses.len();
        let mut remaining = transfer.fee.max(0.0);
        for clause in &transfer.offer_clauses {
            match clause {
                TransferClause::Installments(amount, years) => {
                    // Loans pay no installments, and cross-country
                    // installments are collapsed into the upfront fee at
                    // completion (the settler runs on the buyer's country
                    // market and can't route a tranche to a foreign
                    // seller), so only schedule deferred tranches for
                    // domestic permanent deals.
                    if transfer.is_loan || transfer.selling_country_id != transfer.buying_country_id
                    {
                        continue;
                    }
                    if *years == 0 {
                        continue;
                    }
                    // Agree with the buyer's rounded fee less rounded cash
                    // today, including split clauses and over-sized offers.
                    let after = (remaining - amount.amount.max(0.0)).max(0.0);
                    let deferred = remaining.round() - after.round();
                    remaining = after;
                    market.schedule_installments(buyer, seller, player, deferred, *years, date);
                }
                TransferClause::AppearanceFee(amount, target) => {
                    let payout = amount.amount.max(0.0);
                    if payout <= 0.0 || *target == 0 {
                        continue;
                    }
                    market.schedule_performance_addon(
                        buyer,
                        seller,
                        player,
                        ClauseTrigger::AppearanceMilestone {
                            target_appearances: *target,
                        },
                        payout,
                        addon_expiry,
                        date,
                    );
                }
                TransferClause::GoalBonus(amount, target) => {
                    let payout = amount.amount.max(0.0);
                    if payout <= 0.0 || *target == 0 {
                        continue;
                    }
                    market.schedule_performance_addon(
                        buyer,
                        seller,
                        player,
                        ClauseTrigger::GoalMilestone {
                            target_goals: *target,
                        },
                        payout,
                        addon_expiry,
                        date,
                    );
                }
                TransferClause::PromotionBonus(amount) => {
                    let payout = amount.amount.max(0.0);
                    if payout <= 0.0 || transfer.is_loan {
                        continue;
                    }
                    market.schedule_performance_addon(
                        buyer,
                        seller,
                        player,
                        ClauseTrigger::Promotion,
                        payout,
                        // Promotion bonus expires after one season —
                        // it only pays for the *next* promotion the
                        // buying club achieves, not a future one years
                        // down the line.
                        Some(date.checked_add_signed(Duration::days(400)).unwrap_or(date)),
                        date,
                    );
                }
                // Sell-on / loan-option/obligation are already routed
                // via dedicated fields on DeferredTransfer and don't
                // belong in the pending-clauses queue.
                TransferClause::SellOnClause(_)
                | TransferClause::LoanOptionToBuy(_)
                | TransferClause::LoanObligationToBuy(_) => {}
            }
        }
        for clause in &mut market.pending_clauses[first..] {
            clause.is_loan = transfer.is_loan;
            if transfer.is_loan
                && let Some(end) = transfer
                    .personal_terms
                    .as_ref()
                    .and_then(|terms| terms.loan_end)
            {
                clause.expires_on = Some(end);
            }
        }
    }
}

/// A development purchase stays at home when the coach can use him or the
/// club promised him a shirt. Otherwise a funded, reachable placement can
/// supply the football for which the board signed him.
pub(crate) struct DevelopmentLoanPathway;

impl DevelopmentLoanPathway {
    /// Read the buyer's evidence before the world closes the completed scouting files.
    fn purchase_level(
        data: &SimulatorData,
        transfer: &DeferredTransfer,
        date: NaiveDate,
    ) -> Option<u8> {
        if transfer.is_loan {
            return None;
        }
        let country = data.country(transfer.buying_country_id)?;
        let (club, player) = Self::project(
            country,
            transfer.buying_club_id,
            transfer.player_id,
            transfer.personal_terms.as_ref(),
        )?;
        ArrivalProjection::development_loan_level(club, player, date)
    }

    fn stage_after_purchase_global(
        data: &mut SimulatorData,
        market: &OnceCell<DevelopmentMarket>,
        transfer: &DeferredTransfer,
        level: u8,
        date: NaiveDate,
    ) {
        let (buying_country_id, buying_club_id, player_id) = (
            transfer.buying_country_id,
            transfer.buying_club_id,
            transfer.player_id,
        );
        let Some(country) = data.country(buying_country_id) else {
            return;
        };
        let Some((club, player)) = Self::project(
            country,
            buying_club_id,
            player_id,
            transfer.personal_terms.as_ref(),
        ) else {
            return;
        };
        let market = market.get_or_init(|| DevelopmentMarket::world(data));
        let placement = Self::placement(club, player, country, market, level, date);
        let listed = placement.is_some_and(|(group, _)| {
            data.country_mut(buying_country_id)
                .is_some_and(|country| Self::stage(country, buying_club_id, player_id, group, date))
        });
        let places = placement.map_or([None; 3], |(_, places)| places);
        log::debug!(
            target: "recruitment_census",
            "placement_review day={date} player={player_id} owner={buying_club_id} listed={listed} identified={}",
            places.iter().flatten().count()
        );
        if listed {
            for destination in places
                .into_iter()
                .flatten()
                .filter(|d| d.available_from <= date && date < d.through)
            {
                let interested = LoanPipeline::contact_borrower(
                    data,
                    buying_club_id,
                    player_id,
                    destination.country,
                    destination.club,
                    Some(destination.loan_fee),
                    date,
                );
                log::debug!(
                    target: "recruitment_census",
                    "placement_invitation day={date} player={player_id} owner={buying_club_id} borrower={} enquiry={interested}",
                    destination.club
                );
                if interested {
                    break;
                }
            }
        }
    }

    pub(crate) fn stage_after_purchase(
        country: &mut Country,
        buying_club_id: u32,
        player_id: u32,
        personal_terms: Option<&PersonalTermsOffer>,
        date: NaiveDate,
    ) {
        let Some((club, player)) =
            Self::project(country, buying_club_id, player_id, personal_terms)
        else {
            return;
        };
        let Some(level) = ArrivalProjection::development_loan_level(club, player, date) else {
            return;
        };
        let fallback;
        let market = if let Some(market) = country.transfer_market.development.as_deref() {
            market
        } else {
            fallback = DevelopmentMarket::countries([&*country], date);
            &fallback
        };
        if let Some((group, _)) = Self::placement(club, player, country, market, level, date) {
            Self::stage(country, buying_club_id, player_id, group, date);
        }
    }

    fn project<'a>(
        country: &'a Country,
        buyer: u32,
        player: u32,
        terms: Option<&PersonalTermsOffer>,
    ) -> Option<(&'a Club, &'a Player)> {
        let club = country.clubs.iter().find(|c| c.id == buyer)?;
        let player = club.teams.main()?.players.iter().find(|p| p.id == player)?;
        let home_commitment = player.promised_at_home(buyer);
        let promised_backup = terms
            .and_then(|t| t.squad_status_promise)
            .is_some_and(|role| role.as_squad_status() == PlayerSquadStatus::MainBackupPlayer);
        if home_commitment || promised_backup {
            return None;
        }
        let role = terms
            .and_then(|t| t.squad_status_promise)
            .map(|r| r.as_squad_status())
            .or_else(|| player.contract.as_ref().map(|c| c.squad_status.clone()));
        if role.is_some_and(|r| {
            matches!(
                r,
                PlayerSquadStatus::KeyPlayer
                    | PlayerSquadStatus::FirstTeamRegular
                    | PlayerSquadStatus::FirstTeamSquadRotation
            )
        }) || !player.plan.as_ref().is_some_and(|p| {
            p.role == PlayerPlanRole::Development || p.mandate.prospect_appraisal.is_some()
        }) {
            return None;
        }
        Some((club, player))
    }

    fn placement(
        club: &Club,
        player: &Player,
        country: &Country,
        market: &DevelopmentMarket,
        level: u8,
        date: NaiveDate,
    ) -> Option<(PlayerFieldPositionGroup, [Option<ProspectDestination>; 3])> {
        let group = player.position().position_group();
        let projected = ArrivalProjection::home_share(country, club.id, player, date);
        let appraisal = player.mandate().and_then(|m| m.prospect_appraisal);
        if !appraisal.map_or(projected < 0.32, |a| a.placement_improves(projected)) {
            return None;
        }
        let capacity =
            DevelopmentCapacity::read(club, Some(country), market, Some(player.id), date);
        let value = LoanPipeline::listing_value(country, club, player, date);
        if let Some(plan) = appraisal {
            let places = capacity.likely_destinations(
                group,
                level,
                player.country_id,
                player.owner_wage(),
                value.amount,
                &plan.destinations,
            );
            return places[0].map(|_| (group, places));
        }
        capacity
            .external_place(
                group,
                level,
                player.country_id,
                player.owner_wage(),
                value.amount,
            )
            .then_some((group, [None; 3]))
    }

    fn stage(
        country: &mut Country,
        buying_club_id: u32,
        player_id: u32,
        group: PlayerFieldPositionGroup,
        date: NaiveDate,
    ) -> bool {
        Self::stage_development_loan(country, buying_club_id, player_id, group, date)
            && LoanPipeline::list_loan_out_candidate(country, buying_club_id, player_id, date)
    }

    fn stage_development_loan(
        country: &mut Country,
        buying_club_id: u32,
        player_id: u32,
        group: PlayerFieldPositionGroup,
        date: NaiveDate,
    ) -> bool {
        let Some(club) = country
            .clubs
            .iter_mut()
            .find(|club| club.id == buying_club_id)
        else {
            return false;
        };
        let already_staged = club
            .transfer_plan
            .loan_out_candidates
            .iter()
            .any(|candidate| candidate.player_id == player_id);
        if already_staged {
            return false;
        }
        club.on_pathway_loan_staged(player_id, LoanOutReason::DevelopmentPathway, date);
        if !club
            .transfer_plan
            .loan_out_candidates
            .iter()
            .any(|c| c.player_id == player_id)
        {
            return false;
        }
        debug!(
            "Development pathway: club {} stages player {} ({:?}) for a development loan",
            buying_club_id, player_id, group
        );
        for team in &mut club.teams.teams {
            if let Some(player) = team
                .players
                .players
                .iter_mut()
                .find(|player| player.id == player_id)
            {
                player.decision_history.add(
                    date,
                    "dec_board_loan_listed".to_string(),
                    "dec_reason_development_pathway".to_string(),
                    "dec_decided_board".to_string(),
                );
                break;
            }
        }
        true
    }
}

#[cfg(test)]
mod country_pair_execution_tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::builder::PlayerBuilder;
    use crate::competitions::global::GlobalCompetitions;
    use crate::continent::Continent;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::transfers::deal::offer::PersonalTermsOffer;
    use crate::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, Country, PersonAttributes,
        PlayerAttributes, PlayerCollection, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills, StaffCollection, Team, TeamCollection, TeamReputation, TrainingSchedule,
    };
    use chrono::NaiveTime;

    /// Fixture builder for the cross-country route-block tests. Grouped on
    /// a unit struct rather than free functions to follow the project's
    /// "no global helpers" convention.
    struct CountryPairFixtures;

    impl CountryPairFixtures {
        fn d(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }

        fn player(id: u32, country_id: u32) -> crate::Player {
            PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Test".to_string(), format!("P{id}")))
                .birth_date(Self::d(2001, 1, 1))
                .contract(Some(PlayerClubContract::new(100_000, Self::d(2030, 6, 30))))
                .country_id(country_id)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Striker,
                        level: 18,
                    }],
                })
                .player_attributes(PlayerAttributes::default())
                .build()
                .unwrap()
        }

        fn training_schedule() -> TrainingSchedule {
            TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            )
        }

        fn team(
            id: u32,
            club_id: u32,
            name: &str,
            slug: &str,
            league_id: u32,
            players: Vec<crate::Player>,
        ) -> Team {
            Team::builder()
                .id(id)
                .league_id(Some(league_id))
                .club_id(club_id)
                .name(name.to_string())
                .slug(slug.to_string())
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(2000, 2000, 4000))
                .training_schedule(Self::training_schedule())
                .build()
                .unwrap()
        }

        fn club(id: u32, name: &str, main_team: Team) -> Club {
            Club::new(
                id,
                name.to_string(),
                Location::new(1),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![main_team]),
                ClubFacilities::default(),
            )
        }

        fn league(id: u32, slug: &str) -> League {
            League::new(
                id,
                "L".to_string(),
                slug.to_string(),
                1,
                5500,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            )
        }

        fn country(id: u32, code: &str, slug: &str, league_id: u32, clubs: Vec<Club>) -> Country {
            Country::builder()
                .id(id)
                .code(code.to_string())
                .slug(slug.to_string())
                .name(slug.to_string())
                .continent_id(1)
                .reputation(5500)
                .leagues(LeagueCollection::new(vec![Self::league(league_id, slug)]))
                .clubs(clubs)
                .build()
                .unwrap()
        }

        /// Build a minimal two-country world: RU (Spartak, player 200) and
        /// UA (Dynamo Kyiv, no players). Returns `(data, transfer)` where
        /// the transfer represents Spartak loaning the prospect to Dynamo
        /// Kyiv. Caller can flip `is_loan` and the source/destination ids.
        fn ru_to_ua_world(date: NaiveDate) -> (SimulatorData, DeferredTransfer) {
            let spartak_player = Self::player(200, 100);
            let spartak_main = Self::team(
                11,
                100,
                "Spartak Moscow",
                "spartak",
                10,
                vec![spartak_player],
            );
            let spartak = Self::club(100, "Spartak Moscow", spartak_main);
            let ru = Self::country(1, "ru", "russia", 10, vec![spartak]);

            let dynamo_main = Self::team(21, 200, "Dynamo Kyiv", "dynamo-kyiv", 20, Vec::new());
            let dynamo = Self::club(200, "Dynamo Kyiv", dynamo_main);
            let ua = Self::country(2, "ua", "ukraine", 20, vec![dynamo]);

            let continent = Continent::new(1, "Europe".to_string(), vec![ru, ua], Vec::new());
            let data = SimulatorData::new(
                date.and_hms_opt(12, 0, 0).unwrap(),
                vec![continent],
                GlobalCompetitions::new(Vec::new()),
            );

            let transfer = DeferredTransfer {
                negotiation_id: None,
                player_id: 200,
                selling_country_id: 1,
                selling_club_id: 100,
                buying_country_id: 2,
                buying_club_id: 200,
                fee: 0.0,
                is_loan: true,
                agreed_annual_wage: Some(100_000),
                buying_league_reputation: 5500,
                sell_on_percentage: None,
                loan_future_fee: None,
                personal_terms: None as Option<PersonalTermsOffer>,
                offer_clauses: Vec::new(),
                mandate: None,
            };
            (data, transfer)
        }
    }

    /// Original report regression. A 19yo Spartak Moscow prospect loaned
    /// to Dynamo Kyiv after the 2022 cutoff must NOT complete: the
    /// execution chokepoint refuses cross-country RU↔UA on or after
    /// 2022-02-24, no matter how clean the staged DeferredTransfer is.
    /// The player stays at Spartak; the DreamMove framing therefore
    /// never reaches `process_transfer_shock` either, because no signing
    /// is staged.
    #[test]
    fn spartak_loan_to_dynamo_kyiv_after_2022_does_not_complete() {
        let date = CountryPairFixtures::d(2026, 3, 1);
        let (mut data, transfer) = CountryPairFixtures::ru_to_ua_world(date);
        let success = TransferExecutor::one(&mut data, &transfer, date);
        assert!(!success, "RU→UA loan must be refused after the 2022 cutoff");

        // Player stays at Spartak Moscow.
        let ru = data.country(1).expect("RU country present");
        let spartak = ru.clubs.iter().find(|c| c.id == 100).expect("Spartak");
        assert!(
            spartak.teams.contains_player(200),
            "blocked loan must leave the player on Spartak's roster"
        );

        // Player must not have arrived in Ukraine.
        let ua = data.country(2).expect("UA country present");
        let dynamo = ua.clubs.iter().find(|c| c.id == 200).expect("Dynamo");
        for team in &dynamo.teams.teams {
            assert!(
                !team.players.players.iter().any(|p| p.id == 200),
                "Dynamo Kyiv must not receive the loaned prospect"
            );
        }

        // Spartak's finances must not have been credited with the loan
        // fee — the move was refused before any money changed hands.
        assert_eq!(
            spartak.finance.balance.balance, 1_000_000,
            "refused loan must not credit the selling club"
        );
    }

    /// Permanent counterpart: a permanent transfer over the same route
    /// after the cutoff must also be refused, with the player staying
    /// at the selling club and the destination roster untouched.
    #[test]
    fn permanent_ru_to_ua_transfer_after_2022_does_not_complete() {
        let date = CountryPairFixtures::d(2026, 3, 1);
        let (mut data, mut transfer) = CountryPairFixtures::ru_to_ua_world(date);
        transfer.is_loan = false;
        transfer.fee = 5_000_000.0;
        let success = TransferExecutor::one(&mut data, &transfer, date);
        assert!(
            !success,
            "RU→UA permanent transfer must be refused after the 2022 cutoff"
        );

        let ru = data.country(1).unwrap();
        let spartak = ru.clubs.iter().find(|c| c.id == 100).unwrap();
        assert!(
            spartak.teams.contains_player(200),
            "blocked permanent transfer must leave the player on the source roster"
        );
    }

    /// Symmetric variant: UA→RU is also refused after the cutoff.
    #[test]
    fn ua_to_ru_loan_after_2022_does_not_complete() {
        let date = CountryPairFixtures::d(2026, 3, 1);
        let (mut data, mut transfer) = CountryPairFixtures::ru_to_ua_world(date);
        // Flip the direction so the source player sits in UA. The
        // fixture doesn't put a player in Dynamo's squad — synthesise
        // the inverse transfer by swapping ids only after seeding a
        // player into Dynamo's roster.
        let ua_player = CountryPairFixtures::player(201, 200);
        if let Some(country) = data.country_mut(2)
            && let Some(club) = country.clubs.iter_mut().find(|c| c.id == 200)
            && let Some(team) = club.teams.teams.first_mut()
        {
            team.players.add(ua_player);
        }
        transfer.player_id = 201;
        transfer.selling_country_id = 2;
        transfer.selling_club_id = 200;
        transfer.buying_country_id = 1;
        transfer.buying_club_id = 100;
        let success = TransferExecutor::one(&mut data, &transfer, date);
        assert!(
            !success,
            "UA→RU loan must be refused after the 2022 cutoff (symmetric)"
        );
    }

    /// Pre-cutoff: the route is open, so a clean DeferredTransfer goes
    /// through and the player ends up at the destination. Guards the
    /// no-historical-regression intent — the policy is date-gated.
    #[test]
    fn ru_to_ua_loan_before_2022_completes() {
        let date = CountryPairFixtures::d(2021, 6, 1);
        let (mut data, transfer) = CountryPairFixtures::ru_to_ua_world(date);
        let success = TransferExecutor::one(&mut data, &transfer, date);
        assert!(
            success,
            "RU→UA loan must complete on a pre-2022 simulation date"
        );

        // Player should now live in Ukraine.
        let ua = data.country(2).unwrap();
        let dynamo = ua.clubs.iter().find(|c| c.id == 200).unwrap();
        let arrived = dynamo
            .teams
            .teams
            .iter()
            .any(|t| t.players.players.iter().any(|p| p.id == 200));
        assert!(arrived, "pre-cutoff loan must place the player at Dynamo");
    }

    /// Pre-cutoff permanent counterpart for the same reason.
    #[test]
    fn ru_to_ua_permanent_before_2022_completes() {
        let date = CountryPairFixtures::d(2021, 6, 1);
        let (mut data, mut transfer) = CountryPairFixtures::ru_to_ua_world(date);
        transfer.is_loan = false;
        transfer.fee = 3_000_000.0;
        let success = TransferExecutor::one(&mut data, &transfer, date);
        assert!(
            success,
            "RU→UA permanent transfer must complete on a pre-2022 simulation date"
        );

        let ua = data.country(2).unwrap();
        let dynamo = ua.clubs.iter().find(|c| c.id == 200).unwrap();
        assert!(
            dynamo
                .teams
                .teams
                .iter()
                .any(|t| t.players.players.iter().any(|p| p.id == 200)),
            "pre-cutoff transfer must place the player at the destination"
        );
    }

    #[test]
    fn market_transfer_still_needs_international_clearance_until_eighteen() {
        let date = CountryPairFixtures::d(2021, 6, 1);
        let (mut data, mut transfer) = CountryPairFixtures::ru_to_ua_world(date);
        transfer.is_loan = false;
        data.player_mut(200).unwrap().birth_date = CountryPairFixtures::d(2003, 6, 2);

        assert!(!TransferExecutor::one(&mut data, &transfer, date));
        assert!(data.club(100).unwrap().teams.contains_player(200));
        assert!(TransferExecutor::one(
            &mut data,
            &transfer,
            date.succ_opt().unwrap()
        ));
    }

    #[test]
    fn selling_a_starter_through_the_executor_moves_the_man_behind_him_up() {
        use crate::PlayerClubContract;
        use crate::club::player::squad::PathwayStage;

        let date = CountryPairFixtures::d(2021, 6, 1);
        let (mut data, mut transfer) = CountryPairFixtures::ru_to_ua_world(date);
        transfer.is_loan = false;
        transfer.fee = 3_000_000.0;
        let mut heir = CountryPairFixtures::player(201, 100);
        heir.contract = Some(PlayerClubContract::new(
            50_000,
            CountryPairFixtures::d(2025, 6, 30),
        ));
        assert_eq!(heir.pathway_stage(), PathwayStage::Prospect);
        let sellers = &mut data.country_mut(1).unwrap().clubs[0].teams.teams[0];
        sellers.players.add(heir);
        // The coach's plan as the daily tick leaves it.
        sellers.revise_coach_squad_plan(date, None);

        assert!(TransferExecutor::one(&mut data, &transfer, date));

        let spartak = &data.country(1).unwrap().clubs[0];
        let heir = spartak.teams.teams[0].players.find(201).unwrap();
        assert!(
            matches!(
                heir.pathway_stage(),
                PathwayStage::Rotation | PathwayStage::Starter | PathwayStage::Core
            ),
            "the striker was sold and the only striker left is still a {:?}",
            heir.pathway_stage()
        );
    }

    /// Non-RU/UA cross-country routes are untouched by the policy at any
    /// date — only the configured RU↔UA pair is closed.
    #[test]
    fn other_cross_country_routes_remain_open_after_2022_cutoff() {
        // Reuse the world but flip the buyer to a country with code "es"
        // (not on the block list). Building a fresh world with Spain
        // would duplicate fixtures; mutating the existing UA country's
        // code to a non-blocked value keeps the test compact and proves
        // the gate predicates on country code only.
        let date = CountryPairFixtures::d(2026, 3, 1);
        let (mut data, transfer) = CountryPairFixtures::ru_to_ua_world(date);
        if let Some(country) = data.country_mut(2) {
            country.code = "es".to_string();
        }
        let success = TransferExecutor::one(&mut data, &transfer, date);
        assert!(
            success,
            "non-RU/UA cross-country route must complete regardless of the cutoff date"
        );
    }
}

#[cfg(test)]
mod development_pathway_tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::board::mandate::{MandateAuthor, MandatePurpose};
    use crate::club::player::builder::PlayerBuilder;
    use crate::competitions::global::GlobalCompetitions;
    use crate::continent::Continent;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::transfers::deal::negotiation::NegotiationStatus;
    use crate::transfers::market::{TransferListingStatus, TransferListingType};
    use crate::transfers::pipeline::LoanOutReason as PipelineLoanOutReason;
    use crate::transfers::pipeline::LoanOutStatus;
    use crate::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes,
        PlayerAttributes, PlayerCollection, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills, StaffCollection, Team, TeamCollection, TeamReputation, TrainingSchedule,
    };
    use chrono::NaiveTime;
    use std::slice::from_ref;

    /// Domestic prospect-purchase world: a National-tier seller holds the
    /// young player; an Elite buyer with a deep forward group buys him.
    /// Wrapped in a unit struct per the project's no-free-helpers rule.
    struct DevPathwayFixtures;

    impl DevPathwayFixtures {
        const SELLER_ID: u32 = 100;
        const BUYER_ID: u32 = 200;
        const PROSPECT_ID: u32 = 500;

        fn manager(id: u32, day: NaiveDate) -> crate::Staff {
            use crate::club::staff::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};
            let mut coach = StaffStub::build();
            coach.id = id;
            coach.contract = Some(StaffClubContract::new(
                1,
                day + chrono::Duration::days(730),
                StaffPosition::Manager,
                StaffStatus::Active,
            ));
            coach
        }

        fn d(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }

        fn date() -> NaiveDate {
            Self::d(2026, 7, 5)
        }

        fn player(id: u32, birth_year: i32, level: u8) -> Player {
            let mut attrs = PlayerAttributes {
                current_ability: level,
                ..Default::default()
            };
            // A prospect is a player somebody can see something in. Without
            // a ceiling the club is buying a body, and the pathway it lands
            // on says so.
            attrs.potential_ability = level.saturating_add(40);
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Dev".to_string(), format!("P{id}")))
                .birth_date(Self::d(birth_year, 1, 1))
                .country_id(1)
                .attributes(PersonAttributes::default())
                // The depth charts a loan is priced against are observable,
                // so the fixture moves the skills they are read from.
                .skills(PlayerSkills::flat_for_ability(level))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Striker,
                        level: 16,
                    }],
                })
                .player_attributes(attrs)
                .build()
                .unwrap();
            use crate::club::player::statistics::TestDisplay;
            let date = Self::date();
            if birth_year >= 2004 {
                TestDisplay::growing(&mut player, date, level.saturating_sub(12), level);
            } else {
                TestDisplay::at_level(&mut player, date, level);
            }
            player.statistics.played = player.statistics.appearance_evidence().len() as u16;
            player
        }

        fn team(id: u32, club_id: u32, rep: u16, players: Vec<Player>) -> Team {
            Team::builder()
                .id(id)
                .league_id(Some(10))
                .club_id(club_id)
                .name(format!("Team {id}"))
                .slug(format!("team-{id}"))
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(rep, rep, rep))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap()
        }

        fn club(id: u32, name: &str, team: Team) -> Club {
            Club::new(
                id,
                name.to_string(),
                Location::new(1),
                ClubFinances::new(50_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![team]),
                ClubFacilities::default(),
            )
        }

        /// Buyer roster: three senior forwards clearly above the
        /// prospect's level, so the "blocked by depth" gate fires.
        fn buyer(rep: u16) -> Club {
            let starter = if rep >= 7000 { 130 } else { 48 };
            let forwards = vec![
                Self::player(201, 1998, starter),
                Self::player(202, 1999, starter - 2),
                Self::player(203, 2000, starter - 5),
            ];
            Self::club(
                Self::BUYER_ID,
                "Buyer",
                Self::team(21, Self::BUYER_ID, rep, forwards),
            )
        }

        /// Goalkeeper variant of [`Self::player`] — same profile, GK slot.
        fn gk_player(id: u32, birth_year: i32, ca: u8) -> Player {
            let attrs = PlayerAttributes {
                current_ability: ca,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Dev".to_string(), format!("GK{id}")))
                .birth_date(Self::d(birth_year, 1, 1))
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Goalkeeper,
                        level: 16,
                    }],
                })
                .player_attributes(attrs)
                .build()
                .unwrap();
            use crate::club::player::statistics::TestDisplay;
            TestDisplay::at_level(
                &mut player,
                NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                ca,
            );
            player
        }

        /// Buyer whose two senior keepers sit clearly above the prospect, so
        /// the GK `blocked_depth_for` gate (1 clearly-better keeper) fires.
        fn gk_buyer(rep: u16) -> Club {
            let keepers = vec![
                Self::gk_player(201, 1996, 150),
                Self::gk_player(202, 1997, 148),
            ];
            Self::club(
                Self::BUYER_ID,
                "Buyer",
                Self::team(21, Self::BUYER_ID, rep, keepers),
            )
        }

        /// Like [`Self::world`] but the prospect is a GOALKEEPER and the buyer
        /// is keeper-deep — used to prove the keeper half of the development-
        /// loan pathway now that GK prospects can be signed.
        fn gk_world(buyer_rep: u16, birth_year: i32) -> (SimulatorData, DeferredTransfer) {
            let prospect = Self::gk_player(Self::PROSPECT_ID, birth_year, 60);
            let seller = Self::club(
                Self::SELLER_ID,
                "Seller",
                Self::team(11, Self::SELLER_ID, 5000, vec![prospect]),
            );
            let buyer = Self::gk_buyer(buyer_rep);

            let league = League::new(
                10,
                "L".to_string(),
                "league".to_string(),
                1,
                5500,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            );
            let country = Country::builder()
                .id(1)
                .code("en".to_string())
                .slug("england".to_string())
                .name("england".to_string())
                .continent_id(1)
                .reputation(5500)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![seller, buyer])
                .build()
                .unwrap();
            let continent = Continent::new(1, "Europe".to_string(), vec![country], Vec::new());
            let data = SimulatorData::new(
                Self::date().and_hms_opt(12, 0, 0).unwrap(),
                vec![continent],
                GlobalCompetitions::new(Vec::new()),
            );

            let transfer = DeferredTransfer {
                negotiation_id: None,
                player_id: Self::PROSPECT_ID,
                selling_country_id: 1,
                selling_club_id: Self::SELLER_ID,
                buying_country_id: 1,
                buying_club_id: Self::BUYER_ID,
                fee: 2_000_000.0,
                is_loan: false,
                agreed_annual_wage: Some(100_000),
                buying_league_reputation: 5500,
                sell_on_percentage: Some(0.15),
                loan_future_fee: None,
                personal_terms: None,
                offer_clauses: Vec::new(),
                mandate: None,
            };
            (data, transfer)
        }

        /// A player farmed out by the buyer: lives on a foreign roster
        /// with a borrower-side loan contract pointing back at the buyer.
        fn loaned_out_by_buyer(id: u32) -> Player {
            let mut p = Self::player(id, 1999, 80);
            p.contract_loan = Some(PlayerClubContract::new_loan(
                100_000,
                Self::d(2027, 5, 31),
                Self::BUYER_ID,
                21,
                Self::FARM_CLUB_ID,
            ));
            p
        }

        const FARM_CLUB_ID: u32 = 300;

        /// Second country whose club rosters `loanees` strikers the
        /// buyer has farmed out cross-border.
        fn foreign_country(loanees: usize) -> Country {
            let players: Vec<Player> = (0..loanees)
                .map(|i| Self::loaned_out_by_buyer(900 + i as u32))
                .collect();
            let club = Self::club(
                Self::FARM_CLUB_ID,
                "Farm",
                Self::team(31, Self::FARM_CLUB_ID, 3000, players),
            );
            let league = League::new(
                20,
                "L2".to_string(),
                "league-2".to_string(),
                2,
                3000,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            );
            Country::builder()
                .id(2)
                .code("es".to_string())
                .slug("spain".to_string())
                .name("spain".to_string())
                .continent_id(1)
                .reputation(4000)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![club])
                .build()
                .unwrap()
        }

        /// Like [`Self::world`], plus a second country whose club holds
        /// `foreign_loanees` players the buyer already farmed out at the
        /// prospect's position group.
        fn world_with_foreign_loanees(foreign_loanees: usize) -> (SimulatorData, DeferredTransfer) {
            Self::world_impl(
                8500,
                2008,
                None,
                vec![Self::foreign_country(foreign_loanees)],
            )
        }

        /// Build the world and the staged permanent transfer for a
        /// prospect born in `birth_year` (controls age at completion).
        fn world(
            buyer_rep: u16,
            birth_year: i32,
            personal_terms: Option<PersonalTermsOffer>,
        ) -> (SimulatorData, DeferredTransfer) {
            Self::world_impl(buyer_rep, birth_year, personal_terms, Vec::new())
        }

        fn world_impl(
            buyer_rep: u16,
            birth_year: i32,
            personal_terms: Option<PersonalTermsOffer>,
            extra_countries: Vec<Country>,
        ) -> (SimulatorData, DeferredTransfer) {
            let prospect = Self::player(Self::PROSPECT_ID, birth_year, 60);
            let seller = Self::club(
                Self::SELLER_ID,
                "Seller",
                Self::team(11, Self::SELLER_ID, 5000, vec![prospect]),
            );
            let buyer = Self::buyer(buyer_rep);

            let league = League::new(
                10,
                "L".to_string(),
                "league".to_string(),
                1,
                5500,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            );
            let country = Country::builder()
                .id(1)
                .code("en".to_string())
                .slug("england".to_string())
                .name("england".to_string())
                .continent_id(1)
                .reputation(5500)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![seller, buyer])
                .build()
                .unwrap();
            let mut countries = vec![country];
            countries.extend(extra_countries);
            let continent = Continent::new(1, "Europe".to_string(), countries, Vec::new());
            let data = SimulatorData::new(
                Self::date().and_hms_opt(12, 0, 0).unwrap(),
                vec![continent],
                GlobalCompetitions::new(Vec::new()),
            );

            let transfer = DeferredTransfer {
                negotiation_id: None,
                player_id: Self::PROSPECT_ID,
                selling_country_id: 1,
                selling_club_id: Self::SELLER_ID,
                buying_country_id: 1,
                buying_club_id: Self::BUYER_ID,
                fee: 2_000_000.0,
                is_loan: false,
                agreed_annual_wage: Some(100_000),
                buying_league_reputation: 5500,
                sell_on_percentage: Some(0.15),
                loan_future_fee: None,
                personal_terms,
                offer_clauses: Vec::new(),
                mandate: None,
            };
            (data, transfer)
        }

        fn dev_candidates(data: &SimulatorData) -> usize {
            data.country(1)
                .unwrap()
                .clubs
                .iter()
                .find(|c| c.id == Self::BUYER_ID)
                .unwrap()
                .transfer_plan
                .loan_out_candidates
                .iter()
                .filter(|c| {
                    c.player_id == Self::PROSPECT_ID
                        && c.reason == PipelineLoanOutReason::DevelopmentPathway
                })
                .count()
        }
    }

    #[test]
    fn a_scouted_outside_prospect_is_approached_for_and_registered_with_the_youth_team() {
        use crate::club::staff::perception::AbilityEstimator;
        use crate::shared::{Currency, CurrencyValue};
        use crate::transfers::MarketMap;
        use crate::transfers::pipeline::{
            DetailedScoutingReport, ReportBasis, ScoutingRecommendation, ShortlistCandidate,
            ShortlistCandidateStatus, TransferNeedPriority, TransferNeedReason, TransferRequest,
            TransferRequestSource, TransferShortlist,
        };
        let date = DevPathwayFixtures::date();
        let (mut data, mut transfer) = DevPathwayFixtures::world(8500, 2009, None);
        let id = transfer.player_id;
        let owner = transfer.buying_club_id;
        let country = data.country_mut(transfer.selling_country_id).unwrap();
        let mut lower_league = country.leagues.leagues[0].clone();
        lower_league.id = 12;
        lower_league.slug = "second-division".to_string();
        lower_league.settings.tier = 2;
        lower_league.reputation = 3500;
        country.leagues.leagues.push(lower_league);
        data.club_mut(transfer.selling_club_id)
            .unwrap()
            .teams
            .main_mut()
            .unwrap()
            .league_id = Some(12);
        let player = data.player_mut(id).unwrap();
        player.contract = Some(PlayerClubContract::new(
            20_000,
            DevPathwayFixtures::d(2029, 6, 30),
        ));
        let basis = ReportBasis::recorded(player, date);
        let level = AbilityEstimator::level_on(player, date);
        let buyer = data.club_mut(owner).unwrap();
        let mut youth = DevPathwayFixtures::team(22, owner, 4500, vec![]);
        youth.team_type = TeamType::U18;
        youth.staffs.push(DevPathwayFixtures::manager(801, date));
        buyer.teams.teams.push(youth);
        buyer
            .teams
            .main_mut()
            .unwrap()
            .staffs
            .push(DevPathwayFixtures::manager(800, date));
        buyer
            .teams
            .main_mut()
            .unwrap()
            .staffs
            .responsibility
            .incoming_transfers
            .finalize_youth_team_signings = Some(801);
        for n in 0..47 {
            let mut defender = DevPathwayFixtures::player(1000 + n, 1998, 104);
            defender.positions.positions[0].position = PlayerPositionType::DefenderCenter;
            buyer.teams.main_mut().unwrap().players.add(defender);
        }
        assert!(!ClubView::can_accept_player(buyer));
        buyer.finance.transfer_budget = Some(CurrencyValue::new(8_000_000.0, Currency::Usd));
        buyer.finance.wage_budget = Some(CurrencyValue::new(3_000_000.0, Currency::Usd));
        let plan = &mut buyer.transfer_plan;
        plan.initialized = true;
        plan.max_concurrent_negotiations = 2;
        let mut request = TransferRequest::new(
            13,
            PlayerPositionType::Striker,
            TransferNeedPriority::Optional,
            TransferNeedReason::DevelopmentSigning,
            35,
            75,
            4_000_000.0,
        );
        request.source = TransferRequestSource::YouthTeam {
            team: 22,
            coach: 801,
            max_age: 18,
        };
        request.preferred_age_max = 18;
        request.promised_status = PlayerSquadStatus::HotProspectForTheFuture;
        plan.transfer_requests.push(request);
        plan.scouting_reports.push(DetailedScoutingReport {
            basis: Some(basis.clone()),
            player_id: id,
            assignment_id: 1,
            assessed_ability: level,
            assessed_potential: 185,
            confidence: 0.95,
            estimated_value: 150_000.0,
            recommendation: ScoutingRecommendation::Buy,
            role_fit: 1.0,
            risk_flags: vec![],
        });
        plan.shortlists.push(
            TransferShortlist::new(13, 4_000_000.0).with_candidates(vec![ShortlistCandidate {
                basis: Some(basis),
                player_id: id,
                score: 0.95,
                estimated_fee: 150_000.0,
                status: ShortlistCandidateStatus::Available,
            }]),
        );
        let country = data.country_mut(1).unwrap();
        country.transfer_market.transfer_window_open = true;
        ApproachPass::initiate_negotiations(country, &MarketMap::default(), date);
        let talk = country
            .transfer_market
            .negotiations
            .values()
            .find(|t| t.player_id == id)
            .expect("club opens a youth enquiry");
        assert!(!talk.is_loan);
        assert_eq!(talk.negotiator_staff_id, Some(801));
        assert_eq!(
            talk.mandate.unwrap().prospect_appraisal.unwrap().youth_team,
            Some(22)
        );
        let terms = talk.current_offer.personal_terms.as_ref().unwrap();
        assert_eq!(terms.agreed_youth_team(), Some(22));
        transfer.personal_terms = Some(terms.clone());
        transfer.mandate = talk.mandate;
        transfer.fee = talk.current_offer.base_fee.amount;
        assert!(TransferExecutor::one(&mut data, &transfer, date));
        let club = data.club(owner).unwrap();
        assert_eq!(
            club.teams.find_team_with_player(id).unwrap().team_type,
            TeamType::U18
        );
        assert_eq!(DevPathwayFixtures::dev_candidates(&data), 0);
    }

    /// Headline pathway: an 18-year-old bought permanently by an Elite
    /// club lands on the buyer's loan list with the DevelopmentPathway
    /// reason — and the candidate survives the post-transfer interest
    /// sweep that `execute_transfer` runs (ownership-aware cleanup).
    #[test]
    fn realised_development_sale_reconciles_paid_wages_fees_and_signing_costs() {
        use crate::club::board::mandate::{MandateAuthor, MandatePurpose};
        use crate::context::{GlobalContext, SimulationContext};
        for net in [-300_000, 0, 400_000] {
            let terms = PersonalTermsOffer {
                annual_wage: Some(120_000),
                signing_bonus: Some(3_000),
                agent_fee: Some(2_000),
                ..Default::default()
            };
            let (mut data, mut purchase) = DevPathwayFixtures::world(8500, 2008, Some(terms));
            let (date, id) = (DevPathwayFixtures::date(), purchase.player_id);
            purchase.sell_on_percentage = None;
            let group = data.player(id).unwrap().position().position_group();
            purchase.mandate = Some(SigningMandate::new(
                MandatePurpose::Prospect,
                group,
                18,
                date,
                MandateAuthor::Board,
            ));
            let owner = purchase.buying_club_id;
            let initial = data.club(owner).unwrap().finance.balance.balance;
            assert!(TransferExecutor::one(&mut data, &purchase, date));
            let club = data.club_mut(owner).unwrap();
            assert_eq!(initial - club.finance.balance.balance, 2_002_000);
            assert_eq!(
                club.finance.development.players[&id][0].realised_net(),
                None
            );
            let payday = DevPathwayFixtures::d(2026, 8, 1);
            let ctx =
                GlobalContext::new(SimulationContext::new(payday.and_hms_opt(0, 0, 0).unwrap()))
                    .with_country(1)
                    .with_club(owner, "Owner");
            club.simulate(ctx);
            let h = &club.finance.development.players[&id][0];
            assert_eq!((h.wages, h.signing_bonus, h.agent), (10_000, 3_000, 2_000));
            let cost = 2_000_000 + h.wages + h.signing_bonus + h.agent;
            let cash = club.finance.balance.balance;
            let price = (cost + net) as f64;
            let sale = DeferredTransfer::unnegotiated(
                id,
                1,
                owner,
                1,
                purchase.selling_club_id,
                price,
                5500,
                None,
            );
            let sold = DevPathwayFixtures::d(2026, 8, 18);
            let buyer = data.club_mut(sale.buying_club_id).unwrap();
            buyer.finance.transfer_budget = None;
            assert!(
                TransferExecutor::can_register(&data, &sale, price, sold),
                "buyer can register at {price}"
            );
            assert!(
                data.club(owner).unwrap().teams.contains_player(id),
                "still owned before sale"
            );
            assert!(TransferExecutor::one(&mut data, &sale, sold));
            assert!(!TransferExecutor::one(&mut data, &sale, sold));
            let book = &data.club(owner).unwrap().finance;
            let h = &book.development.players[&id][0];
            assert_eq!(book.balance.balance - cash, price as i64);
            assert_eq!(h.acquisition, Some(2_000_000));
            assert_eq!(h.realised_net(), Some(net));
        }
    }

    #[test]
    fn promotion_contender_keeps_its_starter_only_when_both_registrations_can_complete() {
        use crate::club::board::mandate::{MandateAuthor, MandatePurpose};
        use crate::club::player::ManagerPromiseKind;
        use crate::country::result::CountryResult;
        use crate::league::LeagueTable;
        use crate::shared::{Currency, CurrencyValue};
        use crate::transfers::TransferType;
        use crate::transfers::deal::retention::LoanBack;
        use crate::transfers::gate::appraisal::PlayerStance;
        let (mut data, mut sale) = DevPathwayFixtures::world_with_foreign_loanees(0);
        let day = DevPathwayFixtures::d(2027, 1, 10);
        let maturity = DevPathwayFixtures::d(2029, 6, 30);
        let country = data.country_mut(1).unwrap();
        let league = &mut country.leagues.leagues[0];
        league.settings.promotion_spots = 2;
        league.settings.tier = 2;
        league.table = LeagueTable::new(&[11, 12, 13, 14]);
        league.table.rows[0].played = 20;
        country.clubs[1].teams.teams[0].staffs =
            StaffCollection::new(vec![DevPathwayFixtures::manager(88, day)]);
        let seller = &mut country.clubs[0];
        let promised_on = day - chrono::Duration::days(20);
        let mut coach = DevPathwayFixtures::manager(7392, day);
        coach.player_joined_at(sale.player_id, seller.id, 18, promised_on);
        seller.teams.teams[0].staffs = StaffCollection::new(vec![coach]);
        let player = seller.teams.teams[0]
            .players
            .find_mut(sale.player_id)
            .unwrap();
        player.contract = Some(PlayerClubContract::new(60_000, maturity));
        player.last_transfer_date = Some(promised_on);
        player.decision_history.last_mentoring_session = Some((promised_on, 7392, true));
        player.is_force_match_selection = true;
        player.happiness.appearances_tracked = 20;
        player.happiness.starter_ratio = 0.81;
        player.happiness.eligible_official_matches_since_join = 20;
        player.happiness.starts_since_join = 16;
        player.happiness.official_minutes_since_join = 1458;
        player.record_promise_full(
            ManagerPromiseKind::StartingRole,
            promised_on,
            90,
            Some(7392),
            Some(60),
            false,
        );
        let player = seller.teams.teams[0].players.find(sale.player_id).unwrap();
        let group = player.position().position_group();
        let mut back = LoanBack::propose(
            country,
            &country.clubs[0],
            country.clubs[0].teams.teams[0]
                .players
                .find(sale.player_id)
                .unwrap(),
            100_000,
            day,
        )
        .unwrap();
        assert_eq!(back.until, DevPathwayFixtures::d(2027, 5, 31));
        let terms = PersonalTermsOffer {
            home_share: Some(0.12),
            annual_wage: Some(100_000),
            agent_fee: Some(2_000),
            signing_bonus: Some(3_000),
            ..Default::default()
        };
        assert!(back.accepts(&PlayerStance::neutral(), &terms, day));
        let regular = PersonalTermsOffer {
            squad_status_promise: Some(PromisedSquadStatus::FirstTeamRegular),
            ..terms.clone()
        };
        assert!(!back.accepts(&PlayerStance::neutral(), &regular, day));
        back.agreed_on = Some(day);
        sale.personal_terms = Some(PersonalTermsOffer {
            loan_back: Some(back.clone()),
            ..terms
        });
        sale.mandate = Some(SigningMandate::new(
            MandatePurpose::Prospect,
            group,
            18,
            day,
            MandateAuthor::Board,
        ));
        let opening: Vec<_> = data
            .country(1)
            .unwrap()
            .clubs
            .iter()
            .map(|c| c.finance.balance.balance)
            .collect();
        let seller = data.club_mut(sale.selling_club_id).unwrap();
        seller.finance.wage_budget = Some(CurrencyValue::new(30_000.0, Currency::Usd));
        for _ in 0..2 {
            assert!(!TransferExecutor::one(&mut data, &sale, day));
            let clubs = &data.country(1).unwrap().clubs;
            assert_eq!(clubs[0].finance.balance.balance, opening[0]);
            assert_eq!(clubs[1].finance.balance.balance, opening[1]);
            assert!(
                !clubs[0].teams.teams[0]
                    .players
                    .find(sale.player_id)
                    .unwrap()
                    .is_on_loan()
            );
        }
        data.club_mut(sale.selling_club_id)
            .unwrap()
            .finance
            .wage_budget = Some(CurrencyValue::new(100_000.0, Currency::Usd));
        // A second medical cleared in another market before this sale.
        // After the loan back, the old seller still fields him but no
        // longer owns him. The stale sale must not break the new loan.
        let mut rival = sale.clone();
        rival.personal_terms = None;
        rival.buying_country_id = 2;
        rival.buying_club_id = DevPathwayFixtures::FARM_CLUB_ID;
        let cash = data
            .club(rival.buying_club_id)
            .unwrap()
            .finance
            .balance
            .balance;
        assert!(TransferExecutor::can_register(
            &data, &rival, rival.fee, day
        ));
        assert!(TransferExecutor::one(&mut data, &sale, day));
        assert!(!TransferExecutor::one(&mut data, &sale, day));
        assert!(!TransferExecutor::one(&mut data, &rival, day));
        assert_eq!(
            data.club(rival.buying_club_id)
                .unwrap()
                .finance
                .balance
                .balance,
            cash
        );
        let country = data.country(1).unwrap();
        let player = country.clubs[0].teams.teams[0]
            .players
            .find(sale.player_id)
            .unwrap();
        assert_eq!(player.parent_club_id(), Some(sale.buying_club_id));
        let original_coach = country.clubs[0].teams.teams[0].staffs.head_coach();
        let record = original_coach.dossiers.get(sale.player_id).unwrap();
        assert_eq!(
            record.spells, 1,
            "an immediate loan back keeps the existing working spell"
        );
        assert!(record.open);
        assert!(
            country.clubs[1].teams.teams[0]
                .staffs
                .head_coach()
                .dossiers
                .get(sale.player_id)
                .is_none()
        );
        assert_eq!(player.happiness.eligible_official_matches_since_join, 20);
        assert_eq!(player.happiness.official_minutes_since_join, 1458);
        assert_eq!(player.playing_squad_since(), Some(promised_on));
        assert_eq!(player.last_transfer_date(), Some(day));
        assert_eq!(
            player.decision_history.last_mentoring_session,
            Some((promised_on, 7392, true))
        );
        assert!(player.is_force_match_selection);
        let opening_loan = player.loan_spell_record(day);
        assert_eq!(
            (
                opening_loan.eligible_fixtures,
                opening_loan.starts,
                opening_loan.minutes
            ),
            (0, 0, 0)
        );
        assert!(player.loan_involvement(day).is_none());
        assert!(country.clubs[0].key_departures.is_empty());
        assert!(
            player
                .promises()
                .iter()
                .any(|term| term.made_by_staff_id == Some(7392) && term.made_on == promised_on)
        );
        assert_eq!(player.contract.as_ref().unwrap().salary, 100_000);
        assert_eq!(player.roster_wage(), 60_000);
        assert_eq!(player.owner_wage(), 40_000);
        assert_eq!(
            player.contract_loan.as_ref().unwrap().expiration,
            back.until
        );
        assert_eq!(
            country.clubs[0].finance.balance.balance - opening[0],
            sale.fee as i64
        );
        assert_eq!(
            opening[1] - country.clubs[1].finance.balance.balance,
            sale.fee as i64 + 2_000
        );
        let holding = &country.clubs[1].finance.development.players[&sale.player_id][0];
        assert_eq!(holding.acquisition, Some(sale.fee as i64));
        assert_eq!(holding.agent, 2_000);
        assert_eq!(holding.realised_net(), None);
        assert_eq!(
            country
                .transfer_market
                .transfer_history
                .iter()
                .filter(|row| matches!(row.transfer_type, TransferType::Loan(_)))
                .count(),
            1
        );
        let borrower = data.club_mut(sale.selling_club_id).unwrap();
        let retained = borrower
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(sale.player_id)
            .unwrap();
        retained.happiness.eligible_official_matches_since_join += 2;
        retained.happiness.starts_since_join += 1;
        retained.happiness.official_minutes_since_join += 83;
        CountryResult::process_loan_returns(&mut data, 1, back.until);
        let country = data.country(1).unwrap();
        let former = country.clubs[0].teams.main().unwrap();
        assert!(former.players.find(sale.player_id).is_none());
        assert!(
            !former
                .staffs
                .head_coach()
                .dossiers
                .get(sale.player_id)
                .unwrap()
                .open
        );
        let arrived = country.clubs[1]
            .teams
            .iter()
            .find_map(|team| team.players.find(sale.player_id))
            .unwrap();
        assert_eq!(arrived.last_transfer_date(), Some(back.until));
        assert!(!arrived.is_force_match_selection);
        let spell = arrived
            .statistics_history
            .completed_loans
            .last()
            .unwrap()
            .spell;
        assert_eq!(
            (spell.eligible_fixtures, spell.starts, spell.minutes),
            (2, 1, 83)
        );
    }

    #[test]
    fn bought_development_prospect_is_staged_for_loan_out() {
        let (mut data, transfer) = DevPathwayFixtures::world(8500, 2008, None);
        let date = DevPathwayFixtures::date();

        let success = TransferExecutor::one(&mut data, &transfer, date);
        assert!(success, "domestic permanent transfer must complete");

        let country = data.country(1).unwrap();
        let buyer = country
            .clubs
            .iter()
            .find(|c| c.id == DevPathwayFixtures::BUYER_ID)
            .unwrap();
        assert!(
            buyer.teams.contains_player(DevPathwayFixtures::PROSPECT_ID),
            "prospect must be on the buyer's roster"
        );
        assert_eq!(
            DevPathwayFixtures::dev_candidates(&data),
            1,
            "buyer must stage exactly one DevelopmentPathway loan-out candidate"
        );
    }

    #[test]
    fn free_development_arrival_uses_the_same_loan_staging_as_a_purchase() {
        use crate::country::result::transfers::free::{
            GlobalFreeAgentPool, GlobalFreeAgentSigning,
        };
        use crate::transfers::deal::reason::TransferReason;
        use crate::transfers::pipeline::TransferNeedReason;

        let (mut data, transfer) = DevPathwayFixtures::world(8500, 2008, None);
        let id = transfer.player_id;
        let player = data.country_mut(1).unwrap().clubs[0]
            .teams
            .main_mut()
            .unwrap()
            .players
            .take_player(&id)
            .unwrap();
        data.free_agents.push(player);
        let signing = GlobalFreeAgentSigning {
            agreed_terms: None,
            negotiation_id: None,
            player_id: id,
            player_name: "Prospect".into(),
            buying_country_id: 1,
            buying_club_id: transfer.buying_club_id,
            reason: TransferReason::key(
                TransferNeedReason::DevelopmentSigning.as_signing_reason_key(),
            ),
            terms: None,
        };
        assert!(GlobalFreeAgentPool::execute_signing(
            &mut data,
            &signing,
            DevPathwayFixtures::date(),
            &[]
        ));
        assert_eq!(DevPathwayFixtures::dev_candidates(&data), 1);
    }

    /// A 27-year-old bought the same way gets a CompeteForStarting plan,
    /// not Development — the same-window loan-out path stays closed for
    /// normal senior signings.
    #[test]
    fn senior_signing_is_not_staged_for_development_loan() {
        let (mut data, mut transfer) = DevPathwayFixtures::world(8500, 1999, None);
        transfer.mandate = Some(SigningMandate::new(
            MandatePurpose::Starter,
            PlayerFieldPositionGroup::Forward,
            27,
            DevPathwayFixtures::date(),
            MandateAuthor::Manager,
        ));
        let date = DevPathwayFixtures::date();

        assert!(TransferExecutor::one(&mut data, &transfer, date));
        assert_eq!(
            DevPathwayFixtures::dev_candidates(&data),
            0,
            "senior signings must not enter the development-loan pathway"
        );
    }

    /// A promised first-team role blocks the pathway — the buyer
    /// committed minutes, so an immediate loan-out would break the
    /// promise.
    #[test]
    fn promised_regular_football_blocks_staging() {
        let terms = PersonalTermsOffer {
            annual_wage: Some(100_000),
            contract_years: Some(5),
            squad_status_promise: Some(PromisedSquadStatus::FirstTeamRegular),
            ..PersonalTermsOffer::default()
        };
        let (mut data, transfer) = DevPathwayFixtures::world(8500, 2008, Some(terms));
        let date = DevPathwayFixtures::date();

        assert!(TransferExecutor::one(&mut data, &transfer, date));
        assert_eq!(
            DevPathwayFixtures::dev_candidates(&data),
            0,
            "a promised first-team role must keep the prospect at the club"
        );
    }

    /// A small (Regional) buyer fields the teenager instead of farming
    /// him out — the pathway is a big-club / selling-academy instrument.
    #[test]
    fn small_club_buyer_is_not_staged() {
        let (mut data, transfer) = DevPathwayFixtures::world(3500, 2008, None);
        let date = DevPathwayFixtures::date();

        assert!(TransferExecutor::one(&mut data, &transfer, date));
        assert_eq!(
            DevPathwayFixtures::dev_candidates(&data),
            0,
            "small clubs buy teenagers to play them, not to loan them out"
        );
    }

    /// Re-running the staging for the same player must not duplicate the
    /// candidate.
    #[test]
    fn staging_is_deduplicated_per_player() {
        let (mut data, transfer) = DevPathwayFixtures::world(8500, 2008, None);
        let date = DevPathwayFixtures::date();
        assert!(TransferExecutor::one(&mut data, &transfer, date));
        assert_eq!(DevPathwayFixtures::dev_candidates(&data), 1);

        let country = data.country_mut(1).unwrap();
        DevelopmentLoanPathway::stage_after_purchase(
            country,
            DevPathwayFixtures::BUYER_ID,
            DevPathwayFixtures::PROSPECT_ID,
            None,
            date,
        );
        assert_eq!(
            DevPathwayFixtures::dev_candidates(&data),
            1,
            "second staging pass must not duplicate the candidate"
        );
    }

    /// The keeper half of the pathway: an Elite club buys a teenage
    /// GOALKEEPER and, with two senior keepers ahead of him, the
    /// development pathway farms him out on loan. Keepers are in the
    /// prospect pipeline on the same terms as everybody else — omit them
    /// and a big club never signs, and therefore never farms out, a
    /// young one.
    #[test]
    fn goalkeeper_prospect_is_farmed_out_on_development_loan() {
        let (mut data, purchase) = DevPathwayFixtures::gk_world(8500, 2008);
        let date = DevPathwayFixtures::date();

        assert!(TransferExecutor::one(&mut data, &purchase, date));

        let country = data.country(1).unwrap();
        let buyer = country
            .clubs
            .iter()
            .find(|c| c.id == DevPathwayFixtures::BUYER_ID)
            .unwrap();
        let candidate = buyer
            .transfer_plan
            .loan_out_candidates
            .iter()
            .find(|c| c.player_id == DevPathwayFixtures::PROSPECT_ID)
            .expect(
                "a bought teenage keeper blocked by two seniors must be staged \
                 for a development loan",
            );
        assert_eq!(
            candidate.reason,
            PipelineLoanOutReason::DevelopmentPathway,
            "the staged keeper loan must use the development-pathway reason"
        );
    }

    /// Deadline-day purchase: the deferred Phase-C executor runs after
    /// today's pipeline pass, so the staging must list the candidate
    /// immediately while the window is still open — otherwise the loan
    /// dies with the window. Also checks the decision-history surface.
    #[test]
    fn deadline_day_purchase_is_listed_for_loan_immediately() {
        let (mut data, transfer) = DevPathwayFixtures::world(8500, 2008, None);
        let date = DevPathwayFixtures::d(2026, 8, 31); // last day of the summer window

        assert!(TransferExecutor::one(&mut data, &transfer, date));

        let country = data.country(1).unwrap();
        let listing = country
            .transfer_market
            .get_listing_by_player(DevPathwayFixtures::PROSPECT_ID)
            .expect("deadline-day staging must create the loan listing immediately");
        assert_eq!(listing.listing_type, TransferListingType::Loan);

        let buyer = country
            .clubs
            .iter()
            .find(|c| c.id == DevPathwayFixtures::BUYER_ID)
            .unwrap();
        let candidate = buyer
            .transfer_plan
            .loan_out_candidates
            .iter()
            .find(|c| c.player_id == DevPathwayFixtures::PROSPECT_ID)
            .unwrap();
        assert_eq!(candidate.status, LoanOutStatus::Listed);

        let player = buyer
            .teams
            .teams
            .iter()
            .flat_map(|t| t.players.players.iter())
            .find(|p| p.id == DevPathwayFixtures::PROSPECT_ID)
            .unwrap();
        assert!(
            player
                .decision_history
                .items
                .iter()
                .any(|d| d.decision == "dec_reason_development_pathway"),
            "the development-pathway decision must be visible on the player"
        );
    }

    #[test]
    fn post_purchase_loan_weighs_minutes_and_scouting_confidence_at_the_observed_level() {
        use crate::club::staff::perception::{
            AbilityEstimator, EstimationContext, PotentialEstimate, PotentialEstimator,
        };
        use crate::transfers::pipeline::{
            DetailedScoutingReport, ReportBasis, ScoutingRecommendation,
        };

        let date = DevPathwayFixtures::d(2026, 8, 31);
        let fixture = || DevPathwayFixtures::world(8500, 2008, None);
        let (initial, transfer) = fixture();
        let player = initial.player(transfer.player_id).unwrap();
        let club = initial.club(transfer.buying_club_id).unwrap();
        let observed = AbilityEstimator::level_on(player, date);
        let coach = PotentialEstimator::estimate_for_staff(
            player,
            club.teams.main().unwrap().staffs.head_coach(),
            &EstimationContext::default(),
            date,
        );
        let narrow = PotentialEstimate::assessment_margin(coach.uncertainty, 0.95).max(1.0);
        let borderline =
            (narrow + PotentialEstimator::recent_growth(player, date)).floor() as u8 + 1;
        for (gap, confidence, expects_listing) in [
            (1, 0.95, true),
            (borderline, 0.20, true),
            (borderline, 0.95, false),
            (40, 0.95, false),
        ] {
            let (mut data, sale) = fixture();
            data.club_mut(sale.buying_club_id)
                .unwrap()
                .transfer_plan
                .scouting_reports
                .push(DetailedScoutingReport {
                    basis: Some(ReportBasis::recorded(player, date)),
                    player_id: sale.player_id,
                    assignment_id: 1,
                    assessed_ability: observed,
                    assessed_potential: observed.saturating_sub(gap),
                    confidence,
                    estimated_value: 2_000_000.0,
                    recommendation: ScoutingRecommendation::Consider,
                    role_fit: 1.0,
                    risk_flags: vec![],
                });
            ApproachPass::close_player_interest(
                data.country_mut(sale.buying_country_id).unwrap(),
                sale.player_id,
                Some(sale.buying_club_id),
            );
            let moves = TransferExecutor::move_all(&mut data, from_ref(&sale), date);
            assert_eq!(moves.moved, [sale.player_id]);
            ApproachPass::cleanup_player_transfer_interest_batch(&mut data, &moves.moved);
            assert!(
                data.club(sale.buying_club_id)
                    .unwrap()
                    .transfer_plan
                    .scouting_reports
                    .is_empty()
            );
            TransferExecutor::stage_pathways(
                &mut data,
                &OnceCell::new(),
                from_ref(&sale),
                &moves,
                date,
            );
            let listing = data
                .country(sale.buying_country_id)
                .unwrap()
                .transfer_market
                .get_listing_by_player(sale.player_id);
            assert_eq!(
                listing.is_some_and(|l| l.club_id == sale.buying_club_id
                    && l.listing_type == TransferListingType::Loan),
                expects_listing,
                "project with {gap} points of discrepancy at confidence {confidence}"
            );
        }
    }

    #[test]
    fn a_parent_keeping_its_first_choice_records_no_loan_listing() {
        use crate::transfers::tests::kit::{TestClub, TestCountry, TestPlayer};
        use crate::{PlayerClubContract, PlayerPositionType};
        let date = DevPathwayFixtures::d(2026, 8, 22);
        let mut keeper = TestPlayer::new(31)
            .position(PlayerPositionType::Goalkeeper)
            .age(27)
            .ability(170)
            .skills_match_ability()
            .build();
        let mut contract = PlayerClubContract::new(220_000, DevPathwayFixtures::d(2030, 6, 30));
        contract.squad_status = PlayerSquadStatus::KeyPlayer;
        keeper.contract = Some(contract);
        let mut country = TestCountry::new(1)
            .clubs(vec![TestClub::new(2).players(vec![keeper]).build()])
            .build();
        assert!(!DevelopmentLoanPathway::stage(
            &mut country,
            2,
            31,
            PlayerFieldPositionGroup::Goalkeeper,
            date
        ));
        let owner = &country.clubs[0];
        assert!(
            !owner
                .transfer_plan
                .loan_out_candidates
                .iter()
                .any(|c| c.player_id == 31)
        );
        let keeper = owner.teams.main().unwrap().players.find(31).unwrap();
        assert!(
            !keeper
                .decision_history
                .items
                .iter()
                .any(|d| d.decision == "dec_reason_development_pathway")
        );
    }

    #[test]
    fn a_development_loan_can_be_published_between_windows() {
        let (mut data, transfer) = DevPathwayFixtures::world(8500, 2008, None);
        let date = DevPathwayFixtures::d(2026, 9, 10); // between windows

        assert!(TransferExecutor::one(&mut data, &transfer, date));

        let country = data.country(1).unwrap();
        let listing = country
            .transfer_market
            .get_listing_by_player(DevPathwayFixtures::PROSPECT_ID)
            .unwrap();
        assert_eq!(listing.listing_type, TransferListingType::Loan);
        let buyer = country
            .clubs
            .iter()
            .find(|c| c.id == DevPathwayFixtures::BUYER_ID)
            .unwrap();
        let candidate = buyer
            .transfer_plan
            .loan_out_candidates
            .iter()
            .find(|c| c.player_id == DevPathwayFixtures::PROSPECT_ID)
            .unwrap();
        assert_eq!(candidate.status, LoanOutStatus::Listed);
    }

    #[test]
    fn an_unconditional_purchase_losing_its_placement_keeps_its_contract_payroll_and_dated_home_review()
     {
        use crate::club::board::mandate::{MandateAuthor, MandatePurpose};
        use crate::context::{GlobalContext, SimulationContext};
        use crate::{PathwayStage, PlayerPlan};
        let terms = PersonalTermsOffer {
            annual_wage: Some(120_000),
            ..Default::default()
        };
        let (mut data, mut sale) = DevPathwayFixtures::world(8500, 2008, Some(terms));
        let day = DevPathwayFixtures::d(2026, 8, 31);
        let id = sale.player_id;
        let group = data.player(id).unwrap().position().position_group();
        sale.mandate = Some(SigningMandate::new(
            MandatePurpose::Prospect,
            group,
            18,
            day,
            MandateAuthor::Board,
        ));
        assert!(TransferExecutor::one(&mut data, &sale, day));
        let club = data.club_mut(sale.buying_club_id).unwrap();
        let player = club.teams.main().unwrap().players.find(id).unwrap();
        assert_eq!(player.pathway_stage(), PathwayStage::LoanOut);
        club.on_window_closed(day);
        let player = club.teams.main().unwrap().players.find(id).unwrap();
        assert!(player.contract_loan.is_none());
        assert_eq!(player.owner_wage(), 120_000);
        let path = player.plan.as_ref().unwrap();
        assert_eq!(path.stage, PathwayStage::Reassess);
        assert_eq!(
            path.review_on,
            day + chrono::Duration::days(PlayerPlan::SHORT_REVIEW_DAYS)
        );
        let payday = day + chrono::Duration::days(1);
        let ctx = GlobalContext::new(SimulationContext::new(payday.and_hms_opt(0, 0, 0).unwrap()))
            .with_country(1)
            .with_club(club.id, "Owner");
        club.simulate(ctx);
        let book = &club.finance.development.players[&id][0];
        assert_eq!(book.wages, 10_000);
        assert_eq!(book.loan_fees, 0);
        assert!(book.sold.is_none() && book.released.is_none());
    }

    /// The next daily pipeline pass must not double-list the candidate
    /// the Phase-C staging already listed.
    #[test]
    fn next_pipeline_pass_does_not_duplicate_listing() {
        let (mut data, transfer) = DevPathwayFixtures::world(8500, 2008, None);
        let date = DevPathwayFixtures::d(2026, 8, 31);
        assert!(TransferExecutor::one(&mut data, &transfer, date));

        let country = data.country_mut(1).unwrap();
        LoanPipeline::process_loan_out_listings(country, date);

        let listings = country
            .transfer_market
            .listings
            .iter()
            .filter(|l| l.player_id == DevPathwayFixtures::PROSPECT_ID)
            .count();
        assert_eq!(
            listings, 1,
            "re-running the listing pass must not duplicate"
        );
    }

    /// End-to-end pathway: an Elite club buys an 18-year-old
    /// DevelopmentSigning target permanently; the staging lists him as a
    /// DevelopmentPathway loan; a realistic smaller club's loan scan
    /// picks him up and opens a loan negotiation; the loan executes;
    /// parent ownership stays with the buyer while the borrower fields
    /// him; and no stale interest rows survive anywhere. (The seller-
    /// side protection bypass at resolve_initial_approach is covered by
    /// `development_pathway_protection_tests` — here the agreed loan is
    /// executed directly so no RNG phase rolls are involved.)
    #[test]
    fn elite_purchase_to_development_loan_full_lifecycle() {
        const BORROWER_ID: u32 = 400;
        let (mut data, purchase) = DevPathwayFixtures::world(8500, 2008, None);
        let date = DevPathwayFixtures::date();

        // A realistic borrower whose forwards sit at the prospect's level, so
        // the development loan buys minutes. Reputation 6000 makes it the
        // HIGHEST-reputation club where he'd still start, so the parent's
        // evaluate-the-whole-market broadcast picks it — the strongest
        // environment that still guarantees him games.
        let borrower = DevPathwayFixtures::club(
            BORROWER_ID,
            "Borrower",
            DevPathwayFixtures::team(
                41,
                BORROWER_ID,
                6000,
                vec![
                    DevPathwayFixtures::player(401, 1997, 46),
                    DevPathwayFixtures::player(402, 1998, 43),
                ],
            ),
        );
        {
            let country = data.country_mut(1).unwrap();
            country.clubs.push(borrower);
            let borrower = country
                .clubs
                .iter_mut()
                .find(|c| c.id == BORROWER_ID)
                .unwrap();
            borrower.transfer_plan.initialized = true;

            // Give the selling club a real forward line. Selling the prospect
            // leaves its squad empty, and an empty squad clears every
            // borrower-side gate — so the seller was itself a legal destination
            // and could win the placement draw, which is not what this test is
            // about. Two forwards clearly ahead of the prospect fail the
            // minutes gate there and leave exactly one realistic taker.
            if let Some(seller) = country
                .clubs
                .iter_mut()
                .find(|c| c.id == DevPathwayFixtures::SELLER_ID)
                && let Some(team) = seller.teams.teams.first_mut()
            {
                team.players
                    .players
                    .push(DevPathwayFixtures::player(110, 1997, 80));
                team.players
                    .players
                    .push(DevPathwayFixtures::player(111, 1998, 80));
            }
        }

        // 1. Permanent prospect purchase → staged AND listed (window open).
        assert!(TransferExecutor::one(&mut data, &purchase, date));
        assert_eq!(DevPathwayFixtures::dev_candidates(&data), 1);
        assert!(
            data.country(1)
                .unwrap()
                .transfer_market
                .get_listing_by_player(DevPathwayFixtures::PROSPECT_ID)
                .is_some(),
            "purchase inside the window must list the prospect for loan immediately"
        );

        // 2. The parent's loan broadcast evaluates the market and places the
        // listed prospect at the best — here the only realistic — taker, the
        // small club. (A development loanee from a National+ parent is reserved
        // for the parent broadcast, which picks the best home; the borrower's
        // own scan defers to it, so the broadcast, not the scan, opens the
        // negotiation. Run on the Monday after the Sunday fixture date.)
        {
            let country = data.country_mut(1).unwrap();
            let monday = date
                .succ_opt()
                .expect("a Monday follows the Sunday fixture date");
            LoanPipeline::broadcast_listed_loans(country, monday);
            let negotiation = country
                .transfer_market
                .negotiations
                .values()
                .find(|n| n.player_id == DevPathwayFixtures::PROSPECT_ID)
                .expect(
                    "the parent broadcast must open a loan negotiation for the listed prospect",
                );
            assert!(negotiation.is_loan, "the approach must be a loan");
            let terms = negotiation.current_offer.personal_terms.as_ref().unwrap();
            assert!(terms.playing_time.as_ref().unwrap().position.is_forward());
            assert_eq!(
                negotiation.buying_club_id, BORROWER_ID,
                "the realistic small club is the borrower"
            );
        }

        // 3. Execute the agreed development loan: parent (buyer) → borrower.
        let loan = DeferredTransfer {
            negotiation_id: None,
            player_id: DevPathwayFixtures::PROSPECT_ID,
            selling_country_id: 1,
            selling_club_id: DevPathwayFixtures::BUYER_ID,
            buying_country_id: 1,
            buying_club_id: BORROWER_ID,
            fee: 50_000.0,
            is_loan: true,
            agreed_annual_wage: Some(80_000),
            buying_league_reputation: 3000,
            sell_on_percentage: None,
            loan_future_fee: None,
            personal_terms: None,
            offer_clauses: Vec::new(),
            mandate: None,
        };
        assert!(TransferExecutor::one(&mut data, &loan, date));

        let country = data.country(1).unwrap();

        // Borrower fields him; the parent no longer rosters him.
        let borrower = country.clubs.iter().find(|c| c.id == BORROWER_ID).unwrap();
        let player = borrower
            .teams
            .teams
            .iter()
            .flat_map(|t| t.players.players.iter())
            .find(|p| p.id == DevPathwayFixtures::PROSPECT_ID)
            .expect("borrower must receive the loanee");
        let parent = country
            .clubs
            .iter()
            .find(|c| c.id == DevPathwayFixtures::BUYER_ID)
            .unwrap();
        assert!(
            !parent
                .teams
                .contains_player(DevPathwayFixtures::PROSPECT_ID),
            "the loanee plays at the borrower, not the parent"
        );

        // Parent ownership intact: the permanent contract still points
        // home, the borrower-side contract points back at the parent,
        // and the sell-on owed to the original seller survives the loan.
        assert!(player.is_on_loan());
        let parent_contract = player.contract.as_ref().expect("parent contract survives");
        assert_eq!(parent_contract.loan_to_club_id, Some(BORROWER_ID));
        let loan_contract = player
            .contract_loan
            .as_ref()
            .expect("loan contract installed");
        assert_eq!(
            loan_contract.loan_from_club_id,
            Some(DevPathwayFixtures::BUYER_ID),
            "loan contract must point back at the owning parent"
        );
        assert!(
            player
                .sell_on_obligations
                .iter()
                .any(|o| o.beneficiary_club_id == DevPathwayFixtures::SELLER_ID),
            "the original seller's sell-on must survive purchase + loan"
        );

        // Career history reads cleanly: a permanent move to the buyer,
        // then a loan spell at the borrower.
        assert!(
            player
                .statistics_history
                .current
                .iter()
                .any(|e| e.team_slug == "team-21" && !e.is_loan),
            "history must show the permanent move to the parent"
        );
        assert!(
            player
                .statistics_history
                .current
                .iter()
                .any(|e| e.team_slug == "team-41" && e.is_loan),
            "history must show the development loan at the borrower"
        );

        // No stale market or interest rows anywhere.
        assert!(
            country
                .transfer_market
                .listings
                .iter()
                .filter(|l| l.player_id == DevPathwayFixtures::PROSPECT_ID)
                .all(|l| l.status == TransferListingStatus::Completed),
            "all listings for the loanee must be completed"
        );
        assert!(
            country
                .transfer_market
                .negotiations
                .values()
                .filter(|n| n.player_id == DevPathwayFixtures::PROSPECT_ID)
                .all(|n| n.status != NegotiationStatus::Pending
                    && n.status != NegotiationStatus::Countered),
            "no live negotiation may survive the completed loan"
        );
        for club in &country.clubs {
            assert!(
                club.transfer_plan
                    .loan_out_candidates
                    .iter()
                    .all(|c| c.player_id != DevPathwayFixtures::PROSPECT_ID),
                "club {} keeps a stale loan-out candidate",
                club.id
            );
            assert!(
                club.transfer_plan
                    .scout_monitoring
                    .iter()
                    .all(|m| m.player_id != DevPathwayFixtures::PROSPECT_ID),
                "club {} keeps a stale monitoring row",
                club.id
            );
            assert!(
                club.transfer_plan.shortlists.iter().all(|s| {
                    s.candidates
                        .iter()
                        .all(|c| c.player_id != DevPathwayFixtures::PROSPECT_ID)
                }),
                "club {} keeps a stale shortlist candidate",
                club.id
            );
        }
    }

    /// The same three existing placements exhaust a small staff, while an
    /// owner with more coaches can support the next player at a new borrower.
    #[test]
    fn supervision_and_a_distinct_placement_determine_the_fourth_loan() {
        let (mut data, transfer) = DevPathwayFixtures::world_with_foreign_loanees(3);
        assert!(TransferExecutor::one(
            &mut data,
            &transfer,
            DevPathwayFixtures::date()
        ));
        assert_eq!(
            DevPathwayFixtures::dev_candidates(&data),
            0,
            "the current staff cannot supervise another placement"
        );

        let (mut data, mut transfer) = DevPathwayFixtures::world_with_foreign_loanees(3);
        let country = data.country_mut(1).unwrap();
        let buyer = country
            .clubs
            .iter_mut()
            .find(|c| c.id == transfer.buying_club_id)
            .unwrap();
        buyer.academy = ClubAcademy::new(12);
        let player = country
            .clubs
            .iter_mut()
            .flat_map(|c| c.teams.iter_mut())
            .flat_map(|t| t.players.players.iter_mut())
            .find(|p| p.id == transfer.player_id)
            .unwrap();
        player.birth_date = DevPathwayFixtures::d(2002, 1, 1);
        transfer.mandate = Some(SigningMandate::new(
            MandatePurpose::Prospect,
            PlayerFieldPositionGroup::Forward,
            24,
            DevPathwayFixtures::date(),
            MandateAuthor::Board,
        ));
        assert!(TransferExecutor::one(
            &mut data,
            &transfer,
            DevPathwayFixtures::date()
        ));
        assert_eq!(
            DevPathwayFixtures::dev_candidates(&data),
            1,
            "a supported fourth placement remains open to the 24-year-old developer"
        );
    }
}

#[cfg(test)]
mod history {
    mod consistency;
    mod editor;

    use super::super::{DeferredTransferOps, NegotiationPass, TransferTick};
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::builder::PlayerBuilder;
    use crate::club::staff::coach::projection::BorrowerPlayingTime;
    use crate::competitions::global::GlobalCompetitions;
    use crate::continent::Continent;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use crate::shared::fullname::FullName;
    use crate::shared::{Currency, CurrencyValue, Location};
    use crate::transfers::deal::offer::PersonalTermsOffer;
    use crate::transfers::deal::{CompletedTransfer, TransferOffer, TransferType};
    use crate::transfers::market::{TransferListing, TransferListingType};
    use crate::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, Country, PersonAttributes,
        PlayerAttributes, PlayerCollection, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills, StaffCollection, Team, TeamCollection, TeamReputation, TrainingSchedule,
    };
    use chrono::NaiveTime;

    /// Fixtures for the loan-source-identity regression. A selling club
    /// with both a Main and a Second team, a player parked on the Second
    /// squad, and a domestic borrower. Wrapped on a unit struct per the
    /// project's no-global-helpers convention.
    struct LoanHistoryFixtures;

    impl LoanHistoryFixtures {
        fn d(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }

        fn training_schedule() -> TrainingSchedule {
            TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            )
        }

        fn player(id: u32) -> crate::Player {
            PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Maxim".to_string(), "Chernov".to_string()))
                .birth_date(Self::d(2005, 1, 1))
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Striker,
                        level: 16,
                    }],
                })
                .player_attributes(PlayerAttributes::default())
                .build()
                .unwrap()
        }

        fn team(
            id: u32,
            club_id: u32,
            name: &str,
            slug: &str,
            league_id: u32,
            team_type: TeamType,
            players: Vec<crate::Player>,
        ) -> Team {
            Team::builder()
                .id(id)
                .league_id(Some(league_id))
                .club_id(club_id)
                .name(name.to_string())
                .slug(slug.to_string())
                .team_type(team_type)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(2000, 2000, 4000))
                .training_schedule(Self::training_schedule())
                .build()
                .unwrap()
        }

        fn club(id: u32, name: &str, teams: Vec<Team>) -> Club {
            Club::new(
                id,
                name.to_string(),
                Location::new(1),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(teams),
                ClubFacilities::default(),
            )
        }

        fn league(id: u32, name: &str, slug: &str) -> League {
            League::new(
                id,
                name.to_string(),
                slug.to_string(),
                1,
                5500,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            )
        }

        fn team_info(name: &str, slug: &str, league_name: &str, league_slug: &str) -> TeamInfo {
            TeamInfo {
                name: name.to_string(),
                slug: slug.to_string(),
                reputation: 2000,
                league_name: league_name.to_string(),
                league_slug: league_slug.to_string(),
            }
        }

        /// Single-country world: Arsenal Tula (Main + Second) loans the
        /// `player_on_second` flag's player to Orel. When the flag is set
        /// the player is parked on the Second squad with an active
        /// `arsenal-tula-2` history spell; otherwise he sits on the Main
        /// squad. Returns `(data, transfer)`.
        fn world(player_on_second: bool) -> (SimulatorData, DeferredTransfer) {
            let main_info = Self::team_info(
                "Arsenal Tula",
                "arsenal-tula",
                "First Division",
                "first-division",
            );
            let second_info = Self::team_info(
                "Arsenal Tula 2",
                "arsenal-tula-2",
                "Second Division B3",
                "second-division-b3",
            );

            let mut player = Self::player(500);
            player.contract = Some(PlayerClubContract::new(100_000, Self::d(2030, 6, 30)));
            player
                .statistics_history
                .seed_initial_team(&main_info, Self::d(2026, 8, 1), false);
            if player_on_second {
                // Demoted Main -> Second: closes the Main spell and opens an
                // active Second-team spell, mirroring the reported state.
                player.on_intra_club_move(
                    &main_info,
                    &second_info,
                    true,
                    true,
                    Self::d(2026, 9, 1),
                );
            }

            let (main_players, second_players) = if player_on_second {
                (Vec::new(), vec![player])
            } else {
                (vec![player], Vec::new())
            };

            let arsenal_main = Self::team(
                11,
                100,
                "Arsenal Tula",
                "arsenal-tula",
                10,
                TeamType::Main,
                main_players,
            );
            let arsenal_second = Self::team(
                12,
                100,
                "Arsenal Tula 2",
                "arsenal-tula-2",
                11,
                TeamType::Second,
                second_players,
            );
            let arsenal = Self::club(100, "Arsenal Tula", vec![arsenal_main, arsenal_second]);

            let orel_main = Self::team(21, 200, "Orel", "orel", 10, TeamType::Main, Vec::new());
            let orel = Self::club(200, "Orel", vec![orel_main]);

            let country = Country::builder()
                .id(1)
                .code("ru".to_string())
                .slug("russia".to_string())
                .name("Russia".to_string())
                .continent_id(1)
                .reputation(5500)
                .leagues(LeagueCollection::new(vec![
                    Self::league(10, "First Division", "first-division"),
                    Self::league(11, "Second Division B3", "second-division-b3"),
                ]))
                .clubs(vec![arsenal, orel])
                .build()
                .unwrap();

            let continent = Continent::new(1, "Europe".to_string(), vec![country], Vec::new());
            let data = SimulatorData::new(
                Self::d(2026, 9, 15).and_hms_opt(12, 0, 0).unwrap(),
                vec![continent],
                GlobalCompetitions::new(Vec::new()),
            );

            let transfer = DeferredTransfer {
                negotiation_id: None,
                player_id: 500,
                selling_country_id: 1,
                selling_club_id: 100,
                buying_country_id: 1,
                buying_club_id: 200,
                fee: 0.0,
                is_loan: true,
                agreed_annual_wage: Some(100_000),
                buying_league_reputation: 5500,
                sell_on_percentage: None,
                loan_future_fee: None,
                personal_terms: None as Option<PersonalTermsOffer>,
                offer_clauses: Vec::new(),
                mandate: None,
            };
            (data, transfer)
        }

        /// The loaned-out player after he has arrived at Orel.
        fn loaned_player(data: &SimulatorData) -> crate::Player {
            data.country(1)
                .unwrap()
                .clubs
                .iter()
                .find(|c| c.id == 200)
                .unwrap()
                .teams
                .teams
                .iter()
                .flat_map(|t| t.players.players.iter())
                .find(|p| p.id == 500)
                .cloned()
                .expect("loaned player must be on the borrowing club")
        }

        fn agreed_loan(
            data: &mut SimulatorData,
            transfer: &mut DeferredTransfer,
            date: NaiveDate,
        ) -> u32 {
            Self::agreed_until(data, transfer, date, None)
        }

        fn agreed_until(
            data: &mut SimulatorData,
            transfer: &mut DeferredTransfer,
            date: NaiveDate,
            end: Option<NaiveDate>,
        ) -> u32 {
            data.club_mut(transfer.selling_club_id)
                .unwrap()
                .teams
                .main_mut()
                .unwrap()
                .players
                .find_mut(500)
                .unwrap()
                .country_id = 9;
            let country = data.country_mut(transfer.buying_country_id).unwrap();
            let buyer = country
                .clubs
                .iter()
                .position(|c| c.id == transfer.buying_club_id)
                .unwrap();
            country.clubs[buyer].finance.transfer_budget =
                Some(CurrencyValue::new(100.0, Currency::Usd));
            let fee = CurrencyValue::new(70.0, Currency::Usd);
            let mut offer = TransferOffer::new(fee.clone(), 200, date);
            if let Some(end) = end {
                offer
                    .personal_terms
                    .get_or_insert_with(PersonalTermsOffer::default)
                    .loan_end = Some(end);
            }
            let loan_end =
                LoanTerm::from_offer(&offer, country.club_league(transfer.buying_club_id), date)
                    .expect("fixture league must resolve a loan term")
                    .end;
            let market = &mut country.transfer_market;
            market.add_listing(TransferListing::new(
                500,
                100,
                11,
                fee.clone(),
                date,
                TransferListingType::Loan,
            ));
            let id = market
                .start_for_parent(Some((100, true)), 500, 200, offer, date, 0.5, 0.5, 25, 0.5)
                .unwrap();
            let talk = market.negotiations.get_mut(&id).unwrap();
            talk.is_loan = true;
            talk.accept();
            assert!(NegotiationPass::reserve_registration(country, id, date));
            assert!(!NegotiationPass::reserve_registration(country, id, date));
            assert_eq!(
                country.clubs[buyer]
                    .finance
                    .transfer_budget
                    .as_ref()
                    .unwrap()
                    .amount,
                30.0
            );
            assert!(
                country
                    .transfer_market
                    .complete_transfer(
                        id,
                        date,
                        String::new(),
                        String::new(),
                        String::new(),
                        Some(loan_end),
                    )
                    .is_some()
            );
            transfer.fee = 70.0;
            transfer.negotiation_id = Some(id);
            transfer
                .personal_terms
                .get_or_insert_with(PersonalTermsOffer::default)
                .loan_end = Some(loan_end);
            id
        }
    }

    #[test]
    fn negotiated_loans_reach_the_same_playing_squad_across_borders() {
        use crate::club::player::statistics::TestDisplay;
        use crate::transfers::tests::kit::TestCountry;
        use chrono::Duration;
        let date = LoanHistoryFixtures::d(2026, 9, 15);
        for foreign in [false, true] {
            for agreed in [false, true] {
                let (mut data, mut transfer) = LoanHistoryFixtures::world(false);
                if foreign {
                    let owner = data.continents[0].countries[0].clubs.remove(0);
                    let country = TestCountry::new(2)
                        .name("Norway")
                        .code("no")
                        .clubs(vec![owner])
                        .build();
                    data.continents[0].countries.push(country);
                    data.reconcile_indexes();
                    transfer.selling_country_id = 2;
                }
                let player = data.player_mut(500).unwrap();
                player.birth_date = LoanHistoryFixtures::d(if agreed { 2009 } else { 2007 }, 1, 1);
                if agreed && foreign {
                    use crate::competitions::AssociationId;
                    use crate::competitions::rules::ClearanceRecord;
                    player.record_registration(100, 2, date);
                    assert!(!player.cleared_to_register(Some(2), 1, 200, date));
                    assert!(!TransferExecutor::one(&mut data, &transfer, date));
                    assert!(data.club(100).unwrap().teams.contains_player(500));
                    let player = data.player_mut(500).unwrap();
                    player.playing_record.approvals.push(ClearanceRecord {
                        player_id: 500,
                        club_id: 200,
                        association: AssociationId::Domestic(1),
                        approved_on: date,
                        through: date,
                        source: "approved move".into(),
                    });
                }
                let player = data.player_mut(500).unwrap();
                player.positions.positions[0].position = PlayerPositionType::MidfielderRight;
                player.statistics = Default::default();
                player.player_attributes.condition = 10_000;
                let club = data.club_mut(200).unwrap();
                for id in 601..613 {
                    let mut cover = LoanHistoryFixtures::player(id);
                    cover.positions.positions[0].position = PlayerPositionType::MidfielderRight;
                    cover.skills = PlayerSkills::flat_for_ability(135);
                    cover.player_attributes.condition = 10_000;
                    TestDisplay::at_level(&mut cover, date, 135);
                    club.teams.teams[0].players.add(cover);
                }
                for (id, kind, name) in [(22, TeamType::U18, "U18"), (23, TeamType::U20, "U20")] {
                    club.teams.teams.push(LoanHistoryFixtures::team(
                        id,
                        200,
                        name,
                        name,
                        11,
                        kind,
                        Vec::new(),
                    ));
                }
                if agreed {
                    transfer.personal_terms = Some(PersonalTermsOffer {
                        youth_team: Some(22),
                        squad_status_promise: Some(PromisedSquadStatus::HotProspectForTheFuture),
                        ..Default::default()
                    });
                }
                data.reconcile_indexes();
                LoanHistoryFixtures::agreed_loan(&mut data, &mut transfer, date);
                assert!(TransferExecutor::one(&mut data, &transfer, date));
                let club = data.club_mut(200).unwrap();
                assert_eq!(
                    club.teams.find_team_with_player(500).unwrap().team_type,
                    if agreed {
                        TeamType::U18
                    } else {
                        TeamType::Main
                    }
                );
                club.rebalance_squads(date + Duration::days(6));
                let team = club.teams.find_team_with_player(500).unwrap();
                assert_eq!(
                    team.team_type,
                    if agreed { TeamType::U18 } else { TeamType::U20 }
                );
                let loan = team
                    .players
                    .find(500)
                    .unwrap()
                    .contract_loan
                    .as_ref()
                    .unwrap();
                assert_eq!(
                    (loan.loan_from_club_id, loan.loan_to_club_id, loan.started),
                    (Some(100), Some(200), Some(date))
                );
                assert_eq!(club.finance.balance.expense_loan_fees, 70);
                assert_eq!(
                    data.continents[0]
                        .countries
                        .iter()
                        .flat_map(|c| &c.clubs)
                        .flat_map(|c| c.teams.iter())
                        .filter(|t| t.players.contains(500))
                        .count(),
                    1
                );
                assert_eq!(
                    data.country(1)
                        .unwrap()
                        .transfer_market
                        .transfer_history
                        .len(),
                    1
                );
            }
        }
    }

    #[test]
    fn competing_countries_register_once_and_return_the_losing_reservation() {
        use crate::transfers::tests::kit::TestCountry;
        let date = LoanHistoryFixtures::d(2026, 9, 15);
        for loan_first in [true, false] {
            let (mut data, mut loan) = LoanHistoryFixtures::world(false);
            let team = LoanHistoryFixtures::team(
                31,
                300,
                "Viking",
                "viking",
                1,
                TeamType::Main,
                Vec::new(),
            );
            let club = LoanHistoryFixtures::club(300, "Viking", vec![team]);
            let foreign = TestCountry::new(2)
                .name("Norway")
                .code("no")
                .clubs(vec![club])
                .build();
            data.continents[0].countries.push(foreign);
            data.reconcile_indexes();
            let balance = data.club(100).unwrap().finance.balance.balance;
            let loan_id = LoanHistoryFixtures::agreed_loan(&mut data, &mut loan, date);
            let mut sale = loan.clone();
            sale.buying_country_id = 2;
            sale.buying_club_id = 300;
            sale.is_loan = false;
            sale.personal_terms = None;

            let country = data.country_mut(2).unwrap();
            let usd = |fee| CurrencyValue::new(fee, Currency::Usd);
            let market = &mut country.transfer_market;
            market.add_listing(TransferListing::new(
                500,
                100,
                11,
                usd(70.0),
                date,
                TransferListingType::Transfer,
            ));
            let sale_id = market
                .start_for_parent(
                    Some((100, false)),
                    500,
                    300,
                    TransferOffer::new(usd(70.0), 300, date),
                    date,
                    0.5,
                    0.5,
                    21,
                    0.5,
                )
                .unwrap();
            sale.negotiation_id = Some(sale_id);
            let talk = market.negotiations.get_mut(&sale_id).unwrap();
            talk.selling_country_id = Some(1);
            talk.accept();
            country.clubs[0].finance.transfer_budget = Some(usd(25.0));
            assert!(!NegotiationPass::reserve_registration(
                country, sale_id, date
            ));
            assert_eq!(country.clubs[0].transfer_plan.reserved, 0.0);
            assert!(
                country.transfer_market.negotiations[&sale_id]
                    .registration_fee
                    .is_none()
            );
            assert!(country.transfer_market.transfer_history.is_empty());
            country.clubs[0].finance.transfer_budget = Some(usd(100.0));
            assert!(NegotiationPass::reserve_registration(
                country, sale_id, date
            ));
            country
                .transfer_market
                .complete_transfer(
                    sale_id,
                    date,
                    String::new(),
                    String::new(),
                    String::new(),
                    None,
                )
                .unwrap();
            assert_eq!(data.club(100).unwrap().finance.balance.balance, balance);
            assert!(data.club(100).unwrap().teams.contains_player(500));

            let mut tails = Vec::new();
            for transfer in if loan_first {
                [loan, sale]
            } else {
                [sale, loan]
            } {
                let mut ops = DeferredTransferOps::empty(transfer.buying_country_id);
                ops.deferred_transfers.push(transfer);
                tails.push(TransferTick::apply_deferred_transfer_ops(
                    &mut data, ops, date,
                ));
            }
            TransferTick::conclude(&mut data, tails, date);
            assert!(!data.club(100).unwrap().teams.contains_player(500));
            for (market, buyer, id, won) in [
                (1, 200, loan_id, loan_first),
                (2, 300, sale_id, !loan_first),
            ] {
                let club = data.club(buyer).unwrap();
                assert_eq!(club.teams.contains_player(500), won);
                assert_eq!(club.transfer_plan.reserved, 0.0);
                assert_eq!(
                    club.finance.transfer_budget.as_ref().unwrap().amount,
                    if won { 30.0 } else { 100.0 }
                );
                let market = &data.country(market).unwrap().transfer_market;
                assert_eq!(market.transfer_history.len(), usize::from(won));
                assert!(!market.negotiations[&id].reserves_arrival());
                assert_eq!(
                    market.negotiations[&id].status == NegotiationStatus::Accepted,
                    won
                );
            }
            assert_eq!(
                data.club(100).unwrap().finance.balance.income_loan_fees,
                if loan_first { 70 } else { 0 }
            );
        }
    }

    #[test]
    fn a_failed_agreement_keeps_a_same_day_free_signing_for_the_same_buyer() {
        let date = LoanHistoryFixtures::d(2026, 9, 15);
        let (mut data, mut agreement) = LoanHistoryFixtures::world(false);
        let id = LoanHistoryFixtures::agreed_loan(&mut data, &mut agreement, date);
        let free = DeferredTransfer::unnegotiated(500, 1, 100, 1, 200, 0.0, 5500, None);
        assert!(TransferExecutor::one(&mut data, &free, date));
        let market = &mut data.country_mut(1).unwrap().transfer_market;
        let free_registration = CompletedTransfer::new(
            500,
            "Player".into(),
            100,
            11,
            "Seller".into(),
            200,
            "Buyer".into(),
            date,
            CurrencyValue::new(0.0, Currency::Usd),
            TransferType::Free,
        );
        market.transfer_history.push(free_registration);
        let mut ops = DeferredTransferOps::empty(1);
        ops.deferred_transfers.push(agreement);
        let tail = TransferTick::apply_deferred_transfer_ops(&mut data, ops, date);
        assert_eq!(tail.moves.failed, [0]);
        TransferTick::conclude(&mut data, vec![tail], date);
        let country = data.country(1).unwrap();
        let history = &country.transfer_market.transfer_history;
        assert_eq!(history.len(), 1);
        assert!(matches!(history[0].transfer_type, TransferType::Free));
        assert_eq!((history[0].from_club_id, history[0].to_club_id), (100, 200));
        assert!(country.clubs[1].teams.contains_player(500));
        assert_eq!(
            country.transfer_market.negotiations[&id].status,
            NegotiationStatus::Rejected
        );
    }

    #[test]
    fn foreign_delivery_releases_only_this_deal_and_never_rewrites_the_split() {
        use crate::transfers::tests::kit::TestCountry;
        let date = LoanHistoryFixtures::d(2026, 9, 15);
        for (lost, changed) in [(false, false), (true, false), (false, true)] {
            let (mut data, mut transfer) = LoanHistoryFixtures::world(false);
            let owner = data.continents[0].countries[0].clubs.remove(0);
            data.continents[0].countries.push(
                TestCountry::new(2)
                    .name("Norway")
                    .code("no")
                    .clubs(vec![owner])
                    .build(),
            );
            data.reconcile_indexes();
            transfer.selling_country_id = 2;
            let id = LoanHistoryFixtures::agreed_loan(&mut data, &mut transfer, date);
            let terms = transfer.personal_terms.as_mut().unwrap();
            terms.borrower_wage = Some(35_000);
            terms.loan_match_fee = Some(120);
            let country = data.country_mut(1).unwrap();
            let market = &mut country.transfer_market;
            let n = market.negotiations.get_mut(&id).unwrap();
            n.selling_country_id = Some(2);
            n.current_offer.personal_terms = Some(terms.clone());
            let fee = CurrencyValue::new(20., Currency::Usd);
            market.add_listing(TransferListing::new(
                501,
                100,
                11,
                fee.clone(),
                date,
                TransferListingType::Loan,
            ));
            let other = market
                .start_for_parent(
                    Some((100, true)),
                    501,
                    200,
                    TransferOffer::new(fee, 200, date),
                    date,
                    0.5,
                    0.5,
                    24,
                    0.5,
                )
                .unwrap();
            let other_talk = market.negotiations.get_mut(&other).unwrap();
            other_talk.is_loan = true;
            other_talk.accept();
            assert!(NegotiationPass::reserve_registration(country, other, date));
            if lost {
                data.club_mut(100)
                    .unwrap()
                    .teams
                    .main_mut()
                    .unwrap()
                    .players
                    .find_mut(500)
                    .unwrap()
                    .contract = None;
            }
            if changed {
                terms.borrower_wage = Some(5_000);
            }
            let success = !lost && !changed;
            for attempt in 0..2 {
                let mut ops = DeferredTransferOps::empty(1);
                ops.deferred_transfers.push(transfer.clone());
                let tail = TransferTick::apply_deferred_transfer_ops(&mut data, ops, date);
                assert_eq!(
                    tail.moves.failed.len(),
                    usize::from(attempt == 0 && !success)
                );
                TransferTick::conclude(&mut data, vec![tail], date);
                let market = &data.country(1).unwrap().transfer_market;
                assert_eq!(market.transfer_history.len(), usize::from(success));
                assert_eq!(market.negotiations[&other].registration_fee, Some(20.));
                assert!(!market.negotiations[&id].reserves_arrival());
                let buyer = data.club(200).unwrap();
                let parent = data.club(100).unwrap();
                assert_eq!(buyer.teams.contains_player(500), success);
                assert_eq!(parent.teams.contains_player(500), !success);
                let paid = if success { 70 } else { 0 };
                assert_eq!(buyer.transfer_plan.reserved, 20.);
                assert_eq!(
                    buyer.finance.transfer_budget.as_ref().unwrap().amount,
                    80. - paid as f64
                );
                assert_eq!(parent.finance.balance.income_loan_fees, paid);
                assert_eq!(buyer.finance.balance.expense_loan_fees, paid);
                if success {
                    let p = buyer.teams.main().unwrap().players.find(500).unwrap();
                    let loan = p.contract_loan.as_ref().unwrap();
                    assert_eq!((loan.salary, loan.loan_match_fee), (35_000, Some(120)));
                    assert_eq!(
                        market.transfer_history[0].loan_registration,
                        Some(p.registration)
                    );
                }
            }
            assert!(TransferExecutor::claim_registration(
                &mut data, 1, 200, 501, other
            ));
            assert_eq!(data.club(200).unwrap().transfer_plan.reserved, 0.);
        }
    }

    #[test]
    fn parent_contract_lost_before_registration_cancels_the_loan_and_returns_the_fee() {
        let date = LoanHistoryFixtures::d(2027, 6, 30);
        for expiry in [None, Some(date), date.pred_opt()] {
            let (mut data, mut transfer) = LoanHistoryFixtures::world(false);
            let id = LoanHistoryFixtures::agreed_loan(&mut data, &mut transfer, date);
            let player = data
                .club_mut(100)
                .unwrap()
                .teams
                .main_mut()
                .unwrap()
                .players
                .find_mut(500)
                .unwrap();
            player.contract = expiry.map(|end| PlayerClubContract::new(100_000, end));
            let mut ops = DeferredTransferOps::empty(1);
            ops.deferred_transfers.push(transfer);
            let tail = TransferTick::apply_deferred_transfer_ops(&mut data, ops, date);
            TransferTick::conclude(&mut data, vec![tail], date);
            let country = data.country(1).unwrap();
            let buyer = &country.clubs[1];
            assert!(!buyer.teams.contains_player(500));
            assert!(country.clubs[0].teams.contains_player(500));
            assert!(
                country
                    .player(500)
                    .unwrap()
                    .happiness
                    .loan_performance
                    .as_deref()
                    .and_then(|loan| loan.opening)
                    .is_none()
            );
            assert_eq!(buyer.transfer_plan.reserved, 0.0);
            assert_eq!(
                buyer.finance.transfer_budget.as_ref().unwrap().amount,
                100.0
            );
            assert_eq!(buyer.finance.balance.expense_loan_fees, 0);
            assert_eq!(country.clubs[0].finance.balance.income_loan_fees, 0);
            assert!(country.transfer_market.transfer_history.is_empty());
            assert!(!country.transfer_market.negotiations[&id].reserves_arrival());
        }
    }

    #[test]
    fn replaying_an_agreed_loan_keeps_its_registration_and_fee_settled_once() {
        use crate::PlayerStatusType;
        use crate::club::board::SeasonTargets;
        let date = LoanHistoryFixtures::d(2026, 9, 15);
        for quota_filled_after_agreement in [false, true] {
            let (mut data, mut transfer) = LoanHistoryFixtures::world(false);
            let id = LoanHistoryFixtures::agreed_loan(&mut data, &mut transfer, date);
            if quota_filled_after_agreement {
                data.player_mut(500)
                    .unwrap()
                    .statuses
                    .add(date, PlayerStatusType::Unr);
                data.club_mut(transfer.buying_club_id)
                    .unwrap()
                    .board
                    .season_targets = Some(SeasonTargets {
                    max_squad_size: 0,
                    ..Default::default()
                });
                data.country_mut(1)
                    .unwrap()
                    .regulations
                    .foreign_player_limit = Some(0);
            }
            let expected_fee = 70;
            for _ in 0..2 {
                let mut ops = DeferredTransferOps::empty(1);
                ops.deferred_transfers.push(transfer.clone());
                let tail = TransferTick::apply_deferred_transfer_ops(&mut data, ops, date);
                TransferTick::conclude(&mut data, vec![tail], date);
                let country = data.country(1).unwrap();
                let seller = &country.clubs[0];
                let buyer = &country.clubs[1];
                assert!(!seller.teams.contains_player(500));
                assert!(buyer.teams.contains_player(500));
                assert!(
                    !data
                        .player(500)
                        .unwrap()
                        .statuses
                        .has(PlayerStatusType::Unr)
                );
                assert_eq!(
                    buyer.finance.transfer_budget.as_ref().unwrap().amount,
                    100.0 - expected_fee as f64
                );
                assert_eq!(buyer.finance.balance.expense_loan_fees, expected_fee);
                assert_eq!(seller.finance.balance.income_loan_fees, expected_fee);
                assert_eq!(buyer.transfer_plan.reserved, 0.0);
                assert_eq!(country.transfer_market.transfer_history.len(), 1);
                let talk = &country.transfer_market.negotiations[&id];
                assert!(!talk.reserves_arrival());
                assert_eq!(talk.status, NegotiationStatus::Accepted);
            }
        }
    }

    #[test]
    fn a_winter_registration_installs_only_the_terms_the_player_accepted() {
        let date = LoanHistoryFixtures::d(2027, 1, 12);
        let role = BorrowerPlayingTime {
            position: PlayerPositionType::Striker,
            position_slot: 0,
            share: 0.42,
            status: PlayerSquadStatus::FirstTeamSquadRotation,
        };
        let terms = PersonalTermsOffer {
            squad_status_promise: PromisedSquadStatus::of_status(&role.status),
            loan_end: Some(LoanHistoryFixtures::d(2027, 6, 20)),
            loan_match_fee: Some(0),
            playing_time: Some(role.clone()),
            loan_min_appearances: Some(7),
            ..PersonalTermsOffer::default()
        };
        let mut supported = terms.clone();
        supported.loan_match_fee = Some(1_234);
        supported.borrower_wage = Some(35_000);
        for agreement in [None, Some(terms), Some(supported)] {
            let (mut data, mut transfer) = LoanHistoryFixtures::world(false);
            transfer.personal_terms = agreement.clone();
            assert!(TransferExecutor::one(&mut data, &transfer, date));
            let contract = LoanHistoryFixtures::loaned_player(&data)
                .contract_loan
                .unwrap();
            assert_eq!(contract.started, Some(date));
            let (wage, fee) = WageCalculator::loan_wage_split_v2(100_000, 0.4, 0.0);
            assert_eq!(
                contract.salary,
                agreement
                    .as_ref()
                    .and_then(|t| t.borrower_wage)
                    .unwrap_or(wage)
            );
            let quoted = agreement
                .as_ref()
                .and_then(|t| t.loan_match_fee)
                .unwrap_or(fee);
            assert_eq!(contract.loan_match_fee, (quoted > 0).then_some(quoted));
            assert_eq!(
                contract.loan_recall_available_after,
                Some(contract.expiration - Duration::days(90))
            );
            assert!((contract.expiration - date).num_days() < 185);
            if let Some(end) = agreement.as_ref().and_then(|terms| terms.loan_end) {
                assert_eq!(contract.expiration, end);
            }
            assert_eq!(
                contract.loan_playing_time,
                agreement.as_ref().and_then(|t| t.playing_time.clone())
            );
            assert_eq!(
                contract.loan_min_appearances,
                agreement.and_then(|t| t.loan_min_appearances)
            );
        }
    }

    /// Regression: a player loaned out of the Second team must depart his
    /// real `arsenal-tula-2` spell, leaving the new Orel loan as the active
    /// row. Before the fix the loan departed the club Main team, so the
    /// Second spell stayed active and the History projection phantom-dropped
    /// the Orel row (the reported bug).
    #[test]
    fn loan_out_of_second_team_departs_second_spell_and_shows_loan_club() {
        let date = LoanHistoryFixtures::d(2026, 9, 15);
        let (mut data, transfer) = LoanHistoryFixtures::world(true);
        assert!(
            TransferExecutor::one(&mut data, &transfer, date),
            "domestic loan must complete"
        );

        let player = LoanHistoryFixtures::loaned_player(&data);
        let current = &player.statistics_history.current;

        let orel = current
            .iter()
            .find(|e| e.team_slug == "orel")
            .expect("the Orel loan club must appear in history");
        assert!(orel.is_loan, "the Orel row must be flagged as a loan");
        assert!(
            orel.departed_date.is_none(),
            "the Orel loan must be the active spell"
        );

        let second = current
            .iter()
            .find(|e| e.team_slug == "arsenal-tula-2")
            .expect("the Second-team spell must still be present");
        assert!(
            second.departed_date.is_some(),
            "the loan must depart the player's real Second-team spell"
        );
    }

    /// The common case is untouched: a player loaned straight off the Main
    /// team departs the Main spell exactly as before, with Orel active.
    #[test]
    fn loan_out_of_main_team_still_departs_main_spell() {
        let date = LoanHistoryFixtures::d(2026, 9, 15);
        let (mut data, transfer) = LoanHistoryFixtures::world(false);
        assert!(
            TransferExecutor::one(&mut data, &transfer, date),
            "domestic loan must complete"
        );

        let player = LoanHistoryFixtures::loaned_player(&data);
        let current = &player.statistics_history.current;

        assert!(
            current
                .iter()
                .any(|e| e.team_slug == "orel" && e.is_loan && e.departed_date.is_none()),
            "the Orel loan must be the active spell"
        );
        let main = current
            .iter()
            .find(|e| e.team_slug == "arsenal-tula")
            .expect("the Main-team spell must be present");
        assert!(
            main.departed_date.is_some(),
            "loaning off the Main team must depart the Main spell"
        );
    }
}
