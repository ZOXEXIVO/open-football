//! Post-match player effects: stats bookkeeping, morale events,
//! reputation update.
//!
//! All cross-cutting effects of "a match happened" live here instead
//! of leaking into the league-result pipeline. Role-transition tracking
//! (the `WonStartingPlace` / `LostStartingPlace` one-shots) is dispatched
//! to [`super::role`]; physical exertion / injury rolls live in
//! [`super::match_exertion`].

use super::scaling::HappinessScaling;
use super::types::{MatchOutcome, MatchParticipation};
use crate::club::mind::organs::memory::{ActorRef, EpisodeKind};
use crate::club::player::ability::ReputationStanding;
use crate::club::player::behaviour_config::HappinessConfig;
use crate::club::player::development::MatchFootball;
use crate::club::player::mind::{CompetitiveMatchRead, CompetitiveMind};
use crate::club::player::player::Player;
use crate::club::player::statistics::AppearanceCompetition;
use crate::{
    HappinessEventCause, HappinessEventContext, HappinessEventEvidence, HappinessEventFollowUp,
    HappinessEventScope, HappinessEventSeverity, HappinessEventType, ManagerCriticismReason,
    ManagerInteractionEventContext, ManagerInteractionTone, ManagerInteractionTopic,
    MatchPerformanceEventContext, MatchPerformanceEvidence, MatchPerformanceKind,
    MatchSelectionContext, MediaFanEventContext, MediaFanEventKind, MediaFanSource,
    PlayerAcceptance, PlayerSquadStatus, PlayerStatistics, SelectionDecisionScope,
    SelectionOmissionReason, SelectionRole, SupportEventContext, SupportSetting, SupportSource,
    SupportTrigger,
};
use crate::{Person, PlayerPositionType, TeamType};
use chrono::NaiveDate;

impl Player {
    /// The rating an ordinary match earns, the rating model's own anchor:
    /// an ordinary match makes nobody more famous.
    const ORDINARY_RATING: f32 = 6.5;
    /// Share of the way back to his standing one competitive match moves
    /// his name: league and cups together close a little over half the gap
    /// in a season.
    const REPUTATION_MEMORY: f32 = 0.02;
    /// How far a friendly carries, against a competitive match.
    const FRIENDLY_REACH: f32 = 0.4;

    /// React to finishing a match: stats bookkeeping, morale events,
    /// reputation update. All cross-cutting effects of "a match happened"
    /// live here instead of leaking into the league-result pipeline.
    pub fn on_match_played(&mut self, o: &MatchOutcome<'_>) {
        // The team the player physically turns out for in his career
        // history: his active (non-departed) current-season spell. A
        // league appearance for any OTHER team of the same club — a
        // reserve pulled up to the main XI, or a senior fielded for the
        // "2" side — is a borrowed appearance and books into a per-team
        // secondary bucket so it shows as its own history row instead of
        // folding under this spell. Empty when there is no active spell
        // (freshly built player) — the appearance then books to the home
        // bucket as before.
        // Match-stat routing keys off the FIRST active (non-departed)
        // current-season spell — a second active spell would divert this
        // club's league games into a secondary bucket (or the wrong row).
        // Every inter-spell event is meant to leave exactly one active spell;
        // guard that invariant here where a violation actually corrupts data.
        debug_assert!(
            self.statistics_history.active_current_count() <= 1,
            "player {} has >1 active current-season spell — match stats will misroute",
            self.id
        );
        let home_slug = self
            .statistics_history
            .current
            .iter()
            .find(|e| e.departed_date.is_none())
            .map(|e| e.team_slug.clone())
            .unwrap_or_default();
        if let Some(appearance) = &o.appearance
            && !o.is_friendly
            && !appearance
                .context
                .team_type
                .is_some_and(|team| team.is_youth())
        {
            let comparable = self.appearances_at_standard(&appearance.context);
            self.mind
                .competitive
                .selected(CompetitiveMind::selection_lift(
                    comparable,
                    appearance.starts == Some(1),
                    appearance.minutes,
                ));
        }
        if self.mind.credited_start_run(o) {
            self.remember_match(EpisodeKind::WonStartingPlace, ActorRef::club(o.club_id), o);
        }
        if let Some(slot) = o.slot
            && o.stats.is_rated()
        {
            self.trial_minutes(slot, o.date, o.stats.minutes_played, o.effective_rating);
        }
        self.record_plan_game(o);
        self.record_placement_game(o);
        self.record_match_appearance(o);
        self.record_match_stats(o, &home_slug);
        self.develop_from_match(o);
        // Cup appearances land in the per-competition buckets; rebuild the
        // rolled-up aggregate before the event pass reads it for
        // milestones (first-club goal, appearance / goal milestones, …).
        if o.is_cup {
            self.recompute_cup_statistics();
        }
        self.absorb_match_into_mind(o);
        self.record_match_events(o);
        self.record_match_reputation(o);
        // After the routine post-match bookkeeping, see if this fixture
        // also clears the dedicated "big match" trust bar — derby / cup
        // final / continental knockout starters get the dedicated
        // `TrustedInBigMatch` row on top of the regular debrief.
        self.maybe_emit_big_match_trust(o);
    }

    /// Goals prevented beyond an average keeper's, in a match his side did
    /// not lose, that make a display he remembers as having kept them in it.
    const MATCH_SAVING_XG: f32 = 1.0;
    /// A defeat by this many goals or more is a heavy one — the news desk's
    /// line too.
    const HEAVY_DEFEAT_MARGIN: u8 = 3;

    /// The football of this match reaches his development: its minutes, the
    /// standard it was played at, the slot he filled, and the season he has
    /// had going into it.
    fn develop_from_match(&mut self, o: &MatchOutcome<'_>) {
        self.develop_from_football(
            f32::from(o.stats.minutes_played),
            o.standard_of_football,
            o.slot.unwrap_or_else(|| self.position()),
            o.date,
        );
    }

    pub(crate) fn develop_from_football(
        &mut self,
        minutes: f32,
        standard: f32,
        slot: PlayerPositionType,
        date: NaiveDate,
    ) {
        let mut official = self.statistics.clone();
        official.merge_from(&self.cup_statistics);
        let football = MatchFootball {
            minutes,
            standard,
            slot,
            season_rating: official.average_rating_realistic(self.position().position_group()),
            season_games: official.total_games(),
        };
        self.bank_football(&football, date);
    }

    /// Hand the match to the competitive mind before its episodes are
    /// filed, so the step he took up to play it is staged for them.
    fn absorb_match_into_mind(&mut self, o: &MatchOutcome<'_>) {
        let started = matches!(o.participation, MatchParticipation::Starter);
        let read = CompetitiveMatchRead {
            standard: o.standard_of_football,
            minutes: o.stats.minutes_played as f32,
            competitive: !o.is_friendly,
            clean_sheet_share: if started && o.team_goals_against == 0 {
                CompetitiveMind::defensive_share(self.position().position_group())
            } else {
                0.0
            },
        };
        let pace = CompetitiveMind::settling_pace(
            self.skills.mental.composure,
            self.attributes.adaptability,
        );
        self.mind.competitive.on_match_played(&read, pace);
    }

    /// Named to a squad but never got off the bench. Synthesises a
    /// minimal `MatchSelectionContext` (UnusedSubstitute / BenchBalance)
    /// when the squad selector didn't record a specific omission reason
    /// — the renderer still has scope to say "named to the bench but
    /// never came on" instead of the bare "Dropped from match squad".
    ///
    /// Routes through [`Self::on_match_dropped_with_context`] so every
    /// `MatchDropped` event carries structured selection metadata; the
    /// payload-invariant guard in `add_event_full` keeps that contract
    /// honest under tests.
    pub fn on_match_dropped(&mut self) -> bool {
        let ctx = MatchSelectionContext {
            scope: SelectionDecisionScope::UnusedSubstitute,
            reason: SelectionOmissionReason::BenchBalance,
            comparison: None,
            role: SelectionRole::Other,
            match_importance: 0.5,
            repeated: false,
            is_friendly: false,
            explained_by_coach: false,
        };
        self.on_match_dropped_with_context(ctx)
    }

    /// The club played and he was fit and named nowhere, with nothing
    /// about it worth a line in his diary. The books still move: a zero
    /// start-share sample, and one more official match he was available
    /// for and overlooked.
    pub fn on_match_overlooked(&mut self, is_friendly: bool) -> bool {
        if is_friendly
            || self.player_attributes.is_injured
            || self.player_attributes.is_in_recovery()
        {
            return false;
        }
        const ALPHA: f32 = 0.25;
        self.happiness.starter_ratio *= 1.0 - ALPHA;
        self.happiness.appearances_tracked = self.happiness.appearances_tracked.saturating_add(1);
        if !self.player_attributes.is_injured {
            self.happiness.note_official_non_appearance(true);
        }
        self.evaluate_role_transition(None);
        !self.player_attributes.is_injured
    }

