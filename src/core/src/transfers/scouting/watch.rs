//! Year-round performance-breakout watch — the one talent watch a club
//! runs, over everything its scouting network can see.
//!
//! The demand-driven scout pipeline and the listed-star sweep only run
//! inside a transfer window, so a player whose *form* is outrunning his
//! level — a 22-year-old striker top-scoring a second division — could sit
//! for months with zero interest and zero scout monitoring simply because
//! the window was shut and his club had merely loan-listed him.
//!
//! This pass closes that hole. Weekly, regardless of the window, it surfaces
//! genuine breakouts to plausible buyers as **scout monitoring** plus a
//! staff recommendation — the club puts the player on its books and its
//! recruitment department argues for him. It never starts a negotiation:
//! those stay window-gated, so the recorded interest flows through the
//! normal recommendation / meeting / shortlist path once the window opens.
//!
//! The watch covers the whole world through one lens. Candidates come from
//! this country's rosters AND from the shared world snapshot, and every one
//! passes the same gates; what differs is only what a scout can observe
//! from where he stands. A home candidate is corroborated — scoring-chart
//! standing, awards, availability state, a read on his character. A
//! foreigner is judged on the bare output and rating his market summary
//! carries, a strictly harder read. And on the buyer's side the club's
//! scouting NETWORK bounds what it sees at all: reach widens continuously
//! with reputation, so a giant's watch covers the world while a minnow's
//! stops at its own border.
//!
//! Realism is the in-window sweep's: the staged model, read through its one
//! entry, plus [`ListedTargetScreen::evaluate`]'s need — run here with
//! `form_discovery_mode`, so a not-yet-listed breakout can be discovered on
//! form rather than on a for-sale sign. A flat-track scorer in a weak division
//! is league-rep discounted inside the breakout signal and so never clears the
//! bar; a top club still won't monitor a player who is no upgrade, no resale
//! prospect, and fills no need.
//!
//! For competitive youth football, use dated evidence from the side that
//! fielded him, including guests and players since promoted or loaned.
//!
//! Per project convention this hangs off [`ScoutingPass`] rather than a
//! loose function; every type is reached through a `use` at the file header.

pub(crate) mod youth;
use super::watchlist::MarketKnowledge;
use crate::club::player::statistics::RecruitmentObservation;
use crate::club::player::statistics::{RecruitmentExperience, YouthCampaign};
use crate::club::staff::perception::RoleAssessment;
use crate::r#match::squad::selection::TacticalDuty;
#[cfg(feature = "career-census")]
use crate::transfers::loan::observation::LoanLook;
use crate::transfers::pipeline::ReportBasis;
use crate::transfers::pipeline::StaffRecommendations;
use crate::transfers::pipeline::advice::report::AdviceReport;
use crate::transfers::scouting::ScoutingPass;
use crate::transfers::view::player::PlayerView;
use crate::transfers::view::world::ForeignPool;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Ordering;
use youth::YouthLead;

use chrono::{Datelike, NaiveDate, Weekday};

use crate::transfers::MarketMap;
use crate::transfers::ScoutingRegion;
use crate::transfers::gate::build::Suitor;
use crate::transfers::gate::{MoveTerms, PursuitAction, TransferMovePlausibility};
use crate::transfers::loan::interest::{ClubOpinion, InterestDraw};
use crate::transfers::pipeline::advice::{
    ListedTargetScreen, ListedTargetVerdict, ListedTargetView,
};
use crate::transfers::pipeline::circulation::BuyerScan;
use crate::transfers::pipeline::processor::PlayerSummary;
use crate::transfers::pipeline::trace::TransferTrace;
use crate::transfers::pipeline::{
    ClubTransferPlan, FileObservation, FileReading, KnownPlayerMemory, RecommendationSource,
    RecommendationType, StaffRecommendation,
};
use crate::transfers::scouting::breakout::{BreakoutPerformanceSignal, LeaguePerformanceLookup};
use crate::transfers::scouting::recruitment::{ScoutMonitoringSource, ScoutMonitoringStatus};
use crate::transfers::squad::standing::{CareerRecordSnapshot, StandingInputs, StandingSignal};
use crate::transfers::view::player::{ClubGroupRanks, PlayerSummaryBuilder, SummaryClubContext};
use crate::{Club, Country, Person, Player, PlayerFieldPositionGroup, PlayerPositionType, Team};

/// One discovered player the watch may surface — his market summary, the few
/// extra signals the listed-target view needs that the summary doesn't carry,
/// and the two discovery scores.
struct BreakoutCandidate {
    summary: PlayerSummary,
    estimated_potential: u8,
    ambition: f32,
    days_available: i64,
    recent_interest_count: u8,
    failed_scans: u16,
    /// Output-based discovery ([`BreakoutPerformanceSignal`]) — a scoreline.
    breakout_score: f32,
    /// Standing-based discovery ([`StandingSignal`]) — a scout's read of
    /// where he sits in his league. Zero for the youth path, whose whole
    /// point is that a 16-year-old has no senior standing to measure.
    standing_score: f32,
    /// True when it was the STANDING read that admitted him, not his
    /// output. A standing find is a judgement about level rather than a
    /// headline, so the buyer applies the extra relevance test in
    /// [`InvestmentRelevance`] before opening a file — otherwise every
    /// club in a stronger league would file every competent first-choice
    /// player in every weaker one.
    admitted_on_standing: bool,
}

impl WatchAction {
    #[cfg(feature = "career-census")]
    fn trace_youth(&self, date: NaiveDate, lead: YouthLead) {
        if let Some(game) = self
            .observed
            .as_ref()
            .map(|o| &o.example)
            .filter(|r| r.exceptional_youth_game(date))
        {
            LoanLook::detail(format_args!(
                "standout {date} {} {} {} scouting {} {:?}",
                self.player_id,
                lead.owner,
                game.context.fixture_id.as_deref().unwrap_or("-"),
                self.club_id,
                lead.duty
            ));
        }
    }

    fn basis(&self) -> Option<(ReportBasis, RoleAssessment)> {
        let lead = self.lead?;
        Some((
            ReportBasis {
                current: self.role.for_shirt(),
                projection: self.role.projection(),
                fixture: None,
                advice: None,
                confidence: self.confidence,
                observer: Some(self.recommender_staff_id),
                date: lead.observed,
                duty: lead.duty,
                reason: None,
                evidence: self.observed.clone(),
                attended: false,
                question: Some("sc_watch_duty"),
            },
            self.role,
        ))
    }
}

impl BreakoutCandidate {
    /// Two recent first-team entries warrant opening a file. Sustained starts
    /// can go further, while the department still weighs fit, price and role.
    fn selection_score(experience: &RecruitmentExperience) -> f32 {
        if experience.appearances() == 0 {
            return 0.0;
        }
        (38.0 + 39.0 * experience.recognition()).min(74.0)
    }

    fn evaluate(
        &self,
        suitor: &Suitor<'_>,
        map: &MarketMap,
        date: NaiveDate,
    ) -> Option<(Option<YouthLead>, FileReading)> {
        let s = &self.summary;
        if YouthLead::qualifies(s)
            && Self::selection_score(&s.experience) < BreakoutPerformanceSignal::BREAKOUT_THRESHOLD
        {
            return YouthLead::read(suitor, s, map, date)
                .map(|(lead, reading)| (Some(lead), reading));
        }
        let reading = FileReading::of(
            &TransferMovePlausibility::read(
                suitor,
                s,
                MoveTerms::purchase(true).when_available(s),
                map,
            ),
            date,
        );
        reading
            .allows(PursuitAction::KeepFile)
            .then_some((None, reading))
    }

    fn listed_view(&self) -> ListedTargetView {
        let s = &self.summary;
        ListedTargetView {
            ability: s.skill_ability,
            nationality_country_id: s.nationality_country_id,
            estimated_potential: self.estimated_potential,
            age: s.age,
            estimated_value: s.estimated_value,
            position_group: s.position_group,
            is_listed: s.is_listed,
            is_transfer_requested: s.seller_ctx.is_transfer_requested,
            is_unhappy: s.seller_ctx.is_unhappy,
            is_loan_listed: s.is_loan_listed,
            // The listed-target model ranks on "how strongly does
            // his form say take a look" — a standing read answers
            // the same question from the other side, so the
            // stronger of the two is the honest discovery signal
            // to rank him with.
            breakout_score: self.discovery(),
            world_reputation: s.world_reputation,
            ambition: self.ambition,
            parent_club_score: s.seller_ctx.club_reputation_score,
            parent_club_in_debt: s.seller_ctx.in_debt,
            days_available: self.days_available,
            contract_months_remaining: s.contract_months_remaining,
            low_usage: s.appearances < 8,
            recent_interest_count: self.recent_interest_count,
            failed_scans: self.failed_scans,
        }
    }

    fn discovery(&self) -> f32 {
        self.breakout_score
            .max(self.standing_score)
            .max(Self::selection_score(&self.summary.experience))
    }
}

/// One accepted find the apply pass will file on a buyer's books.
struct WatchAction {
    lead: Option<YouthLead>,
    role: RoleAssessment,
    club_id: u32,
    recommender_staff_id: u32,
    player_id: u32,
    player_club_id: u32,
    player_country_id: u32,
    position: PlayerPositionType,
    position_group: PlayerFieldPositionGroup,
    age: u8,
    appearances: u16,
    observed: Option<RecruitmentObservation>,
    assessed_ability: u8,
    assessed_potential: u8,
    confidence: f32,
    estimated_value: f64,
    reading: FileReading,
}

