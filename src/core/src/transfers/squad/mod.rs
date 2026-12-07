//! What the club needs, and what it will part with.
//!
//! The squad review that turns a roster into transfer requests lives in
//! this file. [`plan`] writes the brief it recruits against, [`ledger`]
//! prices who it would sell, [`needs`] is the emergency floor a squad may
//! not fall below, and [`standing`] and [`minutes`] are how a player's
//! place in the building is read.

pub(crate) mod arrival;
pub mod bands;
pub(crate) mod development;
mod handover;
pub mod ledger;
mod loans;
pub mod minutes;
pub mod needs;
pub mod outlook;
pub mod plan;
pub mod promotion;
mod review;
pub mod standing;
pub(crate) mod youth;

use crate::club::CareerRunway;
use crate::transfers::market::window::MarketCadence;
use crate::transfers::squad::bands::TierBands;
use crate::transfers::squad::loans::LoanOutScan;
use crate::transfers::squad::outlook::DepartureOutlook;
use crate::transfers::value::PointValue;

use review::{SquadReview, SquadReviewOpening};

pub use bands::LevelBand;
pub use ledger::*;
pub use needs::*;
pub use plan::*;
pub use standing::CareerRecordSnapshot;

use chrono::NaiveDate;
use log::debug;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Reverse;

use crate::club::board::ChairmanAmbition;
use crate::club::board::mandate::MandateIncumbent;
use crate::club::player::contract::{AffordabilityInput, ContractStalemate, StalemateLevel};
use crate::club::staff::goalkeeping::KeeperAdvice;
use crate::club::staff::perception::AbilityEstimator;
use crate::club::team::squad::SquadAssetClass;
use crate::club::team::squad::SquadAssetContext;
use crate::transfers::TransferWindowManager;
use crate::transfers::pipeline::processor::SquadPlayerInfo;
use crate::transfers::pipeline::trace::TransferTrace;
use crate::transfers::value::PlayerValuationCalculator;

use crate::club::player::adaptation::AdaptationSquadContext;
use crate::transfers::loan::guard::LoanAssetGuard;
use crate::transfers::loan::home::{SquadHomeContext, UnsettledAbroadScan};
use crate::transfers::pipeline::{
    ClubTransferPlan, LoanDestinationPreference, LoanOutCandidate, LoanOutReason, LoanOutStatus,
    TransferNeedReason, TransferRequest, TransferRequestStatus, VacancyOutcome,
};
use crate::{
    Club, ClubPhilosophy, Country, LoanSpellVerdict, MatchTacticType, Player,
    PlayerFieldPositionGroup, PlayerPlanRole, PlayerPositionType, PlayerStatusType,
    ReputationLevel, TACTICS_POSITIONS,
};

struct SquadEvaluation {
    club_id: u32,
    requests: Vec<TransferRequest>,
    loan_outs: Vec<LoanOutCandidate>,
    /// Player ids the deterministic position-glut detector wants
    /// hard-listed for transfer this tick. Applied in pass 2 with
    /// mutable Club access. Bypasses the AI listing path because the
    /// signal here is unambiguous: the squad has too many at this
    /// position and the player is too old to loan.
    force_transfer_list: Vec<u32>,
    total_budget: f64,
    max_concurrent: u32,
    /// What the club is shopping for and on what terms — see
    /// [`crate::transfers::squad::plan::SquadPlanner`]. The requests
    /// above are emitted from it; the brief itself is stored on the plan so
    /// the year-round watchlist and the shortlist builder can recruit
    /// against it.
    brief: Option<RecruitmentBrief>,
    /// Who the club would sell, and for how much — see
    /// [`crate::transfers::squad::ledger::AssetLedger`]. Marketed,
    /// never listed.
    sell_list: Vec<SellListEntry>,
    /// What the review made of each vacancy, by the departed player's id.
    vacancies: Vec<(u32, VacancyOutcome)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NeedKind {
    FormationGap,
    QualityUpgrade,
    DepthCover,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct GroupNeed {
    pub group: PlayerFieldPositionGroup,
    pub representative_pos: PlayerPositionType,
    pub kind: NeedKind,
}

/// How a squad's shape turns into recruitment needs.
///
/// Pure functions of the formation and the roster — no side effects,
/// no world access — so evaluation and tests share one source of truth.
pub(super) struct GroupNeedScan;

impl GroupNeedScan {
    /// Bench depth a group needs in addition to the formation slots —
    /// pure function of the formation, used to detect "too thin to cover
    /// rotations and injuries." Centralised so evaluation and tests share
    /// one source of truth.
    pub(super) fn depth_requirement(
        formation_positions: &[PlayerPositionType; 11],
        group: PlayerFieldPositionGroup,
    ) -> usize {
        let formation_count = formation_positions
            .iter()
            .filter(|p| p.position_group() == group)
            .count();
        match group {
            PlayerFieldPositionGroup::Goalkeeper => 2,
            PlayerFieldPositionGroup::Defender => formation_count + 2,
            PlayerFieldPositionGroup::Midfielder => formation_count + 1,
            PlayerFieldPositionGroup::Forward => formation_count + 1,
        }
    }

    /// Detect the recruitment need for each position group, deduped at the
    /// group level. Pure function — no side effects, no AI / network.
    /// Priority order per group: FormationGap > QualityUpgrade > DepthCover.
    /// Each group emits at most one entry, eliminating the slot-level
    /// triple-count that distorted budget allocation in the old layout.
    pub(super) fn needs(
        squad: &[SquadPlayerInfo],
        position_coverage: &[(PlayerPositionType, Option<MandateIncumbent>, u8)],
        formation_positions: &[PlayerPositionType; 11],
        rep_score: f32,
        quality_tolerance: i16,
    ) -> Vec<GroupNeed> {
        let mut needs: Vec<GroupNeed> = Vec::new();
        let mut visited: Vec<PlayerFieldPositionGroup> = Vec::new();

        for (pos, _, _) in position_coverage {
            let group = pos.position_group();
            if visited.contains(&group) {
                continue;
            }
            visited.push(group);

            let representative_pos = formation_positions
                .iter()
                .copied()
                .find(|p| p.position_group() == group)
                .unwrap_or(*pos);

            // (1) Formation gap — any slot in the group has no covering player.
            // Use the SPECIFIC uncovered slot as the representative position, not
            // the group's first formation slot: a side with four centre-backs but
            // no left-back has an empty LB slot, and the request should name the
            // left-back, not a centre-back. Downstream matching is group-based, so
            // this only sharpens the request (and any position-specific logic) —
            // it never narrows who can fill it.
            let gap_pos = position_coverage
                .iter()
                .find(|(p, incumbent, _)| p.position_group() == group && incumbent.is_none())
                .map(|(p, _, _)| *p);
            if let Some(gap_pos) = gap_pos {
                needs.push(GroupNeed {
                    group,
                    representative_pos: gap_pos,
                    kind: NeedKind::FormationGap,
                });
                continue;
            }

            // (2) Quality upgrade — the WEAKEST SLOT in this group below tier
            // baseline. Ambition-adjusted tolerance: a club's appetite for an
            // upgrade scales with its standing. The base `quality_tolerance`
            // keeps small clubs patient, but a high-reputation side shops for an
            // upgrade when its best is merely AT the tier standard rather than
            // clearly below it — a title contender strengthens an adequate XI
            // instead of settling for the divisional baseline. Without this,
            // clubs only ever shopped to patch a hole, never to get better, so an
            // established starter at another club was almost never a target. The
            // budget split per need and the seller-side premium still bound how
            // many of these actually complete.
            //
            // The measure is per SLOT, not `max(CA)` over everyone wearing the
            // group's label. A max over the group is answered by the best man in
            // it, so a front line of three excellent wide forwards and no centre
            // forward read as fully stocked — the one shirt nobody could fill was
            // invisible behind the three that were. `position_coverage` has
            // already assigned each slot the best man still available, discounted
            // by how far from his own role he is standing, so the weakest covered
            // slot is the honest answer to "where is this side short?".
            let baseline = TierBands::tier_starter_ca_score(rep_score, group);
            let upgrade_tolerance = quality_tolerance - (rep_score * 5.0).round() as i16;
            // A long-term-injured player never held a slot in the first place
            // (`position_coverage` skips him), so an ageing incumbent out for
            // months can no longer mask a genuine need.
            let weakest_slot = position_coverage
                .iter()
                .filter(|(p, _, _)| p.position_group() == group)
                .min_by_key(|(_, _, quality)| *quality)
                .map(|(p, _, quality)| (*p, *quality));
            if let Some((slot_pos, _)) = weakest_slot
                .filter(|(_, quality)| (*quality as i16) < baseline as i16 - upgrade_tolerance)
            {
                needs.push(GroupNeed {
                    group,
                    // Name the shirt that is actually short. Recruitment matches on
                    // role capability, so this sharpens the brief without narrowing
                    // who can answer it.
                    representative_pos: slot_pos,
                    kind: NeedKind::QualityUpgrade,
                });
                continue;
            }

            // (3) Depth cover — group thinner than formation footprint. Long-term
            // injuries don't count toward depth: a club whose only cover is out
            // for months is genuinely short right now.
            let group_count = squad
                .iter()
                .filter(|p| {
                    p.primary_position.position_group() == group
                        && !(p.is_injured && p.recovery_days > 30)
                })
                .count();
            if group_count < GroupNeedScan::depth_requirement(formation_positions, group) {
                needs.push(GroupNeed {
                    group,
                    representative_pos,
                    kind: NeedKind::DepthCover,
                });
            }
        }

        needs
    }
}

/// How much a club wants to convert money into a better player it does not
/// strictly need.
///
/// Every other buying motive the evaluator raises is a form of patching:
/// `FormationGap` when a shirt is empty, `QualityUpgrade` when the weakest
/// slot is below the tier baseline, `DepthCover` when the group is thin.
/// A squad whose starters are all above the baseline therefore produced no
/// request at all — and with no request there is no scout assignment, no
/// shortlist, no board proposal and no bid. That is why clubs sitting on
/// billions never called for the best sub-elite players in the world: they
/// had nothing to patch.
///
/// Real elite recruitment also buys to raise the ceiling and to own assets,
/// and how hard it does so is continuous in four things a club already
/// carries: how big it is, how bold the chairman is, what the club is FOR,
/// and how much money is sitting idle behind the wage bill.
#[derive(Debug, Clone, Copy)]
pub(super) struct InvestmentAppetite {
    /// 0..1. Zero means the club does not shop for players it does not need.
    pub score: f32,
}

impl InvestmentAppetite {
    /// Reputation below which discretionary investment is not a thing a club
    /// does — its money is spoken for by the squad it already has. Set just
    /// under the National/Continental line.
    const REPUTATION_FLOOR: f32 = 0.45;
    /// Reputation above the floor at which standing alone fully justifies
    /// shopping for improvement.
    const REPUTATION_SPAN: f32 = 0.45;
    /// Idle-cash ratio — `(balance − annual wages) ÷ annual income` — below
    /// which the club has no spare money at all. Slightly negative: a club
    /// whose cash is a little under its wage bill is normal, not distressed.
    const CASH_FLOOR: f32 = -0.30;
    /// Span from that floor to "sitting on a year of income beyond the wage
    /// bill", where the money term saturates.
    const CASH_SPAN: f32 = 1.0;

    /// Score the appetite for one club.
    pub(super) fn of(club: &Club, rep_score: f32, date: NaiveDate) -> Self {
        let standing =
            ((rep_score - Self::REPUTATION_FLOOR) / Self::REPUTATION_SPAN).clamp(0.0, 1.0);
        if standing <= 0.0 {
            return InvestmentAppetite { score: 0.0 };
        }

        // No revenue evidence yet — a freshly generated world, or a club
        // whose first month has not closed. A club that has not earned
        // anything cannot know what it can afford to spend on a player it
        // does not need, and reading a missing denominator as "infinitely
        // cash-rich" would hand every club in the world full appetite for
        // its first month. Fail closed, exactly as the board's own
        // cold-start budget seed does.
        let annual_income = club.finance.estimated_annual_income(date);
        if annual_income <= 0 {
            return InvestmentAppetite { score: 0.0 };
        }
        let annual_wages: i64 = club
            .teams
            .iter()
            .map(|t| t.get_annual_salary() as i64)
            .sum();
        let idle_cash = club.finance.balance.balance - annual_wages;
        let cash_ratio = idle_cash as f32 / annual_income as f32;
        let money = ((cash_ratio - Self::CASH_FLOOR) / Self::CASH_SPAN).clamp(0.0, 1.0);

        // A bold chairman spends to be seen spending; a cautious one wants a
        // reason. Same ladder the board's transfer tolerance uses.
        let chairman = match club.board.chairman.ambition {
            ChairmanAmbition::Reckless => 1.30,
            ChairmanAmbition::Ambitious => 1.12,
            ChairmanAmbition::Balanced => 1.0,
            ChairmanAmbition::Conservative => 0.75,
        };
        // What the club is FOR. A side built to compete now converts money
        // into first-team quality; a develop-and-sell club buys assets too,
        // and a loan-focused one barely buys at all.
        let philosophy = match club.philosophy {
            ClubPhilosophy::SignToCompete => 1.20,
            ClubPhilosophy::DevelopAndSell => 1.05,
            ClubPhilosophy::Balanced => 1.0,
            ClubPhilosophy::LoanFocused => 0.55,
        };

        InvestmentAppetite {
            score: (standing * money * chairman * philosophy).clamp(0.0, 1.0),
        }
    }

    /// True when the club shops for improvement it does not need.
    pub(super) fn is_active(&self) -> bool {
        self.score > 0.0
    }
}

/// One name the club's own watch is already carrying that would improve the
/// first team enough to be worth a request of its own.
pub(super) struct InvestmentTarget {
    pub group: PlayerFieldPositionGroup,
    pub representative_pos: PlayerPositionType,
    /// The bar the request advertises: what the club's own top-`k` man in
    /// this group is worth. Anything below it is not an investment.
    pub min_ability: u8,
    /// What the recruitment department believes he would cost.
    pub estimated_fee: f64,
    /// How far the believed target sits ABOVE that bar — the size of the
    /// improvement, which is what decides which group a club spends its
    /// one discretionary signing on.
    pub expected_contribution: f32,
}

/// The bridge from "our scouts are watching him" to "raise a request".
///
/// A `SquadInvestment` request is only honest when the club already has a
/// specific answer on its books — otherwise it is a blank brief that the
/// scouting pass would fill with whoever happens to be nearby, which is how
/// a discretionary budget turns into squad churn. So the watch reads the
/// club's OWN institutional memory (monitoring rows plus the known-player
/// record the year-round watch writes) and keeps only names that clear the
/// club's own top-`k` at their position and fit the asset window.
pub(super) struct InvestmentWatch {
    targets: Vec<InvestmentTarget>,
}

impl InvestmentWatch {
    /// How stale a scouting memory may be and still count as a live lead.
    /// Roughly one transfer window plus the close season.
    const MEMORY_FRESH_DAYS: i64 = 180;
    /// Investment requests a club raises in one evaluation. More than a
    /// couple at once is a rebuild, not an investment.
    const MAX_TARGETS: usize = 2;

    pub(super) fn build(club: &Club, squad: &[SquadPlayerInfo], date: NaiveDate) -> Self {
        let plan = &club.transfer_plan;
        let per_point =
            PointValue::of(club.finance.estimated_annual_income(date) as f64).per_season();
        let fee_room = club
            .finance
            .transfer_budget
            .as_ref()
            .map_or(club.finance.balance.balance.max(0) as f64 * 0.3, |b| {
                b.amount
            })
            - plan.vacancies.iter().map(|v| v.reserve).sum::<f64>();

        let mut targets: Vec<InvestmentTarget> = Vec::new();
        // Names the department is ACTIVELY watching. The known-player
        // memory alone is not a lead — it holds up to 120 rows, most of
        // them opponents seen once in a match — so the monitoring board is
        // the filter, indexed once rather than rescanned per memory.
        let monitored: FxHashSet<u32> = plan.scout_monitoring.iter().map(|m| m.player_id).collect();
        for memory in plan.known_players.iter() {
            if (date - memory.last_seen).num_days() > Self::MEMORY_FRESH_DAYS {
                continue;
            }
            if !monitored.contains(&memory.player_id) {
                continue;
            }
            // Would he beat somebody who actually PLAYS in this group?
            // The bar is the shirt count, not a reputation ladder: a club
            // buying to own rather than to patch is buying a man for the
            // side, and a ladder that widened with a smaller club's
            // standing let an asset buy clear the seventh-best defender
            // and then promised him a starter's wage. Measured against
            // what the club knows about its own players and what its
            // scouts believe about him — never against hidden ability on
            // either side.
            let top_k = memory.position_group.typical_starters();
            let mut group_abilities: Vec<u8> = squad
                .iter()
                .filter(|p| p.primary_position.position_group() == memory.position_group)
                .map(|p| p.observed_ability)
                .collect();
            group_abilities.sort_unstable_by(|a, b| b.cmp(a));
            let kth = group_abilities.get(top_k.saturating_sub(1)).copied();
            let Some(bar) = kth else {
                // Fewer than `k` players in the group at all: that is a
                // depth problem the other needs already own.
                continue;
            };
            if memory.assessed_ability <= bar {
                continue;
            }
            let service = SuccessionAudit::service(memory.age, memory.position_group).min(5.0);
            let gain = f32::from(memory.assessed_ability - bar);
            let upside = f32::from(
                memory
                    .assessed_potential
                    .saturating_sub(memory.assessed_ability),
            );
            let expected_contribution = (gain + upside * 0.25 * memory.confidence)
                * service
                * (0.5 + 0.5 * memory.confidence);
            let expected_value = f64::from(expected_contribution) * per_point;
            if memory.estimated_fee > fee_room
                || (per_point > 0.0 && memory.estimated_fee > expected_value)
            {
                continue;
            }
            targets.push(InvestmentTarget {
                group: memory.position_group,
                representative_pos: memory.position,
                min_ability: bar,
                expected_contribution,
                estimated_fee: memory.estimated_fee,
            });
        }

        targets.sort_by(|a, b| b.expected_contribution.total_cmp(&a.expected_contribution));
        let mut groups = FxHashSet::default();
        targets.retain(|t| groups.insert(t.group));
        targets.truncate(Self::MAX_TARGETS);
        InvestmentWatch { targets }
    }

    pub(super) fn targets(&self) -> &[InvestmentTarget] {
        &self.targets
    }
}

impl LedgerContext {
    /// One club's own books, as it prices its squad against them.
    pub fn of(club: &Club) -> Self {
        LedgerContext {
            philosophy: club.philosophy,
            annual_wages: club
                .teams
                .iter()
                .map(|t| t.get_annual_salary() as f64)
                .sum(),
            wage_budget: club
                .finance
                .wage_budget
                .as_ref()
                .map(|w| w.amount)
                .unwrap_or(0.0),
            brief_envelope: club
                .transfer_plan
                .brief
                .as_ref()
                .map(|b| b.slots.iter().map(|s| s.envelope).sum())
                .unwrap_or(0.0),
            available_budget: club
                .finance
                .transfer_budget
                .as_ref()
                .map(|b| b.amount)
                .unwrap_or(0.0),
            squad_size: club.teams.iter().map(|t| t.players.len()).sum(),
            max_squad_size: club
                .board
                .season_targets
                .as_ref()
                .map(|t| t.max_squad_size as usize)
                .unwrap_or(0),
            in_debt: club.finance.balance.balance < 0,
        }
    }
}

/// Succession-planning calculus for one aging incumbent. Pure helpers —
/// side-effect free so the heir logic can be unit-tested in isolation.
pub(super) struct SuccessionAudit;

/// How close a first-choice player is to the end of his career, and so
/// how hard the club should be looking for his replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SuccessionUrgency {
    /// Several years left — start grooming someone.
    Watch,
    /// The end is in sight; the heir should be at the club already.
    Pressing,
    /// He could stop playing any season now and there is nobody.
    Critical,
}

impl SuccessionAudit {
    /// Age by which a player of this group has stopped being first-choice
    /// at a serious level. Goalkeeper careers run years longer — which is
    /// exactly why a keeper's succession has to be planned from a horizon
    /// rather than assumed to arrive with the usual decline.
    pub(super) fn career_end_age(group: PlayerFieldPositionGroup) -> u8 {
        match group {
            PlayerFieldPositionGroup::Goalkeeper => 38,
            PlayerFieldPositionGroup::Defender => 35,
            PlayerFieldPositionGroup::Midfielder => 34,
            PlayerFieldPositionGroup::Forward => 33,
        }
    }