    /// Same as [`Self::on_match_dropped`] but carries the structured
    /// selection-explanation payload built by the squad selector. The
    /// stored event therefore knows the scope (left out / dropped to
    /// bench / unused sub), the dominant football reason, and the
    /// chosen replacement — the player-events renderer turns that into
    /// the "Lost out to Marco Silva because he was sharper" line.
    ///
    /// The starter-ratio bookkeeping is identical to the legacy method
    /// for `UnusedSubstitute` and `DroppedToBench` scopes — both still
    /// represent a missed chance to start. `LeftOutOfMatchdaySquad`
    /// also feeds the same EMA: the player wasn't in the matchday squad
    /// at all, so it's a 0-share appearance just like an unused sub.
    pub fn on_match_dropped_with_context(&mut self, ctx: MatchSelectionContext) -> bool {
        // Post-transfer match-opportunity tracking — a match the club
        // actually played that this player was available for but didn't
        // feature in. Friendlies never count. Neither do matches the
        // player missed through injury / suspension / not-yet-eligible
        // status: those aren't a manager snub and the spec's zero-match
        // invariant must not be tripped by them. Captured before `ctx`
        // is moved into the event payload below.
        let counts_as_opportunity = !ctx.is_friendly
            && !self.player_attributes.is_injured
            && !matches!(ctx.scope, SelectionDecisionScope::UnavailableButNotInjured)
            && !matches!(
                ctx.reason,
                SelectionOmissionReason::ReturningFromInjury
                    | SelectionOmissionReason::FitnessProtection
                    | SelectionOmissionReason::MedicalRecurrenceRisk
                    | SelectionOmissionReason::EligibilityRuleBlock
            );
        let left_out = matches!(ctx.scope, SelectionDecisionScope::LeftOutOfMatchdaySquad);

        let reaction = MatchDropReaction {
            player: self,
            ctx: &ctx,
        };
        let magnitude = reaction.magnitude();
        let severity = HappinessEventSeverity::from_magnitude(magnitude);
        let cause = reaction.cause();
        let follow_up = reaction.follow_up();
        let mut event_ctx =
            HappinessEventContext::new(cause, severity, HappinessEventScope::MatchDay);
        if let Some(fu) = follow_up {
            event_ctx = event_ctx.with_follow_up(fu);
        }
        // Clone before move: the tactical-role / big-match detectors
        // below need the same metadata the renderer just took ownership
        // of, and the borrow checker doesn't let us read after move.
        let snapshot = ctx.clone();
        event_ctx = event_ctx.with_selection_context(ctx);

        self.happiness.add_event_with_context(
            HappinessEventType::MatchDropped,
            magnitude,
            None,
            event_ctx,
        );

        if !counts_as_opportunity {
            return false;
        }
        self.happiness.note_official_non_appearance(left_out);
        let rest = matches!(
            snapshot.reason,
            SelectionOmissionReason::FatigueManagement
                | SelectionOmissionReason::LowMatchImportanceRotation
        ) || snapshot.scope == SelectionDecisionScope::Rested;
        if rest && !snapshot.repeated {
            return true;
        }
        const ALPHA: f32 = 0.25;
        self.happiness.starter_ratio *= 1.0 - ALPHA;
        self.happiness.appearances_tracked = self.happiness.appearances_tracked.saturating_add(1);

        self.evaluate_role_transition(None);

        // Two follow-on emits keyed off the same selection snapshot:
        //
        // * Tactical-role frustration aggregator — a player whose recent
        //   drop history is loaded with "no natural role" / "tactical
        //   mismatch" omissions hears it as a system problem, not a one-
        //   off snub. Gated to `>= 3` recent same-flavour drops by the
        //   helper so casual rotation never trips it.
        // * Big-match bench — derby / cup final / continental knockout
        //   omission of an expected starter. Gated by the helper on
        //   match importance, scope, and protective reasons (rest /
        //   returning from injury are not "benched", they're protected).
        self.maybe_emit_tactical_role_mismatch(&snapshot);
        self.maybe_emit_big_match_bench(&snapshot);
        counts_as_opportunity
    }

    /// Player-level bookkeeping that has to happen *before* the stat
    /// buckets move — the senior-debut probe reads the pre-match
    /// counters. The bucket itself is written by
    /// [`Self::record_match_stats`] through
    /// [`PlayerStatistics::record_match_line`].
    fn record_match_appearance(&mut self, o: &MatchOutcome<'_>) {
        // Senior-debut check runs before the counters bump so "first
        // official appearance" is still readable from the buckets.
        if !o.is_friendly {
            self.observe_pledge_fixture(
                o.team_id,
                o.date,
                matches!(o.participation, MatchParticipation::Starter),
                o.slot,
            );
            if o.appearance.as_ref().is_some_and(|a| {
                a.context.team_type == Some(TeamType::Main)
                    && a.context.national_side.is_none()
                    && a.appearances > 0
            }) {
                self.ambition_appearance(
                    o.club_id,
                    o.date,
                    o.appearance.as_ref().is_some_and(|a| {
                        a.context.competition == Some(AppearanceCompetition::ContinentalCup)
                    }),
                );
            }
            SeniorDebut::observe(self, o.date);
            if o.stats.minutes_played > 0
                && let Some(job) = self.happiness.arrival.as_deref_mut()
            {
                job.returned(o.club_id, o.date);
            }
        }

        // Post-transfer match-opportunity tracking. Only official
        // (competitive) matches count toward the eligible-match
        // denominator behind the playing-time frustration gate — a
        // pre-season friendly run-out tells us nothing about the
        // manager's competitive trust.
        if !o.is_friendly {
            self.happiness
                .note_official_appearance(matches!(o.participation, MatchParticipation::Starter));
            self.happiness.official_minutes_since_join = self
                .happiness
                .official_minutes_since_join
                .saturating_add(o.stats.minutes_played as u32);
        }
    }

    fn record_match_stats(&mut self, o: &MatchOutcome<'_>, home_slug: &str) {
        // Feed the per-player form EMA before we mutate any stat bucket —
        // `effective_rating` is the post-settlement rating already used for
        // season averages and POM selection, so form stays consistent.
        if !o.is_friendly && o.effective_rating >= 1.0 {
            self.load.update_form(o.effective_rating);
        }

        // Read before the mutable bucket borrow opens.
        let is_starter = matches!(o.participation, MatchParticipation::Starter);
        let is_goalkeeper = self.position().is_goalkeeper();
        let development_fixture = o.is_friendly
            && o.appearance
                .as_ref()
                .is_some_and(|a| a.context.youth_league(o.competition_slug));
        if (!o.is_friendly || development_fixture) && self.is_on_loan() {
            let spell = self
                .happiness
                .loan_performance
                .get_or_insert_with(Default::default);
            if development_fixture {
                let youth = &mut spell.development_usage;
                youth.eligible = youth.eligible.saturating_add(1);
                youth.appearances = youth.appearances.saturating_add(1);
                youth.starts = youth.starts.saturating_add(u16::from(is_starter));
                youth.minutes = youth
                    .minutes
                    .saturating_add(u32::from(o.stats.minutes_played));
            }
            spell.standard_minutes += o.standard_of_football * o.stats.minutes_played as f32;
            spell.statistics.record_match_line(
                o.stats,
                o.effective_rating,
                is_starter,
                o.is_motm,
                is_goalkeeper,
                o.team_goals_against,
            );
        }

        // The rating fed to the bucket is the *effective* (post-
        // settlement, post-personality) one so the season average,
        // awards, POTM, scouting observations, form EMA and reputation
        // deltas all read the same number. The raw engine rating stays
        // on `o.stats` for diagnostics / calibration but is no longer
        // the public face of "how the player did" — otherwise a fresh
        // signing could farm a high season average from raw 8s while
        // every downstream consumer of `effective_rating` saw the
        // dampened value, leaving the user staring at two different
        // numbers for the same match.
        let record = |stats: &mut PlayerStatistics| {
            if let Some(evidence) = &o.appearance {
                stats.add_appearance_evidence(evidence.clone());
            }
            stats.record_match_line(
                o.stats,
                o.effective_rating,
                is_starter,
                o.is_motm,
                is_goalkeeper,
                o.team_goals_against,
            );
        };
        if o.is_friendly {
            record(self.friendly_entry_mut(o));
        }
        record(self.match_stats_bucket_mut(o, home_slug));
    }

    /// Lay a match event down in memory alongside the mood event it
    /// already fires.
    ///
    /// Deliberately placed at the *existing* gates rather than given
    /// thresholds of its own. Every one of these moments already has a
    /// condition the happiness layer trusts — man of the match, a red
    /// card, a costly error, a derby — and inventing a second, slightly
    /// different bar for "was it memorable" would be two models of the
    /// same night that could disagree.
    ///
    /// Mood and memory are not the same thing and this is where the
    /// difference shows: the happiness event fades on a cooldown and is
    /// gone in a month, while the episode is encoded against what he
    /// currently *wants* and either consolidates into a conviction or
    /// fades on the forgetting curve. The same night, remembered two
    /// ways.
    fn remember_match(&mut self, kind: EpisodeKind, who: ActorRef, o: &MatchOutcome<'_>) {
        // A friendly is not a memory. Pre-season minutes carry none of
        // the weight the catalog assigns these kinds, and letting them
        // through would evict real nights out of a 32-slot store.
        if o.is_friendly {
            return;
        }
        let club = if o.club_id == 0 {
            None
        } else {
            Some(o.club_id)
        };
        let ctx = self.mind_context(o.date, club);
        self.mind.remember(kind, who, &ctx);
    }