/// Whether a standing find is worth a file at THIS buyer.
///
/// Output discovery answers itself: a man scoring freely is interesting to
/// anyone above him. Standing discovery does not — "one of the better
/// central midfielders in Turkey" is a transformative signing for a
/// mid-table Bundesliga side and a squad filler for Real Madrid, and
/// without a buyer-side test the same name would land on all twenty rich
/// clubs' books in the same week.
///
/// So a standing find is filed only where he would rank near the top of the
/// buyer's own depth chart **by the buyer's belief** — never by the truth
/// (memory `loan_market_argmax_predictability`: gates read truth, rankings
/// read belief) — and only when he fits the buyer's asset window: an
/// expensive permanent purchase is a young man's market, while an older
/// player is fine when he is cheap.
struct InvestmentRelevance {
    /// How near the top of his group a standing find has to project.
    /// Continuous in reputation: a giant wants a top-2 man, a Continental
    /// side is happy with a top-4.
    top_k: usize,
    /// The buyer's believed abilities in each position group, descending.
    /// Built once per buyer per pass.
    believed_by_group: FxHashMap<PlayerFieldPositionGroup, Vec<f32>>,
    /// The club's best `judging_player_ability` — how sharp the belief is.
    judging: u8,
    club_id: u32,
    /// Fee above which the purchase is a genuine asset commitment rather
    /// than an opportunistic pickup, and so faces the age window.
    asset_commitment_fee: f64,
}

impl InvestmentRelevance {
    /// Age above which a fee-heavy permanent purchase stops being an asset
    /// and starts being a two-season rental. Matches the real ceiling of
    /// the step-up market (Ünder 20 … Tosun 26; a 27-year-old still moves,
    /// for less).
    const ASSET_AGE_CEILING: u8 = 27;
    /// Share of the buyer's transfer budget above which a purchase is read
    /// as an asset commitment.
    const ASSET_COMMITMENT_SHARE: f64 = 0.30;

    fn build(club: &Club, rep_score: f32, judging: u8, transfer_budget: f64) -> Self {
        // Top-2 for a club at the very top of the reputation ladder,
        // widening continuously to top-7 for a small one — a smaller club
        // is improved by a wider band of players, and knows it.
        let top_k = (2.0 + (1.0 - rep_score.clamp(0.0, 1.0)) * 5.0)
            .round()
            .max(1.0) as usize;

        let mut believed_by_group: FxHashMap<PlayerFieldPositionGroup, Vec<f32>> =
            FxHashMap::default();
        if let Some(team) = club.first_team() {
            for p in team.players.players.iter() {
                let opinion = ClubOpinion::of(club.id, p.id, judging);
                believed_by_group
                    .entry(p.position().position_group())
                    .or_default()
                    .push(opinion.believed_ability(PlayerView::position_evaluation_ability(p)));
            }
        }
        for abilities in believed_by_group.values_mut() {
            abilities.sort_by(|a, b| b.partial_cmp(a).unwrap_or(Ordering::Equal));
        }

        InvestmentRelevance {
            top_k,
            believed_by_group,
            judging,
            club_id: club.id,
            asset_commitment_fee: transfer_budget.max(0.0) * Self::ASSET_COMMITMENT_SHARE,
        }
    }

    /// True when this candidate is worth a file at this buyer on standing
    /// alone.
    fn admits(&self, summary: &PlayerSummary) -> bool {
        // Asset window. A cheap older player is a perfectly ordinary
        // signing; an expensive one is an asset the club will not resell.
        if summary.age > Self::ASSET_AGE_CEILING
            && summary.estimated_value > self.asset_commitment_fee
        {
            return false;
        }
        let believed = ClubOpinion::of(self.club_id, summary.player_id, self.judging)
            .believed_ability(summary.skill_ability);
        let better = self
            .believed_by_group
            .get(&summary.position_group)
            .map(|abilities| abilities.iter().filter(|a| **a > believed).count())
            .unwrap_or(0);
        better < self.top_k
    }
}

/// What one buying club brings to a breakout read: how far its network sees,
/// what its board will fund, and the realism context every candidate is
/// measured against.
struct ScoredFind<'a> {
    candidate: &'a BreakoutCandidate,
    score: f32,
    lead: Option<YouthLead>,
    reading: FileReading,
}

struct BuyerSlate<'a> {
    suitor: Suitor<'a>,
    recommender_id: u32,
    club_overall_score: f32,
    open: usize,
    scored: Vec<ScoredFind<'a>>,
}

struct BuyerRead<'a> {
    scan: &'a BuyerScan,
    relevance: &'a InvestmentRelevance,
    reach: &'a FxHashSet<ScoutingRegion>,
    suitor: &'a Suitor<'a>,
    market_map: &'a MarketMap,
}

/// One club's home read during the weekly sweep: the country, the roster the
/// player belongs to, and the club-wide signals every candidate shares.
struct DomesticBrowse<'a> {
    country: &'a Country,
    club: &'a Club,
    date: NaiveDate,
    performance_lookup: &'a LeaguePerformanceLookup,
    parent_league_reputation: u16,
}

impl DomesticBrowse<'_> {
    /// One home player, admitted on his output or his standing. The summary
    /// is built only for a name that has already cleared the bar — it prices
    /// a valuation and re-sorts the squad, and paying that for every player
    /// in the country every Monday is the difference between a weekly pass
    /// and a weekly stall.
    fn candidate(
        &self,
        team: &Team,
        player: &Player,
        summary_ctx: &SummaryClubContext,
        group_ranks: &ClubGroupRanks,
    ) -> Option<BreakoutCandidate> {
        let experience = RecruitmentExperience::read(player, self.date);
        if player.is_on_loan() && player.parent_club_id().is_none() {
            return None;
        }
        let group = player.position().position_group();
        let age = player.age(self.date);
        let is_youth_squad = team.team_type.is_youth();
        let youth = YouthCampaign::read(player, self.date);
        let mut breakout = self.performance_lookup.breakout_for_player(
            player,
            player.statistics.total_games(),
            player.statistics.average_rating_realistic(group),
            age,
            self.parent_league_reputation,
        );
        if let Some(y) = &youth {
            breakout.score = breakout
                .score
                .max(BreakoutPerformanceSignal::youth(y, age).score)
                .max(BreakoutPerformanceSignal::duty(y));
        }
        let skill_ability = PlayerView::position_evaluation_ability(player);

        // Standing: what a scout in the stands takes away
        // rather than what the scoreline says. A youth-squad
        // player has no senior standing to read, so the youth
        // path stays purely output-driven.
        //
        // Computed from the cheap reads — the club's group ranks
        // are snapshotted once per club below, and the ledger
        // walk is bounded by his own career.
        let standing = if is_youth_squad {
            0.0
        } else {
            self.standing(player, group, age, skill_ability, group_ranks)
        };

        // A home candidate is corroborated, so he faces the full
        // discovery bar on either signal: the pull relief below
        // exists for the CROSS-BORDER read, where the evidence a
        // scout has is thinner and the player's own wish to leave
        // is what puts his name in front of anyone.
        let selection = BreakoutCandidate::selection_score(&experience);
        let admitted_on_standing = standing >= BreakoutPerformanceSignal::BREAKOUT_THRESHOLD
            && standing > breakout.score.max(selection);
        if !breakout.is_breakout()
            && youth.as_ref().is_none_or(|y| y.standout.is_none())
            && !admitted_on_standing
            && selection < BreakoutPerformanceSignal::BREAKOUT_THRESHOLD
        {
            return None;
        }

        let summary = PlayerSummaryBuilder::with_experience(
            self.country,
            self.club,
            summary_ctx,
            team,
            player,
            self.date,
            (experience, youth),
        );

        let estimated_potential = summary.observed_ceiling;

        if TransferTrace::is(player.id) {
            TransferTrace::line(
                player.id,
                "discovery",
                format!(
                    "home country={} breakout={:.1} standing={:.1} bar={:.1} \
                     pull={:.2} rank={} caps={} prior={:.2}/{} regular_seasons={}",
                    self.country.code,
                    breakout.score,
                    standing,
                    BreakoutPerformanceSignal::BREAKOUT_THRESHOLD,
                    player.big_stage_inclination,
                    summary.seller_ctx.position_group_rank,
                    summary.international_apps,
                    summary.career_record.prior_season_rating,
                    summary.career_record.prior_season_appearances,
                    summary.career_record.seasons_as_regular,
                ),
            );
        }

        Some(BreakoutCandidate {
            summary,
            estimated_potential,
            ambition: player.attributes.ambition,
            days_available: player.days_available(self.date),
            recent_interest_count: player
                .availability_market_state()
                .map(|s| s.recent_interest(self.date))
                .unwrap_or(0),
            failed_scans: player
                .availability_market_state()
                .map(|s| s.failed_scans)
                .unwrap_or(0),
            breakout_score: breakout.score,
            standing_score: standing,
            admitted_on_standing,
        })
    }

    fn standing(
        &self,
        player: &Player,
        group: PlayerFieldPositionGroup,
        age: u8,
        skill_ability: u8,
        group_ranks: &ClubGroupRanks,
    ) -> f32 {
        let record = CareerRecordSnapshot::read(player, group);
        StandingSignal::compute(&StandingInputs {
            position_group: group,
            skill_ability,
            age,
            league_reputation: self.parent_league_reputation,
            position_group_rank: group_ranks.rank(player.id),
            international_apps: player.player_attributes.international_apps,
            prior_season_rating: record.prior_season_rating,
            prior_season_appearances: record.prior_season_appearances,
            seasons_as_regular: record.seasons_as_regular,
        })
        .score
    }
}
/// The year-round form sweep: who is playing above his level, anywhere.
pub struct FormWatch;