    /// How much of a first-choice career the incumbent has left, and what
    /// the club should be doing about it. `None` means he is nowhere near
    /// the end and there is nothing to plan for yet.
    ///
    /// Not a bare "is he past a trigger age" test, which never explains
    /// what to do about a player who sails past it and keeps playing: a
    /// keeper still starting every week at 40 would read exactly like one
    /// who had just turned 33.
    pub(super) fn urgency(incumbent: &SquadPlayerInfo) -> Option<SuccessionUrgency> {
        // The same reading of his age the departure outlook takes: a year
        // from the end, three, five.
        let group = incumbent.primary_position.position_group();
        let ageing = DepartureOutlook::ageing_term(incumbent.age, group);
        if ageing > 0.75 {
            Some(SuccessionUrgency::Critical)
        } else if ageing > 0.4 {
            Some(SuccessionUrgency::Pressing)
        } else if ageing > 0.1 {
            Some(SuccessionUrgency::Watch)
        } else {
            None
        }
    }

    /// An heir must reach the incumbent's observed playing level and provide
    /// several healthy seasons after the incumbent is expected to give up the shirt.
    pub(super) fn heir_in_place(squad: &[SquadPlayerInfo], incumbent: &SquadPlayerInfo) -> bool {
        let group = incumbent.primary_position.position_group();
        let handover = Self::service(incumbent.age, group).min(5.0);
        squad.iter().any(|p| {
            let service = (Self::service(p.age, group) - handover).max(0.0);
            let target = f32::from(incumbent.observed_ability);
            let growth = f32::from(p.estimated_potential.saturating_sub(p.observed_ability));
            let projected = f32::from(p.observed_ability)
                + growth * (0.5 + 0.5 * p.potential_confidence) * ((handover + 2.0) / 3.0).min(1.0);
            p.player_id != incumbent.player_id
                && p.primary_position.position_group() == group
                && !matches!(p.asset_class, SquadAssetClass::TrueSurplus)
                && service * (1.0 - f32::from(p.recovery_days) / 365.0).max(0.0) >= 2.5
                && projected + 8.0 >= target
        })
    }

    /// The expected seasons before the shirt opens. Players continuing beyond
    /// the positional career horizon can still give the side a season.
    fn service(age: u8, group: PlayerFieldPositionGroup) -> f32 {
        let remaining = f32::from(Self::career_end_age(group)) - f32::from(age);
        (1.0 + (remaining * 0.8).exp()).ln() / 0.8 + 0.35
    }
}

/// One realistic outcome of the career-pathway ladder for an underused
/// but development-relevant player. Pure data — [`ProspectPathway::decide`]
/// is side-effect free so the ladder can be unit-tested in isolation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PathwayAction {
    /// No transfer-pipeline action this tick — he's close enough to the
    /// XI that selection bias / internal minutes handle him, or he's too
    /// raw for a senior loan and is better served by reserve football.
    Hold,
    /// Loan out for first-team minutes, tagged with the reason that fits
    /// why he isn't playing.
    LoanOut(LoanOutReason),
    /// The development bet has failed (repeated loans that didn't take, or
    /// the runway has run out): list for permanent sale rather than loan
    /// into the void again.
    Sell,
}

/// Observable signals the pathway ladder reads for one player. Built from
/// squad context with no `Player` borrow so [`ProspectPathway::decide`]
/// stays pure and trivially testable.
#[derive(Debug, Clone, Copy)]
pub(super) struct ProspectSignals {
    pub age: u8,
    pub current_ability: u8,
    pub estimated_potential: u8,
    pub potential_confidence: f32,
    pub group_avg_ability: u8,
    /// Official appearances THIS season (league + cups, no friendlies).
    pub official_appearances: u16,
    /// Official games in the most-recent completed season — distinguishes
    /// "stalled" from "was a regular until now".
    pub last_season_official_games: u16,
    /// Teammates at his position with strictly higher CA; 0 = top of the
    /// pecking order (the de-facto starter).
    pub depth_rank: usize,
    /// A clearly better player (>= CLEAR_GAP CA above) sits ahead at his
    /// position — hard evidence he's blocked, not just nominally behind.
    pub clearly_blocked: bool,
    /// His group carries more bodies than the formation minimum, so a loan
    /// won't drop the club below playable depth.
    pub has_loanable_depth: bool,
    /// Completed loan spells already behind him.
    pub previous_loans: u8,
    /// Of those, how many returned with negligible official minutes.
    pub failed_loans: u8,
    /// Most-recent completed seasons ending with ~zero official minutes,
    /// counted consecutively back from the latest.
    pub consecutive_zero_seasons: u8,
    /// Inside the January window — the mid-season "he still hasn't kicked
    /// a competitive ball" checkpoint.
    pub is_january: bool,
    /// Injured / suspended / on international duty / unregistered / unfit —
    /// any current state that means his lack of minutes isn't a free
    /// choice the club is making, so the pathway must not act on it.
    pub unavailable: bool,
    /// Months left on his contract; `None` for a free agent / no contract.
    /// Drives asset-value protection — a valuable prospect on a short deal
    /// must not be loaned into free-transfer risk.
    pub contract_months_remaining: Option<i32>,
    /// Contract-renewal talks are genuinely exhausted (the existing
    /// `ContractStalemate` says renewal is impossible). When true, a
    /// short-contract asset is sold now rather than loaned and lost free.
    pub renewal_exhausted: bool,
}

/// The career-pathway decision ladder. Given how a development-relevant
/// player is ACTUALLY being used, what would a realistic club do? The key
/// principle, and the fix for the "talented player rots with zero official
/// games" case: being BLOCKED and UNUSED is enough to act — the player
/// does NOT have to be far below his squad's average to be moved on.
pub(super) struct ProspectPathway;

impl ProspectPathway {
    /// CA gap that marks a teammate as "clearly better" at the position.
    pub const CLEAR_GAP: u8 = 8;
    /// A returned loan with fewer official games than this counts as a
    /// failed pathway — the development minutes never materialised.
    /// Season official-appearance ceiling that still reads as "no real
    /// senior pathway" — the 0-3 band the design brief calls out.
    pub const STALLED_SEASON_APPS: u16 = 3;
    /// Official appearances (this season OR last) at which the player is
    /// considered an established part of the rotation and is left alone.
    pub const REGULAR_APPS: u16 = 8;
    /// Believed-ceiling gap over current ability before we treat him as a
    /// high-potential asset worth a development loan.
    pub const CEILING_GAP: u8 = 5;
    /// Confidence floor on the coach's potential read before acting on it.
    pub const CONFIDENCE_FLOOR: f32 = 0.30;
    /// How far below his position-group average a player can sit and still
    /// be "good enough for some level of football" (worth developing
    /// rather than simply surplus).
    pub const WITHIN_REACH_GAP: i16 = 20;
    /// Minimum depth rank (players strictly ahead at the position) before a
    /// player counts as genuinely blocked. Rank 1 — narrowly behind a
    /// single teammate, e.g. a #2 keeper — is a credible rotation path, not
    /// a stalled asset, so it is deliberately NOT enough.
    pub const BLOCKED_MIN_RANK: usize = 2;
    /// Contract length (months) at or below which a valuable prospect is
    /// treated as "short deal" — loaning him out risks running the contract
    /// down and losing the asset for free, so renewal must come first.
    pub const SHORT_CONTRACT_MONTHS: i32 = 18;

    pub fn decide(s: &ProspectSignals) -> PathwayAction {
        // Can't fairly assess or move an unavailable player right now.
        if s.unavailable {
            return PathwayAction::Hold;
        }

        // A current regular — this season or last completed season — has a
        // pathway. Never loan/sell him via this sweep.
        let establishing = s.official_appearances >= Self::REGULAR_APPS
            || s.last_season_official_games >= Self::REGULAR_APPS;
        if establishing {
            return PathwayAction::Hold;
        }

        let believed_high_ceiling = s.estimated_potential
            > s.current_ability.saturating_add(Self::CEILING_GAP)
            && s.potential_confidence >= Self::CONFIDENCE_FLOOR;
        let within_reach =
            (s.current_ability as i16) >= s.group_avg_ability as i16 - Self::WITHIN_REACH_GAP;
        let worth_developing = believed_high_ceiling || within_reach;
        let runway = CareerRunway::at(s.age);
        let measured_upside = f32::from(s.estimated_potential.saturating_sub(s.current_ability))
            * s.potential_confidence.clamp(0.0, 1.0);
        let runway_left = runway + (measured_upside / 40.0).min(0.45)
            - f32::from(s.failed_loans.min(4)) * 0.17
            - f32::from(s.consecutive_zero_seasons.min(4)) * 0.08;
        let repeated = s.previous_loans >= 2 || s.consecutive_zero_seasons >= 2;
        if repeated && (runway_left < 0.77 || (!believed_high_ceiling && s.failed_loans > 0)) {
            return PathwayAction::Sell;
        }

        // Blocked = genuinely behind in the pecking order. A player only
        // narrowly behind ONE teammate (rank 1) still has a credible
        // rotation path — and a #2 keeper is squad depth, not surplus — so
        // require at least two ahead of him before treating him as stuck.
        //
        // Unless the seasons say otherwise. "A credible rotation path" is a
        // prediction, and after two years of no football it is one the
        // record has already refuted: a #2 keeper who has sat behind the
        // same man for two seasons is not rotating into anything. Left as a
        // rank test alone this was a permanent exemption — the one depth
        // position that could never qualify for the pathway at any age, for
        // any number of empty seasons.
        let stalled_behind_one =
            s.depth_rank >= 1 && s.consecutive_zero_seasons >= 2 && s.official_appearances == 0;
        let blocked = s.depth_rank >= Self::BLOCKED_MIN_RANK || stalled_behind_one;

        if !(worth_developing && blocked && s.has_loanable_depth) {
            return PathwayAction::Hold;
        }

        if runway_left < 0.68 {
            return PathwayAction::Hold;
        }

        // Trigger windows for "needs a senior loan now":
        //   * January and still zero official minutes ("0 by January"),
        //   * a prior stalled season AND still nothing this season (the
        //     end-of-season / pre-season pathway decision), or
        //   * a clearly stalled current season (<= 3 official apps) at the
        //     January checkpoint.
        let zero_by_january = s.is_january && s.official_appearances == 0;
        let multi_season_stall = s.consecutive_zero_seasons >= 1 && s.official_appearances == 0;
        let stalled_in_january =
            s.is_january && s.official_appearances <= Self::STALLED_SEASON_APPS;

        if !(zero_by_january || multi_season_stall || stalled_in_january) {
            return PathwayAction::Hold;
        }

        // Asset-value protection: a VALUABLE prospect on a short contract
        // must not be silently loaned into free-transfer risk. Defer to the
        // existing contract-renewal pipeline first (it gets the chance to
        // extend before any move); only once renewal is genuinely exhausted
        // do we cash in — and we SELL rather than loan, so the resale value
        // isn't run down on an expiring deal out on loan.
        let short_contract = s
            .contract_months_remaining
            .is_some_and(|m| m <= Self::SHORT_CONTRACT_MONTHS);
        if believed_high_ceiling && short_contract {
            return if s.renewal_exhausted {
                PathwayAction::Sell
            } else {
                PathwayAction::Hold
            };
        }

        let reason = if s.clearly_blocked {
            LoanOutReason::BlockedByDepth
        } else if believed_high_ceiling && within_reach {
            // Genuinely valuable (high ceiling AND already near his group),
            // and on a safe-length deal — loan to protect and grow value.
            LoanOutReason::AssetValueProtection
        } else {
            LoanOutReason::NeedsFirstTeamMinutes
        };
        PathwayAction::LoanOut(reason)
    }
}

/// The monthly squad review: what this club has, what it needs, and who it will part with.
pub struct SquadReviewPass;

impl SquadReviewPass {
    /// Largest share of a club's available transfer budget one
    /// discretionary [`TransferNeedReason::SquadInvestment`] request may
    /// carry.
    ///
    /// A marquee signing IS most of a window's spending — that is what
    /// makes it marquee — so the old flat 15% share was itself a wall: the
    /// request could never carry the fee its own named target commanded.
    ///
    /// Defined AS the planner's transformative envelope rather than as a
    /// second number that happens to match it: a discretionary signing the
    /// scouts found and one the brief planned for are the same decision
    /// arriving by different doors, and they must not be able to drift
    /// apart. See [`BriefTier::A_SHARE`].
    pub(super) const MAX_INVESTMENT_SHARE: f64 = BriefTier::A_SHARE;

    // ============================================================
    // Step 2: Squad Evaluation - Coach-driven, formation-based
    // ============================================================

    pub fn evaluate_squads(country: &mut Country, date: NaiveDate) {
        let is_window_start = MarketCadence::is_window_start_for(&country.code, date);
        // Three cadences now reach this pass. The window ones are unchanged
        // (daily for the first week, then Mondays); the year-round planning
        // cadence is what makes a club that has no window open still write
        // down what it is trying to own — the whole point of L1. See
        // [`PlanningCadence`].
        let should_evaluate = is_window_start
            || MarketCadence::should_evaluate_for(&country.code, date)
            || PlanningCadence::should_plan(country, date);
        let window_mgr = TransferWindowManager::for_country(country.id, &country.code, date);
        let current_window = window_mgr.current_window_dates(country.id, date);
        // The mid-season checkpoint — "he still has no minutes, do
        // something about it" — has to follow the COUNTRY's short window.
        // Keyed on the raw calendar month it fired in January everywhere,
        // which for an MLS (Feb-Apr), Nordic (Feb-Apr), Latam (Jun-Jul) or
        // Asian (Jan 5-Feb 22) calendar is a date when the market is shut
        // and this sweep may not even run — so blocked prospects in those
        // countries got no review at all.
        let mid_season_window = MarketCadence::is_mid_season_window_for(&country.code, date);

        Self::harvest_failed_searches(country, date);

        let evaluations = Self::collect_evaluations(
            country,
            date,
            should_evaluate,
            current_window,
            mid_season_window,
        );

        if !evaluations.is_empty() {
            debug!("Transfer pipeline: evaluated {} clubs", evaluations.len());
        }

        Self::apply_evaluations(country, date, is_window_start, evaluations);
    }