    /// The supporters or the press, as an actor, when the club is known.
    /// `ActorRef::NONE` otherwise — a memory about nobody is still a
    /// memory, but it must not be filed against club zero.
    fn crowd(o: &MatchOutcome<'_>) -> ActorRef {
        if o.club_id == 0 {
            ActorRef::NONE
        } else {
            ActorRef::fans(o.club_id)
        }
    }

    fn record_match_events(&mut self, o: &MatchOutcome<'_>) {
        if !o.is_friendly {
            // Rolling starter-share tracking — drives the WonStartingPlace /
            // LostStartingPlace one-shot transitions. Only competitive
            // matches count: pre-season minutes don't tell us anything
            // about the manager's matchday trust.
            self.update_role_state(o);
        }

        if o.is_motm {
            self.happiness
                .add_event_default(HappinessEventType::PlayerOfTheMatch);
            self.remember_match(EpisodeKind::ManOfTheMatch, ActorRef::NONE, o);
        }

        // Friendlies don't generate the rest of the football-life events —
        // pre-season form, suspensions, derby narratives don't apply.
        if o.is_friendly {
            return;
        }

        self.record_competitive_milestones(o);
        self.record_red_card_fallout(o);
        self.record_performance_memories(o);
        self.record_first_club_goal(o);
        self.record_scored_against_former_club(o);
        self.record_substitute_impact(o);
        self.record_clean_sheet_pride(o);
        self.record_rating_debrief(o);
        self.record_fan_and_media_reactions(o);
        self.record_derby_outcome(o);
    }

    fn record_competitive_milestones(&mut self, o: &MatchOutcome<'_>) {
        // Senior debut, drought tracking, milestones — derived purely
        // from the post-match competitive totals so we don't add a
        // per-match history Vec. Cooldowns gate against duplicate fires
        // when the simulator re-enters this path on the same day.
        self.record_senior_debut(o);
        self.record_drought_signals(o);
        self.record_milestones(o);
        self.record_hat_tricks(o);
        self.record_fans_chant_and_media_pressure(o);
        self.record_leadership_emergence(o);
    }

    fn record_red_card_fallout(&mut self, o: &MatchOutcome<'_>) {
        // Sent off — embarrassing, plus the suspension fallout. Flat hit.
        if o.stats.red_cards > 0 {
            let mp = MatchPerfContextBuilder::costly_error(self, o);
            let happiness_ctx = HappinessEventContext::new(
                HappinessEventCause::PoorFormPressure,
                HappinessEventSeverity::Serious,
                HappinessEventScope::MatchDay,
            )
            .with_match_performance_context(mp);
            let mag = HappinessConfig::default()
                .catalog
                .magnitude(HappinessEventType::RedCardFallout);
            self.happiness.add_event_with_context(
                HappinessEventType::RedCardFallout,
                mag,
                None,
                happiness_ctx,
            );
            self.remember_match(EpisodeKind::SentOff, ActorRef::NONE, o);
        }
    }

    fn record_performance_memories(&mut self, o: &MatchOutcome<'_>) {
        // What the match itself says about him. A costly error is a goal
        // his own failure gave away — an error that led to one, a flapped
        // cross, an own goal — never a low rating with the defence to blame.
        if o.stats.errors_leading_to_goal > 0
            || o.stats.zone_stats.gk_failed_claims_to_goal > 0
            || o.stats.own_goals > 0
        {
            self.remember_match(EpisodeKind::CostlyError, ActorRef::NONE, o);
        }
        // A penalty he did not score in a tie his side did not win — in play
        // or in the shoot-out that settled it.
        if o.penalties_missed > 0 && !o.won_tie {
            self.remember_match(EpisodeKind::MissedDecisivePenalty, ActorRef::NONE, o);
        }
        if o.team_goals_against >= o.team_goals_for.saturating_add(Self::HEAVY_DEFEAT_MARGIN) {
            self.remember_match(EpisodeKind::HeavyDefeat, ActorRef::NONE, o);
        }
        if o.penalties_saved > 0 {
            self.remember_match(EpisodeKind::PenaltySaved, ActorRef::NONE, o);
        }
        if self.position().is_goalkeeper()
            && !o.team_lost
            && o.stats.xg_prevented >= Self::MATCH_SAVING_XG
        {
            self.remember_match(EpisodeKind::MatchSavingDisplay, ActorRef::NONE, o);
        }
    }

    fn record_first_club_goal(&mut self, o: &MatchOutcome<'_>) {
        // First competitive goal for this club. Read against everything
        // he has done for the club across every spell there — frozen
        // seasons, this season's closed spells and the live buckets — so
        // it fires once per tenure. The live season counters alone
        // cannot say this: `on_season_end` drains them every summer, and
        // a "running total equals this match's goals" test fired again
        // on the first scoring match of every season once the cooldown
        // had lapsed. The cooldown stays only as the re-entry guard the
        // other milestones use.
        if o.stats.goals > 0 {
            let for_the_club = self.club_tally();
            if for_the_club.goals == u32::from(o.stats.goals)
                && !self
                    .happiness
                    .has_recent_event(&HappinessEventType::FirstClubGoal, 300)
            {
                let mp = MatchPerfContextBuilder::standout(
                    self,
                    o,
                    MatchPerformanceKind::FirstClubGoalMoment,
                );
                let happiness_ctx = HappinessEventContext::new(
                    HappinessEventCause::Other,
                    HappinessEventSeverity::Major,
                    HappinessEventScope::MatchDay,
                )
                .with_match_performance_context(mp);
                let mag = HappinessConfig::default()
                    .catalog
                    .magnitude(HappinessEventType::FirstClubGoal);
                self.happiness.add_event_with_context(
                    HappinessEventType::FirstClubGoal,
                    mag,
                    None,
                    happiness_ctx,
                );
                self.remember_match(EpisodeKind::FirstGoalForClub, ActorRef::NONE, o);
            }
        }
    }

    fn record_scored_against_former_club(&mut self, o: &MatchOutcome<'_>) {
        // Scored against the club that sold him — one of football's
        // permanent story beats. Competitive matches only; keyed on the
        // opponent CLUB id against `sold_from` (the selling club), which
        // the result pipeline resolves from the opponent team.
        if o.stats.goals > 0 && !o.is_friendly {
            let former_club_opponent = match (o.opponent_club_id, self.sold_from.as_ref()) {
                (Some(opponent), Some((sold_from_club, _))) => opponent == *sold_from_club,
                _ => false,
            };
            if former_club_opponent {
                let mag = HappinessConfig::default()
                    .catalog
                    .magnitude(HappinessEventType::ScoredAgainstFormerClub);
                self.happiness.add_event_with_cooldown(
                    HappinessEventType::ScoredAgainstFormerClub,
                    mag,
                    60,
                );
            }
        }
    }

    fn record_substitute_impact(&mut self, o: &MatchOutcome<'_>) {
        // Substitute impact: came on and made it count. Skip if already
        // tagged POM — no point double-firing for the same standout shift.
        if !o.is_motm
            && o.participation == MatchParticipation::Substitute
            && (o.stats.goals > 0 || o.stats.assists > 0 || o.effective_rating >= 7.3)
        {
            let mp = MatchPerfContextBuilder::standout(
                self,
                o,
                MatchPerformanceKind::ChangedGameFromBench,
            );
            let happiness_ctx = HappinessEventContext::new(
                HappinessEventCause::Other,
                HappinessEventSeverity::Moderate,
                HappinessEventScope::MatchDay,
            )
            .with_match_performance_context(mp);
            let mag = HappinessConfig::default()
                .catalog
                .magnitude(HappinessEventType::SubstituteImpact);
            self.happiness.add_event_with_context(
                HappinessEventType::SubstituteImpact,
                mag,
                None,
                happiness_ctx,
            );
        }
    }

    fn record_clean_sheet_pride(&mut self, o: &MatchOutcome<'_>) {
        // Clean sheet pride for goalkeepers and defenders — both roles
        // genuinely care about a shutout. Starters get the full event;
        // unused subs aren't on the field but still share the team result
        // (skipped here — they don't even hit `record_match_events`).
        if o.team_goals_against == 0
            && (self.position().is_goalkeeper() || self.position().is_defender())
        {
            let mp = MatchPerfContextBuilder::standout(
                self,
                o,
                MatchPerformanceKind::DefensiveLeaderPerformance,
            );
            let happiness_ctx = HappinessEventContext::new(
                HappinessEventCause::Other,
                HappinessEventSeverity::Minor,
                HappinessEventScope::MatchDay,
            )
            .with_match_performance_context(mp);
            let mag = HappinessConfig::default()
                .catalog
                .magnitude(HappinessEventType::CleanSheetPride);
            self.happiness.add_event_with_context(
                HappinessEventType::CleanSheetPride,
                mag,
                None,
                happiness_ctx,
            );
        }
    }

    fn record_rating_debrief(&mut self, o: &MatchOutcome<'_>) {
        if !o.stats.is_rated() {
            return;
        }
        if o.effective_rating < 5.5 {
            self.record_costly_mistake(o);
        } else if o.effective_rating < 6.3 {
            self.record_manager_criticism(o);
        } else if o.effective_rating >= 7.5 {
            self.record_manager_encouragement(o);
        }
    }