impl FormWatch {
    /// Per-pass cap on NEW monitors a single club opens at the FLOOR of the
    /// reputation ladder, so the watch builds a club's books gradually
    /// rather than in one flood. Scaled up with reputation by
    /// [`Self::breakout_watch_per_pass`]: a global recruitment department
    /// opens more files a week than a one-scout club, and capping both at
    /// three was the throughput wall that let a giant see a standout and
    /// still never get round to filing him.
    const BREAKOUT_WATCH_PER_PASS: usize = 3;
    /// Reputation-scaled headroom on top of [`Self::BREAKOUT_WATCH_PER_PASS`].
    const BREAKOUT_WATCH_PER_PASS_REACH: f32 = 4.0;
    /// Soft ceiling on a club's total active monitoring rows before the watch
    /// stops adding more — keeps the books from growing without bound.
    const BREAKOUT_WATCH_MONITOR_CAP: usize = 30;
    /// Reputation-scaled headroom on top of [`Self::BREAKOUT_WATCH_MONITOR_CAP`].
    const BREAKOUT_WATCH_MONITOR_CAP_REACH: f32 = 30.0;

    /// League-reputation gain the watching country must offer over the
    /// player's current one before his own restlessness counts as a lead.
    /// A sideways move answers nothing he is asking for.
    const TOUTED_MIN_STAGE_GAIN: u16 = 1200;
    /// He still has to be a footballer worth the call. Roughly half the
    /// ordinary breakout bar: enough to exclude a journeyman with an
    /// agent, low enough to surface the good defenders and holding
    /// midfielders whose seasons produce no headline numbers at all.
    /// The absolute floor under the pull relief below.
    const TOUTED_BREAKOUT_FLOOR: f32 = 22.0;
    /// How far a fully-committed player's own wish to leave lowers the
    /// discovery bar at a club that can offer him a bigger stage.
    ///
    /// This generalises what used to be an on/off bypass gated on a FORMAL
    /// transfer request. Requiring the request inverted the market: a
    /// player's agent circulates him long before he ever hands one in, and
    /// `request_bar` is deliberately high (0.68), so in practice the bypass
    /// almost never fired. Now the relief is continuous in the pull itself
    /// — at the visible-mood level (0.40) it moves the bar 45 → 35, at full
    /// commitment it reaches the absolute floor and stops there.
    const PULL_DISCOVERY_RELIEF: f32 = 25.0;

    /// New monitoring files this club may open in one pass.
    pub(crate) fn breakout_watch_per_pass(rep_score: f32) -> usize {
        Self::BREAKOUT_WATCH_PER_PASS
            + (rep_score.clamp(0.0, 1.0) * Self::BREAKOUT_WATCH_PER_PASS_REACH).round() as usize
    }

    /// Total active monitoring rows this club carries before the watch stops
    /// adding.
    pub(crate) fn breakout_watch_monitor_cap(rep_score: f32) -> usize {
        Self::BREAKOUT_WATCH_MONITOR_CAP
            + (rep_score.clamp(0.0, 1.0) * Self::BREAKOUT_WATCH_MONITOR_CAP_REACH).round() as usize
    }

    /// Discovery bar for one candidate at one watching country.
    ///
    /// The base is [`BreakoutPerformanceSignal::BREAKOUT_THRESHOLD`] — that
    /// number is calibrated for lower-division discovery and is deliberately
    /// NOT lowered. What moves is how much of it a player's own wish to
    /// leave buys back, and only where the watcher can actually offer him
    /// the bigger stage he wants.
    fn discovery_bar(
        inclination: f32,
        seller_league_reputation: u16,
        best_watching_league_reputation: u16,
    ) -> f32 {
        let bigger_stage = best_watching_league_reputation
            >= seller_league_reputation.saturating_add(Self::TOUTED_MIN_STAGE_GAIN);
        if !bigger_stage {
            return BreakoutPerformanceSignal::BREAKOUT_THRESHOLD;
        }
        (BreakoutPerformanceSignal::BREAKOUT_THRESHOLD
            - Self::PULL_DISCOVERY_RELIEF * inclination.clamp(0.0, 1.0))
        .max(Self::TOUTED_BREAKOUT_FLOOR)
    }

    /// Weekly, year-round breakout watch. Surfaces high-form players to
    /// plausible buyers as scout monitoring plus a staff recommendation
    /// (never a negotiation). See the module docs for the realism model.
    ///
    /// One watch, one world. `foreign_players` is the shared world
    /// snapshot minus this country — the same clubs, gates and caps
    /// evaluate every candidate, and what separates a domestic find from
    /// a foreign one is only what a scout can actually observe from
    /// where he stands: home candidates come corroborated (scoring-chart
    /// standing, awards, availability signals), a foreigner is judged on
    /// the bare output and rating his market summary carries — a
    /// strictly harder read. The buyer-side asymmetry is the scouting
    /// NETWORK: every club watches its own backyard, and reach beyond it
    /// widens continuously with reputation, so a giant's watch covers
    /// the world while a minnow's stops at the border.
    pub fn scan_breakout_form(
        country: &mut Country,
        foreign_players: ForeignPool<'_>,
        market_map: &MarketMap,
        date: NaiveDate,
    ) {
        // Weekly cadence, independent of the transfer window.
        if date.weekday() != Weekday::Mon {
            return;
        }

        country.clubs.par_iter_mut().for_each(|club| {
            club.transfer_plan
                .archive_dormant_monitoring(date, MarketKnowledge::ENTRY_FRESH_DAYS);
        });
        let performance_lookup = LeaguePerformanceLookup::build(country);

        // Strength of the best competition this country can offer. A player
        // agitating for a bigger stage is only a lead for clubs whose stage
        // is actually bigger, and the discovery-bar relief is priced against
        // exactly that. Hoisted above the domestic walk because both the
        // home and the foreign pass measure against it.
        let best_league_reputation = country
            .leagues
            .leagues
            .iter()
            .filter(|l| !l.friendly)
            .map(|l| l.reputation)
            .max()
            .unwrap_or(0);

        let (mut candidates, foreign) = rayon::join(
            || Self::domestic_candidates(country, date, &performance_lookup),
            || Self::foreign_candidates(country, foreign_players, best_league_reputation),
        );
        candidates.extend(foreign);

        if log::log_enabled!(target: "recruitment_census", log::Level::Debug) {
            let home = candidates
                .iter()
                .filter(|c| c.summary.country_id == country.id)
                .count();
            log::debug!(target: "recruitment_census",
                "supply day={date} association={} channel=breakout home={home} foreign={}",
                country.id, candidates.len() - home);
        }
        if candidates.is_empty() {
            return;
        }

        let actions = Self::evaluate_buyers(country, date, &candidates, market_map);
        if actions.is_empty() {
            return;
        }

        Self::file_finds(country, date, actions);
    }

    /// Collect discovery candidates at home, where the read comes
    /// corroborated: scoring-chart standing, awards, availability signals.
    fn domestic_candidates(
        country: &Country,
        date: NaiveDate,
        performance_lookup: &LeaguePerformanceLookup,
    ) -> Vec<BreakoutCandidate> {
        // ── Collect discovery candidates (immutable read). ──
        country
            .clubs
            .par_iter()
            .flat_map_iter(|club| {
                let mut candidates = Vec::new();
                let parent_league_reputation = country
                    .club_league(club.id)
                    .map(|league| league.reputation)
                    .unwrap_or(0);
                // One context per club: the standing read asks where every
                // player sits in his own depth chart, and the summary of an
                // admitted candidate is projected against the same numbers.
                let summary_ctx = SummaryClubContext::of(country, club, date, false);
                let browse = DomesticBrowse {
                    country,
                    club,
                    date,
                    performance_lookup,
                    parent_league_reputation,
                };

                for team in &club.teams.teams {
                    for player in &team.players.players {
                        if let Some(candidate) =
                            browse.candidate(team, player, &summary_ctx, summary_ctx.ranks())
                        {
                            candidates.push(candidate);
                        }
                    }
                }
                candidates
            })
            .collect()
    }

