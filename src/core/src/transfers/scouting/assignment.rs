//! One club's scouting day, from the department's reach down to the report
//! a scout files on the man he watched.
//!
//! Pass 1 of the scouting tick, hoisted per club so the scan parallelizes.
//! Strictly read-only against the world: every mutation is staged on the
//! [`ClubScoutingStaged`] the scan returns, and pass 2 commits it.
//!
//! The club is read once, in [`ClubScan::new`]: which regions its network
//! reaches, and its [`Suitor`] account, which every candidate is read against
//! through the gate's one entry.

use super::*;
use crate::StaffKnowledge;
use crate::club::player::mind::observation::CareerComparison;
use crate::transfers::ReportBasis;
use crate::transfers::gate::{PursuitAction, TransferMoveAssessment, TransferMovePlausibility};
use crate::transfers::pipeline::ReportRiskFlag;
use crate::transfers::scouting::ScoutingPass;
use crate::transfers::scouting::brief::{FollowUp, ScoutingJob};
use crate::transfers::scouting::judgement::ScoutJudgement;
use crate::transfers::view::club::ClubView;
use rayon::join;

/// Indexed once per country scan. A scout can revisit a named player even
/// when today's search for new names has moved on to another part of the market.
pub(super) struct CandidatePool<'p> {
    domestic: [Vec<&'p PlayerSummary>; PlayerFieldPositionGroup::COUNT],
    foreign: [Vec<&'p PlayerSummary>; PlayerFieldPositionGroup::COUNT],
    known: FxHashMap<u32, &'p PlayerSummary>,
}

impl<'p> CandidatePool<'p> {
    pub(super) fn new(
        domestic: impl Iterator<Item = &'p PlayerSummary> + Clone + Send,
        foreign: impl Iterator<Item = &'p PlayerSummary> + Clone + Send,
    ) -> Self {
        let all = foreign.clone().chain(domestic.clone());
        let (known, (domestic, foreign)) = join(
            || all.map(|p| (p.player_id, p)).collect(),
            || {
                join(
                    || ScoutingPass::by_group(domestic),
                    || ScoutingPass::by_group(foreign),
                )
            },
        );
        Self {
            domestic,
            foreign,
            known,
        }
    }

    fn from_offset<'a>(
        players: &'a [&'p PlayerSummary],
        offset: usize,
    ) -> impl Iterator<Item = &'p PlayerSummary> + 'a {
        let (before, after) = players.split_at(offset.checked_rem(players.len()).unwrap_or(0));
        after.iter().chain(before).copied()
    }
}

/// One club's scouting scan.
pub(super) struct ClubScan<'a> {
    club: &'a Club,
    performance_lookup: &'a LeaguePerformanceLookup,
    config: &'a ScoutingConfig,
    date: NaiveDate,
    market_map: &'a MarketMap,
    country_id: u32,
    /// The buying country's language(s) — the data pre-filter nudges the
    /// foreign shortlist toward candidates who could communicate in the
    /// dressing room (local language first, English/Spanish as bridges).
    home_language_mask: u64,
    suitor: Suitor<'a>,
    /// Which regions of the world this club can spot talent in at all.
    club_scout_reach: FxHashSet<ScoutingRegion>,
    previous_passes: FxHashMap<u32, Vec<(ScoutingJob, Option<NaiveDate>)>>,
    staged: ClubScoutingStaged,
}

/// What the scout came back with after a viewing: the numbers he put on the
/// man, and the sample they rest on.
struct TargetAssessment {
    role: RoleAssessment,
    target_region: ScoutingRegion,
    assessed_ability: u8,
    assessed_potential: u8,
}

/// What the club made of one watched target on this pool viewing.
struct PoolVerdict {
    confidence: f32,
    recommendation: ScoutingRecommendation,
    role_fit: f32,
    risk_flags: Vec<ReportRiskFlag>,
}