    fn record_costly_mistake(&mut self, o: &MatchOutcome<'_>) {
        let extra = (5.5 - o.effective_rating).clamp(0.0, 2.0);
        let mp = MatchPerfContextBuilder::costly_error(self, o);
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::PoorFormPressure,
            HappinessEventSeverity::from_magnitude(2.0 + extra),
            HappinessEventScope::MatchDay,
        )
        .with_match_performance_context(mp);
        self.happiness.add_event_with_context(
            HappinessEventType::CostlyMistake,
            -(2.0 + extra),
            None,
            happiness_ctx,
        );
    }

    fn record_manager_criticism(&mut self, o: &MatchOutcome<'_>) {
        let mag = -(2.0 + (6.3 - o.effective_rating).clamp(0.0, 0.8));
        let recent_mgr_criticism = self
            .happiness
            .recent_events
            .iter()
            .any(|e| e.event_type == HappinessEventType::ManagerCriticism && e.days_ago <= 30);
        // Concrete football reason picked from the post-match
        // outcome. Computed independently of whether earlier
        // criticism is on file — the reason is the stable
        // identity the cooldown gate keys on, while
        // `recent_mgr_criticism` only escalates tone /
        // follow-up below. Conflating "repeated incident" into
        // the reason itself would silently bypass the
        // reason-aware cooldown the next match (a new reason
        // would appear to fire from the gate's perspective).
        let reason = if o.stats.red_cards > 0 {
            ManagerCriticismReason::PublicComplaint
        } else if self.skills.mental.work_rate <= 8.0 {
            ManagerCriticismReason::PoorPressing
        } else if self.skills.mental.teamwork <= 8.0 {
            ManagerCriticismReason::MissedAssignment
        } else if self.attributes.professionalism <= 8.0 {
            ManagerCriticismReason::PoorBodyLanguage
        } else {
            ManagerCriticismReason::IgnoredTacticalInstruction
        };
        let topic = match reason {
            ManagerCriticismReason::PoorBodyLanguage => ManagerInteractionTopic::Attitude,
            ManagerCriticismReason::IgnoredTacticalInstruction
            | ManagerCriticismReason::MissedAssignment
            | ManagerCriticismReason::PoorPressing => ManagerInteractionTopic::Tactical,
            ManagerCriticismReason::PublicComplaint => ManagerInteractionTopic::Discipline,
            _ => ManagerInteractionTopic::Performance,
        };
        let tone = if recent_mgr_criticism {
            ManagerInteractionTone::Stern
        } else {
            ManagerInteractionTone::Honest
        };
        let acceptance = if self.skills.mental.determination >= 15.0 {
            PlayerAcceptance::Motivated
        } else if self.attributes.professionalism <= 8.0 {
            PlayerAcceptance::Resented
        } else {
            PlayerAcceptance::Discouraged
        };
        let mctx = ManagerInteractionEventContext::new(topic, tone, acceptance)
            .with_criticism_reason(reason)
            .with_match_rating(o.effective_rating)
            .with_repeated_recently(recent_mgr_criticism);
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::PoorFormPressure,
            HappinessEventSeverity::from_magnitude(mag),
            HappinessEventScope::MatchDay,
        )
        .with_manager_interaction_context(mctx)
        .with_follow_up(if recent_mgr_criticism {
            HappinessEventFollowUp::DressingRoomDamageRisk
        } else {
            HappinessEventFollowUp::ManagerInterventionRisk
        });
        // Reason-aware 14-day cooldown — only the SAME criticism
        // reason inside the window is throttled. A poor-form
        // stretch that earned a "PoorPressing" row will let a
        // subsequent red-card "PublicComplaint" through, since
        // they're materially different manager talks. The
        // suppressed magnitude still wears the player down via
        // a durable hidden form-pressure accumulator (read in
        // `recalculate_morale`); we don't push to
        // `adjust_morale` directly because the next weekly
        // recalculation rebuilds morale from factors + events
        // and would silently drop a transient nudge.
        let blocked_by_reason = self
            .happiness
            .has_recent_manager_criticism_with_reason(reason, 14);
        let emitted = if blocked_by_reason {
            false
        } else {
            self.happiness.add_event_with_context(
                HappinessEventType::ManagerCriticism,
                mag,
                None,
                happiness_ctx,
            );
            true
        };
        if !emitted {
            self.happiness.accumulate_hidden_form_pressure(mag);
        }
    }

    fn record_manager_encouragement(&mut self, o: &MatchOutcome<'_>) {
        let mag = 1.5 + (o.effective_rating - 7.5).clamp(0.0, 2.5);
        let event_ctx = MatchSupportContextBuilder::manager_encouragement(self, o, mag);
        self.happiness.add_event_with_context_and_cooldown(
            HappinessEventType::ManagerEncouragement,
            mag,
            None,
            event_ctx,
            14,
        );
    }

    fn record_fan_and_media_reactions(&mut self, o: &MatchOutcome<'_>) {
        let cfg = HappinessConfig::default();
        let had_contribution = o.stats.goals > 0 || o.stats.assists > 0;
        self.record_decisive_goal(o, &cfg, had_contribution);
        self.record_fan_praise(o, &cfg, had_contribution);
        self.record_fan_criticism(o, &cfg);
        self.record_media_praise(o, &cfg);
    }

    fn record_decisive_goal(
        &mut self,
        o: &MatchOutcome<'_>,
        cfg: &HappinessConfig,
        had_contribution: bool,
    ) {
        // DecisiveGoal — scored or assisted in a single-goal team win.
        // Captures the late winner / only-goal-of-the-game moment without
        // needing minute-of-goal data. Cooldown 14d so a hot scoring run
        // still feels punctuated rather than fired every weekend.
        if had_contribution && o.team_won && o.goal_margin() == 1 {
            let pressure_mul = HappinessScaling::pressure_amplifier(
                self.attributes.important_matches,
                self.attributes.pressure,
            );
            let scene_mul = if o.is_cup || o.is_derby { 1.25 } else { 1.0 };
            let rep_mul =
                HappinessScaling::reputation_amplifier(self.player_attributes.current_reputation);
            let mag = cfg.catalog.decisive_goal * pressure_mul * scene_mul * rep_mul;
            self.happiness
                .add_event_with_cooldown(HappinessEventType::DecisiveGoal, mag, 14);
            self.remember_match(EpisodeKind::DecisiveGoal, ActorRef::NONE, o);
        }
    }

    fn record_fan_praise(
        &mut self,
        o: &MatchOutcome<'_>,
        cfg: &HappinessConfig,
        had_contribution: bool,
    ) {
        // FanPraise — supporters latch onto a stand-out display. Triggered
        // by POM, an excellent rating, or a goal/assist contribution in a
        // win. Reputation-amplified so high-profile players feel it more.
        let fan_praise_trigger =
            o.is_motm || o.effective_rating >= 8.0 || (o.team_won && had_contribution);
        if fan_praise_trigger {
            self.remember_match(EpisodeKind::FansAdoration, Self::crowd(o), o);
            let rep_mul =
                HappinessScaling::reputation_amplifier(self.player_attributes.current_reputation);
            let scene_mul = if o.is_cup || o.is_derby { 1.2 } else { 1.0 };
            let mag = cfg.catalog.fan_praise * rep_mul * scene_mul;
            let event_ctx = MatchSupportContextBuilder::fan_praise(self, o, had_contribution, mag);
            self.happiness.add_event_with_context_and_cooldown(
                HappinessEventType::FanPraise,
                mag,
                None,
                event_ctx,
                21,
            );
        }
    }

    fn record_fan_criticism(&mut self, o: &MatchOutcome<'_>, cfg: &HappinessConfig) {
        // FanCriticism — fans turn on a poor display, especially in
        // defeat or after a red card. Amplified by controversy/low
        // temperament; dampened by professionalism (settles ego).
        let fan_criticism_trigger = o.stats.red_cards > 0
            || (o.stats.is_rated()
                && (o.effective_rating < 5.7 || (o.team_lost && o.effective_rating < 6.2)));
        if fan_criticism_trigger {
            self.remember_match(EpisodeKind::FansHostility, Self::crowd(o), o);
            let rep_mul =
                HappinessScaling::reputation_amplifier(self.player_attributes.current_reputation);
            let provoke_mul = HappinessScaling::criticism_amplifier(
                self.attributes.controversy,
                self.attributes.temperament,
            );
            let prof_dampen = HappinessScaling::criticism_dampener(self.attributes.professionalism);
            let mag = cfg.catalog.fan_criticism * rep_mul * provoke_mul * prof_dampen;
            let mfctx = MediaFanEventContext::new(
                MediaFanEventKind::AwayFansHostile,
                MediaFanSource::HomeSupporters,
            )
            .with_form_trigger();
            let happiness_ctx = HappinessEventContext::new(
                HappinessEventCause::PoorFormPressure,
                HappinessEventSeverity::from_magnitude(mag),
                HappinessEventScope::Media,
            )
            .with_media_fan_context(mfctx);
            self.happiness.add_event_with_context_and_cooldown(
                HappinessEventType::FanCriticism,
                mag,
                None,
                happiness_ctx,
                21,
            );
        }
    }

    fn record_media_praise(&mut self, o: &MatchOutcome<'_>, cfg: &HappinessConfig) {
        // MediaPraise — strictly rarer than fan reaction; only fires for
        // a genuinely elite shift or a story-defining moment. Cooldown
        // 30d so press inches don't pile up week after week.
        let exceptional_gk_shutout = self.position().is_goalkeeper()
            && o.team_goals_against == 0
            && (o.is_cup || o.is_derby)
            && matches!(o.participation, MatchParticipation::Starter);
        let media_praise_trigger = o.effective_rating >= 8.3
            || (o.is_motm && (o.is_cup || o.is_derby))
            || exceptional_gk_shutout;
        if media_praise_trigger {
            self.remember_match(EpisodeKind::MediaPraise, ActorRef::NONE, o);
            let rep_mul =
                HappinessScaling::reputation_amplifier(self.player_attributes.current_reputation);
            let mag = cfg.catalog.media_praise * rep_mul;
            let mfctx = MediaFanEventContext::new(
                MediaFanEventKind::MediaNarrativeChanged,
                MediaFanSource::NationalPress,
            )
            .with_big_match_trigger();
            let happiness_ctx = HappinessEventContext::new(
                HappinessEventCause::Other,
                HappinessEventSeverity::from_magnitude(mag),
                HappinessEventScope::Media,
            )
            .with_media_fan_context(mfctx);
            self.happiness.add_event_with_context_and_cooldown(
                HappinessEventType::MediaPraise,
                mag,
                None,
                happiness_ctx,
                30,
            );
        }
    }

    fn record_derby_outcome(&mut self, o: &MatchOutcome<'_>) {
        let cfg = HappinessConfig::default();
        // Derby outcome — proper rivalry-day events instead of recycled
        // manager talks. DerbyHero is reserved for standout performers
        // (scored, assisted, POM, ≥7.5 rating, or GK/DEF clean sheet
        // ≥7.2). Ordinary squad members on the winning side get the
        // squad-wide DerbyWin instead, so the event log doesn't claim
        // every fullback was the hero of the match.
        if o.is_derby {
            if o.team_won {
                let is_back_line = self.position().is_goalkeeper() || self.position().is_defender();
                let standout = o.stats.goals > 0
                    || o.stats.assists > 0
                    || o.is_motm
                    || o.effective_rating >= 7.5
                    || (is_back_line && o.team_goals_against == 0 && o.effective_rating >= 7.2);
                if standout {
                    let bonus = if o.stats.goals > 0 || o.is_motm {
                        2.0
                    } else if o.effective_rating >= 7.5 {
                        1.0
                    } else {
                        0.0
                    };
                    self.happiness.add_event(
                        HappinessEventType::DerbyHero,
                        cfg.catalog.derby_hero + bonus,
                    );
                } else {
                    self.happiness
                        .add_event_default(HappinessEventType::DerbyWin);
                }
                // Both branches are the same night to him — the catalog
                // already prices a derby win, and standing out in one is
                // a mood bonus rather than a different memory.
                self.remember_match(EpisodeKind::DerbyWin, Self::crowd(o), o);
            } else if o.team_lost {
                // Squad-wide base hit, with extra for poor performers /
                // red cards. Base around -3 (catalog), extra up to -3.0
                // for a red-card collapse, capped to keep magnitudes sane.
                let mut extra = 0.0f32;
                if o.stats.is_rated() && o.effective_rating < 6.0 {
                    extra += (6.0 - o.effective_rating).clamp(0.0, 1.0) * 1.5;
                }
                if o.stats.red_cards > 0 {
                    extra += 1.5;
                }
                let extra = extra.clamp(0.0, 3.0);
                self.happiness.add_event(
                    HappinessEventType::DerbyDefeat,
                    cfg.catalog.derby_defeat - extra,
                );
                self.remember_match(EpisodeKind::DerbyDefeat, Self::crowd(o), o);
            }
        }
    }

    fn record_senior_debut(&mut self, o: &MatchOutcome<'_>) {
        if self.made_senior_debut
            || o.appearance.as_ref().is_some_and(|a| {
                a.context.national_side.is_some()
                    || a.context.team_type != Some(TeamType::Main)
                    || a.appearances == 0
            })
        {
            return;
        }
        // Friendlies return earlier in `record_match_events`, so reaching here
        // with the latch unset IS this player's first senior competitive
        // appearance. Latch it permanently — `self.statistics` /
        // `self.cup_statistics` are wiped at every season / transfer boundary,
        // so the old `apps == 1` check re-fired this milestone on the opening
        // match of every season (the 3650-day cooldown couldn't stop it:
        // `recent_events` is pruned after 365 days, so the original event was
        // long gone by the time the next season started).
        self.made_senior_debut = true;
        self.mind.career.anchors.debuted(o.club_id, o.date);
        self.happiness
            .add_event_default(HappinessEventType::SeniorDebut);
        self.remember_match(EpisodeKind::SeniorDebut, ActorRef::NONE, o);
    }

    /// Track competitive scoring drought for forwards/midfielders. Updates
    /// the per-player `apps_since_last_competitive_goal` counter and
    /// emits at most one drought-related event per match (mutually
    /// exclusive — a goal that ends a drought never co-fires the
    /// concern).
    fn record_drought_signals(&mut self, o: &MatchOutcome<'_>) {
        let pos = self.position();
        let is_attacker = pos.is_forward() || pos.is_midfielder();
        if !is_attacker {
            return;
        }

        let drought_apps = self.happiness.apps_since_last_competitive_goal;
        if o.stats.goals > 0 {
            if drought_apps >= 8 {
                let extra = (((drought_apps as i32 - 8) as f32) * 0.25).clamp(0.0, 3.0);
                let mag = 3.5 + extra;
                self.happiness.add_event_with_cooldown(
                    HappinessEventType::GoalDroughtEnded,
                    mag,
                    21,
                );
            }
            self.happiness.apps_since_last_competitive_goal = 0;
        } else {
            self.happiness.apps_since_last_competitive_goal = self
                .happiness
                .apps_since_last_competitive_goal
                .saturating_add(1);
            // ScoringDroughtConcern is forward-only: midfielder drought
            // is real but doesn't carry the "what's wrong with our striker"
            // narrative.
            if pos.is_forward()
                && self.happiness.apps_since_last_competitive_goal >= 6
                && o.stats.is_rated()
                && o.effective_rating < 6.8
            {
                let cfg = HappinessConfig::default();
                let prof_dampen =
                    HappinessScaling::criticism_dampener(self.attributes.professionalism);
                let amb_amp = HappinessScaling::ambition_amplifier(self.attributes.ambition);
                let mag = cfg.catalog.scoring_drought_concern * prof_dampen * amb_amp;
                self.happiness.add_event_with_cooldown(
                    HappinessEventType::ScoringDroughtConcern,
                    mag,
                    30,
                );
            }
        }
    }

    /// Single-fire milestone events when career totals cross fixed
    /// thresholds in this match. Stats have already been updated, so the
    /// crossing is detected by inspecting the total after against the
    /// per-match contribution.
    ///
    /// The career, not the season. The live counters are drained into
    /// his history every summer, so a ladder read off them could only
    /// ever see a fifty-game *season* — and the 250 rung, never.
    fn record_milestones(&mut self, o: &MatchOutcome<'_>) {
        let career = self.career_tally();
        let games_after = career.apps;
        // Apps ladder: this match contributed exactly +1 appearance.
        for &(threshold, mul) in &[
            (50u32, 0.8f32),
            (100, 1.0),
            (250, 1.25),
            (500, 1.6),
            (750, 2.0),
        ] {
            if games_after == threshold {
                let cfg = HappinessConfig::default();
                let mag = cfg.catalog.appearance_milestone * mul;
                self.happiness.add_event_with_cooldown(
                    HappinessEventType::AppearanceMilestone,
                    mag,
                    365,
                );
            }
        }

        let goals_after = career.goals;
        let goals_before = goals_after.saturating_sub(u32::from(o.stats.goals));
        for &(threshold, mul) in &[
            (25u32, 0.8f32),
            (50, 1.0),
            (100, 1.25),
            (200, 1.6),
            (400, 2.0),
        ] {
            if goals_before < threshold && goals_after >= threshold {
                let cfg = HappinessConfig::default();
                let mag = cfg.catalog.goal_milestone * mul;
                self.happiness
                    .add_event_with_cooldown(HappinessEventType::GoalMilestone, mag, 365);
            }
        }

        if self.position().is_goalkeeper()
            && matches!(o.participation, MatchParticipation::Starter)
            && o.team_goals_against == 0
        {
            let cs_after = career.clean_sheets;
            let cs_before = cs_after.saturating_sub(1);
            for &(threshold, mul) in &[(25u32, 0.8f32), (50, 1.0), (100, 1.25), (200, 1.6)] {
                if cs_before < threshold && cs_after >= threshold {
                    let cfg = HappinessConfig::default();
                    let mag = cfg.catalog.clean_sheet_milestone * mul;
                    self.happiness.add_event_with_cooldown(
                        HappinessEventType::CleanSheetMilestone,
                        mag,
                        365,
                    );
                }
            }
        }
    }

    /// Hat-trick and assist hat-trick events. Reputation- and scene-amplified
    /// (cup / derby outings carry more narrative weight). Cooldown 30 days
    /// stops a freak two-hat-trick week from saturating the morale buffer.
    fn record_hat_tricks(&mut self, o: &MatchOutcome<'_>) {
        let cfg = HappinessConfig::default();
        let scene_mul = if o.is_cup || o.is_derby { 1.35 } else { 1.0 };
        let rep_mul =
            HappinessScaling::reputation_amplifier(self.player_attributes.current_reputation);

        if o.stats.goals >= 3 {
            let mag = cfg.catalog.hat_trick * scene_mul * rep_mul;
            self.happiness
                .add_event_with_cooldown(HappinessEventType::HatTrick, mag, 30);
        }
        if o.stats.assists >= 3 {
            let base = cfg.catalog.assist_hat_trick;
            let mag = base * scene_mul * rep_mul;
            self.happiness
                .add_event_with_cooldown(HappinessEventType::AssistHatTrick, mag, 30);
        }
    }

    /// `FansChantPlayerName` — joyous moment after a standout home shift.
    /// `MediaPressureMounting` — high-profile player accumulating poor
    /// performances or a red-card disgrace in a marquee fixture.
    fn record_fans_chant_and_media_pressure(&mut self, o: &MatchOutcome<'_>) {
        let cfg = HappinessConfig::default();
        let rep_mul =
            HappinessScaling::reputation_amplifier(self.player_attributes.current_reputation);
        let scene_mul = if o.is_cup || o.is_derby { 1.35 } else { 1.0 };

        let derby_hero_now = o.is_derby
            && o.team_won
            && (o.stats.goals > 0 || o.is_motm || o.effective_rating >= 7.5);
        let chant_trigger =
            o.team_won && (o.effective_rating >= 8.2 || o.stats.goals >= 3 || derby_hero_now);
        if chant_trigger {
            let mag = cfg.catalog.fans_chant_player_name * rep_mul * scene_mul;
            let event_ctx = MatchSupportContextBuilder::fans_chant(self, o, derby_hero_now, mag);
            self.happiness.add_event_with_context_and_cooldown(
                HappinessEventType::FansChantPlayerName,
                mag,
                None,
                event_ctx,
                45,
            );
        }

        // Sliding 5-bit window of "this match's rating was poor". Bit 0
        // is the most recent appearance, so a poor showing N matches ago
        // falls off naturally instead of waiting for a block boundary.
        const MEDIA_WINDOW: u8 = 5;
        const WINDOW_MASK: u8 = (1 << MEDIA_WINDOW) - 1; // 0b11111
        if o.stats.is_rated() {
            let poor_bit = u8::from(o.effective_rating < 6.0);
            self.happiness.recent_low_rating_mask =
                ((self.happiness.recent_low_rating_mask << 1) | poor_bit) & WINDOW_MASK;
            self.happiness.recent_low_rating_len =
                (self.happiness.recent_low_rating_len + 1).min(MEDIA_WINDOW);
        }

        let high_profile = self.player_attributes.current_reputation >= 5000;
        let poor_marquee = (o.is_cup || o.is_derby) && o.stats.red_cards > 0;
        let two_of_five = self.happiness.recent_low_rating_len >= MEDIA_WINDOW
            && self.happiness.recent_low_rating_mask.count_ones() >= 2;

        if high_profile && (two_of_five || poor_marquee) {
            let provoke_mul = HappinessScaling::criticism_amplifier(
                self.attributes.controversy,
                self.attributes.temperament,
            );
            let prof_dampen = HappinessScaling::criticism_dampener(self.attributes.professionalism);
            let mag = cfg.catalog.media_pressure_mounting * provoke_mul * prof_dampen;
            self.happiness.add_event_with_cooldown(
                HappinessEventType::MediaPressureMounting,
                mag,
                45,
            );
        }
    }

    /// `LeadershipEmergence` — senior, professional, high-leadership
    /// players step up after a heavy defeat (margin ≤ -3). Long
    /// cooldown so it stays a meaningful career marker, not a
    /// per-bad-result tag.
    fn record_leadership_emergence(&mut self, o: &MatchOutcome<'_>) {
        if !o.team_lost || o.goal_margin() > -3 {
            return;
        }
        let leadership = self.skills.mental.leadership;
        let prof = self.attributes.professionalism;
        if leadership < 16.0 || prof < 14.0 {
            return;
        }
        let cfg = HappinessConfig::default();
        let mag = cfg.catalog.leadership_emergence
            * HappinessScaling::loyalty_amplifier(self.attributes.loyalty);
        self.happiness
            .add_event_with_cooldown(HappinessEventType::LeadershipEmergence, mag, 120);
    }

    fn record_match_reputation(&mut self, o: &MatchOutcome<'_>) {
        if !o.stats.is_rated() {
            return;
        }
        let rating_delta = (o.effective_rating - Self::ORDINARY_RATING) * 20.0;
        let goal_bonus = o.stats.goals.min(3) as f32 * 15.0;
        let assist_bonus = o.stats.assists.min(3) as f32 * 8.0;
        let motm_bonus = if o.is_motm { 25.0 } else { 0.0 };
        let raw_delta = rating_delta + goal_bonus + assist_bonus + motm_bonus;

        if o.is_friendly {
            let home_delta = (raw_delta * Self::FRIENDLY_REACH * o.league_weight) as i16;
            self.player_attributes.update_reputation(0, home_delta, 0);
        } else {
            let current_delta = (raw_delta * o.league_weight) as i16;
            let home_delta = (raw_delta * 0.6 * o.league_weight) as i16;
            let world_delta = (raw_delta * o.world_weight * o.league_weight) as i16;
            self.player_attributes
                .update_reputation(current_delta, home_delta, world_delta);
        }
        // Every match is a look at him again, on the stage he plays on, so
        // his name drifts back to what his football is there: up for a man
        // on a bigger stage, down for one past it. A friendly is seen at
        // home and nowhere else, so that is the only name it moves.
        if let Some(team) = o.played_for.as_ref() {
            let stage = team.reputation as f32 / 10_000.0;
            let standing =
                ReputationStanding::on_stage(self.player_attributes.current_ability, stage);
            if o.is_friendly {
                self.player_attributes.settle_home_reputation(
                    standing,
                    Self::REPUTATION_MEMORY * Self::FRIENDLY_REACH,
                );
            } else {
                self.player_attributes
                    .settle_reputation(standing, Self::REPUTATION_MEMORY);
            }
        }
    }

    /// Pick the right `PlayerStatistics` bucket for the match — league,
    /// cup, or pre-season friendly — so the call site reads declaratively.
    ///
    /// Cup matches route into the per-competition bucket keyed by the
    /// match's competition slug; the rolled-up `cup_statistics` aggregate is
    /// rebuilt from those buckets in `on_match_played` once recording is
    /// done.
    fn match_stats_bucket_mut<'a>(
        &'a mut self,
        o: &MatchOutcome<'_>,
        home_slug: &str,
    ) -> &'a mut PlayerStatistics {
        if o.is_friendly {
            &mut self.friendly_statistics
        } else if o.is_cup {
            self.cup_statistics_for(
                o.competition_slug,
                o.appearance.as_ref().map(|a| a.context.as_ref()),
            )
        } else if let Some(team) = o
            .played_for
            .as_ref()
            .filter(|t| !home_slug.is_empty() && t.slug != home_slug)
        {
            // Borrowed league appearance for another of the club's teams —
            // book it under that team (stored in the player's history) so it
            // surfaces as its own career-history row.
            self.statistics_history.secondary_team_statistics_mut(
                o.match_season_year,
                team.slug,
                team.name,
                team.reputation,
                team.league_slug,
                team.league_name,
            )
        } else {
            &mut self.statistics
        }
    }
}