    /// Pass 0 — harvest the searches that died since the last meeting,
    /// BEFORE the read pass builds this tick's requests. That ordering is
    /// what lets a fresh request be raised in the voice of a club that has
    /// tried and failed before.
    fn harvest_failed_searches(country: &mut Country, date: NaiveDate) {
        for club in &mut country.clubs {
            if club.transfer_plan.initialized {
                club.transfer_plan.harvest_failed_searches(date);
            }
        }
    }

    /// Pass 1 — collect every club's evaluation from immutable reads.
    fn collect_evaluations(
        country: &Country,
        date: NaiveDate,
        should_evaluate: bool,
        current_window: Option<(NaiveDate, NaiveDate)>,
        mid_season_window: bool,
    ) -> Vec<SquadEvaluation> {
        let mut evaluations: Vec<SquadEvaluation> = Vec::new();

        for club in &country.clubs {
            // A vacancy is read on the first daily pass after it opens,
            // whatever day of the week or month that is.
            let needs_eval = should_evaluate
                || !club.transfer_plan.initialized
                || club.transfer_plan.last_evaluation_date.is_none()
                || club.transfer_plan.has_unread_vacancy()
                || Self::all_shortlists_exhausted(&club.transfer_plan);

            if !needs_eval {
                continue;
            }

            let eval = Self::evaluate_single_club(
                Some(country),
                club,
                date,
                current_window,
                mid_season_window,
                &SquadHomeContext {
                    country_id: country.id,
                    country_code: &country.code,
                    continent_id: country.continent_id,
                    home_leagues: &country.home_leagues,
                },
            );
            evaluations.push(eval);
        }

        evaluations
    }

    /// Pass 2 — apply every evaluation against the mutable country.
    fn apply_evaluations(
        country: &mut Country,
        date: NaiveDate,
        is_window_start: bool,
        evaluations: Vec<SquadEvaluation>,
    ) {
        for eval in evaluations {
            Self::apply_evaluation(country, date, is_window_start, eval);
        }
    }

    fn apply_evaluation(
        country: &mut Country,
        date: NaiveDate,
        is_window_start: bool,
        eval: SquadEvaluation,
    ) {
        if !eval.requests.is_empty() {
            debug!(
                "Transfer pipeline: Club {} has {} requests, {} loan-outs, budget={:.0}",
                eval.club_id,
                eval.requests.len(),
                eval.loan_outs.len(),
                eval.total_budget
            );
        }

        if let Some(club) = country.clubs.iter_mut().find(|c| c.id == eval.club_id) {
            Self::apply_plan_evaluation(club, date, is_window_start, eval);
        }
    }

    fn apply_plan_evaluation(
        club: &mut Club,
        date: NaiveDate,
        is_window_start: bool,
        eval: SquadEvaluation,
    ) {
        let loan_outs = eval.loan_outs;
        let requests = handover::HandoverReview::reconcile(club, eval.requests, date);
        let plan = &mut club.transfer_plan;

        // Only fully reset plans at window start or first initialization
        if !plan.initialized || is_window_start {
            plan.reset_for_window();
        } else {
            // On re-evaluation: remove completed assignments and exhausted shortlists
            // so new requests can be scouted fresh
            plan.scouting_assignments.retain(|a| !a.completed);
            plan.drop_exhausted_shortlists();
        }

        plan.total_budget = eval.total_budget;
        plan.max_concurrent_negotiations = eval.max_concurrent;

        // The brief and the ledger REPLACE their predecessors rather
        // than accumulating: they are the club's current intent and
        // its current prices, and a stale slot is worse than none.
        // Both survive `reset_for_window` on purpose — a brief is
        // written six weeks ahead of the window and is exactly the
        // preparation the reset must not throw away.
        if let Some(brief) = eval.brief {
            plan.brief = Some(brief);
            plan.last_plan_date = Some(date);
        }
        Self::apply_sell_list(plan, eval.sell_list, date);

        // Track the highest request ID so re-evaluations don't create duplicate IDs
        if let Some(max_id) = requests.iter().map(|r| r.id).max() {
            plan.next_request_id = max_id + 1;
        }

        Self::apply_need_requests(plan, eval.vacancies, requests);
        plan.last_evaluation_date = Some(date);
        plan.initialized = true;

        // The loan-out scan's candidates are a club decision, so
        // they are staged as one: the purpose reaches the borrower
        // and the pathway says he is on his way out, instead of
        // both being re-derived downstream.
        for candidate in loan_outs {
            club.on_pathway_loan_staged(candidate.player_id, candidate.reason, date);
        }

        Self::apply_forced_transfer_list(club, date, eval.force_transfer_list);
    }

    fn apply_sell_list(
        plan: &mut ClubTransferPlan,
        sell_list: Vec<SellListEntry>,
        date: NaiveDate,
    ) {
        // The asset-ledger flip. Not a listing — nothing here adds
        // `Lst` — but it is the moment the club would start
        // answering calls about him, and the seller-side funnel had
        // no record of it at all: a player could go from untouchable
        // to quietly marketed with the trace showing nothing between
        // the signing and the sale.
        for entry in &sell_list {
            if TransferTrace::is(entry.player_id) && entry.is_marketed() {
                TransferTrace::line(
                    entry.player_id,
                    "list",
                    format!(
                        "pass=asset_ledger reason={:?} score={:.2} asking={:.0} \
                         marketed=true",
                        entry.motive, entry.score, entry.asking,
                    ),
                );
            }
        }
        plan.sell_list = sell_list;
        plan.last_ledger_date = Some(date);
    }

    fn apply_need_requests(
        plan: &mut ClubTransferPlan,
        vacancies: Vec<(u32, VacancyOutcome)>,
        requests: Vec<TransferRequest>,
    ) {
        // Don't re-raise a need the plan is already working on.
        // Without this, each weekly re-evaluation piled another
        // "need GK" onto the list and every copy was acted on
        // independently, so clubs loaned in ten players for one
        // position.
        //
        // Matched on (group, reason) rather than group alone. A
        // club genuinely can need two different things from the
        // same group — cover for a hole in the XI is not the same
        // brief as a long-term upgrade or a youngster for the
        // future — and collapsing them meant one live request
        // silenced every other need at that position for the whole
        // window: a stalled centre-back pursuit stopped the club
        // ever asking about a full-back. The reason is what the
        // scouts and the loan market actually recruit against, so
        // it is the right unit of duplication.
        for (player_id, outcome) in vacancies {
            plan.on_vacancy_reviewed(player_id, outcome);
        }
        // A vacancy's search is raised, or the search already open
        // for its shirt becomes it.
        let (replacements, ordinary): (Vec<_>, Vec<_>) = requests
            .into_iter()
            .partition(|request| request.reason == TransferNeedReason::Replacement);
        for replacement in replacements {
            plan.open_replacement_search(replacement);
        }
        for active in &mut plan.transfer_requests {
            let reassessed = ordinary.iter().find(|new| new.same_job(active));
            if let Some(new) = reassessed.filter(|new| new.division_shortfall > 0) {
                active.min_ability = new.min_ability;
                active.ideal_ability = new.ideal_ability;
                active.budget_allocation = new.budget_allocation;
            }
            active.division_shortfall = reassessed.map_or(0, |new| new.division_shortfall);
        }
        let new_requests: Vec<_> = ordinary
            .into_iter()
            .filter(|new_req| {
                !plan.transfer_requests.iter().any(|existing| {
                    existing.same_job(new_req)
                        && existing.status != TransferRequestStatus::Fulfilled
                        && existing.status != TransferRequestStatus::Abandoned
                })
            })
            .collect();
        plan.transfer_requests.extend(new_requests);
    }

    fn apply_forced_transfer_list(club: &mut Club, date: NaiveDate, players: Vec<u32>) {
        // Apply position-glut transfer-list decisions. These
        // write Lst directly. Cheap — usually empty; non-empty
        // only when a club has accumulated a positional surplus
        // (e.g. the Gzira 10-GK case).
        if !players.is_empty()
            && let Some(main_team) = club.teams.main_mut()
        {
            for player_id in players {
                if let Some(player) = main_team.players.find_mut(player_id)
                    && !player.held_for_campaign(date)
                    && !club.transfer_plan.keeps_in_the_side(player, date)
                    && !player.statuses.has(PlayerStatusType::Lst)
                {
                    player.statuses.add(date, PlayerStatusType::Lst);
                }
            }
        }
    }

    fn all_shortlists_exhausted(plan: &ClubTransferPlan) -> bool {
        if plan.shortlists.is_empty() {
            return false;
        }
        plan.shortlists.iter().all(|s| s.all_exhausted())
    }

    /// Core squad evaluation: the head coach analyzes the squad based on their preferred
    /// formation and identifies tactical gaps.
    fn evaluate_single_club(
        country: Option<&Country>,
        club: &Club,
        date: NaiveDate,
        current_window: Option<(NaiveDate, NaiveDate)>,
        // True inside the country's shorter (mid-season) window — the
        // point in the calendar where a club reviews who still isn't
        // playing. Threaded from the caller because the club alone has no
        // country context to resolve its own transfer calendar.
        mid_season_window: bool,
        // Where this squad actually is. A club carries no country of its
        // own, and "is this player a foreigner here?" — the question the
        // unsettled-abroad loan reason turns on — cannot be answered
        // without one.
        home: &SquadHomeContext<'_>,
    ) -> SquadEvaluation {
        match SquadReview::open(club, date, current_window, mid_season_window, home) {
            SquadReviewOpening::Review(review) => {
                let fallback;
                let market = if let Some(market) =
                    country.and_then(|c| c.transfer_market.development.as_deref())
                {
                    market
                } else {
                    fallback = development::DevelopmentMarket::countries(country, date);
                    &fallback
                };
                let capacity =
                    development::DevelopmentCapacity::read(club, country, market, None, date);
                review.run(&capacity)
            }
            SquadReviewOpening::Bootstrap(evaluation) => evaluation,
        }
    }

    /// Value every contracted player the way the club would if somebody
    /// called about him, and decide who it would actually sell.
    ///
    /// Split out of the evaluation body because it is a self-contained
    /// seller-side pass: it reads the roster and the brief and writes
    /// nothing.
    fn price_squad(
        club: &Club,
        players: &[Player],
        squad: &[SquadPlayerInfo],
        asset_ctx: &SquadAssetContext,
        brief: &RecruitmentBrief,
        date: NaiveDate,
    ) -> Vec<SellListEntry> {
        let squad_average_level = asset_ctx.squad_avg_level();
        // Depth-chart rank per group, from the same observable levels the
        // asset classifier used, so "third choice" means one thing.
        let mut group_levels: FxHashMap<PlayerFieldPositionGroup, Vec<u8>> = FxHashMap::default();
        for player in players.iter().filter(|p| !p.is_on_loan()) {
            group_levels
                .entry(player.position().position_group())
                .or_default()
                .push(AbilityEstimator::observable_level(player));
        }
        for levels in group_levels.values_mut() {
            levels.sort_unstable_by(|a, b| b.cmp(a));
        }

        // A club prices its own players in its own market context — the
        // same blended league + club reputation the seller-advertised asking
        // price already uses, so the ledger and the listing agree.
        let (league_rep, club_rep) = PlayerValuationCalculator::seller_context_from_club(club);

        let annual_wages: f64 = club
            .teams
            .iter()
            .map(|t| t.get_annual_salary() as f64)
            .sum();
        let ctx = LedgerContext {
            philosophy: club.philosophy,
            annual_wages,
            wage_budget: club
                .finance
                .wage_budget
                .as_ref()
                .map(|w| w.amount)
                .unwrap_or(0.0),
            brief_envelope: brief.slots.iter().map(|s| s.envelope).sum(),
            available_budget: club
                .finance
                .transfer_budget
                .as_ref()
                .map(|b| b.amount)
                .unwrap_or(0.0),
            squad_size: squad.len(),
            max_squad_size: club
                .board
                .season_targets
                .as_ref()
                .map(|t| t.max_squad_size as usize)
                .unwrap_or(0),
            in_debt: club.finance.balance.balance < 0,
        };

        let rows: Vec<AssetRow> = players
            .iter()
            .filter(|p| !p.is_on_loan())
            .filter(|p| {
                club.can_market_plan(p, date) && !club.transfer_plan.keeps_in_the_side(p, date)
            })
            .filter_map(|player| {
                let info = squad.iter().find(|s| s.player_id == player.id)?;
                let group = player.position().position_group();
                let observable_level = AbilityEstimator::observable_level(player);
                let rank = group_levels
                    .get(&group)
                    .map(|levels| {
                        levels
                            .iter()
                            .filter(|level| **level > observable_level)
                            .count()
                    })
                    .unwrap_or(0);
                Some(AssetRow {
                    player_id: player.id,
                    group,
                    age: info.age,
                    contract_months_remaining: info.contract_months_remaining,
                    estimated_value: PlayerValuationCalculator::calculate_value(
                        player, date, league_rep, club_rep,
                    )
                    .amount,
                    annual_wage: f64::from(player.owner_wage()),
                    asset_class: info.asset_class,
                    observable_level,
                    squad_average_level,
                    believed_ceiling: info.estimated_potential,
                    group_rank: rank.min(u8::MAX as usize) as u8,
                    is_transfer_requested: player.statuses.has(PlayerStatusType::Req),
                    stage_pull: player.big_stage_inclination,
                    renewal_blocked: Self::renewal_exhausted(player, date),
                    signing_protected: player.signing_protection_active(date),
                    // A player months from fitness cannot be sold now, and
                    // pricing him as though he could would have the club
                    // marketing an empty shirt.
                    unsellable: info.is_injured && info.recovery_days > 60,
                    stage: player.pathway_stage(),
                    verdict_multiple: player.plan.as_ref().and_then(|p| p.asking_multiple),
                    last_loan: player.statistics_history.recent_loan_verdict(club.id),
                    book_value: player.book_value(date),
                    advised_to_move_on: club.keeper_plan().is_some_and(|plan| {
                        plan.recruitment_advice().any(|r| {
                            r.player_id == Some(player.id)
                                && r.advice == KeeperAdvice::TimeToMoveHimOn
                        })
                    }),
                })
            })
            .collect();

        AssetLedger::build(&rows, &ctx, &club.board, date)
    }

    /// Position-glut detector. Independent of age, deficit, or
    /// philosophy: triggers purely on having too many at one position.
    ///
    /// Per group, picks the bottom `count - keep_threshold` players
    /// (worst CA first, oldest tiebreak) and stages each as a `Surplus`
    /// loan-out candidate. The listing pass decides whether the market
    /// answer is a loan or a sale.
    ///
    /// Catches the Gzira pattern: 10 GKs sitting on the main roster
    /// because the loan-out branches can't see them (deficit_vs_group
    /// underflows when surplus dominates the average), and the
    /// transfer-list AI hasn't made up its mind. After this fires,
    /// the worst 4-5 GKs are tagged for departure within one tick.
    fn identify_position_glut(
        squad: &[SquadPlayerInfo],
        date: NaiveDate,
        players: &[Player],
        loan_outs: &mut Vec<LoanOutCandidate>,
    ) {
        // Per-position keep ceiling. Anything beyond this is glut.
        // Conservative — leaves headroom for tactical depth (e.g. 5
        // CBs is fine for a back-3 club; 6 starts to be silly).
        const KEEP_GK: usize = 4;
        const KEEP_DEF: usize = 10;
        const KEEP_MID: usize = 10;
        const KEEP_FWD: usize = 7;

        let keep_for = |group: PlayerFieldPositionGroup| -> usize {
            match group {
                PlayerFieldPositionGroup::Goalkeeper => KEEP_GK,
                PlayerFieldPositionGroup::Defender => KEEP_DEF,
                PlayerFieldPositionGroup::Midfielder => KEEP_MID,
                PlayerFieldPositionGroup::Forward => KEEP_FWD,
            }
        };

        let groups = [
            PlayerFieldPositionGroup::Goalkeeper,
            PlayerFieldPositionGroup::Defender,
            PlayerFieldPositionGroup::Midfielder,
            PlayerFieldPositionGroup::Forward,
        ];

        for group in groups {
            // Rank players in this group by CA ascending (worst first),
            // age descending tiebreak (older first — they're the
            // priority to clear because they can't be loaned).
            let mut ranked: Vec<&SquadPlayerInfo> = squad
                .iter()
                .filter(|p| p.primary_position.position_group() == group)
                .collect();
            ranked.sort_by(|a, b| {
                a.current_ability
                    .cmp(&b.current_ability)
                    .then(b.age.cmp(&a.age))
            });

            let count = ranked.len();
            let keep = keep_for(group);
            if count <= keep {
                continue;
            }
            let excess = count - keep;

            for surplus in ranked.into_iter().take(excess) {
                // Skip players who are already on loan or already
                // marked for transfer — no need to double-tag, and
                // re-listing churn would invalidate prior negotiations.
                let Some(player) = players.iter().find(|p| p.id == surplus.player_id) else {
                    continue;
                };
                if player.is_on_loan() {
                    continue;
                }
                // Manager-pinned players bypass the position-glut path:
                // even at a positional surplus they don't get listed or
                // loaned out — the pin is the whole point. The pin only
                // applies while the player is under contract; a free
                // agent (contract=None) is a leftover pin from the prior
                // contract and must not block the transfer pipeline.
                if player.is_force_match_selection && player.contract.is_some() {
                    continue;
                }
                // Never eject a protected first-team asset on a raw headcount
                // signal. The glut sweep already picks the worst-CA players,
                // so a core player rarely lands here — but a thin or skewed
                // early-season group can mis-rank, and a key player must not
                // be loaned or listed just because his position is crowded.
                if surplus.asset_class.is_first_team_protected() {
                    continue;
                }
                // Nor a man still inside the evaluation window his club
                // signed him with. A crowded shirt is a depth cap, and a
                // club that just bought somebody does not lend him out
                // because one says so: the group runs deep until the plan
                // is served.
                if player.signing_protection_active(date) {
                    continue;
                }
                // Surplus is surplus at any age. Routing the over-30s to
                // the sale list and everybody else to the loan list was
                // the same birth-year branch the loan path itself carried,
                // and between them a veteran his club was perfectly
                // willing to lend could not be lent anywhere. The listing
                // pass decides sale or loan from his own reading.
                let already_staged = loan_outs.iter().any(|c| c.player_id == surplus.player_id);
                if !already_staged {
                    debug!(
                        "Position glut: adding loan-out candidate {} (age {}, CA {}, group {:?})",
                        surplus.player_id, surplus.age, surplus.current_ability, group
                    );
                    loan_outs.push(LoanOutCandidate {
                        from_pathway: false,
                        player_id: surplus.player_id,
                        reason: LoanOutReason::Surplus,
                        status: LoanOutStatus::Identified,
                        loan_fee: 0.0,
                        preferred_destination: LoanDestinationPreference::Any,
                        band_target: None,
                    });
                }
            }
        }
    }

