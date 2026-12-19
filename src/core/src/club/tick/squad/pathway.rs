//! The club's development pathway, player by player.
//!
//! Every other squad pass in this folder answers a question about one
//! moment — is he surplus today, is he idle today, is the keeper room
//! balanced today. None of them holds an intention, so a club could send
//! the same boy out three seasons running and never once ask what the
//! loans were FOR, and a returnee's spell was read by the news desk and by
//! nobody who decides anything.
//!
//! [`PathwayReview`] is that intention. One monthly pass sets a
//! [`PathwayStage`] on every contracted player and a date it is looked at
//! again; [`Club::on_loanee_returned`] is the other entry point, because a
//! spell ending is a decision point whatever the calendar says. The stages
//! are read downstream as a factor — the loan agreement's parent
//! willingness, the asset ledger's sale motive, the squad page — never as
//! a gate.
//!
//! Cadence: monthly, with `on_window_closed` and the mandate hooks on demand.
//! Inputs: plan, playing evidence and the club brief. Decisions: stage
//! revisions, loan staging and shirt promotion. Application belongs to the
//! pathway methods (`on_pathway_loan_staged*`, `promote_into_the_shirt`,
//! `demote_to_reserve`).

use super::ownership::FootballReview;
use super::returning::ReturnMarket;
use crate::club::board::ClubBoard;
use crate::club::player::PlayerUsage;
use crate::club::player::model::placement::{LoanAssessment, LoanRoute};
use crate::club::player::squad::intention::IntentionEvidence;
use crate::club::team::squad::SquadManager;
use crate::club::tick::tick::ClubTickResult;
use crate::club::tick::tick::{ClubSystem, ClubTickContext};
use crate::system::{Cadence, SystemId, SystemMeta, SystemOutcome};
use crate::transfers::loan::PlacementRequest;
use crate::transfers::loan::observation::LoanLook;
use chrono::NaiveDate;
use rustc_hash::FxHashSet;

use crate::club::CareerRunway;
use crate::club::board::mandate::{
    MandateExit, MandateOutcome, ReservationVerdict, SigningMandate,
};
use crate::club::news::affairs::ClubAffair;
use crate::club::player::mind::{MindClock, MindSituation};
use crate::club::staff::perception::{AbilityEstimator, PotentialEstimator};
use crate::transfers::deal::offer::PromisedSquadStatus;
use crate::transfers::loan::LoanAssetGuard;
use crate::transfers::loan::agreement::ParentWillingness;
use crate::transfers::loan::release::ReleaseGround;
use crate::transfers::pipeline::{LoanOutCandidate, LoanOutReason, LoanOutStatus};
use crate::transfers::squad::LevelBand;
use crate::transfers::squad::ledger::{LedgerContext, LedgerPressure};
use crate::transfers::value::PlayerValuationCalculator;
use crate::transfers::view::world::WorldPool;
use crate::{
    Club, ClubLevelAnchor, ClubPhilosophy, LoanSpellRecord, LoanSpellVerdict, PathwayStage, Person,
    Player, PlayerFieldPositionGroup, PlayerPlan, PlayerPlanRole, PlayerStatusType, Team, TeamType,
};
use std::mem::take;

use super::SeniorKeeperRoles;
use super::depth::PromotionBar;

/// What the club can see about one player when it reviews his pathway.
///
/// Every field is a visible signal: the coach-observable level, the
/// observable ceiling, the minutes he has had, the deal he is on. Hidden
/// potential is never read here — the pathway is a decision a staff makes,
/// on the evidence a staff has.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PathwaySignals {
    pub band: f32,
    pub upside_gap: i16,
    pub runway: f32,
    pub starter_share: f32,
    /// Competitive matches behind that share. Below
    /// [`MindSituation::TRACKED_APPS`] it is a placeholder, and a club
    /// that read it as "he is not playing" would stage a loan for a boy
    /// who has not been named in a squad yet.
    pub appearances_tracked: u8,
    pub contract_days: i64,
    /// His observable level clears the first team's promotion floor.
    pub clears_promotion_bar: bool,
    pub rank_in_group: u8,
    pub gap_to_best: i16,
    /// The band the spell he has just finished actually put him at.
    /// `None` outside a return.
    pub spell_band: f32,
    pub home_share: Option<f32>,
}

impl PathwaySignals {
    /// Has he played enough for the start share to mean anything?
    pub(crate) fn has_playing_view(&self) -> bool {
        self.appearances_tracked >= MindSituation::TRACKED_APPS
    }

    /// He is in the side.
    pub(crate) fn in_the_side(&self) -> bool {
        self.has_playing_view() && self.starter_share >= PathwayReview::PLAYING_SHARE
    }

    /// He is not in the side — a different claim from "nobody has seen
    /// him play", and the one a loan is staged on.
    fn out_of_the_side_below(&self, share: f32) -> bool {
        self.has_playing_view() && self.starter_share < share
    }

    /// Read him on the season he actually played rather than on the live
    /// share the drive home has just reset.
    fn on_the_spell(mut self, spell: &LoanSpellRecord, spell_band: f32, home_share: f32) -> Self {
        self.home_share = Some(home_share);
        self.starter_share = spell.start_share();
        self.appearances_tracked = spell.matches_available();
        self.spell_band = spell_band;
        self
    }
}

/// The monthly pathway pass, and the verdict tables the two event-driven
/// entry points share with it.
pub(crate) struct PathwayReview;

impl PathwayReview {
    /// Band at or above which the club reads him as one of the men the
    /// team is built around.
    const CORE_BAND: f32 = 1.15;
    /// … a starter …
    const STARTER_BAND: f32 = 0.85;
    /// … and squad depth that plays. Below it he is not first-team
    /// quality for this club at all.
    const ROTATION_BAND: f32 = 0.35;
    /// Share of starts at which the club reads him as actually in the
    /// side, rather than merely good enough to be …
    const PLAYING_SHARE: f32 = 0.45;
    /// … and the lower one it settles for when the boy has asked to go.
    pub(super) const ASKED_PLAYING_SHARE: f32 = 0.35;
    /// Observable points of believed growth that make a below-band player
    /// a prospect rather than surplus.
    const PROSPECT_UPSIDE: i16 = 8;
    /// Runway at or above which a man below the club's level is still
    /// worth developing. Continuous everywhere else; this is the point
    /// where developing and moving on cross.
    const DEVELOP_RUNWAY: f32 = 0.45;
    /// Contract days inside which an unresolved pathway becomes a sale
    /// rather than a plan — the club is out of time to be patient.
    const SHORT_CONTRACT_DAYS: i64 = 400;
    /// Age share of a career at which a `DevelopAndSell` club starts
    /// reading a good player as a fee.
    const PEAK_SALE_SPENT: f32 = 0.45;
    /// Group rank, and observable gap to the man ahead, at which a
    /// standout returnee is plainly behind better men for good.
    const BLOCKED_RANK: u8 = 3;
    const BLOCKED_GAP: i16 = 8;
    /// Career left at or above which a man the club is finished with is
    /// worth lending rather than writing off — a spell elsewhere has to
    /// be long enough for somebody to want it.
    const EXIT_LOAN_RUNWAY: f32 = 0.25;
    /// What a club finished with a man would take for him, as a multiple
    /// of his value. The same number the exhausted-pathway return
    /// verdict names.
    const MOVE_ON_MULTIPLE: f32 = 0.7;
    /// Days a returnee the club was pleased with holds the squad place
    /// it promised him. Shorter than a standout's: it is a look, not a
    /// shirt.
    pub(super) const SUCCESSFUL_PROMISE_DAYS: i64 = 120;

    /// Read a player as the club sees him.
    pub(crate) fn signals(
        player: &Player,
        date: NaiveDate,
        anchor: &ClubLevelAnchor,
        bar: &PromotionBar,
        rank_in_group: u8,
        best_in_group: u8,
    ) -> PathwaySignals {
        let group = player.position().position_group();
        let level = AbilityEstimator::level_on(player, date);
        let ceiling = PotentialEstimator::observable_ceiling(player, date);
        let age = player.age(date);
        PathwaySignals {
            band: LevelBand::of(level, group, anchor),
            upside_gap: ceiling as i16 - level as i16,
            runway: CareerRunway::at(age),
            starter_share: player.happiness.starter_ratio,
            appearances_tracked: player.happiness.appearances_tracked,
            contract_days: player
                .contract
                .as_ref()
                .map(|c| (c.expiration - date).num_days())
                .unwrap_or(0),
            clears_promotion_bar: level >= bar.floor(group),
            rank_in_group,
            gap_to_best: best_in_group as i16 - level as i16,
            spell_band: LevelBand::MIN,
            home_share: None,
        }
    }

    /// The stage a player the club has never written a pathway for starts
    /// on. Derived from what it already believes about him, so nothing is
    /// invented on the first pass over an existing squad.
    pub(crate) fn opening_stage(signals: &PathwaySignals, is_youth_squad: bool) -> PathwayStage {
        if is_youth_squad && !signals.clears_promotion_bar {
            return PathwayStage::Academy;
        }
        Self::standing_stage(signals)
    }

    /// Where a player's own level and minutes put him, with nothing else
    /// in the picture. The spine of every table below.
    fn standing_stage(signals: &PathwaySignals) -> PathwayStage {
        if signals.band >= Self::CORE_BAND && signals.in_the_side() {
            PathwayStage::Core
        } else if signals.band >= Self::STARTER_BAND {
            PathwayStage::Starter
        } else if signals.band >= Self::ROTATION_BAND {
            PathwayStage::Rotation
        } else if signals.runway >= Self::DEVELOP_RUNWAY
            && signals.upside_gap >= Self::PROSPECT_UPSIDE
        {
            PathwayStage::Prospect
        } else {
            PathwayStage::MoveOn
        }
    }

    /// The monthly verdict for one player already on a pathway.
    ///
    /// Reads the same continuous signals at every stage rather than
    /// branching on which one he is at: where his level puts him, what the
    /// club is for, and how much time either side has left.
    pub(crate) fn next_stage(
        current: PathwayStage,
        signals: &PathwaySignals,
        plan: &PlayerPlan,
        philosophy: &ClubPhilosophy,
        is_youth_squad: bool,
        plan_push: f32,
        date: NaiveDate,
    ) -> PathwayStage {
        // A staged loan is a decision the club has already taken and has
        // not yet been able to act on. It resolves when the spell ends,
        // or when the window it was staged in closes with no taker
        // ([`Club::on_window_closed`]) — never on a calendar month.
        if current == PathwayStage::LoanOut {
            return PathwayStage::LoanOut;
        }

        let standing = Self::standing_stage(signals);

        // A boy in an age-group side has three rungs, and none of them is
        // the market: `Academy` until he clears the first team's bar,
        // `Prospect` once he does, and a spell away. The senior tables
        // below read a short deal and a modest ceiling as a club out of
        // patience, which is not a thing a club is with a seventeen-year
        // -old on a youth contract.
        if is_youth_squad {
            return if signals.clears_promotion_bar {
                PathwayStage::Prospect
            } else {
                PathwayStage::Academy
            };
        }

        // Out of contract runway with nothing settled: the club is past
        // being patient, whatever it once meant him to become.
        if signals.contract_days > 0
            && signals.contract_days < Self::SHORT_CONTRACT_DAYS
            && !standing.is_first_team()
        {
            return PathwayStage::MoveOn;
        }

        // A man who is not going to play here, young enough for a season
        // elsewhere to be a career step and with loans left in him, goes
        // out rather than sitting. This is the club's half of the same
        // sentence the player's `ProveOnLoan` arc says.
        // A club that knows the boy wants a loan grants it on less
        // evidence than one talking him into it: he has asked, so the
        // share it waits to see before acting is lower.
        let share_bar = if plan_push >= ParentWillingness::PLAN_OPENS_AT {
            Self::ASKED_PLAYING_SHARE
        } else {
            Self::PLAYING_SHARE
        };
        // …and so does a man the club PAID for who is not getting what it
        // told him he would get. Whatever his level says he is, a man the
        // club is not playing is a man somebody else could be, and lending
        // him keeps the asset instead of writing it off. This is the half
        // of the decision the squad never had: an heir two years into a
        // five-year promise is behind schedule, not surplus — and the old
        // tables could only read him as one or the other.
        let behind_the_promise = plan.mandate.is_purchase()
            && signals.has_playing_view()
            && !plan.on_schedule(date, signals.starter_share, signals.appearances_tracked);
        if Self::development_runway(signals, plan)
            && (matches!(standing, PathwayStage::Prospect)
                && signals.out_of_the_side_below(share_bar)
                || behind_the_promise && !signals.in_the_side())
        {
            return PathwayStage::LoanOut;
        }

        // Selling at peak is a philosophy applied to a good player with
        // his best years behind the horizon the club is trading against —
        // never a category of player, and never a club that does not
        // trade.
        if standing.is_first_team()
            && Self::sells_at_peak(philosophy)
            && 1.0 - signals.runway >= Self::PEAK_SALE_SPENT
        {
            return PathwayStage::SellAtPeak;
        }

        standing
    }