/// First-official-appearance detector: a young player's first official
/// football is his senior debut. Youth-league fixtures are
/// friendly-flagged and book into the friendly bucket, so for a
/// youth-rostered player the official league + cup counters only move
/// when he actually turns out for a senior side — a borrowed league cameo
/// (booked under his Main history alias) or a senior cup tie. Fires the
/// same career-defining `YouthBreakthrough` event the permanent promotion
/// does; its 5-year cooldown makes debut + later promotion read as one
/// breakthrough, and also absorbs the season-reset false positive (the
/// counters restart every season, the event can't).
struct SeniorDebut;

impl SeniorDebut {
    /// Oldest age at which a first official appearance still reads as a
    /// breakthrough. Guards the season/transfer counter resets: an
    /// established senior's first game of a new spell is not a debut.
    const MAX_DEBUT_AGE: u8 = 21;

    fn observe(player: &mut Player, date: NaiveDate) {
        let official = player.statistics.total_games();
        let cup = player.cup_statistics.played + player.cup_statistics.played_subs;
        if player.made_senior_debut
            || official + cup > 0
            || player.career_appearance_evidence().next().is_some()
        {
            return;
        }
        if player.age(date) > Self::MAX_DEBUT_AGE {
            return;
        }
        player.on_youth_breakthrough(date);
    }
}

