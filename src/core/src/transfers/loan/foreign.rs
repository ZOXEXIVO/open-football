//! The cross-border half of the loan market.
//!
//! Same three stages as [`super::scan`] — read the board, offer it to every
//! club with appetite, commit what they asked for — but from a different kind
//! of input. This side never resolves a `Player`: it works entirely from
//! `&[&PlayerSummary]`, the snapshot the world pass builds of everyone outside
//! this country. That is a **data-shape** fork rather than a reach fork, which
//! is why it is still its own file: collapsing it onto the domestic scan needs
//! one target view both a live `Player` and a `PlayerSummary` can present, and
//! the eligibility here is genuinely different besides — region prestige,
//! market visibility, scout regions, and the compatriot sweep have no domestic
//! counterpart.

use super::incentive::Quote;
use super::observation::{LoanCheck, LoanLook, LoanReview, LoanRoute, Outreach};
use super::placement::Reply;
use super::{Contribution, LoanRefusal, StartBonus};
use crate::SimulatorData;
use crate::club::player::happiness::CompletedLoanSpell;
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::TransferRoutePolicy;
use crate::transfers::loan::LoanPipeline;
use crate::transfers::market::knowledge::PlacementReach;
use crate::transfers::market::window::MarketCadence;
use crate::transfers::pipeline::InterestStage;
use crate::transfers::pipeline::ShortlistCandidateStatus;
use crate::transfers::scouting::brief::LoanLead;
use crate::transfers::scouting::judgement::ScoutView;
use crate::transfers::scouting::visit::{LoanVisit, ScoutFixtures, VisitBooking};
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::view::club::ClubView;
use crate::transfers::view::player::{PlayerSummaryBuilder, SummaryClubContext};
use crate::transfers::view::world::ForeignPool;
use crate::utils::PerformanceProfiler;
use chrono::NaiveDate;
use log::debug;
use std::cell::{OnceCell, RefCell};

use crate::club::staff::coach::projection::ArrivalCandidate;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::ScoutingRegion;
use crate::transfers::deal::offer::{ArrivalTerm, TransferClause, TransferOffer};
use crate::transfers::deal::reason::TransferReason;
use crate::transfers::gate::build::Suitor;
use crate::transfers::gate::stance::PlayerStanceBuilder;
use crate::transfers::gate::{MoveTerms, PursuitAction, TransferMovePlausibility};
use crate::transfers::loan::interest::{
    BorrowerTaste, GroupPressure, InterestDraw, LoanCandidateProfile,
};
use crate::transfers::market::knowledge::{ClubMarketKnowledge, PlacementReachIndex};
use crate::transfers::market::{TransferListing, TransferListingOrigin, TransferListingType};
use crate::transfers::pipeline::processor::PlayerSummary;
use crate::transfers::pipeline::trace::{MarketSwitches, TransferTrace};
use crate::transfers::pipeline::{TransferNeedReason, TransferRequest, TransferRequestStatus};
use crate::transfers::squad::arrival::{LoanFootballBoard, LoanOutlook, LoanPromise};
use crate::transfers::{MarketAffinity, MarketAffinityInputs, MarketMap, MoveKind};
use crate::utils::FormattingUtils;
use crate::{Club, Country, Language, PlayerFieldPositionGroup, ReputationLevel, Team};

use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::transfers::pipeline::ClubTransferPlan;

use super::*;
use crate::transfers::loan::legacy::{LegacyForeignGate, LegacyLoanGuard};

/// Everyone outside this country who could plausibly be borrowed, plus the
/// geography that decides who can even be seen from here.
struct ForeignLoanBoard<'a> {
    loans: Vec<&'a PlayerSummary>,
    funded: Vec<&'a PlayerSummary>,
    has_compatriots: bool,
    by_group: [Vec<&'a PlayerSummary>; PlayerFieldPositionGroup::COUNT],
    mid_season_window: bool,
    /// Loan corridor per `(passport, league he plays in)`, memoised while the
    /// board was filtered. The same number gates and weights: a route this
    /// country barely works is not a candidate it takes as readily as one it
    /// works every window.
    visibility: FxHashMap<(u32, u32), f32>,
}

impl ForeignLoanBoard<'_> {
    /// How plausible borrowing this man is from here, 0..1. Every player on
    /// the board was scored to get here, so the lookup always hits.
    fn visibility(&self, p: &PlayerSummary) -> f32 {
        self.visibility
            .get(&(p.nationality_country_id, p.country_id))
            .copied()
            .unwrap_or(1.0)
    }
}

/// One borrowing club's cross-border turn, resolved once.
struct ForeignBorrower<'a> {
    football: LoanFootballBoard<'a>,
    country_id: u32,
    club_region: ScoutingRegion,
    /// Languages spoken where he would be playing — the third of the
    /// three things that make a place familiar to him.
    country_language_mask: u64,
    club: &'a Club,
    plan: &'a ClubTransferPlan,
    team: &'a Team,
    team_rep: u16,
    invited: bool,
    ordinary_foreign_scan: bool,
    compatriot_sweep: bool,
    borrower_league_rep: u16,
    max_loan_fee: f64,
    country: &'a Country,
    load: &'a MarketLoad,
    facts: OnceCell<BorrowerFacts<'a>>,
    /// What the club knows of each source country, memoised: the board
    /// memoises the CORRIDOR per (passport, league), and knowledge is the
    /// other half of the reach and belongs to the club rather than the
    /// country.
    knowledge: RefCell<FxHashMap<u32, f32>>,
    market_map: &'a MarketMap,
    /// Every lending club's placement map — the lender's own half of the
    /// geography, which this country's borrow cannot read live.
    placement_reach: &'a PlacementReachIndex,
    date: NaiveDate,
}

/// The per-club lookups and numbers used by a cross-border borrower turn.
struct BorrowerFacts<'a> {
    avg_ability: u8,
    scout_regions: Vec<ScoutingRegion>,
    scout_countries: Vec<(u32, u8)>,
    max_scans: usize,
    position_depth: BorrowerPositionDepth,
    profile: Option<LoanBorrowerProfile>,
    buyer_ctx: Suitor<'a>,
    taste: BorrowerTaste,
    open_requests: Vec<TransferRequest>,
}