    /// Foreign candidates from the world snapshot, judged on what a scout
    /// abroad can actually see. The summary carries his output and league
    /// standing but not the per-country scoring charts, awards or
    /// personality reads — so a foreigner clears the same bar on less
    /// evidence, which makes his bar effectively higher, never lower.
    fn foreign_candidates(
        country: &Country,
        foreign_players: ForeignPool<'_>,
        best_league_reputation: u16,
    ) -> Vec<BreakoutCandidate> {
        // Foreign candidates from the world snapshot — judged on exactly
        // what a scout abroad can see. The summary carries his output,
        // rating and league standing but not the per-country scoring
        // charts, awards or personality reads, so those signals are
        // simply absent: a foreigner clears the same bar on less
        // evidence, which makes his bar effectively higher, never lower.
        // Whether a club may follow him is the gate's question, asked per
        // buyer — not the reputation of the country he plays in.
        foreign_players
            .par_iter()
            .with_min_len(512)
            .filter_map(|s| {
                let breakout = BreakoutPerformanceSignal::discovery(s);
                // What a scout in the stands takes away that no scoreline
                // carries: how far above his own league's starter level he
                // plays, where he sits in his club's depth chart, how often his
                // country picks him, and whether the season is a record or a
                // sample. This is the read that surfaces the defenders and
                // holding midfielders the breakout signal is structurally
                // blind to.
                let standing = StandingSignal::compute(&StandingInputs::from_summary(s)).score;

                // A player who wants out of a league he has outgrown is himself
                // a lead — that is what an agent's phone call IS, and it is how
                // most of these moves actually begin. It lowers the bar; it
                // never removes it, and only for a watcher who can genuinely
                // offer him a bigger stage.
                let bar = FormWatch::discovery_bar(
                    s.seller_ctx.big_stage_inclination,
                    s.seller_ctx.league_reputation,
                    best_league_reputation,
                );
                let selection = BreakoutCandidate::selection_score(&s.experience);
                let admitted_on_standing =
                    standing >= bar && standing > breakout.score.max(selection);

                if TransferTrace::is(s.player_id) {
                    TransferTrace::line(
                        s.player_id,
                        "discovery",
                        format!(
                            "watcher={} breakout={:.1} standing={:.1} bar={:.1} pull={:.2} \
                         rank={} caps={} prior={:.2}/{} regular_seasons={} admitted={}",
                            country.code,
                            breakout.score,
                            standing,
                            bar,
                            s.seller_ctx.big_stage_inclination,
                            s.seller_ctx.position_group_rank,
                            s.international_apps,
                            s.career_record.prior_season_rating,
                            s.career_record.prior_season_appearances,
                            s.career_record.seasons_as_regular,
                            breakout.score.max(standing).max(selection) >= bar,
                        ),
                    );
                }

                if breakout.score.max(standing).max(selection) < bar
                    && s.youth.as_ref().is_none_or(|y| y.standout.is_none())
                {
                    return None;
                }
                let estimated_potential = s.observed_ceiling;
                Some(BreakoutCandidate {
                    summary: s.clone(),
                    estimated_potential,
                    // Personality is not observable from abroad — neutral.
                    // It only shades the exposure soft score, never a gate.
                    ambition: 10.0,
                    days_available: s.seller_ctx.days_on_market as i64,
                    recent_interest_count: 0,
                    failed_scans: 0,
                    breakout_score: breakout.score,
                    standing_score: standing,
                    admitted_on_standing,
                })
            })
            .collect()
    }

    /// Per-buyer evaluation — who, of the names the sweep turned up, is
    /// worth this club's attention. Read-only: the clubs are walked while
    /// deciding, so nothing is filed until the apply pass.
    fn evaluate_buyers(
        country: &Country,
        date: NaiveDate,
        candidates: &[BreakoutCandidate],
        market_map: &MarketMap,
    ) -> Vec<WatchAction> {
        let indexed: FxHashMap<_, _> = candidates
            .iter()
            .map(|c| (c.summary.player_id, c))
            .collect();
        // A large league can still have dozens of buyers left after every
        // other country has finished. Share scoring across the pool, then
        // draw on the country's own random stream in roster order.
        let slates: Vec<_> = country
            .clubs
            .par_iter()
            .filter_map(|club| {
                Self::evaluate_buyer(country, club, date, candidates, &indexed, market_map)
            })
            .collect();
        let mut actions = Vec::new();
        for slate in slates {
            Self::draw_finds(slate, &mut actions);
        }
        actions
    }

