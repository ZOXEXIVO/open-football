//! Side effects of a permanent transfer / free signing / loan landing
//! on the player. These methods own the legal-state mutation: contract
//! install, status reset, signing-plan stage, sell-on bookkeeping.
//!
//! The *social* fallout (other players reacting to a teammate
//! leaving, dream-move collapse, bid rejection) lives in
//! [`super::transfer_social`].

use crate::club::mind::organs::GoalSubject;
use chrono::{Duration, NaiveDate};
use std::mem::take;

use super::types::{LoanCompletion, PlayingSquad, TransferCompletion};
use crate::TeamInfo;
use crate::club::PlayerClubContract;
use crate::club::board::BoardTransferConcern;
use crate::club::board::mandate::SigningMandate;
use crate::club::mind::organs::memory::{ActorRef, EpisodeKind};
use crate::club::player::adaptation::PendingSigning;
use crate::club::player::calculators::WageCalculator;
use crate::club::player::contract::contract::{ContractBonus, ContractClause, ContractClauseType};
use crate::club::player::mind::{MindClock, SpellChange};
use crate::club::player::model::assurance::AssuranceObservation;
use crate::club::player::model::placement::LoanBrief;
use crate::club::player::player::{Player, SellOnObligation};
use crate::club::staff::perception::PotentialEstimator;
use crate::transfers::deal::offer::{PersonalTermsOffer, PromisedSquadStatus};
use crate::transfers::gate::TermsRefusalCause;
use crate::{
    ContractBonusType, HappinessEventType, Person, PlayerHappiness, PlayerPlan, PlayerPositionType,
    PlayerSquadStatus, PlayerStatusType,
};

impl Player {
    /// Lay the move down in memory, on both sides of it.
    ///
    /// A transfer is two events to the man it happens to: leaving one
    /// place and arriving at another. Which of them brands itself on him
    /// depends on whether he was asking to go — a player sold against
    /// his will carries `WasSoldAgainstMyWill` about that club for the
    /// rest of his career, while one who engineered the move carries
    /// nothing against anybody.
    ///
    /// Ordering is the whole trick and it is the same rule the memory
    /// organ is built on: the departure is filed against the club he was
    /// still at, and only then does the spell close.
    fn remember_the_move(&mut self, t: &TransferCompletion<'_>) {
        if t.selling_club_id != 0 {
            // He was not asking to leave. The formal demand first, then what
            // the goal stack says, which catches the wants he never said out
            // loud. Being listed is the club's doing and proves nothing of
            // what he wanted.
            let asked_to_go = self.statuses.has(PlayerStatusType::Req)
                || self.mind.wants_to_leave() >= Self::MOVE_WAS_HIS_IDEA;
            if !asked_to_go {
                let leaving = self.mind_context(t.date, Some(t.selling_club_id));
                self.mind.remember(
                    EpisodeKind::SoldAgainstWill,
                    ActorRef::club(t.selling_club_id),
                    &leaving,
                );
            }
        }
        // A sale directly from a loan departs the borrower, even though
        // the transfer fee and the sale memory concern the owner.
        let borrower = self
            .contract_loan
            .as_ref()
            .and_then(|loan| loan.loan_to_club_id);
        let change =
            SpellChange::transfer(t.selling_club_id, t.from.league_slug == t.to.league_slug)
                .with_playing_move(
                    borrower.unwrap_or(t.selling_club_id),
                    if borrower.is_some() {
                        0
                    } else {
                        t.selling_league_reputation
                    },
                    t.buying_club_id,
                    t.buying_country_id,
                );
        self.on_spell_change(change, t.buying_club_id, t.date);
    }

    /// The club he spent the season at wanted to keep him and he would
    /// not sign. His own decision, so it goes on his record in his name.
    pub fn on_buyout_declined(&mut self, cause: TermsRefusalCause, date: NaiveDate) {
        self.decision_history.add(
            date,
            "dec_loan_buyout_declined".to_string(),
            cause.as_i18n_key().to_string(),
            "dec_decided_player".to_string(),
        );
    }

    /// The club he spent the season at could have bought him and its board
    /// would not. The board's decision, so it goes on his record in its name.
    pub fn on_option_turned_down(&mut self, concern: BoardTransferConcern, date: NaiveDate) {
        self.decision_history.add(
            date,
            "dec_loan_option_turned_down".to_string(),
            concern.as_i18n_key().to_string(),
            "dec_decided_board".to_string(),
        );
    }

    /// His spell turned over — sold, loaned out, home from a loan,
    /// released, signed off the free-agent pool.
    ///
    /// The one entry every move path runs, so that what a move does to
    /// what a man wants is decided in a single place instead of once per
    /// pipeline. The caller states the move as facts ([`SpellChange`])
    /// and names the club he is walking into, if any; the mind decides
    /// which wants that ends and which travel with him.
    ///
    /// `joining_club_id` is 0 when he is joining nobody — a release, or
    /// a loanee walking back into the club that has employed him all
    /// along, which is not signing for anyone.
    pub fn on_spell_change(
        &mut self,
        mut change: SpellChange,
        joining_club_id: u32,
        date: NaiveDate,
    ) {
        if change.changed.contains(GoalSubject::ThisClub) {
            if change.playing_club == 0 {
                change.playing_club = joining_club_id;
            }
            self.mind.career.anchors.change_playing_club(
                change,
                self.country_id,
                MindClock::day(date),
            );
            self.happiness.appearances_tracked = 0;
            self.happiness.starter_ratio = 0.5;
            self.happiness.is_established_starter = false;
        }
        if change.changed.contains(GoalSubject::OwningClub) {
            self.close_ownership(date);
        }
        self.mind.on_spell_change(change);
        if joining_club_id != 0 {
            let arriving = self.mind_context(date, Some(joining_club_id));
            self.mind.remember(
                EpisodeKind::SignedForClub,
                ActorRef::club(joining_club_id),
                &arriving,
            );
        }
    }

    /// Net pull out of a club at or above which a move reads as his own
    /// doing, even with no formal request on file. Below it he is being
    /// moved rather than moving.
    const MOVE_WAS_HIS_IDEA: f32 = 0.45;

    /// Write the board's purpose onto his pathway.
    ///
    /// The fee it actually cost replaces the fee that was approved: from
    /// here on the mandate is what the club has on its books for him, and
    /// the same number its finance department amortises. A move no board
    /// heard forms its mandate from the role the contract just promised
    /// him, which is the same claim about minutes said another way.
    ///
    /// Called after the contract is installed — the promise it carries is
    /// what the fallback reads.
    fn install_mandate(
        &mut self,
        owner: u32,
        mandate: Option<SigningMandate>,
        terms: Option<&PersonalTermsOffer>,
        fee: f64,
        club_reputation: u16,
        date: NaiveDate,
    ) {
        let mandate =
            mandate.unwrap_or_else(|| SigningMandate::unnegotiated(self, club_reputation, date));
        let annual_wage = self.contract.as_ref().map_or(0.0, |c| f64::from(c.salary));
        let mut stamped = mandate.with_money(fee, annual_wage);
        stamped.issued = date;
        stamped.bridge = terms.and_then(|t| t.bridge).or(stamped.bridge);
        let mut plan = PlayerPlan::from_mandate(stamped, date);
        plan.owner = Some(owner);
        plan.intention.shirt = plan
            .intention
            .shirt
            .or_else(|| terms.and_then(|t| t.playing_time.as_ref().map(|r| r.position)))
            .or_else(|| self.positions.primary());
        self.plan = Some(plan);
    }

    /// React to a completed permanent transfer. Resets stats history,
    /// clears transient statuses and happiness, installs a fresh contract
    /// and signing plan, and stages a pending signing so the next sim
    /// tick can emit the shock / role-fit / promise events.
    pub fn complete_transfer(&mut self, t: TransferCompletion<'_>) {
        let squad = if t.loan_buyout {
            PlayingSquad::Continuing
        } else {
            PlayingSquad::Joining
        };
        self.register_transfer(t, squad);
    }