impl<'a> ForeignBorrower<'a> {
    /// Most invitations end at the fee, funding or minutes check. Read the
    /// full scouting and squad assessment only for a club that needs it.
    fn facts(&self) -> &BorrowerFacts<'a> {
        self.facts.get_or_init(|| {
            ForeignLoanScan::borrower_facts(
                self.country,
                self.club,
                self.team,
                self.date,
                self.load,
                self.borrower_league_rep,
                self.team.reputation.level(),
                self.max_loan_fee,
            )
        })
    }

    /// Floor under the knowledge half of the reach — a club may LOOK at a
    /// market it does not work. The same floor
    /// [`crate::transfers::gate::TransferMovePlausibility`] applies to the
    /// buy side's knowledge term, folded in here because the summary path
    /// hands the gate the two of them already multiplied.
    const KNOWLEDGE_FLOOR: f32 = 0.5;

    /// How well this club knows one foreign market, 0..1 — its ledger, its
    /// scouts and its country's card, exactly as a permanent approach
    /// reads it. Memoised per country: a pass scores thousands of
    /// candidates against a few dozen source markets.
    fn knowledge_of(&self, country_id: u32) -> f32 {
        if let Some(cached) = self.knowledge.borrow().get(&country_id) {
            return *cached;
        }
        let best_scout_level = self
            .facts()
            .scout_countries
            .iter()
            .find(|(id, _)| *id == country_id)
            .map(|(_, level)| *level)
            .unwrap_or(0);
        let value = ClubMarketKnowledge::knowledge(
            self.market_map,
            self.country_id,
            &self.club.market_ledger,
            best_scout_level,
            country_id,
            self.date,
        );
        self.knowledge.borrow_mut().insert(country_id, value);
        value
    }

    /// How far this club's market reaches to ONE candidate abroad — the
    /// loan corridor times what the club knows of the market he is in.
    ///
    /// The same product a permanent cross-border approach is measured on
    /// (`market_geography`), so `thresholds::MARKET_REACH_FLOOR` means the
    /// same thing on a loan as it does on a purchase: the club may watch
    /// him, and that is all. The MAX over the lending country and the
    /// passport for the same reason the buy side takes it — a club with a
    /// Brazil man can see a Brazilian at Porto.
    fn prefers_alternative(&self, player: &PlayerSummary, level: u8, fee: f64) -> bool {
        let club = self.club;
        let academy = club.academy.players.iter().any(|own| {
            own.position() == player.position
                && club.academy.pathway_readiness_score(own, self.date) >= 50
                && AbilityEstimator::level_on(own, self.date) >= level
        });
        let plan = &club.transfer_plan;
        academy
            || self
                .facts()
                .open_requests
                .iter()
                .filter(|r| r.position.position_group() == player.position_group)
                .any(|r| {
                    plan.shortlists
                        .iter()
                        .filter(|list| list.transfer_request_id == r.id)
                        .flat_map(|list| &list.candidates)
                        .filter(|c| {
                            c.player_id != player.player_id
                                && c.status == ShortlistCandidateStatus::Available
                                && c.estimated_fee <= fee.min(r.budget_allocation)
                        })
                        .any(|c| {
                            plan.known_player(c.player_id)
                                .is_some_and(|p| p.confidence >= 0.6 && p.assessed_ability >= level)
                        })
                })
    }

    fn project(
        &self,
        summary: &PlayerSummary,
        quoted_fee: Option<u32>,
    ) -> Result<(f64, PlacementMinutes), Reply> {
        let ordinary_fee = self.quoted(summary) * LoanMoney::OFFER_SHARE;
        let fee = quoted_fee.map_or(ordinary_fee, |quoted| ordinary_fee.min(f64::from(quoted)));
        let minimum = summary.placement.map_or(0.50, |r| r.minimum);
        let home_share = summary.planned_share.unwrap_or(summary.starter_share);
        if fee > self.max_loan_fee {
            return Err(Reply::Skipped("fee"));
        }
        if summary.parent_loan.is_some_and(|parent| {
            !LoanAgreement::needs_projection(
                &parent.willingness,
                summary.player_id,
                self.look(summary, None),
            )
        }) {
            return Err(Reply::Skipped("parent_hold"));
        }
        // A purchase brief can be more demanding than the coach's rotation.
        // Assess a free offer on the work the player could actually do.
        let brief = if self.funded_offer(summary) {
            None
        } else {
            Invitation::brief(self.club, summary)
        };
        let (minutes, _, _) = self.minutes(summary, brief)?;
        if minutes.away < minimum && summary.placement.is_none_or(|r| r.preference.is_none())
            || minutes.away <= home_share
        {
            return Err(Reply::Skipped("minutes"));
        }
        Ok((fee, minutes))
    }

    fn answer(
        &self,
        country: &Country,
        board: &ForeignLoanBoard<'_>,
        summary: &PlayerSummary,
        quoted_fee: Option<u32>,
        funds: u32,
    ) -> Result<(f64, Option<StartBonus>), Reply> {
        let day = self.date;
        let borrower = self.club.id;
        let timing = PerformanceProfiler::stage_scope("placement_role", 4);
        let (fee, minutes) = self.project(summary, quoted_fee)?;
        drop(timing);
        let end = LoanPipeline::season_end(country, borrower, day);
        let terms = if country.id == summary.country_id {
            LoanPromise::domestic(
                country,
                borrower,
                summary.club_id,
                summary.player_id,
                true,
                end,
                day,
            )
        } else {
            LoanPromise::foreign(country, borrower, summary, true, end, day, None)
        };
        let Some(terms) = terms else {
            return Err(Reply::Skipped("terms"));
        };
        let quote = Quote::read(&terms, day, summary.salary, fee, funds);
        self.look(summary, None).outreach(Outreach::Package {
            market: country.id,
            fee: fee.round() as u32,
            salary: summary.salary,
            wage: terms.borrower_wage,
            charge: terms.loan_match_fee,
            forecast_pct: (terms.loan_job.map_or(minutes.away, |j| j.forecast) * 100.0).round()
                as u8,
            end: terms.loan_end.unwrap_or(end),
        });
        let Some((_, level, _)) = self.agreement_for(board, summary, None, &mut None) else {
            return Err(Reply::Declined);
        };
        self.look(summary, None).outreach(Outreach::Quote {
            ordinary: quote.ordinary,
            extra: quote.bonus.map_or(0, |b| b.per_start),
            cap: quote.bonus.map_or(0, |b| b.limit),
            expected: quote.expected,
            net: quote.net as u64,
        });
        if self.prefers_alternative(summary, level, quote.net)
            || ForeignLoanScan::foreign_interest(self, board, summary, level, quote.net).is_none()
        {
            return Err(Reply::Alternative);
        }
        Ok((fee, quote.bonus))
    }

    fn asking(p: &PlayerSummary) -> f64 {
        p.listed_loan_fee.unwrap_or(p.estimated_value * 0.1)
    }

    fn funded_offer(&self, p: &PlayerSummary) -> bool {
        p.is_loan_listed
            && p.placement.is_some()
            && self.football.funded(p.loan_support, Self::asking(p))
    }

    fn advertised_here(&self, p: &PlayerSummary) -> bool {
        ForeignLoanScan::regional_offer(self.country, p)
            && p.seller_ctx.club_reputation_score > self.team.reputation.overall_score()
            && self.funded_offer(p)
    }

    fn quoted(&self, p: &PlayerSummary) -> f64 {
        self.football.quote(p.loan_support, Self::asking(p))
    }

    fn investigate(&self, p: &PlayerSummary, pay: Contribution, look: LoanLook) -> Reply {
        let Some(mut job) = p.placement else {
            return Reply::Deferred;
        };
        job.support = p.loan_support;
        let home = p.planned_share.unwrap_or(p.starter_share);
        let Some(share) = self
            .football
            .vacancy(ArrivalCandidate::from_market(p), job, home, None)
        else {
            look.record(LoanCheck::NoRole);
            return Reply::Skipped("role");
        };
        if pay.check(f32::from(share) / 100.0, home, look).is_none() {
            return Reply::Skipped("budget");
        }
        if !self.advertised_here(p)
            && !TransferMovePlausibility::read(
                &self.facts().buyer_ctx,
                p,
                MoveTerms::loan(false),
                self.market_map,
            )
            .reaches(PursuitAction::KeepFile.needs())
        {
            return Reply::Skipped("reach");
        }
        if self
            .club
            .transfer_plan
            .loan_visits
            .iter()
            .any(|v| v.player == p.player_id && v.live(self.date))
        {
            return Reply::Skipped("existing_lead");
        }
        look.record(LoanCheck::Unassessed);
        if !self.team.staffs.find_scouts().is_empty() {
            return Reply::Question(share, pay.wage);
        }
        LoanLead::consider(self.club, p, self.date).map_or(Reply::Deferred, Reply::Referred)
    }

    fn approach(
        &self,
        board: &ForeignLoanBoard<'_>,
        best: &PlayerSummary,
        reason: TransferReason,
        request: Option<&TransferRequest>,
        from_compatriot_sweep: bool,
    ) -> ForeignLoanAction {
        let staged = ForeignLoanStance::read(&self.facts().buyer_ctx, best, self.market_map);
        ForeignLoanAction {
            bonus: None,
            club_id: self.club.id,
            player: best.clone(),
            offer_amount: FormattingUtils::round_fee(self.quoted(best) * LoanMoney::OFFER_SHARE),
            reason,
            request_id: request.map(|r| r.id),
            is_development: best.placement.is_some()
                || ForeignUnsolicitedLoanTarget::development_for(best)
                || request.is_some_and(|r| r.reason == TransferNeedReason::DevelopmentSigning),
            from_compatriot_sweep,
            player_importance: staged.0,
            sporting_drop: staged.1,
            loan_verdict: self.stamped_verdict(board, best, request),
        }
    }

    fn market_reach(&self, board: &ForeignLoanBoard<'_>, p: &PlayerSummary) -> f32 {
        if MarketSwitches::loan_reach_off() || self.market_map.is_silent() {
            return 1.0;
        }
        let knowledge = self
            .knowledge_of(p.country_id)
            .max(self.knowledge_of(p.nationality_country_id));
        let reach = (board.visibility(p) * knowledge.max(Self::KNOWLEDGE_FLOOR)).clamp(0.0, 1.0);
        let contacted = p.placement_contacts.as_ref().is_some_and(|destinations| {
            destinations
                .iter()
                .flatten()
                .any(|d| d.club == self.club.id && d.through > self.date)
        });
        let observed = self
            .club
            .transfer_plan
            .appearance_interest
            .get(&p.player_id)
            .is_some_and(|rows| {
                rows.iter()
                    .any(|r| (0..=365).contains(&(self.date - r.decided_on).num_days()))
            });
        self.facts().buyer_ctx.tournaments.reach(
            &p.experience,
            if contacted || observed || self.advertised_here(p) {
                reach.max(0.65)
            } else {
                reach
            },
        )
    }

    /// How far the PARENT's own placement network reaches into this
    /// country, 0..1.
    fn placement_trust(&self, p: &PlayerSummary) -> f32 {
        if MarketSwitches::loan_placement_off() || self.market_map.is_silent() {
            return 1.0;
        }
        self.placement_reach.trust(
            self.market_map,
            p.club_id,
            p.country_id,
            self.country_id,
            self.date,
        )
    }

    /// How familiar this country is to HIM — his own corridor, his
    /// diaspora, or a language he speaks.
    fn familiarity(&self, p: &PlayerSummary) -> f32 {
        if MarketSwitches::loan_familiarity_off() || self.market_map.is_silent() {
            return 1.0;
        }
        MarketAffinity::player_affinity(
            self.market_map,
            p.nationality_country_id,
            self.country_id,
            p.language_profile.affinity_for(self.country_language_mask),
        )
    }

    /// What the three sides would agree on for this cross-border pair,
    /// 0..1 — the same four terms the domestic scan prices, off the
    /// staged summary.
    ///
    /// The parent's own willingness, the arc the player is living out
    /// and the wage his club would keep paying all travel on the
    /// summary: this country cannot reach into his club's squad to read
    /// any of them, which is the same reason `leave_pressure` travels.
    fn look(&self, p: &PlayerSummary, request: Option<&TransferRequest>) -> LoanLook {
        LoanLook::new(
            self.date,
            if self.invited {
                LoanRoute::Invitation
            } else {
                LoanRoute::Foreign
            },
            p.player_id,
            p.club_id,
            self.club.id,
        )
        .brief(request)
    }

    fn agreement_for(
        &self,
        board: &ForeignLoanBoard<'_>,
        p: &PlayerSummary,
        request: Option<&TransferRequest>,
        enquiry: &mut Option<LoanEnquiry>,
    ) -> Option<(f32, u8, f64)> {
        let look = self.look(p, request);
        look.record(LoanCheck::Evaluated);
        if p.parent_loan.is_some_and(|parent| {
            !LoanAgreement::needs_projection(&parent.willingness, p.player_id, look)
        }) {
            return None;
        }
        let (minutes, level, pay) = match self.minutes(p, request) {
            Ok(terms) => terms,
            Err(Reply::Question(priority, wage)) if !self.invited => {
                let placement = p.placement?;
                let q = LoanEnquiry::for_request(
                    request,
                    placement,
                    (p.club_id, p.player_id),
                    (self.country_id, self.club.id),
                    self.date,
                    LoanPipeline::season_end(self.country, self.club.id, self.date),
                    priority,
                    wage,
                );
                if q.fits(placement)
                    && !q.repeated(self.plan)
                    && enquiry.as_ref().is_none_or(|old| q.rank() < old.rank())
                {
                    *enquiry = Some(q);
                }
                return None;
            }
            Err(_) => return None,
        };
        if !self.invited
            && p.is_loan_listed
            && p.placement.is_some()
            && !ForeignLoanScan::move_is_credible(self, board, p, PursuitAction::FillNow)
        {
            return None;
        }
        let fee = self.quoted(p) * LoanMoney::OFFER_SHARE;
        let cost = self.football.expected_cost(fee, pay, minutes.away);
        if request.is_some()
            && !ForeignUnsolicitedLoanTarget::development_for(p)
            && level < self.facts().avg_ability.saturating_sub(10)
        {
            look.record(LoanCheck::BelowBrief);
            return None;
        }
        let preference = if let Some(r) = request {
            if !r.supports_development(
                p.age,
                level,
                p.observed_ceiling,
                p.recent_growth,
                minutes.away > 0.25,
            ) {
                return None;
            }
            if r.reason == TransferNeedReason::DevelopmentSigning {
                log::debug!(target: "recruitment_census",
                    "development_case day={} buyer={} player={} request={} route=foreign_loan \
                     age={} min={} max={} level={} ceiling={} growth={} minutes={}",
                    self.date, self.club.id, p.player_id, r.id, p.age, r.preferred_age_min,
                    r.preferred_age_max, level, p.observed_ceiling, p.recent_growth,
                    minutes.away,
                );
            }
            r.age_preference(p.age)
        } else {
            1.0
        };
        let Some((inputs, _)) =
            self.priced(p, board.mid_season_window, (minutes, level, pay), request)
        else {
            return self
                .legacy_allows(p)
                .map(|score| (score * preference, level, cost));
        };
        if TransferTrace::is(p.player_id) {
            TransferTrace::line(
                p.player_id,
                "loan",
                format!(
                    "borrower={} reach={:.3} {}",
                    self.club.name,
                    self.market_reach(board, p),
                    LoanAgreement::explain_inputs(&inputs),
                ),
            );
        }
        LoanAgreement::price(&inputs, look).map(|score| (score * preference, level, cost))
    }

    fn minutes(
        &self,
        p: &PlayerSummary,
        request: Option<&TransferRequest>,
    ) -> Result<(PlacementMinutes, u8, Contribution), Reply> {
        let look = self.look(p, request);
        let pay = self
            .football
            .funding(
                look,
                p.nationality_country_id,
                FormattingUtils::round_fee(self.quoted(p) * LoanMoney::OFFER_SHARE),
                p.salary,
                p.parent_subsidy,
                p.loan_support,
            )
            .ok_or(Reply::Skipped("budget"))?;
        let candidate = self
            .football
            .review(
                ArrivalCandidate::from_market(p),
                request,
                p.public_roles.as_ref(),
            )
            .map_err(|why| {
                if matches!(why, LoanCheck::Unassessed)
                    && (look.route == LoanRoute::Invitation
                        || (p.is_loan_listed && p.placement.is_some()))
                {
                    self.investigate(p, pay, look)
                } else {
                    look.record(why);
                    Reply::Skipped("role")
                }
            })?;
        let minutes = self
            .football
            .opportunity(
                candidate,
                ForeignUnsolicitedLoanTarget::development_for(p)
                    || request.is_some_and(|r| r.reason == TransferNeedReason::DevelopmentSigning),
                p.planned_share.unwrap_or(p.starter_share),
                p.placement,
                look,
            )
            .ok_or(Reply::Skipped("role"))?;
        pay.check(minutes.away, minutes.home, look)
            .ok_or(Reply::Skipped("budget"))?;
        Ok((minutes, candidate.level, pay))
    }

    /// The same pair, as the SELLER will be asked about it.
    ///
    /// The parent of a cross-border loan sits in another country's borrow
    /// by the time the room opens, so the verdict it would give is stamped
    /// here — where both clubs are readable — exactly as the player's own
    /// stance and the sporting drop already are. The willingness on it is
    /// the destination-aware one: what the parent thinks of THIS move,
    /// which is the whole of what the room needs from it.
    fn stamped_verdict(
        &self,
        board: &ForeignLoanBoard<'_>,
        p: &PlayerSummary,
        request: Option<&TransferRequest>,
    ) -> Option<LoanGuardVerdict> {
        let (inputs, verdict) = self.priced(
            p,
            board.mid_season_window,
            self.minutes(p, request).ok()?,
            request,
        )?;
        let (parent, _, _, money) = LoanAgreement::terms(&inputs);
        Some(verdict?.about(parent.score, money.affordability))
    }

    /// The `OF_LOAN_AGREEMENT_OFF` arm: the conjunctive gate stack the
    /// four terms replaced.
    fn legacy_allows(&self, p: &PlayerSummary) -> Option<f32> {
        LegacyLoanGuard::foreign_allows(&LegacyForeignGate {
            summary: p,
            borrower_rep: self.team_rep,
            borrower_league_rep: self.borrower_league_rep,
            depth: &self.facts().position_depth,
            borrower: self.facts().profile.map(|profile| {
                profile
                    .with_best_in_group(self.facts().position_depth.best_in_group(p.position_group))
            }),
        })
        .then_some(1.0)
    }

    /// The pair's inputs and the guard's reading of it, built once so the
    /// score and the verdict the room reads can never describe different
    /// deals. `None` on the legacy arm, which prices nothing.
    fn priced(
        &self,
        p: &PlayerSummary,
        mid_season_window: bool,
        (minutes, level, pay): (PlacementMinutes, u8, Contribution),
        request: Option<&TransferRequest>,
    ) -> Option<(AgreementInputs, Option<LoanGuardVerdict>)> {
        if LoanAgreement::disarmed() {
            return None;
        }
        let parent = p.parent_loan?;
        let group = p.position_group;
        let borrower = self.facts().profile.map(|profile| {
            profile.with_best_in_group(self.facts().position_depth.best_in_group(group))
        });
        let guard = LoanAssetGuard::from_summary(
            p.skill_ability,
            p.age,
            group,
            p.club_world_reputation,
            p.club_best_in_group,
            p.seller_ctx.league_reputation,
            p.estimated_value,
            p.salary,
            p.is_loan_listed,
            p.level_floor,
        );
        let verdict = borrower.as_ref().map(|b| {
            guard.assess_offer(
                b,
                parent.willingness.score,
                p.parent_subsidy,
                Some(pay.wage),
            )
        });
        let inputs = AgreementInputs {
            options: p.options,
            foreign: p.country_id != self.country_id,
            minutes,
            parent: parent.willingness,
            parent_rep: p.club_world_reputation.max(0) as u16,
            parent_league_rep: p.seller_ctx.league_reputation,
            parent_best_in_group: p.club_best_in_group,
            parent_subsidy: p.parent_subsidy,
            borrower_tier: self.team.reputation.level(),
            borrower_rep: self.team_rep,
            borrower_league_rep: self.borrower_league_rep,
            group,
            count: self.facts().position_depth.headcount(group),
            best_here: self.facts().position_depth.best_in_group(group),
            clearly_better_ahead: self
                .facts()
                .position_depth
                .clearly_better_ahead(group, level),
            need: pay.interest(self.need_for(p, level, request), minutes.away),
            mid_season_window,
            candidate: level,
            is_development: parent.development
                || request.is_some_and(|r| r.reason == TransferNeedReason::DevelopmentSigning),
            stage: p.pathway_stage,
            // A summary carries no loan-out row: the club's own band is
            // one of the things a borrowing country cannot see.
            club_band_target: None,
            plan: p.career_plan,
            below_floor: minutes.below(
                p.level_floor,
                p.placement,
                self.borrower_league_rep,
                p.options,
                p.seller_ctx.market_resignation,
            ),
            resignation: p.seller_ctx.market_resignation,
            // He is being asked to come back to the country his
            // passport is from — the one thing a cross-border loan can
            // offer that a domestic one cannot.
            going_home: p.nationality_country_id != 0
                && p.nationality_country_id == self.country_id,
            placement_trust: self.placement_trust(p),
            familiarity: self.familiarity(p),
            weight: verdict.map(|v| v.weight).unwrap_or(0.0),
            carry: verdict.map(|v| v.carry).unwrap_or(0.0),
            asking: self.quoted(p),
            max_loan_fee: self.max_loan_fee,
        };
        Some((inputs, verdict))
    }

    /// How badly this club wants a body in that shirt — the same
    /// reading the domestic scan and the seller broadcast take.
    fn need_for(&self, p: &PlayerSummary, level: u8, request: Option<&TransferRequest>) -> f32 {
        let group = p.position_group;
        // An invitation can answer a live brief before the club has attached a
        // shortlist. Only the exact shirt can claim that extra demand.
        let request = request.or_else(|| {
            self.facts().open_requests.iter().find(|r| {
                p.placement.is_some()
                    && r.position == p.position
                    && r.reason != TransferNeedReason::DevelopmentSigning
                    && level >= r.min_ability
                    && matches!(
                        r.status,
                        TransferRequestStatus::Pending
                            | TransferRequestStatus::ScoutingActive
                            | TransferRequestStatus::Shortlisted
                    )
            })
        });
        let ideal = group.ideal_squad_depth();
        let held = self.facts().position_depth.headcount(group);
        BorrowerNeed {
            requested: request.is_some(),
            level_shortfall: request
                .map(|r| r.min_ability as i16 - level as i16)
                .unwrap_or(0),
            age_excess: request
                .map(|r| p.age as i16 - r.preferred_age_max as i16)
                .unwrap_or(0),
            vacancy: ((ideal as f32 - held as f32) / ideal.max(1) as f32).clamp(0.0, 1.0),
        }
        .for_budget(request, p.estimated_value)
    }
}