    /// An owner with evidence of failed placements and no convincing development
    /// upside can offer a blocked player a permanent way out.
    fn identify_repeated_loan_stagnation(
        squad: &[SquadPlayerInfo],
        players: &[Player],
        force_list: &mut Vec<u32>,
    ) {
        for info in squad {
            let Some(player) = players.iter().find(|p| p.id == info.player_id) else {
                continue;
            };
            if player.is_on_loan() {
                continue;
            }
            if player.is_force_match_selection && player.contract.is_some() {
                continue;
            }
            // A core / first-team asset is never sold off via the repeated-
            // loan-stagnation sweep, even if his raw loan history matches.
            if info.asset_class.is_first_team_protected() {
                continue;
            }
            let loan_spells = Self::loan_spell_count(player);
            if Self::failed_loan_count(player) == 0
                || loan_spells < 2
                || (info.estimated_potential > info.current_ability.saturating_add(10)
                    && info.potential_confidence >= ProspectPathway::CONFIDENCE_FLOOR)
            {
                continue;
            }
            let group = info.primary_position.position_group();
            let peers: Vec<u32> = squad
                .iter()
                .filter(|p| p.primary_position.position_group() == group)
                .map(|p| p.current_ability as u32)
                .collect();
            if peers.is_empty() {
                continue;
            }
            let group_avg = (peers.iter().sum::<u32>() / peers.len() as u32) as u8;
            if (info.current_ability as i16) < group_avg as i16 - 10
                && !player.statuses.has(PlayerStatusType::Lst)
                && !force_list.contains(&info.player_id)
            {
                debug!(
                    "Repeated-loan stagnation: listing player {} (age {}, CA {}, {} loan spells)",
                    info.player_id, info.age, info.current_ability, loan_spells
                );
                force_list.push(info.player_id);
            }
        }
    }

    /// Stalled-prospect / blocked-asset pathway sweep — the fix for the
    /// "talented player sits unused for seasons" case. For every
    /// development-relevant player the earlier branches left alone, build
    /// the observable [`ProspectSignals`] and apply the realistic
    /// [`ProspectPathway`] decision: loan him out for first-team minutes,
    /// or (development bet failed) list him for sale.
    ///
    /// Crucially, being BLOCKED and UNUSED is enough here — unlike the
    /// existing branches this does NOT require the player to be far below
    /// his position-group average. Purely additive: every existing guard
    /// (on-loan, manager-pinned, same-window, plan-protected, already
    /// listed / already planned for) is respected so nothing the
    /// calibration-sensitive branches decided is overridden.
    fn identify_stalled_prospects(
        squad: &[SquadPlayerInfo],
        date: NaiveDate,
        players: &[Player],
        formation_positions: &[PlayerPositionType; 11],
        current_window: Option<(NaiveDate, NaiveDate)>,
        loan_outs: &mut Vec<LoanOutCandidate>,
        force_list: &mut Vec<u32>,
        is_january: bool,
    ) {
        for info in squad {
            let Some(player) = players.iter().find(|p| p.id == info.player_id) else {
                continue;
            };

            if !Self::stalled_prospect_clear(
                info,
                player,
                date,
                current_window,
                loan_outs,
                force_list,
            ) {
                continue;
            }

            let signals = Self::stalled_prospect_signals(
                info,
                player,
                squad,
                formation_positions,
                date,
                is_january,
            );

            match ProspectPathway::decide(&signals) {
                PathwayAction::Hold => {}
                PathwayAction::LoanOut(reason) => {
                    debug!(
                        "Stalled prospect: loan-listing player {} (age {}, CA {}, official apps {}, reason {:?})",
                        info.player_id,
                        info.age,
                        info.current_ability,
                        info.official_appearances,
                        reason
                    );
                    loan_outs.push(LoanOutCandidate {
                        player_id: info.player_id,
                        reason,
                        status: LoanOutStatus::Identified,
                        loan_fee: 0.0,
                        preferred_destination: LoanDestinationPreference::Any,
                        from_pathway: false,
                        band_target: None,
                    });
                }
                PathwayAction::Sell => {
                    debug!(
                        "Stalled prospect: transfer-listing player {} (age {}, CA {}, prev loans {}, failed {})",
                        info.player_id,
                        info.age,
                        info.current_ability,
                        signals.previous_loans,
                        signals.failed_loans
                    );
                    force_list.push(info.player_id);
                }
            }
        }
    }

    /// Every guard the stalled-prospect sweep mirrors from the other
    /// loan-out paths. Returns false when the player is already handled,
    /// protected, unavailable, or not a free squad decision.
    fn stalled_prospect_clear(
        info: &SquadPlayerInfo,
        player: &Player,
        date: NaiveDate,
        current_window: Option<(NaiveDate, NaiveDate)>,
        loan_outs: &[LoanOutCandidate],
        force_list: &[u32],
    ) -> bool {
        // ── Guards (mirror the other loan-out paths) ─────────────
        if player.is_on_loan() {
            return false;
        }
        if player.is_force_match_selection && player.contract.is_some() {
            return false;
        }
        // Core / first-team protection: a key or inferred-first-team
        // player is never routed through the stalled-prospect pathway,
        // however thin his current minutes look.
        if info.asset_class.is_first_team_protected() {
            return false;
        }
        // International duty isn't a club decision to bench him — his
        // missing minutes must not read as a stalled pathway.
        if player.statuses.is_on_international_duty() {
            return false;
        }
        // Already handled by an earlier pass — don't double-tag or
        // contradict a plan (e.g. loan-listing a player marked to sell).
        if loan_outs.iter().any(|c| c.player_id == info.player_id)
            || force_list.contains(&info.player_id)
        {
            return false;
        }
        if player.statuses.has(PlayerStatusType::Lst) || player.statuses.has(PlayerStatusType::Loa)
        {
            return false;
        }
        // Same-window signing protection.
        if player.signed_in_window(current_window) {
            return false;
        }
        // Club signing plan still under evaluation pins the player —
        // except a development plan, where loaning IS the plan.
        !(player.signing_protection_active(date)
            && player.plan.as_ref().map(|p| p.role) != Some(PlayerPlanRole::Development))
    }

    /// The observable picture the pathway decides on: depth and blocking,
    /// contract runway, and the player's own record.
    fn stalled_prospect_signals(
        info: &SquadPlayerInfo,
        player: &Player,
        squad: &[SquadPlayerInfo],
        formation_positions: &[PlayerPositionType; 11],
        date: NaiveDate,
        is_january: bool,
    ) -> ProspectSignals {
        // ── Position-group depth / blocking picture ──────────────
        let group = info.primary_position.position_group();
        let group_members: Vec<&SquadPlayerInfo> = squad
            .iter()
            .filter(|p| p.primary_position.position_group() == group)
            .collect();
        let group_count = group_members.len();
        let min_needed = Self::group_min_needed(group, formation_positions);

        let mut ahead = 0usize;
        let mut clearly_blocked = false;
        for other in &group_members {
            if other.player_id == info.player_id {
                continue;
            }
            if other.current_ability > info.current_ability {
                ahead += 1;
            }
            if other.current_ability
                >= info
                    .current_ability
                    .saturating_add(ProspectPathway::CLEAR_GAP)
            {
                clearly_blocked = true;
            }
        }
        let group_avg_ability: u8 = if group_count > 0 {
            (group_members
                .iter()
                .map(|p| p.current_ability as u32)
                .sum::<u32>()
                / group_count as u32) as u8
        } else {
            info.current_ability
        };

        let contract_months_remaining = player
            .contract
            .as_ref()
            .map(|c| ((c.expiration - date).num_days() / 30) as i32);
        // Only a SHORT-contract player's renewal state can change the
        // decision (asset-value protection), so skip the stalemate
        // assessment entirely for everyone else.
        let renewal_exhausted = contract_months_remaining
            .is_some_and(|m| m <= ProspectPathway::SHORT_CONTRACT_MONTHS)
            && Self::renewal_exhausted(player, date);

        ProspectSignals {
            age: info.age,
            current_ability: info.current_ability,
            estimated_potential: info.estimated_potential,
            potential_confidence: info.potential_confidence,
            group_avg_ability,
            official_appearances: info.official_appearances,
            last_season_official_games: Self::last_completed_season_official_games(player),
            depth_rank: ahead,
            clearly_blocked,
            has_loanable_depth: group_count > min_needed,
            previous_loans: Self::loan_spell_count(player),
            failed_loans: Self::failed_loan_count(player),
            consecutive_zero_seasons: Self::consecutive_zero_official_seasons(player),
            is_january,
            unavailable: Self::pathway_unavailable(player),
            contract_months_remaining,
            renewal_exhausted,
        }
    }

    /// Completed loan spells in the player's frozen history.
    fn loan_spell_count(player: &Player) -> u8 {
        if !player.statistics_history.completed_loans.is_empty() {
            return player
                .statistics_history
                .completed_loans
                .len()
                .min(usize::from(u8::MAX)) as u8;
        }
        player
            .statistics_history
            .items
            .iter()
            .filter(|h| h.is_loan)
            .count()
            .min(u8::MAX as usize) as u8
    }

    /// Only a completed borrower observation establishes eligible omissions.
    /// Historic season totals alone cannot distinguish omission from injury.
    fn failed_loan_count(player: &Player) -> u8 {
        player
            .statistics_history
            .completed_loans
            .iter()
            .filter(|loan| {
                matches!(
                    loan.spell.verdict,
                    LoanSpellVerdict::Peripheral | LoanSpellVerdict::Struggled
                )
            })
            .count()
            .min(usize::from(u8::MAX)) as u8
    }

    /// Total official games in the player's most-recent completed season
    /// (loan and parent spells in that season summed). Zero when there's
    /// no frozen history yet.
    fn last_completed_season_official_games(player: &Player) -> u16 {
        let latest = player
            .statistics_history
            .items
            .iter()
            .map(|h| h.season.start_year)
            .max();
        match latest {
            Some(year) => player
                .statistics_history
                .items
                .iter()
                .filter(|h| h.season.start_year == year)
                .map(|h| h.statistics.total_games())
                .sum(),
            None => 0,
        }
    }

    /// Most-recent completed seasons that ended with zero official games,
    /// counted consecutively back from the latest. Loan and parent spells
    /// in the same season are summed, so a season counts as "zero" only if
    /// the player featured nowhere official that year.
    fn consecutive_zero_official_seasons(player: &Player) -> u8 {
        let mut by_season: Vec<(u16, u16)> = Vec::new();
        for item in &player.statistics_history.items {
            let year = item.season.start_year;
            let games = item.statistics.total_games();
            if let Some(entry) = by_season.iter_mut().find(|(y, _)| *y == year) {
                entry.1 = entry.1.saturating_add(games);
            } else {
                by_season.push((year, games));
            }
        }
        by_season.sort_by_key(|r| Reverse(r.0));
        let mut count = 0u8;
        for (_, games) in by_season {
            if games == 0 {
                count = count.saturating_add(1);
            } else {
                break;
            }
        }
        count
    }

    /// Whether the player is in a current state that means his lack of
    /// minutes is NOT a free squad decision — injured, recovering, banned,
    /// suspended, away on international duty, unregistered, or short of
    /// match fitness. The pathway must never loan or sell a player just
    /// because he had no minutes while unavailable.
    fn pathway_unavailable(player: &Player) -> bool {
        let attrs = &player.player_attributes;
        if attrs.is_injured || attrs.is_banned || attrs.is_in_recovery() {
            return true;
        }
        player.statuses.has(PlayerStatusType::Inj)
            || player.statuses.has(PlayerStatusType::Sus)
            || player.statuses.has(PlayerStatusType::Int)
            || player.statuses.has(PlayerStatusType::IntU21)
            || player.statuses.has(PlayerStatusType::Wp)
            || player.statuses.has(PlayerStatusType::Unr)
            || player.statuses.has(PlayerStatusType::Lmp)
            || player.statuses.has(PlayerStatusType::Unf)
    }

    /// True when contract-renewal talks for this player are genuinely
    /// exhausted, per the shared `ContractStalemate` assessment. Wage-budget
    /// headroom isn't known at this layer, so it's left unspecified — the
    /// assessment never treats "unknown" as "unaffordable", so this stays
    /// conservative and only fires on a real rejection track record.
    fn renewal_exhausted(player: &Player, date: NaiveDate) -> bool {
        let current_salary = player.contract.as_ref().map(|c| c.salary).unwrap_or(0);
        let stalemate = ContractStalemate::assess(
            player,
            date,
            AffordabilityInput {
                wage_budget_headroom: None,
                current_salary,
            },
        );
        matches!(stalemate.level, StalemateLevel::Exhausted)
    }

    /// Get formation positions, falling back to T442 for unmapped formations.
    fn get_formation_positions(formation: MatchTacticType) -> &'static [PlayerPositionType; 11] {
        let (_, positions) = TACTICS_POSITIONS
            .iter()
            .find(|(tactic, _)| *tactic == formation)
            .unwrap_or(&TACTICS_POSITIONS[0]);
        positions
    }

    /// Minimum players a position group must retain on the main roster
    /// before any loan-out can fire — the formation footprint plus a thin
    /// rotation cushion. Shared by every loan-out path so they agree on
    /// "too thin to let anyone leave".
    ///
    /// Uniform across the groups, including Forward. Exempting it on the
    /// reasoning that lone-striker shapes already carry the wide forwards
    /// counts cover the group never had — AML / AMR group under
    /// `Midfielder` — so in a 4-2-3-1 the floor lands at one and a club
    /// with four centre-forwards can ship three out and start a season
    /// with a single striker and no deputy. It matches
    /// [`GroupNeedScan::depth_requirement`], so the two cannot disagree
    /// about the same squad.
    pub(super) fn group_min_needed(
        group: PlayerFieldPositionGroup,
        formation_positions: &[PlayerPositionType; 11],
    ) -> usize {
        match group {
            PlayerFieldPositionGroup::Goalkeeper => 2,
            PlayerFieldPositionGroup::Defender => {
                formation_positions
                    .iter()
                    .filter(|p| p.is_defender())
                    .count()
                    + 1
            }
            PlayerFieldPositionGroup::Midfielder => {
                formation_positions
                    .iter()
                    .filter(|p| p.is_midfielder())
                    .count()
                    + 1
            }
            PlayerFieldPositionGroup::Forward => {
                formation_positions
                    .iter()
                    .filter(|p| p.is_forward())
                    .count()
                    + 1
            }
        }
    }

    /// Identify loan-out candidates based on club reputation tier.
    #[allow(clippy::too_many_arguments)]
    fn identify_loan_outs(
        club: &Club,
        squad: &[SquadPlayerInfo],
        rep_level: &ReputationLevel,
        avg_ability: u8,
        date: NaiveDate,
        players: &[Player],
        loan_outs: &mut Vec<LoanOutCandidate>,
        philosophy: &ClubPhilosophy,
        formation_positions: &[PlayerPositionType; 11],
        current_window: Option<(NaiveDate, NaiveDate)>,
        early_season: bool,
        home: &SquadHomeContext<'_>,
        club_reputation_score: f32,
    ) {
        LoanOutScan::identify(
            club,
            squad,
            rep_level,
            avg_ability,
            date,
            players,
            loan_outs,
            philosophy,
            formation_positions,
            current_window,
            early_season,
            home,
            club_reputation_score,
        );
    }
}