impl<'a> ClubScan<'a> {
    pub(super) fn new(
        country: &'a Country,
        club: &'a Club,
        performance_lookup: &'a LeaguePerformanceLookup,
        config: &'a ScoutingConfig,
        date: NaiveDate,
        market_map: &'a MarketMap,
    ) -> Self {
        // The buying country's language(s) — the data pre-filter nudges the
        // foreign shortlist toward candidates who could communicate in the
        // dressing room (local language first, English/Spanish as bridges).
        let home_language_mask = Language::country_language_mask(&country.code);

        let suitor = Suitor::of(country, club, date);

        // The club's scouting NETWORK reach — which regions of the world it
        // can spot talent in. Widens CONTINUOUSLY with reputation (see
        // `reputation_scout_regions`): a minnow sees only its own backyard, a
        // mid club its main trade corridors, a giant the whole globe. No hard
        // tier cutoff. Built once per club and shared by every assignment.
        let home_region = ScoutingRegion::from_country(country.continent_id, &country.code);
        let club_overall_score = club
            .first_team()
            .map(|t| t.reputation.overall_score())
            .unwrap_or(0.0);
        let club_scout_reach: FxHashSet<ScoutingRegion> =
            ScoutingPass::reputation_scout_regions(home_region, club_overall_score)
                .into_iter()
                .collect();

        let mut previous_passes: FxHashMap<_, Vec<_>> = FxHashMap::default();
        for observation in club
            .transfer_plan
            .scouting_assignments
            .iter()
            .flat_map(|a| &a.observations)
        {
            if observation.passed
                && let Some(screen) = observation.last_screen
            {
                previous_passes
                    .entry(observation.player_id)
                    .or_default()
                    .push(screen);
            }
        }
        Self {
            club,
            previous_passes,
            performance_lookup,
            config,
            date,
            market_map,
            country_id: country.id,
            home_language_mask,
            suitor,
            club_scout_reach,
            staged: ClubScoutingStaged {
                observations: Vec::new(),
                reports: Vec::new(),
                staff_events: Vec::new(),
                familiarity_events: Vec::new(),
                wanted_targets: Vec::new(),
                monitoring_updates: Vec::new(),
            },
        }
    }

    /// Every open assignment on the club's plan, in order.
    pub(super) fn run(mut self, pool: &CandidatePool<'_>) -> ClubScoutingStaged {
        let club = self.club;
        let plan = &club.transfer_plan;
        for assignment in &plan.scouting_assignments {
            self.scan_assignment(assignment, pool);
        }
        self.staged
    }

    /// One shirt's day: who is in reach for it, who the data department
    /// surfaces, and how many of them the scout on it gets to watch.
    fn scan_assignment(&mut self, assignment: &ScoutingAssignment, pool: &CandidatePool<'_>) {
        if assignment.completed
            || assignment
                .scout_staff_id
                .is_some_and(|id| self.club.transfer_plan.visiting(id, self.date))
        {
            return;
        }

        let club = self.club;
        let config = self.config;

        let (judging_ability, judging_potential) = if let Some(scout_id) = assignment.scout_staff_id
        {
            ClubView::get_scout_skills(club, scout_id)
        } else {
            let d = config.observation.default_judging_when_no_scout;
            (d, d)
        };

        // Borrow the scout's knowledge struct once — we need both
        // known_regions (slice) and familiarity (per-region lookup).
        let scout_knowledge = assignment
            .scout_staff_id
            .and_then(|sid| {
                club.teams
                    .iter()
                    .flat_map(|t| t.staffs.iter())
                    .find(|s| s.id == sid)
            })
            .map(|s| &s.staff_attributes.knowledge);

        const EMPTY_REGIONS: &[ScoutingRegion] = &[];
        let scout_known_regions: &[ScoutingRegion] = scout_knowledge
            .map(|k| k.known_regions.as_slice())
            .unwrap_or(EMPTY_REGIONS);

        let observe_chance = config.daily_observation_chance(judging_ability);
        if IntegerUtils::random(0, 100) > observe_chance {
            return;
        }

        if let Some(scout_id) = assignment.scout_staff_id {
            self.staged
                .staff_events
                .push((club.id, scout_id, StaffEventType::PlayerScouted));
        }

        let matching = self.candidates(assignment, scout_known_regions, pool);
        if matching.is_empty() {
            return;
        }
        let mut matching = self.prefilter(assignment, matching);

        let obs_per_day = config.observations_per_day(judging_ability);

        for _obs_round in 0..obs_per_day.min(matching.len()) {
            let picked = self.observation_round(
                assignment,
                &matching,
                judging_ability,
                judging_potential,
                scout_knowledge,
                scout_known_regions,
            );
            if CareerComparison::enabled() {
                matching.retain(|p| p.player_id != picked);
            }
        }
    }