/// Reaction to a structured match omission: the magnitude, cause, and
/// follow-up the `MatchDropped` event carries, read together from the
/// player's status and the selection context.
struct MatchDropReaction<'a> {
    player: &'a Player,
    ctx: &'a MatchSelectionContext,
}

impl MatchDropReaction<'_> {
    /// Magnitude scaling for `MatchDropped` events with structured
    /// context. The base hurts more for players who *expected* to feature
    /// (KeyPlayer / FirstTeamRegular), softens for protective scopes
    /// (rest, returning from injury, low-importance rotation), and bumps
    /// for repeated omissions. Friendlies always dampen — a missed
    /// pre-season run-out doesn't sting like a league snub.
    fn magnitude(&self) -> f32 {
        let cfg = HappinessConfig::default();
        let base = cfg.catalog.magnitude(HappinessEventType::MatchDropped);

        let status = self
            .player
            .contract
            .as_ref()
            .map(|c| c.squad_status.clone())
            .unwrap_or(PlayerSquadStatus::FirstTeamRegular);
        let status_mul = match status {
            PlayerSquadStatus::KeyPlayer => 2.4,
            PlayerSquadStatus::FirstTeamRegular => 1.7,
            PlayerSquadStatus::FirstTeamSquadRotation => 1.0,
            PlayerSquadStatus::HotProspectForTheFuture => 0.7,
            PlayerSquadStatus::MainBackupPlayer => 0.6,
            _ => 0.5,
        };

        let scope_mul = match self.ctx.scope {
            SelectionDecisionScope::LeftOutOfMatchdaySquad => 1.4,
            SelectionDecisionScope::DroppedToBench => 1.1,
            SelectionDecisionScope::UnusedSubstitute => 0.7,
            SelectionDecisionScope::Rested => 0.4,
            SelectionDecisionScope::Rotation => 0.5,
            SelectionDecisionScope::UnavailableButNotInjured => 0.8,
        };

        let reason_mul = match self.ctx.reason {
            SelectionOmissionReason::FatigueManagement
            | SelectionOmissionReason::FitnessProtection
            | SelectionOmissionReason::ReturningFromInjury => 0.5,
            SelectionOmissionReason::LowMatchImportanceRotation => 0.6,
            SelectionOmissionReason::TacticalMismatch
            | SelectionOmissionReason::PositionFitIssue
            | SelectionOmissionReason::NoNaturalRoleInFormation
            | SelectionOmissionReason::TeammatePreferredForTacticalBalance => 1.0,
            SelectionOmissionReason::PoorRecentForm
            | SelectionOmissionReason::ManagerDoesNotTrustPlayer => 1.3,
            SelectionOmissionReason::TeammatePreferredOnAbility
            | SelectionOmissionReason::TeammatePreferredOnForm
            | SelectionOmissionReason::TeammatePreferredOnFitness
            | SelectionOmissionReason::TeammatePreferredOnTrust => 1.0,
            SelectionOmissionReason::SquadStatusMismatch => 1.4,
            SelectionOmissionReason::DisciplinarySelection => 1.2,
            SelectionOmissionReason::NewcomerStillIntegrating => 0.7,
            SelectionOmissionReason::BenchBalance => 0.6,
            SelectionOmissionReason::LowerMatchReadiness => 0.8,
            // Opponent / role-duty / lineup-balance / bench-scenario reads
            // are all tactical / planning-driven explanations — they sting
            // less than a perceived-ability drop because the player can
            // see the football reason.
            SelectionOmissionReason::OpponentMatchupMismatch
            | SelectionOmissionReason::LineupBalanceCall
            | SelectionOmissionReason::BenchScenarioCoverage => 0.9,
            // A medical-caution call carries the same gentleness as the
            // existing fitness-protection variant.
            SelectionOmissionReason::MedicalRecurrenceRisk => 0.5,
            // An eligibility-rule block isn't a coaching judgement at all —
            // the player accepts the rule and the morale hit is minimal.
            SelectionOmissionReason::EligibilityRuleBlock => 0.4,
            // A player rested because he's agreed / is close to a move understands
            // the protection and is leaving anyway — almost no morale hit.
            SelectionOmissionReason::RestedDueToAgreedTransfer => 0.4,
            // Benching a disaffected want-away player is a consequence of his own
            // stance; he's already unhappy, so it's a moderate, not severe, hit.
            SelectionOmissionReason::OmittedDueToDisaffection => 0.9,
            // Being frozen out is the worst of them, and not because of one
            // team sheet: it is the player finding out that there will not be
            // a next one either.
            SelectionOmissionReason::FrozenOutByManager => 1.8,
        };

        let repeat_mul = if self.ctx.repeated { 1.4 } else { 1.0 };
        let friendly_mul = if self.ctx.is_friendly { 0.3 } else { 1.0 };
        let importance_mul = (0.5_f32 + self.ctx.match_importance).clamp(0.5, 1.4);
        // A rotation call the manager took the time to explain lands very
        // differently from a silent snub — "I'm resting you for Saturday"
        // is man-management, not a demotion.
        let briefed_mul = if self.ctx.explained_by_coach {
            0.45
        } else {
            1.0
        };
        // New-manager review window: in the first weeks after a managerial
        // change (the NewManagerBounce event is the squad-wide marker) a
        // benching reads as the new man trying things, not a verdict —
        // everyone in the room knows it.
        let review_window_mul = if self
            .player
            .happiness
            .has_recent_event(&HappinessEventType::NewManagerBounce, 56)
        {
            0.5
        } else {
            1.0
        };

        base * status_mul
            * scope_mul
            * reason_mul
            * repeat_mul
            * friendly_mul
            * importance_mul
            * briefed_mul
            * review_window_mul
    }

    fn cause(&self) -> HappinessEventCause {
        match self.ctx.reason {
            SelectionOmissionReason::TacticalMismatch
            | SelectionOmissionReason::PositionFitIssue
            | SelectionOmissionReason::NoNaturalRoleInFormation
            | SelectionOmissionReason::TeammatePreferredForTacticalBalance => {
                HappinessEventCause::TacticalDisagreement
            }
            SelectionOmissionReason::PoorRecentForm => HappinessEventCause::PoorFormPressure,
            SelectionOmissionReason::TeammatePreferredOnAbility
            | SelectionOmissionReason::TeammatePreferredOnForm
            | SelectionOmissionReason::TeammatePreferredOnFitness
            | SelectionOmissionReason::TeammatePreferredOnTrust => {
                HappinessEventCause::PositionalRivalry
            }
            SelectionOmissionReason::ManagerDoesNotTrustPlayer => {
                HappinessEventCause::LeadershipDispute
            }
            SelectionOmissionReason::DisciplinarySelection => HappinessEventCause::PersonalityClash,
            SelectionOmissionReason::NewcomerStillIntegrating => {
                HappinessEventCause::AdaptationIsolation
            }
            _ => HappinessEventCause::Other,
        }
    }

    /// Pick the "what may happen next" hint that fits the scope. Repeated
    /// drops escalate to the dressing-room damage warning; one-off
    /// rotation calls keep the calmer "likely to settle" copy.
    fn follow_up(&self) -> Option<HappinessEventFollowUp> {
        if self.ctx.repeated {
            return Some(HappinessEventFollowUp::DressingRoomDamageRisk);
        }
        if matches!(
            self.ctx.scope,
            SelectionDecisionScope::Rested | SelectionDecisionScope::Rotation
        ) {
            return Some(HappinessEventFollowUp::LikelyToSettle);
        }
        let status = self
            .player
            .contract
            .as_ref()
            .map(|c| c.squad_status.clone())
            .unwrap_or(PlayerSquadStatus::FirstTeamRegular);
        if matches!(
            status,
            PlayerSquadStatus::KeyPlayer | PlayerSquadStatus::FirstTeamRegular
        ) {
            return Some(HappinessEventFollowUp::ManagerInterventionRisk);
        }
        Some(HappinessEventFollowUp::LikelyToSettle)
    }
}