#[cfg(test)]
mod stalled_prospect_tests {
    use super::*;
    use crate::Person;
    use crate::club::academy::ClubAcademy;
    use crate::club::board::mandate::{MandateAuthor, MandatePurpose, SigningMandate};
    use crate::club::player::happiness::CompletedLoanSpell;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::team::squad::SquadAssetClass;
    use crate::context::HomeLeagueTable;
    use crate::league::Season;
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, PathwayStage, PersonAttributes,
        PlayerAttributes, PlayerClubContract, PlayerPlan, PlayerPlanRole, PlayerPosition,
        PlayerPositions, PlayerSkills, PlayerStatistics, PlayerStatisticsHistoryItem,
        TeamCollection,
    };
    use chrono::Duration;
    use rustc_hash::FxHashMap;

    /// Fixtures for the stalled-prospect pathway sweep. Bundled on a unit
    /// struct per the project's no-free-helpers convention.
    struct Fx;

    impl Fx {
        fn date(y: i32, m: u32, d: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, d).unwrap()
        }

        /// A club with no squad registered on it. The loan-out sweep under
        /// test reads the `squad` / `players` slices it is handed, and the
        /// parent-side standing guard stands down when there is no roster
        /// to read a club level from — so these fixtures exercise exactly
        /// the branches they were written for.
        fn rosterless_club() -> Club {
            Club::new(
                1,
                "Fixture FC".to_string(),
                Location::new(1),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(1),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(Vec::new()),
                ClubFacilities::default(),
            )
        }

        /// The canonical "blocked, unused, high-potential January prospect"
        /// — the Lyan profile. Tests tweak one field at a time.
        fn blocked_prospect() -> ProspectSignals {
            ProspectSignals {
                age: 19,
                current_ability: 110,
                estimated_potential: 140,
                potential_confidence: 0.6,
                group_avg_ability: 118,
                official_appearances: 0,
                last_season_official_games: 0,
                depth_rank: 2,
                clearly_blocked: true,
                has_loanable_depth: true,
                previous_loans: 0,
                failed_loans: 0,
                consecutive_zero_seasons: 0,
                is_january: true,
                unavailable: false,
                contract_months_remaining: Some(36),
                renewal_exhausted: false,
            }
        }

        /// A player with `ca` at `pos`, born so they are ~`age` on the
        /// 2027 reference dates, with `league_apps` league appearances.
        fn player(id: u32, pos: PlayerPositionType, ca: u8, age: i32, league_apps: u16) -> Player {
            let attrs = PlayerAttributes {
                current_ability: ca,
                potential_ability: ca.saturating_add(30),
                ..Default::default()
            };
            let stats = PlayerStatistics {
                played: league_apps,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Test".to_string(), format!("P{id}")))
                .birth_date(Self::date(2027 - age, 1, 1))
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: pos,
                        level: 16,
                    }],
                })
                .player_attributes(attrs)
                .statistics(stats)
                // A man with no deal cannot be lent to anybody, so a
                // loan-out fixture has to carry one.
                .contract(Some(PlayerClubContract::new(
                    20_000,
                    Self::date(2031, 6, 30),
                )))
                .build()
                .unwrap();
            use crate::club::player::statistics::TestDisplay;
            TestDisplay::at_level(&mut player, Self::date(2027, 1, 1), ca);
            player
        }

        /// A frozen-history season row (parent or loan spell) with `games`
        /// official appearances.
        fn season_item(year: u16, is_loan: bool, games: u16) -> PlayerStatisticsHistoryItem {
            let stats = PlayerStatistics {
                played: games,
                ..Default::default()
            };
            PlayerStatisticsHistoryItem {
                season: Season::new(year),
                team_name: "T".to_string(),
                team_slug: "t".to_string(),
                team_reputation: 0,
                league_name: "L".to_string(),
                league_slug: "l".to_string(),
                is_loan,
                transfer_fee: None,
                statistics: stats,
                seq_id: year as u32,
            }
        }

        fn info(
            player: &Player,
            date: NaiveDate,
            est_pot: u8,
            conf: f32,
            official_apps: u16,
        ) -> SquadPlayerInfo {
            SquadPlayerInfo {
                player_id: player.id,
                primary_position: player.position(),
                current_ability: player.player_attributes.current_ability,
                observed_ability: player.player_attributes.current_ability,
                estimated_potential: est_pot,
                potential_confidence: conf,
                age: player.age(date),
                position_levels: FxHashMap::default(),
                appearances: official_apps,
                official_appearances: official_apps,
                is_injured: false,
                recovery_days: 0,
                injury_days: 0,
                // The player has a full set of observed matches. Cases that exercise
                // a first-team promise set the designation explicitly.
                asset_class: SquadAssetClass::RotationUseful,
                // Long runway by default — the tests here don't exercise the
                // expiring-contract replacement need.
                contract_months_remaining: Some(24),
            }
        }

        fn formation() -> &'static [PlayerPositionType; 11] {
            SquadReviewPass::get_formation_positions(MatchTacticType::T442)
        }

        /// Eleven central midfielders against the glut ceiling of ten, with
        /// id 1 (CA 90) the worst of them.
        fn crowded_midfield(date: NaiveDate) -> (Vec<Player>, Vec<SquadPlayerInfo>) {
            let mut players = vec![Self::player(
                1,
                PlayerPositionType::MidfielderCenter,
                90,
                25,
                3,
            )];
            for i in 0..10u32 {
                players.push(Self::player(
                    100 + i,
                    PlayerPositionType::MidfielderCenter,
                    120,
                    26,
                    10,
                ));
            }
            let squad = players
                .iter()
                .map(|p| Self::info(p, date, p.player_attributes.current_ability, 0.5, 3))
                .collect();
            (players, squad)
        }

        fn glut(
            date: NaiveDate,
            players: &[Player],
            squad: &[SquadPlayerInfo],
        ) -> Vec<LoanOutCandidate> {
            let mut loan_outs = Vec::new();
            SquadReviewPass::identify_position_glut(squad, date, players, &mut loan_outs);
            loan_outs
        }

        fn group_min(group: PlayerFieldPositionGroup) -> usize {
            SquadReviewPass::group_min_needed(group, Self::formation())
        }
    }

    // ───────────────────────── decision-ladder unit tests ─────────────

    #[test]
    fn blocked_unused_january_prospect_is_loan_listed() {
        // The headline Lyan fix: blocked + unused is enough to act, even
        // though his ability sits NEAR (not far below) the group average.
        let s = Fx::blocked_prospect();
        assert_eq!(
            ProspectPathway::decide(&s),
            PathwayAction::LoanOut(LoanOutReason::BlockedByDepth)
        );
    }

    #[test]
    fn loan_never_thins_a_minimum_depth_group() {
        // Requirement: do not loan a player out if it leaves the position
        // below minimum depth.
        let mut s = Fx::blocked_prospect();
        s.has_loanable_depth = false;
        assert_eq!(ProspectPathway::decide(&s), PathwayAction::Hold);
    }

    #[test]
    fn de_facto_starter_is_not_loaned_out() {
        // Top of the pecking order with nobody clearly ahead → not blocked.
        let mut s = Fx::blocked_prospect();
        s.depth_rank = 0;
        s.clearly_blocked = false;
        assert_eq!(ProspectPathway::decide(&s), PathwayAction::Hold);
    }

    #[test]
    fn established_regular_is_left_alone() {
        let mut s = Fx::blocked_prospect();
        s.official_appearances = 20;
        assert_eq!(ProspectPathway::decide(&s), PathwayAction::Hold);
        // Even if THIS season hasn't started, a regular last season holds.
        let mut s2 = Fx::blocked_prospect();
        s2.official_appearances = 0;
        s2.last_season_official_games = 25;
        assert_eq!(ProspectPathway::decide(&s2), PathwayAction::Hold);
    }

    #[test]
    fn injured_player_is_not_acted_on() {
        let mut s = Fx::blocked_prospect();
        s.unavailable = true;
        assert_eq!(ProspectPathway::decide(&s), PathwayAction::Hold);
    }

    #[test]
    fn high_ceiling_asset_near_group_is_value_protected() {
        let mut s = Fx::blocked_prospect();
        s.clearly_blocked = false; // no clear-gap superior...
        s.depth_rank = 2; // ...but genuinely behind two teammates
        s.current_ability = 118;
        s.group_avg_ability = 120; // within reach
        s.estimated_potential = 150; // high believed ceiling
        // On a safe-length deal there's no value-loss risk in loaning him.
        s.contract_months_remaining = Some(36);
        assert_eq!(
            ProspectPathway::decide(&s),
            PathwayAction::LoanOut(LoanOutReason::AssetValueProtection)
        );
    }

    #[test]
    fn plain_blocked_prospect_needs_first_team_minutes() {
        let mut s = Fx::blocked_prospect();
        s.clearly_blocked = false;
        s.depth_rank = 2;
        s.estimated_potential = s.current_ability; // no believed ceiling
        assert_eq!(
            ProspectPathway::decide(&s),
            PathwayAction::LoanOut(LoanOutReason::NeedsFirstTeamMinutes)
        );
    }

    #[test]
    fn two_failed_loans_force_a_sale_not_another_loan() {
        // Requirement: 2 failed loans → transfer-list, not loaned again.
        let mut s = Fx::blocked_prospect();
        s.estimated_potential = s.current_ability;
        s.age = 24;
        s.failed_loans = 2;
        s.previous_loans = 2;
        assert_eq!(ProspectPathway::decide(&s), PathwayAction::Sell);
    }

    #[test]
    fn a_blocked_high_ceiling_player_can_seek_a_better_third_placement() {
        // "2 failed loans" is a sale trigger on its own, regardless of age.
        let mut s = Fx::blocked_prospect();
        s.age = 21;
        s.failed_loans = 2;
        s.previous_loans = 2;
        assert!(matches!(
            ProspectPathway::decide(&s),
            PathwayAction::LoanOut(_)
        ));
    }

    #[test]
    fn two_zero_seasons_over_runway_escalate_to_sale() {
        let mut s = Fx::blocked_prospect();
        s.estimated_potential = s.current_ability;
        s.age = 24;
        s.consecutive_zero_seasons = 2;
        assert_eq!(ProspectPathway::decide(&s), PathwayAction::Sell);
    }

    #[test]
    fn two_zero_seasons_under_runway_escalate_to_loan() {
        // Requirement: 2 seasons of no official games escalate to loan OR
        // sale — under-runway players still get the loan pathway.
        let mut s = Fx::blocked_prospect();
        s.age = 21;
        s.consecutive_zero_seasons = 2;
        s.is_january = false; // driven purely by multi-season history
        assert!(matches!(
            ProspectPathway::decide(&s),
            PathwayAction::LoanOut(_)
        ));
    }

    #[test]
    fn productive_prior_loans_allow_a_further_development_placement() {
        let mut s = Fx::blocked_prospect();
        s.age = 20;
        s.previous_loans = 2;
        s.failed_loans = 0; // both loans actually delivered minutes
        assert!(matches!(
            ProspectPathway::decide(&s),
            PathwayAction::LoanOut(_)
        ));
    }

    #[test]
    fn game_time_reasons_demand_guaranteed_minutes() {
        // The borrower-side minutes gate runs at its strict bar for every
        // game-time-driven loan, so a blocked prospect can't be loaned to
        // a club where he'd sit behind a wall of better players.
        assert!(LoanOutReason::BlockedByDepth.expects_guaranteed_minutes());
        assert!(LoanOutReason::NeedsFirstTeamMinutes.expects_guaranteed_minutes());
        assert!(LoanOutReason::AssetValueProtection.expects_guaranteed_minutes());
        assert!(LoanOutReason::DevelopmentPathway.expects_guaranteed_minutes());
        assert!(LoanOutReason::NeedsGameTime.expects_guaranteed_minutes());
        // Pure surplus / financial loans keep the looser cover bar.
        assert!(!LoanOutReason::Surplus.expects_guaranteed_minutes());
        assert!(!LoanOutReason::FinancialRelief.expects_guaranteed_minutes());
    }

    // ───────────────────────── integration (full sweep) tests ─────────

    #[test]
    fn sweep_loan_lists_blocked_unused_january_prospect() {
        let date = Fx::date(2027, 1, 15);
        let need = Fx::group_min(PlayerFieldPositionGroup::Forward);

        // Prospect (id 1) plus `need + 1` clearly-better, established
        // forwards → group depth comfortably above the minimum.
        let mut players = vec![Fx::player(1, PlayerPositionType::Striker, 110, 19, 0)];
        let mut squad = vec![Fx::info(&players[0], date, 145, 0.6, 0)];
        for i in 0..=need as u32 {
            let p = Fx::player(100 + i, PlayerPositionType::Striker, 130, 27, 25);
            squad.push(Fx::info(&p, date, 130, 0.5, 25));
            players.push(p);
        }

        let mut loan_outs = Vec::new();
        let mut force_list = Vec::new();
        SquadReviewPass::identify_stalled_prospects(
            &squad,
            date,
            &players,
            Fx::formation(),
            None,
            &mut loan_outs,
            &mut force_list,
            MarketCadence::is_mid_season_window_for("gb", date),
        );

        let listed = loan_outs.iter().find(|c| c.player_id == 1);
        assert!(
            listed.is_some(),
            "blocked, unused January prospect must be loan-listed"
        );
        assert_eq!(listed.unwrap().reason, LoanOutReason::BlockedByDepth);
        assert!(
            !force_list.contains(&1),
            "an under-23 prospect with runway is loaned, not sold"
        );
    }

    #[test]
    fn sweep_respects_minimum_position_depth() {
        // A genuinely blocked prospect (several clearly-better players
        // ahead) at a position sitting at EXACTLY its minimum depth must
        // still be held — loaning him would leave the group too thin.
        // Midfield's formation minimum is high enough that the prospect can
        // be buried while the group is at the minimum count.
        let date = Fx::date(2027, 1, 15);
        let need = Fx::group_min(PlayerFieldPositionGroup::Midfielder);

        let mut players = vec![Fx::player(
            1,
            PlayerPositionType::MidfielderCenter,
            110,
            19,
            0,
        )];
        let mut squad = vec![Fx::info(&players[0], date, 145, 0.6, 0)];
        for i in 1..need as u32 {
            let p = Fx::player(100 + i, PlayerPositionType::MidfielderCenter, 130, 27, 25);
            squad.push(Fx::info(&p, date, 130, 0.5, 25));
            players.push(p);
        }
        assert_eq!(squad.len(), need, "group must sit at exactly the minimum");

        let mut loan_outs = Vec::new();
        let mut force_list = Vec::new();
        SquadReviewPass::identify_stalled_prospects(
            &squad,
            date,
            &players,
            Fx::formation(),
            None,
            &mut loan_outs,
            &mut force_list,
            MarketCadence::is_mid_season_window_for("gb", date),
        );

        assert!(
            !loan_outs.iter().any(|c| c.player_id == 1),
            "must not loan out a blocked player when it leaves the group below minimum depth"
        );
    }

    #[test]
    fn sweep_sells_player_with_two_failed_loans() {
        // Requirement: 2 failed loans + age 23+ → transfer-listed, not
        // loaned again. History reads come from the frozen ledger items.
        let date = Fx::date(2027, 1, 15);
        let mut prospect = Fx::player(1, PlayerPositionType::Striker, 110, 24, 0);
        prospect
            .statistics_history
            .items
            .push(Fx::season_item(2024, true, 2)); // failed loan
        prospect
            .statistics_history
            .items
            .push(Fx::season_item(2025, true, 3)); // failed loan

        for year in [2024, 2025] {
            let end = Fx::date(year, 6, 1);
            let mut spell = prospect.loan_spell_record(end);
            spell.verdict = LoanSpellVerdict::Peripheral;
            spell.eligible_fixtures = 25;
            prospect
                .statistics_history
                .completed_loans
                .push(CompletedLoanSpell {
                    parent_club_id: 1,
                    borrower_club_id: 2,
                    started: None,
                    ended: end,
                    promised_share: None,
                    role_trust: None,
                    settling: None,
                    spell,
                });
        }
        let squad = vec![Fx::info(&prospect, date, 111, 0.6, 0)];
        let players = vec![prospect];

        let mut loan_outs = Vec::new();
        let mut force_list = Vec::new();
        SquadReviewPass::identify_stalled_prospects(
            &squad,
            date,
            &players,
            Fx::formation(),
            None,
            &mut loan_outs,
            &mut force_list,
            MarketCadence::is_mid_season_window_for("gb", date),
        );

        assert!(
            force_list.contains(&1),
            "two failed loans must escalate to a sale"
        );
        assert!(
            !loan_outs.iter().any(|c| c.player_id == 1),
            "a player with two failed loans must not be loaned a third time"
        );
    }

    #[test]
    fn sweep_loans_blocked_prospect_with_two_zero_seasons_in_summer() {
        // Multi-season detection works without the January checkpoint: two
        // frozen zero-official seasons + still nothing this pre-season →
        // end-of-season pathway loan for an under-runway prospect.
        let date = Fx::date(2027, 6, 10); // summer window, NOT January
        let need = Fx::group_min(PlayerFieldPositionGroup::Forward);

        let mut prospect = Fx::player(1, PlayerPositionType::Striker, 110, 21, 0);
        prospect
            .statistics_history
            .items
            .push(Fx::season_item(2024, false, 0));
        prospect
            .statistics_history
            .items
            .push(Fx::season_item(2025, false, 0));

        let mut squad = vec![Fx::info(&prospect, date, 145, 0.6, 0)];
        let mut players = vec![prospect];
        for i in 0..=need as u32 {
            let p = Fx::player(100 + i, PlayerPositionType::Striker, 130, 27, 25);
            squad.push(Fx::info(&p, date, 130, 0.5, 25));
            players.push(p);
        }

        let mut loan_outs = Vec::new();
        let mut force_list = Vec::new();
        SquadReviewPass::identify_stalled_prospects(
            &squad,
            date,
            &players,
            Fx::formation(),
            None,
            &mut loan_outs,
            &mut force_list,
            MarketCadence::is_mid_season_window_for("gb", date),
        );

        assert!(
            loan_outs.iter().any(|c| c.player_id == 1),
            "two consecutive zero-official seasons must escalate to a loan for an under-23"
        );
    }

    #[test]
    fn sweep_skips_loaned_pinned_and_already_listed_players() {
        let date = Fx::date(2027, 1, 15);
        let need = Fx::group_min(PlayerFieldPositionGroup::Forward);

        // A blocked prospect who is already on the loan list elsewhere must
        // not be double-tagged.
        let mut players = vec![Fx::player(1, PlayerPositionType::Striker, 110, 19, 0)];
        let mut squad = vec![Fx::info(&players[0], date, 145, 0.6, 0)];
        for i in 0..=need as u32 {
            let p = Fx::player(100 + i, PlayerPositionType::Striker, 130, 27, 25);
            squad.push(Fx::info(&p, date, 130, 0.5, 25));
            players.push(p);
        }

        let mut loan_outs = vec![LoanOutCandidate {
            player_id: 1,
            reason: LoanOutReason::Surplus,
            status: LoanOutStatus::Identified,
            loan_fee: 0.0,
            preferred_destination: LoanDestinationPreference::Any,
            from_pathway: false,
            band_target: None,
        }];
        let mut force_list = Vec::new();
        SquadReviewPass::identify_stalled_prospects(
            &squad,
            date,
            &players,
            Fx::formation(),
            None,
            &mut loan_outs,
            &mut force_list,
            MarketCadence::is_mid_season_window_for("gb", date),
        );

        assert_eq!(
            loan_outs.iter().filter(|c| c.player_id == 1).count(),
            1,
            "an already-planned player must not be re-listed by the sweep"
        );
    }

    // ───────────────────────── false-positive guards (task 3) ─────────

    #[test]
    fn second_choice_behind_one_player_is_not_blocked() {
        // Rank 1 — only one teammate ahead (even a clearly better one) — is
        // a credible #2 / rotation path, not a stalled asset. Covers the
        // second-choice goalkeeper and the genuine rotation player.
        let mut s = Fx::blocked_prospect(); // clearly_blocked = true
        s.depth_rank = 1;
        assert_eq!(
            ProspectPathway::decide(&s),
            PathwayAction::Hold,
            "a player narrowly behind one teammate keeps a credible path"
        );
    }

    #[test]
    fn regular_last_season_idle_this_preseason_is_held() {
        // Zero apps in a not-yet-started season but a full regular campaign
        // behind him → fixture timing, not a stalled pathway.
        let mut s = Fx::blocked_prospect();
        s.is_january = false;
        s.official_appearances = 0;
        s.last_season_official_games = 28;
        assert_eq!(ProspectPathway::decide(&s), PathwayAction::Hold);
    }

    // ───────────────────────── asset-value protection (task 5) ────────

    #[test]
    fn valuable_short_contract_defers_to_renewal_before_loan() {
        // A high-ceiling prospect on a short deal must not be loaned while
        // renewal is still possible — the contract renewal manager gets the
        // first chance to protect the asset.
        let mut s = Fx::blocked_prospect();
        s.contract_months_remaining = Some(10);
        s.renewal_exhausted = false;
        assert_eq!(ProspectPathway::decide(&s), PathwayAction::Hold);
    }

    #[test]
    fn valuable_short_contract_with_exhausted_renewal_is_sold() {
        // Renewal is impossible and the deal is nearly up — loaning him
        // would run the value down to a free transfer, so sell now instead.
        let mut s = Fx::blocked_prospect();
        s.contract_months_remaining = Some(10);
        s.renewal_exhausted = true;
        assert_eq!(ProspectPathway::decide(&s), PathwayAction::Sell);
    }

    #[test]
    fn valuable_long_contract_is_loaned_safely() {
        // Plenty of contract left → no value-loss risk → loan for minutes.
        let mut s = Fx::blocked_prospect();
        s.contract_months_remaining = Some(40);
        assert!(matches!(
            ProspectPathway::decide(&s),
            PathwayAction::LoanOut(_)
        ));
    }

    // ───────────────────────── history aggregation (task 8) ───────────

    #[test]
    fn imported_appearances_without_eligible_opportunities_do_not_establish_failure() {
        let mut player = Fx::player(1, PlayerPositionType::Striker, 110, 22, 0);
        player
            .statistics_history
            .items
            .push(Fx::season_item(2024, true, 2)); // failed
        player
            .statistics_history
            .items
            .push(Fx::season_item(2025, true, 18)); // real minutes
        assert_eq!(SquadReviewPass::loan_spell_count(&player), 2);
        assert_eq!(
            SquadReviewPass::failed_loan_count(&player),
            0,
            "imported seasons have no recorded eligible omissions"
        );
    }

    #[test]
    fn season_aggregation_sums_parent_and_loan_spells() {
        // A season split between a parent spell (0 games) and a loan spell
        // (4 games) totals 4 — so it is NOT a zero season.
        let mut player = Fx::player(1, PlayerPositionType::Striker, 110, 22, 0);
        player
            .statistics_history
            .items
            .push(Fx::season_item(2025, false, 0));
        player
            .statistics_history
            .items
            .push(Fx::season_item(2025, true, 4));
        assert_eq!(
            SquadReviewPass::consecutive_zero_official_seasons(&player),
            0,
            "parent 0 + loan 4 in one season is 4 games, not a write-off"
        );
        assert_eq!(
            SquadReviewPass::last_completed_season_official_games(&player),
            4
        );
    }

    // ───────────────────────── unavailable guard (task 4) ─────────────

    #[test]
    fn sweep_skips_unavailable_non_injury_player() {
        // A suspended (non-injury) blocked prospect with no minutes must not
        // be pathway-listed — his lack of minutes is forced, not a club
        // choice.
        let date = Fx::date(2027, 1, 15);
        let need = Fx::group_min(PlayerFieldPositionGroup::Forward);

        let mut prospect = Fx::player(1, PlayerPositionType::Striker, 110, 19, 0);
        prospect.statuses.add(date, PlayerStatusType::Sus);

        let mut players = vec![prospect];
        let mut squad = vec![Fx::info(&players[0], date, 145, 0.6, 0)];
        for i in 0..=need as u32 {
            let p = Fx::player(100 + i, PlayerPositionType::Striker, 130, 27, 25);
            squad.push(Fx::info(&p, date, 130, 0.5, 25));
            players.push(p);
        }

        let mut loan_outs = Vec::new();
        let mut force_list = Vec::new();
        SquadReviewPass::identify_stalled_prospects(
            &squad,
            date,
            &players,
            Fx::formation(),
            None,
            &mut loan_outs,
            &mut force_list,
            MarketCadence::is_mid_season_window_for("gb", date),
        );

        assert!(
            !loan_outs.iter().any(|c| c.player_id == 1),
            "a suspended player must not be loan-listed for having no minutes"
        );
        assert!(!force_list.contains(&1));
    }

    // ──────────── position glut ────────────────────────────────────────

    #[test]
    fn position_glut_stages_the_worst_of_a_crowded_group() {
        let date = Fx::date(2026, 9, 5);
        let (players, squad) = Fx::crowded_midfield(date);
        assert!(
            Fx::glut(date, &players, &squad)
                .iter()
                .any(|c| c.player_id == 1 && c.reason == LoanOutReason::Surplus),
            "the worst of eleven midfielders is the glut"
        );
    }

    #[test]
    fn position_glut_leaves_a_signing_inside_his_plan_window_alone() {
        // The same man, bought three weeks ago.
        let date = Fx::date(2026, 9, 5);
        let (mut players, squad) = Fx::crowded_midfield(date);
        let signed = date - Duration::days(21);
        players[0].plan = Some(PlayerPlan::from_mandate(
            SigningMandate::new(
                MandatePurpose::Cover,
                PlayerFieldPositionGroup::Midfielder,
                25,
                signed,
                MandateAuthor::Board,
            )
            .with_money(1_000_000.0, 0.0),
            signed,
        ));
        assert!(players[0].signing_protection_active(date));
        assert!(
            Fx::glut(date, &players, &squad)
                .iter()
                .all(|c| c.player_id != 1),
            "a crowded shirt does not loan out a signing the club has not evaluated"
        );
    }

    // ──────────── core-player loan protection (the Litvinov fix) ───────

    /// Build a forward group where id 1 (CA 100) is a clear positional
    /// surplus behind four CA-120 forwards — the shape that would normally
    /// produce a `Surplus` loan candidate. Returns matching `players` +
    /// `squad` so a test can flip id 1's asset class and re-run.
    fn surplus_forward_scenario(date: NaiveDate) -> (Vec<Player>, Vec<SquadPlayerInfo>) {
        let mut players = vec![Fx::player(1, PlayerPositionType::Striker, 100, 27, 5)];
        let mut squad = vec![Fx::info(&players[0], date, 100, 0.3, 5)];
        for i in 0..4u32 {
            let p = Fx::player(100 + i, PlayerPositionType::Striker, 120, 27, 10);
            squad.push(Fx::info(&p, date, 120, 0.3, 10));
            players.push(p);
        }
        (players, squad)
    }

    fn run_loan_outs(
        squad: &[SquadPlayerInfo],
        players: &[Player],
        date: NaiveDate,
    ) -> Vec<LoanOutCandidate> {
        let mut loan_outs = Vec::new();
        SquadReviewPass::identify_loan_outs(
            &Fx::rosterless_club(),
            squad,
            &ReputationLevel::Regional,
            116,
            date,
            players,
            &mut loan_outs,
            &ClubPhilosophy::Balanced,
            Fx::formation(),
            None,
            false,
            &SquadHomeContext {
                country_id: 1,
                country_code: "en",
                continent_id: 1,
                home_leagues: &HomeLeagueTable::default(),
            },
            0.5,
        );
        loan_outs
    }

    /// Over thirty, fifteen appearances, two previous spells: prices in
    /// [`ParentWillingness`], not bars in `blocked`. Each makes a loan
    /// LESS likely and none makes it impossible — as hard bars they keep
    /// the ordinary squad-player loan of world football out of the
    /// game.
    #[test]
    fn a_thirty_one_year_old_surplus_forward_is_still_a_loan_candidate() {
        let date = Fx::date(2026, 9, 5);
        let mut players = vec![Fx::player(1, PlayerPositionType::Striker, 100, 31, 5)];
        let mut squad = vec![Fx::info(&players[0], date, 100, 0.3, 5)];
        for i in 0..4u32 {
            let p = Fx::player(100 + i, PlayerPositionType::Striker, 120, 27, 10);
            squad.push(Fx::info(&p, date, 120, 0.3, 10));
            players.push(p);
        }
        assert!(
            run_loan_outs(&squad, &players, date)
                .iter()
                .any(|c| c.player_id == 1),
            "a thirty-one-year-old squad player going out for a season is ordinary football"
        );
    }

    /// …and a man who has already been out twice. The third spell is
    /// dampened, not barred.
    #[test]
    fn a_third_spell_is_still_possible() {
        let date = Fx::date(2026, 9, 5);
        let (mut players, squad) = surplus_forward_scenario(date);
        players[0].plan = Some(PlayerPlan::from_existing(
            PlayerPlanRole::Development,
            PathwayStage::Prospect,
            PlayerFieldPositionGroup::Forward,
            21,
            date,
        ));
        if let Some(plan) = players[0].plan.as_mut() {
            plan.loans_used = 2;
        }
        assert!(
            run_loan_outs(&squad, &players, date)
                .iter()
                .any(|c| c.player_id == 1),
            "two spells behind him is a reason to be less keen, not a rule against it"
        );
    }

    #[test]
    fn surplus_forward_loaned_only_when_not_first_team_protected() {
        let date = Fx::date(2026, 9, 5);

        // Baseline: an unprotected surplus forward IS a loan candidate.
        let (players, squad) = surplus_forward_scenario(date);
        assert!(
            run_loan_outs(&squad, &players, date)
                .iter()
                .any(|c| c.player_id == 1),
            "an unprotected surplus forward should be a loan candidate"
        );

        // The Litvinov case: the very same player, classified as a core
        // player, must never be loan-listed.
        let (players, mut squad) = surplus_forward_scenario(date);
        squad[0].asset_class = SquadAssetClass::CorePlayer;
        assert!(
            !run_loan_outs(&squad, &players, date)
                .iter()
                .any(|c| c.player_id == 1),
            "a core player must never be loan-listed"
        );

        // A first-team-useful player (e.g. a FirstTeamRegular) is equally
        // protected — covering "FirstTeamRegular with low minutes".
        let (players, mut squad) = surplus_forward_scenario(date);
        squad[0].asset_class = SquadAssetClass::FirstTeamUseful;
        assert!(
            !run_loan_outs(&squad, &players, date)
                .iter()
                .any(|c| c.player_id == 1),
            "a first-team-useful player must never be loan-listed"
        );
    }

    #[test]
    fn international_duty_player_is_not_loan_listed() {
        // Even a genuinely surplus-classed player away on international duty
        // must not be loan-listed: his low minutes are a call-up artefact,
        // not a club decision.
        let date = Fx::date(2026, 9, 5);
        let (mut players, mut squad) = surplus_forward_scenario(date);
        players[0].statuses.add(date, PlayerStatusType::Int);
        squad[0].asset_class = SquadAssetClass::TrueSurplus;
        assert!(
            !run_loan_outs(&squad, &players, date)
                .iter()
                .any(|c| c.player_id == 1),
            "a player on international duty must not be loan-listed for low minutes"
        );
    }
}

