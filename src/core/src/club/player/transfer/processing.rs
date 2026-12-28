use crate::club::player::StuckCareerScan;
use crate::club::player::adaptation::{AdaptationFailureSignals, AdaptationSquadContext};
use crate::club::player::behaviour_config::HappinessConfig;
use crate::club::player::mind::objective::Action;
use crate::club::player::mind::{
    CareerArc, GoalBridge, GoalEvidence, GoalKind, GoalOrigin, GoalStatus, MindClock,
};
use crate::club::player::model::player::TransferRequestReason;
use crate::club::player::player::Player;
use crate::club::player::transfer::stage::{BigStagePull, BigStagePullContext};
use crate::club::{Person, PlayerMailbox, PlayerResult, PlayerStatusType};
use crate::context::GlobalContext;
use crate::transfers::TransferRoutePolicy;
use crate::utils::DateUtils;
use crate::{
    CareerDesireEventContext, CareerDesireEvidence, CareerDesireKind, HappinessEventCause,
    HappinessEventContext, HappinessEventFollowUp, HappinessEventScope, HappinessEventSeverity,
    HappinessEventType, LifeSimulationDesireContext, LifeSimulationDesireKind,
    LifeSimulationSeverity, LifeSimulationTrigger, PlayerSquadStatus, TeamType,
};
use chrono::NaiveTime;
use chrono::{Months, NaiveDate, NaiveDateTime};

/// Continent ids matching the values documented in
/// `transfers::scouting_region`: 1 = Europe, 3 = South America.
const CONTINENT_EUROPE: u32 = 1;
const CONTINENT_SOUTH_AMERICA: u32 = 3;

/// Minimum number of days a player must *continuously* hold the `Unh`
/// status before generic unhappiness escalates into a formal transfer
/// request — and, through the country listing pass, an actual transfer
/// listing. ≈ 6 months: the manager-talk and loan paths get a full half
/// season to resolve the grievance before the club acts on it. Shared
/// with the country listing pass (`evaluate_player_listing`) so the
/// request and the listing agree on exactly when unhappiness becomes a
/// sell signal.
pub(crate) const UNHAPPY_LISTING_MIN_DAYS: i64 = 182;

/// What years without a first-team shirt have hardened into.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FirstTeamFootballAsk {
    /// Young enough that a season away is a career step: he wants to be
    /// sent somewhere he plays, and the club keeps him. Carries how hard
    /// he is pushing, 0..1.
    Loan(f32),
    /// One formal football request, with a season away still acceptable.
    TransferOrLoan,
    /// The waiting is over — a standing request to leave for a club that
    /// will pick him.
    Transfer,
}

/// Inputs the weekly tick collects from `GlobalContext` once and feeds
/// into [`Player::process_transfer_desire`]. Decoupled from
/// `GlobalContext` so the desire logic stays unit-testable and the
/// player code never walks the simulator world.
#[derive(Debug, Clone, Default)]
pub struct TransferDesireContext<'a> {
    /// Country id of the player's current club. 0 if unknown.
    pub club_country_id: u32,
    /// Continent id of the player's current club country (matches the
    /// values in `transfers::scouting_region`). 0 if unknown.
    pub club_continent_id: u32,
    /// Continent id of the player's nationality country. `None` when his
    /// passport has never been stamped — never a `0` sentinel, because
    /// continent 0 is Africa and every African abroad then read as
    /// "nationality unknown".
    pub player_nationality_continent_id: Option<u32>,
    /// Country / club country code for the local-language check.
    /// Empty if unknown.
    pub country_code: &'a str,
    /// League reputation (0..10000). 0 if unknown.
    pub league_reputation: u16,
    /// Club reputation 0..1 normalised. 0.0 if unknown.
    pub club_reputation: f32,
    /// Current league position (1-based). 0 if unknown.
    pub league_position: u8,
    /// Number of teams in the league. 0 if unknown.
    pub league_size: u8,
    /// Season progress 0.0..1.0.
    pub season_progress: f32,
    /// Tier of the main league (1 = top flight). 0 if unknown.
    pub main_league_tier: u8,
    /// Caller-supplied hint that the current club is on a credible
    /// continental qualification path this season — top-third in a top
    /// tier league or an active continental cup run. Read by the
    /// European-ambition detector to avoid firing for clubs already in
    /// the path.
    pub has_continental_path_hint: bool,
    /// Authoritative (not heuristic) evidence that the club cannot offer
    /// continental football this season — a continental ban, or known
    /// non-participation. When set, the European-ambition detector skips
    /// its elite-reputation suppression so a banned elite club's stars can
    /// still voice their frustration (the path hint already reads false).
    pub continental_path_known_absent: bool,
    /// Compatriots / shared-language teammates currently in the squad.
    /// Drives `NoCompatriotSupport` and feeds the chronic-failure
    /// detector.
    pub same_language_or_nationality_teammates: u8,
    /// True if the player's last transfer destination is a favourite
    /// club. Drives the dream-move suppression bar.
    pub destination_is_favourite: bool,
    /// True if the club country == player nationality country.
    pub club_in_home_country: bool,
    /// True when the player's current club country is currently barred
    /// from UEFA competitions (Russia after 2022-02-28). When set, the
    /// European-ambition detector must NOT let its elite-club shortcut
    /// suppress the desire mood — a top Russian club CAN'T offer
    /// continental football regardless of reputation, so its ambitious
    /// stars are legitimately frustrated.
    pub country_uefa_suspended: bool,
    /// Which squad currently holds the player's registration. `None` when
    /// the caller didn't know it. Read by the big-stage pull so a prime-age
    /// player parked in a B/reserve squad reads as further from the stage
    /// he is chasing, not closer to it.
    pub squad_team_type: Option<TeamType>,
    /// Days until the next registration window opens, 0 while one is
    /// open. `None` when no calendar is in view.
    pub days_to_next_window: Option<u16>,
}

impl<'a> TransferDesireContext<'a> {
    /// Build the desire context from the active `GlobalContext` and
    /// the player. Reads only what the global context already
    /// surfaces (club country / continent / league reputation /
    /// position), plus the player's stored country and favourite
    /// clubs. Unknown axes default to 0 / empty so the desire helpers
    /// fail closed (no firing) rather than producing false positives.
    ///
    /// `player_nationality_continent_id` is supplied by the caller in
    /// the same way the free-agent matcher already does — the player
    /// knows only `country_id`, the simulator knows the country →
    /// continent mapping. Without it (zero), all continent gates
    /// fail closed.
    pub fn from_global(player: &Player, gc: &'a GlobalContext<'_>) -> Self {
        let country_code = gc.country.as_ref().map(|c| c.code.as_str()).unwrap_or("");
        let club_country_id = gc.country.as_ref().map(|c| c.id).unwrap_or(0);
        let club_continent_id = gc.continent.as_ref().map(|c| c.id()).unwrap_or(0);
        // Reputation of the competitive stage this player's club occupies.
        // `gc.league` is only attached on the league-simulation path — the
        // weekly player tick runs country → club → team, so a bare
        // `gc.league` read is always `None` there and every league-gap
        // desire silently failed closed. Read the club's main competition
        // first (career ambition keys off the club's stage, not off which
        // squad he currently trains with), then the team's own league for
        // callers without club context, then the league context itself.
        let league_reputation = [
            gc.club.as_ref().map(|c| c.league_reputation).unwrap_or(0),
            gc.team
                .as_ref()
                .and_then(|t| t.league_reputation)
                .unwrap_or(0),
            gc.league.as_ref().map(|l| l.reputation).unwrap_or(0),
        ]
        .into_iter()
        .find(|rep| *rep > 0)
        .unwrap_or(0);
        // Same argument for club standing: a Spartak-2 player is at
        // Spartak. Prefer the club's main-team reputation over whichever
        // squad happens to hold his registration this week.
        let club_reputation = gc
            .club
            .as_ref()
            .map(|c| c.main_team_reputation as f32 / 10_000.0)
            .filter(|rep| *rep > 0.0)
            .or_else(|| gc.team.as_ref().map(|t| t.reputation))
            .unwrap_or(0.0);
        let (league_position, league_size, total_matches, matches_played, main_league_tier) = gc
            .club
            .as_ref()
            .map(|c| {
                (
                    c.league_position,
                    c.league_size,
                    c.total_league_matches,
                    c.league_matches_played,
                    c.main_league_tier,
                )
            })
            .unwrap_or((0, 0, 0, 0, 0));
        let season_progress = if total_matches > 0 {
            (matches_played as f32 / total_matches as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let club_in_home_country = club_country_id != 0 && club_country_id == player.country_id;

        // UEFA-suspension flag (Russia after 2022-02-28). Treated as a
        // first-class continental ban so the elite-reputation shortcut
        // cannot paper over a real federation suspension.
        let country_uefa_suspended =
            TransferRoutePolicy::is_uefa_suspended(country_code, gc.simulation.date.date());

        // Continental-access picture — see
        // [`ContinentalPathHeuristic::is_on_path`] for the realism rules.
        // Live continental-cup state (current participant / qualified for
        // next / ban) isn't surfaced through `GlobalContext` yet, so those
        // default to "unknown"; the reputation-based elite floors carry the
        // realism and keep elite European clubs (Real Madrid, Bayern, …)
        // off the "wants Europe" path. The season-position fallback only
        // kicks in once the table is meaningful. UEFA-suspended countries
        // feed `continental_ban` so a top Russian club is treated as
        // banned regardless of reputation.
        let continental_access = ContinentalAccessContext {
            current_continental_competition: None,
            qualified_for_next_continental_competition: None,
            club_reputation,
            league_reputation,
            main_league_tier,
            league_position,
            league_size,
            season_progress,
            club_continent_id,
            continental_ban: country_uefa_suspended,
        };
        let has_continental_path_hint = ContinentalPathHeuristic::from_access(&continental_access)
            .is_on_path(&continental_access);
        let continental_path_known_absent = continental_access.path_known_absent();

        let destination_is_favourite = gc
            .club
            .as_ref()
            .map(|c| player.favorite_clubs.contains(&c.id))
            .unwrap_or(false);

        // Squad social view computed at team weekly pre-tick (see
        // `SquadSocialViewBuilder`). Defaults to zero when the pre-tick
        // hasn't run yet (newly-loaded save, mid-week first sim, etc.).
        let same_language_or_nationality_teammates = player
            .squad_social_view
            .as_ref()
            .map(|v| v.same_language_or_nationality())
            .unwrap_or(0);

        TransferDesireContext {
            club_country_id,
            club_continent_id,
            player_nationality_continent_id: player.nationality_continent_id,
            country_code,
            league_reputation,
            club_reputation,
            league_position,
            league_size,
            season_progress,
            main_league_tier,
            has_continental_path_hint,
            continental_path_known_absent,
            same_language_or_nationality_teammates,
            destination_is_favourite,
            club_in_home_country,
            country_uefa_suspended,
            squad_team_type: gc.team.as_ref().and_then(|t| t.team_type),
            days_to_next_window: gc
                .country
                .as_ref()
                .map(|c| c.days_to_next_window)
                .filter(|days| *days != u16::MAX),
        }
    }
}

/// Coarse continental-competition buckets a club may participate in or
/// qualify for. The desire logic only cares whether the club holds a
/// *European* berth (UCL/UEL/UECL) — the South-American and `Other`
/// variants round out the model so the same context can describe any
/// club without lying about which tier it sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContinentalCompetitionTier {
    ChampionsLeague,
    EuropaLeague,
    ConferenceLeague,
    CopaLibertadores,
    Other,
}

impl ContinentalCompetitionTier {
    /// True for the three European tiers. A club playing (or qualified
    /// for) any of these already offers the European football an
    /// ambitious player is chasing.
    fn is_european(self) -> bool {
        matches!(
            self,
            ContinentalCompetitionTier::ChampionsLeague
                | ContinentalCompetitionTier::EuropaLeague
                | ContinentalCompetitionTier::ConferenceLeague
        )
    }
}

/// Full picture of the current club's access to continental football —
/// see [`ContinentalPathHeuristic::is_on_path`] for the realism rules.
/// Built once per weekly tick alongside [`TransferDesireContext`].
///
/// The simulator doesn't yet surface live continental-cup state into
/// `GlobalContext`, so `current_continental_competition`,
/// `qualified_for_next_continental_competition` and `continental_ban`
/// default to "unknown" when built from the world. The reputation-based
/// elite floors carry the realism until that state is plumbed through,
/// and the live fields take precedence the moment they are.
#[derive(Debug, Clone, Default)]
pub struct ContinentalAccessContext {
    /// Continental competition the club is playing in this season, if any.
    pub current_continental_competition: Option<ContinentalCompetitionTier>,
    /// Continental competition already secured for next season, if known.
    pub qualified_for_next_continental_competition: Option<ContinentalCompetitionTier>,
    /// Club reputation, 0.0..1.0 normalised.
    pub club_reputation: f32,
    /// League reputation, 0..10000.
    pub league_reputation: u16,
    /// Tier of the main league (1 = top flight). 0 if unknown.
    pub main_league_tier: u8,
    /// Current league position (1-based). 0 if unknown.
    pub league_position: u8,
    /// Number of teams in the league. 0 if unknown.
    pub league_size: u8,
    /// Season progress 0.0..1.0.
    pub season_progress: f32,
    /// Continent id of the club's country (1 = Europe, 3 = South America).
    pub club_continent_id: u32,
    /// True when the club is barred from continental competition this
    /// season (FFP / disciplinary). A banned elite club can still
    /// generate ambition frustration, so this does NOT auto-suppress.
    pub continental_ban: bool,
}

impl ContinentalAccessContext {
    /// True when authoritative evidence — not a cheap reputation/position
    /// heuristic — shows the club cannot offer continental football this
    /// season. A continental ban is the clearest case; both berth slots
    /// resolved to non-European also counts. When this holds, the
    /// European-ambition detector must NOT let its elite-reputation
    /// shortcut re-suppress the mood — a banned elite club's stars are
    /// legitimately frustrated. Unknown berth state falls through to the
    /// reputation-based suppression instead.
    pub fn path_known_absent(&self) -> bool {
        if self.continental_ban {
            return true;
        }
        let current_known_non_european = self
            .current_continental_competition
            .is_some_and(|c| !c.is_european());
        let next_known_non_european = self
            .qualified_for_next_continental_competition
            .is_some_and(|c| !c.is_european());
        current_known_non_european && next_known_non_european
    }
}

/// Tunables for the European-ambition desire detector and the elite-club
/// suppression floors. Centralised so the thresholds can't drift between
/// [`ContinentalPathHeuristic::is_on_path`] and
/// [`Player::detect_continental_competition_desire`] — both read the same
/// numbers from here.
#[derive(Debug, Clone, Copy)]
pub struct EuropeanAmbitionConfig {
    /// Minimum `ambition` personality before the mood can fire.
    pub min_ambition: f32,
    /// Inclusive age band — outside it the move-for-Europe story doesn't fit.
    pub min_age: u8,
    pub max_age: u8,
    /// Minimum current ability to plausibly play European football.
    pub min_ca: f32,
    /// Minimum *blended* standing (see
    /// [`crate::PlayerAttributes::effective_reputation`]) to plausibly
    /// attract a European move.
    ///
    /// Deliberately NOT raw `world_reputation`: world fame is earned on
    /// the very stages this desire exists to reach, so a bare world-rep
    /// floor is circular — it excludes every player in a sub-elite or
    /// continentally isolated league, which is the whole target set. The
    /// blend keeps a genuine domestic star (low world, high home/current)
    /// eligible while still rejecting an anonymous squad filler.
    pub min_effective_rep: f32,
    /// Club reputation at/above which an elite European, top-flight,
    /// top-league club is presumed to offer continental football.
    pub elite_club_rep_suppress: f32,
    /// Club reputation at/above which a super-elite European club is
    /// presumed to offer the Champions League ladder regardless of the
    /// league table (Real Madrid, Bayern, Man City, …).
    pub super_elite_rep_suppress: f32,
    /// League reputation floor for the elite-club suppression.
    pub elite_league_rep_floor: u16,
    /// Days between repeat `WantsEuropeanCompetition` emissions.
    pub cooldown_days: u16,
}

impl Default for EuropeanAmbitionConfig {
    fn default() -> Self {
        EuropeanAmbitionConfig {
            min_ambition: 15.0,
            min_age: 22,
            max_age: 31,
            min_ca: 130.0,
            min_effective_rep: 4500.0,
            elite_club_rep_suppress: 0.78,
            super_elite_rep_suppress: 0.88,
            elite_league_rep_floor: 8000,
            cooldown_days: 60,
        }
    }
}

/// Heuristic for "is this club on a credible continental qualification
/// path?" Reputation-aware, season-progress-respecting, and aware of
/// elite European institutions and live continental-cup participation —
/// so an elite European club (or any current participant) is never
/// treated as unable to offer continental football.
///
/// The signal stays conservative — better to underfire (and let the
/// player accept their lot) than to misfire on a low-rep top-flight
/// where merely being in the top half doesn't imply Europe at all.
pub struct ContinentalPathHeuristic {
    pub main_league_tier: u8,
    pub league_reputation: u16,
    pub league_position: u8,
    pub league_size: u8,
    pub season_progress: f32,
}

impl ContinentalPathHeuristic {
    /// Build the season-position heuristic from a [`ContinentalAccessContext`]
    /// so callers don't carry the league-table fields in two places.
    pub fn from_access(access: &ContinentalAccessContext) -> Self {
        ContinentalPathHeuristic {
            main_league_tier: access.main_league_tier,
            league_reputation: access.league_reputation,
            league_position: access.league_position,
            league_size: access.league_size,
            season_progress: access.season_progress,
        }
    }