    /// Everyone this assignment could name: the domestic pool in full, and the
    /// foreign pool as far as the club's network — or a scout's own patch —
    /// reaches. Read-only, and deliberately generous: the geography enters as
    /// a graded preference in [`Self::prefilter`], not as a wall here.
    fn screen_candidate(
        &self,
        assignment: &ScoutingAssignment,
        p: &PlayerSummary,
        referred: bool,
    ) -> bool {
        let club = self.club;
        let date = self.date;
        let suitor = &self.suitor;
        let market_map = self.market_map;
        let job = ScoutingJob::assigned(assignment);
        let target_group = assignment.target_position.position_group();
        // Capability, not label: the assignment names a shirt, and
        // anyone who can wear it is a candidate for it. The pools
        // are already bucketed the same way, so this only re-states
        // the contract for callers that pass an unbucketed slice.
        if p.seller_id()
            .is_none_or(|id| id == club.id || club.is_rival(id))
            || !p.coverage.covers_group(target_group)
        {
            return false;
        }
        if club.transfer_plan.is_rejected(p.player_id, date) {
            return false;
        }
        let role = p.role(assignment.target_position, assignment.duty);
        if referred {
            // A referral earns a place in the queue, never a fictional viewing.
            return role.latest_match.is_some_and(|d| d <= date)
                && !self
                    .previous_passes
                    .get(&p.player_id)
                    .is_some_and(|rows| rows.contains(&(job, role.latest_match)))
                && TransferMovePlausibility::read(suitor, p, MoveTerms::loan(false), market_map)
                    .reaches(PursuitAction::KeepFile.needs());
        }
        // An unknown name can receive a first desk check within the scan's capacity.
        // The scout only revisits it when the public record or the job has changed.
        let (terms, action) = job.pursuit(suitor, assignment.transfer_request_id, p);
        !self
            .previous_passes
            .get(&p.player_id)
            .is_some_and(|screens| screens.contains(&(job, role.latest_match)))
            && (role.for_shirt().is_none() || job.follow_up(role) != FollowUp::Pass)
            && TransferMovePlausibility::read(suitor, p, terms, market_map).reaches(action.needs())
    }