#[cfg(test)]
mod goalkeeper_prospect_tests {
    //! The keeper half of the youth prospect pipeline. Emit
    //! `DevelopmentSigning` for Defender/Midfielder/Forward only and a big
    //! club never scouts a young goalkeeper, so the GK-prospect block has
    //! its own: a youth-minded club with no young keeper on its first team
    //! grooms one, and a club that already has a young keeper does not
    //! double up.
    use super::*;
    use crate::PlayerPlan;
    use crate::academy::ClubAcademy;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::process::{DepartedPlayer, DepartureKind};
    use crate::club::staff::perception::AbilityEstimator;
    use crate::context::HomeLeagueTable;
    use crate::shared::fullname::FullName;
    use crate::shared::{Currency, CurrencyValue, Location};
    use crate::transfers::pipeline::RecruitmentHorizon;
    use crate::transfers::pipeline::{TransferNeedPriority, TransferNeedReason};
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, MatchTacticType, PersonAttributes,
        PlayerAttributes, PlayerClubContract, PlayerCollection, PlayerPosition, PlayerPositions,
        PlayerSkills, StaffCollection, Tactics, TeamBuilder, TeamCollection, TeamReputation,
        TeamType, TrainingSchedule,
    };
    use chrono::{NaiveDate, NaiveTime};

    use crate::club::player::statistics::TestDisplay;

    struct GkFx;

    impl GkFx {
        fn date() -> NaiveDate {
            // September — outside the January loan-out branches; pure
            // request-generation context.
            NaiveDate::from_ymd_opt(2026, 9, 1).unwrap()
        }

        fn player(id: u32, pos: PlayerPositionType, ca: u8, age: i32) -> Player {
            let attrs = PlayerAttributes {
                current_ability: ca,
                potential_ability: ca.saturating_add(30),
                condition: 10_000,
                ..Default::default()
            };
            let contract =
                PlayerClubContract::new(20_000, NaiveDate::from_ymd_opt(2030, 6, 30).unwrap());
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("G".into(), format!("P{id}")))
                .birth_date(NaiveDate::from_ymd_opt(2026 - age, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: pos,
                        level: 18,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(contract))
                .build()
                .unwrap();
            TestDisplay::at_level(&mut player, Self::date(), ca);
            player
        }

        /// A well-stocked Continental main team (→ Balanced philosophy, so
        /// `wants_youth` is true). Two senior keepers, no young keeper. Each
        /// outfield group carries two 19-year-olds so the OUTFIELD youth
        /// pipeline is already satisfied and consumes no budget, and the
        /// midfield sits one body below its depth requirement so a single
        /// cheap `DepthCover` need seeds `budget_per_need`. No GK need is
        /// produced by the earlier steps, so the new GK-prospect block is the
        /// only thing that can emit the keeper request. CA 185 keeps every
        /// group comfortably above the tier baseline (no QualityUpgrade).
        fn continental_club() -> Club {
            const SENIOR: u8 = 185;
            const YOUNG: u8 = 140;
            let mut players = vec![
                // 2 senior keepers, age 28 → not "young" (youth_age_max = 21).
                Self::player(1, PlayerPositionType::Goalkeeper, SENIOR, 28),
                Self::player(2, PlayerPositionType::Goalkeeper, SENIOR, 28),
            ];
            // DEF: 4 senior + 2 young = 6 (== depth req 6 → no need).
            for i in 0..4u32 {
                players.push(Self::player(
                    10 + i,
                    PlayerPositionType::DefenderCenter,
                    SENIOR,
                    27,
                ));
            }
            players.push(Self::player(
                20,
                PlayerPositionType::DefenderCenter,
                YOUNG,
                19,
            ));
            players.push(Self::player(
                21,
                PlayerPositionType::DefenderCenter,
                YOUNG,
                19,
            ));
            // MID: 2 senior + 2 young = 4 (< depth req 5 → DepthCover seed).
            players.push(Self::player(
                30,
                PlayerPositionType::MidfielderCenter,
                SENIOR,
                27,
            ));
            players.push(Self::player(
                31,
                PlayerPositionType::MidfielderCenter,
                SENIOR,
                27,
            ));
            players.push(Self::player(
                32,
                PlayerPositionType::MidfielderCenter,
                YOUNG,
                19,
            ));
            players.push(Self::player(
                33,
                PlayerPositionType::MidfielderCenter,
                YOUNG,
                19,
            ));
            // FWD: 1 senior + 2 young = 3 (== depth req 3 → no need).
            players.push(Self::player(40, PlayerPositionType::Striker, SENIOR, 27));
            players.push(Self::player(41, PlayerPositionType::Striker, YOUNG, 19));
            players.push(Self::player(42, PlayerPositionType::Striker, YOUNG, 19));

            let main = TeamBuilder::new()
                .id(10)
                .league_id(Some(1))
                .club_id(100)
                .name("Main".into())
                .slug("main".into())
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                // home·0.2 + national·0.3 + world·0.5 = 0.70 → Continental.
                .reputation(TeamReputation::new(7000, 7000, 7000))
                .tactics(Some(Tactics::new(MatchTacticType::T442)))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap();

            Club::new(
                100,
                "Continental FC".to_string(),
                Location::new(1),
                ClubFinances::new(100_000_000, Vec::new()),
                ClubAcademy::new(10),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![main]),
                ClubFacilities::default(),
            )
        }

        fn gk_development_request(eval: &SquadEvaluation) -> Option<&TransferRequest> {
            eval.requests.iter().find(|r| {
                r.reason == TransferNeedReason::DevelopmentSigning
                    && r.position.position_group() == PlayerFieldPositionGroup::Goalkeeper
            })
        }

        fn gk_succession_request(eval: &SquadEvaluation) -> Option<&TransferRequest> {
            eval.requests.iter().find(|r| {
                r.reason == TransferNeedReason::SuccessionPlanning
                    && r.position.position_group() == PlayerFieldPositionGroup::Goalkeeper
            })
        }
    }

    #[test]
    fn youth_coach_requests_an_outside_keeper_only_after_checking_his_own_academy() {
        use crate::PlayerSquadStatus;
        use crate::transfers::pipeline::TransferRequestSource;
        use crate::transfers::tests::kit::TestTeam;
        use crate::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};
        let date = GkFx::date();
        let mut club = GkFx::continental_club();
        let mut youth = TestTeam::new(19).team_type(TeamType::U19).build();
        let mut coach = StaffStub::build();
        coach.id = 900;
        coach.contract = Some(StaffClubContract::new(
            20_000,
            date + chrono::Duration::days(365),
            StaffPosition::Manager,
            StaffStatus::Active,
        ));
        youth.staffs.push(coach);
        club.teams.teams.insert(0, youth);
        let eval = SaleFx::review(&club, date);
        let request = GkFx::gk_development_request(&eval).expect("keeper search");
        assert!(matches!(
            request.source,
            TransferRequestSource::YouthTeam {
                team: 19,
                coach: 900,
                max_age: 19
            }
        ));
        assert_eq!(
            request.promised_status,
            PlayerSquadStatus::HotProspectForTheFuture
        );
        assert!(request.supports_development(17, 70, 120, 1.0, true));
        assert!(!request.supports_development(20, 70, 120, 6.0, true));
        club.academy
            .players
            .add(GkFx::player(904, PlayerPositionType::Goalkeeper, 80, 17));
        assert!(SaleFx::review(&club, date).requests.iter().all(|r|
            r.youth_team() != Some(19) || r.position != PlayerPositionType::Goalkeeper));
    }

    /// A club whose second keeper is far below its first is told by its
    /// goalkeeping department that nobody could go in if the number one
    /// were injured, and the next recruitment review opens a search for a
    /// keeper of deputy standard. Two keepers on the books, so nothing but
    /// the department's word asks for one.
    #[test]
    fn the_departments_advice_opens_a_search_for_a_deputy() {
        use crate::club::staff::goalkeeping::KeeperAdvice;
        use crate::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};

        let mut club = GkFx::continental_club();
        let main = &mut club.teams.teams[0];
        // The fixture's players have nothing a coach can see; give the two
        // keepers levels forty apart.
        for keeper in main.players.players.iter_mut().filter(|p| p.id <= 2) {
            let level = if keeper.id == 1 { 150 } else { 110 };
            TestDisplay::at_level(keeper, GkFx::date(), level);
        }
        let mut manager = StaffStub::build();
        manager.id = 800;
        manager.contract = Some(StaffClubContract::new(
            80_000,
            NaiveDate::from_ymd_opt(2029, 6, 1).unwrap(),
            StaffPosition::Manager,
            StaffStatus::Active,
        ));
        main.staffs = StaffCollection::new(vec![manager]);

        club.review_goalkeeping_department(GkFx::date());
        let plan = club
            .keeper_plan()
            .expect("the department has reviewed the room");
        assert!(plan.wants(KeeperAdvice::SignACredibleDeputy));
        let number_one = plan
            .recruitment_advice()
            .find(|r| r.advice == KeeperAdvice::SignACredibleDeputy)
            .and_then(|r| r.reference_level)
            .expect("the advice says what a deputy is measured against");
        assert!(number_one > 100, "the number one reads as {number_one}");

        let eval = SquadReviewPass::evaluate_single_club(
            None,
            &club,
            GkFx::date(),
            None,
            false,
            &SquadHomeContext {
                country_id: 1,
                country_code: "en",
                continent_id: 1,
                home_leagues: &HomeLeagueTable::default(),
            },
        );
        let keeper_searches: Vec<&TransferRequest> = eval
            .requests
            .iter()
            .filter(|r| r.position.position_group() == PlayerFieldPositionGroup::Goalkeeper)
            .collect();
        assert_eq!(
            keeper_searches.len(),
            1,
            "one keeper search: {:?}",
            eval.requests
        );
        let search = keeper_searches[0];
        assert_eq!(search.reason, TransferNeedReason::DepthCover);
        assert_eq!(search.ideal_ability, number_one - 8, "of deputy standard");
        assert_eq!(search.min_ability, number_one - 22);
    }

    // ── A departure opens a vacancy the same day ──────────────

    struct SaleFx;

    impl SaleFx {
        const STRIKER: u32 = 40;
        const HEIR: u32 = 41;

        /// A Tuesday inside the summer window.
        fn tuesday() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 8, 4).unwrap()
        }

        fn window() -> Option<(NaiveDate, NaiveDate)> {
            Some((
                NaiveDate::from_ymd_opt(2026, 6, 15).unwrap(),
                NaiveDate::from_ymd_opt(2026, 8, 31).unwrap(),
            ))
        }

        /// The fixture club as its coach sees it, with his plan drawn.
        /// `heir_level` is what the staff see in the young striker.
        fn club(heir_level: u8) -> Club {
            let mut club = GkFx::continental_club();
            let main = &mut club.teams.teams[0];
            // The seller plays two forwards. Document a distinct player for each other shirt.
            let tactics = Tactics::new(MatchTacticType::T442);
            for (id, &shirt) in [1, 10, 11, 12, 13, 30, 31, 32, 33, 40, 42]
                .iter()
                .zip(tactics.positions())
            {
                main.players.find_mut(*id).unwrap().positions.positions[0].position = shirt;
            }
            main.players
                .find_mut(Self::HEIR)
                .unwrap()
                .positions
                .positions[0]
                .position = tactics.positions()[9];
            main.tactics = Some(tactics);
            for player in main.players.players.iter_mut() {
                let level = if player.id == Self::HEIR {
                    heir_level
                } else if player.id == Self::STRIKER {
                    160
                } else {
                    player.player_attributes.current_ability
                };
                player.statistics = Default::default();
                TestDisplay::at_level(player, Self::tuesday(), level);
            }
            main.revise_coach_squad_plan(Self::tuesday(), None);
            // Money of its own beside whatever a sale brings in.
            club.finance.transfer_budget = Some(CurrencyValue::new(30_000_000.0, Currency::Usd));
            club
        }

        fn sell(club: &mut Club, player_id: u32, fee: f64) -> DepartedPlayer {
            let departed =
                DepartedPlayer::read(club, player_id, DepartureKind::Sold, Self::tuesday())
                    .unwrap()
                    .for_fee(fee)
                    .with_window(Self::window().map(|(_, closes)| closes));
            club.teams.teams[0].players.take_player(&player_id);
            club.on_player_departed(&departed);
            departed
        }

        fn review(club: &Club, on: NaiveDate) -> SquadEvaluation {
            SquadReviewPass::evaluate_single_club(
                None,
                club,
                on,
                Self::window(),
                false,
                &SquadHomeContext {
                    country_id: 1,
                    country_code: "en",
                    continent_id: 1,
                    home_leagues: &HomeLeagueTable::default(),
                },
            )
        }

        fn replacements(eval: &SquadEvaluation) -> Vec<&TransferRequest> {
            eval.requests
                .iter()
                .filter(|r| r.reason == TransferNeedReason::Replacement)
                .collect()
        }
    }

    #[test]
    fn the_desk_keeps_names_behind_a_starter_it_may_lose_and_none_behind_a_settled_one() {
        let mut club = SaleFx::club(140);
        let settled = SaleFx::review(&club, SaleFx::tuesday());
        assert!(
            settled.brief.as_ref().unwrap().behind.is_empty(),
            "long contracts, no suitors, nobody asking to go"
        );

        // Six months left on the striker's deal.
        let striker = club.teams.teams[0]
            .players
            .players
            .iter_mut()
            .find(|p| p.id == SaleFx::STRIKER)
            .unwrap();
        striker.contract.as_mut().unwrap().expiration =
            NaiveDate::from_ymd_opt(2027, 2, 1).unwrap();
        let level = club.teams.teams[0]
            .players
            .find(SaleFx::STRIKER)
            .map(AbilityEstimator::observable_level)
            .unwrap();
        let eval = SaleFx::review(&club, SaleFx::tuesday());
        let behind = &eval.brief.as_ref().unwrap().behind;
        assert_eq!(behind.len(), 1, "one scout's worth of files");
        let slot = &behind[0];
        assert_eq!(slot.incumbent.map(|i| i.player_id), Some(SaleFx::STRIKER));
        assert!(slot.group == PlayerFieldPositionGroup::Forward);
        assert!(slot.fee_reach > 0.0, "the fee he would bring is the money");
        assert!(
            (slot.incumbent_level as i16 + slot.min_gain) >= level as i16 - 10,
            "judged against the starter himself"
        );
        assert!(
            eval.requests
                .iter()
                .all(|r| r.reason != TransferNeedReason::Replacement),
            "a watch, not a search"
        );
    }

    #[test]
    fn a_future_sale_waits_for_the_run_in_and_a_transfer_request_reopens_it() {
        use crate::club::player::OwnershipObjective;
        let date = SaleFx::tuesday();
        let mut club = SaleFx::club(140);
        let id = SaleFx::STRIKER;
        let p = club.teams.main_mut().unwrap().players.find_mut(id).unwrap();
        p.reconcile_ownership(club.id, date);
        let plan = p.plan.as_mut().unwrap();
        plan.intention.objective = OwnershipObjective::Sell;
        plan.intention.horizon = date + chrono::Duration::days(120);
        let held = SaleFx::review(&club, date);
        assert!(held.sell_list.iter().all(|e| e.player_id != id));
        SquadReviewPass::apply_forced_transfer_list(&mut club, date, vec![id, SaleFx::HEIR]);
        let main = club.teams.main_mut().unwrap();
        assert!(
            !main
                .players
                .find(id)
                .unwrap()
                .statuses
                .has(PlayerStatusType::Lst)
        );
        assert!(
            main.players
                .find(SaleFx::HEIR)
                .unwrap()
                .statuses
                .has(PlayerStatusType::Lst)
        );
        main.players
            .find_mut(id)
            .unwrap()
            .statuses
            .add(date, PlayerStatusType::Req);
        SquadReviewPass::apply_forced_transfer_list(&mut club, date, vec![id]);
        assert!(
            club.teams
                .main()
                .unwrap()
                .players
                .find(id)
                .unwrap()
                .statuses
                .has(PlayerStatusType::Lst)
        );
    }

    #[test]
    fn two_handover_requests_cannot_both_close_on_the_same_deputy() {
        let date = SaleFx::tuesday();
        let mut club = SaleFx::club(174);
        let main = club.teams.main().unwrap();
        let jobs = [SaleFx::STRIKER, 42]
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
                let p = main.players.find(id).unwrap();
                TransferRequest::new(
                    901 + i as u32,
                    p.position(),
                    TransferNeedPriority::Important,
                    TransferNeedReason::SuccessionPlanning,
                    135,
                    150,
                    1_000_000.0,
                )
                .for_handover(p, main, date)
            })
            .collect::<Vec<_>>();
        let pending = handover::HandoverReview::reconcile(&mut club, jobs, date);
        assert_eq!(pending.len(), 1);
    }

    #[test]
    fn window_reset_restores_distinct_handover_jobs_without_the_old_target() {
        let date = SaleFx::tuesday();
        let mut club = SaleFx::club(140);
        let main = club.teams.main().unwrap();
        let job = |id, incumbent| {
            let p = main.players.find(incumbent).unwrap();
            TransferRequest::new(
                id,
                p.position(),
                TransferNeedPriority::Important,
                TransferNeedReason::SuccessionPlanning,
                150,
                195,
                1_000_000.0,
            )
            .for_handover(p, main, date)
        };
        let first = job(881, SaleFx::STRIKER);
        let second = job(882, 42);
        assert!(!first.same_job(&second));
        let apply = |club: &mut Club, reset| {
            let mut evaluation = SaleFx::review(club, date);
            evaluation.requests = vec![first.clone(), second.clone()];
            SquadReviewPass::apply_plan_evaluation(club, date, reset, evaluation);
        };
        apply(&mut club, false);
        club.transfer_plan.transfer_requests[0].named_target = Some(999);
        apply(&mut club, false);
        assert_eq!(club.transfer_plan.transfer_requests.len(), 2);
        apply(&mut club, true);
        let requests = &club.transfer_plan.transfer_requests;
        assert_eq!(requests.len(), 2);
        assert!(requests.iter().all(|r| r.named_target.is_none()));
        for original in [first, second] {
            assert!(requests.iter().any(|r| r.same_job(&original)));
        }
    }

    #[test]
    fn a_striker_sold_on_tuesday_has_a_search_open_on_wednesday() {
        let mut club = SaleFx::club(140);
        let departed = SaleFx::sell(&mut club, SaleFx::STRIKER, 40_000_000.0);
        assert!(departed.first_choice);
        assert!(
            club.transfer_plan.has_unread_vacancy(),
            "recorded on the day"
        );

        let eval = SaleFx::review(&club, SaleFx::tuesday() + chrono::Duration::days(1));
        let searches = SaleFx::replacements(&eval);
        assert_eq!(searches.len(), 1, "{:?}", eval.requests);
        let search = searches[0];
        assert_eq!(search.position, departed.shirt);
        assert_eq!(
            search.ideal_ability, departed.level,
            "measured from the man who left"
        );
        assert_eq!(
            search.budget_allocation,
            40_000_000.0 * ClubFinances::reinvest_share_for(&club.philosophy),
            "the share of his fee the club recycled"
        );
        assert_eq!(
            eval.vacancies,
            vec![(SaleFx::STRIKER, VacancyOutcome::Search)]
        );
    }

    #[test]
    fn an_heir_seen_at_his_level_closes_the_vacancy_and_frees_its_money() {
        let mut club = SaleFx::club(180);
        let departed = SaleFx::sell(&mut club, SaleFx::STRIKER, 40_000_000.0);
        let eval = SaleFx::review(&club, SaleFx::tuesday() + chrono::Duration::days(1));
        assert!(
            SaleFx::replacements(&eval).is_empty(),
            "departed={departed:?} holder={:?}",
            club.shirt_holder(&departed, SaleFx::tuesday())
        );
        assert_eq!(
            eval.vacancies,
            vec![(SaleFx::STRIKER, VacancyOutcome::HeldFromWithin)]
        );

        for (player_id, outcome) in eval.vacancies {
            club.transfer_plan.on_vacancy_reviewed(player_id, outcome);
        }
        assert!(
            club.transfer_plan.vacancies.is_empty(),
            "and nothing held back for it"
        );
    }

    #[test]
    fn a_fourth_choice_defender_who_leaves_opens_no_replacement_search() {
        let mut club = SaleFx::club(140);
        let departed = SaleFx::sell(&mut club, 21, 1_000_000.0);
        assert!(departed.importance() < 0.3, "{}", departed.importance());
        let eval = SaleFx::review(&club, SaleFx::tuesday() + chrono::Duration::days(1));
        assert!(SaleFx::replacements(&eval).is_empty());
        assert!(
            eval.vacancies
                .iter()
                .all(|(id, outcome)| *id == 21 && outcome.closes())
        );
    }

    #[test]
    fn a_cover_search_for_the_shirt_becomes_the_replacement_search() {
        let mut club = SaleFx::club(140);
        let departed = SaleFx::sell(&mut club, SaleFx::STRIKER, 40_000_000.0);
        let plan = &mut club.transfer_plan;
        plan.transfer_requests.push(TransferRequest::new(
            7,
            departed.shirt,
            TransferNeedPriority::Optional,
            TransferNeedReason::DepthCover,
            100,
            120,
            2_000_000.0,
        ));

        let eval = SaleFx::review(&club, SaleFx::tuesday() + chrono::Duration::days(1));
        let replacement = SaleFx::replacements(&eval)[0].clone();
        let plan = &mut club.transfer_plan;
        plan.open_replacement_search(replacement);

        assert_eq!(
            plan.transfer_requests.len(),
            1,
            "the older search is not kept beside it"
        );
        let search = &plan.transfer_requests[0];
        assert_eq!(search.id, 7);
        assert_eq!(search.reason, TransferNeedReason::Replacement);
        assert_eq!(search.ideal_ability, departed.level);
        assert_eq!(search.budget_allocation, 20_000_000.0);
        assert!(search.urgency > 0.0);
    }

    #[test]
    fn a_vacancy_the_window_did_not_answer_is_carried_into_the_next_with_its_money() {
        let mut club = SaleFx::club(140);
        SaleFx::sell(&mut club, SaleFx::STRIKER, 40_000_000.0);
        club.transfer_plan
            .on_vacancy_reviewed(SaleFx::STRIKER, VacancyOutcome::Search);
        club.transfer_plan.reset_for_window();

        assert_eq!(club.transfer_plan.vacancies.len(), 1);
        assert_eq!(club.transfer_plan.vacancies[0].reserve, 20_000_000.0);
        assert!(!club.transfer_plan.has_unread_vacancy());
        let january = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let eval = SaleFx::review(&club, january);
        assert_eq!(
            SaleFx::replacements(&eval).len(),
            1,
            "raised again when the next one opens"
        );
    }

    /// The Juventus case: a club whose number one is deep into his
    /// thirties, with nobody behind him but same-age deputies, must be
    /// shopping for a successor.
    ///
    /// Keeper succession never once ran before. The audit required the
    /// incumbent's ability to clear the squad's top-eleven average, and
    /// keepers score below outfield players on the unified ability scale
    /// by construction — so every club's number one was silently skipped
    /// and the search was never even considered.
    #[test]
    fn ageing_number_one_triggers_keeper_succession() {
        let mut club = GkFx::continental_club();
        {
            let team = &mut club.teams.teams[0];
            team.players.players.retain(|p| p.id != 1 && p.id != 2);
            // A 38-year-old first choice and a same-age deputy.
            team.players
                .add(GkFx::player(1, PlayerPositionType::Goalkeeper, 185, 38));
            team.players
                .add(GkFx::player(2, PlayerPositionType::Goalkeeper, 175, 37));
        }

        let eval = SquadReviewPass::evaluate_single_club(
            None,
            &club,
            GkFx::date(),
            None,
            false,
            &SquadHomeContext {
                country_id: 1,
                country_code: "en",
                continent_id: 1,
                home_leagues: &HomeLeagueTable::default(),
            },
        );
        let succession = GkFx::gk_succession_request(&eval);
        assert!(
            succession.is_some(),
            "a 38-year-old number one with no heir must start a succession search; got: {:?}",
            eval.requests
                .iter()
                .map(|r| (r.position, r.reason.clone()))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            succession.unwrap().priority,
            TransferNeedPriority::Critical,
            "a season from the end with nobody behind him is as urgent as succession gets"
        );
    }

    /// …and it stands down once a real heir is in the building.
    #[test]
    fn a_young_heir_stands_the_succession_search_down() {
        let mut club = GkFx::continental_club();
        {
            let team = &mut club.teams.teams[0];
            team.players.players.retain(|p| p.id != 1 && p.id != 2);
            team.players
                .add(GkFx::player(1, PlayerPositionType::Goalkeeper, 185, 38));
            // A 21-year-old the scouts rate: PA is stamped at ca + 30.
            team.players
                .add(GkFx::player(2, PlayerPositionType::Goalkeeper, 180, 21));
        }

        let eval = SquadReviewPass::evaluate_single_club(
            None,
            &club,
            GkFx::date(),
            None,
            false,
            &SquadHomeContext {
                country_id: 1,
                country_code: "en",
                continent_id: 1,
                home_leagues: &HomeLeagueTable::default(),
            },
        );
        assert!(
            GkFx::gk_succession_request(&eval).is_none(),
            "don't shop for what the academy already delivered"
        );
    }

    #[test]
    fn funded_prospect_and_senior_search_share_a_position_but_need_two_places() {
        use crate::transfers::tests::kit::{TestClub, TestCountry};
        let date = GkFx::date();
        let mut contender = GkFx::continental_club();
        contender.philosophy = ClubPhilosophy::SignToCompete;
        contender
            .teams
            .main_mut()
            .unwrap()
            .players
            .players
            .retain(|p| p.id > 2);
        let mut borrower = TestClub::new(200).balance(20_000_000).build();
        borrower.finance.wage_budget = Some(CurrencyValue::new(5_000_000.0, Currency::Usd));
        let mut country = TestCountry::new(1).clubs(vec![contender, borrower]).build();
        let review = |country: &crate::Country| {
            SquadReviewPass::evaluate_single_club(
                Some(country),
                &country.clubs[0],
                date,
                None,
                false,
                &SquadHomeContext {
                    country_id: 1,
                    country_code: "en",
                    continent_id: 1,
                    home_leagues: &HomeLeagueTable::default(),
                },
            )
        };
        let requests = |eval: &SquadEvaluation| {
            let searches: Vec<_> = eval
                .requests
                .iter()
                .filter(|r| {
                    r.position.position_group() == PlayerFieldPositionGroup::Goalkeeper
                        && r.budget_allocation > 0.0
                })
                .collect();
            (
                searches
                    .iter()
                    .filter(|r| r.horizon() == RecruitmentHorizon::Immediate)
                    .count(),
                searches
                    .iter()
                    .filter(|r| r.reason == TransferNeedReason::DevelopmentSigning)
                    .count(),
            )
        };
        let eval = review(&country);
        assert_eq!(requests(&eval), (1, 1));
        country.clubs.pop();
        let plan = &mut country.clubs[0].transfer_plan;
        plan.initialized = true;
        use crate::transfers::scouting::recruitment::{
            ScoutMonitoringSource, ScoutPlayerMonitoring,
        };
        plan.scout_monitoring.push(ScoutPlayerMonitoring::new(
            1,
            21,
            8888,
            ScoutMonitoringSource::TransferRequest,
            date,
        ));
        let eval = review(&country);
        assert_eq!(requests(&eval), (1, 0));
        SquadReviewPass::apply_evaluation(&mut country, date, false, eval);
        assert_eq!(
            country.clubs[0]
                .transfer_plan
                .monitorings_for_player(8888)
                .len(),
            1
        );
    }

    #[test]
    fn youth_minded_club_signs_a_goalkeeper_prospect() {
        use crate::transfers::tests::kit::{TestClub, TestCountry};
        let mut club = GkFx::continental_club();
        // The second keeper is a credible deputy who leaves a development place on the depth chart.
        let deputy = club.teams.main_mut().unwrap().players.find_mut(2).unwrap();
        TestDisplay::at_level(deputy, GkFx::date(), 112);
        // Precondition: a prospect-developing tier (Continental → Balanced).
        assert_eq!(
            club.teams.teams[0].reputation.level(),
            ReputationLevel::Continental
        );

        let borrower = TestClub::new(200).balance(20_000_000).build();
        let country = TestCountry::new(1).clubs(vec![club, borrower]).build();
        let eval = SquadReviewPass::evaluate_single_club(
            Some(&country),
            &country.clubs[0],
            GkFx::date(),
            None,
            false,
            &SquadHomeContext {
                country_id: 1,
                country_code: "en",
                continent_id: 1,
                home_leagues: &HomeLeagueTable::default(),
            },
        );

        let gk = GkFx::gk_development_request(&eval);
        assert!(
            gk.is_some(),
            "a youth-minded club with no young keeper must now generate a GK \
             DevelopmentSigning request; got: {:?}",
            eval.requests
                .iter()
                .map(|r| (r.position, r.reason.clone()))
                .collect::<Vec<_>>()
        );
        // It must use the raw-prospect age band, not a ready-made keeper.
        assert!(
            gk.unwrap().preferred_age_max <= 21,
            "a GK development signing should target teenagers / early-20s"
        );
    }

    #[test]
    fn club_with_a_young_keeper_does_not_double_up() {
        // Swap a senior keeper for a 19-year-old: the first team already has a
        // young keeper in the pipeline, so no GK prospect should be signed.
        let mut club = GkFx::continental_club();
        {
            let team = &mut club.teams.teams[0];
            team.players.players.retain(|p| p.id != 2);
            let mut graduate = GkFx::player(2, PlayerPositionType::Goalkeeper, 140, 19);
            graduate.plan = Some(PlayerPlan::from_graduation(
                PlayerFieldPositionGroup::Goalkeeper,
                GkFx::date(),
            ));
            team.players.add(graduate);
        }

        let eval = SquadReviewPass::evaluate_single_club(
            None,
            &club,
            GkFx::date(),
            None,
            false,
            &SquadHomeContext {
                country_id: 1,
                country_code: "en",
                continent_id: 1,
                home_leagues: &HomeLeagueTable::default(),
            },
        );
        assert!(
            GkFx::gk_development_request(&eval).is_none(),
            "a club that already has a young keeper must not sign another keeper prospect"
        );
    }
}