    pub(crate) fn register_transfer(&mut self, t: TransferCompletion<'_>, squad: PlayingSquad) {
        // The move, as he will remember it. Recorded here because this
        // is the one place that holds both club ids and the date, which
        // is what phase 1b of `docs/player_mind.md` was waiting on — and
        // recorded *first*, before `reset_on_club_change` wipes the
        // state that decides whether he wanted to go.
        if t.selling_club_id != 0 {
            self.reconcile_ownership(t.selling_club_id, t.date);
        }
        if squad == PlayingSquad::Joining {
            self.remember_the_move(&t);
        } else {
            self.on_spell_change(
                SpellChange::ownership_change(t.selling_club_id),
                t.buying_club_id,
                t.date,
            );
        }

        let previous_salary = self.contract.as_ref().map(|c| c.salary);
        let desire_carry = self.snapshot_desire_carry();
        let source_club_reputation = t.from.reputation;
        let source_league_reputation = t.selling_league_reputation;
        if t.loan_buyout {
            self.close_bought_loan_terms(t.buying_club_id, t.date);
            self.on_loan_buyout(t.to, t.fee, t.date);
            self.happiness.loan_performance = None;
        } else if squad == PlayingSquad::Continuing {
            self.begin_registration();
            self.record_sale_registration(t.history_source, t.to, t.fee, t.date);
            self.registered_in_place = Some(t.date);
        } else {
            self.on_transfer(t.history_source, t.to, t.fee, t.date);
        }
        self.sold_from = Some((t.selling_club_id, t.fee));
        if squad == PlayingSquad::Joining {
            self.close_recruitment_pledges(t.date);
            self.reset_on_club_change();
        } else {
            self.clear_transfer_business();
        }
        // No more market-state to track once they're under contract.
        self.clear_free_agent_state();
        self.install_permanent_contract_with_terms(
            t.date,
            t.to.reputation,
            t.buying_league_reputation,
            t.agreed_wage,
            t.personal_terms.as_ref(),
        );
        self.install_mandate(
            t.buying_club_id,
            t.mandate,
            t.personal_terms.as_ref(),
            t.fee,
            t.to.reputation,
            t.date,
        );
        if let Some(pct) = t.record_sell_on
            && pct > 0.0
            && self.sell_on_obligations.len() < 3
        {
            self.sell_on_obligations.push(SellOnObligation {
                beneficiary_club_id: t.selling_club_id,
                percentage: pct,
            });
        }
        if squad == PlayingSquad::Joining {
            self.pending_signing = Some(PendingSigning {
                previous_salary,
                fee: t.fee,
                is_loan: false,
                destination_club_id: t.buying_club_id,
                had_return_home_desire: desire_carry.return_home,
                had_european_desire: desire_carry.european,
                had_libertadores_desire: desire_carry.libertadores,
                source_club_reputation,
                source_league_reputation,
                dest_position_depth_rank: None,
                source_is_rival: t.source_is_rival,
            });
        }
        // Stamp the move on the decisions register — the "From → To" row a
        // demotion/listing already reads like, now closing the loop on the
        // actual sale. A fee-bearing deal reads as a permanent transfer; a
        // free-of-charge club-to-club move reads as a free transfer.
        self.observe_registration(t.date, t.buying_club_id);
        if t.record_decision {
            let decision = if t.fee > 0.0 {
                "dec_transfer_completed"
            } else {
                "dec_free_transfer_completed"
            };
            self.decision_history
                .add_move(t.date, &t.from.name, &t.to.name, t.fee, decision);
        }
    }

    /// React to a completed free-agent signing — the no-source-club mirror
    /// of `complete_transfer`. History flows through `on_free_agent_signing`
    /// (no synthetic "Free Agent" career row); there is no `sold_from` and
    /// no sell-on because there is no selling club. Contract install,
    /// signing plan, and pending-signing settlement are identical to the
    /// paid-transfer path so the new club gets the same shock / role-fit /
    /// promise events. Fee is always 0 for a free signing.
    pub fn complete_free_agent_signing(
        &mut self,
        to: &TeamInfo,
        date: NaiveDate,
        buying_club_id: u32,
        buying_league_reputation: u16,
        personal_terms: Option<&PersonalTermsOffer>,
    ) {
        self.register_free_signing(
            to,
            date,
            buying_club_id,
            buying_league_reputation,
            personal_terms,
            None,
        );
    }

    pub(crate) fn register_free_signing(
        &mut self,
        to: &TeamInfo,
        date: NaiveDate,
        buying_club_id: u32,
        buying_league_reputation: u16,
        personal_terms: Option<&PersonalTermsOffer>,
        mandate: Option<SigningMandate>,
    ) {
        let previous_salary = self.contract.as_ref().map(|c| c.salary);
        let desire_carry = self.snapshot_desire_carry();
        // Source rep derived from the player's most recent senior club
        // *before* `on_free_agent_signing` mutates the history rows. A
        // released prospect coming off a small-club spell needs that
        // recent rep so the source-aware dream-move gate can fire when
        // they sign for a giant — without it every free-agent signing
        // reads as zero source and fails closed. League rep isn't kept
        // per-row here so the gate evaluates club-rep gap only for free
        // agents; that matches the "either-axis" rule on
        // [`Player::is_source_aware_step_up`].
        let history_source_club_rep = self
            .statistics_history
            .last_known_senior_team_reputation()
            .unwrap_or(0);
        let senior_opening = self.wants_first_minutes(date)
            && personal_terms.is_some_and(|terms| {
                terms
                    .playing_time
                    .as_ref()
                    .is_some_and(|time| time.share > 0.0)
                    || matches!(
                        terms.squad_status_promise,
                        Some(
                            PromisedSquadStatus::FirstTeamRegular
                                | PromisedSquadStatus::FirstTeamSquadRotation
                                | PromisedSquadStatus::KeyPlayer
                        )
                    )
            });
        self.on_free_agent_signing(to, date);
        self.mind.career.football.senior_opening = senior_opening;
        // He arrives from nowhere: there is no club to leave and no
        // league to compare with, which is exactly what a free signing
        // is.
        self.on_spell_change(SpellChange::transfer(0, false), buying_club_id, date);
        self.close_recruitment_pledges(date);
        self.reset_on_club_change();
        self.clear_free_agent_state();
        self.install_permanent_contract_with_terms(
            date,
            to.reputation,
            buying_league_reputation,
            None,
            personal_terms,
        );
        self.install_mandate(
            buying_club_id,
            mandate,
            personal_terms,
            0.0,
            to.reputation,
            date,
        );
        self.pending_signing = Some(PendingSigning {
            previous_salary,
            fee: 0.0,
            is_loan: false,
            destination_club_id: buying_club_id,
            had_return_home_desire: desire_carry.return_home,
            had_european_desire: desire_carry.european,
            had_libertadores_desire: desire_carry.libertadores,
            // Free-agent signing has no live source club; we anchor to
            // the most recent senior club from career history so the
            // source-aware dream-move gate stays meaningful. Unknown
            // history still leaves both reps at 0, which the gate
            // already fails closed for.
            source_club_reputation: history_source_club_rep,
            source_league_reputation: 0,
            dest_position_depth_rank: None,
            // A free agent arrives unattached — whatever badge he wore
            // before release, he didn't come STRAIGHT from the rival.
            source_is_rival: false,
        });
        // A free-agent capture is a genuine recruitment decision — there is
        // no selling club, so the register shows the club he joined.
        self.observe_registration(date, buying_club_id);
        self.decision_history.add(
            date,
            to.name.clone(),
            "dec_free_agent_signed".to_string(),
            String::new(),
        );
    }

    /// Take and return all active sell-on obligations, clearing the list on
    /// the player. Used by execution to route money to past beneficiaries
    /// before crediting the current seller.
    pub fn drain_sell_on_obligations(&mut self) -> Vec<SellOnObligation> {
        take(&mut self.sell_on_obligations)
    }

    /// React to a completed loan. The parent contract is preserved; the
    /// borrowing club's contract is installed as `contract_loan`. We also
    /// annotate the parent contract's `loan_to_club_id` so downstream
    /// queries (UI, match-day loaned-in collector) can locate the borrower
    /// directly from the parent-side contract without digging into
    /// `contract_loan`.
    pub fn complete_loan(&mut self, l: LoanCompletion<'_>) {
        self.register_loan(l, PlayingSquad::Joining);
    }