    fn candidates<'p>(
        &self,
        assignment: &ScoutingAssignment,
        scout_known_regions: &[ScoutingRegion],
        pool: &CandidatePool<'p>,
    ) -> Vec<&'p PlayerSummary> {
        let club = self.club;
        let date = self.date;
        let suitor = &self.suitor;
        let club_scout_reach = &self.club_scout_reach;

        // Find matching players from OTHER clubs (domestic + foreign known regions)
        let target_group = assignment.target_position.position_group();
        let job = ScoutingJob::assigned(assignment);
        let lead = |p: &PlayerSummary| {
            club.transfer_plan
                .loan_leads
                .iter()
                .any(|l| l.matches(p, assignment, date))
        };
        let player_filter = |p: &&PlayerSummary| self.screen_candidate(assignment, p, lead(p));

        let in_reach = |p: &&PlayerSummary| {
            p.country_id == self.country_id
                || club_scout_reach.contains(&p.region)
                || scout_known_regions.contains(&p.region)
                || suitor.tournaments.observed(&p.experience).is_some()
        };
        let mut followed: FxHashSet<_> = assignment
            .observations
            .iter()
            .map(|o| o.player_id)
            .collect();
        let mut matching: Vec<_> = assignment
            .observations
            .iter()
            .filter_map(|o| {
                let player = *pool.known.get(&o.player_id)?;
                let latest = player.role(job.position, job.duty).latest_match;
                (o.last_screen != Some((job, latest))).then_some(player)
            })
            .filter(in_reach)
            .filter(player_filter)
            .collect();
        // Explore a different part of each reachable market every day. Stop once
        // the department's existing data-screen capacity is filled. A scarce
        // shirt still examines the whole market when it needs to find a name.
        let capacity = self.config.data_prefilter.pool_size_at_zero_skill;
        let leads = club
            .transfer_plan
            .loan_leads
            .iter()
            .filter_map(|l| pool.known.get(&l.player).copied())
            .filter(|p| lead(p) && !followed.contains(&p.player_id))
            .filter(in_reach)
            .filter(player_filter)
            .take(capacity)
            .collect::<Vec<_>>();
        let capacity = capacity.saturating_sub(leads.len());
        followed.extend(leads.iter().map(|p| p.player_id));
        matching.extend(leads);
        let tipped = club
            .transfer_plan
            .scout_tips
            .iter()
            .filter_map(|tip| {
                pool.known
                    .get(&tip.player())
                    .copied()
                    .filter(|p| tip.matches(p))
            })
            .filter(in_reach)
            .filter(|p| {
                !followed.contains(&p.player_id) && club.transfer_plan.tip_priority(p, date) > 0.0
            })
            .filter(player_filter)
            .take(capacity)
            .collect::<Vec<_>>();
        let remaining = capacity.saturating_sub(tipped.len());
        followed.extend(tipped.iter().map(|p| p.player_id));
        matching.extend(tipped);
        let offset = (date.num_days_from_ce() as usize)
            .wrapping_mul(capacity)
            .wrapping_add(assignment.id as usize * 97)
            .wrapping_add(club.id as usize);
        for group in [
            &pool.domestic[target_group.index()],
            &pool.foreign[target_group.index()],
        ] {
            matching.extend(
                CandidatePool::from_offset(group, offset)
                    .filter(in_reach)
                    .filter(|p| !followed.contains(&p.player_id))
                    .filter(player_filter)
                    .take(remaining),
            );
        }
        matching
    }

    /// The club's data department narrows the pool from "everyone who matches
    /// position/age/ability" to "people the numbers say deserve an eye-test."
    /// Higher data skill = tighter pool with less noise; low skill ≈ random.
    fn prefilter<'p>(
        &self,
        assignment: &ScoutingAssignment,
        mut matching: Vec<&'p PlayerSummary>,
    ) -> Vec<&'p PlayerSummary> {
        let club = self.club;
        let config = self.config;
        let country_id = self.country_id;
        let home_language_mask = self.home_language_mask;
        let market_map = self.market_map;
        let performance_lookup = self.performance_lookup;
        let suitor = &self.suitor;

        // Data-first pre-filter: the club's data department narrows the
        // candidate pool from "everyone who matches position/age/ability"
        // to "people the numbers say deserve an eye-test." Higher data
        // skill = tighter pool with less noise; low skill ≈ random.
        // This is what real clubs do — Opta/Wyscout shortlists come
        // first, scouts watch the narrowed list in person.
        let data_skill = ClubView::club_data_analysis_skill(club);
        if let Some(target_pool) = config.data_prefilter_target(matching.len(), data_skill) {
            let noise = config.data_prefilter_noise(data_skill);
            let mut scored: Vec<(&PlayerSummary, f32)> = matching
                .iter()
                .map(|p| {
                    let role = p.role(assignment.target_position, assignment.duty);
                    let score = ScoutJudgement::player_data_score(p, performance_lookup)
                        + role
                            .for_shirt()
                            .map_or(0.0, |r| 0.4 * r.level * r.confidence);
                    let jitter = IntegerUtils::random(-noise, noise) as f32;
                    // Language affinity — a graded preference, not a
                    // gate: a foreign candidate who speaks the club
                    // country's language (or a football bridge
                    // language) rises in the eye-test shortlist, one
                    // with no common language sinks. Domestic
                    // candidates are unaffected — playing in the
                    // league already answers the communication
                    // question.
                    let language_bonus = if p.country_id != country_id {
                        (p.language_profile.affinity_for(home_language_mask) - 0.5) * 24.0
                    } else {
                        0.0
                    };
                    // Geography — a graded preference, like the
                    // language term beside it, and for the same
                    // reason: the club's data department surfaces
                    // players from markets the club works, because
                    // those are the markets it has data on and
                    // people in. Falls to a small penalty for a
                    // country nobody here has ever signed from,
                    // never to a wall: a scout may watch anyone.
                    let market_bonus = if p.country_id != country_id {
                        (suitor.reach_to(p, market_map) - 0.35) * 24.0
                    } else {
                        0.0
                    };
                    (
                        *p,
                        score * assignment.age_preference(p.age)
                            + jitter
                            + language_bonus
                            + market_bonus
                            + club.transfer_plan.tip_priority(p, self.date),
                    )
                })
                .collect();
            scored.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.player_id.cmp(&b.0.player_id)));
            matching = scored
                .into_iter()
                .take(target_pool)
                .map(|(p, _)| p)
                .collect();
        }

        matching
    }

    /// One viewing: pick the man, grade him, file what it produced.
    fn observation_round(
        &mut self,
        assignment: &ScoutingAssignment,
        matching: &[&PlayerSummary],
        judging_ability: u8,
        judging_potential: u8,
        scout_knowledge: Option<&StaffKnowledge>,
        scout_known_regions: &[ScoutingRegion],
    ) -> u32 {
        let config = self.config;
        let country_id = self.country_id;
        let target = matching
            .iter()
            .copied()
            .find(|p| {
                self.club
                    .transfer_plan
                    .loan_leads
                    .iter()
                    .any(|l| l.matches(p, assignment, self.date))
            })
            .or_else(|| {
                ScoutingJob::assigned(assignment).priority(
                    &self.club.transfer_plan,
                    matching,
                    self.date,
                )
            })
            .unwrap_or_else(|| Self::pick_target(assignment, matching, config));

        // Region penalty blends structural knowledge (in known_regions?)
        // with empirical experience (familiarity, 0-100). A veteran
        // scout who's been scouting a region for years is sharper than
        // a brand-new assignee, even to a "known" region.
        let target_region = ScoutingRegion::from_country(target.continent_id, &target.country_code);
        let is_domestic = target.country_id == country_id;
        let is_known_region = scout_known_regions.contains(&target_region);
        let familiarity = scout_knowledge
            .map(|k| k.familiarity_for(target_region))
            .unwrap_or(0);
        let region_penalty = config.region_penalty(is_domestic, is_known_region, familiarity);

        let scout_id = assignment.scout_staff_id.unwrap_or(0);
        let mut profile = self
            .club
            .teams
            .iter()
            .find_map(|team| team.staffs.find(scout_id))
            .map(CoachProfile::from_staff)
            .unwrap_or_else(|| CoachProfile {
                coach_seed: scout_id,
                ..CoachProfile::neutral()
            });
        let accuracy =
            |judgement| (f32::from(judgement) / 20.0 / region_penalty.max(1.0)).clamp(0.0, 1.0);
        profile.judging_accuracy = accuracy(judging_ability);
        profile.potential_accuracy = accuracy(judging_potential);
        let role = target
            .role(assignment.target_position, assignment.duty)
            .observed_by(FootballObserver::External(&profile), target.player_id);
        let assessed_ability = role.for_shirt().map_or(0, |r| r.level.round() as u8);
        let assessed_potential = role.projection().map_or(0, |r| r.level.round() as u8);

        self.file_observation(
            assignment,
            target,
            &TargetAssessment {
                role,
                target_region,
                assessed_ability,
                assessed_potential,
            },
        );
        target.player_id
    }

    /// Deepen existing knowledge most of the time, widen the pool
    /// occasionally — and when deepening, go back to the man seen LEAST.
    fn pick_target<'p>(
        assignment: &ScoutingAssignment,
        matching: &'p [&'p PlayerSummary],
        config: &ScoutingConfig,
    ) -> &'p PlayerSummary {
        // Configurable re-observe vs discover chance: deepen
        // existing knowledge most of the time, widen the pool
        // occasionally. Default ~60/40.
        let re_observe_chance = config.observation.re_observe_chance_pct;
        let already_observed_ids: Vec<u32> = assignment
            .observations
            .iter()
            .map(|o| o.player_id)
            .collect();

        (if !already_observed_ids.is_empty() && IntegerUtils::random(0, 100) < re_observe_chance {
            // Go back to a player already on the watch list —
            // preferring the one seen LEAST. This used to take the
            // first match in prefilter order, which is a fixed
            // choice: the scout re-watched the same single name
            // every time the re-observe branch fired, so his
            // confidence deepened on one player and the rest of his
            // list stayed at one viewing forever. Weighting by how
            // little he has seen a man spreads the coverage the way
            // a scout actually builds a picture, and the draw keeps
            // it from being another fixed order.
            let seen: Vec<(&&PlayerSummary, f32)> = matching
                .iter()
                .filter(|p| already_observed_ids.contains(&p.player_id))
                .map(|p| {
                    let times = assignment
                        .observations
                        .iter()
                        .find(|o| o.player_id == p.player_id)
                        .map(|o| o.observation_count)
                        .unwrap_or(0);
                    // The draw raises weights to its own sharpness
                    // exponent, so take the root here: the odds a
                    // man gets the next viewing then fall as a
                    // plain inverse of how often he has already
                    // been seen. A scout catches up on the names he
                    // knows least without ever abandoning the one
                    // he most wants a second look at.
                    (
                        p,
                        (1.0 / (1.0 + times as f32)).powf(1.0 / InterestDraw::SHARPNESS),
                    )
                })
                .collect();
            let slate: Vec<(u32, f32)> = seen
                .iter()
                .enumerate()
                .map(|(i, (_, w))| (i as u32, *w))
                .collect();
            match InterestDraw::pick(&slate) {
                Some(i) => seen[i as usize].0,
                None => matching.first().unwrap(),
            }
        } else {
            let new_players: Vec<_> = matching
                .iter()
                .copied()
                .filter(|p| !already_observed_ids.contains(&p.player_id))
                .collect();
            if !new_players.is_empty() {
                assignment.discover(&new_players)
            } else {
                assignment.discover(matching)
            }
        }) as _
    }

    /// The observation, the monitoring row, and — when the scout rates him and
    /// the move could credibly go public — the interest the club shows out loud.
    fn file_observation(
        &mut self,
        assignment: &ScoutingAssignment,
        target: &PlayerSummary,
        assessed: &TargetAssessment,
    ) {
        let club = self.club;

        if assignment
            .observations
            .iter()
            .any(|o| o.player_id == target.player_id && o.last_observed == self.date)
        {
            return;
        }
        let is_new = !assignment.has_observation_for(target.player_id);
        let assessment = TransferMovePlausibility::read(
            &self.suitor,
            target,
            if club
                .transfer_plan
                .loan_leads
                .iter()
                .any(|l| l.matches(target, assignment, self.date))
            {
                MoveTerms::loan(false)
            } else {
                ScoutingJob::assigned(assignment)
                    .pursuit(&self.suitor, assignment.transfer_request_id, target)
                    .0
            },
            self.market_map,
        );

        // Skip if we already queued an observation for this player this round
        if self.staged.observations.iter().any(|o| {
            o.club_id == club.id
                && o.assignment_id == assignment.id
                && o.player_id == target.player_id
        }) {
            return;
        }

        let verdict = self.read_pool_target(assignment, target, assessed);
        let decision = ScoutingJob::assigned(assignment)
            .follow_up(assessed.role)
            .with_verdict(&verdict.recommendation);
        self.staged.observations.push(ScoutingObservationResult {
            club_id: club.id,
            assignment_id: assignment.id,
            player_id: target.player_id,
            assessed_ability: assessed.assessed_ability,
            assessed_potential: assessed.assessed_potential,
            is_new,
            role: assessed.role,
            latest_match: assessed.role.latest_match,
            passed: decision == FollowUp::Pass,
        });

        if let Some(scout_id) = assignment.scout_staff_id
            && target.country_id != self.country_id
        {
            self.staged.familiarity_events.push((
                club.id,
                scout_id,
                assessed.target_region,
                target.country_id,
            ));
        }

        if decision != FollowUp::Pass {
            self.stage_pool_verdict(
                assignment,
                target,
                assessed,
                &assessment,
                &verdict,
                decision,
            );
        }
    }

    /// What the club's judgement makes of one pool viewing: the confidence
    /// its sample supports, its recommendation, and the risk/role reads the
    /// report carries.
    fn read_pool_target(
        &self,
        assignment: &ScoutingAssignment,
        target: &PlayerSummary,
        assessed: &TargetAssessment,
    ) -> PoolVerdict {
        let config = self.config;
        let confidence = assessed.role.for_shirt().map_or(0.0, |r| r.confidence);
        let expected = assignment.horizon.assess(assessed.role);
        let stats_bonus = config.stats_bonus(target.appearances, target.average_rating);
        let effective_ability = expected.round() as i16 + stats_bonus;
        let recommendation = config.for_brief(
            assignment,
            effective_ability,
            assessed.assessed_ability,
            assessed.assessed_potential,
        );

        let role_fit = assignment.role_fit(assessed.role);
        let risk_flags = ScoutJudgement::evaluate_risk_flags(
            target.is_injured,
            None,
            target.age,
            target.contract_months_remaining,
            target.world_reputation,
            ClubView::club_world_reputation(self.club),
        );

        PoolVerdict {
            confidence,
            recommendation,
            role_fit,
            risk_flags,
        }
    }

    /// File a supported watch. A scout with a question still needs another look
    /// before the report can go to the recruitment meeting.
    fn stage_pool_verdict(
        &mut self,
        assignment: &ScoutingAssignment,
        target: &PlayerSummary,
        assessed: &TargetAssessment,
        assessment: &TransferMoveAssessment,
        verdict: &PoolVerdict,
        decision: FollowUp,
    ) {
        let club = self.club;
        let wanted_targets = &mut self.staged.wanted_targets;
        let monitoring_updates = &mut self.staged.monitoring_updates;
        let reports = &mut self.staged.reports;

        let mut basis = ReportBasis::for_assignment(
            assignment,
            assignment.scout_staff_id,
            self.date,
            target.experience.sample().cloned(),
            false,
            assessed.role,
        );
        if let FollowUp::Watch(question) = decision {
            basis.question = Some(question);
        }
        if let Some(scout_id) = assignment.scout_staff_id {
            monitoring_updates.push(MonitoringUpdate {
                basis: Some((basis.clone(), assessed.role)),
                evidence: self
                    .suitor
                    .tournaments
                    .observed(&target.experience)
                    .or_else(|| target.experience.sample())
                    .cloned(),
                club_id: club.id,
                reading: FileReading::of(assessment, self.date),
                seen: FileObservation {
                    scout_staff_id: scout_id,
                    player_id: target.player_id,
                    source: ScoutMonitoringSource::TransferRequest,
                    transfer_request_id: Some(assignment.transfer_request_id),
                    origin_assignment_id: Some(assignment.id),
                    region: Some(assessed.target_region),
                    assessed_ability: assessed.assessed_ability,
                    assessed_potential: assessed.assessed_potential,
                    confidence: verdict.confidence,
                    role_fit: verdict.role_fit,
                    estimated_value: target.estimated_value,
                    risk_flags: verdict.risk_flags.clone(),
                    is_match: false,
                },
            });
        }

        if decision == FollowUp::Report {
            // Public interest (`Wnt`) is separated from the
            // scouting report. A scout liking a player produces
            // a private report (which still feeds the internal
            // shortlist) — it does NOT, on its own, make the
            // interest public. `Wnt` is set only when:
            //   * the report is a Buy / StrongBuy (a Consider is
            //     private monitoring), AND
            //   * the move clears the public-interest stage of
            //     the shared plausibility model (the player /
            //     agent wouldn't immediately dismiss it — level,
            //     affordability and willingness are credible).
            // A lower club can therefore quietly scout a strong
            // first-team player at a bigger club without ever
            // setting `Wnt`.
            let buyable = matches!(
                verdict.recommendation,
                ScoutingRecommendation::StrongBuy | ScoutingRecommendation::Buy
            );
            let public_interest_ok = buyable && assessment.reaches(PursuitAction::GoPublic.needs());

            if public_interest_ok {
                if !wanted_targets.contains(&(club.id, target.player_id)) {
                    wanted_targets.push((club.id, target.player_id));
                }
            } else if buyable {
                // The scout rates him a buy, but the move can't
                // credibly go public yet — keep the private report
                // (it still feeds the internal shortlist) and
                // record WHY no public interest was shown.
                debug!(
                    "scouting: club {} watched player {} privately, no public interest — {}",
                    club.id,
                    target.player_id,
                    assessment.diagnostics.explain()
                );
            }
            reports.push(ScoutingReportResult {
                club_id: club.id,
                report: DetailedScoutingReport {
                    basis: Some(basis),
                    player_id: target.player_id,
                    assignment_id: assignment.id,
                    assessed_ability: assessed.assessed_ability,
                    assessed_potential: assessed.assessed_potential,
                    confidence: verdict.confidence,
                    estimated_value: target.estimated_value,
                    recommendation: verdict.recommendation.clone(),
                    role_fit: verdict.role_fit,
                    risk_flags: verdict.risk_flags.clone(),
                },
                assignment_id: assignment.id,
            });
        }
    }
}