    /// Apply — file each find on the buyer's books.
    fn file_finds(country: &mut Country, date: NaiveDate, actions: Vec<WatchAction>) {
        // ── Apply (mutable): file each find on the buyer's books. ──
        for action in actions {
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == action.club_id) {
                let rec_cap = club
                    .first_team()
                    .map(|t| {
                        StaffRecommendations::staff_recommendation_cap_score(
                            t.reputation.level(),
                            t.reputation.overall_score(),
                        )
                    })
                    .unwrap_or(0);
                let plan = &mut club.transfer_plan;
                // A standing find on a player the department already has a
                // stale file on RAISES that file rather than being dropped
                // because one exists.
                let already_read = plan
                    .find_monitoring(action.recommender_staff_id, action.player_id)
                    .is_some_and(|row| {
                        row.appearance_at_discovery
                            .as_ref()
                            .zip(action.observed.as_ref())
                            .is_some_and(|((_, old), new)| old.same_reading(new))
                    });
                if already_read && action.lead.is_some() {
                    continue;
                }
                let observed = action.lead.map_or(date, |l| l.observed);
                if !already_read
                    && !plan.file_scout_observation(
                        action.reading,
                        FileObservation {
                            scout_staff_id: action.recommender_staff_id,
                            player_id: action.player_id,
                            source: ScoutMonitoringSource::StaffRecommendation,
                            transfer_request_id: None,
                            origin_assignment_id: None,
                            region: None,
                            assessed_ability: action.assessed_ability,
                            assessed_potential: action.assessed_potential,
                            confidence: action.confidence,
                            role_fit: 0.0,
                            estimated_value: action.estimated_value,
                            risk_flags: Vec::new(),
                            is_match: false,
                        },
                        action.observed.clone(),
                        date,
                        action.basis(),
                    )
                {
                    continue;
                }
                if let Some(lead) = action.lead
                    && let Some(row) =
                        plan.find_monitoring_mut(action.recommender_staff_id, action.player_id)
                {
                    #[cfg(feature = "career-census")]
                    action.trace_youth(date, lead);
                    row.youth_lead = Some(lead);
                    row.last_observed = observed;
                }

                // What the club now knows about him. For a foreigner this
                // is the only durable record of who and where he is — he
                // exists on no roster the recommendation processor can
                // walk — and for a domestic find it is simply the same
                // institutional memory every scouting pass keeps.
                plan.remember_observation(
                    KnownPlayerMemory {
                        projection: action.role.projection(),
                        evidence: action.observed,
                        player_id: action.player_id,
                        last_known_club_id: action.player_club_id,
                        last_known_country_id: action.player_country_id,
                        position: action.position,
                        position_group: action.position_group,
                        age: action.age,
                        assessed_ability: action.assessed_ability,
                        assessed_potential: action.assessed_potential,
                        confidence: action.confidence,
                        estimated_fee: action.estimated_value,
                        last_seen: observed,
                        official_appearances_seen: action.appearances,
                        friendly_appearances_seen: 0,
                    },
                    Some(action.recommender_staff_id),
                    action.role.played_duty,
                );

                // A meeting-ready file still dies without a positional
                // request to attach to — the meeting drops promotions
                // with no live request, so a monitored star at a
                // position with no vacancy used to sit on the books
                // forever. A staff recommendation is what the weekly
                // processor can turn into a request of its own: the
                // marquee path, where the player's form creates the
                // need. Queue bound: the same reputation-scaled cap
                // every other recommendation source respects.
                if plan.staff_recommendations.len() < rec_cap {
                    plan.file_staff_tip(
                        club.id,
                        action.reading,
                        StaffRecommendation {
                            player_id: action.player_id,
                            recommender_staff_id: action.recommender_staff_id,
                            source: RecommendationSource::ScoutNetwork,
                            recommendation_type: RecommendationType::PerformanceBreakout,
                            assessed_ability: action.assessed_ability,
                            assessed_potential: action.assessed_potential,
                            confidence: action.confidence,
                            estimated_fee: action.estimated_value,
                            date_recommended: date,
                        },
                    );
                }
            }
        }
    }

    /// One club's read of the names the sweep turned up: is any of them
    /// inside its network's reach, plausible for it, and worth a watch.
    fn evaluate_buyer<'a>(
        country: &'a Country,
        club: &'a Club,
        date: NaiveDate,
        candidates: &'a [BreakoutCandidate],
        indexed: &FxHashMap<u32, &'a BreakoutCandidate>,
        market_map: &MarketMap,
    ) -> Option<BuyerSlate<'a>> {
        let plan = &club.transfer_plan;
        if !plan.initialized || club.teams.teams.is_empty() {
            return None;
        }
        let club_overall_score = club
            .first_team()
            .map(|t| t.reputation.overall_score())
            .unwrap_or(0.0);
        // How many files this department carries at once, and how many
        // it may open this week. Both widen with reputation: a global
        // recruitment operation runs a far longer watch list than a club
        // with one part-time scout, and holding every club to the same
        // three-a-week ceiling was itself a wall — a giant could see a
        // standout abroad and simply never have a slot to file him in.
        let scan = BuyerScan::build(country, club, date)?;

        let team = &club.teams.teams[0];
        let resolved = team.staffs.resolve_for_transfers();
        let recommender_id = resolved
            .director_of_football
            .map(|s| s.id)
            .or_else(|| resolved.scouts.first().map(|s| s.id))
            .unwrap_or(team.staffs.head_coach().id);
        let suitor = Suitor::of(country, club, date);

        // The club's scouting NETWORK — which regions of the world its
        // watch actually covers. Always includes the home backyard, so
        // domestic candidates pass by construction; reach beyond it
        // widens continuously with reputation, the same curve the
        // demand-driven scouting pass uses. This one gate is what
        // keeps "form travels" meaning "as far as your scouts do".
        let home_region = ScoutingRegion::from_country(country.continent_id, &country.code);
        let reach: FxHashSet<ScoutingRegion> =
            ScoutingPass::reputation_scout_regions(home_region, club_overall_score)
                .into_iter()
                .collect();

        // Buyer-side relevance for a STANDING find — see
        // [`InvestmentRelevance`]. Built once per buyer; the belief it
        // ranks on is the club's own, so twenty rich clubs do not all
        // file the same name in the same week.
        let relevance = InvestmentRelevance::build(
            club,
            club_overall_score,
            resolved.best_scout_judging_ability(),
            club.finance
                .transfer_budget
                .as_ref()
                .map(|b| b.amount)
                .unwrap_or(plan.total_budget),
        );

        let read = BuyerRead {
            scan: &scan,
            relevance: &relevance,
            reach: &reach,
            suitor: &suitor,
            market_map,
        };
        let open = Self::breakout_watch_monitor_cap(club_overall_score).saturating_sub(
            plan.scout_monitoring
                .iter()
                .filter(|m| m.is_active_interest())
                .count(),
        );
        let scored = if open > 0 {
            Self::score_candidates(club, date, candidates.iter(), &read)
        } else {
            // A full department can deepen a file already assigned to this scout.
            // Looking up his own names also avoids walking the world slate again.
            let existing = plan
                .scout_monitoring
                .iter()
                .filter(|m| {
                    m.scout_staff_id == recommender_id
                        && m.is_active_interest()
                        && !m.is_ready_for_meeting()
                })
                .filter_map(|m| indexed.get(&m.player_id).copied());
            Self::score_candidates(club, date, existing, &read)
        };
        if log::log_enabled!(target: "recruitment_census", log::Level::Debug) {
            let home = scored
                .iter()
                .filter(|f| f.candidate.summary.country_id == country.id)
                .count();
            log::debug!(target: "recruitment_census",
                "supply day={date} buyer={} association={} channel=watch_slate home={home} foreign={}",
                club.id, country.id, scored.len() - home);
        }
        Some(BuyerSlate {
            suitor,
            recommender_id,
            club_overall_score,
            open,
            scored,
        })
    }

    fn draw_finds(slate: BuyerSlate<'_>, actions: &mut Vec<WatchAction>) {
        let BuyerSlate {
            suitor,
            recommender_id,
            club_overall_score,
            open,
            scored,
        } = slate;
        let club = suitor.club;
        let plan = &club.transfer_plan;
        let slate: Vec<(u32, f32)> = scored
            .iter()
            .enumerate()
            .map(|(i, find)| (i as u32, find.score))
            .collect();
        let drawn = Self::drawn_names(&slate, club_overall_score);
        let mut room = open;
        for find in drawn.into_iter().map(|i| &scored[i as usize]) {
            let cand = find.candidate;
            if plan
                .find_monitoring(recommender_id, cand.summary.player_id)
                .is_none()
            {
                if room == 0 {
                    continue;
                }
                room -= 1;
            }
            actions.push(Self::watch_action(club, &suitor, find, recommender_id));
        }
    }

    /// The names the board actually files this week, drawn rather than taken
    /// from the top of the order.
    fn drawn_names(slate: &[(u32, f32)], club_overall_score: f32) -> Vec<u32> {
        InterestDraw::pick_several(
            slate,
            FormWatch::breakout_watch_per_pass(club_overall_score),
        )
    }

    /// One accepted find, packaged for the apply pass.
    fn watch_action(
        club: &Club,
        suitor: &Suitor<'_>,
        find: &ScoredFind<'_>,
        recommender_id: u32,
    ) -> WatchAction {
        let cand = find.candidate;
        let s = &cand.summary;
        let discovery = cand.discovery();
        if TransferTrace::is(s.player_id) {
            TransferTrace::line(
                s.player_id,
                "buyer",
                format!(
                    "club={} ({}) FILED discovery={:.1} (breakout {:.1} / standing {:.1})",
                    club.name, club.id, discovery, cand.breakout_score, cand.standing_score,
                ),
            );
        }
        let role = AdviceReport::reading(
            club,
            recommender_id,
            suitor.country_id,
            s,
            s.position,
            find.lead
                .map_or_else(|| TacticalDuty::for_shirt(s.position, None), |l| l.duty),
        );
        WatchAction {
            role,
            lead: find.lead,
            club_id: club.id,
            recommender_staff_id: recommender_id,
            player_id: s.player_id,
            player_club_id: s.club_id,
            player_country_id: s.country_id,
            position: s.position,
            position_group: s.position_group,
            age: s.age,
            appearances: s.appearances,
            observed: if find.lead.is_some() {
                s.youth
                    .as_ref()
                    .and_then(|y| y.standout.as_ref().or_else(|| y.sample()))
                    .cloned()
            } else {
                suitor
                    .tournaments
                    .observed(&s.experience)
                    .or_else(|| s.experience.sample())
                    .cloned()
            },
            assessed_ability: role.for_shirt().map_or(0, |r| r.level.round() as u8),
            assessed_potential: role.projection().map_or(0, |r| r.level.round() as u8),
            confidence: role.for_shirt().map_or(0.0, |r| r.confidence),
            estimated_value: s.estimated_value,
            reading: find.reading,
        }
    }

    /// One index for the entire slate. A stale file below the meeting bar
    /// may still be raised. Rejections stand even after the file goes dormant.
    fn blocked(plan: &ClubTransferPlan, date: NaiveDate) -> FxHashSet<u32> {
        let active = plan.scout_monitoring.iter().filter(|m| {
            m.is_active_interest()
                && (m.is_ready_for_meeting()
                    || matches!(
                        m.status,
                        ScoutMonitoringStatus::PromotedToShortlist
                            | ScoutMonitoringStatus::Negotiating
                    ))
        });
        let rejected = plan
            .rejected_players
            .iter()
            .filter_map(|&(id, until)| (until > date).then_some(id));
        active.map(|m| m.player_id).chain(rejected).collect()
    }

    /// Score every name the sweep turned up against this buyer: is he inside
    /// the network's reach, plausible for the club, and an upgrade on what it
    /// already has.
    fn score_candidates<'a>(
        club: &Club,
        date: NaiveDate,
        candidates: impl Iterator<Item = &'a BreakoutCandidate>,
        read: &BuyerRead<'_>,
    ) -> Vec<ScoredFind<'a>> {
        let plan = &club.transfer_plan;
        let scan = read.scan;
        let relevance = read.relevance;
        let reach = read.reach;
        let suitor = read.suitor;
        let market_map = read.market_map;
        let blocked = Self::blocked(plan, date);
        let mut scored: Vec<ScoredFind> = candidates
            .filter_map(|c| {
                let s = &c.summary;
                // Identity gates — own player, rival, or one this club is
                // already tracking.
                if s.seller_id() == Some(club.id)
                    || s.seller_id().is_some_and(|id| club.is_rival(id))
                {
                    return None;
                }
                if !reach.contains(&s.region)
                    && suitor.tournaments.observed(&s.experience).is_none()
                {
                    return None;
                }
                if blocked.contains(&s.player_id) {
                    return None;
                }
                // A standing find is a judgement about LEVEL, not a
                // headline, so it only becomes a file where the buyer
                // would actually be improved by him and where he fits
                // the club's asset window. Output finds skip this: a
                // man scoring freely is interesting to everyone above
                // him, which is exactly what makes him a breakout.
                if c.admitted_on_standing && !relevance.admits(s) {
                    if TransferTrace::is(s.player_id) {
                        TransferTrace::line(
                            s.player_id,
                            "buyer",
                            format!(
                                "club={} ({}) REJECT not-top-{} or outside asset window \
                         (age {}, value {:.0})",
                                club.name, club.id, relevance.top_k, s.age, s.estimated_value,
                            ),
                        );
                    }
                    return None;
                }
                let (lead, reading) = c.evaluate(suitor, market_map, date)?;
                if let Some(lead) = lead {
                    if plan.youth_lead(s.player_id).is_some_and(|old| {
                        old.observed >= lead.observed
                            && old.owner == lead.owner
                            && old.loan == lead.loan
                            && old.duty == lead.duty
                    }) {
                        return None;
                    }
                    // A specific opening and an admissible route support a first look even
                    // when the public record cannot yet grade him as a senior signing.
                    let y = s.youth.as_ref()?;
                    return Some(ScoredFind {
                        candidate: c,
                        score: c.discovery() * y.freshness,
                        lead: Some(lead),
                        reading,
                    });
                }

                let view = c.listed_view();
                // Form-discovery mode: a not-yet-listed breakout is
                // admitted, but the affordability / tier / reputation /
                // squad-need gates are unchanged.
                let ctx = scan.buyer_context(s.position_group, true);
                match ListedTargetScreen::evaluate(&view, &ctx) {
                    ListedTargetVerdict::Accept(score) => {
                        let interest = plan.tip_priority(s, date);
                        Some(ScoredFind {
                            candidate: c,
                            score: score * (1.0 + interest / 100.0),
                            lead,
                            reading,
                        })
                    }
                    ListedTargetVerdict::Reject(_) => None,
                }
            })
            .collect();
        scored.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal));

        // Draw the names to file rather than taking the top rows. The
        // acceptance score is built from the same public form data every
        // club can see, so a straight top-N had every eligible buyer in the
        // country open a file on the same two players in the same week —
        // and re-file them the next week, since the ordering doesn't move
        // while the form doesn't. The gates above are unchanged; this is
        // only which of the players they already approved get watched.

        scored
    }
}