    fn development_runway(signals: &PathwaySignals, plan: &PlayerPlan) -> bool {
        let needs_better_role = matches!(
            plan.last_verdict,
            Some(LoanSpellVerdict::Peripheral | LoanSpellVerdict::Struggled)
        );
        signals.contract_days >= Self::SHORT_CONTRACT_DAYS
            && signals.runway >= Self::EXIT_LOAN_RUNWAY
            && (!needs_better_role || signals.upside_gap >= Self::BLOCKED_GAP)
    }

    /// The verdict table a finished spell resolves to — the club's read of
    /// what the loan was worth, and what it does next.
    ///
    /// Returns the stage, the purpose of a second loan when that is the
    /// answer, and the shirt the club promises if it is promoting him.
    pub(crate) fn after_loan(
        verdict: LoanSpellVerdict,
        signals: &PathwaySignals,
        plan: &PlayerPlan,
        philosophy: &ClubPhilosophy,
    ) -> LoanReturnVerdict {
        let blocked = signals.home_share.map_or_else(
            || {
                signals.rank_in_group >= Self::BLOCKED_RANK
                    && signals.gap_to_best >= Self::BLOCKED_GAP
            },
            |share| share < Self::PLAYING_SHARE,
        );
        match verdict {
            LoanSpellVerdict::Standout | LoanSpellVerdict::Successful if blocked => {
                if Self::sells_at_peak(philosophy) || !Self::development_runway(signals, plan) {
                    let stage = if Self::sells_at_peak(philosophy) {
                        PathwayStage::SellAtPeak
                    } else {
                        PathwayStage::MoveOn
                    };
                    LoanReturnVerdict::sell(
                        stage,
                        if verdict == LoanSpellVerdict::Standout {
                            1.2
                        } else {
                            1.0
                        },
                    )
                } else {
                    LoanReturnVerdict::loan_again(LoanOutReason::BlockedByDepth, signals.spell_band)
                }
            }
            LoanSpellVerdict::Standout => {
                let stage = if signals.clears_promotion_bar || signals.band >= Self::STARTER_BAND {
                    PathwayStage::Starter
                } else {
                    PathwayStage::Rotation
                };
                LoanReturnVerdict::promote(
                    stage,
                    PromisedSquadStatus::FirstTeamSquadRotation,
                    PlayerPlan::PROMISE_REVIEW_DAYS,
                )
            }
            LoanSpellVerdict::Successful => LoanReturnVerdict::promote(
                PathwayStage::Rotation,
                PromisedSquadStatus::MainBackupPlayer,
                Self::SUCCESSFUL_PROMISE_DAYS,
            ),
            LoanSpellVerdict::Steady => {
                if signals.runway >= 0.6 && Self::development_runway(signals, plan) {
                    LoanReturnVerdict::loan_again(
                        LoanOutReason::NeedsFirstTeamMinutes,
                        signals.spell_band,
                    )
                } else {
                    LoanReturnVerdict::sell(PathwayStage::MoveOn, 0.9)
                }
            }
            LoanSpellVerdict::Peripheral | LoanSpellVerdict::Struggled => {
                if signals.runway >= 0.7
                    && Self::development_runway(signals, plan)
                    && signals.upside_gap >= Self::BLOCKED_GAP
                {
                    LoanReturnVerdict::loan_again(
                        LoanOutReason::BlockedByDepth,
                        signals.spell_band - LevelBand::ONE_LEVEL,
                    )
                } else {
                    LoanReturnVerdict::sell(PathwayStage::MoveOn, 0.7)
                }
            }
            LoanSpellVerdict::Inconclusive => LoanReturnVerdict::hold(),
        }
    }

    /// Why a man the club would rather not sell below his book is going
    /// out. The same reading the rest of the pathway makes: a boy who is
    /// not playing needs football, anybody else is blocked.
    pub(crate) fn exit_loan_reason(signals: &PathwaySignals) -> LoanOutReason {
        if signals.runway >= Self::DEVELOP_RUNWAY {
            LoanOutReason::NeedsFirstTeamMinutes
        } else {
            LoanOutReason::BlockedByDepth
        }
    }

    /// Does this club trade players as a matter of policy?
    fn sells_at_peak(philosophy: &ClubPhilosophy) -> bool {
        matches!(philosophy, ClubPhilosophy::DevelopAndSell)
    }
}

/// What the club decided about a returning loanee.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LoanReturnVerdict {
    /// `None` holds the stage he was on.
    pub stage: Option<PathwayStage>,
    pub promise: Option<PromisedSquadStatus>,
    pub loan_purpose: Option<LoanOutReason>,
    /// The band that second spell is meant to put him at. A steady spell
    /// earns the same level again; a peripheral one a rung lower, which
    /// is the whole difference between the two verdicts.
    pub loan_band_target: Option<f32>,
    /// Multiple of his value the club would take for him, when the
    /// decision is a sale.
    pub asking_multiple: Option<f32>,
    pub review_in_days: i64,
}

impl LoanReturnVerdict {
    fn after_placement(self, assessment: LoanAssessment, band: f32) -> Self {
        match assessment.route {
            LoanRoute::Restart => Self::hold(),
            LoanRoute::ChangeRole => Self::loan_again(LoanOutReason::NeedsFirstTeamMinutes, band),
            LoanRoute::StrongerLoan => Self::loan_again(
                LoanOutReason::BlockedByDepth,
                (band - 0.5 * LevelBand::ONE_LEVEL).max(LevelBand::MIN),
            ),
            LoanRoute::Permanent => Self::sell(PathwayStage::MoveOn, 1.0),
            LoanRoute::Audition
                if !self.stage.is_some_and(PathwayStage::is_first_team) || !assessment.proven() =>
            {
                Self {
                    stage: Some(PathwayStage::Rotation),
                    review_in_days: 42,
                    ..Self::hold()
                }
            }
            LoanRoute::SeekEvidence if self.promise.is_some() => Self::hold(),
            _ => self,
        }
    }
}

impl LoanReturnVerdict {
    pub(super) fn promote(
        stage: PathwayStage,
        promise: PromisedSquadStatus,
        review_in_days: i64,
    ) -> Self {
        LoanReturnVerdict {
            stage: Some(stage),
            promise: Some(promise),
            loan_purpose: None,
            asking_multiple: None,
            review_in_days,
            loan_band_target: None,
        }
    }

    fn loan_again(purpose: LoanOutReason, band_target: f32) -> Self {
        LoanReturnVerdict {
            stage: Some(PathwayStage::Reassess),
            promise: None,
            loan_purpose: Some(purpose),
            loan_band_target: Some(band_target),
            asking_multiple: None,
            review_in_days: PlayerPlan::SHORT_REVIEW_DAYS,
        }
    }

    pub(super) fn sell(stage: PathwayStage, asking_multiple: f32) -> Self {
        LoanReturnVerdict {
            stage: Some(stage),
            promise: None,
            loan_purpose: None,
            asking_multiple: Some(asking_multiple),
            review_in_days: PlayerPlan::SHORT_REVIEW_DAYS,
            loan_band_target: None,
        }
    }

    fn hold() -> Self {
        LoanReturnVerdict {
            stage: None,
            promise: None,
            loan_purpose: None,
            asking_multiple: None,
            review_in_days: PlayerPlan::SHORT_REVIEW_DAYS,
            loan_band_target: None,
        }
    }
}

struct PathwayContext<'a> {
    club_id: u32,
    team_type: TeamType,
    anchor: &'a ClubLevelAnchor,
    bar: &'a PromotionBar,
    philosophy: ClubPhilosophy,
    board: &'a ClubBoard,
    pressure: &'a LedgerPressure,
    league_rep: u16,
    club_rep: u16,
    football: &'a rustc_hash::FxHashMap<u32, FootballReview>,
    not_lent: &'a FxHashSet<u32>,
    kept_in_side: &'a FxHashSet<u32>,
    keeper_roles: &'a SeniorKeeperRoles,
}

impl Club {
    /// Re-derive what the club is for. The board writes its brief on the
    /// first tick and rewrites it at every takeover, so the philosophy is
    /// read from it rather than frozen at world load.
    ///
    /// A club whose academy hovers on the trading line would otherwise
    /// flip every month, so leaving a trading identity takes two reviews
    /// that both say so.
    pub(crate) fn review_philosophy(&mut self) {
        let next = ClubPhilosophy::derive(
            self.board.vision.youth_focus,
            self.academy.tier().value(),
            self.academy.development_identity,
        );
        if self.philosophy == ClubPhilosophy::DevelopAndSell
            && next != ClubPhilosophy::DevelopAndSell
            && !self.philosophy_under_review
        {
            self.philosophy_under_review = true;
            return;
        }
        self.philosophy_under_review = false;
        self.philosophy = next;
    }

    /// The monthly look at every contracted player: is he still on the
    /// pathway the club put him on, and what is the next rung?
    pub(crate) fn review_pathways(&mut self, date: NaiveDate) {
        let Some(main_idx) = self.teams.main_index() else {
            return;
        };
        let anchor =
            ClubLevelAnchor::for_reputation(self.teams.teams[main_idx].reputation.overall_score());
        let bar = PromotionBar::snapshot(&self.teams.teams[main_idx], date);
        let philosophy = self.philosophy;
        let club_id = self.id;
        // The club's own books, read once: what it is prepared to write
        // off today, and the market context it prices its squad in.
        let board = self.board.clone();
        let pressure = LedgerPressure::of(&LedgerContext::of(self));
        let (league_rep, club_rep) = PlayerValuationCalculator::seller_context_from_club(self);
        let football = FootballReview::squad(self, &self.teams.teams[main_idx], date, &pressure);
        let due = |p: &Player| {
            p.plan.as_ref().is_some_and(|plan| {
                plan.review_due(date)
                    || football
                        .get(&p.id)
                        .is_some_and(|r| plan.last_context.is_some_and(|c| c != r.context))
            })
        };
        let mut staged_loans: Vec<(u32, LoanOutReason)> = Vec::new();
        // Read before the walk takes the squad mutably.
        let not_lent: FxHashSet<u32> = self
            .teams
            .iter()
            .flat_map(|team| team.players.iter())
            .filter(|p| due(p))
            .filter(|p| {
                !p.placement_term_available(date)
                    || !LoanAssetGuard::willingness_for(self, p, date).entertains()
            })
            .map(|p| p.id)
            .collect();

        let keeper_roles = self.senior_keeper_roles(date);
        let kept_in_side: FxHashSet<u32> = self
            .teams
            .iter()
            .flat_map(|team| team.players.iter())
            .filter(|p| self.transfer_plan.keeps_in_the_side(p, date))
            .map(|p| p.id)
            .collect();

        for team_idx in 0..self.teams.teams.len() {
            let team_type = self.teams.teams[team_idx].team_type;
            if !self.teams.teams[team_idx]
                .players
                .iter()
                .any(|p| football.contains_key(&p.id))
            {
                continue;
            }
            let ranks = Self::group_standing(&self.teams.teams[team_idx], date);
            let context = PathwayContext {
                club_id,
                team_type,
                anchor: &anchor,
                bar: &bar,
                philosophy,
                board: &board,
                pressure: &pressure,
                league_rep,
                club_rep,
                football: &football,
                not_lent: &not_lent,
                kept_in_side: &kept_in_side,
                keeper_roles: &keeper_roles,
            };
            for player in self.teams.teams[team_idx].players.players.iter_mut() {
                if player.contract.is_none()
                    || player.is_on_loan()
                    || player.positions.primary().is_none()
                {
                    continue;
                }
                let (rank, best) = ranks
                    .iter()
                    .find(|(g, _, _)| *g == player.position().position_group())
                    .map(|(_, best, levels)| {
                        let level = AbilityEstimator::level_on(player, date);
                        let ahead = levels.iter().filter(|&&l| l > level).count() as u8;
                        (ahead, *best)
                    })
                    .unwrap_or((0, 0));
                if let Some(purpose) = player.review_pathway(&context, date, rank, best) {
                    staged_loans.push((player.id, purpose));
                }
                if let Some(plan) = &player.plan
                    && let Some(&revision) = plan.revisions.last().filter(|r| r.date == date)
                {
                    self.board
                        .mandate_ledger
                        .record_revision(player.id, plan.started, revision);
                }
            }
        }
        for (player_id, purpose) in staged_loans {
            if !self.active_loan_search(player_id) {
                self.on_pathway_loan_staged(player_id, purpose, date);
            }
        }
        self.review_development(date);
    }
}