    /// True if the current club realistically offers continental football.
    ///
    /// Rules (in order — the first to match wins):
    ///   1. A continental ban does NOT prove the club is on the path. A
    ///      banned elite side still can't offer Europe this season, so
    ///      its players' ambition frustration is legitimate — fail closed
    ///      here before any elite shortcut can paper over the ban.
    ///   2. Currently playing European football (UCL/UEL/UECL) → on the
    ///      path, full stop.
    ///   3. Already qualified for next season's European football → same.
    ///   4. Super-elite European institution (reputation ≥
    ///      `super_elite_rep_suppress`): in the Champions League ladder as
    ///      a baseline. Reputation alone clears it, so missing league-table
    ///      data can't create a false "no Europe". This is the Real Madrid
    ///      / Bayern / Man City floor.
    ///   5. Elite European club in a top-flight, top-reputation league
    ///      (tier 1, league rep ≥ `elite_league_rep_floor`, club rep ≥
    ///      `elite_club_rep_suppress`): a perennial participant even when
    ///      this season's table isn't surfaced.
    ///   6. Otherwise fall back to the season-position heuristic. Missing
    ///      table data fails closed *here only* — the elite shortcuts above
    ///      already protect top clubs from a false negative.
    pub fn is_on_path(&self, access: &ContinentalAccessContext) -> bool {
        let cfg = EuropeanAmbitionConfig::default();

        if access.continental_ban {
            return false;
        }

        if access
            .current_continental_competition
            .is_some_and(ContinentalCompetitionTier::is_european)
        {
            return true;
        }

        if access
            .qualified_for_next_continental_competition
            .is_some_and(ContinentalCompetitionTier::is_european)
        {
            return true;
        }

        let is_european_club = access.club_continent_id == CONTINENT_EUROPE;

        if is_european_club && access.club_reputation >= cfg.super_elite_rep_suppress {
            return true;
        }

        if is_european_club
            && access.main_league_tier == 1
            && access.league_reputation >= cfg.elite_league_rep_floor
            && access.club_reputation >= cfg.elite_club_rep_suppress
        {
            return true;
        }

        self.position_on_path()
    }

    /// Season-position fallback. Tracks whether the club is sitting in a
    /// continental-berth slot on current league standing.
    ///
    /// Rules:
    ///   1. Below tier-1 → not on a path.
    ///   2. League reputation must be ≥ 5500 (mid-tier European or
    ///      strong South American). Below that, even the title-winner
    ///      lands in the qualifying rounds at best, so the player's
    ///      ambition mood should still fire.
    ///   3. The position threshold scales with league reputation:
    ///      - rep ≥ 8500 → top 5 of league size (UCL/UEL spots),
    ///      - rep ≥ 7000 → top 4,
    ///      - rep ≥ 5500 → top 2 (only champion / runner-up).
    ///   4. Before 25% of the season is played, the table is too noisy
    ///      to be load-bearing. Fall back to a reputation-only signal:
    ///      a top-tier club in a high-rep league is presumed to be on
    ///      the path until the season tells us otherwise.
    fn position_on_path(&self) -> bool {
        if self.main_league_tier > 1 {
            return false;
        }
        if self.league_reputation < 5500 {
            return false;
        }
        if self.season_progress < 0.25 {
            // Pre-quarter-season: trust the league-rep band only.
            // High-rep leagues have many continental berths, so a
            // top-tier club there is on the path by default until the
            // table proves otherwise.
            return self.league_reputation >= 7000;
        }
        if self.league_position == 0 || self.league_size == 0 {
            return false;
        }
        let cap = match self.league_reputation {
            r if r >= 8500 => 5,
            r if r >= 7000 => 4,
            _ => 2,
        };
        self.league_position as u32 <= cap
    }
}

impl Player {
    pub(crate) fn process_contract(&mut self, result: &mut PlayerResult, now: NaiveDateTime) {
        // Snapshot threshold inputs before borrowing contract mutably.
        // Career apps for the threshold clause means *club-career* — the
        // sum of every season this player has spent at the current club,
        // not just this season's apps. The history helper sums prior
        // frozen seasons + current-season live stats keyed by the active
        // current-spell team slug.
        let career_apps = self
            .statistics_history
            .current_club_career_apps(self.statistics.played, self.statistics.played_subs);
        let caps = self.player_attributes.international_apps;
        let option_limit = self.extension_limit(now.date());
        if let Some(ref mut contract) = self.contract {
            const ONE_YEAR_DAYS: i64 = 365;

            if contract.days_to_expiration(now) < ONE_YEAR_DAYS {
                // For loaned players this signals the parent club to renew remotely
                result.contract.want_extend_contract = true;
            }

            // Yearly wage-rise clause: applies on the contract anniversary.
            // The helper guards idempotency via a per-year memo so a
            // same-day double tick won't double-apply.
            let _ = contract.try_apply_yearly_wage_rise(now.date());

            // Threshold clauses fire as soon as the daily count crosses
            // the negotiated threshold. Each helper consumes its clause
            // on success so the next tick is a cheap no-op.
            let _ = contract.try_apply_wage_after_career_apps(career_apps);
            let _ = contract.try_apply_wage_after_caps(caps);

            // Final-season auto-extension: triggers once the contract is
            // inside its last 365 days and the player has crossed the
            // appearance threshold this season. Helper handles both
            // gates internally.
            let season_apps = self.statistics.total_games();
            if option_limit.is_some_and(|max| contract.expiration + Months::new(12) <= max) {
                let _ = contract.try_apply_appearance_extension(season_apps, now.date());
            }
        } else if !self.is_on_loan() {
            result.contract.no_contract = true;
        }
    }

    pub(crate) fn process_mailbox(&mut self, result: &mut PlayerResult, now: NaiveDate) {
        PlayerMailbox::process(self, result, now);
    }

    /// Transfer desire based on multiple factors, not just behaviour.
    /// Reads a [`TransferDesireContext`] built once per weekly tick by
    /// `Player::simulate` from `GlobalContext` so the player code never
    /// walks the simulator world.
    /// Whether he can want a move at all: a loanee belongs to his parent
    /// club, and an under-16 has no request to make, only a free release.
    pub(crate) fn may_seek_transfer(&self, now: NaiveDate) -> bool {
        !self.is_on_loan() && DateUtils::age(self.birth_date, now) >= 16
    }

    pub(crate) fn process_transfer_desire(&mut self, now: NaiveDate, ctx: &TransferDesireContext) {
        if !self.may_seek_transfer(now) {
            return;
        }
        let age = DateUtils::age(self.birth_date, now);

        // Honeymoon: newly-transferred players don't fire off a request in
        // the first 21 days regardless of shock events — they need a fair
        // look first (unless behaviour is already broken).
        let recently_transferred = self
            .days_since_transfer(now)
            .map(|d| (0..21).contains(&d))
            .unwrap_or(false);

        self.tick_career_desire_moods(now, ctx, recently_transferred);

        let football_ask = if recently_transferred || self.mind.career.trial_in_progress(now) {
            None
        } else {
            self.first_team_football_ask(now)
        };
        let mut active_reasons =
            self.active_transfer_reasons(now, ctx, age, recently_transferred, football_ask);
        active_reasons.extend(self.answer_manager_grievances(now, ctx.days_to_next_window));

        // ── Parallel run: feed the goal stack ───────────────────
        //
        // Phase 3 of `docs/player_mind.md`. Every reason found above
        // also reinforces the want behind it, while the legacy path
        // above stays exactly as it is and remains the thing that sets
        // `Req`. Nothing downstream reads the stack yet.
        //
        // The point is the equivalence check: the transfer suites here
        // are calibrated, and swapping their input out in one step would
        // invalidate a lot of them at once. Running both means the stack
        // can be shown to reach the same verdict on the same corpus
        // first — after which `TransferRequestReason` becomes a *view*
        // over the stack rather than a separately-computed set.
        //
        self.feed_goals_from_reasons(&active_reasons, now);

        self.answer_transfer_reasons(active_reasons, now);
    }

    /// Runway above which a homesick player asks for a loan rather than a
    /// transfer. 0.7 is roughly age 25 — the top of the population Part I.3
    /// describes, and the same bar
    /// [`crate::transfers::UnsettledAbroadScan`] uses.
    const HOME_LOAN_RUNWAY_BAR: f32 = 0.7;

    /// Pressure a freshly formed `GoHome` is seeded at.
    ///
    /// Just above [`crate::transfers::HomeLoanGates`]'
    /// `WANTS_HOME_BAR` of 0.4, so the want the mind has just formed can
    /// carry the pathway by itself within a tick instead of waiting on
    /// the legacy `WantsReturnHome` mood's recency to do it. It is not
    /// seeded lightly: `return_home_request_pressure` has already found
    /// isolation, tenure and a formed complaint before this runs.
    const HOME_LOAN_SEED_PRESSURE: f32 = 0.45;

    /// He wants to go home, and he wants to play — which for a man this
    /// young means one season somewhere he will, not a move.
    ///
    /// Writes the two wants and stops. No `Req`, no listing, no status.
    /// Two channels read them and neither needs a badge: the parent's own
    /// loan sweep, through
    /// [`crate::transfers::UnsettledAbroadScan`], and the
    /// manager-talk route's home check, which reads
    /// [`crate::Player::home_pull`] and the `GoOutOnLoan` pressure written
    /// here. So the ask reaches the club through the channels a loan
    /// actually travels.
    ///
    /// The home want is seeded ABOVE
    /// [`crate::transfers::HomeLoanGates::WANTS_HOME_BAR`] on
    /// purpose. It is written only when the pressure model has already
    /// found real evidence, and a seed below the bar left the pathway
    /// carried entirely by the legacy `WantsReturnHome` mood's recency —
    /// the mind's own want could never clear its own posting bar.
    fn pursue_loan_home(&mut self, now: NaiveDate) {
        let today = MindClock::day(now);
        let home = GoalBridge::from_transfer_request_reason(TransferRequestReason::ReturnHome);
        self.mind.organs.goals.pursue(
            home.goal,
            home.origin,
            home.evidence,
            home.weight.max(Self::HOME_LOAN_SEED_PRESSURE),
            today,
        );
        self.mind.organs.goals.pursue(
            GoalKind::GoOutOnLoan,
            GoalOrigin::Survival,
            GoalEvidence::of(&[GoalEvidence::HOMESICK, GoalEvidence::NO_FIRST_TEAM_FOOTBALL]),
            0.65,
            today,
        );
    }

    /// Translate this tick's live desire reasons into reinforcement for
    /// the wants behind them.
    ///
    /// Two things the legacy set cannot express, both supplied here:
    ///
    /// * **A closing window.** `WantsFirstTeamFootball` and
    ///   `SalaryUnresolved` press harder as a career burns down or a
    ///   contract runs out. The reason enum has no room for that; the
    ///   goal does, and urgency is what turns a long-held want into a
    ///   demand.
    /// * **A date he gave himself.** A player who has just started
    ///   wanting first-team football gives it until the next window
    ///   before he escalates — which is a thing a real player does and
    ///   the current model has no way to represent at all.
    fn feed_goals_from_reasons(&mut self, reasons: &[TransferRequestReason], now: NaiveDate) {
        if reasons.is_empty() {
            return;
        }

        let age = DateUtils::age(self.birth_date, now);
        let today = MindClock::day(now);
        // Prime years burning down: nothing at 24, total by the mid
        // thirties. Continuous, so there is no birthday at which a
        // player's outlook flips.
        let career_urgency = ((age as f32 - 24.0) / 11.0).clamp(0.0, 1.0);

        for reason in reasons {
            let mapping = GoalBridge::from_transfer_request_reason(*reason);
            let newly_formed = self.mind.organs.goals.pursue(
                mapping.goal,
                mapping.origin,
                mapping.evidence,
                mapping.weight,
                today,
            );

            match mapping.goal {
                // A man running out of career presses sooner.
                GoalKind::PlayFirstTeamFootball | GoalKind::StepUpToABiggerClub => {
                    if career_urgency > 0.0 {
                        self.mind
                            .organs
                            .goals
                            .set_urgency(mapping.goal, career_urgency);
                    }
                    // The first time he wants to play, he gives it until
                    // the next window rather than demanding on the spot.
                    if newly_formed {
                        self.mind
                            .organs
                            .goals
                            .commit_until(mapping.goal, today.saturating_add(180));
                    }
                }
                // A wage grievance presses as the deal runs down — the
                // leverage is in the last year, and he knows it.
                GoalKind::BePaidWhatImWorth => {
                    if let Some(contract) = self.contract.as_ref() {
                        let days_left = (contract.expiration - now).num_days().max(0) as f32;
                        let urgency = (1.0 - days_left / 730.0).clamp(0.0, 1.0);
                        self.mind.organs.goals.set_urgency(mapping.goal, urgency);
                    }
                }
                _ => {}
            }
        }
    }

    /// Has the big-stage ambition earned the right to become a formal
    /// request yet?
    ///
    /// Two routes, both drawn from how these requests actually happen:
    ///
    ///   * **Denial** — a concrete move was blocked. The club turned down a
    ///     bid, vetoed the move he had asked for, or a window closed with
    ///     him still unsold. Nothing hardens an ambition into a demand
    ///     faster than watching it be refused.
    ///   * **Endurance** — no single flashpoint, but the restlessness has
    ///     been on his record long enough to have survived a season. A
    ///     player who has wanted more for a year and seen nothing happen
    ///     stops waiting quietly.
    ///
    /// Deliberately not "is he unhappy": a star at a locally-big club is
    /// structurally content by every morale measure the club can see, and
    /// he is exactly the player this path exists for.
    fn stage_ambition_has_been_denied_or_endured(&self, _now: NaiveDate) -> bool {
        /// A refusal stays raw for this long.
        const DENIAL_WINDOW_DAYS: u16 = 120;
        /// The mood must have been on the record at least this long, which
        /// at the emitter's 45-day cooldown means several separate flare-ups
        /// rather than one bad week.
        const ENDURANCE_DAYS: u16 = 300;

        let denied = self.happiness.recent_events.iter().any(|event| {
            event.days_ago <= DENIAL_WINDOW_DAYS
                && matches!(
                    event.event_type,
                    HappinessEventType::MoveVetoedByClub
                        | HappinessEventType::TransferBidRejected
                        | HappinessEventType::UnsoldWindowClosed
                )
        });
        if denied {
            return true;
        }

        self.happiness.recent_events.iter().any(|event| {
            event.event_type == HappinessEventType::WantsStrongerLeague
                && event.days_ago >= ENDURANCE_DAYS
        })
    }