/// Builder for the structured `HappinessEventContext` payloads that
/// match-driven support events (`ManagerEncouragement`, `FanPraise`,
/// `FansChantPlayerName`) attach at emit time. Bundled under a named
/// type so the per-event constructors share a single namespace and the
/// call sites in `record_match_events` read as thin orchestration.
pub struct MatchSupportContextBuilder;

impl MatchSupportContextBuilder {
    /// Pick the dominant trigger for a manager-encouragement event from
    /// a post-match outcome. Higher-signal triggers (POM, decisive
    /// moment) beat lower-signal ones (high rating).
    fn manager_encouragement_trigger(
        player: &Player,
        o: &MatchOutcome<'_>,
        contributed: bool,
    ) -> SupportTrigger {
        if o.is_motm {
            SupportTrigger::PlayerOfMatch
        } else if contributed && o.team_won && o.goal_margin() == 1 {
            SupportTrigger::DecisiveMoment
        } else if contributed {
            SupportTrigger::GoalContribution
        } else if player.happiness.morale < 35.0 {
            SupportTrigger::PoorMorale
        } else if o.is_derby {
            SupportTrigger::Derby
        } else if o.is_cup {
            SupportTrigger::CupTie
        } else {
            SupportTrigger::HighRating
        }
    }

    /// Build the `HappinessEventContext` for a `ManagerEncouragement`
    /// event fired after a high post-match rating. Captures rating /
    /// contribution / setting so the renderer can describe what the
    /// manager liked.
    pub fn manager_encouragement(
        player: &Player,
        o: &MatchOutcome<'_>,
        magnitude: f32,
    ) -> HappinessEventContext {
        let contributed = o.stats.goals > 0 || o.stats.assists > 0;
        let trigger = Self::manager_encouragement_trigger(player, o, contributed);

        let support =
            SupportEventContext::new(SupportSource::Manager, SupportSetting::PostMatch, trigger)
                .with_match_rating(o.effective_rating)
                .with_goals(o.stats.goals as u8)
                .with_assists(o.stats.assists as u8)
                .with_team_won(o.team_won)
                .with_derby(o.is_derby)
                .with_cup(o.is_cup);

        let mut ctx = HappinessEventContext::new(
            HappinessEventCause::ManagerSupport,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::MatchDay,
        )
        .with_support_context(support);

        if o.is_motm {
            ctx = ctx.with_evidence(HappinessEventEvidence::PlayerOfTheMatch);
        }
        if contributed {
            ctx = ctx.with_evidence(HappinessEventEvidence::GoalContribution);
        }
        if o.team_won && contributed && o.goal_margin() == 1 {
            ctx = ctx.with_evidence(HappinessEventEvidence::DecisiveContribution);
        }
        if o.effective_rating >= 7.5 {
            ctx = ctx.with_evidence(HappinessEventEvidence::ExcellentPerformance);
        }
        if o.is_derby {
            ctx = ctx.with_evidence(HappinessEventEvidence::DerbyPerformance);
        }
        if o.is_cup {
            ctx = ctx.with_evidence(HappinessEventEvidence::CupPerformance);
        }
        if player.happiness.morale < 35.0 {
            ctx = ctx.with_evidence(HappinessEventEvidence::PoorMoraleBeforeTalk);
        }
        if player.attributes.professionalism >= 15.0 {
            ctx = ctx.with_evidence(HappinessEventEvidence::HighProfessionalism);
        }
        if player.attributes.pressure >= 15.0 {
            ctx = ctx.with_evidence(HappinessEventEvidence::HighPressurePersonality);
        } else if player.attributes.pressure <= 7.0 {
            ctx = ctx.with_evidence(HappinessEventEvidence::LowPressurePersonality);
        }

        ctx.with_follow_up(HappinessEventFollowUp::ManagerTrustRising)
    }