impl Player {
    fn open_pathway(
        &mut self,
        ctx: &PathwayContext<'_>,
        football: &FootballReview,
        signals: &PathwaySignals,
        date: NaiveDate,
    ) {
        let proposed = if ctx.keeper_roles.contains(self.id) {
            PathwayStage::Rotation
        } else {
            PathwayReview::opening_stage(signals, ctx.team_type.is_youth())
        };
        let role = Club::role_for_existing(signals);
        let mut plan = if football.blocks_exit(proposed, signals.rank_in_group, role) {
            let first_team_role = self
                .contract
                .as_ref()
                .filter(|_| ctx.team_type == TeamType::Main)
                .map(|c| &c.squad_status);
            self.provisional_plan(first_team_role, date)
        } else {
            self.default_plan(role, proposed, date)
        };
        plan.loans_used = self
            .statistics_history
            .loan_spells_at_current_club(ctx.club_id);
        plan.last_verdict = self.statistics_history.recent_loan_verdict(ctx.club_id);
        plan.intention.shirt = Some(football.context.shirt);
        plan.last_context = Some(football.context);
        self.assign_pathway(ctx.club_id, plan, date);
    }

    fn review_pathway(
        &mut self,
        ctx: &PathwayContext<'_>,
        date: NaiveDate,
        rank: u8,
        best: u8,
    ) -> Option<LoanOutReason> {
        let football = ctx.football.get(&self.id)?;
        let mut signals = PathwayReview::signals(self, date, ctx.anchor, ctx.bar, rank, best);
        let usage = PlayerUsage::at_club(self);
        if usage.tracked {
            signals.appearances_tracked = usage.eligible.min(255) as u8;
            signals.starter_share = f32::from(usage.starts) / f32::from(usage.eligible);
        }

        let Some(plan) = self.plan.as_ref() else {
            self.open_pathway(ctx, football, &signals, date);
            return None;
        };
        if !plan.review_due(date) && plan.last_context.is_none_or(|c| c == football.context) {
            if let Some(plan) = self.plan.as_mut() {
                plan.last_context = Some(football.context);
            }
            return None;
        }
        let next = PathwayReview::next_stage(
            plan.stage,
            &signals,
            plan,
            &ctx.philosophy,
            ctx.team_type.is_youth(),
            self.mind.career.plan_view(MindClock::day(date)).loan_push(),
            date,
        );
        let next = football.stage(plan, next, ctx.team_type.is_youth());
        let next = if !plan.stage.is_terminal() && football.blocks_exit(next, rank, plan.role) {
            plan.stage
        } else {
            next
        };
        let from = plan.stage;
        // The board kept him off a listing nobody answered because it plays
        // him; while it does, his pathway here is not over.
        let next = if ctx.keeper_roles.contains(self.id) && !next.is_first_team() {
            PathwayStage::Rotation
        } else if next == PathwayStage::MoveOn && ctx.kept_in_side.contains(&self.id) {
            from
        } else {
            next
        };
        // Finishing with a man is a decision about money as much as about
        // football, and the money is the board's. A player the market will not
        // pay his own book for is lent out while the book runs down, or kept —
        // never written off by a monthly sweep. Nothing here is special-cased
        // on how he arrived: a free signing carries no book and resolves to
        // `Sell` exactly as before.
        let next = if next == PathwayStage::MoveOn {
            match ctx.board.exit_route(
                self.book_value(date),
                PlayerValuationCalculator::calculate_value(
                    self,
                    date,
                    ctx.league_rep,
                    ctx.club_rep,
                )
                .amount,
                PathwayReview::development_runway(&signals, plan),
                ctx.pressure,
            ) {
                ReservationVerdict::Sell => PathwayStage::MoveOn,
                ReservationVerdict::Loan => PathwayStage::LoanOut,
                ReservationVerdict::Hold => from,
            }
        } else {
            next
        };
        let next = if next == PathwayStage::LoanOut && ctx.not_lent.contains(&self.id) {
            let standing = PathwayReview::standing_stage(&signals);
            if football.blocks_exit(standing, rank, plan.role) {
                PathwayStage::Reassess
            } else {
                standing
            }
        } else {
            next
        };
        let review_days = if next == from && !self.player_attributes.is_injured {
            PlayerPlan::REVIEW_DAYS
        } else {
            PlayerPlan::SHORT_REVIEW_DAYS
        };
        if let Some(plan) = self.plan.as_mut() {
            football.review(plan, next, date);
            // Only stage_loan can confirm that a release and a market
            // candidate exist. Revisit a blocked proposal at the short review.
            if next == PathwayStage::LoanOut {
                plan.defer_review(date, PlayerPlan::SHORT_REVIEW_DAYS);
                return Some(
                    plan.loan_purpose
                        .unwrap_or_else(|| PathwayReview::exit_loan_reason(&signals)),
                );
            }
            plan.move_to(next, date, review_days);
        }
        if next != from {
            self.on_pathway_stage_changed(ctx.club_id, Some(from), next, date);
            // …and `MoveOn` is a decision with a market consequence, exactly
            // as it is on the return path. Without this the monthly pass
            // produced a stage that nothing downstream acted on.
            if next == PathwayStage::MoveOn && !self.held_for_campaign(date) {
                self.consider_sale(date);
                if let Some(plan) = self.plan.as_mut() {
                    plan.asking_multiple = Some(PathwayReview::MOVE_ON_MULTIPLE);
                }
            }
        }
        None
    }
}

impl Player {
    fn review_returned_spell(
        &mut self,
        club_id: u32,
        decision: LoanReturnVerdict,
        spell: &LoanSpellRecord,
        date: NaiveDate,
    ) {
        if self.plan.is_none() {
            let plan = self.default_plan(PlayerPlanRole::Development, PathwayStage::Reassess, date);
            self.assign_pathway(club_id, plan, date);
        }
        let planned_return = self.return_job(club_id, date).is_some();
        if let Some(plan) = self.plan.as_mut() {
            use crate::club::player::squad::plan::{
                OwnershipIntention, OwnershipObjective, PlanMilestone, PlanReason,
            };
            if decision.stage.is_some_and(PathwayStage::is_first_team)
                && (decision.promise.is_some() || planned_return)
            {
                let current = plan.intention;
                plan.revise_with_evidence(
                    OwnershipIntention {
                        objective: OwnershipObjective::Retain,
                        milestone: PlanMilestone::CompetitiveMinutes,
                        horizon: OwnershipIntention::campaign_end(date),
                        reason: PlanReason::EarnedRole,
                        ..current
                    },
                    date,
                    Some(IntentionEvidence::Loan {
                        eligible: spell.eligible_fixtures,
                        minutes: spell.minutes,
                        verdict: spell.verdict,
                    }),
                );
            }
            plan.last_loan_reviewed_on = Some(date);
            plan.last_verdict = Some(spell.verdict);
            plan.loans_used = plan.loans_used.saturating_add(1);
            // Permission and terms belonged to the registration before the
            // spell. A failed follow-on discussion must leave a real review
            // due, without advertising the previous job.
            if plan.stage == PathwayStage::LoanOut {
                plan.move_to(PathwayStage::Reassess, date, decision.review_in_days);
            }
            plan.release = None;
        }
        match decision.stage {
            // Only stage a second spell after the owner has agreed again.
            Some(PathwayStage::Reassess) if decision.loan_purpose.is_some() => {}
            Some(stage) => {
                self.on_pathway_advanced(club_id, stage, decision.review_in_days, date);
            }
            None => {
                if let Some(plan) = self.plan.as_mut() {
                    plan.defer_review(date, decision.review_in_days);
                }
            }
        }
        if let Some(promise) = decision.promise {
            self.on_squad_role_promised(promise, date, decision.review_in_days);
        }
        // The price the verdict named, on the one row a seller's ask is
        // ever built from. Writing it to the team's own list instead put
        // a number where no market code reads one.
        if let Some(multiple) = decision.asking_multiple {
            self.consider_sale(date);
            if let Some(plan) = self.plan.as_mut() {
                plan.asking_multiple = Some(multiple);
            }
        }
    }
}

impl Club {
    /// A loan has ended and the player is back. The parent reads the
    /// spell and says what he is now, rather than letting a blanket move
    /// to the reserves make that decision for it.
    pub(crate) fn on_loanee_returned(
        &mut self,
        player_id: u32,
        spell: &LoanSpellRecord,
        spell_band: f32,
        home_share: f32,
        date: NaiveDate,
        bid: Option<super::ReturnBid>,
    ) {
        let Some(main_idx) = self.teams.main_index() else {
            return;
        };
        let anchor =
            ClubLevelAnchor::for_reputation(self.teams.teams[main_idx].reputation.overall_score());
        let bar = PromotionBar::snapshot(&self.teams.teams[main_idx], date);
        let Some(team_idx) = self
            .teams
            .teams
            .iter()
            .position(|t| t.players.iter().any(|p| p.id == player_id))
        else {
            return;
        };
        // Against the MAIN squad, whatever roster the return happened to put
        // him on. Ranking a returnee among the reserves he was parked with is
        // a queue he is not in, and it is the queue the verdict reads to
        // decide whether anybody is in his way.
        let ranks = Self::group_standing(&self.teams.teams[main_idx], date);

        let Some((decision, keep_on_main, market)) = self.loan_return_verdict(
            player_id, team_idx, &ranks, &anchor, &bar, spell, spell_band, home_share, date, bid,
        ) else {
            return;
        };

        self.apply_loan_return(
            player_id,
            team_idx,
            main_idx,
            decision,
            keep_on_main,
            market,
            spell,
            home_share,
            date,
        );
    }