#[cfg(test)]
mod breakout_watch_tests {
    use super::*;
    use crate::club::academy::ClubAcademy;
    use crate::club::player::LanguageProfile;
    use crate::club::player::builder::PlayerBuilder;
    use crate::club::player::mind::{AnchorView, CareerPlanView};
    use crate::club::player::transfer::LevelFloor;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use crate::shared::fullname::FullName;
    use crate::shared::{Currency, CurrencyValue, Location};
    use crate::transfers::pipeline::{SellerPlausibilityContext, TransferNeedReason};
    use crate::transfers::scouting::recruitment::ScoutPlayerMonitoring;
    use crate::transfers::squad::bands::TierBands;
    use crate::transfers::squad::standing::CareerRecordSnapshot;
    use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
    use crate::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, Player,
        PlayerAttributes, PlayerCollection, PlayerFieldPositionGroup, PlayerPosition,
        PlayerPositionType, PlayerPositions, PlayerSkills, PlayerSquadStatus, PositionCoverage,
        RoleLevels, StaffClubContract, StaffCollection, StaffPosition, StaffStatus, StaffStub,
        Team, TeamCollection, TeamReputation, TeamType, TrainingSchedule,
    };
    use crate::{PathwayStage, PlayerPreferredFoot, SimulatorData};
    use chrono::NaiveTime;
    use std::slice::from_ref;

    use crate::club::player::statistics::TestDisplay;

    /// Fixtures for the cross-border breakout watch. The buying country
    /// holds one well-run club; the candidates are hand-built foreign
    /// market summaries — exactly what the shared world snapshot carries.
    #[test]
    fn only_a_sustained_competitive_run_travels_to_both_boards() {
        use crate::club::player::statistics::youth::tests::YouthRun;
        use crate::transfers::tests::kit::{TestClub, TestCountry};
        use std::sync::Arc;
        let date = Fx::monday();
        for (limit, exhibition, qualifies) in
            [(21, false, true), (2, false, false), (21, true, false)]
        {
            let mut player = YouthRun::player(date);
            let rows = Arc::make_mut(player.friendly_statistics.appearances.as_mut().unwrap());
            rows.truncate(limit);
            if exhibition {
                for r in rows {
                    Arc::make_mut(&mut r.context).competition_slug = "friendly".into();
                }
            }
            let host = TestCountry::new(2)
                .clubs(vec![
                    TestClub::new(1).build(),
                    TestClub::new(2).players(vec![player]).build(),
                ])
                .build();
            let domestic =
                FormWatch::domestic_candidates(&host, date, &LeaguePerformanceLookup::build(&host));
            let pool = ScoutingPass::collect_player_pool(&host, date, false);
            let index = WorldPoolIndex::build(&pool);
            let buyer = Fx::country(8200);
            let foreign = FormWatch::foreign_candidates(
                &buyer,
                WorldPool::new(&pool, &index).foreign(buyer.id),
                8000,
            );
            let clears = |c: &BreakoutCandidate| {
                c.breakout_score >= BreakoutPerformanceSignal::BREAKOUT_THRESHOLD
            };
            assert_eq!(domestic.iter().any(clears), qualifies);
            assert_eq!(foreign.iter().any(clears), qualifies);
            assert_eq!(
                BreakoutPerformanceSignal::discovery(&pool[0]).is_breakout(),
                qualifies
            );
        }
    }

    struct Fx;

    impl Fx {
        /// A Monday inside the Italian summer window, so both the weekly
        /// cadence gate and the recommendation processor's calendar pass.
        fn monday() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 7, 6).unwrap()
        }

        fn player(id: u32, ability: u8) -> Player {
            let attrs = PlayerAttributes {
                current_ability: ability,
                potential_ability: ability,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Home".into(), format!("P{id}")))
                .birth_date(NaiveDate::from_ymd_opt(1999, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::flat_for_ability(ability))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 18,
                    }],
                })
                .player_attributes(attrs)
                .build()
                .unwrap();
            TestDisplay::at_level(&mut player, Self::monday(), ability);
            player
        }

        fn scout(id: u32) -> crate::Staff {
            let mut s = StaffStub::build();
            s.id = id;
            s.staff_attributes.knowledge.judging_player_ability = 15;
            s.staff_attributes.knowledge.judging_player_potential = 15;
            s.contract = Some(StaffClubContract::new(
                100_000,
                NaiveDate::from_ymd_opt(2030, 6, 30).unwrap(),
                StaffPosition::Scout,
                StaffStatus::Active,
            ));
            s
        }

        /// The buying club: strong reputation (global scouting reach), a
        /// real recruitment department, money to spend, an initialized
        /// plan — and a modest squad whose average doesn't reject a
        /// quality incomer.
        fn buyer_club(reputation: u16) -> Club {
            let squad: Vec<Player> = (1..=4).map(|i| Self::player(800 + i, 130)).collect();
            let team = Team::builder()
                .id(11)
                .league_id(Some(10))
                .club_id(1)
                .name("Buyer".into())
                .slug("buyer".into())
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(squad))
                .staffs(StaffCollection::new(vec![Self::scout(501)]))
                .reputation(TeamReputation::new(reputation, reputation, reputation))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap();
            let mut club = Club::new(
                1,
                "Buyer".into(),
                Location::new(1),
                ClubFinances::new(100_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![team]),
                ClubFacilities::default(),
            );
            club.finance.transfer_budget = Some(CurrencyValue {
                amount: 60_000_000.0,
                currency: Currency::Usd,
            });
            club.finance.wage_budget = Some(CurrencyValue {
                amount: 30_000_000.0,
                currency: Currency::Usd,
            });
            club.transfer_plan.initialized = true;
            club.transfer_plan.total_budget = 60_000_000.0;
            club
        }

        fn country(buyer_reputation: u16) -> Country {
            let league = League::new(
                10,
                "Serie A".into(),
                "serie-a".into(),
                1,
                8000,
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
            let mut country = Country::builder()
                .id(1)
                .code("IT".into())
                .slug("italy".into())
                .name("Italy".into())
                .continent_id(1)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![Self::buyer_club(buyer_reputation)])
                .build()
                .unwrap();
            country.reputation = 8_500;
            country
        }

        /// The reported case: a right-sided midfielder at a big club in a
        /// smaller football country, 23 goals in 23 games at an 8.4
        /// average — contented, unlisted, no market flag of any kind.
        fn massalyga(ability: u8) -> PlayerSummary {
            let mut s = PlayerSummary {
                loan_access: Default::default(),
                options: Default::default(),
                loan: None,
                listed_loan_fee: None,
                placement_contacts: None,
                experience: Default::default(),
                youth: None,
                placement: None,
                completed_loans: Vec::new(),
                player_id: 9001,
                club_id: 300,
                preferred_foot: PlayerPreferredFoot::Right,
                country_id: 2,
                continent_id: 1,
                region: ScoutingRegion::from_country(1, "IT"),
                country_code: "RU".into(),
                nationality_country_id: 2,
                nationality_continent_id: Some(1),
                nationality_region: Some(ScoutingRegion::from_country(1, "RU")),
                starter_share: 0.8,
                tenure_days: 900,
                return_home_desire: 0.0,
                home_return_wanted: false,
                ambition: 12,
                loyalty: 12,
                adaptability: 12,
                leave_pressure: 0.0,
                stay_pressure: 0.0,
                parent_loan: None,
                career_plan: CareerPlanView::none(),
                anchors: AnchorView::default(),
                asks_for_a_bigger_stage: false,
                parent_subsidy: 0.0,
                loan_support: Default::default(),
                registration: 0,
                player_name: "Foreign Star".into(),
                club_name: "Big Foreign Club".into(),
                position: PlayerPositionType::MidfielderRight,
                position_group: PlayerFieldPositionGroup::Midfielder,
                coverage: PositionCoverage::single(PlayerPositionType::MidfielderRight),
                role_levels: RoleLevels::natural(PlayerPositionType::MidfielderRight),
                age: 27,
                estimated_value: 20_000_000.0,
                is_listed: false,
                is_loan_listed: false,
                public_roles: None,
                skill_ability: ability,
                planned_share: None,
                observed_ceiling: ability,
                recent_growth: 0.0,
                observable_level: ability,
                pathway_stage: PathwayStage::Rotation,
                average_rating: 8.4,
                goals: 23,
                assists: 3,
                appearances: 23,
                negotiating_ambition: 14.0,
                current_reputation: 5_500,
                home_reputation: 6_000,
                world_reputation: 3_000,
                country_reputation: 5_000,
                club_world_reputation: 6_000,
                club_best_in_group: ability,
                is_injured: false,
                contract_months_remaining: 30,
                salary: 3_000_000,
                seller_ctx: SellerPlausibilityContext {
                    club_reputation_score: 0.60,
                    league_reputation: 6_000,
                    league_id: None,
                    position_group_rank: 0,
                    squad_status: PlayerSquadStatus::KeyPlayer,
                    is_transfer_requested: false,
                    is_unhappy: false,
                    in_debt: false,
                    days_on_market: 0,
                    market_resignation: 0.0,
                    club_matches_played: 0,
                    big_stage_inclination: 0.0,
                    is_marketed: false,
                },
                language_profile: LanguageProfile::default(),
                international_apps: 0,
                career_record: CareerRecordSnapshot::default(),
                level_floor: LevelFloor::none(),
                asking_wage: 0.0,
                refusal_price: 0.0,
            };
            s.level_floor = PlayerSummaryBuilder::level_floor(&s);
            s
        }

        /// Same player, ordinary output — the control.
        fn ordinary_foreigner(ability: u8) -> PlayerSummary {
            let mut s = Self::massalyga(ability);
            s.player_id = 9002;
            s.goals = 3;
            s.assists = 1;
            s.average_rating = 6.6;
            s
        }
    }

    #[test]
    fn official_appearances_draw_distinct_observers_through_tournament_coverage() {
        use crate::continent::competitions::{CompetitionStage, CompetitionTier};
        use crate::league::result::appearances::Madrid;
        use chrono::Duration;
        let date = NaiveDate::from_ymd_opt(2027, 4, 5).unwrap();
        let domestic = Madrid::recruitment_evidence(None, &[8, 3], false, date);
        let cup = Some((CompetitionTier::EuropaLeague, CompetitionStage::GroupStage));
        let europe = Madrid::recruitment_evidence(cup, &[8, 3], false, date);
        let older = Madrid::recruitment_evidence(None, &[8, 3], false, date + Duration::days(1095));
        let regular = Madrid::recruitment_evidence(None, &[90, 90, 90], true, date);
        let semi = Madrid::recruitment_evidence(
            Some((CompetitionTier::EuropaLeague, CompetitionStage::SemiFinals)),
            &[8, 3],
            false,
            date,
        );
        assert!(regular.recognition() > europe.recognition());
        assert!(semi.recognition() > europe.recognition());
        assert!(
            europe.recognition() > domestic.recognition()
                && domestic.recognition() > older.recognition()
        );

        let look = |reputation, code: &str, continent, record: &RecruitmentExperience| {
            let mut country = Fx::country(reputation);
            country.code = code.into();
            country.continent_id = continent;
            let club = &mut country.clubs[0];
            let standing = club.teams.main().unwrap().reputation.overall_score();
            let level =
                TierBands::tier_starter_ca_score(standing, PlayerFieldPositionGroup::Midfielder);
            club.teams.main_mut().unwrap().players = PlayerCollection::new(
                (1..=4)
                    .map(|i| Fx::player(800 + i, level.saturating_sub(20)))
                    .collect(),
            );
            let mut target = Fx::ordinary_foreigner(level);
            target.age = 18;
            target.estimated_value = 110_000.0;
            target.salary = 22_000;
            target.seller_ctx.club_reputation_score = standing;
            target.seller_ctx.position_group_rank = 8;
            target.region = ScoutingRegion::MiddleEastEurope;
            target.goals = 0;
            target.assists = 0;
            target.appearances = 0;
            target.average_rating = 0.0;
            target.experience = record.clone();
            let summaries = [target];
            let index = WorldPoolIndex::build(&summaries);
            let pool = WorldPool::new(&summaries, &index).foreign(country.id);
            for _ in 0..2 {
                FormWatch::scan_breakout_form(&mut country, pool, &MarketMap::default(), date);
            }
            let rows = country.clubs[0]
                .transfer_plan
                .monitorings_for_player(summaries[0].player_id);
            assert!(rows.len() <= 1);
            rows.first()
                .and_then(|row| row.appearance_at_discovery.clone())
        };
        let empty = Default::default();
        for (rep, code, continent, domestic_observer, tournament_observer) in [
            (3_600, "az", 1, true, true),
            (3_600, "it", 1, false, true),
            (3_600, "br", 3, false, false),
        ] {
            assert!(look(rep, code, continent, &empty).is_none());
            assert_eq!(
                look(rep, code, continent, &domestic).is_some(),
                domestic_observer,
                "{code} league"
            );
            let found = look(rep, code, continent, &europe);
            assert_eq!(found.is_some(), tournament_observer, "{code} tournament");
            if let Some((observed, row)) = found {
                assert_eq!(observed, date);
                assert_eq!(
                    row.example.context.round,
                    Some(CompetitionStage::GroupStage)
                );
                assert_eq!(row.example.context.side.name, "Real Madrid");
            }
        }
        assert!(look(3_600, "az", 1, &older).is_none());
    }

    impl FormWatch {
        pub(crate) fn madrid_pursuit(
            tournament: bool,
            affordable: bool,
            domestic: bool,
        ) -> (SimulatorData, u32, NaiveDate, bool) {
            Self::madrid_pursuit_in(tournament, affordable, domestic, false, false)
        }

        pub(crate) fn madrid_pursuit_in(
            tournament: bool,
            affordable: bool,
            domestic: bool,
            rolled: bool,
            quota_full: bool,
        ) -> (SimulatorData, u32, NaiveDate, bool) {
            use crate::PlayerClubContract;
            use crate::competitions::global::GlobalCompetitions;
            use crate::continent::Continent;
            use crate::continent::competitions::{CompetitionStage, CompetitionTier};
            use crate::league::result::appearances::Madrid;
            use crate::transfers::pipeline::approach::ApproachPass;
            use crate::transfers::pipeline::shortlist::ShortlistPass;
            use crate::transfers::pipeline::{TransferNeedPriority, TransferRequest};
            use crate::transfers::scouting::recruitment::meeting::MeetingPass;
            use crate::transfers::tests::kit::{TestClub, TestCountry, TestPlayer};
            let tournament = tournament.then_some((
                CompetitionTier::EuropaLeague,
                CompetitionStage::QuarterFinals,
            ));
            let year = if rolled { 2029 } else { 2027 };
            let mut player = Madrid::recruitment_player_in(tournament, &[8, 3], false, year);
            let player_id = player.id;
            let mut date = NaiveDate::from_ymd_opt(year, 7, 1).unwrap();
            while date.weekday() != Weekday::Mon {
                date += chrono::Duration::days(1);
            }
            let mut home = Fx::country(3_600);
            home.code = "it".into();
            if rolled {
                let plan = &mut home.clubs[0].transfer_plan;
                let old = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
                for i in 0..FormWatch::breakout_watch_monitor_cap(1.0) as u32 {
                    plan.scout_monitoring.push(ScoutPlayerMonitoring::new(
                        i,
                        77,
                        900_000 + i,
                        ScoutMonitoringSource::StaffRecommendation,
                        old,
                    ));
                }
                for _ in 0..2 {
                    plan.reset_for_window();
                    plan.initialized = true;
                }
            }
            let team = home.clubs[0].teams.main_mut().unwrap();
            let group = PlayerFieldPositionGroup::Midfielder;
            let level = TierBands::tier_starter_ca_score(team.reputation.overall_score(), group);
            let pos = PlayerPositionType::MidfielderCenter;
            team.players = PlayerCollection::new(
                (1..=4)
                    .map(|i| Fx::player(800 + i, level.saturating_sub(20)))
                    .collect(),
            );
            let athlete = TestPlayer::new(player_id)
                .position(pos)
                .ability(level)
                .potential(level.saturating_add(20))
                .skills_match_ability()
                .build();
            player.skills = athlete.skills;
            player.positions = athlete.positions;
            TestDisplay::preseason(
                &mut player,
                NaiveDate::from_ymd_opt(year, 1, 1).unwrap(),
                level,
            );
            // The scout can also see a competitive campaign before the
            // April visit. A stale preseason alone cannot settle the job.
            TestDisplay::at_level(&mut player, date - chrono::Duration::weeks(14), level);
            player.player_attributes = athlete.player_attributes;
            player.country_id = 2;
            player.contract = Some(PlayerClubContract::new(
                22_000,
                NaiveDate::from_ymd_opt(year + 2, 6, 30).unwrap(),
            ));
            let mut others: Vec<_> = (9100..9108)
                .map(|i| Fx::player(i, level.saturating_add(12)))
                .collect();
            others.push(player);
            let seller_country = if domestic { 1 } else { 2 };
            let seller_club = TestClub::new(300)
                .location_country_id(seller_country)
                .reputation(3_600)
                .players(others)
                .build();
            let mut seller = TestCountry::new(seller_country)
                .code(if domestic { "it" } else { "az" })
                .reputation(3_600)
                .clubs(vec![seller_club])
                .build();
            let map = MarketMap::default();
            let summary = PlayerSummaryBuilder::one(
                &seller,
                &seller.clubs[0],
                seller.clubs[0]
                    .teams
                    .main()
                    .unwrap()
                    .players
                    .find(player_id)
                    .unwrap(),
                date,
            )
            .unwrap();
            let summaries = [summary];
            let idx = WorldPoolIndex::build(&summaries);
            let pool = WorldPool::new(&summaries, &idx);
            let request = TransferRequest::new(
                1,
                pos,
                TransferNeedPriority::Critical,
                TransferNeedReason::QualityUpgrade,
                level.saturating_sub(8),
                level,
                4_000_000.0,
            );
            home.clubs[0].transfer_plan.transfer_requests.push(request);
            let seen = date - chrono::Duration::weeks(13);
            let april = [PlayerSummaryBuilder::one(
                &seller,
                &seller.clubs[0],
                seller.clubs[0]
                    .teams
                    .main()
                    .unwrap()
                    .players
                    .find(player_id)
                    .unwrap(),
                seen,
            )
            .unwrap()];
            if domestic {
                home.clubs.append(&mut seller.clubs);
            }
            let april_index = WorldPoolIndex::build(&april);
            FormWatch::scan_breakout_form(
                &mut home,
                WorldPool::new(&april, &april_index).foreign(1),
                &map,
                seen,
            );
            let watched = !home.clubs[0]
                .transfer_plan
                .monitorings_for_player(player_id)
                .is_empty();
            if !affordable {
                home.clubs[0].finance.wage_budget = Some(CurrencyValue::new(1.0, Currency::Usd));
            }
            for week in 0..4 {
                let day = date + chrono::Duration::days(week * 7);
                FormWatch::scan_breakout_form(&mut home, pool.foreign(1), &map, day);
                ScoutingPass::assign_scouts(&mut home, pool, &map, day);
                ScoutingPass::process_scouting(&mut home, pool.foreign(1), day, &map);
                MeetingPass::run_recruitment_meetings(&mut home, day);
                StaffRecommendations::process_staff_recommendations(&mut home, pool, &map, day);
                ShortlistPass::build_shortlists(&mut home, pool, &map, day);
            }
            let mut data = SimulatorData::new(
                date.and_hms_opt(12, 0, 0).unwrap(),
                vec![Continent::new(
                    1,
                    "Europe".into(),
                    if domestic {
                        vec![home]
                    } else {
                        vec![home, seller]
                    },
                    vec![],
                )],
                GlobalCompetitions::new(vec![]),
            );
            let opened = date + chrono::Duration::days(21);
            data.country_mut(1)
                .unwrap()
                .transfer_market
                .transfer_window_open = true;
            if quota_full {
                data.country_mut(1)
                    .unwrap()
                    .regulations
                    .foreign_player_limit = Some(0);
            }
            ShortlistPass::evaluate_board_approvals(data.country_mut(1).unwrap(), opened);
            if domestic {
                ApproachPass::initiate_negotiations(data.country_mut(1).unwrap(), &map, opened);
            } else {
                ApproachPass::initiate_foreign_negotiations(&mut data, 1, opened);
            }
            (data, player_id, opened, watched)
        }
    }

    #[test]
    fn a_full_scouting_department_can_finish_a_file_it_already_owns() {
        let mut country = Fx::country(8_200);
        let date = Fx::monday();
        let club = &mut country.clubs[0];
        let team = club.teams.main().unwrap();
        let rep = team.reputation.overall_score();
        let staff = team.staffs.resolve_for_transfers();
        let scout = staff
            .director_of_football
            .map(|s| s.id)
            .or_else(|| staff.scouts.first().map(|s| s.id))
            .unwrap_or(team.staffs.head_coach().id);
        let star = Fx::massalyga(TierBands::tier_starter_ca_score(
            rep,
            PlayerFieldPositionGroup::Midfielder,
        ));
        let cap = FormWatch::breakout_watch_monitor_cap(rep);
        for n in 0..cap {
            let id = if n == 0 {
                star.player_id
            } else {
                900_000 + n as u32
            };
            club.transfer_plan
                .scout_monitoring
                .push(ScoutPlayerMonitoring::new(
                    n as u32,
                    scout,
                    id,
                    ScoutMonitoringSource::StaffRecommendation,
                    date,
                ));
        }
        let source = [star];
        let index = WorldPoolIndex::build(&source);
        let pool = WorldPool::new(&source, &index).foreign(country.id);
        FormWatch::scan_breakout_form(&mut country, pool, &MarketMap::default(), date);
        let plan = &country.clubs[0].transfer_plan;
        assert_eq!(plan.scout_monitoring.len(), cap);
        assert!(
            plan.staff_recommendations
                .iter()
                .any(|r| r.player_id == source[0].player_id)
        );
    }

    /// The Massalyga case: sustained elite output at a big club in a
    /// smaller country must surface to a foreign buyer with global
    /// scouting reach — monitoring, durable memory AND a staff
    /// recommendation, even though he is contented and unlisted.
    #[test]
    fn foreign_breakout_star_is_discovered_without_being_listed() {
        let mut country = Fx::country(8_200);
        let rep_score = country.clubs[0].teams.teams[0].reputation.overall_score();
        let ability =
            TierBands::tier_starter_ca_score(rep_score, PlayerFieldPositionGroup::Midfielder);
        let star = Fx::massalyga(ability);
        let index = WorldPoolIndex::build(from_ref(&star));
        let pool = WorldPool::new(from_ref(&star), &index).foreign(country.id);

        FormWatch::scan_breakout_form(&mut country, pool, &MarketMap::default(), Fx::monday());

        let plan = &country.clubs[0].transfer_plan;
        assert!(
            !plan.monitorings_for_player(star.player_id).is_empty(),
            "the scouting department must open a file on a 23-goal 8.4-rated foreigner"
        );
        assert!(
            plan.known_player(star.player_id).is_some(),
            "the club must remember who and where he is — he exists on no domestic roster"
        );
        assert!(
            plan.staff_recommendations.iter().any(|r| {
                r.player_id == star.player_id
                    && r.recommendation_type == RecommendationType::PerformanceBreakout
            }),
            "the find must be filed as a recommendation so it can become a pursuit"
        );
    }

    /// The same find, for a club that could never hold what he would ask
    /// to move: the watch does not follow him at all.
    #[test]
    fn a_foreign_breakout_whose_standing_does_not_fit_is_not_followed() {
        let mut country = Fx::country(8_200);
        let rep_score = country.clubs[0].teams.teams[0].reputation.overall_score();
        let ability =
            TierBands::tier_starter_ca_score(rep_score, PlayerFieldPositionGroup::Midfielder);
        let mut star = Fx::massalyga(ability);
        star.asking_wage = 1.0e10;
        let index = WorldPoolIndex::build(from_ref(&star));
        let pool = WorldPool::new(from_ref(&star), &index).foreign(country.id);

        FormWatch::scan_breakout_form(&mut country, pool, &MarketMap::default(), Fx::monday());

        let plan = &country.clubs[0].transfer_plan;
        assert!(plan.monitorings_for_player(star.player_id).is_empty());
        assert!(
            !plan
                .staff_recommendations
                .iter()
                .any(|r| r.player_id == star.player_id)
        );
    }

    /// Goals can put him on the department's books while a duty remains unobserved.
    #[test]
    fn public_interest_without_a_role_reading_stays_a_discovery() {
        let mut country = Fx::country(8_200);
        let rep = country.clubs[0].teams.teams[0].reputation.overall_score();
        let star = Fx::massalyga(TierBands::tier_starter_ca_score(
            rep,
            PlayerFieldPositionGroup::Midfielder,
        ));
        let index = WorldPoolIndex::build(from_ref(&star));
        let pool = WorldPool::new(from_ref(&star), &index);
        FormWatch::scan_breakout_form(
            &mut country,
            pool.foreign(1),
            &MarketMap::default(),
            Fx::monday(),
        );
        StaffRecommendations::process_staff_recommendations(
            &mut country,
            pool,
            &MarketMap::default(),
            Fx::monday(),
        );
        let plan = &country.clubs[0].transfer_plan;
        assert!(
            plan.staff_recommendations
                .iter()
                .any(|r| r.player_id == star.player_id)
        );
        assert!(plan.transfer_requests.is_empty());
        assert!(plan.shortlists.is_empty());
    }

    #[test]
    fn ordinary_foreign_output_is_not_discovered() {
        let mut country = Fx::country(8_200);
        let rep_score = country.clubs[0].teams.teams[0].reputation.overall_score();
        let ability =
            TierBands::tier_starter_ca_score(rep_score, PlayerFieldPositionGroup::Midfielder);
        let plain = Fx::ordinary_foreigner(ability);
        let index = WorldPoolIndex::build(from_ref(&plain));
        let pool = WorldPool::new(from_ref(&plain), &index).foreign(country.id);

        FormWatch::scan_breakout_form(&mut country, pool, &MarketMap::default(), Fx::monday());

        assert!(
            country.clubs[0]
                .transfer_plan
                .monitorings_for_player(plain.player_id)
                .is_empty(),
            "3 goals at 6.6 is not a breakout - no file is opened"
        );
    }

    /// A modest club has no scouting network abroad — the same star
    /// stays invisible to it. Form travels only as far as a club's
    /// actual reach.
    #[test]
    fn a_small_club_has_no_network_to_see_him() {
        let mut country = Fx::country(2_000);
        let star = {
            let mut s = Fx::massalyga(90);
            // Put him in a region a backyard-only network can't cover.
            s.region = ScoutingRegion::from_country(3, "BR");
            s
        };
        let index = WorldPoolIndex::build(from_ref(&star));
        let pool = WorldPool::new(from_ref(&star), &index).foreign(country.id);

        FormWatch::scan_breakout_form(&mut country, pool, &MarketMap::default(), Fx::monday());

        assert!(
            country.clubs[0]
                .transfer_plan
                .monitorings_for_player(star.player_id)
                .is_empty(),
            "a low-reputation club's scouting reach stops at its own backyard"
        );
    }
}