/// What one club's turn needs from the rest of the market: who already has a
/// pursuit in flight, and how many negotiations each club is carrying.
pub(super) struct MarketLoad {
    pending_loans: FxHashMap<u32, Vec<(PlayerFieldPositionGroup, u8)>>,
    active_counts: FxHashMap<u32, u32>,
    active_pairs: FxHashSet<(u32, u32)>,
}

impl MarketLoad {
    fn has_room(&self, club: &Club) -> bool {
        self.active_counts.get(&club.id).copied().unwrap_or(0)
            < club.transfer_plan.max_concurrent_negotiations
    }

    fn read(country: &Country, date: NaiveDate) -> Self {
        Self {
            pending_loans: LoanPipeline::pending_incoming_loans_by_club(country, date),
            active_counts: country.transfer_market.active_negotiation_counts(),
            active_pairs: country.transfer_market.active_negotiation_pairs(),
        }
    }
}

/// One open request's slate: every foreign candidate for that shirt, scored.
struct RequestSlate<'p> {
    group: PlayerFieldPositionGroup,
    id: u32,
    reason: &'static str,
    candidates: Vec<(&'p PlayerSummary, f32)>,
    enquiry: Option<LoanEnquiry>,
}

/// One club's cross-border turn, scored before any club has claimed anybody.
struct ForeignTurn<'c, 'p> {
    borrower: ForeignBorrower<'c>,
    requests: Vec<RequestSlate<'p>>,
    prospects: Vec<(&'p PlayerSummary, f32)>,
    question: Option<LoanEnquiry>,
}

impl<'c, 'p> ForeignTurn<'c, 'p> {
    fn score(
        borrower: ForeignBorrower<'c>,
        board: &ForeignLoanBoard<'p>,
        date: NaiveDate,
        active_pairs: &FxHashSet<(u32, u32)>,
    ) -> Self {
        let requests = ForeignLoanScan::request_slates(&borrower, board, date, active_pairs);
        let mut question = None;
        let prospects =
            ForeignLoanScan::prospect_slate(&borrower, board, date, active_pairs, &mut question);
        ForeignTurn {
            borrower,
            requests,
            prospects,
            question,
        }
    }

    /// Take the turn against what earlier clubs have already claimed: the
    /// requests first, each a position group the club then stops scanning,
    /// and the proactive pickup with whatever scan budget is left.
    fn claim(
        &self,
        board: &ForeignLoanBoard<'_>,
        claimed: &mut FxHashSet<u32>,
        actions: &mut Vec<ForeignLoanAction>,
        questions: &mut Vec<LoanEnquiry>,
    ) {
        let borrower = &self.borrower;
        let mut scans = 0usize;
        // Track position groups already targeted to avoid multiple
        // negotiations for the same position (e.g. FormationGap + DepthCover
        // for GK).
        let mut scanned_position_groups: Vec<PlayerFieldPositionGroup> = Vec::new();

        for request in &self.requests {
            if scans >= borrower.facts().max_scans {
                break;
            }
            if scanned_position_groups.contains(&request.group) {
                continue;
            }
            if let Some(best) = Self::draw(request.candidates.iter(), claimed) {
                actions.push(
                    borrower.approach(
                        board,
                        best,
                        TransferReason::key(request.reason),
                        borrower
                            .facts()
                            .open_requests
                            .iter()
                            .find(|r| r.id == request.id),
                        false,
                    ),
                );
                claimed.insert(best.player_id);
                scanned_position_groups.push(request.group);
                scans += 1;
            } else if let Some(q) = request.enquiry
                && !claimed.contains(&q.player)
            {
                questions.push(q);
                scanned_position_groups.push(request.group);
                scans += 1;
            }
        }

        if scans < borrower.facts().max_scans {
            // Same-region prospects still circulate locally first — that
            // preference lives in the weight, so a genuinely better fit on
            // another continent is reachable instead of unreachable.
            let open = self
                .prospects
                .iter()
                .filter(|(p, _)| !scanned_position_groups.contains(&p.position_group));
            if let Some(best) = Self::draw(open, claimed) {
                actions.push(borrower.approach(
                    board,
                    best,
                    TransferReason::key("signing_reason_loan_foreign_prospect"),
                    None,
                    borrower.compatriot_sweep
                        && best.home_return_wanted
                        && best.nationality_country_id == borrower.country_id,
                ));
                claimed.insert(best.player_id);
            } else if let Some(q) = self.question
                && !claimed.contains(&q.player)
                && !scanned_position_groups.contains(&q.position.position_group())
            {
                questions.push(q);
            }
        }
    }