    /// Read the spell and decide what the returnee is now: his stage, whether
    /// he keeps a first-team shirt, and the market context for recording it.
    /// `None` when there is no decision to make (no player, or already
    /// reviewed today).
    fn loan_return_verdict(
        &self,
        player_id: u32,
        team_idx: usize,
        ranks: &[(PlayerFieldPositionGroup, u8, Vec<u8>)],
        anchor: &ClubLevelAnchor,
        bar: &PromotionBar,
        spell: &LoanSpellRecord,
        spell_band: f32,
        home_share: f32,
        date: NaiveDate,
        bid: Option<super::ReturnBid>,
    ) -> Option<(LoanReturnVerdict, bool, Option<ReturnMarket>)> {
        let verdict = spell.verdict;
        let philosophy = self.philosophy;
        let player = self.teams.teams[team_idx].players.find(player_id)?;
        if player
            .plan
            .as_ref()
            .is_some_and(|p| p.last_loan_reviewed_on == Some(date))
        {
            return None;
        }

        if player.return_job(self.id, date).is_some() {
            let plan = LoanReturnVerdict {
                stage: Some(PathwayStage::Rotation),
                review_in_days: 42,
                ..LoanReturnVerdict::hold()
            };
            return Some((plan, true, None));
        }
        let market = ReturnMarket::read(self, player, bid, date);
        let (rank, best) = ranks
            .iter()
            .find(|(g, _, _)| *g == player.position().position_group())
            .map(|(_, best, levels)| {
                let level = AbilityEstimator::level_on(player, date);
                (levels.iter().filter(|&&l| l > level).count() as u8, *best)
            })
            .unwrap_or((0, 0));
        let signals = PathwayReview::signals(player, date, anchor, bar, rank, best)
            .on_the_spell(spell, spell_band, home_share);
        let owned;
        let plan = match player.plan.as_ref() {
            Some(plan) => plan,
            None => {
                owned =
                    player.default_plan(PlayerPlanRole::Development, PathwayStage::Reassess, date);
                &owned
            }
        };
        let keeper_role =
            player.positions.is_goalkeeper() && self.senior_keeper_roles(date).contains(player_id);
        let ordinary = if keeper_role {
            LoanReturnVerdict::promote(
                PathwayStage::Rotation,
                PromisedSquadStatus::FirstTeamSquadRotation,
                PathwayReview::SUCCESSFUL_PROMISE_DAYS,
            )
        } else {
            PathwayReview::after_loan(verdict, &signals, plan, &philosophy)
        };
        let ordinary =
            if !keeper_role && let Some(review) = player.reviewed_placement(self.id, date) {
                ordinary.after_placement(review, spell_band)
            } else {
                ordinary
            };
        let decision = market.map_or(ordinary, |m| {
            m.decision(ordinary, keeper_role, plan, home_share, verdict)
        });
        // A man the club means to cash in stays where his own band puts him:
        // he is worth a premium because he is a first-team player, and a
        // reserve is not.
        let keep_on_main = match decision.stage {
            Some(PathwayStage::SellAtPeak) => {
                PathwayReview::standing_stage(&signals).is_first_team()
            }
            Some(stage) => stage.is_first_team(),
            None => false,
        };
        Some((decision, keep_on_main || keeper_role, market))
    }

    /// Write the verdict back onto the player and the club: stage revision,
    /// any follow-up loan, roster move, and the market record.
    fn apply_loan_return(
        &mut self,
        player_id: u32,
        team_idx: usize,
        main_idx: usize,
        decision: LoanReturnVerdict,
        keep_on_main: bool,
        market: Option<ReturnMarket>,
        spell: &LoanSpellRecord,
        home_share: f32,
        date: NaiveDate,
    ) {
        let club_id = self.id;
        let Some(player) = self.teams.teams[team_idx].players.find_mut(player_id) else {
            return;
        };
        player.review_returned_spell(club_id, decision, spell, date);
        player.review_return_objective(club_id, keep_on_main, date);
        if let Some(plan) = player.plan()
            && let Some(&revision) = plan.revisions.last().filter(|r| r.date == date)
        {
            self.board
                .mandate_ledger
                .record_revision(player_id, plan.started, revision);
        }
        if let Some(purpose) = decision.loan_purpose
            && self.decide_release(team_idx, player_id, date, ReleaseGround::Blocked)
        {
            match decision.loan_band_target {
                Some(band) => self.on_pathway_loan_staged_at(player_id, purpose, band, date),
                None => self.on_pathway_loan_staged(player_id, purpose, date),
            }
        }
        // Whether he stays on the first-team roster is the consequence of
        // the verdict, not of the calendar. A man the club means to cash
        // in stays where his own band puts him: he is worth 1.4× because
        // he is a first-team player, and a reserve is not.
        if !keep_on_main && team_idx == main_idx {
            self.demote_to_reserve(player_id, date);
        } else if keep_on_main && team_idx != main_idx {
            self.return_to_main(player_id, team_idx, main_idx, date);
        }
        if let Some(market) = market {
            market.record(self, player_id, decision, home_share, date);
        }
    }

    /// The club has decided to send this man out, and why. The single
    /// producer of a [`LoanOutCandidate`] on the club side, so the purpose
    /// survives all the way to the borrower instead of collapsing to "lack
    /// of playing time".
    pub fn on_pathway_loan_staged(
        &mut self,
        player_id: u32,
        purpose: LoanOutReason,
        date: NaiveDate,
    ) {
        self.stage_loan(player_id, purpose, None, date);
    }

    /// The same, with the band the club means the spell to put him at —
    /// what a second loan after a read spell is FOR.
    pub fn on_pathway_loan_staged_at(
        &mut self,
        player_id: u32,
        purpose: LoanOutReason,
        band_target: f32,
        date: NaiveDate,
    ) {
        self.stage_loan(player_id, purpose, Some(band_target), date);
    }

    // A return is reviewed before the next season's squad is assembled.
    // If the market entry vanished during that interval, take the plan
    // back to the staff. A new home role or a withdrawn release still wins.
    pub(super) fn review_return_searches(&mut self, date: NaiveDate) {
        let mut due = Vec::new();
        for (index, team) in self.teams.teams.iter().enumerate() {
            for p in team.players.iter() {
                let Some(plan) = p.plan() else { continue };
                let Some(back) = plan.last_loan_reviewed_on else {
                    continue;
                };
                let Some(purpose) = plan.loan_purpose else {
                    continue;
                };
                if plan.owner == Some(self.id)
                    && plan.stage == PathwayStage::LoanOut
                    && Some(back) == p.last_transfer_date
                    && (1..=PlayerPlan::REVIEW_DAYS).contains(&(date - back).num_days())
                    && !p.is_on_loan()
                    && !p.player_attributes.is_injured
                    && !p.mind.career.history.home.internal
                    && !p.established_home_role(self.id, back, date)
                    && p.placement_term_available(date)
                    && !self.active_loan_search(p.id)
                    && !self.transfer_plan.loan_withdrawals.contains(&p.id)
                    && p.release_decision(self.id, date)
                        .is_some_and(|r| r.approved() || r == ReleaseGround::Expired)
                {
                    due.push((index, p.id, purpose, plan.band_target));
                }
            }
        }
        for (index, id, purpose, band) in due {
            if self.decide_release(index, id, date, ReleaseGround::Blocked) {
                self.stage_loan(id, purpose, Some(band), date);
            }
        }
    }

    pub(super) fn active_loan_search(&self, id: u32) -> bool {
        let Some(p) = self
            .teams
            .find_team_with_player(id)
            .and_then(|t| t.players.find(id))
        else {
            return false;
        };
        p.pathway_stage() == PathwayStage::LoanOut
            && p.loan_purpose().is_some()
            && self.transfer_plan.loan_out_candidates.iter().any(|c| {
                c.player_id == id
                    && c.status != LoanOutStatus::Completed
                    && (c.status != LoanOutStatus::Listed || p.statuses.has(PlayerStatusType::Loa))
            })
    }

    fn can_stage_loan(
        &mut self,
        team_idx: usize,
        player_id: u32,
        purpose: LoanOutReason,
        date: NaiveDate,
    ) -> bool {
        let club_id = self.id;
        let Some(p) = self.teams.teams[team_idx].players.find(player_id) else {
            return false;
        };
        // A preseason reassessment can clear the previous release before
        // the next staff recommendation. The return still belongs to this
        // signing, even when there have been no home fixtures since.
        let returned = p.plan().is_some_and(|plan| {
            plan.owner == Some(club_id)
                && plan.last_loan_reviewed_on.is_some_and(|back| {
                    Some(back) == p.last_transfer_date
                        && (0..=PlayerPlan::REVIEW_DAYS).contains(&(date - back).num_days())
                })
        });
        let renew = purpose.expects_guaranteed_minutes()
            && (p.needs_loan_minutes() || returned)
            && matches!(
                p.release_decision(club_id, date),
                None | Some(ReleaseGround::Expired)
            );
        if purpose == LoanOutReason::DevelopmentPathway {
            if !self.decide_release(team_idx, player_id, date, ReleaseGround::Development) {
                return false;
            }
        } else if renew && !self.decide_release(team_idx, player_id, date, ReleaseGround::Blocked) {
            return false;
        }
        // Every route to a loan comes through here, and not all of them
        // asked: a depth cap and an unsold listing know nothing of who he is,
        // or of how often the club has sent him out already.
        self.teams.teams[team_idx]
            .players
            .find(player_id)
            .is_some_and(|p| {
                p.placement_term_available(date)
                    && !self.transfer_plan.keeps_in_the_side(p, date)
                    && !self.release_conflict(p, purpose, date)
                    && !(p.held_for_campaign(date) && p.pathway_stage().is_first_team())
                    && LoanAssetGuard::willingness_for(self, p, date).entertains()
            })
    }

    fn stage_loan(
        &mut self,
        player_id: u32,
        purpose: LoanOutReason,
        band_target: Option<f32>,
        date: NaiveDate,
    ) {
        let club_id = self.id;
        let Some(team_idx) = self
            .teams
            .teams
            .iter()
            .position(|t| t.players.iter().any(|p| p.id == player_id))
        else {
            return;
        };
        if !self.can_stage_loan(team_idx, player_id, purpose, date) {
            return;
        }
        self.transfer_plan
            .loan_withdrawals
            .retain(|&id| id != player_id);
        if let Some(player) = self.teams.teams[team_idx].players.find_mut(player_id) {
            let from = player.plan.as_ref().map(|p| p.stage);
            let mut fresh =
                player.default_plan(PlayerPlanRole::Development, PathwayStage::LoanOut, date);
            match player.plan.as_mut() {
                Some(plan) => {
                    plan.move_to(PathwayStage::LoanOut, date, PlayerPlan::REVIEW_DAYS);
                    plan.loan_purpose = Some(purpose);
                    if let Some(band) = band_target {
                        plan.band_target = band;
                    }
                }
                None => {
                    fresh.loan_purpose = Some(purpose);
                    player.assign_pathway(club_id, fresh, date);
                }
            }
            if from != Some(PathwayStage::LoanOut) {
                player.on_pathway_stage_changed(club_id, from, PathwayStage::LoanOut, date);
            }
        }

        let team = &self.teams.teams[team_idx];
        let Some(player) = team.players.find(player_id) else {
            return;
        };
        let request = PlacementRequest::recommend(team, player, purpose, date);
        let advertised = player.statuses.has(PlayerStatusType::Loa);
        if let Some(existing) = self
            .transfer_plan
            .loan_out_candidates
            .iter_mut()
            .find(|c| c.player_id == player_id)
        {
            // A roster change can remove the listing before the next owner
            // review. A freshly approved search still needs publication.
            if existing.status == LoanOutStatus::Completed
                || existing.status == LoanOutStatus::Listed && !advertised && request.is_some()
            {
                existing.status = LoanOutStatus::Identified;
            }
            existing.placement = if existing.reason == purpose {
                existing.placement.or(request)
            } else {
                request
            };
            existing.reason = purpose;
            existing.band_target = band_target;
            return;
        }
        let preference = player.loan_destination_preference();
        self.transfer_plan
            .loan_out_candidates
            .push(LoanOutCandidate {
                placement: request,
                player_id,
                reason: purpose,
                status: LoanOutStatus::Identified,
                // This search explicitly offers football in exchange for
                // the loan. A board decision can still set a paid price.
                loan_fee: matches!(
                    purpose,
                    LoanOutReason::NeedsGameTime | LoanOutReason::NeedsFirstTeamMinutes
                )
                .then_some(0.0),
                preferred_destination: preference,
                from_pathway: true,
                band_target,
            });
    }

    /// Reassess unplaced players at the close, keeping the original quote
    /// and the contacts when the same job still makes sense.
    pub fn on_window_closed(&mut self, date: NaiveDate) {
        self.review_loan_window(date, true, WorldPool::empty());
    }