    /// Emit the `WantsStrongerLeague` narrative mood so the player's page
    /// explains the step-up-a-league desire behind his transfer request.
    /// The request itself is raised structurally in
    /// [`Self::process_transfer_desire`]; this is the visible counterpart,
    /// cooldowned so the weekly pass doesn't spam the events feed. Mirrors
    /// the squad-ambition / European-competition mood emitters.
    fn emit_wants_stronger_league_mood(&mut self, ctx: &TransferDesireContext) {
        let mag = HappinessConfig::default().catalog.wants_stronger_league;
        let mut desire = CareerDesireEventContext::new(CareerDesireKind::StrongerLeagueAmbition)
            .with_player_ability(self.player_attributes.current_ability)
            .with_evidence(CareerDesireEvidence::HighAmbition)
            .with_evidence(CareerDesireEvidence::PlayerAboveClubLevel);
        // A continentally-isolated (UEFA-suspended) league sharpens the
        // "no path up from here" grievance.
        if ctx.country_uefa_suspended {
            desire = desire.with_evidence(CareerDesireEvidence::CurrentClubNotContinental);
        }
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::ReputationAdmiration,
            HappinessEventSeverity::from_magnitude(mag),
            HappinessEventScope::Personal,
        )
        .with_career_desire_context(desire)
        .with_follow_up(HappinessEventFollowUp::ContractRequestRisk);
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::WantsStrongerLeague,
            mag,
            None,
            happiness_ctx,
            45,
        );
    }

    /// Pick at most one career-desire mood per tick. Resolves the
    /// European-vs-Libertadores overlap so a South American star at a
    /// weak SA club doesn't end up with both moods firing on top of each
    /// other; see [`Self::primary_career_desire`] for the priority
    /// rules.
    fn detect_career_desire_priority(&mut self, now: NaiveDate, ctx: &TransferDesireContext) {
        match self.primary_career_desire(now, ctx) {
            Some(CareerDesireKind::CopaLibertadoresAmbition) => {
                self.detect_copa_libertadores_desire(now, ctx);
            }
            Some(CareerDesireKind::EuropeanCompetitionAmbition) => {
                self.detect_continental_competition_desire(now, ctx);
            }
            _ => {}
        }
    }

    /// Resolve which continental ambition fits this player best, given
    /// nationality, age, ability, and current club continent. Returns
    /// `None` when neither flavour applies.
    ///
    /// Priority rules (Item 5):
    ///   - South American outside South America: prefer Libertadores
    ///     unless they're an elite young prospect (CA ≥ 145, age ≤ 26)
    ///     in or near Europe — those still chase the Champions League
    ///     ladder.
    ///   - South American at a weak SA club: prefer Libertadores.
    ///   - South American at a strong SA club: neither (they're already
    ///     in the relevant path).
    ///   - Older South Americans (age ≥ 30) returning to / in South
    ///     America: prefer Libertadores even if Europe was the historic
    ///     fit — late-career sentimental gravity.
    ///   - Everyone else: European-competition ambition is the only
    ///     option that can plausibly fire.
    fn primary_career_desire(
        &self,
        now: NaiveDate,
        ctx: &TransferDesireContext,
    ) -> Option<CareerDesireKind> {
        let age = DateUtils::age(self.birth_date, now);
        let ca = self.player_attributes.current_ability;
        let is_sa_heritage = ctx.player_nationality_continent_id == Some(CONTINENT_SOUTH_AMERICA);
        let at_sa_club = ctx.club_continent_id == CONTINENT_SOUTH_AMERICA;
        let at_eu_club = ctx.club_continent_id == CONTINENT_EUROPE;

        if is_sa_heritage {
            let elite_young_in_europe = at_eu_club && ca >= 145 && age <= 26;
            if elite_young_in_europe {
                return Some(CareerDesireKind::EuropeanCompetitionAmbition);
            }
            if age >= 30 && (at_sa_club || ctx.club_continent_id == 0) {
                return Some(CareerDesireKind::CopaLibertadoresAmbition);
            }
            // Default South American flavour.
            return Some(CareerDesireKind::CopaLibertadoresAmbition);
        }
        Some(CareerDesireKind::EuropeanCompetitionAmbition)
    }

    /// Emit the `WantsEuropeanCompetition` mood when an ambitious
    /// player at a non-continental-path club fits the realistic
    /// criteria. Cooldown 60 days. Returns `true` if the mood landed.
    fn detect_continental_competition_desire(
        &mut self,
        now: NaiveDate,
        ctx: &TransferDesireContext,
    ) -> bool {
        let cfg = EuropeanAmbitionConfig::default();

        // Already on a credible continental path — a current/qualified
        // participant, or an elite European institution (the hint folds
        // in the ban / current-comp / elite-floor rules). Don't fire.
        if ctx.has_continental_path_hint {
            return false;
        }

        // Strengthened suppression: even where the cheap path hint missed
        // it, a club whose own reputation is at/above the elite floor can
        // offer continental football — a top-reputation side wanting
        // Europe is unrealistic. Real Madrid is caught by the hint's
        // super-elite floor; this guards the band sitting just under the
        // league-rep elite floor. The hint already encodes "not a current
        // continental participant", so the two together satisfy the
        // realism bar before any emission.
        //
        // Exception: when there's authoritative no-path evidence (a
        // continental ban, or known non-participation), the false hint is
        // trustworthy and this reputation heuristic must not override it —
        // a banned elite club's star is legitimately frustrated.
        if !ctx.continental_path_known_absent && ctx.club_reputation >= cfg.elite_club_rep_suppress
        {
            return false;
        }

        // Cooldown.
        if self.happiness.has_recent_event(
            &HappinessEventType::WantsEuropeanCompetition,
            cfg.cooldown_days,
        ) {
            return false;
        }

        // Universal logic: score the gap. The same arithmetic covers
        // a Premier League fringe player at a relegation side and a
        // Champions League regular at a club mid-table — the higher
        // the realistic European ceiling, the more the gap matters.
        let ambition = self.attributes.ambition;
        if ambition < cfg.min_ambition {
            return false;
        }
        let age = DateUtils::age(self.birth_date, now);
        if !(cfg.min_age..=cfg.max_age).contains(&age) {
            return false;
        }
        let ca = self.player_attributes.current_ability as f32;
        // Realistic European market: only players who could plausibly
        // play at that level. Ability leads; standing is the blended
        // figure (home + current carry a domestic star), never raw world
        // fame — a player in a sub-elite league has none precisely
        // because he has never had the stage this desire is about.
        let standing = self.player_attributes.effective_reputation(true) as f32;
        if ca < cfg.min_ca || standing < cfg.min_effective_rep {
            return false;
        }
        // Player is at a credible top-tier league but the club isn't
        // in the path. Top-tier leagues weight more — a player in a
        // tier-3 league wanting Europe is unrealistic, so we gate
        // by main_league_tier.
        if ctx.main_league_tier > 2 {
            return false;
        }

        // Player must already feel the gap — either currently in
        // Europe or hungry for it. A loyal settled player in a club
        // outside Europe should not generate this mood unless the
        // numerical fit (ambition + CA) is overwhelming.
        let loyalty = self.attributes.loyalty.clamp(0.0, 20.0);
        if loyalty >= 16.0 && ambition < 17.0 {
            return false;
        }

        let cfg = HappinessConfig::default();
        let mag = cfg.catalog.wants_european_competition;

        let mut desire_ctx =
            CareerDesireEventContext::new(CareerDesireKind::EuropeanCompetitionAmbition);
        desire_ctx = desire_ctx.with_evidence(CareerDesireEvidence::HighAmbition);
        desire_ctx = desire_ctx.with_evidence(CareerDesireEvidence::CurrentClubNotContinental);

        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::ReputationAdmiration,
            HappinessEventSeverity::from_magnitude(mag),
            HappinessEventScope::Personal,
        )
        .with_career_desire_context(desire_ctx)
        .with_follow_up(HappinessEventFollowUp::ContractRequestRisk);

        self.happiness.add_event_with_context(
            HappinessEventType::WantsEuropeanCompetition,
            mag,
            None,
            happiness_ctx,
        );
        true
    }

    /// Emit the `WantsCopaLibertadores` mood for a South-American
    /// heritage player whose current club is outside South America or
    /// at a clearly sub-Libertadores level. Cooldown 60 days.
    fn detect_copa_libertadores_desire(
        &mut self,
        now: NaiveDate,
        ctx: &TransferDesireContext,
    ) -> bool {
        // Cooldown.
        if self
            .happiness
            .has_recent_event(&HappinessEventType::WantsCopaLibertadores, 60)
        {
            return false;
        }

        // Heritage gate: nationality continent must be South America.
        if ctx.player_nationality_continent_id != Some(CONTINENT_SOUTH_AMERICA) {
            return false;
        }

        let ambition = self.attributes.ambition;
        if ambition < 13.0 {
            return false;
        }
        let age = DateUtils::age(self.birth_date, now);
        if !(20..=32).contains(&age) {
            return false;
        }

        // If currently outside South America: always plausible. If at a
        // South American club, only fires for clearly sub-Libertadores
        // sides (low league reputation).
        let outside_south_america =
            ctx.club_continent_id != 0 && ctx.club_continent_id != CONTINENT_SOUTH_AMERICA;
        let weak_sa_club =
            ctx.club_continent_id == CONTINENT_SOUTH_AMERICA && ctx.league_reputation < 6500;
        if !outside_south_america && !weak_sa_club {
            return false;
        }

        // Realistic-market gate: low-ability players don't generate
        // this mood — they wouldn't be on a Libertadores side anyway.
        if self.player_attributes.current_ability < 110 {
            return false;
        }

        let cfg = HappinessConfig::default();
        let mag = cfg.catalog.wants_copa_libertadores;
        let mut desire_ctx =
            CareerDesireEventContext::new(CareerDesireKind::CopaLibertadoresAmbition);
        if outside_south_america {
            desire_ctx = desire_ctx.with_evidence(CareerDesireEvidence::DifferentContinent);
        }
        desire_ctx = desire_ctx.with_evidence(CareerDesireEvidence::HighAmbition);
        desire_ctx = desire_ctx.with_evidence(CareerDesireEvidence::CurrentClubNotContinental);
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::ReputationAdmiration,
            HappinessEventSeverity::from_magnitude(mag),
            HappinessEventScope::Personal,
        )
        .with_career_desire_context(desire_ctx)
        .with_follow_up(HappinessEventFollowUp::ContractRequestRisk);

        self.happiness.add_event_with_context(
            HappinessEventType::WantsCopaLibertadores,
            mag,
            None,
            happiness_ctx,
        );
        true
    }

    /// True when persistent return-home pressure justifies escalating
    /// to a transfer request. Reads recent `WantsReturnHome` events
    /// plus the player's adaptation signals.
    /// Emit the `WantsToLeaveAfterRelegation` mood — the post-relegation
    /// exodus. Fires for a recognised first-teamer good enough for the
    /// division the club just lost, in the months right after the drop.
    /// Keyed off the `Relegated` team-season event already sitting on
    /// the player, so the desire pass needs no league plumbing. The
    /// request-pressure twin escalates once the mood has lingered.
    fn detect_relegation_escape_desire(
        &mut self,
        now: NaiveDate,
        _ctx: &TransferDesireContext,
    ) -> bool {
        // The relegation must be fresh — the exodus happens in the
        // window(s) right after the drop, not a year later.
        if self
            .mind
            .career
            .objective
            .is_some_and(|aim| aim.action == Action::LeadRecovery && now < aim.review)
        {
            return false;
        }
        if !self
            .happiness
            .has_recent_event(&HappinessEventType::Relegated, 150)
        {
            return false;
        }
        // Cooldown.
        if self
            .happiness
            .has_recent_event(&HappinessEventType::WantsToLeaveAfterRelegation, 60)
        {
            return false;
        }
        // Joined at (or after) the drop → he signed up for this level
        // knowingly; no exodus story.
        if self
            .days_since_transfer(now)
            .map(|d| d < 120)
            .unwrap_or(false)
        {
            return false;
        }
        // Only recognised first-teamers lead the exodus — squad players
        // are at their level either way, and the fringe is the listing
        // machinery's business.
        let is_first_teamer = self
            .contract
            .as_ref()
            .map(|c| {
                matches!(
                    c.squad_status,
                    PlayerSquadStatus::KeyPlayer | PlayerSquadStatus::FirstTeamRegular
                )
            })
            .unwrap_or(false);
        if !is_first_teamer {
            return false;
        }
        let age = DateUtils::age(self.birth_date, now);
        if !(21..=31).contains(&age) {
            return false;
        }
        let ambition = self.attributes.ambition;
        if ambition < 11.0 {
            return false;
        }
        // Good enough that clubs at the old level would actually want him.
        let ca = self.player_attributes.current_ability;
        let world_rep = self.player_attributes.world_reputation;
        if ca < 105 && world_rep < 3000 {
            return false;
        }
        // A loyal servant stays and fights for promotion.
        let loyalty = self.attributes.loyalty.clamp(0.0, 20.0);
        if loyalty >= 16.0 && ambition < 16.0 {
            return false;
        }

        let cfg = HappinessConfig::default();
        let mag = cfg.catalog.wants_to_leave_after_relegation;

        let mut desire_ctx =
            CareerDesireEventContext::new(CareerDesireKind::PostRelegationAmbition)
                .with_player_ability(ca)
                .with_evidence(CareerDesireEvidence::RelegatedWithClub);
        if ambition >= 14.0 {
            desire_ctx = desire_ctx.with_evidence(CareerDesireEvidence::HighAmbition);
        }
        if (24..=31).contains(&age) {
            desire_ctx = desire_ctx.with_evidence(CareerDesireEvidence::PrimeCareerWindow);
        }
        if world_rep >= 4500 {
            desire_ctx = desire_ctx.with_evidence(CareerDesireEvidence::PlayerAboveClubLevel);
        }

        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::ReputationAdmiration,
            HappinessEventSeverity::from_magnitude(mag),
            HappinessEventScope::Personal,
        )
        .with_career_desire_context(desire_ctx)
        .with_follow_up(HappinessEventFollowUp::ContractRequestRisk);

        self.happiness.add_event_with_context(
            HappinessEventType::WantsToLeaveAfterRelegation,
            mag,
            None,
            happiness_ctx,
        );
        true
    }

    /// True when the post-relegation exodus mood has lingered long
    /// enough to escalate to a formal transfer request. No `Unh`
    /// requirement — a perfectly settled professional still leaves to
    /// stay at the level (mirrors `OutgrownClub`, not the continental
    /// pressures, which gate on unhappiness).
    fn relegation_escape_pressure(&self, _now: NaiveDate) -> bool {
        let mood_count = self
            .happiness
            .recent_events
            .iter()
            .filter(|e| {
                e.event_type == HappinessEventType::WantsToLeaveAfterRelegation && e.days_ago <= 120
            })
            .count();
        mood_count >= 2
    }

    /// What years without a first-team shirt have hardened into, if
    /// anything: a wish to be lent somewhere he plays while he is young
    /// enough for that to be a career step, or a standing request to
    /// leave for a club that will pick him.
    ///
    /// One signal, and it is his own: the arc he is living out and how
    /// far along it he is. The plan holds the stuck story rather than
    /// each caller re-deriving it from the ledger, and it climbs its own
    /// ladder — so the ask happens when he has said it out loud, not
    /// when a number crosses a line somebody chose.
    ///
    /// The club's marketing decision does not answer his request.
    fn first_team_football_ask(&self, now: NaiveDate) -> Option<FirstTeamFootballAsk> {
        if !self.can_seek_football_move(now) {
            return None;
        }
        let contract = self.contract.as_ref()?;
        if self.mind.career.history.unresolved.is_some()
            && let Some(aim) = self.mind.career.objective
            && aim.club == self.mind.career.history.owner
            && aim.chosen <= now
            && !self.move_is_agreed()
            && self.pending_pre_contract().is_none()
        {
            match aim.action {
                Action::Move if aim.reason == GoalKind::PlayFirstTeamFootball => {
                    return Some(if aim.accepts_placement() {
                        FirstTeamFootballAsk::TransferOrLoan
                    } else {
                        FirstTeamFootballAsk::Transfer
                    });
                }
                Action::SeekPlacement => return Some(FirstTeamFootballAsk::Loan(aim.strength)),
                Action::Settle | Action::Compete | Action::TryRole(_) => return None,
                _ => {}
            }
        }
        if contract.is_transfer_listed {
            return None;
        }

        let plan = self.mind.career.plan_view(MindClock::day(now));
        let stage = plan.stage?;
        let arc = plan.arc?;
        if arc != CareerArc::StepUp && self.willing_to_wait(now) {
            return None;
        }
        match arc {
            // He wants a season somewhere he plays, and has asked.
            CareerArc::ProveOnLoan if stage.is_asking() => {
                Some(FirstTeamFootballAsk::Loan(plan.strength))
            }
            // He has accepted that the football is somewhere smaller.
            CareerArc::StepDownToPlay if stage.is_asking() => Some(FirstTeamFootballAsk::Transfer),
            // Home from a loan, his claim on the shirt failed, and he has
            // outgrown the place: while he is still out of the side, what he
            // lacks is football. Any other man who means to step up asks for
            // a bigger club, not for this.
            CareerArc::StepUp
                if stage.is_asking()
                    && plan.follows == Some(CareerArc::ClaimMyPlace)
                    && !self.is_picked(now) =>
            {
                Some(FirstTeamFootballAsk::Transfer)
            }
            _ => None,
        }
    }

    fn return_home_request_pressure(&self, now: NaiveDate, _ctx: &TransferDesireContext) -> bool {
        // Need a fair window: two months as this club's player.
        //
        // TENURE, not `days_since_transfer` — the loan machinery re-stamps
        // that on every return, so a serial loanee read as a brand-new
        // arrival twice a year and the window never closed on him (memory
        // `loan_pipeline`).
        let days = match StuckCareerScan::club_tenure_days(self, now) {
            Some(d) if d >= 60 => d,
            _ => return false,
        };

        // Must have at least two return-home moods in the last 90 days
        // (i.e. the chronic detector has fired at least twice across
        // its 60-day cooldown window) OR one mood combined with low
        // morale + poor club fit.
        let return_home_count = self
            .happiness
            .recent_events
            .iter()
            .filter(|e| e.event_type == HappinessEventType::WantsReturnHome && e.days_ago <= 120)
            .count();
        if return_home_count == 0 {
            return false;
        }

        let weak_morale = self.happiness.morale < 35.0;
        let low_club_fit = self.happiness.factors.club_fit <= -3.0;
        if !(weak_morale || low_club_fit) {
            return false;
        }

        // High loyalty / professionalism delays — but doesn't fully
        // suppress — the request once the mood persists past 120 days.
        let loyalty = self.attributes.loyalty.clamp(0.0, 20.0);
        let prof = self.attributes.professionalism.clamp(0.0, 20.0);
        !((loyalty >= 16.0 || prof >= 16.0) && days < 150 && return_home_count < 2)
    }

    /// True when the European-competition mood has lingered long
    /// enough to escalate to a transfer request. Distinct from the
    /// Libertadores variant so `transfer_request_reasons` can record
    /// the right reason and the renderer can surface it.
    fn european_request_pressure(&self, now: NaiveDate) -> bool {
        // The mood has to have flared repeatedly — but NOT on top of a
        // spell of unhappiness. Requiring `Unh` meant only a miserable
        // player could ever ask for European football, when the player who
        // wants it most is usually the one carrying a good side that keeps
        // falling short. The escalation rule is the same one the
        // big-stage pull uses: a refusal, or an ambition that has simply
        // outlasted the club's patience for it.
        let mood_count = self
            .happiness
            .recent_events
            .iter()
            .filter(|e| {
                e.event_type == HappinessEventType::WantsEuropeanCompetition && e.days_ago <= 120
            })
            .count();
        mood_count >= 2 && self.stage_ambition_has_been_denied_or_endured(now)
    }

    /// Run the broader life-simulation desire detectors. Each fires
    /// at most once per cooldown window and emits a
    /// `LifeSimulationDesire` event tagged with the matching kind.
    /// Caller has already enforced honeymoon and loan guards.
    fn detect_life_simulation_desires(
        &mut self,
        now: NaiveDate,
        ctx: &TransferDesireContext,
        adaptation_score: f32,
    ) {
        let detector = LifeSimulationDesireDetector;
        detector.detect_language_tutor(self, now, ctx);
        detector.detect_mentor_support(self, now, ctx, adaptation_score);
        detector.detect_lower_pressure_club(self, now);
        detector.detect_tactical_role_request(self, now);
        detector.detect_cultural_familiarity(self, now, ctx);
        detector.detect_veteran_homecoming(self, now, ctx);
    }

    /// True when the Libertadores ambition mood has lingered long
    /// enough to escalate to a transfer request.
    fn libertadores_request_pressure(&self, now: NaiveDate) -> bool {
        // Same escalation contract as the European twin — persistence or
        // denial, never a prerequisite of unhappiness.
        let mood_count = self
            .happiness
            .recent_events
            .iter()
            .filter(|e| {
                e.event_type == HappinessEventType::WantsCopaLibertadores && e.days_ago <= 120
            })
            .count();
        mood_count >= 2 && self.stage_ambition_has_been_denied_or_endured(now)
    }

    /// Career-desire moods: emit (or refresh) the WantsReturnHome /
    /// WantsEuropeanCompetition / WantsCopaLibertadores ambient mood events
    /// before anything decides whether to escalate to `Req`. The helpers
    /// themselves are cooldowned so they do not spam.
    fn tick_career_desire_moods(
        &mut self,
        now: NaiveDate,
        ctx: &TransferDesireContext,
        recently_transferred: bool,
    ) {
        // Career-desire moods: emit (or refresh) the WantsReturnHome /
        // WantsEuropeanCompetition / WantsCopaLibertadores ambient mood
        // events before deciding whether to escalate to Req. The
        // helpers themselves are cooldowned so they don't spam.
        if !recently_transferred {
            // Adaptation score uses the squad social view from the
            // weekly pre-tick — same source the desire context already
            // reads. No formation here (we don't carry it through the
            // weekly tick); the formation arm of `adaptation_score`
            // contributes ±10 at most so the missing input only damps
            // the signal. Zero stands for "not computed".
            let adaptation_score = if self.adaptation_score_is_read(now) {
                let squad_ctx = AdaptationSquadContext {
                    same_language_teammates: self
                        .squad_social_view
                        .as_ref()
                        .map(|v| v.same_language_teammates)
                        .unwrap_or(0),
                    same_nationality_teammates: self
                        .squad_social_view
                        .as_ref()
                        .map(|v| v.same_nationality_teammates)
                        .unwrap_or(0),
                    mentor_quality: None,
                    squad_chemistry: 50.0,
                    manager_relation_level: 0.0,
                    is_loan: self.is_on_loan(),
                    is_favorite_club: ctx.destination_is_favourite,
                };
                self.adaptation_score(now, ctx.country_code, ctx.club_reputation, None, &squad_ctx)
            } else {
                0.0
            };
            let signals = AdaptationFailureSignals {
                player_nationality_continent_id: ctx.player_nationality_continent_id,
                club_continent_id: ctx.club_continent_id,
                club_in_home_country: ctx.club_in_home_country,
                destination_is_favourite: ctx.destination_is_favourite,
                same_language_or_nationality_teammates: ctx.same_language_or_nationality_teammates,
                adaptation_score,
                club_fit: self.happiness.factors.club_fit,
            };
            self.process_chronic_adaptation_failure(now, ctx.country_code, &signals);
            self.detect_career_desire_priority(now, ctx);
            // Post-relegation exodus — independent of the continental
            // priority resolution; keyed off the `Relegated` team event
            // already sitting on the player, so no league plumbing.
            self.detect_relegation_escape_desire(now, ctx);
            // Item 8: broader life-simulation moods. Each detector is
            // cooldowned and gated — they fire ambient mood events
            // separately from the transfer-request escalation path.
            self.detect_life_simulation_desires(now, ctx, adaptation_score);
        }
    }

    /// Re-evaluate every reason every tick. A reason in the set *now* is
    /// unresolved; a reason that has gone silent has gone away — which is
    /// what lets `Req` clear only when nothing is left.
    fn active_transfer_reasons(
        &mut self,
        now: NaiveDate,
        ctx: &TransferDesireContext,
        age: u8,
        recently_transferred: bool,
        football_ask: Option<FirstTeamFootballAsk>,
    ) -> Vec<TransferRequestReason> {
        let arrived = self.mind.career.has_arrived();
        let mut active_reasons = self.status_transfer_reasons(now, age, recently_transferred);
        active_reasons.extend(self.ambition_transfer_reasons(
            now,
            ctx,
            age,
            recently_transferred,
            arrived,
        ));
        active_reasons.extend(self.life_transfer_reasons(
            now,
            ctx,
            recently_transferred,
            football_ask,
        ));

        // Honeymoon overrides everything except poor behaviour. A
        // newly-signed player won't formally request a transfer in the first
        // 21 days unless their character has actually broken.
        if recently_transferred {
            active_reasons.retain(|r| matches!(r, TransferRequestReason::PoorBehaviour));
        }

        // A man living what he dreamed of has no bigger stage to want.
        if arrived {
            active_reasons.retain(|r| !r.asks_for_a_bigger_stage());
        }

        active_reasons
    }

    fn status_transfer_reasons(
        &self,
        now: NaiveDate,
        age: u8,
        recently_transferred: bool,
    ) -> Vec<TransferRequestReason> {
        let mut reasons = Vec::new();

        if self.behaviour.is_poor() {
            reasons.push(TransferRequestReason::PoorBehaviour);
        }

        // Generic unhappiness only escalates to a formal request once the
        // mood has held for ~6 months — long enough for the manager-talk /
        // loan paths to have tried and failed to resolve it. A fresher
        // grievance keeps the player unsettled but not yet asking out.
        let has_unh_long = self
            .statuses
            .held_for_days(PlayerStatusType::Unh, now)
            .is_some_and(|d| d >= UNHAPPY_LISTING_MIN_DAYS);
        if has_unh_long {
            reasons.push(TransferRequestReason::LongUnhappiness);
        }

        // A genuine ambition mismatch (wrong-size club / relegation slide) is
        // a distinct, faster grievance — a fortnight of unhappiness on top of
        // a clearly-too-small club is enough to want a move.
        if !recently_transferred && self.happiness.factors.ambition_fit <= -7.0 {
            let has_unh_short = self
                .statuses
                .held_for_days(PlayerStatusType::Unh, now)
                .is_some_and(|d| d > 14);
            if has_unh_short {
                reasons.push(TransferRequestReason::AmbitionMismatch);
            }
        }

        // Outgrown club: an ambitious player at a club well beneath his
        // stature wants to step UP even while otherwise settled — healthy
        // career ambition, not a grievance. Unlike `AmbitionMismatch` it
        // needs no spell of `Unh`; the structural prestige deficit alone
        // drives it. Gated hard so only players who have genuinely outgrown
        // their club agitate — a deep ambition-fit deficit, real personal
        // ambition, still young enough to climb, and settled at the club for
        // a full year (a recent signing gets his look first). This is the
        // missing "good player at a small club finally moves up" signal;
        // without it the market only ever recirculated unhappy or surplus
        // players, so established players never moved.
        //
        // A plan to step up reaches the same reason, but only once the want
        // behind it has become a demand. Plans last for years and are said
        // out loud early, and a man who has only said so is open to offers
        // without having asked anybody for anything.
        let demands_a_step_up = self
            .mind
            .career
            .plan
            .is_some_and(|plan| plan.arc == CareerArc::StepUp)
            && self.mind.goals().status_of(GoalKind::StepUpToABiggerClub) == GoalStatus::Pressing;
        if !recently_transferred
            && (demands_a_step_up
                || (self.happiness.factors.ambition_fit <= -10.0
                    && self.attributes.ambition >= 15.0
                    && age <= 28
                    && self
                        .days_since_transfer(now)
                        .map(|d| d >= 365)
                        .unwrap_or(true)))
        {
            reasons.push(TransferRequestReason::OutgrownClub);
        }

        reasons
    }

    fn ambition_transfer_reasons(
        &mut self,
        now: NaiveDate,
        ctx: &TransferDesireContext,
        age: u8,
        recently_transferred: bool,
        arrived: bool,
    ) -> Vec<TransferRequestReason> {
        let mut reasons = Vec::new();

        // Wants a bigger stage. One score — see [`BigStagePull`] — drives
        // three tiers of consequence: a silent inclination the market reads
        // when a bid arrives, a visible mood, and finally a formal request.
        //
        // Escalation to a request deliberately does NOT require a spell of
        // `Unh`. It requires that the itch has PERSISTED across a season, or
        // that a concrete move was DENIED (a bid the club turned down, a
        // window that came and went). Requiring unhappiness inverted the
        // truth: the players who most want a bigger league are usually the
        // ones doing best where they are, and a star at a locally-big club
        // reads as perfectly content to the ambition-fit model.
        let stage_pull = if recently_transferred || arrived {
            None
        } else {
            let pull = BigStagePull::assess(
                self,
                now,
                &BigStagePullContext {
                    league_reputation: ctx.league_reputation,
                    continentally_isolated: ctx.country_uefa_suspended,
                    squad_tier: ctx.squad_team_type.unwrap_or(TeamType::Main),
                    at_favourite_club: ctx.destination_is_favourite,
                },
            );
            if pull.shows_mood() {
                self.emit_wants_stronger_league_mood(ctx);
            }
            Some(pull)
        };
        if let Some(pull) = stage_pull
            && pull.would_request()
            && self.stage_ambition_has_been_denied_or_endured(now)
        {
            reasons.push(TransferRequestReason::WantsStrongerLeague);
        }
        self.big_stage_inclination = stage_pull.map(|p| p.score).unwrap_or(0.0);

        // New challenge: long service at ONE club breeds a desire for a fresh
        // test, independent of whether he has outgrown it. This is the "many
        // years at one club" case — a settled star at a big club who has won
        // it all and wants a new league — which the prestige-based
        // OutgrownClub signal (a too-small club + youth) misses. The tenure
        // restlessness has already dented his morale via `ambition_fit`; this
        // turns a long-festering itch into an actual request. Gated tightly —
        // genuine ambition, below-average loyalty, a prime mobile age and a
        // long stay — so a true one-club legend or a content servant stays
        // put rather than every veteran walking out.
        if !recently_transferred {
            let years_at_club = self.years_at_club(now);
            let restless_for_a_new_challenge = years_at_club >= 8.0
                && self.attributes.ambition >= 16.0
                && self.attributes.loyalty < 12.0
                && (25..=30).contains(&age);
            if restless_for_a_new_challenge {
                reasons.push(TransferRequestReason::NewChallenge);
            }
        }

        reasons
    }

    fn life_transfer_reasons(
        &mut self,
        now: NaiveDate,
        ctx: &TransferDesireContext,
        recently_transferred: bool,
        football_ask: Option<FirstTeamFootballAsk>,
    ) -> Vec<TransferRequestReason> {
        let mut reasons = Vec::new();

        if let Some(first_request) = self.happiness.last_salary_negotiation {
            let days = (now - first_request).num_days();
            if days > 540 && days <= 730 && self.happiness.factors.salary_satisfaction <= -5.0 {
                reasons.push(TransferRequestReason::SalaryUnresolved);
            }
        }

        if !recently_transferred && self.return_home_request_pressure(now, ctx) {
            // The 21-year-old asks to go home FOR A SEASON; the 29-year-old
            // asks to leave. Same homesickness, two different asks, and the
            // simulator only ever knew how to make the second — which is why
            // a stuck foreign prospect's route out was a transfer request
            // that then *suppressed* his loan request
            // (`process_playing_time_complaints` skips a `Req` holder), and
            // the most common loan in world football could not happen.
            //
            // Continuous in runway, so there is no birthday at which the ask
            // changes shape.
            if self.career_runway(now) > Self::HOME_LOAN_RUNWAY_BAR {
                self.pursue_loan_home(now);
            } else {
                reasons.push(TransferRequestReason::ReturnHome);
            }
        }

        if !recently_transferred && self.european_request_pressure(now) {
            reasons.push(TransferRequestReason::EuropeanAmbition);
        }
        if !recently_transferred && self.libertadores_request_pressure(now) {
            reasons.push(TransferRequestReason::CopaLibertadoresAmbition);
        }
        if !recently_transferred && self.relegation_escape_pressure(now) {
            reasons.push(TransferRequestReason::RelegationEscape);
        }

        // Wants first-team football: seasons have gone by without a shirt and
        // the player would now rather drop a level than keep watching. Every
        // other reason above points him upward — this is the only one that
        // points down, and it is the only route by which a perennial backup
        // at a giant can ever become available.
        if matches!(
            football_ask,
            Some(FirstTeamFootballAsk::Transfer | FirstTeamFootballAsk::TransferOrLoan)
        ) {
            reasons.push(TransferRequestReason::WantsFirstTeamFootball);
        }

        reasons
    }
}