    /// Draw one candidate nobody earlier in the pass has claimed.
    fn draw<'s>(
        slate: impl Iterator<Item = &'s (&'p PlayerSummary, f32)>,
        claimed: &FxHashSet<u32>,
    ) -> Option<&'p PlayerSummary>
    where
        'p: 's,
    {
        let open: Vec<&(&'p PlayerSummary, f32)> = slate
            .filter(|(p, _)| !claimed.contains(&p.player_id))
            .collect();
        let weighted: Vec<(u32, f32)> = open
            .iter()
            .enumerate()
            .map(|(i, (_, score))| (i as u32, *score))
            .collect();
        InterestDraw::pick(&weighted).map(|i| open[i as usize].0)
    }
}

impl LoanPipeline {
    /// A named borrower can answer the parent's invitation even when it would rarely scour
    /// that market. It still compares the player with its own shirts, staff, finances and plans.
    pub(crate) fn contact_borrower(
        data: &mut SimulatorData,
        owner: u32,
        player: u32,
        country_id: u32,
        borrower: u32,
        quoted_fee: Option<u32>,
        day: NaiveDate,
    ) -> bool {
        let Some(mut invitation) = Invitation::new(data, owner, player, day) else {
            return false;
        };
        matches!(
            invitation.send(
                data,
                country_id,
                borrower,
                quoted_fee,
                0,
                &mut InvitationRound::default()
            ),
            Reply::Opened(_)
        )
    }
}

/// No registration happens while clubs exchange invitations. Opening talks
/// changes the market load immediately but leaves each squad unchanged.
#[derive(Default)]
pub(super) struct InvitationRound {
    loads: FxHashMap<u32, MarketLoad>,
    outlooks: FxHashMap<u32, LoanOutlook>,
    fixtures: FxHashMap<u32, ScoutFixtures>,
    new_arrivals: FxHashSet<u32>,
    changed_borrowers: FxHashSet<u32>,
    changed_visits: FxHashSet<(u32, u32)>,
}

impl InvitationRound {
    /// Earlier invitations can fill the last slot after the morning market
    /// reading. Opening talks invalidates this same load in `Invitation::send`.
    pub(super) fn has_room(
        &mut self,
        data: &SimulatorData,
        market: u32,
        borrower: u32,
        day: NaiveDate,
    ) -> bool {
        let Some(country) = data.country(market) else {
            return false;
        };
        let load = self
            .loads
            .entry(market)
            .or_insert_with(|| MarketLoad::read(country, day));
        country
            .club(borrower)
            .is_some_and(|club| load.has_room(club))
    }

    pub(super) fn prepare(
        &mut self,
        data: &SimulatorData,
        day: NaiveDate,
        destinations: impl Iterator<Item = (u32, u32)>,
    ) {
        let missing: FxHashSet<_> = destinations
            .filter(|(_, club)| !self.outlooks.contains_key(club))
            .collect();
        let prepared: Vec<_> = missing
            .into_par_iter()
            .filter_map(|(market, id)| {
                let country = data.country(market)?;
                let club = country.club(id)?;
                let team = club.teams.main()?;
                let end = LoanPipeline::season_end(country, id, day);
                let board = LoanFootballBoard::new(country, club, team, day, end);
                Some((id, board.prepare_outlook()))
            })
            .collect();
        self.outlooks.extend(prepared);
    }

    pub(super) fn prepare_contacts(&mut self, data: &SimulatorData, day: NaiveDate) {
        // Visits may already have reserved places. The next set of
        // projections starts with the market as it stands after those visits.
        self.changed_borrowers.clear();
        self.changed_visits.clear();
        let loads: Vec<_> = data
            .continents
            .par_iter()
            .flat_map(|area| area.countries.par_iter())
            .filter(|country| !self.loads.contains_key(&country.id))
            .map(|country| (country.id, MarketLoad::read(country, day)))
            .collect();
        self.loads.extend(loads);
    }

    pub(super) fn fixtures(
        &mut self,
        country: &Country,
        borrower: u32,
        day: NaiveDate,
    ) -> &ScoutFixtures {
        self.fixtures
            .entry(borrower)
            .or_insert_with(|| ScoutFixtures::for_club(country, borrower, day))
    }

    pub(super) fn outlook(&mut self, borrower: u32) -> &LoanOutlook {
        self.outlooks.entry(borrower).or_default()
    }

    /// An owner may also be a borrower. An earlier successful invitation
    /// reserves playing time and invalidates that club's morning projection.
    pub(super) fn needs_refresh(&self, owner: u32) -> bool {
        self.new_arrivals.contains(&owner)
    }
}

/// One outward assessment per player and review. A private discount only
/// changes the fee seen by its recipient.
pub(super) struct Invitation {
    summary: PlayerSummary,
    published: Option<f64>,
    reach: PlacementReachIndex,
    day: NaiveDate,
    projections: Vec<(u32, u32, Reply)>,
}

impl Invitation {
    /// Only unanswered visits with a report or a session already held
    /// normally need an offer. The ordered review handles any other case
    /// that becomes ready, e.g. after a first-team appearance.
    pub(super) fn for_visits(
        data: &SimulatorData,
        visits: &[(u32, LoanVisit)],
        day: NaiveDate,
    ) -> FxHashMap<(u32, u32), Box<Self>> {
        let players: FxHashSet<_> = visits
            .iter()
            .map(|(_, v)| v)
            .filter(|v| !v.answered && v.live(day) && (v.assessed() || v.scheduled < day))
            .map(|v| (v.owner, v.player))
            .collect();
        players
            .into_par_iter()
            .filter_map(|(owner, player)| {
                let offer = Self::new(data, owner, player, day)?;
                Some(((owner, player), Box::new(offer)))
            })
            .collect()
    }