    pub(crate) fn register_loan(&mut self, l: LoanCompletion<'_>, squad: PlayingSquad) {
        if let Some(owner) = l.loan_contract.loan_from_club_id {
            self.reconcile_ownership(owner, l.date);
        }
        let brief = LoanBrief::at_departure(self, &l);
        let borrowing_id = l.borrowing_club_id;
        let desire_carry = self.snapshot_desire_carry();
        let source_club_reputation = l.from.reputation;
        let source_league_reputation = l.parent_league_reputation;
        // The club that owns him does not move, so his plan and what he
        // wants back there survive the spell away; the room he walks
        // into is somebody else's.
        if squad == PlayingSquad::Joining {
            self.on_loan(l.history_source, l.to, l.loan_fee, l.date);
            self.on_spell_change(
                SpellChange::loan_out(l.from.league_slug == l.to.league_slug).with_playing_move(
                    l.loan_contract.loan_from_club_id.unwrap_or(0),
                    l.parent_league_reputation,
                    borrowing_id,
                    l.borrowing_country_id,
                ),
                borrowing_id,
                l.date,
            );
            self.close_recruitment_pledges(l.date);
            self.reset_on_club_change();
        } else {
            self.record_loan_registration(l.history_source, l.to, l.loan_fee, l.date);
            self.begin_registration();
            self.begin_retained_loan();
        }
        if let Some(parent) = self.contract.as_mut() {
            parent.loan_to_club_id = Some(borrowing_id);
        }
        self.contract_loan = Some(l.loan_contract);
        self.statuses.remove(PlayerStatusType::Unr);
        self.mind.career.anchors.playing_on_loan = true;
        self.open_placement(brief, borrowing_id, l.date);
        self.observe_loan_review(l.date, None, "signed");
        self.observe_registration(l.date, borrowing_id);
        if squad == PlayingSquad::Joining {
            self.pending_signing = Some(PendingSigning {
                previous_salary: None,
                fee: l.loan_fee,
                is_loan: true,
                destination_club_id: borrowing_id,
                had_return_home_desire: desire_carry.return_home,
                had_european_desire: desire_carry.european,
                had_libertadores_desire: desire_carry.libertadores,
                source_club_reputation,
                source_league_reputation,
                dest_position_depth_rank: None,
                // Loans between open rivals essentially don't happen — the
                // parent won't strengthen the enemy — so the borrowed
                // arrival never carries the rival-past stigma.
                source_is_rival: false,
            });
        }
        // Record the loan departure on the register (parent → borrower). A
        // loan fee, when one was paid, rides alongside the route; most youth
        // loans carry none and simply show the two clubs.
        self.decision_history.add_move(
            l.date,
            &l.from.name,
            &l.to.name,
            l.loan_fee,
            "dec_loan_started",
        );
    }

    /// Stage a `PendingSigning` after a manual web-driven move. Mirrors
    /// what the AI `complete_transfer` / `complete_loan` / free-signing
    /// paths do at the end of their flow, so the very next sim tick
    /// fires the same DreamMove / AmbitionShock / SalaryShock / RoleMismatch
    /// / FeelingIsolated events for a user-created move. Caller is
    /// responsible for clearing happiness, installing the new contract,
    /// and recording career history beforehand — this helper *only*
    /// captures the transient pending-signing state.
    ///
    /// `previous_salary` is read straight from the player's existing
    /// contract (the source contract, pre-installation of the destination
    /// contract). The desire-carry snapshot is read from the player's
    /// happiness — call this BEFORE `player.happiness.clear()`, otherwise
    /// the carry flags will all be false and the on-completion satisfaction
    /// events won't fire.
    pub fn stage_manual_pending_signing(
        &mut self,
        destination_club_id: u32,
        fee: f64,
        is_loan: bool,
        source_club_reputation: u16,
        source_league_reputation: u16,
        dest_position_depth_rank: Option<u8>,
    ) {
        let previous_salary = self.contract.as_ref().map(|c| c.salary);
        let desire_carry = self.snapshot_desire_carry();
        self.pending_signing = Some(PendingSigning {
            previous_salary,
            fee,
            is_loan,
            destination_club_id,
            had_return_home_desire: desire_carry.return_home,
            had_european_desire: desire_carry.european,
            had_libertadores_desire: desire_carry.libertadores,
            source_club_reputation,
            source_league_reputation,
            dest_position_depth_rank,
            // Manual web moves don't resolve the buying club's rivals
            // list at this layer; the cold-shoulder beat is an AI-flow
            // nuance, not a user-move guarantee.
            source_is_rival: false,
        });
    }