/// Detector cluster for the broader life-simulation moods. Each
/// detector emits a single `LifeSimulationDesire` event with a closed
/// kind / severity / trigger context so the renderer can pick copy
/// without parsing free-text. Detectors are intentionally conservative:
/// the ambient mood layer is meant to colour the player's narrative,
/// not to spam the event log.
pub struct LifeSimulationDesireDetector;

impl LifeSimulationDesireDetector {
    fn emit(
        &self,
        player: &mut Player,
        kind: LifeSimulationDesireKind,
        severity: LifeSimulationSeverity,
        trigger: Option<LifeSimulationTrigger>,
        evidence: &[CareerDesireEvidence],
        cooldown_days: u16,
        cause: HappinessEventCause,
        scope: HappinessEventScope,
    ) -> bool {
        let cfg = HappinessConfig::default();
        let base = cfg.catalog.life_simulation_desire;
        let severity_multiplier = match severity {
            LifeSimulationSeverity::Mild => 0.5,
            LifeSimulationSeverity::Moderate => 1.0,
            LifeSimulationSeverity::Strong => 1.5,
            LifeSimulationSeverity::Acute => 2.0,
        };
        let mag = base * severity_multiplier;
        let mut life_ctx = LifeSimulationDesireContext::new(kind, severity);
        if let Some(t) = trigger {
            life_ctx = life_ctx.with_trigger(t);
        }
        for ev in evidence {
            life_ctx = life_ctx.with_evidence(*ev);
        }
        let happiness_ctx =
            HappinessEventContext::new(cause, HappinessEventSeverity::from_magnitude(mag), scope)
                .with_life_simulation_desire_context(life_ctx);
        player.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::LifeSimulationDesire,
            mag,
            None,
            happiness_ctx,
            cooldown_days,
        )
    }

    /// Foreign player who's been at the club long enough to feel the
    /// language barrier but doesn't speak the local tongue. Asks for
    /// a tutor / cultural integration support before homesickness
    /// escalates.
    fn detect_language_tutor(
        &self,
        player: &mut Player,
        now: NaiveDate,
        ctx: &TransferDesireContext,
    ) {
        let days = match player.days_since_transfer(now) {
            Some(d) if (45..=300).contains(&d) => d,
            _ => return,
        };
        if player.speaks_local_language(ctx.country_code) {
            return;
        }
        let adapt = player.attributes.adaptability.clamp(0.0, 20.0);
        let prof = player.attributes.professionalism.clamp(0.0, 20.0);
        // Mid-band adaptability + professionalism: actively wants help,
        // not so checked out they're already pushing for return-home.
        if adapt >= 14.0 || (adapt + prof) / 2.0 < 8.0 {
            return;
        }
        let severity = if days > 150 {
            LifeSimulationSeverity::Strong
        } else {
            LifeSimulationSeverity::Moderate
        };
        self.emit(
            player,
            LifeSimulationDesireKind::WantsLanguageTutor,
            severity,
            Some(LifeSimulationTrigger::LanguageBarrier),
            &[CareerDesireEvidence::NoLocalLanguage],
            120,
            HappinessEventCause::AdaptationIsolation,
            HappinessEventScope::Personal,
        );
    }

    /// Player asks for mentor / compatriot support — adaptation is
    /// shaky, no senior peer has stepped up. Falls between healthy
    /// settling and homesickness.
    fn detect_mentor_support(
        &self,
        player: &mut Player,
        now: NaiveDate,
        ctx: &TransferDesireContext,
        adaptation_score: f32,
    ) {
        let days = match player.days_since_transfer(now) {
            Some(d) if (60..=240).contains(&d) => d,
            _ => return,
        };
        let _ = days;
        // Already asking for return-home — no need to layer on a
        // mentor request.
        if player
            .happiness
            .has_recent_event(&HappinessEventType::WantsReturnHome, 60)
        {
            return;
        }
        if adaptation_score == 0.0 || adaptation_score >= 55.0 {
            return;
        }
        if ctx.same_language_or_nationality_teammates >= 2 {
            return;
        }
        self.emit(
            player,
            LifeSimulationDesireKind::WantsMentorSupport,
            LifeSimulationSeverity::Moderate,
            Some(LifeSimulationTrigger::LackOfMentor),
            &[
                CareerDesireEvidence::NoCompatriotSupport,
                CareerDesireEvidence::PoorAdaptationScore,
            ],
            150,
            HappinessEventCause::AdaptationIsolation,
            HappinessEventScope::DressingRoom,
        );
    }

    /// High-CA player at a top-rep club under a media / fan-criticism
    /// cycle would prefer a lower-pressure environment.
    fn detect_lower_pressure_club(&self, player: &mut Player, _now: NaiveDate) {
        let ca = player.player_attributes.current_ability;
        if ca < 130 {
            return;
        }
        let recent_media_pressure = player.happiness.recent_events.iter().any(|e| {
            matches!(
                e.event_type,
                HappinessEventType::MediaCriticism | HappinessEventType::FanCriticism
            ) && e.days_ago <= 60
        });
        if !recent_media_pressure {
            return;
        }
        let pressure_attr = player.attributes.pressure.clamp(0.0, 20.0);
        if pressure_attr >= 14.0 {
            return;
        }
        self.emit(
            player,
            LifeSimulationDesireKind::WantsLowerPressureClub,
            LifeSimulationSeverity::Moderate,
            Some(LifeSimulationTrigger::MediaAbuseOrFanCriticism),
            &[],
            180,
            HappinessEventCause::MediaPressure,
            HappinessEventScope::Media,
        );
    }

    /// Player asks for a tactical role / position change after repeated
    /// role-mismatch events.
    fn detect_tactical_role_request(&self, player: &mut Player, _now: NaiveDate) {
        let mismatch_count = player
            .happiness
            .recent_events
            .iter()
            .filter(|e| {
                matches!(e.event_type, HappinessEventType::RoleMismatch) && e.days_ago <= 90
            })
            .count();
        if mismatch_count < 2 {
            return;
        }
        self.emit(
            player,
            LifeSimulationDesireKind::WantsPreferredTacticalRole,
            LifeSimulationSeverity::Moderate,
            Some(LifeSimulationTrigger::TacticalMisuse),
            &[],
            120,
            HappinessEventCause::TacticalDisagreement,
            HappinessEventScope::MatchDay,
        );
    }

    /// Foreign player whose nationality continent matches a
    /// linguistically/culturally close cluster (e.g. Argentinian in
    /// Spain) gets a positive cultural-fit recognition. Lower
    /// magnitude than the home-return path because they're not
    /// actually home — just close enough that the transfer feels
    /// natural.
    fn detect_cultural_familiarity(
        &self,
        player: &mut Player,
        now: NaiveDate,
        ctx: &TransferDesireContext,
    ) {
        let days = match player.days_since_transfer(now) {
            Some(d) if (30..=180).contains(&d) => d,
            _ => return,
        };
        let _ = days;
        if ctx.club_in_home_country {
            return;
        }
        if !player.speaks_local_language(ctx.country_code) {
            return;
        }
        // Limit to South-American → Spain / Portugal-style affinity:
        // same continent (Europe→Europe, SA→SA), or shared language at
        // native level. Use language presence as the proxy here.
        let has_native_language_match = player.languages.iter().any(|l| l.is_native);
        if !has_native_language_match {
            return;
        }
        self.emit(
            player,
            LifeSimulationDesireKind::PrefersCulturalFamiliarity,
            LifeSimulationSeverity::Mild,
            Some(LifeSimulationTrigger::CulturalFitRecognition),
            &[CareerDesireEvidence::HomeOrFavouriteLink],
            240,
            HappinessEventCause::NationalityIntegration,
            HappinessEventScope::Personal,
        );
    }

    /// Veteran (32+) at a foreign club with a recent return-home mood
    /// and approaching contract end signals an explicit desire for a
    /// final homecoming season.
    fn detect_veteran_homecoming(
        &self,
        player: &mut Player,
        now: NaiveDate,
        ctx: &TransferDesireContext,
    ) {
        let age = DateUtils::age(player.birth_date, now);
        if age < 32 {
            return;
        }
        if ctx.club_in_home_country {
            return;
        }
        let return_home_mood = player
            .happiness
            .has_recent_event(&HappinessEventType::WantsReturnHome, 180);
        if !return_home_mood {
            return;
        }
        let contract_close = player
            .contract
            .as_ref()
            .map(|c| {
                let now_dt = NaiveDateTime::new(now, NaiveTime::from_hms_opt(0, 0, 0).unwrap());
                c.days_to_expiration(now_dt) < 540
            })
            .unwrap_or(true);
        if !contract_close {
            return;
        }
        self.emit(
            player,
            LifeSimulationDesireKind::VeteranHomecomingSeason,
            LifeSimulationSeverity::Strong,
            Some(LifeSimulationTrigger::LateCareerWindow),
            &[CareerDesireEvidence::HomeOrFavouriteLink],
            240,
            HappinessEventCause::AdaptationIsolation,
            HappinessEventScope::Personal,
        );
    }
}