impl ScoutingAssignment {
    /// Once the scout can reach both players, the job guides the draw.
    fn discover<'a>(&self, players: &[&'a PlayerSummary]) -> &'a PlayerSummary {
        if let [only] = players {
            return only;
        }
        let weights: Vec<f32> = players.iter().map(|p| self.discovery_weight(p)).collect();
        let total: f32 = weights.iter().sum();
        let mut roll = IntegerUtils::random(0, (total * 100.0) as i32) as f32 / 100.0;
        for (player, weight) in players.iter().zip(weights) {
            if roll < weight {
                return player;
            }
            roll -= weight;
        }
        players.last().expect("a discovery draw needs candidates")
    }

    fn discovery_weight(&self, player: &PlayerSummary) -> f32 {
        let level = player.role(self.target_position, self.duty).for_shirt();
        let fit = level.map_or(0.5, |r| {
            let shortfall = (f32::from(self.min_ability) - r.level).max(0.0);
            1.0 - (shortfall / 20.0).min(1.0)
        });
        let shirt = if player.coverage.covers(self.target_position) {
            1.0
        } else {
            0.0
        };
        let budget = if self.max_budget > 0.0 && player.estimated_value > self.max_budget {
            (self.max_budget / player.estimated_value) as f32
        } else {
            1.0
        };
        1.0 + fit + shirt + budget
    }
}