    /// Snapshot which career-desire moods the player carried into this
    /// transfer. Read by `complete_*` before `reset_on_club_change` wipes
    /// `happiness`, so `process_transfer_shock` can fire the matching
    /// satisfaction events at the new club.
    fn snapshot_desire_carry(&self) -> DesireCarry {
        DesireCarry {
            return_home: self
                .happiness
                .has_recent_event(&HappinessEventType::WantsReturnHome, 180),
            european: self
                .happiness
                .has_recent_event(&HappinessEventType::WantsEuropeanCompetition, 180),
            libertadores: self
                .happiness
                .has_recent_event(&HappinessEventType::WantsCopaLibertadores, 180),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct DesireCarry {
    return_home: bool,
    european: bool,
    libertadores: bool,
}

impl Player {
    /// Canonical transient-state reset for the end of a club spell. Every
    /// path that moves the player off a roster — the AI completion
    /// methods above, the released-to-free-agents sweep, and the manual
    /// web transfer / loan / release actions — must run this so transfer
    /// statuses (`Lst` / `Loa` / `Frt` / `Req` / `Unh` / ...) and the
    /// unhappiness they were attached to never outlive the club they
    /// described. Keep a single list here: parallel copies drift.
    ///
    /// Callers that branch on `Frt` (the "released early" marker) must
    /// read it BEFORE calling — this consumes it.
    pub fn reset_on_club_change(&mut self) {
        self.clear_transfer_business();
        self.statuses.remove(PlayerStatusType::Unh);
        if !self.promises.is_empty()
            && let Some(reader) = AssuranceObservation::reader()
        {
            reader.spell_ended(self);
        }
        self.happiness = PlayerHappiness::new();
        // His load record is his own: the minutes, the physical load, the
        // recovery he owes and his form travel with him.
        // A promise was made by the previous club's staff; it cannot be
        // judged here.
        self.promises.clear();
        // Squad social view belongs to the previous club's roster; the
        // new club's weekly pre-tick will rebuild it on its next Monday.
        self.squad_social_view = None;
        // Same for where he stood in it. He arrives with no place in the
        // queue at all until the new squad ranks him, which is the truth
        // of a first week.
        self.squad_standing_view = None;
        // The big-stage pull was scored against the league he just left.
        // The next weekly tick re-scores it against the one he joined —
        // which, if he has just moved up, is most of the point.
        self.big_stage_inclination = 0.0;
        // Force-selection is the previous manager's pin — the new
        // club's manager hasn't expressed a preference yet, so the
        // flag mustn't survive the move.
        self.is_force_match_selection = false;
    }

    /// Market business closes on a sale even when the player stays in the same team.
    fn clear_transfer_business(&mut self) {
        for status in [
            PlayerStatusType::Lst,
            PlayerStatusType::Loa,
            PlayerStatusType::Frt,
            PlayerStatusType::Req,
            PlayerStatusType::Trn,
            PlayerStatusType::Bid,
            PlayerStatusType::Wnt,
            PlayerStatusType::Sct,
            PlayerStatusType::Enq,
        ] {
            self.statuses.remove(status);
        }
        self.transfer_request_reasons.clear();
        self.transfer_request = Default::default();
        self.clear_availability_state();
        // The release reason described the previous spell's exit — once
        // the player has actually moved on (signed elsewhere, or swept
        // into the free-agent pool after the sweep has read it) it must
        // not linger onto the next spell.
        self.release_reason = None;
        // A staged pre-contract is consumed the moment the player changes
        // clubs — whether the move IS that pre-contract (he just joined
        // the agreed club) or any other exit (sold, swept to the pool).
        // Either way the agreement must not survive onto the new spell.
        self.pending_pre_contract = None;
    }

    /// Install a fresh permanent contract on this player at the buying club.
    ///
    /// The canonical contract-installation policy every permanent arrival
    /// runs through. The single source of truth for two decisions:
    ///
    ///  - **Length:** age-banded (5y under 24, 4y under 28, 3y under 32,
    ///    otherwise 2y). Younger players get longer deals.
    ///  - **Salary:** `agreed_wage` if `Some` (for AI deals where the
    ///    negotiation already settled on a number); otherwise computed
    ///    via `WageCalculator::expected_annual_wage` from the player's
    ///    profile and the buying club's reputation.
    ///
    /// Inputs `buying_club_reputation` and `buying_league_reputation` are
    /// raw 0–10000 reputation values for the club's main team and its
    /// league. The wage calculator normalises them internally.
    ///
    /// When `personal_terms` is `Some`, each populated field of the agreed
    /// [`PersonalTermsOffer`] overrides the corresponding compute-from-
    /// context default:
    ///
    ///   - `contract_years` → contract length (replaces age band)
    ///   - `annual_wage` → salary (replaces calculator output)
    ///   - `signing_bonus` → adds a `SigningBonus` contract bonus on top
    ///     of any bonus the profile package would already install
    ///   - `release_clause_fee` → writes a `MinimumFeeRelease` clause
    ///   - `squad_status_promise` → sets the contract's `squad_status`
    ///     so the role promise sticks (Day 1 squad role)
    ///
    /// Unset fields fall through to the defaults, and a contract nobody
    /// promised a role on starts at `squad_status = NotYetSet`.
    /// `self.contract_loan` is cleared to drop any prior borrowing-club
    /// contract.
    pub fn install_permanent_contract_with_terms(
        &mut self,
        date: NaiveDate,
        buying_club_reputation: u16,
        buying_league_reputation: u16,
        agreed_wage: Option<u32>,
        personal_terms: Option<&PersonalTermsOffer>,
    ) {
        let age = self.age(date);
        let years = Self::transfer_contract_years(age, personal_terms);
        let expiry = PlayerClubContract::transfer_expiry(date, years).unwrap_or(date);

        let resolved_wage = self.resolve_transfer_wage(
            age,
            buying_club_reputation,
            buying_league_reputation,
            agreed_wage,
            personal_terms,
        );
        let mut contract = PlayerClubContract::new(resolved_wage, expiry);
        // Stamp the contract with its real start date so the wage-envy
        // grace window, yearly-rise anniversary, and loyalty-bonus
        // anchors all reason from the move date. Without this, the
        // monthly wage audit treats a fresh transfer as "ancient
        // contract" and a youth-graduation salary as outside the grace
        // window — both fire SalaryGapNoticed within weeks of the
        // signing.
        contract.started = Some(date);

        // Install a profile-appropriate set of bonuses + clauses so
        // transfer-completed contracts feel like the same market as
        // renewals. Without this every transfer signs a bare
        // salary/years deal and never pays a goal/clean-sheet/loyalty
        // bonus.
        contract.install_transfer_package(self, age, buying_club_reputation, date);

        if let Some(terms) = personal_terms {
            if let Some(pitch) = terms.pitch {
                self.accept_recruitment_pitch(pitch, date, false);
            }
            Self::apply_personal_terms(&mut contract, terms, date);
        }

        self.anchor_international_cap_baseline(&contract);
        self.contract = Some(contract);
        self.contract_loan = None;
    }

    /// Age-banded contract length, overridden by an explicitly agreed
    /// number of years.
    fn transfer_contract_years(age: u8, personal_terms: Option<&PersonalTermsOffer>) -> u8 {
        personal_terms.and_then(|t| t.contract_years).unwrap_or({
            if age < 24 {
                5
            } else if age < 28 {
                4
            } else if age < 32 {
                3
            } else {
                2
            }
        })
    }

    /// Resolved wage: structured terms beat the loose `agreed_wage`
    /// argument; both beat the calculator fallback.
    fn resolve_transfer_wage(
        &self,
        age: u8,
        buying_club_reputation: u16,
        buying_league_reputation: u16,
        agreed_wage: Option<u32>,
        personal_terms: Option<&PersonalTermsOffer>,
    ) -> u32 {
        personal_terms
            .and_then(|t| t.annual_wage)
            .or(agreed_wage)
            .unwrap_or_else(|| {
                let club_score = (buying_club_reputation as f32 / 10_000.0).clamp(0.0, 1.0);
                WageCalculator::expected_annual_wage(
                    self,
                    age,
                    club_score,
                    buying_league_reputation,
                )
            })
    }

    /// Honour the staged personal-terms additions on top of the profile
    /// package.
    fn apply_personal_terms(
        contract: &mut PlayerClubContract,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
    ) {
        // Signing bonus stacks: if the profile already wrote one,
        // the explicit personal-terms amount replaces it so the
        // negotiated number sticks.
        if let Some(amount) = terms.signing_bonus {
            contract
                .bonuses
                .retain(|b| !matches!(b.bonus_type, ContractBonusType::SigningBonus));
            contract.bonuses.push(ContractBonus::new(
                amount as i32,
                ContractBonusType::SigningBonus,
            ));
        }
        // Release clause replaces any auto-installed one (the
        // negotiation explicitly settled on this number).
        if let Some(fee) = terms.release_clause_fee {
            contract
                .clauses
                .retain(|c| !matches!(c.bonus_type, ContractClauseType::MinimumFeeRelease));
            contract.clauses.push(ContractClause::new(
                fee as i32,
                ContractClauseType::MinimumFeeRelease,
            ));
        }
        // Role promise — written onto the contract as Day-1 squad
        // status. Without this the player walks in as `NotYetSet`
        // and the next role-fit tick may downgrade them despite
        // the buyer's promise.
        if let Some(promise) = terms.squad_status_promise {
            let promised = match promise {
                PromisedSquadStatus::KeyPlayer => PlayerSquadStatus::KeyPlayer,
                PromisedSquadStatus::FirstTeamRegular => PlayerSquadStatus::FirstTeamRegular,
                PromisedSquadStatus::MainBackupPlayer => PlayerSquadStatus::MainBackupPlayer,
                PromisedSquadStatus::FirstTeamSquadRotation => {
                    PlayerSquadStatus::FirstTeamSquadRotation
                }
                PromisedSquadStatus::HotProspectForTheFuture => {
                    PlayerSquadStatus::HotProspectForTheFuture
                }
            };
            contract.squad_status = promised.clone();
            // Bind the promise for a season so the monthly CA-rank pass
            // can't quietly demote below it (see
            // PlayerClubContract::promised_squad_status). A broken promise
            // then surfaces as real playing-time unhappiness instead of
            // being silently absorbed by the recompute.
            let until = date
                .checked_add_signed(Duration::days(PlayerClubContract::PROMISE_BINDING_DAYS))
                .unwrap_or(date);
            contract.promised_squad_status = Some((promised, until));
        }
    }

    /// Anchor the international-cap baseline so any cap bonus added to
    /// this fresh contract pays only on FUTURE caps, not on the ones the
    /// player accumulated before the transfer.
    fn anchor_international_cap_baseline(&mut self, contract: &PlayerClubContract) {
        if contract
            .bonuses
            .iter()
            .any(|b| matches!(b.bonus_type, ContractBonusType::InternationalCapFee))
        {
            self.last_intl_caps_paid = self.player_attributes.international_apps;
        }
    }

    /// Extend the parent contract (if needed) so it doesn't expire while the
    /// player is out on loan — used by the loan pipeline before shipping the
    /// player to the borrower.
    pub fn ensure_contract_covers_loan_end(&mut self, loan_end: NaiveDate) {
        let min_expiry = loan_end
            .checked_add_signed(Duration::days(365))
            .unwrap_or(loan_end);
        if let Some(ref mut contract) = self.contract
            && contract.expiration < min_expiry
        {
            contract.expiration = min_expiry;
        }
    }
}

// ============================================================
// File-private helpers — contract decoration policy
// ============================================================

/// Decorate a freshly-installed transfer contract with profile-shaped
/// bonuses and clauses. Mirrors the renewal AI's `decorate_proposal` so
/// the transfer market and renewal market install the same shape of
/// deal — without this every transfer signs a bare salary/years deal.
///
/// Profile axes:
///   - **Star** (rep ≥ 5000 or ability ≥ 150): signing + loyalty
///     bonuses, position-based goal/clean-sheet bonus, release clause.
///   - **YoungProspect** (age ≤ 23 + potential ≥ 130): yearly wage
///     rise, optional extension, apps-threshold bump, release clause
///     for ambitious ones.
///   - **Veteran** (age ≥ 31): short-term flavour — loyalty bonus,
///     appearance fee, no release clause.
///   - **Backup / Standard**: small appearance + unused-sub fee.
///
/// Relegation-risk clubs (low buying-club reputation) attach a
/// relegation wage-drop clause so the cost-side trims if the club goes
/// down. Top clubs don't need it.
impl PlayerClubContract {
    fn install_transfer_package(
        &mut self,
        player: &Player,
        age: u8,
        buying_club_reputation: u16,
        date: NaiveDate,
    ) {
        let salary = self.salary;
        let pos = player.position();
        let rep = player.player_attributes.current_reputation;
        let ability = player.player_attributes.current_ability;
        // Contract shape is a club decision — the prospect profile reads the
        // observable ceiling, never the hidden biological PA.
        let potential = PotentialEstimator::observable_ceiling(player, date);
        let ambition = player.attributes.ambition;
        let loyalty = player.attributes.loyalty;
        let club_rep_score = (buying_club_reputation as f32 / 10_000.0).clamp(0.0, 1.0);

        if rep > 5000 || ability >= 150 {
            self.install_star_package(salary, pos, ability, rep);
        } else if age <= 23 && potential >= 130 {
            self.install_prospect_package(ability, rep, ambition);
        } else if age >= 31 {
            self.install_veteran_package(salary, loyalty);
        } else {
            self.install_standard_package(salary);
        }

        // Relegation-risk clubs add a wage-drop clause so the cost side
        // trims if they go down. Threshold ≈ bottom-third of the league
        // reputation distribution.
        if club_rep_score < 0.35 {
            self.clauses.push(ContractClause::new(
                20,
                ContractClauseType::RelegationWageDecrease,
            ));
        }

        self.strip_inert_terms();
    }

    /// Star terms: signing + loyalty + position bonus + (large) release
    /// clause.
    fn install_star_package(
        &mut self,
        salary: u32,
        pos: PlayerPositionType,
        ability: u8,
        reputation: i16,
    ) {
        self.bonuses.push(ContractBonus::new(
            ((salary as f32) * 0.30) as i32,
            ContractBonusType::SigningBonus,
        ));
        self.bonuses.push(ContractBonus::new(
            ((salary as f32) * 0.15) as i32,
            ContractBonusType::LoyaltyBonus,
        ));
        if pos.is_forward() || pos.is_midfielder() {
            self.bonuses.push(ContractBonus::new(
                ((salary as f32) * 0.012) as i32,
                ContractBonusType::GoalFee,
            ));
        } else if pos.is_goalkeeper() || pos.is_defender() {
            self.bonuses.push(ContractBonus::new(
                ((salary as f32) * 0.012) as i32,
                ContractBonusType::CleanSheetFee,
            ));
        }
        self.bonuses.push(ContractBonus::new(
            ((salary as f32) * 0.01) as i32,
            ContractBonusType::AppearanceFee,
        ));
        let release_value = Self::release_clause_value(ability, reputation, 1.4);
        self.clauses.push(ContractClause::new(
            release_value as i32,
            ContractClauseType::MinimumFeeRelease,
        ));
    }

    /// Prospect terms: long progression — yearly rise, optional
    /// extension, apps step, and a release clause for ambitious ones.
    fn install_prospect_package(&mut self, ability: u8, reputation: i16, ambition: f32) {
        self.clauses
            .push(ContractClause::new(8, ContractClauseType::YearlyWageRise));
        self.clauses.push(ContractClause::new(
            1,
            ContractClauseType::OptionalContractExtensionByClub,
        ));
        self.clauses.push(ContractClause::new_threshold_pct(
            50,
            25,
            ContractClauseType::WageAfterReachingClubCareerLeagueGames,
        ));
        if ambition >= 13.0 {
            let release_value = Self::release_clause_value(ability, reputation, 1.0);
            self.clauses.push(ContractClause::new(
                release_value as i32,
                ContractClauseType::MinimumFeeRelease,
            ));
        }
    }

    /// Veteran terms: shorter-deal flavour — loyalty + appearance +
    /// extension on hitting a season's apps. No release clause;
    /// veterans don't negotiate them.
    fn install_veteran_package(&mut self, salary: u32, loyalty: f32) {
        if loyalty >= 10.0 {
            self.bonuses.push(ContractBonus::new(
                ((salary as f32) * 0.10) as i32,
                ContractBonusType::LoyaltyBonus,
            ));
        }
        self.bonuses.push(ContractBonus::new(
            ((salary as f32) * 0.02) as i32,
            ContractBonusType::AppearanceFee,
        ));
        self.clauses.push(ContractClause::new(
            20,
            ContractClauseType::OneYearExtensionAfterLeagueGamesFinalSeason,
        ));
    }

    /// Standard / backup terms: modest appearance + unused-sub fee.
    fn install_standard_package(&mut self, salary: u32) {
        self.bonuses.push(ContractBonus::new(
            ((salary as f32) * 0.04) as i32,
            ContractBonusType::AppearanceFee,
        ));
        self.bonuses.push(ContractBonus::new(
            ((salary as f32) * 0.005) as i32,
            ContractBonusType::UnusedSubstitutionFee,
        ));
    }

    /// Final guard — strip any inert bonuses/clauses a future caller
    /// might add. The is_inert_* lists are the source of truth for
    /// "decorative without payout site"; the install path enforces it.
    fn strip_inert_terms(&mut self) {
        self.bonuses.retain(|b| !b.bonus_type.is_inert());
        self.clauses.retain(|c| !c.bonus_type.is_inert());
    }

    fn release_clause_value(ability: u8, current_reputation: i16, scale: f32) -> u32 {
        let base = (ability as u32) * (ability as u32) * 4_000;
        let rep_boost = (current_reputation.max(0) as u32) * 8_000;
        ((base + rep_boost) as f32 * scale) as u32
    }
}

#[cfg(test)]
mod free_agent_source_aware_tests {
    use super::*;
    use crate::RetirementReason;
    use crate::club::player::builder::PlayerBuilder;
    use crate::club::player::mind::{
        CareerAnchors, CareerDream, CareerSummit, ChapterKind, DreamKind, GoalKind, MindOption,
        MindSituation,
    };
    use crate::club::player::statistics::{CurrentSeasonEntry, PlayerStatistics};
    use crate::league::Season;
    use crate::shared::fullname::FullName;
    use crate::{
        HappinessEventType, PersonAttributes, PlayerAttributes, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills,
    };
    use chrono::NaiveDate;

    /// Fixtures for the free-agent source-aware dream-move tests.
    /// Wrapped in a unit struct per project convention.
    struct FreeAgentFixtures;

    impl FreeAgentFixtures {
        fn d(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }

        fn dest(rep: u16) -> TeamInfo {
            TeamInfo {
                name: "Dest".to_string(),
                slug: "dest".to_string(),
                reputation: rep,
                league_name: String::new(),
                league_slug: String::new(),
            }
        }

        fn wage(annual: u32) -> PersonalTermsOffer {
            PersonalTermsOffer {
                annual_wage: Some(annual),
                ..PersonalTermsOffer::default()
            }
        }

        fn person(ambition: f32) -> PersonAttributes {
            PersonAttributes {
                adaptability: 10.0,
                ambition,
                controversy: 10.0,
                loyalty: 10.0,
                pressure: 10.0,
                professionalism: 10.0,
                sportsmanship: 10.0,
                temperament: 10.0,
                consistency: 10.0,
                important_matches: 10.0,
                dirtiness: 10.0,
            }
        }

        fn player(age: u8, ambition: f32, world_rep: i16) -> Player {
            let attrs = PlayerAttributes {
                world_reputation: world_rep,
                current_reputation: world_rep,
                current_ability: 130,
                potential_ability: 140,
                ..Default::default()
            };
            let today = Self::d(2026, 4, 26);
            let birth = today
                .checked_sub_signed(chrono::Duration::days(age as i64 * 365))
                .unwrap();
            PlayerBuilder::new()
                .id(1)
                .full_name(FullName::new("X".into(), "Y".into()))
                .birth_date(birth)
                .country_id(1)
                .attributes(Self::person(ambition))
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Striker,
                        level: 20,
                    }],
                })
                .player_attributes(attrs)
                .build()
                .unwrap()
        }