#[cfg(test)]
mod career_desire_tests {
    use super::*;
    use crate::club::player::adaptation::AdaptationFailureSignals;
    use crate::club::player::builder::PlayerBuilder;
    use crate::club::player::language::{Language, PlayerLanguage};
    use crate::club::player::mind::{CareerDreamReview, CareerPlan, MindSituation, PlanStage};
    use crate::club::player::model::player::SquadStandingView;
    use crate::club::player::transfer::request::TransferRequestStanding;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerClubContract, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills,
    };
    use crate::{
        PlayerStatCompetitionKind, TransferInterestEvidence, TransferInterestSource,
        TransferInterestStage,
    };
    use chrono::{Months, NaiveDate};

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn person(
        ambition: f32,
        adaptability: f32,
        loyalty: f32,
        professionalism: f32,
    ) -> PersonAttributes {
        PersonAttributes {
            adaptability,
            ambition,
            controversy: 10.0,
            loyalty,
            pressure: 10.0,
            professionalism,
            sportsmanship: 10.0,
            temperament: 10.0,
            consistency: 10.0,
            important_matches: 10.0,
            dirtiness: 10.0,
        }
    }

    fn build(
        age: u8,
        ambition: f32,
        adaptability: f32,
        loyalty: f32,
        professionalism: f32,
        country_id: u32,
        ca: u8,
        world_rep: i16,
        days_at_club: i64,
        today: NaiveDate,
    ) -> Player {
        // All three axes together, so the `world_rep` parameter reads as
        // "this player's standing" whichever axis a gate happens to
        // consult. Leaving `home` at zero would have made the blended
        // `effective_reputation` a third lower than the number the fixture
        // is nominally setting.
        let attrs = PlayerAttributes {
            world_reputation: world_rep,
            current_reputation: world_rep,
            home_reputation: world_rep,
            current_ability: ca,
            potential_ability: ca,
            ..Default::default()
        };
        let birth = today
            .checked_sub_months(Months::new(u32::from(age) * 12))
            .unwrap();
        let mut p = PlayerBuilder::new()
            .id(1)
            .full_name(FullName::new("Test".into(), "Player".into()))
            .birth_date(birth)
            .country_id(country_id)
            .attributes(person(ambition, adaptability, loyalty, professionalism))
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::Striker,
                    level: 20,
                }],
            })
            .player_attributes(attrs)
            .build()
            .unwrap();
        // Set the transfer date so adaptation timing can be measured.
        if days_at_club > 0 {
            p.last_transfer_date = today.checked_sub_signed(chrono::Duration::days(days_at_club));
        }
        p
    }

    fn count_event(p: &Player, kind: HappinessEventType) -> usize {
        p.happiness
            .recent_events
            .iter()
            .filter(|e| e.event_type == kind)
            .count()
    }

    fn with_status(mut p: Player, status: PlayerSquadStatus) -> Player {
        let mut c = PlayerClubContract::new(500_000, NaiveDate::from_ymd_opt(2029, 6, 30).unwrap());
        c.squad_status = status;
        p.contract = Some(c);
        p
    }

    // ── Wants first-team football ───────────────────────────────

    fn league_season(year: u16, starts: u16, is_loan: bool) -> crate::PlayerStatLedgerEntry {
        crate::PlayerStatLedgerEntry {
            seq_id: 0,
            season_start_year: year,
            team_slug: "t".into(),
            team_name: "T".into(),
            team_reputation: 8_000,
            league_slug: "l".into(),
            league_name: "L".into(),
            competition_kind: PlayerStatCompetitionKind::League,
            competition_slug: "l".into(),
            is_loan,
            transfer_fee: None,
            coverage_days: None,
            spell_end: None,
            statistics: crate::PlayerStatistics {
                played: starts,
                ..Default::default()
            },
        }
    }

    /// A settled main-squad backup with seasons of bench duty behind him
    /// at an elite club — the career the request exists for.
    fn parked_backup(age: u8, ambition: f32, loyalty: f32, today: NaiveDate) -> Player {
        let mut p = with_status(
            build(
                age, ambition, 12.0, loyalty, 12.0, 1, 130, 5_000, 2_000, today,
            ),
            PlayerSquadStatus::MainBackupPlayer,
        );
        p.skills.mental.determination = 12.0;
        for year in 2022..=2025 {
            p.statistics_history
                .season_ledger
                .push(league_season(year, 1, false));
        }
        p
    }

    /// Seed the arc he has decided on, at the rung where he has said it
    /// out loud. The weekly mind tick forms and escalates this in the
    /// live sim; a desire test drives the ask, not the formation, so it
    /// states the decision and checks what the ask does with it.
    fn asking(player: &mut Player, arc: CareerArc, today: NaiveDate) {
        let mut plan = CareerPlan::new(
            arc,
            GoalOrigin::Survival,
            0.7,
            MindClock::day(today),
            CareerPlan::DEFAULT_REVIEW_DAYS,
            0.5,
        );
        plan.escalate(PlanStage::Asking);
        player.mind.career.plan = Some(plan);
    }

    /// Seed what the claim review hands a returnee the club did not pick:
    /// his claim on the shirt, turned into a step up he has already said
    /// out loud.
    fn claim_failed(player: &mut Player, today: NaiveDate) {
        let day = MindClock::day(today);
        let claim = CareerPlan::new(
            CareerArc::ClaimMyPlace,
            GoalOrigin::SelfDrive,
            0.7,
            day,
            CareerPlan::CLAIM_REVIEW_DAYS,
            0.5,
        );
        player.mind.career.plan = Some(
            claim
                .succeed_with(CareerArc::StepUp, day, CareerPlan::DEFAULT_REVIEW_DAYS, 0.5)
                .already_asked(),
        );
    }

    /// Where the squad pass has him, so the mind reads a real place in
    /// a real queue rather than the empty default every lone-player test
    /// otherwise gets.
    fn standing(player: &mut Player, rank: u8, rivals: u8, rival_age: u8, gap: i8) {
        player.squad_standing_view = Some(SquadStandingView {
            head_coach_id: 1,
            pecking_rank: rank,
            rivals_at_position: rivals,
            top_rival_id: 99,
            top_rival_age: rival_age,
            rival_gap: gap,
            observable_level: 125,
            squad_tier: TeamType::Main,
            ..Default::default()
        });
    }

    /// What the season has actually been: the share of starts he has
    /// had, over a sample big enough for him to believe it.
    fn season_so_far(player: &mut Player, starter_ratio: f32) {
        player.happiness.starter_ratio = starter_ratio;
        player.happiness.appearances_tracked = 30;
    }

    /// One week of his own thinking, through the real entry point — no
    /// plan is staged, so what comes out is what the ledger and the
    /// queue put there.
    fn a_week_of_thinking(player: &mut Player, today: NaiveDate) {
        let situation = player.mind_situation(today, 1, "");
        let ctx = player.mind_context(today, Some(1));
        player.mind.tick_with(&ctx, &situation);
    }

    /// What it takes to make a request: the same reasons, a fortnight
    /// running. Returns the day after.
    fn for_a_fortnight(
        player: &mut Player,
        from: NaiveDate,
        ctx: &TransferDesireContext,
    ) -> NaiveDate {
        let mut day = from;
        for _ in 0..=TransferRequestStanding::DAYS_TO_MAKE {
            player.process_transfer_desire(day, ctx);
            day += chrono::Duration::days(1);
        }
        day
    }

    /// An elite club: reputation 8000 on the 0..10000 scale.
    fn elite_ctx() -> TransferDesireContext<'static> {
        TransferDesireContext {
            club_reputation: 0.80,
            league_reputation: 8_000,
            ..TransferDesireContext::default()
        }
    }

    #[test]
    fn a_private_loan_enquiry_and_a_permanent_decision_use_different_clocks() {
        use crate::club::player::mind::access::{Blockage, CareerAccess};
        use chrono::Duration;
        let today = d(2026, 6, 1);
        let mut p = parked_backup(24, 10.0, 10.0, today);
        p.statuses.add(today, PlayerStatusType::Enq);
        p.statuses.add(today, PlayerStatusType::Loa);
        let ctx = elite_ctx();
        let next = for_a_fortnight(&mut p, today, &ctx);
        assert!(!p.statuses.has(PlayerStatusType::Req));
        let mut s = p.mind_situation(next, 1, "");
        s.access = CareerAccess {
            club: 1,
            available: true,
            settled: true,
            fixtures: Some(0),
            cause: Some(Blockage::NoProgramme),
            ..Default::default()
        };
        s.contract_days_left = 95;
        s.ambition = 16.0;
        s.loyalty = 6.0;
        p.mind.career.history.observe(1, next, s.access);
        p.review_objective(&s, next, 1);
        assert_eq!(p.mind.career.objective.unwrap().action, Action::Move);
        for days in 0..=14 {
            p.process_transfer_desire(next + Duration::days(days), &ctx);
            assert_eq!(p.statuses.has(PlayerStatusType::Req), days == 14);
        }
        assert_eq!(
            p.transfer_request_reasons
                .iter()
                .filter(|r| **r == TransferRequestReason::WantsFirstTeamFootball)
                .count(),
            1
        );
        s.in_first_team = true;
        s.starter_ratio = 0.8;
        s.appearances_tracked = 12;
        s.access.cause = None;
        p.review_objective(&s, next + Duration::days(15), 1);
        for days in 15..=44 {
            p.process_transfer_desire(next + Duration::days(days), &ctx);
            assert_eq!(p.statuses.has(PlayerStatusType::Req), days < 44);
        }
    }

    #[test]
    fn a_man_who_has_decided_to_drop_a_level_asks_out() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(27, 16.0, 8.0, today);
        asking(&mut p, CareerArc::StepDownToPlay, today);
        for_a_fortnight(&mut p, today, &elite_ctx());
        assert!(
            p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball),
            "a man who has decided the football is somewhere smaller asks to go there"
        );
        assert!(
            p.statuses.has(PlayerStatusType::Req),
            "the request must raise Req — every step-down gate downstream keys off it"
        );
    }

    /// Back from a loan to a shirt that never came, and too good for the
    /// place: what he asks for is football.
    #[test]
    fn a_returnee_passed_over_at_a_club_he_has_outgrown_asks_out() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(24, 16.0, 8.0, today);
        claim_failed(&mut p, today);
        for_a_fortnight(&mut p, today, &elite_ctx());
        assert!(p.statuses.has(PlayerStatusType::Req));
        assert!(
            p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball)
        );
    }

    /// A backup who means to step up, and never went out on loan, asks for
    /// a bigger club when the want presses, not for first-team football.
    #[test]
    fn a_backup_who_means_to_step_up_does_not_ask_for_football() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(24, 16.0, 8.0, today);
        asking(&mut p, CareerArc::StepUp, today);
        assert!(!p.is_picked(today), "precondition: out of the side");

        for_a_fortnight(&mut p, today, &elite_ctx());
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball),
            "{:?}",
            p.transfer_request_reasons
        );
        assert!(!p.statuses.has(PlayerStatusType::Req));
    }

    /// A returnee the club now starts most weeks is back in the side, even
    /// starting less often than he hoped: football is not what he lacks.
    #[test]
    fn a_returnee_starting_less_than_he_hoped_does_not_ask_for_football() {
        let today = d(2026, 6, 1);
        let mut p = with_status(
            parked_backup(24, 16.0, 8.0, today),
            PlayerSquadStatus::KeyPlayer,
        );
        season_so_far(&mut p, 0.6);
        claim_failed(&mut p, today);
        assert!(
            p.is_picked(today) && p.is_short_of_football(today),
            "precondition: in the side, and short of his own hopes"
        );

        for_a_fortnight(&mut p, today, &elite_ctx());
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball),
            "{:?}",
            p.transfer_request_reasons
        );
        assert!(!p.statuses.has(PlayerStatusType::Req));
    }

    /// His request must not silence its own reason: nothing about his
    /// situation has changed, so it stands and goes on saying why.
    #[test]
    fn the_request_survives_the_next_tick() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(27, 16.0, 8.0, today);
        asking(&mut p, CareerArc::StepDownToPlay, today);
        let mut day = for_a_fortnight(&mut p, today, &elite_ctx());
        assert!(p.statuses.has(PlayerStatusType::Req));
        assert!(
            !p.contract.as_ref().unwrap().is_transfer_listed,
            "his asking is not the club's decision to sell him"
        );

        for _ in 0..90 {
            p.process_transfer_desire(day, &elite_ctx());
            day += chrono::Duration::days(1);
            assert!(
                p.statuses.has(PlayerStatusType::Req),
                "nothing about his situation changed, so the request must stand"
            );
            assert!(
                p.transfer_request_reasons
                    .contains(&TransferRequestReason::WantsFirstTeamFootball)
            );
        }
    }

    /// A plan to step up, said out loud, leaves him open to offers. It asks
    /// nobody for anything until the want behind it has become a demand,
    /// and what he then asks for is a bigger club, not first-team football.
    #[test]
    fn a_plan_to_step_up_is_no_request_until_the_want_is_pressing() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(24, 16.0, 8.0, today);
        p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::KeyPlayer;
        p.happiness.appearances_tracked = 40;
        p.happiness.starter_ratio = 0.95;
        asking(&mut p, CareerArc::StepUp, today);

        let day = for_a_fortnight(&mut p, today, &elite_ctx());
        assert!(
            !p.statuses.has(PlayerStatusType::Req),
            "saying it out loud is not asking to go"
        );
        assert!(p.transfer_request_reasons.is_empty());

        let mapping = GoalBridge::from_transfer_request_reason(TransferRequestReason::OutgrownClub);
        let mut week = MindClock::day(today);
        for _ in 0..30 {
            week += 7;
            p.mind
                .organs
                .goals
                .pursue(mapping.goal, mapping.origin, mapping.evidence, 1.0, week);
            p.mind.organs.goals.set_urgency(mapping.goal, 1.0);
            p.mind.organs.goals.review(week);
        }
        assert_eq!(
            p.mind.goals().status_of(GoalKind::StepUpToABiggerClub),
            GoalStatus::Pressing,
            "precondition"
        );

        for_a_fortnight(&mut p, day, &elite_ctx());
        assert!(p.statuses.has(PlayerStatusType::Req));
        assert!(
            p.transfer_request_reasons
                .contains(&TransferRequestReason::OutgrownClub)
        );
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball),
            "a man starting every week does not ask for first-team football"
        );
    }

    #[test]
    fn nobody_at_the_top_asks_for_a_bigger_stage() {
        let today = d(2026, 5, 1);
        // Everything that would ask for more: outgrown, nine years at the
        // club, no continental football, a league below him.
        let mut p = build(26, 18.0, 12.0, 8.0, 12.0, 1, 150, 4000, 9 * 365, today);
        p.happiness.factors.ambition_fit = -12.0;
        p.happiness
            .add_event(HappinessEventType::MoveVetoedByClub, -6.0);
        let ctx = TransferDesireContext {
            country_code: "nl",
            player_nationality_continent_id: Some(1),
            league_reputation: 6000,
            ..Default::default()
        };
        p.process_transfer_desire(today, &ctx);
        assert!(
            p.transfer_request_reasons
                .iter()
                .any(|r| r.asks_for_a_bigger_stage()),
            "precondition: anybody else in his place would be asking"
        );

        let mut at_the_top = p.clone();
        at_the_top.transfer_request_reasons.clear();
        at_the_top.transfer_request = Default::default();
        let situation = MindSituation {
            ambition: 18.0,
            own_level: 150,
            ceiling: 150,
            club_reputation: 0.95,
            starter_ratio: 0.9,
            appearances_tracked: 30,
            ..MindSituation::neutral()
        };
        let mut dream = CareerDreamReview::form(&situation, 1, MindClock::day(today));
        dream.arrived = true;
        at_the_top.mind.career.anchors.dream = Some(dream);

        for_a_fortnight(&mut at_the_top, today, &ctx);
        assert!(
            !at_the_top
                .transfer_request_reasons
                .iter()
                .any(|r| r.asks_for_a_bigger_stage()),
            "{:?}",
            at_the_top.transfer_request_reasons
        );
        assert_eq!(at_the_top.big_stage_inclination, 0.0);
    }

    /// The whole way through the real tick: refused in February, he asks a
    /// fortnight before the summer window opens, stands through it, and
    /// lets the request go thirty days after it shuts.
    #[test]
    fn a_refused_talk_asks_when_the_window_nears() {
        let refused = d(2027, 2, 15);
        let (opens, shuts, next) = (d(2027, 6, 1), d(2027, 9, 1), d(2028, 1, 1));
        let mut p = parked_backup(27, 6.0, 17.0, refused);
        p.on_playing_time_talk_refused(1);
        let mut asked_on = None;
        let mut day = refused;
        while day < shuts + chrono::Duration::days(31) {
            day += chrono::Duration::days(1);
            let to_window = if day < opens {
                (opens - day).num_days()
            } else if day < shuts {
                0
            } else {
                (next - day).num_days()
            };
            let ctx = TransferDesireContext {
                days_to_next_window: Some(to_window as u16),
                ..elite_ctx()
            };
            p.process_transfer_desire(day, &ctx);
            if asked_on.is_none() && p.statuses.has(PlayerStatusType::Req) {
                asked_on = Some(day);
            }
            if day == shuts - chrono::Duration::days(1) {
                assert!(
                    p.transfer_request_reasons
                        .contains(&TransferRequestReason::RefusedPlayingTime),
                    "it stands through the window, and says why"
                );
            }
        }
        assert_eq!(asked_on, Some(opens - chrono::Duration::days(14)));
        assert!(!p.statuses.has(PlayerStatusType::Req));
        assert_eq!(
            p.decision_history.items.last().unwrap().movement,
            "dec_transfer_request_withdrawn"
        );
    }

    /// A man who has decided nothing asks for nothing. The ask reads one
    /// signal — his own plan — so the absence of one is the absence of a
    /// request, whatever the ledger says about his minutes.
    #[test]
    fn content_loyal_backup_stays() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(27, 6.0, 17.0, today);
        p.process_transfer_desire(today, &elite_ctx());
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball),
            "an unambitious, loyal deputy accepts the role — that is a real career"
        );
    }

    #[test]
    fn a_blocked_youngster_is_a_loan_case_not_a_sale() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(21, 18.0, 6.0, today);
        asking(&mut p, CareerArc::ProveOnLoan, today);
        p.process_transfer_desire(today, &elite_ctx());
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball),
            "the answer to a blocked 21-year-old is a development loan, not a transfer request"
        );
        assert!(
            matches!(
                p.first_team_football_ask(today),
                Some(FirstTeamFootballAsk::Loan(_))
            ),
            "and the arc he is living out asks for the loan instead"
        );
    }

    /// The label is the club's word; the arc is his own. A youngster
    /// still filed as a prospect asks for the loan exactly as a backup
    /// would.
    #[test]
    fn a_stuck_youngster_wants_the_loan_whatever_his_label_says() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(21, 18.0, 6.0, today);
        p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::HotProspectForTheFuture;
        asking(&mut p, CareerArc::ProveOnLoan, today);
        p.process_transfer_desire(today, &elite_ctx());
        assert!(matches!(
            p.first_team_football_ask(today),
            Some(FirstTeamFootballAsk::Loan(_))
        ));
        assert!(!p.statuses.has(PlayerStatusType::Req));
    }

    /// The Sokolic case: a keeper the club labelled "not needed" but
    /// never actually put on the market. Exempt him on the label, on the
    /// premise that the listing system has him, and he sits for seasons
    /// with no channel of his own.
    #[test]
    fn a_written_off_backup_the_club_has_not_listed_asks_out_himself() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(27, 16.0, 8.0, today);
        p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotNeeded;
        asking(&mut p, CareerArc::StepDownToPlay, today);
        for_a_fortnight(&mut p, today, &elite_ctx());
        assert!(
            p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball),
            "a written-off player nobody is selling has to be able to ask out himself"
        );
        assert!(p.statuses.has(PlayerStatusType::Req));
    }

    /// Once the club has put him up for sale the market owns the exit:
    /// the listing pass makes the row, the push and the board's review of
    /// a stranded listing resolve it, and the request would only duplicate
    /// that.
    #[test]
    fn a_player_the_club_is_selling_leaves_it_to_the_market() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(27, 16.0, 8.0, today);
        {
            let contract = p.contract.as_mut().unwrap();
            contract.squad_status = PlayerSquadStatus::NotNeeded;
            contract.is_transfer_listed = true;
        }
        asking(&mut p, CareerArc::StepDownToPlay, today);
        p.process_transfer_desire(today, &elite_ctx());
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball),
            "a live sale intent is the club handling him; the request stays down"
        );
    }

    /// The whole chain through the real entry points: a ledger of bench
    /// seasons, a place in a queue he cannot win, his own weekly think,
    /// and the ask that follows from it. Nothing is staged — if the mind
    /// does not form the arc off the ledger, this fails.
    #[test]
    fn parked_ambitious_backup_asks_to_leave() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(29, 17.0, 7.0, today);
        standing(&mut p, 3, 3, 26, -6);
        season_so_far(&mut p, 0.05);

        a_week_of_thinking(&mut p, today);
        assert_eq!(
            p.mind.career.plan.map(|plan| plan.arc),
            Some(CareerArc::StepDownToPlay),
            "four seasons on the bench behind a younger man is a decision, not a mood"
        );

        p.mind
            .career
            .plan
            .as_mut()
            .unwrap()
            .escalate(PlanStage::Asking);
        for_a_fortnight(&mut p, today, &elite_ctx());
        assert!(
            p.statuses.has(PlayerStatusType::Req),
            "and once he has been saying it for a fortnight the club hears it"
        );
    }

    /// The other end of the same chain. A man in the side has nothing to
    /// ask for, so no amount of ambition puts the request up.
    #[test]
    fn a_first_team_regular_never_raises_it() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(27, 18.0, 6.0, today);
        p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::KeyPlayer;
        standing(&mut p, 1, 3, 26, 8);
        season_so_far(&mut p, 0.85);

        a_week_of_thinking(&mut p, today);
        p.process_transfer_desire(today, &elite_ctx());
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball),
            "he is playing every week — there is nothing here to want"
        );
    }

    /// A man who asked because he was not playing, and then started
    /// playing. The arc is answered by the football itself, so the
    /// request comes down without anybody withdrawing it.
    #[test]
    fn breaking_through_this_season_withdraws_the_request() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(27, 16.0, 8.0, today);
        standing(&mut p, 3, 3, 26, -4);
        season_so_far(&mut p, 0.05);
        asking(&mut p, CareerArc::StepDownToPlay, today);
        for_a_fortnight(&mut p, today, &elite_ctx());
        assert!(p.statuses.has(PlayerStatusType::Req), "precondition");

        // He is in the side now, over a sample he believes.
        let autumn = d(2026, 11, 1);
        standing(&mut p, 1, 3, 26, 6);
        season_so_far(&mut p, 0.8);
        a_week_of_thinking(&mut p, autumn);
        p.process_transfer_desire(autumn, &elite_ctx());

        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsFirstTeamFootball),
            "the football answered him; nothing had to withdraw the request"
        );
        assert!(!p.statuses.has(PlayerStatusType::Req));
        assert_eq!(
            p.decision_history.items.last().unwrap().date,
            autumn,
            "and his record says when he stopped asking"
        );
    }

    /// A boy behind a veteran is waiting for a date, not being wronged.
    /// Modest ambition and a shirt that is coming means he stays put and
    /// asks for nothing at all.
    #[test]
    fn modest_young_reserve_stays_patient() {
        let today = d(2026, 6, 1);
        let mut p = parked_backup(20, 7.0, 14.0, today);
        standing(&mut p, 2, 2, 33, -8);
        season_so_far(&mut p, 0.2);

        let situation = p.mind_situation(today, 1, "");
        assert!(
            situation.can_wait_for_the_shirt(),
            "precondition: the man in front of him is thirty-three"
        );

        a_week_of_thinking(&mut p, today);
        p.process_transfer_desire(today, &elite_ctx());
        assert!(
            !p.statuses.has(PlayerStatusType::Req),
            "he is waiting his turn, and his turn is actually coming"
        );
    }

    // ── Post-relegation exodus ──────────────────────────────────

    #[test]
    fn relegated_first_teamer_wants_out() {
        let today = d(2026, 6, 1);
        let mut p = with_status(
            build(26, 14.0, 12.0, 10.0, 12.0, 1, 125, 4000, 800, today),
            PlayerSquadStatus::KeyPlayer,
        );
        p.happiness.add_event(HappinessEventType::Relegated, -5.0);
        p.detect_relegation_escape_desire(today, &TransferDesireContext::default());
        assert_eq!(
            count_event(&p, HappinessEventType::WantsToLeaveAfterRelegation),
            1,
            "a quality first-teamer at a just-relegated club should want to stay at the level"
        );
    }

    #[test]
    fn no_relegation_means_no_exodus_mood() {
        let today = d(2026, 6, 1);
        let mut p = with_status(
            build(26, 14.0, 12.0, 10.0, 12.0, 1, 125, 4000, 800, today),
            PlayerSquadStatus::KeyPlayer,
        );
        p.detect_relegation_escape_desire(today, &TransferDesireContext::default());
        assert_eq!(
            count_event(&p, HappinessEventType::WantsToLeaveAfterRelegation),
            0
        );
    }

    #[test]
    fn loyal_servant_stays_after_relegation() {
        let today = d(2026, 6, 1);
        let mut p = with_status(
            build(26, 12.0, 12.0, 17.0, 12.0, 1, 125, 4000, 800, today),
            PlayerSquadStatus::KeyPlayer,
        );
        p.happiness.add_event(HappinessEventType::Relegated, -5.0);
        p.detect_relegation_escape_desire(today, &TransferDesireContext::default());
        assert_eq!(
            count_event(&p, HappinessEventType::WantsToLeaveAfterRelegation),
            0,
            "a loyal servant stays and fights for promotion"
        );
    }

    #[test]
    fn squad_player_is_not_part_of_the_exodus() {
        let today = d(2026, 6, 1);
        let mut p = with_status(
            build(26, 14.0, 12.0, 10.0, 12.0, 1, 125, 4000, 800, today),
            PlayerSquadStatus::MainBackupPlayer,
        );
        p.happiness.add_event(HappinessEventType::Relegated, -5.0);
        p.detect_relegation_escape_desire(today, &TransferDesireContext::default());
        assert_eq!(
            count_event(&p, HappinessEventType::WantsToLeaveAfterRelegation),
            0,
            "squad players are at their level either way"
        );
    }

    #[test]
    fn relegation_pressure_needs_a_lingering_mood() {
        let today = d(2026, 6, 1);
        let mut p = with_status(
            build(26, 14.0, 12.0, 10.0, 12.0, 1, 125, 4000, 800, today),
            PlayerSquadStatus::KeyPlayer,
        );
        p.happiness
            .add_event(HappinessEventType::WantsToLeaveAfterRelegation, -4.0);
        assert!(
            !p.relegation_escape_pressure(today),
            "one mood note is not yet a formal request"
        );
        p.happiness
            .add_event(HappinessEventType::WantsToLeaveAfterRelegation, -4.0);
        assert!(
            p.relegation_escape_pressure(today),
            "a lingering exodus mood escalates to a transfer request"
        );
    }

    #[test]
    fn isolated_south_american_in_asia_emits_return_home_mood() {
        // Low-adaptability South American striker, 90 days into a move
        // to a club on a different continent (Asia, id=4), no language,
        // no compatriots, weak club_fit, repeated isolation events. The
        // chronic-failure detector should fire WantsReturnHome.
        let today = d(2026, 5, 1);
        let mut p = build(
            27, /* ambition */ 12.0, /* adaptability */ 6.0, /* loyalty */ 10.0,
            /* professionalism */ 10.0, /* country_id (SA) */ 30, 130, 4500, 90, today,
        );
        // Push a couple of FeelingIsolated events so the detector sees
        // chronic isolation.
        p.happiness
            .add_event(HappinessEventType::FeelingIsolated, -2.0);
        p.happiness
            .add_event(HappinessEventType::FeelingIsolated, -2.0);
        p.happiness.factors.club_fit = -5.0;
        p.happiness.morale = 30.0;

        let signals = AdaptationFailureSignals {
            player_nationality_continent_id: Some(3), // South America
            club_continent_id: 4,                     // Asia
            club_in_home_country: false,
            destination_is_favourite: false,
            same_language_or_nationality_teammates: 0,
            adaptation_score: 25.0, // poor
            club_fit: -5.0,
        };
        let fired = p.process_chronic_adaptation_failure(today, "jp", &signals);
        assert!(fired, "expected WantsReturnHome to fire");
        assert_eq!(count_event(&p, HappinessEventType::WantsReturnHome), 1);
    }

    #[test]
    fn well_supported_compatriot_player_does_not_emit_return_home() {
        // Same shape but high adaptability, speaks the language, has a
        // compatriot, neutral club_fit. Detector should hold its fire.
        let today = d(2026, 5, 1);
        let mut p = build(27, 12.0, 16.0, 10.0, 14.0, 30, 130, 4500, 90, today);
        // Add the player's native language at a level that counts as
        // local-language fluent for the test country code.
        p.languages.push(PlayerLanguage {
            language: Language::English,
            proficiency: 100,
            is_native: true,
        });
        p.happiness.morale = 60.0;
        p.happiness.factors.club_fit = 1.0;

        let signals = AdaptationFailureSignals {
            player_nationality_continent_id: Some(3),
            club_continent_id: 1, // Europe (different)
            club_in_home_country: false,
            destination_is_favourite: false,
            same_language_or_nationality_teammates: 2,
            adaptation_score: 75.0,
            club_fit: 1.0,
        };
        let fired = p.process_chronic_adaptation_failure(today, "gb", &signals);
        assert!(!fired, "should not fire for well-supported player");
        assert_eq!(count_event(&p, HappinessEventType::WantsReturnHome), 0);
    }

    #[test]
    fn return_home_does_not_fire_in_honeymoon_window() {
        // Same isolation profile, only 30 days at club — under the
        // 60-day honeymoon. Must not fire.
        let today = d(2026, 5, 1);
        let mut p = build(27, 12.0, 6.0, 10.0, 10.0, 30, 130, 4500, 30, today);
        p.happiness
            .add_event(HappinessEventType::FeelingIsolated, -2.0);
        p.happiness
            .add_event(HappinessEventType::FeelingIsolated, -2.0);
        p.happiness.morale = 30.0;
        p.happiness.factors.club_fit = -5.0;
        let signals = AdaptationFailureSignals {
            player_nationality_continent_id: Some(3),
            club_continent_id: 4,
            club_in_home_country: false,
            destination_is_favourite: false,
            same_language_or_nationality_teammates: 0,
            adaptation_score: 25.0,
            club_fit: -5.0,
        };
        assert!(!p.process_chronic_adaptation_failure(today, "jp", &signals));
        assert_eq!(count_event(&p, HappinessEventType::WantsReturnHome), 0);
    }

    #[test]
    fn return_home_cooldown_prevents_repeat_within_60_days() {
        let today = d(2026, 5, 1);
        let mut p = build(27, 12.0, 6.0, 10.0, 10.0, 30, 130, 4500, 90, today);
        p.happiness
            .add_event(HappinessEventType::FeelingIsolated, -2.0);
        p.happiness
            .add_event(HappinessEventType::FeelingIsolated, -2.0);
        p.happiness.morale = 30.0;
        p.happiness.factors.club_fit = -5.0;
        let signals = AdaptationFailureSignals {
            player_nationality_continent_id: Some(3),
            club_continent_id: 4,
            club_in_home_country: false,
            destination_is_favourite: false,
            same_language_or_nationality_teammates: 0,
            adaptation_score: 25.0,
            club_fit: -5.0,
        };
        assert!(p.process_chronic_adaptation_failure(today, "jp", &signals));
        // Re-fire within cooldown is suppressed.
        assert!(!p.process_chronic_adaptation_failure(today, "jp", &signals));
        assert_eq!(count_event(&p, HappinessEventType::WantsReturnHome), 1);
    }

    #[test]
    fn ambitious_top_tier_player_emits_european_competition_desire() {
        // 26yo CA 150 player, ambition 17, at a top-tier club not
        // currently in the continental path. Should emit
        // WantsEuropeanCompetition.
        let today = d(2026, 5, 1);
        let mut p = build(26, 17.0, 12.0, 10.0, 12.0, 1, 150, 5500, 60, today);
        let ctx = TransferDesireContext {
            country_code: "gb",
            club_continent_id: 1,
            player_nationality_continent_id: Some(1),
            league_reputation: 9000,
            club_reputation: 0.55,
            main_league_tier: 1,
            has_continental_path_hint: false,
            ..Default::default()
        };
        let fired = p.detect_continental_competition_desire(today, &ctx);
        assert!(fired, "ambitious top-tier player should fire");
        assert_eq!(
            count_event(&p, HappinessEventType::WantsEuropeanCompetition),
            1
        );
    }

    #[test]
    fn low_ability_player_does_not_get_european_desire() {
        let today = d(2026, 5, 1);
        // CA only 90 — wouldn't realistically land at a UCL club.
        let mut p = build(26, 17.0, 12.0, 10.0, 12.0, 1, 90, 2500, 60, today);
        let ctx = TransferDesireContext {
            country_code: "gb",
            club_continent_id: 1,
            player_nationality_continent_id: Some(1),
            league_reputation: 9000,
            club_reputation: 0.55,
            main_league_tier: 1,
            ..Default::default()
        };
        let fired = p.detect_continental_competition_desire(today, &ctx);
        assert!(!fired, "low CA player should not fire European desire");
    }

    #[test]
    fn club_already_on_continental_path_suppresses_european_desire() {
        let today = d(2026, 5, 1);
        let mut p = build(26, 17.0, 12.0, 10.0, 12.0, 1, 150, 5500, 60, today);
        let ctx = TransferDesireContext {
            country_code: "gb",
            club_continent_id: 1,
            player_nationality_continent_id: Some(1),
            league_reputation: 9000,
            club_reputation: 0.7,
            main_league_tier: 1,
            has_continental_path_hint: true,
            ..Default::default()
        };
        let fired = p.detect_continental_competition_desire(today, &ctx);
        assert!(!fired, "should not fire when already in continental path");
    }

    #[test]
    fn south_american_outside_libertadores_path_emits_desire() {
        // SA-heritage player at an Asian club with high ambition + CA.
        let today = d(2026, 5, 1);
        let mut p = build(24, 14.0, 12.0, 10.0, 12.0, 30, 130, 5000, 60, today);
        let ctx = TransferDesireContext {
            country_code: "jp",
            club_continent_id: 4,
            player_nationality_continent_id: Some(3),
            league_reputation: 4000,
            main_league_tier: 1,
            ..Default::default()
        };
        let fired = p.detect_copa_libertadores_desire(today, &ctx);
        assert!(
            fired,
            "SA player outside SA should fire Libertadores desire"
        );
        assert_eq!(
            count_event(&p, HappinessEventType::WantsCopaLibertadores),
            1
        );
    }

    #[test]
    fn weak_sa_club_emits_libertadores_desire_for_high_ambition_player() {
        let today = d(2026, 5, 1);
        let mut p = build(24, 16.0, 12.0, 10.0, 12.0, 30, 140, 5500, 60, today);
        let ctx = TransferDesireContext {
            country_code: "ar",
            club_continent_id: 3, // South America
            player_nationality_continent_id: Some(3),
            league_reputation: 4500, // sub-Libertadores tier
            main_league_tier: 1,
            ..Default::default()
        };
        let fired = p.detect_copa_libertadores_desire(today, &ctx);
        assert!(
            fired,
            "high-ambition player at sub-Libertadores SA club should fire"
        );
    }

    #[test]
    fn non_south_american_player_never_fires_libertadores_desire() {
        let today = d(2026, 5, 1);
        let mut p = build(24, 16.0, 12.0, 10.0, 12.0, 1, 140, 5500, 60, today);
        let ctx = TransferDesireContext {
            country_code: "es",
            club_continent_id: 1,
            player_nationality_continent_id: Some(1),
            league_reputation: 9000,
            main_league_tier: 1,
            ..Default::default()
        };
        let fired = p.detect_copa_libertadores_desire(today, &ctx);
        assert!(!fired);
    }

    #[test]
    fn low_ambition_player_does_not_spam_career_desire_moods() {
        // Ambition 9, CA 150 — should not fire either desire.
        let today = d(2026, 5, 1);
        let mut p = build(26, 9.0, 12.0, 10.0, 12.0, 30, 150, 5500, 60, today);
        let ctx = TransferDesireContext {
            country_code: "jp",
            club_continent_id: 4,
            player_nationality_continent_id: Some(3),
            league_reputation: 5000,
            main_league_tier: 1,
            ..Default::default()
        };
        assert!(!p.detect_continental_competition_desire(today, &ctx));
        assert!(!p.detect_copa_libertadores_desire(today, &ctx));
    }

    #[test]
    fn process_transfer_desire_honeymoon_blocks_career_desire_emission() {
        let today = d(2026, 5, 1);
        let mut p = build(27, 12.0, 6.0, 10.0, 10.0, 30, 130, 4500, 10, today);
        // Even with the worst signals, recently-transferred player
        // doesn't get desire moods staged.
        p.happiness.morale = 30.0;
        p.happiness.factors.club_fit = -5.0;
        let ctx = TransferDesireContext {
            country_code: "jp",
            club_continent_id: 4,
            player_nationality_continent_id: Some(3),
            league_reputation: 4000,
            main_league_tier: 1,
            ..Default::default()
        };
        p.process_transfer_desire(today, &ctx);
        assert_eq!(count_event(&p, HappinessEventType::WantsReturnHome), 0);
        assert_eq!(
            count_event(&p, HappinessEventType::WantsCopaLibertadores),
            0
        );
    }

    // ── Item 4: Req-reason tracking ─────────────────────────────

    #[test]
    fn req_persists_while_one_reason_unresolved() {
        // Player has both salary-unhappiness AND ambition-mismatch
        // active. Resolving salary alone must not clear Req while
        // ambition is still red.
        let today = d(2026, 5, 1);
        let mut p = build(28, 14.0, 12.0, 10.0, 12.0, 30, 130, 5000, 200, today);
        p.happiness.factors.ambition_fit = -8.0;
        p.statuses.add(
            today
                .checked_sub_signed(chrono::Duration::days(20))
                .unwrap(),
            PlayerStatusType::Unh,
        );
        p.happiness.last_salary_negotiation = Some(
            today
                .checked_sub_signed(chrono::Duration::days(600))
                .unwrap(),
        );
        p.happiness.factors.salary_satisfaction = -6.0;
        let ctx = TransferDesireContext {
            country_code: "es",
            player_nationality_continent_id: Some(1),
            ..Default::default()
        };
        let next_day = for_a_fortnight(&mut p, today, &ctx);
        assert!(p.statuses.has(PlayerStatusType::Req));
        assert!(
            p.transfer_request_reasons
                .contains(&TransferRequestReason::SalaryUnresolved)
        );
        assert!(
            p.transfer_request_reasons
                .contains(&TransferRequestReason::AmbitionMismatch)
        );

        // Salary issue resolves — but ambition mismatch remains.
        p.happiness.factors.salary_satisfaction = 0.0;
        p.happiness.last_salary_negotiation = None;
        p.process_transfer_desire(next_day, &ctx);
        assert!(
            p.statuses.has(PlayerStatusType::Req),
            "Req must persist while ambition still red"
        );
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::SalaryUnresolved)
        );
        assert!(
            p.transfer_request_reasons
                .contains(&TransferRequestReason::AmbitionMismatch)
        );
    }

    #[test]
    fn outgrown_club_ambitious_player_requests_step_up_without_unhappiness() {
        // Ambitious (16), young (24), long-settled (400d) striker whose
        // club is far beneath his stature (ambition_fit -10) — but he is
        // NOT unhappy. He should still hand in a request to step up, via
        // the new OutgrownClub reason, with no Unh ever on his record.
        let today = d(2026, 5, 1);
        let mut p = build(24, 16.0, 12.0, 10.0, 12.0, 1, 150, 6000, 400, today);
        p.happiness.factors.ambition_fit = -10.0;
        let ctx = TransferDesireContext {
            country_code: "es",
            player_nationality_continent_id: Some(1),
            ..Default::default()
        };
        for_a_fortnight(&mut p, today, &ctx);
        assert!(
            p.transfer_request_reasons
                .contains(&TransferRequestReason::OutgrownClub),
            "an ambitious player who outgrew his club should request a step up"
        );
        assert!(p.statuses.has(PlayerStatusType::Req));
        assert!(
            !p.statuses.has(PlayerStatusType::Unh),
            "OutgrownClub must not require the player to be unhappy first"
        );
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::AmbitionMismatch),
            "AmbitionMismatch needs Unh; only OutgrownClub should fire here"
        );
    }

    #[test]
    fn content_player_at_fitting_club_does_not_request_step_up() {
        // Same ambitious young player, but his club fits his stature
        // (ambition_fit only mildly negative) — no desire to move on.
        let today = d(2026, 5, 1);
        let mut p = build(24, 16.0, 12.0, 10.0, 12.0, 1, 150, 6000, 400, today);
        p.happiness.factors.ambition_fit = -3.0;
        let ctx = TransferDesireContext {
            country_code: "es",
            player_nationality_continent_id: Some(1),
            ..Default::default()
        };
        p.process_transfer_desire(today, &ctx);
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::OutgrownClub)
        );
        assert!(!p.statuses.has(PlayerStatusType::Req));
    }

    #[test]
    fn low_ambition_servant_does_not_outgrow_club() {
        // A deep prestige deficit, but the player simply isn't ambitious
        // (12): a loyal lower-league servant doesn't agitate to leave.
        // Discovering HIM is the buyer side's job, not a want-away.
        let today = d(2026, 5, 1);
        let mut p = build(24, 12.0, 12.0, 14.0, 12.0, 1, 150, 6000, 400, today);
        p.happiness.factors.ambition_fit = -12.0;
        let ctx = TransferDesireContext {
            country_code: "es",
            player_nationality_continent_id: Some(1),
            ..Default::default()
        };
        p.process_transfer_desire(today, &ctx);
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::OutgrownClub),
            "a low-ambition player doesn't agitate even at a too-small club"
        );
    }

    #[test]
    fn good_player_in_sub_elite_league_shows_the_mood_before_asking_out() {
        // Ambitious (16), young (24), long-settled (400d) player at a
        // locally-fine club in a sub-elite league (rep 6000). His club fits
        // his stature (ambition_fit 0, so OutgrownClub stays silent), but the
        // LEAGUE is a competitive ceiling — he wants to move up. Note the
        // deliberately LOW standing (4000): this pull gates on ability, not
        // reputation, so a genuine weak-league talent still qualifies (unlike
        // the European mood, which a world-rep floor would exclude).
        //
        // First tick: the restlessness is visible, but he has not yet been
        // refused anything, so he does not demand a move.
        let today = d(2026, 5, 1);
        let mut p = build(24, 16.0, 12.0, 10.0, 12.0, 1, 150, 4000, 400, today);
        let ctx = TransferDesireContext {
            country_code: "nl",
            player_nationality_continent_id: Some(1),
            league_reputation: 6000,
            ..Default::default()
        };
        p.process_transfer_desire(today, &ctx);
        assert_eq!(
            count_event(&p, HappinessEventType::WantsStrongerLeague),
            1,
            "the desire should surface as a visible mood on the player's page"
        );
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsStrongerLeague),
            "an ambition nobody has refused yet is a mood, not a demand"
        );
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::OutgrownClub),
            "the pull is the league ceiling, not the club's size"
        );
    }

    #[test]
    fn a_blocked_move_turns_the_stronger_league_mood_into_a_request() {
        // Same player — but this time the club has just turned down a bid
        // for him. Watching the move be vetoed is what hardens an ambition
        // into a formal request; unhappiness was never the trigger.
        let today = d(2026, 5, 1);
        let mut p = build(24, 16.0, 12.0, 10.0, 12.0, 1, 150, 4000, 400, today);
        p.happiness
            .add_event(HappinessEventType::MoveVetoedByClub, -6.0);
        let ctx = TransferDesireContext {
            country_code: "nl",
            player_nationality_continent_id: Some(1),
            league_reputation: 6000,
            ..Default::default()
        };
        for_a_fortnight(&mut p, today, &ctx);
        assert!(
            p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsStrongerLeague),
            "a refused move escalates the ambition into a request"
        );
        assert!(p.statuses.has(PlayerStatusType::Req));
    }

    #[test]
    fn elite_league_player_does_not_request_a_stronger_league() {
        // Same calibre of player, but already in an elite league (rep 9200) —
        // there is no stronger league to chase.
        let today = d(2026, 5, 1);
        let mut p = build(24, 16.0, 12.0, 10.0, 12.0, 1, 150, 6000, 400, today);
        let ctx = TransferDesireContext {
            country_code: "es",
            player_nationality_continent_id: Some(1),
            league_reputation: 9200,
            ..Default::default()
        };
        p.process_transfer_desire(today, &ctx);
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsStrongerLeague)
        );
        assert!(!p.statuses.has(PlayerStatusType::Req));
    }

    #[test]
    fn modest_player_in_weak_league_is_not_pulled_up() {
        // A modest player (CA 128) in a weak, continentally-isolated league.
        // High ambition/loyalty, but the ability bar — even relaxed by the
        // league gap and isolation — keeps a merely-decent player put. This
        // is why a mediocre first-choice at a big club in a cut-off league
        // does NOT suddenly demand a move to a top-five league.
        let today = d(2026, 5, 1);
        let mut p = build(26, 17.0, 2.0, 18.0, 13.0, 1, 128, 4000, 400, today);
        let ctx = TransferDesireContext {
            country_code: "ru",
            player_nationality_continent_id: Some(1),
            league_reputation: 6000,
            country_uefa_suspended: true,
            ..Default::default()
        };
        p.process_transfer_desire(today, &ctx);
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsStrongerLeague),
            "a modest player isn't good enough to be pulled up a league"
        );
    }

    #[test]
    fn loyal_favourite_club_player_stays_despite_the_league_gap() {
        // Good enough (CA 145) and ambitious (17) in a weak isolated league,
        // but a fiercely loyal (18) one-club man at his favourite club — he
        // gives the project his loyalty rather than agitating to leave.
        let today = d(2026, 5, 1);
        let mut p = build(26, 17.0, 12.0, 18.0, 12.0, 1, 145, 5000, 400, today);
        let ctx = TransferDesireContext {
            country_code: "ru",
            player_nationality_continent_id: Some(1),
            league_reputation: 6000,
            country_uefa_suspended: true,
            destination_is_favourite: true,
            ..Default::default()
        };
        p.process_transfer_desire(today, &ctx);
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::WantsStrongerLeague),
            "a loyal one-club man at his favourite club stays"
        );
    }

    #[test]
    fn continental_isolation_sharpens_the_step_up_pull() {
        // The same player, the same league strength — but one of the two
        // countries is barred from continental competition, so his league
        // is a genuine dead end. That must register as a stronger pull, on
        // a continuous curve rather than by clearing a separate bar.
        let today = d(2026, 5, 1);
        let player = build(24, 16.0, 12.0, 10.0, 12.0, 1, 145, 4000, 400, today);

        let isolated_ctx = TransferDesireContext {
            country_code: "ru",
            player_nationality_continent_id: Some(1),
            league_reputation: 6000,
            country_uefa_suspended: true,
            ..Default::default()
        };

        let open_ctx = TransferDesireContext {
            country_code: "nl",
            player_nationality_continent_id: Some(1),
            league_reputation: 6000,
            ..Default::default()
        };

        let mut isolated = player.clone();
        let mut open = player;
        isolated.process_transfer_desire(today, &isolated_ctx);
        open.process_transfer_desire(today, &open_ctx);

        assert!(
            isolated.big_stage_inclination > open.big_stage_inclination,
            "a dead-end league should pull harder: {} vs {}",
            isolated.big_stage_inclination,
            open.big_stage_inclination
        );
    }

    #[test]
    fn long_serving_ambitious_player_wants_a_new_challenge() {
        let today = d(2026, 5, 1);
        // 28-y-o, very ambitious (17), below-average loyalty (8), nine years
        // at the same club. Even with a healthy ambition_fit (the club still
        // fits him — he hasn't outgrown it) he wants a fresh test elsewhere.
        let mut p = build(28, 17.0, 12.0, 8.0, 12.0, 1, 150, 6000, 9 * 365, today);
        p.happiness.factors.ambition_fit = 2.0; // club still fits — not outgrown
        let ctx = TransferDesireContext {
            country_code: "es",
            player_nationality_continent_id: Some(1),
            ..Default::default()
        };
        for_a_fortnight(&mut p, today, &ctx);
        assert!(
            p.transfer_request_reasons
                .contains(&TransferRequestReason::NewChallenge),
            "a long-serving ambitious player should want a new challenge"
        );
        assert!(p.statuses.has(PlayerStatusType::Req));
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::OutgrownClub),
            "he hasn't outgrown the club — the itch is tenure, not stature"
        );
    }

    #[test]
    fn loyal_one_club_man_stays_despite_long_service() {
        let today = d(2026, 5, 1);
        // Same long service and ambition, but a fiercely loyal club legend
        // (loyalty 18) — he stays put.
        let mut p = build(28, 17.0, 12.0, 18.0, 12.0, 1, 150, 6000, 9 * 365, today);
        p.happiness.factors.ambition_fit = 2.0;
        let ctx = TransferDesireContext {
            country_code: "es",
            player_nationality_continent_id: Some(1),
            ..Default::default()
        };
        p.process_transfer_desire(today, &ctx);
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::NewChallenge),
            "a fiercely loyal club legend stays despite long service"
        );
    }

    #[test]
    fn recently_arrived_player_has_no_new_challenge_itch() {
        let today = d(2026, 5, 1);
        // Same ambitious profile but only two years at the club — far too
        // freshly settled to be restless yet.
        let mut p = build(28, 17.0, 12.0, 8.0, 12.0, 1, 150, 6000, 2 * 365, today);
        p.happiness.factors.ambition_fit = 2.0;
        let ctx = TransferDesireContext {
            country_code: "es",
            player_nationality_continent_id: Some(1),
            ..Default::default()
        };
        p.process_transfer_desire(today, &ctx);
        assert!(
            !p.transfer_request_reasons
                .contains(&TransferRequestReason::NewChallenge),
            "a player only two years in isn't itching for a move"
        );
    }

    #[test]
    fn req_clears_a_month_after_all_reasons_resolved() {
        let today = d(2026, 5, 1);
        let mut p = build(28, 14.0, 12.0, 10.0, 12.0, 30, 130, 5000, 200, today);
        // Unhappy well past the six-month listing gate so LongUnhappiness is
        // the single active reason driving the request.
        p.statuses.add(
            today
                .checked_sub_signed(chrono::Duration::days(200))
                .unwrap(),
            PlayerStatusType::Unh,
        );
        let ctx = TransferDesireContext {
            country_code: "es",
            player_nationality_continent_id: Some(1),
            ..Default::default()
        };
        let next_day = for_a_fortnight(&mut p, today, &ctx);
        assert!(p.statuses.has(PlayerStatusType::Req));

        // Unh status removed — no other reason active.
        p.statuses.remove(PlayerStatusType::Unh);
        p.process_transfer_desire(next_day, &ctx);
        assert!(
            p.statuses.has(PlayerStatusType::Req),
            "a bad morning does not take a request back, nor does a good one"
        );
        assert!(
            !p.transfer_request_reasons.is_empty(),
            "it keeps saying why"
        );

        p.process_transfer_desire(next_day + chrono::Duration::days(30), &ctx);
        assert!(!p.statuses.has(PlayerStatusType::Req));
        assert!(p.transfer_request_reasons.is_empty());
    }

    // ── Item 5: European vs Libertadores priority ───────────────

    #[test]
    fn priority_picks_libertadores_for_sa_at_asian_club() {
        let today = d(2026, 5, 1);
        let p = build(24, 14.0, 12.0, 10.0, 12.0, 30, 130, 5000, 60, today);
        let ctx = TransferDesireContext {
            club_continent_id: 4,                     // Asia
            player_nationality_continent_id: Some(3), // South America
            ..Default::default()
        };
        let kind = p.primary_career_desire(today, &ctx);
        assert_eq!(kind, Some(CareerDesireKind::CopaLibertadoresAmbition));
    }

    #[test]
    fn priority_picks_european_for_elite_young_sa_in_europe() {
        let today = d(2026, 5, 1);
        let p = build(23, 16.0, 12.0, 10.0, 12.0, 30, 150, 7000, 60, today);
        let ctx = TransferDesireContext {
            club_continent_id: 1,                     // Europe
            player_nationality_continent_id: Some(3), // South America
            ..Default::default()
        };
        let kind = p.primary_career_desire(today, &ctx);
        assert_eq!(kind, Some(CareerDesireKind::EuropeanCompetitionAmbition));
    }

    // ── Item 6: Continental path heuristic ──────────────────────

    /// Access context that isolates the season-position fallback:
    /// `club_continent_id == 0` keeps the elite-European floors inert and
    /// the live continental-cup fields default to unknown.
    fn position_access(
        main_league_tier: u8,
        league_reputation: u16,
        league_position: u8,
        league_size: u8,
        season_progress: f32,
    ) -> ContinentalAccessContext {
        ContinentalAccessContext {
            main_league_tier,
            league_reputation,
            league_position,
            league_size,
            season_progress,
            club_continent_id: 0,
            ..Default::default()
        }
    }

    #[test]
    fn continental_path_heuristic_pre_quarter_season_uses_rep() {
        let access = position_access(1, 8000, 12, 20, 0.10);
        assert!(
            ContinentalPathHeuristic::from_access(&access).is_on_path(&access),
            "high-rep tier-1 club is presumed on path before 25% season"
        );
    }

    #[test]
    fn continental_path_heuristic_position_load_bearing_post_quarter() {
        let access = position_access(1, 9000, 12, 20, 0.50);
        assert!(
            !ContinentalPathHeuristic::from_access(&access).is_on_path(&access),
            "12th-place team is no longer on the path past quarter season"
        );
    }

    #[test]
    fn continental_path_heuristic_low_rep_league_never_on_path() {
        let access = position_access(1, 3500, 1, 20, 0.80);
        assert!(!ContinentalPathHeuristic::from_access(&access).is_on_path(&access));
    }

    // ── Elite-club continental-access floors (Mbappe-at-Real-Madrid) ──

    /// Mirror of `from_global`'s wiring for tests: compute the path hint
    /// from a [`ContinentalAccessContext`] and project it onto a
    /// [`TransferDesireContext`] the desire detector reads.
    fn desire_ctx_from_access(
        access: &ContinentalAccessContext,
        player_continent: u32,
    ) -> TransferDesireContext<'static> {
        let hint = ContinentalPathHeuristic::from_access(access).is_on_path(access);
        TransferDesireContext {
            country_code: "gb",
            club_continent_id: access.club_continent_id,
            player_nationality_continent_id: Some(player_continent),
            league_reputation: access.league_reputation,
            club_reputation: access.club_reputation,
            league_position: access.league_position,
            league_size: access.league_size,
            season_progress: access.season_progress,
            main_league_tier: access.main_league_tier,
            has_continental_path_hint: hint,
            continental_path_known_absent: access.path_known_absent(),
            ..Default::default()
        }
    }

    #[test]
    fn mbappe_at_real_madrid_never_wants_european_football() {
        // Super-elite European club. Reputation alone clears the path —
        // even with no league-table data (position 0) or a poor table
        // position (6th), the mood must stay silent.
        let today = d(2026, 5, 1);
        for position in [0u8, 6u8] {
            let mut p = build(27, 18.0, 12.0, 10.0, 12.0, 1, 190, 9500, 200, today);
            let access = ContinentalAccessContext {
                club_reputation: 0.95,
                league_reputation: 9000,
                main_league_tier: 1,
                league_position: position,
                league_size: 20,
                season_progress: 0.5,
                club_continent_id: 1, // Europe
                ..Default::default()
            };
            let ctx = desire_ctx_from_access(&access, 1);
            assert!(
                ctx.has_continental_path_hint,
                "super-elite European club must register as on-path (pos {position})"
            );
            let fired = p.detect_continental_competition_desire(today, &ctx);
            assert!(
                !fired,
                "Mbappe at Real Madrid must not want European football (pos {position})"
            );
            assert_eq!(
                count_event(&p, HappinessEventType::WantsEuropeanCompetition),
                0
            );
        }
    }

    #[test]
    fn elite_club_currently_in_champions_league_suppresses_desire() {
        let today = d(2026, 5, 1);
        let mut p = build(27, 18.0, 12.0, 10.0, 12.0, 1, 175, 8500, 200, today);
        let access = ContinentalAccessContext {
            current_continental_competition: Some(ContinentalCompetitionTier::ChampionsLeague),
            // Modest reputation so only the current-participant rule can
            // suppress — proves rule 2 is doing the work.
            club_reputation: 0.6,
            league_reputation: 9000,
            main_league_tier: 1,
            league_position: 8,
            league_size: 20,
            season_progress: 0.5,
            club_continent_id: 1,
            ..Default::default()
        };
        let ctx = desire_ctx_from_access(&access, 1);
        assert!(ctx.has_continental_path_hint);
        assert!(!p.detect_continental_competition_desire(today, &ctx));
    }

    #[test]
    fn top_player_at_mid_table_premier_league_club_can_emit() {
        let today = d(2026, 5, 1);
        let mut p = build(27, 17.0, 12.0, 10.0, 12.0, 1, 160, 7000, 200, today);
        let access = ContinentalAccessContext {
            club_reputation: 0.55,
            league_reputation: 9000,
            main_league_tier: 1,
            league_position: 12,
            league_size: 20,
            season_progress: 0.5,
            club_continent_id: 1,
            ..Default::default()
        };
        let ctx = desire_ctx_from_access(&access, 1);
        assert!(
            !ctx.has_continental_path_hint,
            "12th of a high-rep league mid-season is not on the path"
        );
        assert!(
            p.detect_continental_competition_desire(today, &ctx),
            "ambitious top player at a mid-table club should be able to want Europe"
        );
    }

    #[test]
    fn elite_club_with_continental_ban_may_emit() {
        // A banned elite club genuinely can't offer Europe this season,
        // so its star's ambition frustration is legitimate. The ban must
        // override the elite-reputation shortcut in the path hint, and the
        // detector's own elite-rep suppression must not re-block it.
        let today = d(2026, 5, 1);
        let mut p = build(27, 18.0, 12.0, 10.0, 12.0, 1, 185, 9000, 200, today);
        let access = ContinentalAccessContext {
            club_reputation: 0.90,
            league_reputation: 9000,
            main_league_tier: 1,
            league_position: 9, // outside qualification
            league_size: 20,
            season_progress: 0.5,
            club_continent_id: 1,
            continental_ban: true,
            ..Default::default()
        };
        let ctx = desire_ctx_from_access(&access, 1);
        assert!(
            !ctx.has_continental_path_hint,
            "a continental ban must keep the club off the path"
        );
        assert!(
            p.detect_continental_competition_desire(today, &ctx),
            "a banned elite club's star may still want European football"
        );
    }

    #[test]
    fn unknown_league_table_does_not_emit_for_elite_club() {
        // No league-table data (position 0). An elite club must not be
        // judged "no Europe" on missing data — the reputation floor holds.
        let today = d(2026, 5, 1);
        let mut p = build(27, 18.0, 12.0, 10.0, 12.0, 1, 185, 9000, 200, today);
        let access = ContinentalAccessContext {
            club_reputation: 0.90,
            league_reputation: 9000,
            main_league_tier: 1,
            league_position: 0,
            league_size: 0,
            season_progress: 0.5,
            club_continent_id: 1,
            ..Default::default()
        };
        let ctx = desire_ctx_from_access(&access, 1);
        assert!(
            ctx.has_continental_path_hint,
            "missing table data must not strip an elite club off the path"
        );
        assert!(!p.detect_continental_competition_desire(today, &ctx));
    }

    #[test]
    fn low_reputation_top_flight_club_may_emit() {
        // Top division but a small club not in any continental cup. An
        // ambitious high-level player there can legitimately want Europe.
        let today = d(2026, 5, 1);
        let mut p = build(27, 17.0, 12.0, 10.0, 12.0, 1, 150, 6000, 200, today);
        let access = ContinentalAccessContext {
            club_reputation: 0.35,
            league_reputation: 6500,
            main_league_tier: 1,
            league_position: 9,
            league_size: 20,
            season_progress: 0.5,
            club_continent_id: 1,
            ..Default::default()
        };
        let ctx = desire_ctx_from_access(&access, 1);
        assert!(!ctx.has_continental_path_hint);
        assert!(
            p.detect_continental_competition_desire(today, &ctx),
            "ambitious player at a low-rep top-flight club may want Europe"
        );
    }

    // ── Item 7: Self-amplifying isolation loop fixed ────────────

    #[test]
    fn return_home_companion_does_not_feed_back_into_detector() {
        // Build a fresh player with HEALTHY attributes (adapt 14, prof
        // 14, loyalty 14, in-home-country false but everything else
        // recovered) and inject a single companion FeelingIsolated
        // event with the StillStrugglingToSettle marker. The detector
        // should NOT fire on this configuration — the companion alone
        // is intentionally not enough to tip the score.
        use crate::PersonalAdaptationEventContext;
        use crate::PersonalAdaptationKind;
        let today = d(2026, 5, 1);
        let mut p = build(27, 12.0, 14.0, 14.0, 14.0, 30, 130, 4500, 90, today);
        // Mark player as native English speaker so speaks_local("gb") is true
        // (removes the !speaks_local penalty).
        p.languages.push(PlayerLanguage {
            language: Language::English,
            proficiency: 100,
            is_native: true,
        });
        p.happiness.morale = 60.0;
        p.happiness.factors.club_fit = 0.0;
        // Inject ONE companion FeelingIsolated with the
        // StillStrugglingToSettle marker — exactly what the helper
        // emits on the back of a WantsReturnHome.
        let pactx = PersonalAdaptationEventContext::new(
            PersonalAdaptationKind::StillStrugglingToSettle,
            90,
        );
        let ctx = HappinessEventContext::new(
            HappinessEventCause::AdaptationIsolation,
            HappinessEventSeverity::Moderate,
            HappinessEventScope::DressingRoom,
        )
        .with_personal_adaptation_context(pactx);
        p.happiness
            .add_event_with_context(HappinessEventType::FeelingIsolated, -1.0, None, ctx);
        let signals = AdaptationFailureSignals {
            player_nationality_continent_id: Some(3),
            club_continent_id: 4,
            club_in_home_country: false,
            destination_is_favourite: false,
            same_language_or_nationality_teammates: 1,
            adaptation_score: 60.0,
            club_fit: 0.0,
        };
        // With the companion as the only isolation signal, score is:
        //   different_continent +2.0 (SA vs Asia)
        //   adapt 14 → not low, no point
        // = 2.0; below the 5.0 threshold, so detector does NOT fire.
        let fired = p.process_chronic_adaptation_failure(today, "gb", &signals);
        assert!(
            !fired,
            "companion StillStrugglingToSettle marker must not feed the detector"
        );
    }

    // ── Item 8: Life-simulation desires ─────────────────────────

    #[test]
    fn language_tutor_request_for_struggling_foreign_player() {
        use crate::club::player::model::player::SquadSocialView;
        let today = d(2026, 5, 1);
        let mut p = build(25, 12.0, 10.0, 10.0, 11.0, 30, 130, 5000, 90, today);
        // No local language proficiency. Adapt mid-band — pushes
        // detector into the "wants tutor" range.
        p.squad_social_view = Some(SquadSocialView::default());
        let ctx = TransferDesireContext {
            country_code: "jp",
            player_nationality_continent_id: Some(3),
            club_continent_id: 4,
            ..Default::default()
        };
        p.process_transfer_desire(today, &ctx);
        assert!(
            count_event(&p, HappinessEventType::LifeSimulationDesire) >= 1,
            "expected at least one LifeSimulationDesire event"
        );
    }

    // ── Item 9: Renderer / i18n key consistency ─────────────────

    #[test]
    fn life_simulation_kind_keys_round_trip() {
        // Every kind must yield a distinct, non-empty i18n key. Tests
        // catch typos / merge conflicts in the kind→key match.
        let kinds = [
            LifeSimulationDesireKind::FamilyUnsettledAbroad,
            LifeSimulationDesireKind::PartnerSchoolingConcern,
            LifeSimulationDesireKind::BereavementLeave,
            LifeSimulationDesireKind::FamilyBirthLeave,
            LifeSimulationDesireKind::DivorceImpact,
            LifeSimulationDesireKind::WantsLanguageTutor,
            LifeSimulationDesireKind::WantsMentorSupport,
            LifeSimulationDesireKind::WantsPreferredTacticalRole,
            LifeSimulationDesireKind::WantsLowerPressureClub,
            LifeSimulationDesireKind::WantsReleaseClause,
            LifeSimulationDesireKind::WantsPromiseToSell,
            LifeSimulationDesireKind::WantsLoanNotPermanent,
            LifeSimulationDesireKind::WantsNationalTeamVisibility,
            LifeSimulationDesireKind::WantsLeagueWithNtBias,
            LifeSimulationDesireKind::PrefersCulturalFamiliarity,
            LifeSimulationDesireKind::VeteranHomecomingSeason,
            LifeSimulationDesireKind::ClubLegendRefusesLeave,
            LifeSimulationDesireKind::RefusesRivalMoveDespiteUpgrade,
        ];
        let mut seen = rustc_hash::FxHashSet::default();
        for k in kinds {
            let key = k.as_i18n_key();
            assert!(!key.is_empty());
            assert!(seen.insert(key), "duplicate i18n key {}", key);
        }
    }

    #[test]
    fn opportunity_classifier_emits_evidence_for_european_path() {
        use crate::club::player::events::transfer_social::{
            TransferContinentalPath, TransferInterestSignal,
        };
        let today = d(2026, 5, 1);
        let mut p = build(27, 16.0, 12.0, 10.0, 12.0, 1, 145, 7500, 200, today);
        // Stage WantsEuropeanCompetition so the classifier prefers the
        // continental-path narrative even at modest rep gaps.
        p.happiness
            .add_event(HappinessEventType::WantsEuropeanCompetition, -3.0);
        let sig = TransferInterestSignal {
            interested_club_id: 100,
            interested_league_id: Some(1),
            buyer_rep: 0.85,
            seller_rep: 0.75,
            buyer_league_rep: 9000,
            seller_league_rep: 5000,
            stage: TransferInterestStage::ConcreteInterest,
            source: TransferInterestSource::ConfirmedApproach,
            repeated_attention: false,
            is_rival: false,
            is_home_country: false,
            is_seller_in_home_country: false,
            is_former_club: false,
            buyer_country_id: 10,
            buyer_continent_id: 1,
            buyer_has_continental_path: true,
            buyer_competition_path: Some(TransferContinentalPath::EliteEurope),
        };
        let landed = p.on_transfer_interest_signal(&sig);
        assert!(landed);
        // The classifier-routed event should carry
        // EuropeanCompetitionOpportunity-flavoured evidence on the
        // transfer-interest context payload.
        let mut found = false;
        for ev in &p.happiness.recent_events {
            if let Some(ctx) = ev.context.as_ref()
                && let Some(tic) = ctx.transfer_interest_context.as_ref()
                && tic
                    .evidence
                    .iter()
                    .any(|e| matches!(e, TransferInterestEvidence::EuropeanCompetitionOpportunity))
            {
                found = true;
                break;
            }
        }
        assert!(
            found,
            "expected EuropeanCompetitionOpportunity evidence on the staged event"
        );
    }

    // ── UEFA suspension (Russia) ────────────────────────────────

    #[test]
    fn russian_elite_club_does_not_suppress_european_desire() {
        // Spartak Moscow at elite reputation: pre-suspension the
        // elite-club shortcut would mark it "on path" and suppress the
        // ambition mood. With the country flagged as UEFA-suspended,
        // the shortcut must NOT fire — an ambitious top-tier player
        // there is legitimately frustrated.
        let today = d(2026, 5, 1);
        let mut p = build(26, 17.0, 12.0, 10.0, 12.0, 1, 150, 5500, 60, today);
        let ctx = TransferDesireContext {
            country_code: "ru",
            club_continent_id: 1,
            player_nationality_continent_id: Some(1),
            league_reputation: 7000,
            // Elite reputation that WOULD trip the suppression off-the-bat.
            club_reputation: 0.85,
            main_league_tier: 1,
            // The from_global wiring would set this from the policy;
            // emulate that here.
            country_uefa_suspended: true,
            continental_path_known_absent: true,
            has_continental_path_hint: false,
            ..Default::default()
        };
        let fired = p.detect_continental_competition_desire(today, &ctx);
        assert!(
            fired,
            "ambitious player at UEFA-suspended Russian elite club must voice desire"
        );
        assert_eq!(
            count_event(&p, HappinessEventType::WantsEuropeanCompetition),
            1
        );
    }

    #[test]
    fn uefa_suspension_flows_through_continental_access() {
        // Cross-check: ContinentalAccessContext treats the suspension
        // as a continental ban, so the path heuristic refuses to mark
        // the club as on-path regardless of reputation. Mirrors what
        // `from_global` builds on every weekly tick.
        let access = ContinentalAccessContext {
            club_reputation: 0.90,
            league_reputation: 7000,
            main_league_tier: 1,
            league_position: 1,
            league_size: 16,
            season_progress: 0.5,
            club_continent_id: 1,
            continental_ban: true, // UEFA suspension
            ..Default::default()
        };
        let on_path = ContinentalPathHeuristic::from_access(&access).is_on_path(&access);
        assert!(!on_path, "suspended club must NOT register as on-path");
        assert!(access.path_known_absent());
    }
}