    /// Build the `HappinessEventContext` for a `FanPraise` event fired
    /// after a stand-out display. Captures the trigger (POM /
    /// contribution / high rating) plus scene flags.
    pub fn fan_praise(
        _player: &Player,
        o: &MatchOutcome<'_>,
        contributed: bool,
        magnitude: f32,
    ) -> HappinessEventContext {
        let trigger = if o.is_motm {
            SupportTrigger::PlayerOfMatch
        } else if contributed && o.team_won && o.goal_margin() == 1 {
            SupportTrigger::DecisiveMoment
        } else if contributed && o.team_won {
            SupportTrigger::GoalContribution
        } else if o.is_derby {
            SupportTrigger::Derby
        } else if o.is_cup {
            SupportTrigger::CupTie
        } else {
            SupportTrigger::HighRating
        };

        // The match-event pipeline does not surface home/away on
        // `MatchOutcome`; default to `HomeCrowd` for the supporters-of-
        // the-player-in-question — that's the side the renderer's
        // headline / reason copy is targeted at.
        let support = SupportEventContext::new(
            SupportSource::Supporters,
            SupportSetting::HomeCrowd,
            trigger,
        )
        .with_match_rating(o.effective_rating)
        .with_goals(o.stats.goals as u8)
        .with_assists(o.stats.assists as u8)
        .with_team_won(o.team_won)
        .with_derby(o.is_derby)
        .with_cup(o.is_cup);

        let mut ctx = HappinessEventContext::new(
            HappinessEventCause::SupporterAppreciation,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::MatchDay,
        )
        .with_support_context(support);

        if o.is_motm {
            ctx = ctx.with_evidence(HappinessEventEvidence::PlayerOfTheMatch);
        }
        if contributed {
            ctx = ctx.with_evidence(HappinessEventEvidence::GoalContribution);
        }
        if o.team_won && contributed && o.goal_margin() == 1 {
            ctx = ctx.with_evidence(HappinessEventEvidence::DecisiveContribution);
        }
        if o.effective_rating >= 8.0 {
            ctx = ctx.with_evidence(HappinessEventEvidence::ExcellentPerformance);
        }
        if o.is_derby {
            ctx = ctx.with_evidence(HappinessEventEvidence::DerbyPerformance);
        }
        if o.is_cup {
            ctx = ctx.with_evidence(HappinessEventEvidence::CupPerformance);
        }
        ctx = ctx.with_evidence(HappinessEventEvidence::HomeCrowdMoment);

        ctx.with_follow_up(HappinessEventFollowUp::FanStandingRising)
    }

    /// Build the `HappinessEventContext` for a `FansChantPlayerName`
    /// event. More selective than `FanPraise`: only fires for moments
    /// that change the match — the renderer should treat it as a
    /// stronger signal.
    pub fn fans_chant(
        _player: &Player,
        o: &MatchOutcome<'_>,
        derby_hero_now: bool,
        magnitude: f32,
    ) -> HappinessEventContext {
        let trigger = if o.stats.goals >= 3 {
            SupportTrigger::DecisiveMoment
        } else if derby_hero_now && o.is_derby {
            SupportTrigger::Derby
        } else if o.is_motm {
            SupportTrigger::PlayerOfMatch
        } else if o.is_cup {
            SupportTrigger::CupTie
        } else if o.stats.goals > 0 || o.stats.assists > 0 {
            SupportTrigger::GoalContribution
        } else {
            SupportTrigger::DecisiveMoment
        };

        let support = SupportEventContext::new(
            SupportSource::Supporters,
            SupportSetting::HomeCrowd,
            trigger,
        )
        .with_match_rating(o.effective_rating)
        .with_goals(o.stats.goals as u8)
        .with_assists(o.stats.assists as u8)
        .with_team_won(o.team_won)
        .with_derby(o.is_derby)
        .with_cup(o.is_cup);

        let mut ctx = HappinessEventContext::new(
            HappinessEventCause::SupporterIdentification,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::MatchDay,
        )
        .with_support_context(support);

        if o.stats.goals >= 3 {
            ctx = ctx.with_evidence(HappinessEventEvidence::DecisiveContribution);
        }
        if derby_hero_now {
            ctx = ctx.with_evidence(HappinessEventEvidence::DerbyPerformance);
        }
        if o.is_motm {
            ctx = ctx.with_evidence(HappinessEventEvidence::PlayerOfTheMatch);
        }
        if o.effective_rating >= 8.2 {
            ctx = ctx.with_evidence(HappinessEventEvidence::ExcellentPerformance);
        }
        ctx = ctx.with_evidence(HappinessEventEvidence::HomeCrowdMoment);

        ctx.with_follow_up(HappinessEventFollowUp::FanStandingRising)
    }
}

struct MatchPerfContextBuilder;

impl MatchPerfContextBuilder {
    fn standout(
        player: &Player,
        o: &MatchOutcome<'_>,
        kind: MatchPerformanceKind,
    ) -> MatchPerformanceEventContext {
        let mut mp = MatchPerformanceEventContext::new(kind)
            .with_rating(o.effective_rating)
            .with_minutes(o.stats.minutes_played)
            .with_goals(o.stats.goals as u8)
            .with_assists(o.stats.assists as u8)
            .with_team_won(o.team_won)
            .with_goal_margin(o.goal_margin())
            .with_derby(o.is_derby)
            .with_cup(o.is_cup);
        if o.effective_rating >= 7.5 {
            mp = mp.with_evidence(MatchPerformanceEvidence::HighRating);
        }
        if o.stats.goals > 0 || o.stats.assists > 0 {
            mp = mp.with_evidence(MatchPerformanceEvidence::GoalContribution);
        }
        if o.team_won && (o.stats.goals > 0 || o.stats.assists > 0) && o.goal_margin() == 1 {
            mp = mp.with_evidence(MatchPerformanceEvidence::DecisiveContribution);
        }
        if o.is_derby {
            mp = mp.with_evidence(MatchPerformanceEvidence::DerbyFixture);
        }
        if o.is_cup {
            mp = mp.with_evidence(MatchPerformanceEvidence::CupTie);
        }
        if o.participation == MatchParticipation::Substitute {
            mp = mp.with_evidence(MatchPerformanceEvidence::SubstituteAppearance);
        }
        if player.attributes.pressure >= 15.0 {
            mp = mp.with_evidence(MatchPerformanceEvidence::HighPressurePersonality);
        }
        if player.attributes.important_matches >= 15.0 {
            mp = mp.with_evidence(MatchPerformanceEvidence::ImportantMatchTemperament);
        }
        mp
    }

    fn costly_error(player: &Player, o: &MatchOutcome<'_>) -> MatchPerformanceEventContext {
        let mut mp =
            MatchPerformanceEventContext::new(MatchPerformanceKind::CostlyErrorUnderPressure)
                .with_rating(o.effective_rating)
                .with_minutes(o.stats.minutes_played)
                .with_team_won(o.team_won)
                .with_goal_margin(o.goal_margin())
                .with_derby(o.is_derby)
                .with_cup(o.is_cup)
                .with_evidence(MatchPerformanceEvidence::LowRating);
        if o.is_derby {
            mp = mp.with_evidence(MatchPerformanceEvidence::DerbyFixture);
        }
        if o.is_cup {
            mp = mp.with_evidence(MatchPerformanceEvidence::CupTie);
        }
        if player.attributes.pressure <= 7.0 {
            mp = mp.with_evidence(MatchPerformanceEvidence::LowPressurePersonality);
        }
        mp
    }
}