#[cfg(test)]
mod investment_appetite_tests {
    //! Whether a club shops for a player it does not need — the motive that
    //! did not exist. Every buying need the evaluator raised was a form of
    //! patching, so a squad with no hole raised nothing, and a club with no
    //! request never scouted, never shortlisted and never bid.

    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::finance::ClubFinancialBalance;
    use crate::shared::Location;
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, MatchTacticType, PlayerCollection,
        StaffCollection, Tactics, TeamBuilder, TeamCollection, TeamReputation, TeamType,
        TrainingSchedule,
    };
    use chrono::NaiveTime;
    use std::slice::from_ref;

    struct AppetiteFx;

    impl AppetiteFx {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 9, 1).unwrap()
        }

        /// A club with a full year of income on the books, a given balance
        /// and a given reputation. Wages are zero (an empty roster), so
        /// `idle_cash` is exactly the balance and the cash axis is the only
        /// thing under test.
        fn club(reputation: u16, balance: i64, annual_income: i64) -> Club {
            let main = TeamBuilder::new()
                .id(10)
                .league_id(Some(1))
                .club_id(100)
                .name("Main".into())
                .slug("main".into())
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(Vec::new()))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(reputation, reputation, reputation))
                .tactics(Some(Tactics::new(MatchTacticType::T442)))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap();

            let mut finance = ClubFinances::new(balance, Vec::new());
            // Twelve closed months, so `estimated_annual_income` is the
            // plain sum rather than an annualised guess.
            for month in 1..=12u32 {
                let mut snap = ClubFinancialBalance::new(balance);
                snap.income = annual_income / 12;
                finance
                    .history
                    .add(NaiveDate::from_ymd_opt(2026, month, 1).unwrap(), snap);
            }

            Club::new(
                100,
                "Test FC".to_string(),
                Location::new(1),
                finance,
                ClubAcademy::new(10),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![main]),
                ClubFacilities::default(),
            )
        }

        fn rep_score(club: &Club) -> f32 {
            club.teams
                .main()
                .map(|t| t.reputation.overall_score())
                .unwrap_or(0.0)
        }
    }

    #[test]
    fn monitored_starter_at_twenty_eight_is_weighed_against_service_and_price() {
        use crate::transfers::pipeline::KnownPlayerMemory;
        use crate::transfers::scouting::{ScoutMonitoringSource, ScoutPlayerMonitoring};
        let date = AppetiteFx::date();
        let mut club = AppetiteFx::club(8500, 20_000_000, 30_000_000);
        let pos = PlayerPositionType::Goalkeeper;
        club.transfer_plan
            .scout_monitoring
            .push(ScoutPlayerMonitoring::new(
                1,
                1,
                50,
                ScoutMonitoringSource::TransferRequest,
                date,
            ));
        let mut watched = KnownPlayerMemory {
            evidence: None,
            player_id: 50,
            last_known_club_id: 3,
            last_known_country_id: 1,
            position: pos,
            position_group: pos.position_group(),
            age: 27,
            assessed_ability: 126,
            assessed_potential: 133,
            confidence: 0.9,
            estimated_fee: 500_000.0,
            last_seen: date,
            official_appearances_seen: 12,
            friendly_appearances_seen: 0,
        };
        let incumbent = SquadPlayerInfo {
            player_id: 5,
            primary_position: pos,
            current_ability: 116,
            observed_ability: 116,
            estimated_potential: 120,
            potential_confidence: 0.8,
            age: 30,
            position_levels: Default::default(),
            appearances: 14,
            official_appearances: 14,
            is_injured: false,
            recovery_days: 0,
            injury_days: 0,
            asset_class: SquadAssetClass::UnknownNeedsEvaluation,
            contract_months_remaining: Some(26),
        };
        for age in [27, 28] {
            watched.age = age;
            club.transfer_plan.remember_known_player(watched.clone());
            assert_eq!(
                InvestmentWatch::build(&club, from_ref(&incumbent), date)
                    .targets()
                    .len(),
                1
            );
        }
        watched.estimated_fee = 80_000_000.0;
        club.transfer_plan.known_players.clear();
        club.transfer_plan.remember_known_player(watched);
        assert!(
            InvestmentWatch::build(&club, &[incumbent], date)
                .targets()
                .is_empty()
        );
    }

    #[test]
    fn a_giant_sitting_on_years_of_income_shops_for_improvement() {
        // Manchester City's shape: ~$1.8bn in the bank against ~$600M of
        // income. This club watched one of the best midfielders in the
        // world play seven seasons in Turkey and never called.
        let club = AppetiteFx::club(9_500, 1_839_000_000, 600_000_000);
        let appetite =
            InvestmentAppetite::of(&club, AppetiteFx::rep_score(&club), AppetiteFx::date());
        assert!(appetite.is_active());
        assert!(appetite.score > 0.5, "score {}", appetite.score);
    }

    #[test]
    fn a_club_whose_cash_is_spoken_for_barely_does() {
        // Same reputation, no reserves: it can still be improved, but the
        // money for a player it does not need is not there.
        let club = AppetiteFx::club(9_500, 0, 600_000_000);
        let appetite =
            InvestmentAppetite::of(&club, AppetiteFx::rep_score(&club), AppetiteFx::date());
        assert!(
            appetite.score < 0.45,
            "a break-even giant must not shop like a cash-rich one: {}",
            appetite.score
        );
    }

    #[test]
    fn a_small_club_never_shops_for_players_it_does_not_need() {
        // Below the reputation floor there is no discretionary market at
        // all, however the balance sheet looks.
        let club = AppetiteFx::club(2_000, 500_000_000, 10_000_000);
        let appetite =
            InvestmentAppetite::of(&club, AppetiteFx::rep_score(&club), AppetiteFx::date());
        assert!(!appetite.is_active(), "score {}", appetite.score);
    }

    #[test]
    fn a_world_with_no_revenue_history_yet_produces_no_appetite() {
        // A freshly generated club has no income on record. A missing
        // denominator must never read as infinite wealth.
        let club = AppetiteFx::club(9_500, 1_000_000_000, 0);
        let appetite =
            InvestmentAppetite::of(&club, AppetiteFx::rep_score(&club), AppetiteFx::date());
        assert!(!appetite.is_active(), "score {}", appetite.score);
    }

    #[test]
    fn a_bolder_chairman_shops_harder_than_a_cautious_one() {
        let mut bold = AppetiteFx::club(9_000, 800_000_000, 400_000_000);
        bold.board.chairman.ambition = ChairmanAmbition::Reckless;
        let mut cautious = AppetiteFx::club(9_000, 800_000_000, 400_000_000);
        cautious.board.chairman.ambition = ChairmanAmbition::Conservative;

        let bold_score =
            InvestmentAppetite::of(&bold, AppetiteFx::rep_score(&bold), AppetiteFx::date()).score;
        let cautious_score = InvestmentAppetite::of(
            &cautious,
            AppetiteFx::rep_score(&cautious),
            AppetiteFx::date(),
        )
        .score;
        assert!(
            bold_score > cautious_score,
            "{bold_score} !> {cautious_score}"
        );
    }
}