    fn brief<'a>(club: &'a Club, p: &PlayerSummary) -> Option<&'a TransferRequest> {
        let job = p.placement?;
        club.transfer_plan
            .transfer_requests
            .iter()
            .filter(|r| {
                r.position == job.position
                    && r.duty == job.duty
                    && r.reason != TransferNeedReason::DevelopmentSigning
                    && matches!(
                        r.status,
                        TransferRequestStatus::Pending
                            | TransferRequestStatus::ScoutingActive
                            | TransferRequestStatus::Shortlisted
                    )
            })
            .min_by_key(|r| (r.min_ability, r.id))
    }

    pub(super) fn blocked(&self) -> bool {
        let p = &self.summary;
        (180..u16::MAX).contains(&p.tenure_days)
            && p.planned_share.is_some_and(|s| s < 0.25)
            && (p.appearances < 6 || p.starter_share < 0.2)
            && p.club_best_in_group > p.observable_level
    }

    pub(super) fn sought_by(&self, club: &Club) -> Option<u8> {
        let p = &self.summary;
        let brief = Self::brief(club, p)?;
        let team = club.teams.main()?;
        if p.seller_ctx.club_reputation_score <= team.reputation.overall_score()
            || !team.tactics().positions().contains(&brief.position)
            || club.is_rival(p.club_id)
        {
            return None;
        }
        let scout = ScoutView::for_brief(&club.transfer_plan, p.player_id, self.day, Some(brief));
        let grade = scout.assessed.map(|(level, _)| level).or_else(|| {
            if ArrivalCandidate::from_market(p).needs_observation() {
                return None;
            }
            p.public_roles
                .as_ref()?
                .iter()
                .find(|(g, _)| *g == brief.position.position_group())?
                .1[brief.duty.index()]
            .for_shirt()
            .map(|r| r.level.round() as u8)
        });
        Self::scouting_priority(grade, brief.min_ability)
    }

    pub(super) fn scouting_priority(grade: Option<u8>, minimum: u8) -> Option<u8> {
        match grade {
            Some(level) => (level >= minimum.saturating_sub(5)).then_some(level),
            None => Some(0),
        }
    }

    fn quote(&mut self, quoted_fee: Option<u32>) {
        self.summary.listed_loan_fee = self.published;
        if let Some(fee) = quoted_fee {
            let public_asking = ForeignBorrower::asking(&self.summary);
            self.summary.listed_loan_fee =
                Some(public_asking.min(f64::from(fee) / LoanMoney::OFFER_SHARE));
        }
    }

    /// Only the first football and budget checks are independent. Leave
    /// terms, competing bids and any scout appointment to the ordered turn.
    pub(super) fn project(
        &mut self,
        data: &SimulatorData,
        round: &InvitationRound,
        market: u32,
        borrower: u32,
        fee: u32,
    ) {
        let (Some(country), Some(load), Some(outlook)) = (
            data.country(market),
            round.loads.get(&market),
            round.outlooks.get(&borrower),
        ) else {
            return;
        };
        self.quote(Some(fee));
        let result = self
            .borrower(country, borrower, load, &data.market_map, outlook)
            .and_then(|(_, suitor, _)| suitor.project(&self.summary, Some(fee)));
        if let Err(reply @ (Reply::Skipped(_) | Reply::Deferred | Reply::Question(..))) = result {
            self.projections.push((borrower, fee, reply));
        }
    }

    pub(super) fn send(
        &mut self,
        data: &mut SimulatorData,
        country_id: u32,
        borrower: u32,
        quoted_fee: Option<u32>,
        funds: u32,
        round: &mut InvitationRound,
    ) -> Reply {
        let _stage = PerformanceProfiler::stage_scope("placement_screen", 3);
        self.quote(quoted_fee);
        let day = self.day;
        let player = self.summary.player_id;
        let owner = self.summary.club_id;
        let map = data.market_map.clone();
        let Some(country) = data.country_mut(country_id) else {
            return Reply::Skipped("market");
        };
        let look = LoanLook::new(day, LoanRoute::Invitation, player, owner, borrower);
        look.screen(
            self.summary
                .placement
                .map_or(self.summary.position, |r| r.position),
            || {
                country
                    .club_league(borrower)
                    .map_or((0, 0), |l| (l.id, l.settings.tier))
            },
        );
        let projected = self
            .projections
            .iter()
            .find(|&&(id, fee, _)| id == borrower && Some(fee) == quoted_fee)
            .filter(|_| {
                !round.changed_borrowers.contains(&borrower)
                    && !round.changed_visits.contains(&(borrower, player))
            });
        let reply = if let Some(&(_, _, reply)) = projected {
            reply
        } else {
            let load = round
                .loads
                .entry(country_id)
                .or_insert_with(|| MarketLoad::read(country, day));
            let outlook = round.outlooks.entry(borrower).or_default();
            self.answer(country, borrower, quoted_fee, funds, load, &map, outlook)
        };
        let reply = if let Reply::Question(priority, wage) = reply {
            self.book(
                data, country_id, borrower, priority, quoted_fee, wage, round,
            )
        } else {
            reply
        };
        // A scout's diary affects the evidence for the players moved.
        // A referral consumes an assignment and a bid reserves money and
        // minutes, so those change the outlook for every other player.
        if matches!(reply, Reply::Booked) {
            round.changed_visits.insert((borrower, player));
        }
        if matches!(reply, Reply::Opened(_) | Reply::Referred(_)) {
            round.changed_borrowers.insert(borrower);
        }
        if matches!(reply, Reply::Opened(_)) {
            round.loads.remove(&country_id);
            round.new_arrivals.insert(borrower);
            if let Some(outlook) = round.outlooks.get_mut(&borrower) {
                outlook.arrival_reserved();
            }
        }
        look.outreach(Outreach::Reply(match reply {
            Reply::Skipped(reason) => reason,
            Reply::Referred(_) | Reply::Question(..) => "scouting",
            Reply::Booked => "booked",
            Reply::Deferred => "no_evidence",
            Reply::Declined => "declined",
            Reply::Alternative => "alternative",
            Reply::Opened(_) => "opened",
        }));
        reply
    }

    fn book(
        &self,
        data: &mut SimulatorData,
        market: u32,
        borrower: u32,
        priority: u8,
        fee: Option<u32>,
        wage: u32,
        round: &mut InvitationRound,
    ) -> Reply {
        let summary = &self.summary;
        let Some(job) = summary.placement else {
            return Reply::Deferred;
        };
        let Some(country) = data.country(market) else {
            return Reply::Deferred;
        };
        let close = LoanPipeline::season_end(country, borrower, self.day);
        let fixtures = round.fixtures(country, borrower, self.day);
        let offer = fee
            .unwrap_or_else(|| (ForeignBorrower::asking(summary) * LoanMoney::OFFER_SHARE) as u32);
        let visit = data
            .club(summary.club_id)
            .and_then(|c| c.teams.find_team_with_player(summary.player_id))
            .and_then(|team| {
                let player = team.players.find(summary.player_id)?;
                let deadline = player
                    .release_deadline(self.day)
                    .map_or(close, |d| close.min(d));
                let until = job.preference.map_or(deadline, |v| v.expires.min(deadline));
                LoanVisit::proposed(player, team, job, self.day, offer, wage)?.by(until)
            });
        let top_flight = data
            .country(summary.country_id)
            .and_then(|c| c.club_league(summary.club_id))
            .is_some_and(|l| l.settings.tier == 1);
        let Some(visit) = visit else {
            return Reply::Deferred;
        };
        let Some(club) = data.club_mut(borrower) else {
            return Reply::Deferred;
        };
        let Some(main) = club.teams.main() else {
            return Reply::Deferred;
        };
        let visit = visit.with_parent_context(
            top_flight,
            summary.tenure_days,
            summary.seller_ctx.club_reputation_score,
            main.reputation.overall_score(),
        );
        match visit.book(fixtures, club, priority) {
            VisitBooking::Booked => Reply::Booked,
            VisitBooking::Deferred(visit) => {
                if Self::later_visit(data, fixtures, visit) {
                    Reply::Booked
                } else {
                    Reply::Deferred
                }
            }
            VisitBooking::Displaced(previous) => {
                let player = previous.player;
                let look = LoanLook::new(
                    self.day,
                    LoanRoute::Invitation,
                    previous.player,
                    previous.owner,
                    borrower,
                );
                let outcome = if Self::later_visit(data, fixtures, previous) {
                    "displaced_rebooked"
                } else {
                    "displaced"
                };
                round.changed_visits.insert((borrower, player));
                look.outreach(Outreach::LeadEnded(outcome));
                Reply::Booked
            }
        }
    }

    fn later_visit(data: &mut SimulatorData, fixtures: &ScoutFixtures, visit: LoanVisit) -> bool {
        let borrower = visit.borrower;
        let player = visit.player;
        let later = data
            .club(visit.owner)
            .and_then(|c| c.teams.find_team_with_player(player))
            .and_then(|team| {
                visit.later_drill(
                    fixtures,
                    data.club(borrower)?,
                    team.players.find(player)?,
                    team,
                )
            });
        later.is_some_and(|v| {
            data.club_mut(borrower)
                .is_some_and(|club| v.book_free(fixtures, club))
        })
    }

    fn borrower<'a>(
        &'a self,
        country: &'a Country,
        borrower: u32,
        load: &'a MarketLoad,
        map: &'a MarketMap,
        outlook: &'a LoanOutlook,
    ) -> Result<(usize, ForeignBorrower<'a>, ForeignLoanBoard<'a>), Reply> {
        let summary = &self.summary;
        let owner = summary.club_id;
        let player = summary.player_id;
        let day = self.day;
        if TransferRoutePolicy::is_blocked(&summary.country_code, &country.code, day) {
            return Err(Reply::Skipped("closed_route"));
        }
        let Some(idx) = country.clubs.iter().position(|c| c.id == borrower) else {
            return Err(Reply::Skipped("club"));
        };
        let club = &country.clubs[idx];
        if club.id == owner || club.is_rival(owner) {
            return Err(Reply::Skipped("excluded"));
        }
        if LoanRefusal::stands(club, player, owner, day, Some(country)) {
            return Err(Reply::Skipped("refusal"));
        }
        if country
            .transfer_market
            .has_active_negotiation_for(player, borrower)
        {
            return Err(Reply::Skipped("already_talking"));
        }
        let board = ForeignLoanBoard {
            loans: vec![summary],
            funded: Vec::new(),
            has_compatriots: false,
            by_group: Default::default(),
            visibility: Default::default(),
            mid_season_window: MarketCadence::is_mid_season_window_for(&country.code, day),
        };
        let Some(mut suitor) =
            ForeignLoanScan::borrower(country, idx, &board, day, load, map, &self.reach, true)
        else {
            return Err(Reply::Skipped("capacity"));
        };
        suitor.football.share_outlook(outlook);
        Ok((idx, suitor, board))
    }

    fn answer(
        &self,
        country: &mut Country,
        borrower: u32,
        quoted_fee: Option<u32>,
        funds: u32,
        load: &MarketLoad,
        map: &MarketMap,
        outlook: &LoanOutlook,
    ) -> Reply {
        let summary = &self.summary;
        let player = summary.player_id;
        let day = self.day;
        let country_id = country.id;
        let timing = PerformanceProfiler::stage_scope("placement_facts", 4);
        let (idx, suitor, board) = match self.borrower(country, borrower, load, map, outlook) {
            Ok(parts) => parts,
            Err(reply) => return reply,
        };
        drop(timing);
        let (fee, bonus) = match suitor.answer(country, &board, summary, quoted_fee, funds) {
            Ok(terms) => terms,
            Err(Reply::Referred(lead)) => {
                let leads = &mut country.clubs[idx].transfer_plan.loan_leads;
                if leads.iter().any(|l| l.player == player) {
                    return Reply::Skipped("existing_lead");
                }
                leads.push(lead);
                return Reply::Referred(lead);
            }
            Err(other) => return other,
        };
        if country_id == summary.country_id {
            ListingBroadcast::open_invitation(country, day, borrower, summary, fee, bonus);
        } else {
            let mut action = suitor.approach(
                &board,
                summary,
                TransferReason::key("signing_reason_loan_broadcast"),
                None,
                false,
            );
            action.bonus = bonus;
            if let Some(quoted) = quoted_fee {
                action.offer_amount = action.offer_amount.min(f64::from(quoted));
            }
            ForeignLoanScan::open(country, day, action);
        }
        if country
            .transfer_market
            .has_active_negotiation_for(player, borrower)
        {
            Reply::Opened(bonus.map_or(0, |b| b.limit))
        } else {
            Reply::Declined
        }
    }

    pub(super) fn new(
        data: &SimulatorData,
        owner: u32,
        player: u32,
        day: NaiveDate,
    ) -> Option<Self> {
        let (ci, co, cl, _) = data.find_club_main_team(owner)?;
        let home = &data.continents[ci].countries[co];
        let parent = &home.clubs[cl];
        let team = parent.teams.find_team_with_player(player)?;
        let man = team.players.find(player)?;
        if man.is_on_loan()
            || !man.statuses.has(PlayerStatusType::Loa)
            || man.contract.is_none()
            || LoanAssetGuard::committed(parent, man, day, &home.code)
        {
            return None;
        }
        let share = ArrivalProjection::home_share(home, owner, man, day);
        Some(Self::prepare(home, parent, team, man, day, share, None))
    }

    pub(super) fn prepare(
        home: &Country,
        parent: &Club,
        team: &Team,
        man: &Player,
        day: NaiveDate,
        home_share: f32,
        request: Option<PlacementRequest>,
    ) -> Self {
        let mut summary = PlayerSummaryBuilder::build(
            home,
            parent,
            &SummaryClubContext::of(home, parent, day, true),
            team,
            man,
            day,
        );
        summary.planned_share = Some(home_share);
        summary.placement = request.or(summary.placement);
        Self {
            published: summary.listed_loan_fee,
            projections: Vec::new(),
            summary,
            day,
            reach: PlacementReachIndex::from_clubs([(
                parent.id,
                PlacementReach::of(parent, home.id),
            )]),
        }
    }
}

/// The pass itself.
pub(super) struct ForeignLoanScan;

/// A cross-border loan approach one club decided to make.
struct ForeignLoanAction {
    bonus: Option<StartBonus>,
    club_id: u32,
    player: PlayerSummary,
    offer_amount: f64,
    reason: TransferReason,
    request_id: Option<u32>,
    /// Age-classified development loan — the borrower cleared the
    /// stricter minutes gate, so the offer promises a regular
    /// shirt ([`LoanPromise`]).
    is_development: bool,
    /// This approach came from the compatriot sweep rather than
    /// the ordinary foreign scan — one per club per window.
    from_compatriot_sweep: bool,
    /// What he is to his current club, and how far the move
    /// falls — both read from the staged plausibility model here,
    /// because at resolution time his club is abroad.
    player_importance: f32,
    sporting_drop: f32,
    /// What the parent would say about THIS destination, priced where
    /// both clubs are readable. The room reads it in place of the live
    /// guard, which a cross-border seller has never had.
    loan_verdict: Option<LoanGuardVerdict>,
}