        /// Attach a single most-recent "released by club at reputation `rep`"
        /// entry so the helper has a senior anchor to read off.
        fn attach_released_from(player: &mut Player, rep: u16) {
            let entry = CurrentSeasonEntry {
                team_name: "previous".to_string(),
                team_slug: "previous".to_string(),
                team_reputation: rep,
                league_name: String::new(),
                league_slug: String::new(),
                is_loan: false,
                transfer_fee: None,
                statistics: PlayerStatistics::default(),
                joined_date: Self::d(2025, 8, 1),
                departed_date: Some(Self::d(2026, 4, 1)),
                seq_id: 1,
            };
            player.statistics_history.current.push(entry);
        }

        fn count(p: &Player, ev: HappinessEventType) -> usize {
            p.happiness
                .recent_events
                .iter()
                .filter(|e| e.event_type == ev)
                .count()
        }
    }

    /// A released small-club prospect (last senior rep ~1500) signing
    /// for Real Madrid (dest rep ~9500) must clear the source-aware
    /// gate via the history anchor and fire `DreamMove` on the next
    /// transfer-shock tick. This is the case the original gate failed
    /// closed for — free-agent source rep used to be zero.
    #[test]
    fn released_small_club_prospect_signs_real_madrid_emits_dream_move() {
        let mut p = FreeAgentFixtures::player(22, 15.0, 2000);
        FreeAgentFixtures::attach_released_from(&mut p, 1500);
        let date = FreeAgentFixtures::d(2026, 6, 1);
        p.complete_free_agent_signing(
            &FreeAgentFixtures::dest(9500),
            date,
            42,
            9500,
            Some(&FreeAgentFixtures::wage(80_000)),
        );
        p.process_transfer_shock(date, 0.95, 9500, "es", None);
        assert!(
            FreeAgentFixtures::count(&p, HappinessEventType::DreamMove) >= 1,
            "elite free-agent landing must fire DreamMove once history anchors the source rep"
        );
    }

    /// A high-rep veteran free agent dropping into a mid-tier club is
    /// NOT a dream move — the destination is below the elite gate AND
    /// no source-aware step up exists.
    #[test]
    fn high_rep_veteran_free_agent_to_mid_tier_club_does_not_emit_dream_move() {
        let mut p = FreeAgentFixtures::player(33, 12.0, 7500);
        FreeAgentFixtures::attach_released_from(&mut p, 8000);
        let date = FreeAgentFixtures::d(2026, 6, 1);
        p.complete_free_agent_signing(
            &FreeAgentFixtures::dest(4500),
            date,
            42,
            4500,
            Some(&FreeAgentFixtures::wage(120_000)),
        );
        p.process_transfer_shock(date, 0.45, 4500, "it", None);
        assert_eq!(
            FreeAgentFixtures::count(&p, HappinessEventType::DreamMove),
            0,
            "step-down free-agent landing must not fire DreamMove"
        );
    }

    /// Free agent with NO career history (typical of generated players
    /// fresh out of an academy and immediately released) must not
    /// overfire — the helper returns None, the staged source rep stays
    /// zero, and the source-aware gate fails closed.
    #[test]
    fn free_agent_with_unknown_history_does_not_overfire() {
        let mut p = FreeAgentFixtures::player(22, 17.0, 2000);
        // Deliberately no attach_released_from — empty history.
        assert!(p.statistics_history.current.is_empty());
        assert!(p.statistics_history.items.is_empty());
        let date = FreeAgentFixtures::d(2026, 6, 1);
        p.complete_free_agent_signing(
            &FreeAgentFixtures::dest(9500),
            date,
            42,
            9500,
            Some(&FreeAgentFixtures::wage(80_000)),
        );
        let pending = p.pending_signing.as_ref().expect("pending signing staged");
        assert_eq!(
            pending.source_club_reputation, 0,
            "unknown history must leave source rep at zero"
        );
        // Run the shock pipeline — the source-aware gate must keep
        // silent because the source data is unknown.
        p.process_transfer_shock(date, 0.95, 9500, "es", None);
        assert_eq!(
            FreeAgentFixtures::count(&p, HappinessEventType::DreamMove),
            0,
            "unknown free-agent history must not over-fire DreamMove"
        );
    }

    /// Sanity check: the helper actually returns the rep stamped on a
    /// frozen prior season too, not just the live `current` row.
    #[test]
    fn frozen_history_only_still_anchors_source_rep() {
        use crate::club::player::statistics::PlayerStatisticsHistoryItem;
        let mut p = FreeAgentFixtures::player(24, 14.0, 3000);
        p.statistics_history
            .items
            .push(PlayerStatisticsHistoryItem {
                season: Season::new(2024),
                team_name: "previous".to_string(),
                team_slug: "previous".to_string(),
                team_reputation: 2_000,
                league_name: String::new(),
                league_slug: String::new(),
                is_loan: false,
                transfer_fee: None,
                statistics: PlayerStatistics::default(),
                seq_id: 7,
            });
        let date = FreeAgentFixtures::d(2026, 6, 1);
        p.complete_free_agent_signing(
            &FreeAgentFixtures::dest(9500),
            date,
            42,
            9500,
            Some(&FreeAgentFixtures::wage(80_000)),
        );
        let pending = p.pending_signing.as_ref().expect("pending signing staged");
        assert_eq!(pending.source_club_reputation, 2_000);
    }

    /// Fixtures + assertions for the decisions-register rows the transfer
    /// completion paths now stamp. Wrapped in a unit struct per convention.
    struct MoveFixtures;

    impl MoveFixtures {
        fn team(name: &str) -> TeamInfo {
            TeamInfo {
                name: name.to_string(),
                slug: name.to_ascii_lowercase(),
                reputation: 5_000,
                league_name: String::new(),
                league_slug: String::new(),
            }
        }

        fn dec_count(p: &Player, key: &str) -> usize {
            p.decision_history
                .items
                .iter()
                .filter(|d| d.decision == key)
                .count()
        }

        fn completion<'a>(
            from: &'a TeamInfo,
            to: &'a TeamInfo,
            fee: f64,
            date: NaiveDate,
            record_decision: bool,
        ) -> TransferCompletion<'a> {
            TransferCompletion {
                from,
                history_source: from,
                to,
                fee,
                date,
                mandate: None,
                selling_club_id: 10,
                buying_club_id: 20,
                buying_country_id: 1,
                agreed_wage: None,
                buying_league_reputation: 5_000,
                selling_league_reputation: 5_000,
                source_is_rival: false,
                record_sell_on: None,
                personal_terms: None,
                record_decision,
                loan_buyout: false,
            }
        }
    }

    #[test]
    fn ownership_backfill_keeps_served_tenure_and_signed_promises() {
        let date = FreeAgentFixtures::d(2030, 7, 1);
        let mut player = FreeAgentFixtures::player(22, 10.0, 3000);
        let started = FreeAgentFixtures::d(2027, 7, 1);
        let mut contract =
            PlayerClubContract::new(50_000, date + Duration::days(200)).starting_on(started);
        contract.promised_squad_status = Some((PlayerSquadStatus::FirstTeamRegular, date));
        player.contract = Some(contract);
        player.reconcile_ownership(10, date);
        player.reconcile_ownership(10, date + Duration::days(1));
        let plan = player.plan.as_ref().unwrap();
        assert_eq!(plan.owner, Some(10));
        assert_eq!(plan.started, started);
        assert!(!plan.acquisition_known);
        assert!(!player.signing_protection_active(date));
        assert!(plan.revisions.is_empty());
        assert_eq!(
            player.contract.as_ref().unwrap().promised_squad_status,
            Some((PlayerSquadStatus::FirstTeamRegular, date))
        );
    }

    #[test]
    fn ownership_survives_a_foreign_loan_and_closes_once_on_each_permanent_move() {
        let start = FreeAgentFixtures::d(2026, 8, 1);
        let end = FreeAgentFixtures::d(2027, 6, 1);
        let mut parent = MoveFixtures::team("Parent");
        let mut borrower = MoveFixtures::team("Borrower");
        parent.league_slug = "england".into();
        borrower.league_slug = "spain".into();
        let mut p = FreeAgentFixtures::player(20, 10.0, 3000);
        p.complete_free_agent_signing(&parent, start, 10, 5000, None);
        let original = p.plan.as_ref().unwrap().intention;
        p.complete_loan(LoanCompletion {
            from: &parent,
            history_source: &parent,
            to: &borrower,
            loan_fee: 0.0,
            date: start + Duration::days(5),
            borrowing_club_id: 20,
            borrowing_country_id: 2,
            parent_league_reputation: 5000,
            loan_contract: PlayerClubContract::new_loan(10_000, end, 10, 101, 20),
        });
        p.on_pathway_advanced(20, crate::PathwayStage::MoveOn, 60, end);
        assert_eq!(p.plan.as_ref().unwrap().intention, original);
        assert_ne!(p.pathway_stage(), crate::PathwayStage::MoveOn);
        let mut buy = MoveFixtures::completion(&parent, &borrower, 100_000.0, end, false);
        buy.loan_buyout = true;
        p.complete_transfer(buy);
        assert_eq!(p.closed_plans.len(), 1);
        assert_eq!(p.plan.as_ref().unwrap().owner, Some(20));
        let later = end + Duration::days(370);
        let mut repurchase = MoveFixtures::completion(&borrower, &parent, 250_000.0, later, true);
        repurchase.selling_club_id = 20;
        repurchase.buying_club_id = 10;
        p.complete_transfer(repurchase);
        assert_eq!(p.closed_plans.len(), 2);
        let active = p.plan.as_ref().unwrap();
        assert_eq!((active.owner, active.started), (Some(10), later));
        assert!(active.revisions.is_empty());
        assert_eq!(p.closed_plans[0].plan.intention, original);
        let mut retired = p.clone();
        retired.announce_retirement(later, RetirementReason::Age);
        retired.announce_retirement(later, RetirementReason::Age);
        assert_eq!(retired.closed_plans.len(), 3);
        p.on_spell_change(SpellChange::release(10), 0, later);
        p.on_spell_change(SpellChange::release(10), 0, later);
        assert_eq!(p.closed_plans.len(), 3);
        assert!(p.plan.is_none());
    }

    #[test]
    fn new_signing_mandates_use_the_annual_salary_on_the_installed_contract() {
        let date = FreeAgentFixtures::d(2026, 7, 1);
        let from = MoveFixtures::team("Old FC");
        let to = MoveFixtures::team("New FC");
        let terms = FreeAgentFixtures::wage(120_000);
        let mut player = FreeAgentFixtures::player(24, 12.0, 3_000);
        let mut transfer = MoveFixtures::completion(&from, &to, 250_000.0, date, true);
        transfer.agreed_wage = terms.annual_wage;
        player.complete_transfer(transfer);
        assert_eq!(player.contract.as_ref().unwrap().salary, 120_000);
        assert_eq!(player.mandate().unwrap().approved_wage, 120_000.0);
        assert_eq!(player.mandate().unwrap().approved_fee, 250_000.0);

        let mut free = FreeAgentFixtures::player(19, 12.0, 3_000);
        free.complete_free_agent_signing(&to, date, 20, 5_000, Some(&terms));
        assert_eq!(free.contract.as_ref().unwrap().salary, 120_000);
        assert_eq!(free.mandate().unwrap().approved_wage, 120_000.0);
        assert_eq!(free.mandate().unwrap().approved_fee, 0.0);
    }

    /// A fee-bearing permanent transfer stamps a `dec_transfer_completed`
    /// row whose movement carries both clubs and the fee.
    #[test]
    fn complete_transfer_records_permanent_transfer_decision() {
        let mut p = FreeAgentFixtures::player(24, 12.0, 3000);
        let from = MoveFixtures::team("Old FC");
        let to = MoveFixtures::team("New FC");
        let date = FreeAgentFixtures::d(2026, 7, 1);
        p.complete_transfer(MoveFixtures::completion(
            &from,
            &to,
            2_500_000.0,
            date,
            true,
        ));

        assert_eq!(MoveFixtures::dec_count(&p, "dec_transfer_completed"), 1);
        let row = p
            .decision_history
            .items
            .iter()
            .find(|d| d.decision == "dec_transfer_completed")
            .unwrap();
        assert!(
            row.movement.contains("Old FC"),
            "movement: {}",
            row.movement
        );
        assert!(
            row.movement.contains("New FC"),
            "movement: {}",
            row.movement
        );
        assert!(row.movement.contains('→'), "movement: {}", row.movement);
    }

    /// A zero-fee club-to-club move reads as a free transfer, not a
    /// permanent one.
    #[test]
    fn complete_transfer_free_move_records_free_transfer_decision() {
        let mut p = FreeAgentFixtures::player(24, 12.0, 3000);
        let from = MoveFixtures::team("Old FC");
        let to = MoveFixtures::team("New FC");
        let date = FreeAgentFixtures::d(2026, 7, 1);
        p.complete_transfer(MoveFixtures::completion(&from, &to, 0.0, date, true));

        assert_eq!(
            MoveFixtures::dec_count(&p, "dec_free_transfer_completed"),
            1
        );
        assert_eq!(MoveFixtures::dec_count(&p, "dec_transfer_completed"), 0);
    }

    /// The loan-buyout path reuses `complete_transfer` to flip ownership but
    /// narrates itself with `dec_loan_buyout`; `record_decision: false` must
    /// keep the generic transfer row off so one event reads as one decision.
    #[test]
    fn complete_transfer_suppresses_decision_when_flagged() {
        let mut p = FreeAgentFixtures::player(24, 12.0, 3000);
        let from = MoveFixtures::team("Old FC");
        let to = MoveFixtures::team("New FC");
        let date = FreeAgentFixtures::d(2026, 7, 1);
        p.complete_transfer(MoveFixtures::completion(
            &from,
            &to,
            1_000_000.0,
            date,
            false,
        ));

        assert_eq!(MoveFixtures::dec_count(&p, "dec_transfer_completed"), 0);
        assert_eq!(
            MoveFixtures::dec_count(&p, "dec_free_transfer_completed"),
            0
        );
    }

    /// A free-agent capture is a genuine recruitment decision — one
    /// `dec_free_agent_signed` row naming the club he joined.
    #[test]
    fn complete_free_agent_signing_records_signed_decision() {
        let mut p = FreeAgentFixtures::player(24, 12.0, 3000);
        let date = FreeAgentFixtures::d(2026, 7, 1);
        p.complete_free_agent_signing(
            &FreeAgentFixtures::dest(5000),
            date,
            42,
            5000,
            Some(&FreeAgentFixtures::wage(60_000)),
        );

        assert_eq!(MoveFixtures::dec_count(&p, "dec_free_agent_signed"), 1);
    }

    // ── What a move leaves in his memory ────────────────────────────
    //
    // Phase 1b of `docs/player_mind.md`. Until this tap the player mind
    // had exactly one live emit site in the whole simulation, and the
    // `.dev/mind` census read back zero episodes across sixty thousand
    // players after a month.

    #[test]
    fn a_player_sold_against_his_will_remembers_which_club_did_it() {
        let from = MoveFixtures::team("Old FC");
        let to = MoveFixtures::team("New FC");
        let date = FreeAgentFixtures::d(2026, 7, 1);
        let mut player = FreeAgentFixtures::player(24, 12.0, 3000);

        // He has not asked to go and nothing is pulling him out.
        assert!(!player.statuses.has(PlayerStatusType::Req));
        player.complete_transfer(MoveFixtures::completion(
            &from,
            &to,
            5_000_000.0,
            date,
            true,
        ));

        let ctx = player.mind_context(date, Some(20));
        assert!(
            player.mind.club_sentiment(10, &ctx) < 0.0,
            "the club that sold him is not remembered fondly"
        );
        assert!(
            player.mind.census().episodes >= 2,
            "leaving and arriving are two events, not one"
        );
        assert!(
            player.mind.census().flashbulbs >= 1,
            "being sold against your will is a career landmark"
        );
    }

    #[test]
    fn listed_and_sold_while_wanting_to_stay() {
        let from = MoveFixtures::team("Old FC");
        let to = MoveFixtures::team("New FC");
        let date = FreeAgentFixtures::d(2026, 7, 1);
        let mut player = FreeAgentFixtures::player(24, 12.0, 3000);
        player.statuses.add(date, PlayerStatusType::Lst);

        player.complete_transfer(MoveFixtures::completion(
            &from,
            &to,
            5_000_000.0,
            date,
            true,
        ));

        let ctx = player.mind_context(date, Some(20));
        assert!(
            player.mind.club_sentiment(10, &ctx) < 0.0,
            "the club put him up for sale; that was never his idea"
        );
        assert!(player.mind.census().flashbulbs >= 1);
    }

    #[test]
    fn he_asked() {
        let from = MoveFixtures::team("Old FC");
        let to = MoveFixtures::team("New FC");
        let date = FreeAgentFixtures::d(2026, 7, 1);
        let mut player = FreeAgentFixtures::player(24, 12.0, 3000);
        player.statuses.add(date, PlayerStatusType::Req);
        player.statuses.add(date, PlayerStatusType::Lst);

        player.complete_transfer(MoveFixtures::completion(
            &from,
            &to,
            5_000_000.0,
            date,
            true,
        ));

        let ctx = player.mind_context(date, Some(20));
        assert!(
            player.mind.club_sentiment(10, &ctx) >= 0.0,
            "listed because he asked, so he holds nothing against the club"
        );
        assert_eq!(player.mind.census().flashbulbs, 0);
    }

    #[test]
    fn a_move_he_engineered_leaves_no_grudge_behind() {
        let from = MoveFixtures::team("Old FC");
        let to = MoveFixtures::team("New FC");
        let date = FreeAgentFixtures::d(2026, 7, 1);
        let mut player = FreeAgentFixtures::player(24, 12.0, 3000);
        player.statuses.add(date, PlayerStatusType::Req);

        player.complete_transfer(MoveFixtures::completion(
            &from,
            &to,
            5_000_000.0,
            date,
            true,
        ));

        let ctx = player.mind_context(date, Some(20));
        assert!(
            player.mind.club_sentiment(10, &ctx) >= 0.0,
            "he asked to leave; the club granting it is not a betrayal"
        );
        assert_eq!(
            player.mind.census().flashbulbs,
            0,
            "and nothing about it is a landmark"
        );
    }

    /// A player who has been somewhere and means to go somewhere.
    fn with_a_career(player: &mut Player, date: NaiveDate) -> CareerAnchors {
        let today = MindClock::day(date);
        let s = MindSituation {
            ambition: 18.0,
            own_level: 130,
            ceiling: 150,
            club_reputation: 0.6,
            starter_ratio: 0.9,
            appearances_tracked: 30,
            division_reputation: 8000,
            ..MindSituation::neutral()
        };
        player.mind.career.seed_anchors(
            &s,
            10,
            Some(CareerSummit {
                league_reputation: 9000,
                club_id: 3,
                club_standing: 0.8,
                reached_on: today,
                last_regular_on: today,
                level_then: 130,
            }),
            true,
            today,
        );
        player.mind.career.anchors
    }

    fn holds_the_same_career(player: &Player, before: &CareerAnchors) {
        let now = player.mind.career.anchors;
        assert_eq!(now.dream, before.dream);
        assert_eq!(now.summit, before.summit);
        assert_eq!(now.chapters.as_slice(), before.chapters.as_slice());
    }

    #[test]
    fn a_loan_needs_fresh_starts_but_buying_him_in_place_keeps_them() {
        let parent = MoveFixtures::team("Parent");
        let borrower = MoveFixtures::team("Borrower");
        let start = FreeAgentFixtures::d(2026, 9, 1);
        let end = FreeAgentFixtures::d(2027, 6, 1);
        let mut p = FreeAgentFixtures::player(22, 12.0, 3000);
        p.complete_free_agent_signing(&parent, start, 10, 5000, None);
        let first = MindClock::day(start) - 7;
        p.mind.career.anchors.dream = Some(CareerDream {
            kind: DreamKind::MakeACareer,
            arrived: true,
            arrived_on: first,
            target_standing: 0.4,
            ..CareerDream::default_on(first)
        });
        p.happiness.appearances_tracked = 18;
        p.happiness.starter_ratio = 0.9;
        p.complete_loan(LoanCompletion {
            from: &parent,
            history_source: &parent,
            to: &borrower,
            loan_fee: 0.0,
            date: start,
            borrowing_club_id: 20,
            borrowing_country_id: 2,
            parent_league_reputation: 5000,
            loan_contract: PlayerClubContract::new_loan(10_000, end, 10, 101, 20),
        });
        assert_eq!(p.happiness.appearances_tracked, 0);
        let loss = p.mind.career.anchors.chapters.iter().last().unwrap();
        assert_eq!(
            (loss.kind, loss.club_id, loss.league_reputation),
            (ChapterKind::LostIt, 10, 5000)
        );
        let assess = |p: &mut Player, on| {
            let mut view = p.mind_situation(on, 2, "");
            view.set_senior_reputation(6800);
            view.division_reputation = 6200;
            p.mind.tick_with(&p.mind_context(on, Some(20)), &view);
        };
        assess(&mut p, start);
        assert!(!p.mind.career.has_arrived());
        p.happiness.appearances_tracked = 8;
        p.happiness.starter_ratio = 0.8;
        assess(&mut p, end - Duration::days(7));
        assert!(p.mind.career.has_arrived());
        let signs_for_his_place = |p: &Player| {
            p.mind
                .deliberate(MindOption::SignContract)
                .as_slice()
                .iter()
                .any(|reason| reason.goal == GoalKind::StayAtThisClub)
        };
        assert!(!signs_for_his_place(&p));
        let mut buy = MoveFixtures::completion(&parent, &borrower, 100_000.0, end, false);
        buy.loan_buyout = true;
        p.complete_transfer(buy);
        assert!(signs_for_his_place(&p));
        assert_eq!(p.happiness.appearances_tracked, 8);
        assert_eq!(p.happiness.starter_ratio, 0.8);
        assess(&mut p, end);
        assert!(p.mind.career.has_arrived());
        p.on_spell_change(SpellChange::release(20), 0, end + Duration::days(7));
        assert!(!p.mind.career.has_arrived());
        assert_eq!(p.happiness.appearances_tracked, 0);
        let anchors = &p.mind.career.anchors;
        assert_eq!(anchors.dream.unwrap().arrived_on, first);
        let changes: Vec<_> = anchors
            .chapters
            .iter()
            .filter(|c| {
                matches!(
                    c.kind,
                    ChapterKind::Arrived | ChapterKind::Regained | ChapterKind::LostIt
                )
            })
            .map(|c| (c.kind, c.club_id))
            .collect();
        assert_eq!(
            changes,
            [
                (ChapterKind::LostIt, 10),
                (ChapterKind::Regained, 20),
                (ChapterKind::LostIt, 20)
            ]
        );
    }

    #[test]
    fn a_homecoming_survives_a_domestic_sale_but_ends_on_departure_abroad() {
        let start = FreeAgentFixtures::d(2028, 6, 16);
        let mut p = FreeAgentFixtures::player(34, 12.0, 3000);
        let first = MindClock::day(start) - 30;
        p.mind.career.anchors.dream = Some(CareerDream {
            kind: DreamKind::FinishAtHome,
            arrived: true,
            arrived_on: first,
            ..CareerDream::default_on(first)
        });
        let a = MoveFixtures::team("A");
        let b = MoveFixtures::team("B");
        p.complete_transfer(MoveFixtures::completion(&a, &b, 0.0, start, true));
        assert!(p.mind.career.has_arrived());
        assert!(p.mind.career.anchors.chapters.is_empty());
        let mut abroad = MoveFixtures::completion(&b, &a, 0.0, start + Duration::days(1), true);
        abroad.selling_club_id = 20;
        abroad.buying_club_id = 30;
        abroad.buying_country_id = 2;
        p.complete_transfer(abroad);
        assert!(!p.mind.career.has_arrived());
        let losses = p.mind.career.anchors.chapters.as_slice();
        assert_eq!(losses.len(), 1);
        assert_eq!(
            (losses[0].kind, losses[0].club_id),
            (ChapterKind::LostIt, 20)
        );
    }

    #[test]
    fn napoli_is_where_he_lost_his_place_on_16_june_2028() {
        let mut p = FreeAgentFixtures::player(30, 12.0, 3000);
        let before = FreeAgentFixtures::d(2028, 6, 12);
        let signed = FreeAgentFixtures::d(2028, 6, 16);
        let monday = FreeAgentFixtures::d(2028, 6, 19);
        let napoli = MoveFixtures::team("Napoli");
        let juve = MoveFixtures::team("Juventus");
        p.mind.career.anchors.dream = Some(CareerDream {
            kind: DreamKind::ReachTheTop,
            target_standing: 0.7,
            ..CareerDream::default_on(MindClock::day(before))
        });
        p.happiness.starter_ratio = 0.8;
        p.happiness.appearances_tracked = 20;
        let mut view = p.mind_situation(before, 1, "");
        view.set_senior_reputation(8100);
        view.division_reputation = 8700;
        p.mind.tick_with(&p.mind_context(before, Some(10)), &view);
        assert!(p.mind.career.has_arrived());
        let mut sale = MoveFixtures::completion(&napoli, &juve, 1_000_000.0, signed, true);
        sale.selling_league_reputation = 8700;
        p.complete_transfer(sale);
        assert!(!p.mind.career.has_arrived());
        let mut view = p.mind_situation(monday, 1, "");
        view.set_senior_reputation(9100);
        view.division_reputation = 8800;
        p.mind.tick_with(&p.mind_context(monday, Some(20)), &view);
        let anchors = &p.mind.career.anchors;
        let losses: Vec<_> = anchors
            .chapters
            .iter()
            .filter(|c| c.kind == ChapterKind::LostIt)
            .map(|c| (c.club_id, c.league_reputation, MindClock::date(c.on)))
            .collect();
        assert_eq!(losses, [(10, 8700, signed)]);
        assert_eq!(anchors.dream.unwrap().arrived_on, MindClock::day(before));
        assert!(!p.mind.career.has_arrived());
    }

    #[test]
    fn a_sale_keeps_them() {
        let from = MoveFixtures::team("Old FC");
        let to = MoveFixtures::team("New FC");
        let date = FreeAgentFixtures::d(2026, 7, 1);
        let mut player = FreeAgentFixtures::player(24, 12.0, 3000);
        let before = with_a_career(&mut player, date);

        player.complete_transfer(MoveFixtures::completion(
            &from,
            &to,
            5_000_000.0,
            date,
            true,
        ));

        holds_the_same_career(&player, &before);
    }

    #[test]
    fn a_release_keeps_them() {
        let date = FreeAgentFixtures::d(2026, 7, 1);
        let mut player = FreeAgentFixtures::player(24, 12.0, 3000);
        let before = with_a_career(&mut player, date);
        player.reset_on_club_change();
        holds_the_same_career(&player, &before);
    }

    #[test]
    fn a_retired_players_career_can_still_be_read() {
        let from = MoveFixtures::team("Old FC");
        let date = FreeAgentFixtures::d(2026, 7, 1);
        let mut player = FreeAgentFixtures::player(36, 12.0, 3000);
        let before = with_a_career(&mut player, date);
        player.retire_from_squad(&from, date, RetirementReason::Age);
        holds_the_same_career(&player, &before);
    }

    #[test]
    fn arriving_somewhere_is_remembered_about_the_new_club() {
        let from = MoveFixtures::team("Old FC");
        let to = MoveFixtures::team("New FC");
        let date = FreeAgentFixtures::d(2026, 7, 1);
        let mut player = FreeAgentFixtures::player(24, 12.0, 3000);
        player.statuses.add(date, PlayerStatusType::Req);

        player.complete_transfer(MoveFixtures::completion(
            &from,
            &to,
            5_000_000.0,
            date,
            true,
        ));

        let ctx = player.mind_context(date, Some(20));
        assert!(
            player.mind.club_sentiment(20, &ctx) > 0.0,
            "signing for a club is a good day"
        );
    }
}