    /// The two associations need not close together. Defer the "no borrower"
    /// decision until the other market has finished with the same registration.
    /// Review expiring releases before settlement, even between windows.
    pub(crate) fn review_loan_window(
        &mut self,
        date: NaiveDate,
        closing: bool,
        market: WorldPool<'_>,
    ) {
        self.review_pending_releases(date, market);
        if closing {
            for team in &mut self.teams.teams {
                team.on_window_closed();
            }
        } else if self.transfer_plan.deferred_loan_reviews.is_empty() {
            return;
        }
        let deferred = take(&mut self.transfer_plan.deferred_loan_reviews);
        let due = |p: &Player| closing || deferred.contains(&(p.id, p.registration));
        let roles = self.senior_keeper_roles(date);
        let mut renew = FxHashSet::default();
        for p in self.teams.iter().flat_map(|t| t.players.iter()) {
            if due(p)
                && p.pathway_stage() == PathwayStage::LoanOut
                && !p.is_on_loan()
                && p.placement_term_available(date)
                && !roles.contains(p.id)
                && roles.emergency != Some(p.id)
                && !self.transfer_plan.keeps_in_the_side(p, date)
                && (p.needs_loan_minutes()
                    || p.mind.career.objective.is_some_and(|a| {
                        a.club == self.id && a.review >= date && a.accepts_placement()
                    }))
                && LoanAssetGuard::willingness_for(self, p, date).entertains()
            {
                renew.insert(p.id);
            }
        }
        for team in &mut self.teams.teams {
            for p in &mut team.players.players {
                if !due(p)
                    || p.is_on_loan()
                    || p.pathway_stage() != PathwayStage::LoanOut
                    || p.move_is_agreed()
                {
                    continue;
                }
                if market.negotiating_loan(self.id, p.id, p.registration) {
                    self.transfer_plan
                        .deferred_loan_reviews
                        .push((p.id, p.registration));
                    continue;
                }
                let candidate = self
                    .transfer_plan
                    .loan_out_candidates
                    .iter_mut()
                    .find(|c| c.player_id == p.id);
                if candidate
                    .as_ref()
                    .is_some_and(|c| c.status == LoanOutStatus::Negotiating)
                {
                    continue;
                }
                let (decision, reason) =
                    if let Some(c) = candidate.filter(|_| renew.contains(&p.id)) {
                        if let Some(job) = &mut c.placement {
                            job.review_on = date;
                        }
                        if let Some(plan) = &mut p.plan {
                            plan.defer_review(date, PlayerPlan::SHORT_REVIEW_DAYS);
                        }
                        ("renew", "blocked")
                    } else {
                        p.on_pathway_loan_lapsed(self.id, date);
                        // Keep recent contacts dormant for a compatible reassessment.
                        self.transfer_plan
                            .loan_out_candidates
                            .retain(|c| c.player_id != p.id);
                        self.transfer_plan.loan_broadcasts.remove(&p.id);
                        ("withdraw", "window_review")
                    };
                LoanLook::review(
                    date,
                    self.id,
                    team.team_type,
                    p,
                    decision,
                    reason,
                    p.plan().map(|plan| plan.review_on),
                );
            }
        }
    }

    /// A mandate has ended, because the man it was written for has left.
    ///
    /// The club states the fact and hands it to the board, which decides
    /// what to do with it — what it writes down, what it takes off the
    /// next hearing, and whose record it lands on. Nobody the club did not
    /// pay for closes a mandate: a free arrival and an academy graduate
    /// carry one for the passes that read it, and there is no money in it
    /// to answer for.
    pub fn on_mandate_ended(&mut self, player: &Player, exit: MandateExit, date: NaiveDate) {
        if let Some(plan) = &player.plan
            && (plan.mandate.is_purchase() || plan.mandate.prospect_appraisal.is_some())
        {
            self.finance
                .development
                .acquire(player.id, plan.started, Some(plan.mandate), None, 0);
        }
        if matches!(exit, MandateExit::Released | MandateExit::Retired)
            && let Some(holding) = self.finance.development.active(player.id)
        {
            holding.released = Some(date);
        }
        let Some(mandate) = player.mandate().filter(|m| m.is_purchase()) else {
            return;
        };
        let (delivered, _) = player.delivered_minutes();
        self.on_mandate_closed(player.id, *mandate, delivered, exit, date);
    }

    /// The same fact, stated by a caller that already has the mandate in
    /// hand — the surplus trim reaches the player inside a mutable team
    /// borrow and cannot hold the board at the same time.
    pub fn on_mandate_closed(
        &mut self,
        player_id: u32,
        mandate: SigningMandate,
        delivered: f32,
        exit: MandateExit,
        date: NaiveDate,
    ) {
        let outcome = MandateOutcome::close(player_id, &mandate, delivered, exit, date);
        if outcome.loss > 0.0 {
            self.record_affair(
                ClubAffair::MandateWrittenOff {
                    player_id,
                    loss: outcome.loss as i64,
                },
                date,
            );
        }
        self.board.on_mandate_closed(outcome);
    }

    /// A first choice's shirt has come free and `heir` now holds it: he
    /// moves up a rung of the pathway with it.
    pub(crate) fn promote_into_the_shirt(&mut self, heir: u32, date: NaiveDate) {
        let club_id = self.id;
        for team in self.teams.teams.iter_mut() {
            if let Some(player) = team.players.find_mut(heir) {
                // A man already read as a starter has no rung to climb, and
                // a staged loan is a decision in flight that a sale
                // elsewhere does not quietly undo.
                let stage = player.pathway_stage();
                if player.is_on_loan()
                    || stage.is_terminal()
                    || matches!(
                        stage,
                        PathwayStage::Starter | PathwayStage::Core | PathwayStage::LoanOut
                    )
                {
                    break;
                }
                let from = player.plan.as_ref().map(|p| p.stage);
                let to = from.unwrap_or(PathwayStage::Prospect).promoted();
                let fresh = player.default_plan(PlayerPlanRole::CompeteForStarting, to, date);
                match player.plan.as_mut() {
                    Some(plan) => {
                        plan.move_to(to, date, PlayerPlan::SHORT_REVIEW_DAYS);
                    }
                    None => {
                        player.assign_pathway(club_id, fresh, date);
                    }
                }
                if from != Some(to) {
                    player.on_pathway_stage_changed(club_id, from, to, date);
                }
                break;
            }
        }
    }

    /// Move one player off the first-team roster onto the reserve side.
    /// The consequence of a pathway decision, never a weekly sweep.
    fn demote_to_reserve(&mut self, player_id: u32, date: NaiveDate) {
        let Some(main_idx) = self.teams.main_index() else {
            return;
        };
        let Some(reserve_idx) = self
            .teams
            .index_of_type(TeamType::Reserve)
            .or_else(|| self.teams.index_of_type(TeamType::B))
            .or_else(|| self.teams.index_of_type(TeamType::Second))
        else {
            return;
        };
        SquadManager::execute_moves(
            &mut self.teams.teams,
            main_idx,
            reserve_idx,
            &[player_id],
            date,
        );
    }

    /// Per-group `(group, best observable level, every level)` for one
    /// squad — the depth chart the pathway reads standing off.
    fn group_standing(
        team: &Team,
        date: NaiveDate,
    ) -> Vec<(PlayerFieldPositionGroup, u8, Vec<u8>)> {
        PlayerFieldPositionGroup::ALL
            .iter()
            .map(|&group| {
                let levels: Vec<u8> = team
                    .players
                    .iter()
                    .filter(|p| {
                        p.positions
                            .primary()
                            .is_some_and(|s| s.position_group() == group)
                            && !p.is_on_loan()
                    })
                    .map(|p| AbilityEstimator::level_on(p, date))
                    .collect();
                let best = levels.iter().copied().max().unwrap_or(0);
                (group, best, levels)
            })
            .collect()
    }

    /// The signing role the club would have written for a man it already
    /// has — for the one pass that backfills a pathway onto an existing
    /// squad.
    fn role_for_existing(signals: &PathwaySignals) -> PlayerPlanRole {
        if signals.band >= PathwayReview::STARTER_BAND {
            PlayerPlanRole::ImmediateStarter
        } else if signals.band >= PathwayReview::ROTATION_BAND {
            PlayerPlanRole::DepthRotation
        } else if signals.runway >= PathwayReview::DEVELOP_RUNWAY {
            PlayerPlanRole::Development
        } else {
            PlayerPlanRole::DepthRotation
        }
    }
}

/// Monthly pathway review and the on-demand window/mandate hooks.
///
/// Inputs: each contracted player's plan, playing evidence and the club brief.
/// Decisions: stage revisions, loan staging and promotion/demotion of a shirt.
/// Application belongs to `Club::on_pathway_loan_staged*`,
/// `Club::promote_into_the_shirt` and `Club::demote_to_reserve`.
pub(crate) struct PathwaySystem;

impl SystemMeta for PathwaySystem {
    fn id(&self) -> SystemId {
        SystemId::new("squad.pathway")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }
}