impl ForeignLoanScan {
    pub(super) fn run(
        country: &mut Country,
        foreign_players: ForeignPool<'_>,
        date: NaiveDate,
        market_map: &MarketMap,
        placement_reach: &PlacementReachIndex,
    ) {
        if foreign_players.is_empty() {
            return;
        }
        let Some(board) = Self::board(country, foreign_players, date, market_map) else {
            return;
        };

        let load = MarketLoad::read(country, date);

        // Scoring a club's turn reads only the country, the board and the
        // club itself, so every turn is scored in parallel. What one club
        // claims narrows what the next may take, so the claims and the draws
        // stay serial, in visit order.
        let country_ref: &Country = country;
        let turns: Vec<Option<ForeignTurn<'_, '_>>> = (0..country_ref.clubs.len())
            .into_par_iter()
            .map(|club_idx| {
                Self::borrower(
                    country_ref,
                    club_idx,
                    &board,
                    date,
                    &load,
                    market_map,
                    placement_reach,
                    false,
                )
                .map(|borrower| ForeignTurn::score(borrower, &board, date, &load.active_pairs))
            })
            .collect();

        let mut actions: Vec<ForeignLoanAction> = Vec::new();
        let mut questions = Vec::new();
        let mut claimed: FxHashSet<u32> = FxHashSet::default();
        for club_idx in InterestDraw::visit_order(turns.len()) {
            if let Some(turn) = &turns[club_idx] {
                turn.claim(&board, &mut claimed, &mut actions, &mut questions);
            }
        }
        drop(turns);
        questions.sort_unstable_by_key(|q| (q.borrower, q.request, q.player));
        for q in questions {
            if let Some(c) = country.club_mut(q.borrower) {
                q.commit(&mut c.transfer_plan);
            }
        }

        Self::commit(country, date, actions);
    }

    // A public offer with salary retention can reach smaller clubs through
    // agents even when they employ no scout in the parent's region. The
    // listing is evidence of availability only. Ability still needs a report.
    fn regional_offer(country: &Country, p: &PlayerSummary) -> bool {
        p.is_loan_listed
            && p.placement.is_some()
            && p.continent_id != 0
            && p.continent_id == country.continent_id
            && p.loan_support.advertised_retention()
    }