#[cfg(test)]
mod discovery_bar_tests {
    use super::*;

    /// A Super Lig club (rep 7300) watched from a country whose best
    /// competition is the Premier League (rep 9200) — a genuine step up.
    const EXPORTER_LEAGUE: u16 = 7_300;
    const BIG_STAGE: u16 = 9_200;

    #[test]
    fn a_settled_player_faces_the_full_bar() {
        let bar = FormWatch::discovery_bar(0.0, EXPORTER_LEAGUE, BIG_STAGE);
        assert_eq!(bar, BreakoutPerformanceSignal::BREAKOUT_THRESHOLD);
    }

    #[test]
    fn a_visibly_restless_player_lowers_it_by_a_third() {
        // The level the shipped model calls "publicly restless" (0.40) is
        // where the old on/off bypass used to sit — and it needed a FORMAL
        // request on top, which is why it almost never fired.
        let bar = FormWatch::discovery_bar(0.40, EXPORTER_LEAGUE, BIG_STAGE);
        assert!((bar - 35.0).abs() < 0.01, "bar was {bar}");
    }

    #[test]
    fn the_relief_bottoms_out_at_the_absolute_floor() {
        let bar = FormWatch::discovery_bar(1.0, EXPORTER_LEAGUE, BIG_STAGE);
        assert_eq!(bar, FormWatch::TOUTED_BREAKOUT_FLOOR);
    }

    #[test]
    fn a_watcher_who_is_no_bigger_a_stage_gets_no_relief() {
        // A sideways move answers nothing the player is asking for, so his
        // willingness cannot lower anybody's bar.
        let bar = FormWatch::discovery_bar(1.0, EXPORTER_LEAGUE, EXPORTER_LEAGUE + 400);
        assert_eq!(bar, BreakoutPerformanceSignal::BREAKOUT_THRESHOLD);
    }

    #[test]
    fn throughput_widens_with_reputation_and_never_shrinks() {
        let minnow_pass = FormWatch::breakout_watch_per_pass(0.0);
        let giant_pass = FormWatch::breakout_watch_per_pass(1.0);
        assert_eq!(minnow_pass, FormWatch::BREAKOUT_WATCH_PER_PASS);
        assert!(giant_pass > minnow_pass, "{giant_pass} !> {minnow_pass}");

        let minnow_cap = FormWatch::breakout_watch_monitor_cap(0.0);
        let giant_cap = FormWatch::breakout_watch_monitor_cap(1.0);
        assert_eq!(minnow_cap, FormWatch::BREAKOUT_WATCH_MONITOR_CAP);
        assert!(giant_cap > minnow_cap, "{giant_cap} !> {minnow_cap}");
    }
}