impl ClubSystem for PathwaySystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        club.teams.notice_peer_progress(club.id, ctx.date());
        club.review_pathways(ctx.date());
        SystemOutcome::new(0, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::player::squad::plan::{OwnershipObjective, PlanMilestone};
    use crate::club::player::statistics::TestDisplay;
    use crate::club::tick::squad::{DepartedPlayer, DepartureKind};
    use crate::league::Season;
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::transfers::loan::agreement::LoanMoney;
    use crate::transfers::pipeline::LoanDestinationPreference;
    use crate::transfers::tests::kit::{TestClub, TestPlayer, TestTeam};
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, ContractType, PersonAttributes,
        PlayerAttributes, PlayerClubContract, PlayerCollection, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, PlayerSquadStatus, PlayerStatCompetitionKind,
        PlayerStatLedgerEntry, PlayerStatistics, PlayerStatusType, StaffCollection, TeamBuilder,
        TeamCollection, TeamReputation, TrainingSchedule,
    };
    use chrono::{Duration, NaiveTime};
    use std::sync::Arc;

    struct Fx;

    impl Fx {
        fn development_side(placement: TeamType) -> Club {
            let date = Self::date();
            let expiry = date + Duration::days(PlayerPlan::REVIEW_DAYS + 7);
            let mut player = TestPlayer::new(1)
                .on(date)
                .age(19)
                .contract_until(10_000, expiry)
                .build();
            // The import documents eleven appearances at this level, without a grade.
            TestDisplay::at_level(&mut player, date, 90);
            let mut row = player.statistics.appearance_evidence()[0].clone();
            let context = Arc::make_mut(&mut row.context);
            context.team_type = Some(placement);
            context.club_id = Some(100);
            context.team_id = Some(21);
            row.appearances = 11;
            row.starts = None;
            row.minutes = None;
            row.performance = None;
            player.statistics = PlayerStatistics::default();
            player.statistics.add_appearance_evidence(row);
            let cover = TestPlayer::new(2)
                .on(date)
                .ability(140)
                .proven()
                .contract_until(25_000, expiry)
                .build();
            TestClub::new(100)
                .teams(vec![
                    TestTeam::new(10).reputation(9000).build(),
                    TestTeam::new(21)
                        .team_type(placement)
                        .players(vec![player, cover])
                        .build(),
                ])
                .build()
        }

        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 5, 1).unwrap()
        }

        fn signals(band: f32, runway: f32) -> PathwaySignals {
            PathwaySignals {
                band,
                upside_gap: 12,
                runway,
                starter_share: 0.2,
                appearances_tracked: 20,
                contract_days: 900,
                clears_promotion_bar: band >= 0.85,
                rank_in_group: 1,
                gap_to_best: 4,
                spell_band: band,
                home_share: None,
            }
        }

        fn plan(loans_used: u8) -> PlayerPlan {
            let mut plan = PlayerPlan::from_existing(
                PlayerPlanRole::Development,
                PathwayStage::LoanOut,
                PlayerFieldPositionGroup::Midfielder,
                20,
                Self::date(),
            );
            plan.loans_used = loans_used;
            plan
        }

        fn player(id: u32, ca: u8, age: u8) -> Player {
            let attrs = PlayerAttributes {
                current_ability: ca,
                potential_ability: ca.saturating_add(20),
                condition: 10_000,
                ..Default::default()
            };
            let mut contract =
                PlayerClubContract::new(20_000, NaiveDate::from_ymd_opt(2031, 6, 30).unwrap());
            contract.squad_status = PlayerSquadStatus::FirstTeamSquadRotation;
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("P".into(), format!("{id}")))
                .birth_date(NaiveDate::from_ymd_opt(2026 - age as i32, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::flat_for_ability(ca))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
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

        /// The first team's coach draws his plan, the player is sold, and
        /// the club is told.
        fn sell(club: &mut Club, player_id: u32) {
            club.teams.teams[0].revise_coach_squad_plan(Self::date(), None);
            let departed =
                DepartedPlayer::read(club, player_id, DepartureKind::Sold, Self::date()).unwrap();
            club.teams.teams[0].players.take_player(&player_id);
            club.on_player_departed(&departed);
        }

        fn club(players: Vec<Player>) -> Club {
            let team = TeamBuilder::new()
                .id(10)
                .league_id(Some(1))
                .club_id(100)
                .name("t".into())
                .slug("t".into())
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(500, 500, 500))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap();
            Club::new(
                100,
                "Club".to_string(),
                Location::new(1),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![team]),
                ClubFacilities::default(),
            )
        }
    }

    #[test]
    fn ungraded_development_football_leaves_the_striker_eligible_for_renewal() {
        let date = Fx::date();
        for placement in [
            TeamType::Second,
            TeamType::B,
            TeamType::Reserve,
            TeamType::U19,
        ] {
            let mut club = Fx::development_side(placement);
            club.review_pathways(date);
            let p = club.teams.teams[1].players.find(1).unwrap();
            let contract = p.contract.as_ref().unwrap();
            assert_eq!(contract.contract_type, ContractType::FullTime);
            let plan = p.plan().unwrap();
            assert_eq!(plan.intention.shirt, Some(PlayerPositionType::Striker));
            assert_eq!(plan.intention.milestone, PlanMilestone::SeniorStandard);
            assert!(plan.review_on > date);
            assert!(plan.intention.wants_extension(contract.expiration));
            if !placement.is_youth() {
                assert_eq!(plan.intention.objective, OwnershipObjective::Assess);
                assert_eq!(plan.stage, PathwayStage::Reassess);
            }
        }
    }

    #[test]
    fn near_expiry_requires_observed_football_to_end_a_development_plan() {
        for observed in [false, true] {
            let mut club = Fx::development_side(TeamType::Second);
            club.review_pathways(Fx::date());
            let player = club.teams.teams[1].players.find_mut(1).unwrap();
            let review = player.plan().unwrap().review_on;
            if observed {
                TestDisplay::growing(player, review, 60, 30);
                player.happiness.eligible_official_matches_since_join = 8;
                player.happiness.official_minutes_since_join = 720;
            }
            club.review_pathways(review);
            let p = club.teams.teams[1].players.find(1).unwrap();
            let plan = p.plan().unwrap();
            let contract = p.contract.as_ref().unwrap();
            assert_eq!(
                plan.intention.wants_extension(contract.expiration),
                !observed
            );
            assert!(!contract.is_transfer_listed);
            if observed {
                assert_eq!(plan.stage, PathwayStage::MoveOn);
                assert_eq!(plan.intention.objective, OwnershipObjective::Sell);
            } else {
                assert_eq!(plan.stage, PathwayStage::Reassess);
                assert_eq!(plan.intention.objective, OwnershipObjective::Assess);
                assert!(plan.review_on > review);
            }
        }
    }

    /// The monthly pass, end to end, at a club that trades: a good
    /// first-teamer with his best years behind the horizon is staged for
    /// sale. A census that never prints this row means the pass is not
    /// reaching him, not that no such player exists.
    #[test]
    fn the_monthly_pass_stages_a_trading_clubs_peak_first_teamer() {
        let mut club = Fx::club(vec![Fx::player(1, 130, 30)]);
        club.philosophy = ClubPhilosophy::DevelopAndSell;
        club.review_pathways(Fx::date());
        club.review_pathways(Fx::date() + chrono::Duration::days(PlayerPlan::REVIEW_DAYS));

        let player = club.teams.teams[0].players.find(1).unwrap();
        assert_eq!(
            player.pathway_stage(),
            PathwayStage::SellAtPeak,
            "the club sells him at his peak; his stage is {:?}",
            player.pathway_stage()
        );
    }

    #[test]
    fn a_standout_spell_brings_him_back_into_the_reckoning() {
        let verdict = PathwayReview::after_loan(
            LoanSpellVerdict::Standout,
            &Fx::signals(0.95, 0.8),
            &Fx::plan(1),
            &ClubPhilosophy::Balanced,
        );
        assert_eq!(verdict.stage, Some(PathwayStage::Starter));
        assert!(
            verdict.promise.is_some(),
            "a standout returnee is promised a shirt"
        );
    }

    #[test]
    fn a_standout_nobody_can_get_past_is_cashed_in_by_a_trading_club() {
        let mut signals = Fx::signals(0.95, 0.8);
        signals.rank_in_group = 3;
        signals.gap_to_best = 10;
        let verdict = PathwayReview::after_loan(
            LoanSpellVerdict::Standout,
            &signals,
            &Fx::plan(1),
            &ClubPhilosophy::DevelopAndSell,
        );
        assert_eq!(verdict.stage, Some(PathwayStage::SellAtPeak));
    }

    #[test]
    fn a_steady_spell_buys_another_season_away_while_there_is_time_for_one() {
        let young = PathwayReview::after_loan(
            LoanSpellVerdict::Steady,
            &Fx::signals(0.4, 0.8),
            &Fx::plan(1),
            &ClubPhilosophy::Balanced,
        );
        assert_eq!(
            young.loan_purpose,
            Some(LoanOutReason::NeedsFirstTeamMinutes)
        );

        let older = PathwayReview::after_loan(
            LoanSpellVerdict::Steady,
            &Fx::signals(0.4, 0.3),
            &Fx::plan(1),
            &ClubPhilosophy::Balanced,
        );
        assert_eq!(older.stage, Some(PathwayStage::MoveOn));
    }

    #[test]
    fn a_failed_spell_needs_a_different_level_and_remaining_upside() {
        let first = PathwayReview::after_loan(
            LoanSpellVerdict::Struggled,
            &Fx::signals(0.3, 0.9),
            &Fx::plan(0),
            &ClubPhilosophy::Balanced,
        );
        assert_eq!(first.loan_purpose, Some(LoanOutReason::BlockedByDepth));

        let repeat = PathwayReview::after_loan(
            LoanSpellVerdict::Struggled,
            &Fx::signals(0.3, 0.9),
            &Fx::plan(2),
            &ClubPhilosophy::Balanced,
        );
        assert_eq!(repeat.loan_purpose, Some(LoanOutReason::BlockedByDepth));
        let mut signals = Fx::signals(0.3, 0.9);
        signals.upside_gap = 2;
        let exhausted = PathwayReview::after_loan(
            LoanSpellVerdict::Struggled,
            &signals,
            &Fx::plan(2),
            &ClubPhilosophy::Balanced,
        );
        assert_eq!(exhausted.stage, Some(PathwayStage::MoveOn));
    }

    #[test]
    fn a_spell_too_short_to_read_changes_nothing() {
        let verdict = PathwayReview::after_loan(
            LoanSpellVerdict::Inconclusive,
            &Fx::signals(0.5, 0.8),
            &Fx::plan(1),
            &ClubPhilosophy::Balanced,
        );
        assert_eq!(verdict.stage, None);
    }

    /// A boy in an age-group side has three rungs, and none of them is
    /// the market. The senior tables read a short youth deal and a modest
    /// ceiling as a club out of patience, which is not a thing a club is
    /// with a seventeen-year-old.
    #[test]
    fn a_youth_squad_player_never_reaches_the_market_from_the_monthly_pass() {
        let mut modest = Fx::signals(0.1, 0.9);
        modest.contract_days = 200;
        modest.upside_gap = 1;
        modest.clears_promotion_bar = false;
        assert_eq!(
            PathwayReview::next_stage(
                PathwayStage::Academy,
                &modest,
                &Fx::plan(0),
                &ClubPhilosophy::Balanced,
                true,
                0.0,
                Fx::date(),
            ),
            PathwayStage::Academy
        );
        assert_eq!(
            PathwayReview::next_stage(
                PathwayStage::Academy,
                &modest,
                &Fx::plan(0),
                &ClubPhilosophy::Balanced,
                false,
                0.0,
                Fx::date(),
            ),
            PathwayStage::MoveOn,
            "the same reading of a senior contract IS a club out of patience"
        );
    }

    /// A trading club with a first-team man whose best years are behind
    /// the horizon it trades against. Every other club holds him.
    #[test]
    fn a_trading_club_stages_its_peak_first_teamer_for_sale() {
        let mut peaked = Fx::signals(0.9, 0.4);
        peaked.starter_share = 0.8;
        assert_eq!(
            PathwayReview::next_stage(
                PathwayStage::Starter,
                &peaked,
                &Fx::plan(0),
                &ClubPhilosophy::DevelopAndSell,
                false,
                0.0,
                Fx::date(),
            ),
            PathwayStage::SellAtPeak
        );
        assert_eq!(
            PathwayReview::next_stage(
                PathwayStage::Starter,
                &peaked,
                &Fx::plan(0),
                &ClubPhilosophy::Balanced,
                false,
                0.0,
                Fx::date(),
            ),
            PathwayStage::Starter,
            "a club that does not trade keeps its starter"
        );
    }

    /// He clears the first team's own bar, so the club stops calling him
    /// an academy boy.
    #[test]
    fn a_youth_player_who_clears_the_bar_becomes_a_prospect() {
        let mut ready = Fx::signals(0.5, 0.9);
        ready.clears_promotion_bar = true;
        assert_eq!(
            PathwayReview::next_stage(
                PathwayStage::Academy,
                &ready,
                &Fx::plan(0),
                &ClubPhilosophy::Balanced,
                true,
                0.0,
                Fx::date(),
            ),
            PathwayStage::Prospect
        );
    }

    /// The price the verdict named has to reach the one place a seller's
    /// ask is built, or the market quotes a different number.
    #[test]
    fn the_verdict_multiple_is_what_the_ledger_asks() {
        let mut club = Fx::club(vec![Fx::player(1, 40, 30)]);
        club.review_pathways(Fx::date());
        let player = club.teams.teams[0].players.find_mut(1).unwrap();
        player.happiness.eligible_official_matches_since_join = 30;
        player.happiness.starts_since_join = 2;
        player.happiness.official_minutes_since_join = 200;
        let spell = player.loan_spell_record(Fx::date());
        club.on_loanee_returned(1, &spell, 0.5, 0.1, Fx::date(), None);

        let player = club.teams.teams[0].players.find(1).unwrap();
        assert_eq!(
            player.plan.as_ref().and_then(|p| p.asking_multiple),
            Some(0.7),
            "a failed spell prices him at what the club would take"
        );
    }

    #[test]
    fn the_purpose_the_club_had_in_mind_reaches_the_candidate() {
        let mut club = Fx::club((1..=6).map(|id| Fx::player(id, 30, 20)).collect());
        club.on_pathway_loan_staged(1, LoanOutReason::UnsettledAbroad, Fx::date());

        let candidate = club
            .transfer_plan
            .loan_out_candidates
            .iter()
            .find(|c| c.player_id == 1)
            .expect("the club staged him");
        assert_eq!(candidate.reason, LoanOutReason::UnsettledAbroad);
        let player = club.teams.teams[0].players.find(1).unwrap();
        assert_eq!(player.pathway_stage(), PathwayStage::LoanOut);
        assert_eq!(
            player.loan_purpose(),
            Some(LoanOutReason::UnsettledAbroad),
            "the purpose is held on the pathway, not re-derived downstream"
        );
    }

    #[test]
    fn the_monthly_review_writes_a_pathway_for_a_squad_that_had_none() {
        let mut club = Fx::club(vec![Fx::player(1, 140, 26), Fx::player(2, 70, 20)]);
        assert!(club.teams.teams[0].players.find(1).unwrap().plan.is_none());

        club.review_pathways(Fx::date());

        for id in [1, 2] {
            assert!(
                club.teams.teams[0].players.find(id).unwrap().plan.is_some(),
                "every contracted player carries the intention the club has for him"
            );
        }
    }

    #[test]
    fn new_shape_refreshes_the_shirt_before_the_monthly_deadline() {
        let date = Fx::date();
        let mut club = Fx::club(vec![Fx::player(1, 120, 21)]);
        let main = club.teams.main_mut().unwrap();
        main.tactics = Some(crate::Tactics::new(crate::MatchTacticType::T442));
        main.revise_coach_squad_plan(date, None);
        club.refresh_ownership(date);
        let before = club
            .teams
            .main()
            .unwrap()
            .players
            .find(1)
            .unwrap()
            .plan()
            .unwrap()
            .clone();
        let tomorrow = date + chrono::Duration::days(1);
        let main = club.teams.main_mut().unwrap();
        main.tactics = Some(crate::Tactics::new(crate::MatchTacticType::T4231));
        main.revise_coach_squad_plan(tomorrow, None);
        club.refresh_ownership(tomorrow);
        let player = club.teams.main().unwrap().players.find(1).unwrap();
        let plan = player.plan().unwrap();
        assert_ne!(before.last_context, plan.last_context);
        let shirt = club
            .teams
            .main()
            .unwrap()
            .staffs
            .head_coach()
            .squad_plan
            .entry(1)
            .and_then(|e| e.shirt)
            .unwrap_or_else(|| player.position());
        assert_eq!(plan.intention.shirt, Some(shirt));
        assert_ne!(before.intention.shirt, plan.intention.shirt);
        assert_eq!(plan.mandate, before.mandate);
    }

    #[test]
    fn ownership_review_depends_only_on_observed_football_and_preserves_a_confirmed_stage() {
        let date = Fx::date();
        let mut club = Fx::club(vec![Fx::player(1, 120, 21), Fx::player(2, 140, 28)]);
        let player = club.teams.main_mut().unwrap().players.find_mut(1).unwrap();
        player.on_squad_role_promised(PromisedSquadStatus::FirstTeamRegular, date, 180);
        player.happiness.official_minutes_since_join = 247;
        player.happiness.eligible_official_matches_since_join = 4;
        club.review_pathways(date);
        let mut copy = club.clone();
        let p = copy.teams.teams[0].players.find_mut(1).unwrap();
        p.player_attributes.current_ability = 1;
        p.player_attributes.potential_ability = 200;
        let due = date + chrono::Duration::days(PlayerPlan::REVIEW_DAYS);
        for c in [&mut club, &mut copy] {
            c.review_pathways(due);
        }
        let player = club.teams.teams[0].players.find(1).unwrap();
        let plan = player.plan().unwrap();
        let other = copy.teams.teams[0].players.find(1).unwrap().plan().unwrap();
        assert_eq!((plan.intention, plan.stage), (other.intention, other.stage));
        let snapshot = (
            plan.stage_since,
            plan.intention,
            plan.revisions.len(),
            player.happiness.official_minutes_since_join,
            player
                .contract
                .as_ref()
                .unwrap()
                .promised_squad_status
                .clone(),
        );
        club.review_pathways(due);
        let player = club.teams.teams[0].players.find(1).unwrap();
        let plan = player.plan().unwrap();
        assert_eq!(
            snapshot,
            (
                plan.stage_since,
                plan.intention,
                plan.revisions.len(),
                player.happiness.official_minutes_since_join,
                player
                    .contract
                    .as_ref()
                    .unwrap()
                    .promised_squad_status
                    .clone(),
            )
        );
    }

    /// The other half of the Vítek shape, seen from the pathway.
    ///
    /// A man the club paid a large fee for, two seasons in and playing
    /// nothing, is behind the promise it made him — not surplus. The
    /// monthly pass asks the board what it will do about the money, and a
    /// solvent board that would have to write off most of his book lends
    /// him out instead of putting him on the market. He leaves the pass
    /// on the loan list, not the transfer list.
    #[test]
    fn a_purchase_behind_its_promise_is_lent_out_not_listed() {
        use crate::club::board::mandate::{MandateAuthor, MandatePurpose, SigningMandate};

        // Well behind the men in his group, so nobody reads him as a star
        // the club would not lend.
        let mut club = Fx::club(vec![
            Fx::player(1, 120, 26),
            Fx::player(2, 150, 28),
            Fx::player(3, 150, 28),
            Fx::player(4, 150, 28),
            Fx::player(5, 150, 28),
            Fx::player(6, 150, 28),
        ]);
        let signed = Fx::date() - chrono::Duration::days(730);
        if let Some(player) = club.teams.teams[0].players.find_mut(1) {
            player.plan = Some(PlayerPlan::from_mandate(
                SigningMandate::new(
                    MandatePurpose::Heir {
                        incumbent_id: 2,
                        handover: Fx::date() + chrono::Duration::days(730),
                    },
                    PlayerFieldPositionGroup::Midfielder,
                    24,
                    signed,
                    MandateAuthor::Manager,
                )
                .with_money(40_000_000.0, 4_000_000.0),
                signed,
            ));
            // Two seasons of not being picked, and the club has watched
            // enough of them for the share to mean something.
            player.happiness.starter_ratio = 0.02;
            player.happiness.appearances_tracked = 40;
        }

        club.review_pathways(Fx::date());

        let player = club.teams.teams[0].players.find(1).unwrap();
        assert_eq!(
            player.pathway_stage(),
            PathwayStage::LoanOut,
            "a forty-million asset behind schedule is lent, not written off"
        );
        assert!(
            !player.statuses.has(PlayerStatusType::Lst),
            "and never put on the market at a fifth of his book"
        );
        assert!(
            club.transfer_plan
                .loan_out_candidates
                .iter()
                .any(|c| c.player_id == 1),
            "the intention has to reach the loan market to be one"
        );
    }

    #[test]
    fn selling_a_starter_moves_his_successor_up_a_rung() {
        // The heir is squad depth at this club's own level, not another
        // man of the same standing — that is what makes him the heir
        // rather than a second starter.
        let mut club = Fx::club(vec![Fx::player(1, 140, 28), Fx::player(2, 30, 22)]);
        club.review_pathways(Fx::date());
        let heir_before = club.teams.teams[0].players.find(2).unwrap().pathway_stage();
        assert_eq!(heir_before, PathwayStage::Rotation, "precondition");

        Fx::sell(&mut club, 1);

        let heir_after = club.teams.teams[0].players.find(2).unwrap().pathway_stage();
        assert_ne!(
            heir_after, heir_before,
            "the man behind him moves up when the shirt comes free"
        );
        assert_eq!(heir_after, heir_before.promoted());
    }

    /// A staged loan is a decision with a window on it. Before the
    /// window closed it, `LoanOut` was the one stage nothing moved a
    /// player off — so a boy nobody took carried `loan_push` 1.0 and a
    /// full parent subsidy for the rest of his career.
    #[test]
    fn a_staged_loan_nobody_took_lapses_when_the_window_shuts() {
        let mut club = Fx::club((1..=6).map(|id| Fx::player(id, 30, 20)).collect());
        club.on_pathway_loan_staged(1, LoanOutReason::NeedsGameTime, Fx::date());
        club.teams.teams[0]
            .players
            .find_mut(1)
            .unwrap()
            .statuses
            .add(Fx::date(), PlayerStatusType::Loa);
        assert_eq!(
            {
                let staged = club.teams.teams[0].players.find(1).unwrap();
                LoanMoney::parent_desire(staged.pathway_stage(), staged.loan_purpose())
            },
            1.0,
            "precondition: the parent is funding the spell it arranged"
        );

        club.on_window_closed(Fx::date() + chrono::Duration::days(30));

        let player = club.teams.teams[0].players.find(1).unwrap();
        assert_eq!(player.pathway_stage(), PathwayStage::Reassess);
        assert_eq!(
            LoanMoney::parent_desire(player.pathway_stage(), player.loan_purpose()),
            0.0,
            "a loan that never happened is not one the parent is paying for"
        );
        assert!(
            !player.statuses.has(PlayerStatusType::Loa),
            "the badge said he was on his way out"
        );
        assert!(
            club.transfer_plan.loan_out_candidates.is_empty(),
            "and so did the row"
        );
    }

    /// The pathway-staged row is the club's held intention, so a window
    /// reset must not drop it while the stage survives.
    #[test]
    fn a_window_reset_keeps_the_rows_the_pathway_staged() {
        let mut club = Fx::club((1..=6).map(|id| Fx::player(id, 30, 20)).collect());
        club.on_pathway_loan_staged(1, LoanOutReason::NeedsGameTime, Fx::date());
        club.transfer_plan
            .loan_out_candidates
            .push(LoanOutCandidate {
                placement: None,
                player_id: 2,
                reason: LoanOutReason::Surplus,
                status: LoanOutStatus::Identified,
                loan_fee: None,
                preferred_destination: LoanDestinationPreference::Any,
                from_pathway: false,
                band_target: None,
            });

        club.transfer_plan.reset_for_window();

        let ids: Vec<u32> = club
            .transfer_plan
            .loan_out_candidates
            .iter()
            .map(|c| c.player_id)
            .collect();
        assert_eq!(ids, vec![1]);
    }

    #[test]
    fn a_route_that_never_asked_does_not_stage_a_man_the_club_holds() {
        let mut club = Fx::club(vec![Fx::player(1, 140, 27), Fx::player(2, 138, 27)]);
        if let Some(player) = club.teams.teams[0].players.find_mut(1) {
            player.happiness.starter_ratio = 0.95;
            player.happiness.appearances_tracked = 40;
        }

        club.on_pathway_loan_staged(1, LoanOutReason::Surplus, Fx::date());

        let player = club.teams.teams[0].players.find(1).unwrap();
        assert_ne!(player.pathway_stage(), PathwayStage::LoanOut);
        assert!(club.transfer_plan.loan_out_candidates.is_empty());
    }

    #[test]
    fn the_team_sheet_holds_a_man_the_depth_chart_would_let_go() {
        let mut club = Fx::club(vec![
            Fx::player(1, 110, 27),
            Fx::player(2, 170, 28),
            Fx::player(3, 170, 28),
            Fx::player(4, 170, 28),
            Fx::player(5, 170, 28),
            Fx::player(6, 170, 28),
        ]);
        club.on_pathway_loan_staged(1, LoanOutReason::Surplus, Fx::date());
        assert_eq!(
            club.teams.teams[0].players.find(1).unwrap().pathway_stage(),
            PathwayStage::LoanOut,
            "precondition: well behind the best and out of the side, he can go"
        );

        let mut club = Fx::club(vec![
            Fx::player(1, 110, 27),
            Fx::player(2, 170, 28),
            Fx::player(3, 170, 28),
            Fx::player(4, 170, 28),
            Fx::player(5, 170, 28),
            Fx::player(6, 170, 28),
        ]);
        if let Some(player) = club.teams.teams[0].players.find_mut(1) {
            player.happiness.starter_ratio = 0.9;
            player.happiness.appearances_tracked = 40;
        }
        club.on_pathway_loan_staged(1, LoanOutReason::Surplus, Fx::date());
        assert_ne!(
            club.teams.teams[0].players.find(1).unwrap().pathway_stage(),
            PathwayStage::LoanOut
        );
    }

    #[test]
    fn a_later_staff_recommendation_can_reopen_a_returnees_search() {
        use crate::club::board::mandate::{MandateAuthor, MandatePurpose};
        use crate::club::player::mind::GoalKind;
        use crate::club::player::mind::objective::{Action, Measure, Objective};
        use crate::transfers::TransferListingType;
        use crate::transfers::loan::LoanPipeline;
        use crate::transfers::tests::kit::TestCountry;
        let day = Fx::date();
        let back = day + Duration::days(270);
        let summer = back + Duration::days(48);
        for permanent in [true, false] {
            let mut club = Fx::club(
                (1..=6)
                    .map(|id| Fx::player(id, if id == 1 { 84 } else { 145 }, 20))
                    .collect(),
            );
            let p = club.teams.teams[0].players.find_mut(1).unwrap();
            let mandate = SigningMandate::new(
                MandatePurpose::Prospect,
                p.position().position_group(),
                p.age(day),
                day,
                MandateAuthor::Board,
            );
            p.assign_pathway(100, PlayerPlan::from_mandate(mandate, day), day);
            p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::DecentYoungster;
            p.last_transfer_date = Some(back);
            p.begin_registration();
            p.mind.career.objective = Some(Objective {
                reason: GoalKind::PlayFirstTeamFootball,
                plan: None,
                club: 100,
                action: Action::Move,
                measure: Measure::Minutes,
                baseline: 0,
                progress: 0,
                target: 180,
                chosen: back,
                review: if permanent {
                    summer
                } else {
                    back + Duration::days(21)
                },
                fallback: None,
                strength: 0.8,
            });
            let spell = LoanSpellRecord {
                verdict: LoanSpellVerdict::Successful,
                eligible_fixtures: 23,
                starts: 23,
                appearances: 23,
                minutes: 1817,
                ..p.loan_spell_record(back)
            };
            let decision = LoanReturnVerdict::loan_again(LoanOutReason::BlockedByDepth, 0.8);
            club.apply_loan_return(1, 0, 0, decision, false, None, &spell, 0.0, back);
            assert!(club.transfer_plan.loan_out_candidates.is_empty());
            let p = club.teams.teams[0].players.find_mut(1).unwrap();
            assert_eq!(p.release_decision(100, back), Some(ReleaseGround::Choice));
            // Preseason reassessment clears the old refusal. There is no
            // current run of missed fixtures to trigger the ordinary review.
            p.plan
                .as_mut()
                .unwrap()
                .move_to(PathwayStage::Prospect, back + Duration::days(1), 60);
            assert!(p.protected_acquisition(summer));
            assert!(!p.needs_loan_minutes());
            club.on_pathway_loan_staged(1, LoanOutReason::UnsettledAbroad, summer);
            let mut country = TestCountry::new(1).clubs(vec![club]).build();
            LoanPipeline::process_loan_out_listings(&mut country, summer);
            let row = country
                .transfer_market
                .public_listing(100, 1, TransferListingType::Loan);
            assert_eq!(row.is_some(), !permanent);
            let p = country.clubs[0].teams.teams[0].players.find(1).unwrap();
            assert_eq!(p.released_for_minutes(summer), !permanent);
            assert_eq!(p.pathway_stage() == PathwayStage::LoanOut, !permanent);
        }
    }

    #[test]
    fn a_follow_on_loan_needs_a_fresh_decision_for_the_returned_registration() {
        let day = Fx::date();
        let back = day + Duration::days(270);
        for promised in [false, true] {
            let mut club = Fx::club(
                (1..=6)
                    .map(|id| Fx::player(id, if id == 1 { 84 } else { 145 }, 20))
                    .collect(),
            );
            let p = club.teams.teams[0].players.find_mut(1).unwrap();
            p.plan = Some(Fx::plan(0));
            p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotYetSet;
            p.last_transfer_date = Some(day);
            assert!(club.decide_release(0, 1, day, ReleaseGround::Development));
            let p = club.teams.teams[0].players.find_mut(1).unwrap();
            p.last_transfer_date = Some(back);
            p.begin_registration();
            if promised {
                p.on_squad_role_promised(PromisedSquadStatus::FirstTeamSquadRotation, back, 60);
            }
            assert_eq!(p.release_decision(100, back), Some(ReleaseGround::Owner));
            let spell = LoanSpellRecord {
                verdict: LoanSpellVerdict::Standout,
                eligible_fixtures: 30,
                starts: 26,
                minutes: 2280,
                appearances: 28,
                ..p.loan_spell_record(back)
            };
            let decision = LoanReturnVerdict::loan_again(LoanOutReason::BlockedByDepth, 0.8);
            club.apply_loan_return(1, 0, 0, decision, false, None, &spell, 0.0, back);
            let p = club
                .teams
                .find_team_with_player(1)
                .unwrap()
                .players
                .find(1)
                .unwrap();
            assert_eq!(p.plan().unwrap().loans_used, 1);
            assert_eq!(p.plan().unwrap().last_verdict, Some(spell.verdict));
            let row = club
                .transfer_plan
                .loan_out_candidates
                .iter()
                .find(|c| c.player_id == 1);
            if promised {
                assert!(row.is_none());
                assert_eq!(p.pathway_stage(), PathwayStage::Reassess);
                assert!(!p.released_for_minutes(back));
            } else {
                assert_eq!(row.unwrap().band_target, Some(0.8));
                assert_eq!(p.release_decision(100, back), Some(ReleaseGround::Blocked));
                assert_eq!(p.release_deadline(back), Some(back + Duration::days(28)));
                assert_eq!(p.pathway_stage(), PathwayStage::LoanOut);
                club.transfer_plan.loan_out_candidates.clear();
                let next_window = back + Duration::days(35);
                club.review_return_searches(next_window);
                club.review_return_searches(next_window + Duration::days(7));
                assert_eq!(club.transfer_plan.loan_out_candidates.len(), 1);
                assert_eq!(
                    club.transfer_plan.loan_out_candidates[0].band_target,
                    Some(0.8)
                );
            }
        }
    }

    #[test]
    fn a_third_season_can_build_on_useful_minutes_when_home_remains_blocked() {
        let mut signals = Fx::signals(0.65, 0.8);
        signals.home_share = Some(0.05);
        let verdict = PathwayReview::after_loan(
            LoanSpellVerdict::Successful,
            &signals,
            &Fx::plan(2),
            &ClubPhilosophy::Balanced,
        );
        assert_eq!(verdict.loan_purpose, Some(LoanOutReason::BlockedByDepth));
        assert!(verdict.review_in_days > 0);
    }

    #[test]
    fn a_prior_spell_count_alone_does_not_block_the_next_loan() {
        for loans_used in [0, 3] {
            let mut club = Fx::club((1..=6).map(|id| Fx::player(id, 30, 20)).collect());
            if let Some(player) = club.teams.teams[0].players.find_mut(1) {
                player.plan = Some(Fx::plan(loans_used));
            }

            club.on_pathway_loan_staged(1, LoanOutReason::NeedsFirstTeamMinutes, Fx::date());

            assert!(
                club.transfer_plan
                    .loan_out_candidates
                    .iter()
                    .any(|c| c.player_id == 1),
                "after {loans_used} spells"
            );
        }
    }

    #[test]
    fn a_man_back_from_a_loan_he_started_on_is_read_on_his_own_side() {
        let mut club = Fx::club(vec![
            Fx::player(1, 110, 27),
            Fx::player(2, 170, 28),
            Fx::player(3, 170, 28),
            Fx::player(4, 170, 28),
            Fx::player(5, 170, 28),
            Fx::player(6, 170, 28),
        ]);
        if let Some(player) = club.teams.teams[0].players.find_mut(1) {
            player
                .statistics_history
                .season_ledger
                .push(PlayerStatLedgerEntry {
                    seq_id: 0,
                    season_start_year: Season::from_date(Fx::date()).start_year - 1,
                    team_slug: "borrower".into(),
                    team_name: "Borrower".into(),
                    team_reputation: 3_000,
                    league_slug: "l".into(),
                    league_name: "L".into(),
                    competition_kind: PlayerStatCompetitionKind::League,
                    competition_slug: String::new(),
                    is_loan: true,
                    transfer_fee: None,
                    coverage_days: None,
                    spell_end: None,
                    statistics: PlayerStatistics {
                        played: 34,
                        ..Default::default()
                    },
                });
        }

        club.on_pathway_loan_staged(1, LoanOutReason::NeedsFirstTeamMinutes, Fx::date());

        assert_eq!(
            club.teams.teams[0].players.find(1).unwrap().pathway_stage(),
            PathwayStage::LoanOut,
            "a season starting for the borrower is not a place in this side"
        );
    }

    #[test]
    fn a_rotated_star_behind_his_promise_stays_rather_than_going_out() {
        use crate::club::board::mandate::{MandateAuthor, MandatePurpose, SigningMandate};

        let mut club = Fx::club(vec![Fx::player(1, 145, 26), Fx::player(2, 150, 28)]);
        let signed = Fx::date() - chrono::Duration::days(730);
        if let Some(player) = club.teams.teams[0].players.find_mut(1) {
            player.plan = Some(PlayerPlan::from_mandate(
                SigningMandate::new(
                    MandatePurpose::Rotation,
                    PlayerFieldPositionGroup::Midfielder,
                    24,
                    signed,
                    MandateAuthor::Manager,
                )
                .with_money(40_000_000.0, 4_000_000.0),
                signed,
            ));
            player.happiness.starter_ratio = 0.02;
            player.happiness.appearances_tracked = 40;
        }

        club.review_pathways(Fx::date());

        let player = club.teams.teams[0].players.find(1).unwrap();
        assert_ne!(player.pathway_stage(), PathwayStage::LoanOut);
        assert!(club.transfer_plan.loan_out_candidates.is_empty());
    }

    #[test]
    fn a_sale_with_nobody_behind_him_promotes_nobody() {
        let mut club = Fx::club(vec![Fx::player(1, 140, 28)]);
        club.review_pathways(Fx::date());
        Fx::sell(&mut club, 1);
        assert!(club.teams.teams[0].players.is_empty());
    }

    /// The board kept him off a listing nobody answered because it plays
    /// him. The monthly pass reads his level, not his minutes, and would
    /// list him again with nothing to put on the market.
    #[test]
    fn a_man_the_board_keeps_in_the_side_is_not_moved_on() {
        let starting_veteran = |id: u32| {
            let mut player = Fx::player(id, 30, 35);
            player.happiness.starter_ratio = 0.9;
            player.happiness.appearances_tracked = 30;
            player.plan = Some(PlayerPlan::from_existing(
                PlayerPlanRole::DepthRotation,
                PathwayStage::Rotation,
                PlayerFieldPositionGroup::Midfielder,
                35,
                Fx::date(),
            ));
            player
        };
        let mut club = Fx::club(vec![starting_veteran(1), starting_veteran(2)]);
        club.teams.teams[0].reputation = TeamReputation::new(9_000, 9_000, 9_000);
        club.transfer_plan.kept_in_the_side.insert(1);

        club.review_pathways(Fx::date() + chrono::Duration::days(PlayerPlan::REVIEW_DAYS));

        let listed = |id: u32| {
            club.teams.teams[0]
                .players
                .find(id)
                .unwrap()
                .contract
                .as_ref()
                .unwrap()
                .is_transfer_listed
        };
        let stage = |id: u32| {
            club.teams.teams[0]
                .players
                .find(id)
                .unwrap()
                .pathway_stage()
        };
        assert_eq!(
            stage(2),
            PathwayStage::MoveOn,
            "precondition: anyone else in his place is moved on"
        );
        assert!(!listed(2));
        assert_eq!(stage(1), PathwayStage::Rotation);
        assert!(!listed(1));
    }

    /// A second monthly review on the same evidence changes no plan.
    #[test]
    fn a_second_monthly_review_keeps_the_same_plan() {
        let snapshot = |club: &Club| {
            club.teams
                .teams
                .iter()
                .flat_map(|team| team.players.players.iter())
                .find(|player| player.id == 1)
                .and_then(|player| player.plan.as_ref())
                .map(|plan| {
                    (
                        plan.stage,
                        plan.stage_since,
                        plan.review_on,
                        plan.revisions.len(),
                    )
                })
        };
        let mut club = Fx::club(vec![Fx::player(1, 100, 20)]);

        club.review_pathways(Fx::date());
        let first = snapshot(&club);
        assert!(first.is_some(), "the monthly review writes a plan");
        club.review_pathways(Fx::date());

        assert_eq!(snapshot(&club), first);
    }
}