    /// Who out there could be borrowed, and how visible each of them is from
    /// here. The corridor is memoised on the PAIR (passport, league he plays
    /// in): keyed on the league alone, a Brazilian at Porto and a Portuguese at
    /// Porto shared one entry and the first of the two scored decided the
    /// geography for both.
    fn board<'a>(
        country: &Country,
        foreign_players: ForeignPool<'a>,
        date: NaiveDate,
        market_map: &MarketMap,
    ) -> Option<ForeignLoanBoard<'a>> {
        let mid_season_window = MarketCadence::is_mid_season_window_for(&country.code, date);

        // The scanning country's own region, which blocks loans from
        // clearly more prestigious ones (Paraguay can't loan from
        // England).
        let country_id = country.id;
        let club_region = ScoutingRegion::from_country(country.continent_id, &country.code);
        let club_region_prestige = club_region.league_prestige();

        // How plausible each source market is for THIS country, memoised on
        // the PAIR `(passport, league he plays in)`. The borrowing side of
        // the market has the same geography as the buying side: a Turkish
        // club takes loans from the leagues Turkish clubs deal with, not
        // from wherever a loanable body happens to be listed.
        //
        // Keyed on the league alone (the first cut) a Brazilian at Porto and
        // a Portuguese at Porto shared one entry, and the first of the two
        // scored decided the geography for both.
        let mut visibility_cache: FxHashMap<(u32, u32), f32> = FxHashMap::default();
        let mut market_visibility = |p: &PlayerSummary| -> f32 {
            let key = (p.nationality_country_id, p.country_id);
            if let Some(cached) = visibility_cache.get(&key) {
                return *cached;
            }
            let affinity = if market_map.is_silent() {
                1.0
            } else {
                MarketAffinity::loan_affinity(
                    market_map,
                    MarketAffinityInputs {
                        buyer_country_id: country_id,
                        nationality_country_id: key.0,
                        current_country_id: key.1,
                        kind: MoveKind::Talent,
                        // Scanned per country, one answer for the league.
                        benefactor: 0.0,
                    },
                )
            };
            visibility_cache.insert(key, affinity);
            affinity
        };

        // Collect loan-listed foreign players
        // Only consider players from countries with equal or lower reputation,
        // and whose home region isn't far above the scanning club's region.
        let country_rep = country.reputation;
        let foreign_loans: Vec<&PlayerSummary> = foreign_players
            .iter()
            .filter(|p| p.loan.is_none())
            .filter(|p| {
                // Either the parent advertised the loan, or the player is a
                // credible cold target his club isn't building around — the
                // `Loa` badge is not required for a loan approach. Importance
                // is gated below by the staged (unsolicited) plausibility.
                let approachable = p.is_loan_listed
                    || p.home_return_wanted
                    || ForeignUnsolicitedLoanTarget::looks_loanable(
                        p.age,
                        p.skill_ability,
                        p.club_best_in_group,
                    );
                if !approachable {
                    return false;
                }
                // A player is never a stranger in his own country. The
                // level gates below read truth and stay exactly as they
                // were — what changes is that his own federation is not
                // "a smaller country" to him, and his own continent is a
                // smaller step than a stranger's (L7.3).
                let is_home_country =
                    p.nationality_country_id != 0 && p.nationality_country_id == country_id;
                let is_home_region = !is_home_country && p.nationality_region == Some(club_region);
                if Self::regional_offer(country, p) {
                    market_visibility(p);
                    return true;
                }
                // Country-reputation step-down. A player from a more
                // prestigious footballing nation isn't a realistic loan-in
                // for a smaller country — EXCEPT development-profile
                // youngsters, who routinely drop a national tier for
                // guaranteed senior minutes (Russia → Belarus, an Argentine
                // prospect → a smaller league). The region-prestige gate
                // below and the club-rep reality band downstream still bound
                // how far the move can fall.
                if !HomeLoanGates::country_rep_ok(
                    LoanPipeline::foreign_loan_country_rep_ok(
                        p.country_reputation,
                        country_rep,
                        ForeignUnsolicitedLoanTarget::development_for(p),
                    ),
                    is_home_country,
                ) {
                    return false;
                }
                // Cross-region prestige step-down. A settled player won't loan
                // down into a clearly smaller ecosystem for a bit-part role, but
                // a development youngster drops abroad for guaranteed minutes
                // (an Italian U18 → Romania). See `foreign_loan_region_ok`.
                // `p.region` is precomputed at pool-build time.
                if !HomeLoanGates::region_ok(
                    LoanPipeline::foreign_loan_region_ok(
                        p.region.league_prestige(),
                        club_region_prestige,
                        ForeignUnsolicitedLoanTarget::development_for(p),
                    ),
                    p.region.league_prestige(),
                    club_region_prestige,
                    is_home_country,
                    is_home_region,
                ) {
                    return false;
                }
                // Corridor visibility, read as a LOAN — the route between the
                // two clubs' leagues as well as the player's own corridor.
                // A borrowing club looks in the markets its league works,
                // the same as a buying one, but a loan is business between
                // the two CLUBS and the passport alone cannot see that. Home
                // is exempt by construction (affinity 1.0), which is what
                // keeps the loan-home pathway untouched.
                market_visibility(p) >= FOREIGN_LOAN_VISIBILITY_FLOOR
                    || p.experience.tournament_where(|_, _| true).is_some()
            })
            .collect();

        if foreign_loans.is_empty() {
            return None;
        }

        Some(Self::partition(
            country,
            foreign_loans,
            mid_season_window,
            visibility_cache,
        ))
    }

    fn partition<'a>(
        country: &Country,
        foreign_loans: Vec<&'a PlayerSummary>,
        mid_season_window: bool,
        visibility_cache: FxHashMap<(u32, u32), f32>,
    ) -> ForeignLoanBoard<'a> {
        let country_id = country.id;
        let has_compatriots = foreign_loans
            .iter()
            .any(|p| p.home_return_wanted && p.nationality_country_id == country_id);

        // Position-group partition for the request loop below, so a
        // request does not walk the whole filtered pool rejecting the
        // other three groups candidate by candidate. The proactive
        // development pickup after the request loop crosses groups and
        // keeps using the flat `foreign_loans`. Selection is a weighted
        // draw over the whole qualified slate either way, so the
        // partition is a cost saving and nothing more — it preserves no
        // ordering a tie-break could land on.
        let mut foreign_loans_by_group: [Vec<&PlayerSummary>; PlayerFieldPositionGroup::COUNT] =
            Default::default();
        for p in &foreign_loans {
            foreign_loans_by_group[p.position_group.index()].push(*p);
        }

        ForeignLoanBoard {
            funded: foreign_loans
                .iter()
                .copied()
                .filter(|p| Self::regional_offer(country, p))
                .collect(),
            loans: foreign_loans,
            has_compatriots,
            by_group: foreign_loans_by_group,
            mid_season_window,
            visibility: visibility_cache,
        }
    }

    /// `None` when this club is not in the cross-border market at all.
    fn borrower<'a>(
        country: &'a Country,
        club_idx: usize,
        board: &ForeignLoanBoard<'_>,
        date: NaiveDate,
        load: &'a MarketLoad,
        market_map: &'a MarketMap,
        placement_reach: &'a PlacementReachIndex,
        invited: bool,
    ) -> Option<ForeignBorrower<'a>> {
        let club = &country.clubs[club_idx];
        let plan = &club.transfer_plan;
        if !plan.initialized && !invited {
            return None;
        }

        let team = club.teams.main()?;
        let rep_level = team.reputation.level();
        // Who runs the ORDINARY foreign loan scan — the request path plus the
        // proactive pickup, over the whole foreign pool — and who runs the
        // COMPATRIOT SWEEP instead.
        let (ordinary_foreign_scan, compatriot_sweep) = if invited {
            (true, false)
        } else {
            Self::scan_modes(club, plan, board, rep_level)?
        };
        let borrower_league_rep = LoanPipeline::club_league_reputation(country, club);

        // Check concurrent negotiation limits.
        if !load.has_room(club) {
            return None;
        }

        let balance = club.finance.balance.balance;
        let max_loan_fee = if balance < 0 {
            30_000.0
        } else {
            (balance as f64 * 0.15).min(500_000.0)
        };

        Some(ForeignBorrower {
            football: LoanFootballBoard::new(
                country,
                club,
                team,
                date,
                LoanPipeline::season_end(country, club.id, date),
            ),
            country_id: country.id,
            club_region: ScoutingRegion::from_country(country.continent_id, &country.code),
            country_language_mask: Language::country_language_mask(&country.code),
            club,
            plan,
            team,
            team_rep: team.reputation.world,
            invited,
            ordinary_foreign_scan,
            compatriot_sweep,
            borrower_league_rep,
            country,
            load,
            max_loan_fee,
            facts: OnceCell::new(),
            knowledge: RefCell::new(FxHashMap::default()),
            market_map,
            placement_reach,
            date,
        })
    }

    /// The per-club numbers and lookups the borrower turn reads, resolved once.
    fn borrower_facts<'a>(
        country: &'a Country,
        club: &'a Club,
        team: &Team,
        date: NaiveDate,
        load: &MarketLoad,
        borrower_league_rep: u16,
        rep_level: ReputationLevel,
        max_loan_fee: f64,
    ) -> BorrowerFacts<'a> {
        // Borrower-side depth snapshot — the same gate the domestic scan uses
        // to avoid loaning into an already-full position. Building it once here
        // keeps the filter inside `foreign_loans.iter()` cheap.
        let position_depth = BorrowerPositionDepth::on(team, date).with_pending_loans(
            load.pending_loans
                .get(&club.id)
                .map_or(&[], |v| v.as_slice()),
        );
        // What this club's year and payroll can carry — the same two money
        // terms the domestic scan prices, which cross a border unchanged: a
        // Segunda club's revenue is a Segunda club's revenue whoever the
        // parent is.
        let profile = LoanBorrowerProfile::of(club, date, borrower_league_rep);
        // Staged-plausibility buyer context, built once per club so the
        // foreign-loan filter can run the same cross-border veto the scouting /
        // permanent paths use. The candidate `PlayerSummary` carries the
        // seller-side context, so no selling-country ref is needed here.
        let buyer_ctx = Suitor::of(country, club, date);
        let avg_ability = AbilityEstimator::squad_level(&team.players, date);

        // Same preference model the domestic scan uses. The cross-border
        // branches ranked on `(same_region, skill_ability)`, which made the
        // continent's single strongest listed prospect the one target every
        // eligible club in the region opened with.
        let taste = BorrowerTaste::of(
            club,
            club.teams
                .teams
                .iter()
                .map(|t| {
                    t.staffs
                        .resolve_for_transfers()
                        .best_scout_judging_ability()
                })
                .max()
                .unwrap_or(5),
            avg_ability,
            max_loan_fee,
        );

        BorrowerFacts {
            avg_ability,
            scout_regions: Self::scout_regions(club),
            scout_countries: Self::scout_country_levels(club),
            max_scans: match rep_level {
                ReputationLevel::Elite => 3,
                _ => 2,
            },
            position_depth,
            profile,
            buyer_ctx,
            taste,
            open_requests: Self::open_transfer_requests(&club.transfer_plan),
        }
    }

    /// The club's live requests — fulfilled and abandoned ones are done.
    fn open_transfer_requests(plan: &ClubTransferPlan) -> Vec<TransferRequest> {
        plan.transfer_requests
            .iter()
            .filter(|r| {
                r.status != TransferRequestStatus::Fulfilled
                    && r.status != TransferRequestStatus::Abandoned
            })
            .cloned()
            .collect()
    }

    /// Which of the two cross-border branches this club runs, if any.
    ///
    /// Elite clubs buy — they don't scan loan markets. Continental only in
    /// January with negative balance. Local/Amateur don't have the scouting
    /// reach for foreign markets. A compatriot the world has been told
    /// would come home is a different proposition from a foreign loan
    /// market: Flamengo and Palmeiras do not trawl Europe for loanees —
    /// and they do sign the boy their own league produced when his club
    /// posts him. So the sweep opens exactly that door: the proactive
    /// branch alone, over the posted-compatriot slice alone, once per club
    /// per window.
    ///
    /// Narrow on purpose. Flip `should_scan_foreign` country-wide instead
    /// and both branches walk the FULL foreign pool with no compatriot
    /// restriction — one posted English 21-year-old at Ajax has every Elite
    /// English club running the ordinary foreign scan every pass for as
    /// long as he stays posted.
    fn scan_modes(
        club: &Club,
        plan: &ClubTransferPlan,
        board: &ForeignLoanBoard<'_>,
        rep_level: ReputationLevel,
    ) -> Option<(bool, bool)> {
        let ordinary_foreign_scan = match rep_level {
            ReputationLevel::Elite => false,
            ReputationLevel::Continental => {
                board.mid_season_window && club.finance.balance.balance < 0
            }
            ReputationLevel::National | ReputationLevel::Regional => true,
            _ => false, // Local/Amateur
        };
        let compatriot_sweep = !ordinary_foreign_scan
            && !MarketSwitches::compatriot_sweep_off()
            && matches!(
                rep_level,
                ReputationLevel::Elite | ReputationLevel::Continental
            )
            && plan.compatriot_sweeps_this_window == 0
            && board.has_compatriots;
        if !ordinary_foreign_scan && !compatriot_sweep && board.funded.is_empty() {
            return None;
        }
        Some((ordinary_foreign_scan, compatriot_sweep))
    }

    /// The regions this club's scouts know.
    fn scout_regions(club: &Club) -> Vec<ScoutingRegion> {
        club.teams
            .teams
            .iter()
            .flat_map(|t| t.staffs.iter())
            .flat_map(|s| s.staff_attributes.knowledge.known_regions.iter().copied())
            .collect()
    }

    /// The country axis of the scouts' knowledge, merged to the best level
    /// per country.
    fn scout_country_levels(club: &Club) -> Vec<(u32, u8)> {
        let mut scout_countries: Vec<(u32, u8)> = Vec::new();
        for staff in club.teams.teams.iter().flat_map(|t| t.staffs.staffs.iter()) {
            for known in &staff.staff_attributes.knowledge.known_countries {
                match scout_countries
                    .iter_mut()
                    .find(|(id, _)| *id == known.country_id)
                {
                    Some(entry) => entry.1 = entry.1.max(known.level),
                    None => scout_countries.push((known.country_id, known.level)),
                }
            }
        }
        scout_countries
    }

    /// What this club actually wants, as opposed to what is simply available.
    fn foreign_interest(
        borrower: &ForeignBorrower<'_>,
        board: &ForeignLoanBoard<'_>,
        p: &PlayerSummary,
        level: u8,
        fee: f64,
    ) -> Option<f32> {
        let taste = &borrower.facts().taste;
        let country_id = borrower.country_id;
        let club_region = borrower.club_region;
        let borrower_position_depth = &borrower.facts().position_depth;
        let open_requests = &borrower.facts().open_requests;
        taste
            .interest_in(&LoanCandidateProfile {
                recognition: p.experience.recognition(),
                player_id: p.player_id,
                true_ability: level,
                age: p.age,
                is_development: ForeignUnsolicitedLoanTarget::development_for(p),
                fee,
                group_thinness: GroupPressure::thinness(
                    borrower_position_depth.headcount(p.position_group),
                    p.position_group,
                ),
                answers_open_request: open_requests
                    .iter()
                    .any(|r| r.position.position_group() == p.position_group),
            })
            .map(|score| {
                // Local supply is real: a club looks in its own
                // backyard first. Kept exactly as it was — the
                // home pull competes with it rather than
                // replacing it, and the census decides.
                let local = if p.region == club_region { 1.45 } else { 1.0 };
                // …and a man's own country pulls him back, in
                // proportion to how much he wants it. Note this reads
                // his NATIONALITY region against the borrower's, where
                // `local` above reads his CLUB's: collapse the two into
                // one field and the same-region term works AGAINST a
                // return home.
                // …and the geography the board already scored. The floor only
                // removes what no club would look at; between the candidates
                // that clear it, a club borrows out of the leagues it deals
                // with far more often than out of the ones it can merely see.
                // The draw cubes this ([`InterestDraw::SHARPNESS`]), so the
                // 0.39 a Brazilian at Zenit reads against the same man at
                // Flamengo is a 17× difference in odds.
                score
                    * local
                    * board.visibility(p).max(borrower.market_reach(board, p))
                    * HomeLoanPull::factor(
                        p.nationality_country_id,
                        p.nationality_region,
                        country_id,
                        club_region,
                        p.return_home_desire,
                    )
            })
    }

    /// The club's own open requests, answered from abroad: one scored slate
    /// per request, in the order the club files them. Nobody has been
    /// claimed yet — [`ForeignTurn::claim`] takes those out.
    fn request_slates<'p>(
        borrower: &ForeignBorrower<'_>,
        board: &ForeignLoanBoard<'p>,
        date: NaiveDate,
        active_pairs: &FxHashSet<(u32, u32)>,
    ) -> Vec<RequestSlate<'p>> {
        if !borrower.ordinary_foreign_scan {
            return Vec::new();
        }
        let club = borrower.club;
        let plan = borrower.plan;
        let max_loan_fee = borrower.max_loan_fee;

        plan.transfer_requests
            .iter()
            .filter(|r| {
                r.status != TransferRequestStatus::Fulfilled
                    && r.status != TransferRequestStatus::Abandoned
                    && !r.is_emergency_free_agent_depth()
            })
            .map(|request| {
                let pos_group = request.position.position_group();

                // Filter foreign loan players: must match position, ability,
                // be in a scout's known region, and be a realistic move
                // (players don't go from Serie A to the Nigerian league)
                let mut enquiry = None;
                let candidates = board.by_group[pos_group.index()]
                    .iter()
                    .copied()
                    .filter(|p| {
                        p.role_levels.can_play(request.position)
                            && !club.is_rival(p.club_id)
                            && !LoanRefusal::stands(club, p.player_id, p.club_id, date, None)
                            && borrower.quoted(p) * LoanMoney::OFFER_SHARE <= max_loan_fee
                            && !active_pairs.contains(&(p.player_id, club.id))
                            && Self::move_is_credible(borrower, board, p, Self::threshold(p))
                    })
                    .filter_map(|p| Self::scored(borrower, board, p, Some(request), &mut enquiry))
                    .collect();

                RequestSlate {
                    enquiry,
                    group: pos_group,
                    id: request.id,
                    // Same shape as the domestic request scan — the
                    // request's "why" goes on the loan's history row.
                    reason: request.reason.as_signing_reason_key(),
                    candidates,
                }
            })
            .collect()
    }

    /// A club can look for useful depth even without a recruitment request.
    /// The normal scan budget and the coach's playing-time projection still apply.
    fn prospect_slate<'p>(
        borrower: &ForeignBorrower<'_>,
        board: &ForeignLoanBoard<'p>,
        date: NaiveDate,
        active_pairs: &FxHashSet<(u32, u32)>,
        question: &mut Option<LoanEnquiry>,
    ) -> Vec<(&'p PlayerSummary, f32)> {
        let club = borrower.club;
        let max_loan_fee = borrower.max_loan_fee;
        let country_id = borrower.country_id;
        let scan_pool = if borrower.ordinary_foreign_scan || borrower.compatriot_sweep {
            &board.loans
        } else {
            &board.funded
        };

        scan_pool
            .iter()
            .copied()
            .filter(|p| {
                borrower.ordinary_foreign_scan
                    || (borrower.compatriot_sweep
                        && p.home_return_wanted
                        && p.nationality_country_id == country_id)
                    || borrower.advertised_here(p)
            })
            .filter(|p| {
                LoanPipeline::advertised_to(
                    p.is_loan_listed,
                    p.home_return_wanted,
                    p.nationality_country_id,
                    country_id,
                ) && !club.is_rival(p.club_id)
                    && !LoanRefusal::stands(club, p.player_id, p.club_id, date, None)
                    && borrower.quoted(p) * LoanMoney::OFFER_SHARE <= max_loan_fee
                    && !active_pairs.contains(&(p.player_id, club.id))
                    && Self::move_is_credible(borrower, board, p, Self::threshold(p))
            })
            .filter_map(|p| Self::scored(borrower, board, p, None, question))
            .collect()
    }

    /// A named request and an independently forecast vacancy both need
    /// permission to scout. An approach is checked again after assessment.
    fn threshold(p: &PlayerSummary) -> PursuitAction {
        if p.is_loan_listed && p.placement.is_some() {
            PursuitAction::KeepFile
        } else {
            PursuitAction::FillNow
        }
    }

    /// Whether a foreign target is both visible to the borrower's scouting
    /// network and a credible move for a man of his standing. Shared by the
    /// request-driven and the proactive development scans so the two can
    /// never disagree about who is reachable.
    fn move_is_credible(
        borrower: &ForeignBorrower<'_>,
        board: &ForeignLoanBoard<'_>,
        p: &PlayerSummary,
        action: PursuitAction,
    ) -> bool {
        HomeLoanGates::reach_ok(
            borrower.advertised_here(p)
                || borrower.facts().scout_regions.contains(&p.region)
                || borrower
                    .facts()
                    .buyer_ctx
                    .tournaments
                    .observed(&p.experience)
                    .is_some(),
            p.nationality_country_id,
            p.nationality_region,
            borrower.country_id,
            borrower.club_region,
            p.home_return_wanted,
            ForeignUnsolicitedLoanTarget::development_for(p),
        ) && TransferMovePlausibility::read_at(
            &borrower.facts().buyer_ctx,
            p,
            MoveTerms::loan(true),
            borrower.market_reach(board, p),
        )
        .reaches(action.needs())
    }

    /// What the three sides would agree on — the parent's willingness, the
    /// borrower's appetite, his own consent and the money — times what this
    /// club actually wants. `None` drops him from the slate.
    fn scored<'p>(
        borrower: &ForeignBorrower<'_>,
        board: &ForeignLoanBoard<'_>,
        p: &'p PlayerSummary,
        request: Option<&TransferRequest>,
        enquiry: &mut Option<LoanEnquiry>,
    ) -> Option<(&'p PlayerSummary, f32)> {
        let (agreed, level, cost) = borrower.agreement_for(board, p, request, enquiry)?;
        Self::foreign_interest(borrower, board, p, level, cost).map(|score| (p, score * agreed))
    }

    /// The single writer: open a negotiation for every approach the clubs made.
    fn commit(country: &mut Country, date: NaiveDate, actions: Vec<ForeignLoanAction>) {
        if actions.is_empty() {
            return;
        }

        // Create listings and negotiations for foreign loan targets
        for action in actions {
            Self::open(country, date, action);
        }
    }

    /// One approach: back it with a listing, price the offer, and stamp the
    /// room with everything the borrower knows about a seller abroad.
    fn open(country: &mut Country, date: NaiveDate, action: ForeignLoanAction) {
        // Unsolicited foreign approaches target players their club never
        // loan-listed: tag the backing listing synthetic so the resolver
        // withholds the "seller-advertised" acceptance bonus. A genuinely
        // loan-listed foreign target keeps the seller-advertised origin.
        let is_unsolicited = !action.player.is_loan_listed;
        let buying_rep = ClubView::get_club_reputation(country, action.club_id);
        // Use a reasonable estimate for selling club rep
        let selling_rep = (action.player.skill_ability as f32 / 200.0).clamp(0.1, 0.9);

        // A boy going home comes with a buy option. It is how these
        // deals are actually written — Gerson, Kaio Jorge, Matheus
        // Pereira all converted — and it is where the ~30 % conversion
        // band in the census comes from. The option is withheld on an
        // ordinary cold approach (a club does not price a permanent it
        // has not asked about); a posted compatriot is not a cold
        // approach, it is a homecoming his parent advertised.
        let coming_home = action.player.home_return_wanted
            && action.player.nationality_country_id != 0
            && action.player.nationality_country_id == country.id;
        let mut offer = Self::offer(country, &action, date, coming_home);
        if let Some(terms) = &mut offer.personal_terms {
            terms.loan_start_bonus = action.bonus;
        }
        let route = if action.reason.key == "signing_reason_loan_broadcast" {
            LoanRoute::Invitation
        } else {
            LoanRoute::Foreign
        };
        let look = LoanLook::new(
            date,
            route,
            action.player.player_id,
            action.player.club_id,
            action.club_id,
        );
        if !look.offer(
            offer.personal_terms.is_some()
                && LoanRefusal::permits(country, look.parent, look.player, &offer, date),
            || {
                ClubView::can_fund_loan(
                    country,
                    action.club_id,
                    action.player.player_id,
                    action.offer_amount,
                    offer
                        .personal_terms
                        .as_ref()
                        .and_then(|terms| terms.borrower_wage)
                        .unwrap_or(0),
                    ArrivalTerm::offer(&offer, true, date),
                )
            },
        ) {
            return;
        }
        country
            .transfer_market
            .add_listing(Self::listing(&action, date, is_unsolicited));

        if let Some(neg_id) = country.transfer_market.start_for_parent(
            Some((action.player.club_id, true)),
            action.player.player_id,
            action.club_id,
            offer,
            date,
            selling_rep,
            buying_rep,
            action.player.age,
            action.player.negotiating_ambition,
        ) {
            look.negotiation(country.id, neg_id, LoanCheck::Opened);
            Self::stamp(country, neg_id, &action, is_unsolicited);
            LoanReview::offer(country, neg_id, date);
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == action.club_id) {
                club.transfer_plan.record_appearance_interest(
                    action.player.player_id,
                    date,
                    InterestStage::Enquiry,
                    action.player.experience.sample(),
                );
            }

            if let Some(buyer) = country.clubs.iter_mut().find(|c| c.id == action.club_id)
                && action.from_compatriot_sweep
            {
                // One homecoming per window. The sweep is a door
                // for the boy a league produced, not a licence to
                // shop abroad.
                buyer.transfer_plan.compatriot_sweeps_this_window = buyer
                    .transfer_plan
                    .compatriot_sweeps_this_window
                    .saturating_add(1);
            }

            debug!(
                "Foreign loan scan: Club {} started foreign loan negotiation for player {} from country {}",
                action.club_id, action.player.player_id, action.player.country_id
            );
        }
    }

    /// The listing a foreign approach negotiates against.
    fn listing(
        action: &ForeignLoanAction,
        date: NaiveDate,
        is_unsolicited: bool,
    ) -> TransferListing {
        TransferListing::new_with_origin(
            action.player.player_id,
            action.player.club_id,
            0, // Foreign team — no local team_id
            CurrencyValue {
                amount: action.offer_amount,
                currency: Currency::Usd,
            },
            date,
            TransferListingType::Loan,
            if is_unsolicited {
                TransferListingOrigin::SyntheticUnsolicited
            } else {
                TransferListingOrigin::LoanOutListed
            },
        )
    }

    /// The loan offer: explicit months-side duration so the market history
    /// records the actual loan length, an option when he is coming home,
    /// and the shirt promise the loan exists to buy.
    fn offer(
        country: &Country,
        action: &ForeignLoanAction,
        date: NaiveDate,
        coming_home: bool,
    ) -> TransferOffer {
        let mut clauses = Vec::new();
        if coming_home && action.player.estimated_value > 0.0 {
            clauses.push(TransferClause::LoanOptionToBuy(CurrencyValue {
                amount: FormattingUtils::round_fee(
                    action.player.estimated_value * LoanPipeline::LOAN_OPTION_VALUE_FRACTION,
                ),
                currency: Currency::Usd,
            }));
        }
        let end = LoanPipeline::season_end(country, action.club_id, date);
        TransferOffer {
            base_fee: CurrencyValue {
                amount: action.offer_amount,
                currency: Currency::Usd,
            },
            clauses,
            contract_length_years: None,
            loan_duration_months: Some(TransferOffer::remaining_loan_months(date, end)),
            personal_terms: LoanPromise::foreign(
                country,
                action.club_id,
                &action.player,
                action.is_development,
                end,
                date,
                action.request_id,
            ),
            offering_club_id: action.club_id,
            offered_date: date,
        }
    }

    /// Stamp the open room with the seller-side facts this country can read
    /// and a foreign seller cannot.
    fn stamp(country: &mut Country, neg_id: u32, action: &ForeignLoanAction, is_unsolicited: bool) {
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.is_loan = true;
            negotiation.is_unsolicited = is_unsolicited;
            negotiation.reason = action.reason.clone();
            negotiation.shortlist_request_id = action.request_id;
            negotiation.selling_country_id = Some(action.player.country_id);
            negotiation.selling_continent_id = Some(action.player.continent_id);
            negotiation.selling_country_code = action.player.country_code.clone();
            negotiation.player_name = action.player.player_name.clone();
            negotiation.selling_club_name = action.player.club_name.clone();
            // The borrower depth fold can't resolve a foreign
            // player in-country — the stamped profile keeps this
            // in-flight loan visible to the position cap.
            let level = negotiation
                .current_offer
                .personal_terms
                .as_ref()
                .and_then(|terms| terms.arrival_assessment.as_ref())
                .map_or(action.player.skill_ability, |candidate| candidate.level);
            negotiation.loan_target_profile = Some((action.player.position_group, level));
            // The player is in another country's borrow by the time
            // he is asked, so his side of the appraisal is captured
            // here from the market summary — which is exactly what
            // this borrower actually knows about him. Without it a
            // cross-border loan fell back to the bare prestige wall
            // that made going home the least likely destination on
            // the board (L7.6).
            let mut stance = PlayerStanceBuilder::for_buyer(
                &action.player,
                action.player_importance,
                action.player.region,
                action.club_id,
            );
            stance.previous_loan_adjustment = CompletedLoanSpell::previous_adjustment(
                &action.player.completed_loans,
                action.club_id,
                negotiation.current_offer.offered_date,
            );
            stance.borrower_role_trust = action
                .player
                .completed_loans
                .iter()
                .rev()
                .filter(|spell| spell.borrower_club_id == action.club_id)
                .find_map(|spell| spell.role_trust)
                .unwrap_or(0.0);
            negotiation.staged_stance = Some(stance);
            negotiation.staged_sporting_drop = Some(action.sporting_drop);
            // The parent's own answer about this destination, and
            // the passport the borrower's quota has to count while
            // the approach is in flight.
            negotiation.staged_loan_verdict = action.loan_verdict;
            negotiation.target_nationality = Some(action.player.nationality_country_id);
            negotiation.open_salary_at(action.player.salary);
        }
    }
}