#[cfg(test)]
mod countryman_tests {
    use super::*;
    use crate::club::player::transfer::LevelFloor;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestSummary};
    use crate::{PlayerPositionType, PlayerSquadStatus};
    use std::iter::empty;

    #[test]
    fn a_new_viewing_depends_on_the_shirt_and_price_without_any_fame_bonus() {
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(17);
        let mut player = TestSummary::new(72).ability(85).value(50_000.0).build();
        player.world_reputation = 50;
        player.home_reputation = 50;
        let mut star = player.clone();
        star.player_id = 73;
        star.world_reputation = 9_500;
        star.home_reputation = 9_500;
        let job = ScoutingAssignment::new(1, 1, None, player.position, 80, 16, 32, 90_000.0);
        assert_eq!(job.discovery_weight(&player), job.discovery_weight(&star));
        let seen = |stream| {
            RandomEngine::with_country_stream(stream, || job.discover(&[&player, &star]).player_id)
        };
        let picks: FxHashSet<_> = (0..32).map(seen).collect();
        assert_eq!(picks.len(), 2);
        star.estimated_value = 800_000.0;
        assert!(job.discovery_weight(&player) > job.discovery_weight(&star));
    }

    #[test]
    fn a_reachable_unassessed_left_back_can_be_watched_and_hidden_swaps_preserve_the_candidates() {
        use crate::PlayerSkills;
        use crate::club::board::SeasonTargets;
        use crate::club::player::statistics::TestDisplay;
        use crate::transfers::tests::kit::TestPlayer;
        let date = TestDate::today();
        let slot = PlayerPositionType::DefenderLeft;
        let candidates = |change: u8| {
            let mut young = TestPlayer::new(71)
                .position(slot)
                .age(19)
                .contract_until(18_000, TestDate::on(2030, 6, 30))
                .build();
            let mut known = TestPlayer::new(72)
                .position(slot)
                .age(24)
                .contract_until(20_000, TestDate::on(2030, 6, 30))
                .build();
            TestDisplay::at_level(&mut known, date, 113);
            let star = TestPlayer::new(73)
                .position(slot)
                .contract_until(85_000_000, TestDate::on(2030, 6, 30))
                .build();
            for p in [&mut young, &mut known] {
                let level = if p.id == 71 { 199 } else { 2 };
                match change {
                    1 => p.skills = PlayerSkills::flat_for_ability(level),
                    2 => p.player_attributes.current_ability = level,
                    3 => p.player_attributes.potential_ability = level,
                    _ => {}
                }
            }
            let earner = TestPlayer::new(90)
                .contract_until(100_000, TestDate::on(2030, 6, 30))
                .build();
            let mut buyer = TestClub::new(1)
                .reputation(3500)
                .balance(20_000_000)
                .players(vec![earner])
                .build();
            buyer.board.season_targets = Some(SeasonTargets {
                wage_budget: 1_000_000,
                ..Default::default()
            });
            buyer.transfer_plan.total_budget = 2_000_000.0;
            let seller = TestClub::new(2)
                .reputation(3500)
                .players(vec![young, known, star])
                .build();
            let country = TestCountry::new(1)
                .league_reputation(3500)
                .clubs(vec![buyer, seller])
                .build();
            let summary = ScoutingPass::collect_player_pool(&country, date, false);
            let players = CandidatePool::new(summary.iter(), empty());
            let job = ScoutingAssignment::new(2, 1, None, slot, 82, 16, 32, 2_000_000.0);
            let look = LeaguePerformanceLookup::build(&country);
            let cfg = ScoutingConfig::default();
            let map = MarketMap::default();
            let scan = ClubScan::new(&country, &country.clubs[0], &look, &cfg, date, &map);
            let matches = scan.candidates(&job, &[], &players);
            scan.prefilter(&job, matches)
                .iter()
                .map(|p| p.player_id)
                .collect::<Vec<_>>()
        };
        let observed = candidates(0);
        assert!(
            observed.contains(&71) && observed.contains(&72) && !observed.contains(&73),
            "{observed:?}"
        );
        for change in 1..=3 {
            assert_eq!(candidates(change), observed);
        }
    }

    /// A club in a small country, and a countryman on the fringe of a club
    /// in a far stronger one whose floor has widened to its division and
    /// whose ask it could hold. The country he plays in outranks its own;
    /// the gate, not that, decides whether it may watch him.
    #[test]
    fn a_countryman_abroad_may_be_watched_from_a_smaller_country() {
        let mut club = TestClub::new(1).reputation(2_500).build();
        club.transfer_plan.total_budget = 5_000_000.0;
        let country = TestCountry::new(1)
            .code("pt")
            .reputation(3_000)
            .league_reputation(2_500)
            .clubs(vec![club])
            .build();
        let mut countryman = TestSummary::new(40)
            .club_id(9)
            .country(2, "es")
            .nationality(1)
            .ability(100)
            .league(8_000, 0.85)
            .squad_status(PlayerSquadStatus::MainBackupPlayer)
            .rank(3)
            .appearances(2, 20)
            .salary(60_000)
            .value(300_000.0)
            .level_floor(LevelFloor {
                standing: 3_000.0,
                tolerance: 1_000.0,
                plays_in: 8_000.0,
            })
            .build();
        countryman.country_reputation = 8_000;
        let foreign = [countryman];
        let assignment = ScoutingAssignment::new(
            1,
            1,
            None,
            PlayerPositionType::MidfielderCenter,
            80,
            18,
            32,
            1_000_000.0,
        );
        let config = ScoutingConfig::default();
        let lookup = LeaguePerformanceLookup::build(&country);
        let map = MarketMap::default();
        let scan = ClubScan::new(
            &country,
            &country.clubs[0],
            &lookup,
            &config,
            TestDate::today(),
            &map,
        );
        let pool = CandidatePool::new(empty(), foreign.iter());
        let candidates = scan.candidates(&assignment, &[], &pool);
        assert_eq!(
            candidates.iter().map(|p| p.player_id).collect::<Vec<_>>(),
            vec![40]
        );
    }
}
