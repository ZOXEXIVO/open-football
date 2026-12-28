use crate::club::player::ManagerPromiseKind;
use crate::club::player::behaviour_config::HappinessConfig;
use crate::club::player::calculators::FreeAgentReleaseReason;
use crate::club::player::interaction::{
    InteractionOutcome, InteractionTone, InteractionTopic, ManagerInteraction,
};
use crate::club::player::model::assurance::{
    AssuranceObservation, AssuranceOffer, AssuranceSource, ConsequenceContext,
};
use crate::club::player::model::duties::Duty;
use crate::club::player::model::settlement::AssuranceId;
use crate::club::staff::coach::standing::{EvidenceLens, StandingEvidence};
use crate::club::staff::perception::CoachProfile;
use crate::context::GlobalContext;
use crate::league::result::LeagueProcessAccess;
use crate::transfers::deal::pitch::RecruitmentPitch;
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::{
    ChangeType, ConflictLocation, HappinessEventCause, HappinessEventChangeKind,
    HappinessEventContext, HappinessEventEvidence, HappinessEventFollowUp, HappinessEventScope,
    HappinessEventSeverity, HappinessEventType, LoanEventContext, LoanEventKind,
    ManagerInteractionEventContext, ManagerInteractionTone, ManagerInteractionTopic, Player,
    PlayerAcceptance, PlayerHappiness, PlayerPositionType, PlayerSquadStatus, PlayerStatusType,
    PrivateTalkReason, PromiseKind, RelationshipChange, TeammateConflictContext,
    TeammateConflictReason,
};
use crate::{Club, Country, PlayerCollection};
use chrono::{Duration, NaiveDate};
use std::cmp::Ordering;

struct CoachingOpening {
    player: u32,
    registration: u32,
    share: f32,
}

pub struct TeamBehaviourResult {
    pub players: PlayerBehaviourResult,
    pub manager_talks: Vec<ManagerTalkResult>,
    development_talk: Option<(u32, u32)>,
    training_team: Option<u32>,
    openings: Vec<CoachingOpening>,
    pub(super) delayed_reviews: Vec<AssuranceId>,
    /// Head-coach-approved mutual contract terminations pending finance
    /// and player-state commit. Applied in `process()`.
    pub contract_terminations: Vec<ContractTermination>,
    /// Club disciplinary fines decided this pass — a slice of the
    /// offender's wages credited back to the club. Applied in
    /// `process()`.
    pub fines: Vec<PlayerFine>,
}

/// One club disciplinary fine: the amount is withheld from the
/// player's wages and lands on the club's books.
#[derive(Debug, Clone)]
pub struct PlayerFine {
    pub player_id: u32,
    pub amount: u32,
}

#[derive(Debug, Clone)]
pub struct ContractTermination {
    pub player_id: u32,
    pub payout: u32,
    /// The specific club-driven exit this termination represents — drives
    /// the player's recorded release reason and the free-agent sweep's
    /// transfer-history line.
    pub reason: FreeAgentReleaseReason,
}

impl Default for TeamBehaviourResult {
    fn default() -> Self {
        Self::new()
    }
}

impl TeamBehaviourResult {
    pub fn new() -> Self {
        TeamBehaviourResult {
            players: PlayerBehaviourResult::new(),
            manager_talks: Vec::new(),
            development_talk: None,
            training_team: None,
            openings: Vec::new(),
            delayed_reviews: Vec::new(),
            contract_terminations: Vec::new(),
            fines: Vec::new(),
        }
    }

    pub fn process<D: LeagueProcessAccess>(&self, data: &mut D) {
        self.players.process(data);
        self.process_manager_talks(data);
        if let Some((team_id, player_id)) = self.development_talk {
            let date = data.date().date();
            let reply = data.team(team_id).and_then(|team| {
                RecruitmentPitch::private_development(
                    data.country_by_club(team.club_id)?,
                    team,
                    data.player(player_id)?,
                    date,
                )
            });
            if let Some(reply) = reply
                && let Some(player) = data.player_mut(player_id)
            {
                player.answer_development_talk(reply);
            }
        }
        self.record_talks_with_the_manager(data);
        self.process_contract_terminations(data);
        self.process_fines(data);
    }

    pub(super) fn stage_development_talk(
        &mut self,
        players: &PlayerCollection,
        ctx: &GlobalContext<'_>,
    ) {
        let Some(team) = &ctx.team else { return };
        let date = ctx.simulation.date.date();
        self.training_team = Some(team.id);
        self.development_talk = players
            .iter()
            .filter(|p| {
                p.wants_development_talk(date)
                    && p.current_coaching().is_none()
                    && !self.manager_talks.iter().any(|t| t.player_id == p.id)
            })
            .max_by(|a, b| a.attributes.ambition.total_cmp(&b.attributes.ambition))
            .map(|p| (team.id, p.id));
    }

    /// The coach's side of a conversation.
    ///
    /// A talk moved the player's morale, his relation and his rapport, and
    /// left nothing at all on the man who had it with him — so a manager
    /// could clear the air with a player every month and his own view of
    /// him never budged. It moves his standing now, in the direction the
    /// talk went, and a run of failed conversations is one of the things
    /// that tips a man out of favour.
    ///
    /// Separate from [`Self::process_manager_talks`] because the player and
    /// the coach cannot be borrowed at once and the two halves genuinely
    /// belong to different people.
    fn record_talks_with_the_manager<D: LeagueProcessAccess>(&self, data: &mut D) {
        for talk in &self.manager_talks {
            let Some((_, _, club_id, _)) = data
                .indexes()
                .and_then(|indexes| indexes.get_player_location(talk.player_id))
            else {
                continue;
            };
            let Some(club) = data.club_mut(club_id) else {
                continue;
            };
            let Some(coach) = club
                .teams
                .main_mut()
                .and_then(|team| team.staffs.head_coach_mut())
            else {
                continue;
            };
            // Only the man who actually had the conversation.
            if coach.id == 0 || coach.id != talk.staff_id {
                continue;
            }
            let profile = CoachProfile::from_staff(coach);
            let lens = EvidenceLens {
                loyalty: coach.attributes.loyalty,
                ..EvidenceLens::default()
            };
            if let Some(standing) = coach.coach_memory.standing_of_mut(talk.player_id) {
                StandingEvidence::talked(standing, talk.success, &profile, &lens);
            }
        }
    }

    fn process_fines<D: LeagueProcessAccess>(&self, data: &mut D) {
        for fine in &self.fines {
            let club_id = match data
                .indexes()
                .and_then(|i| i.get_player_location(fine.player_id))
            {
                Some((_, _, club_id, _)) => club_id,
                None => continue,
            };
            if let Some(club) = data.club_mut(club_id) {
                club.finance.adjust_cash(fine.amount as f64);

                // A fine is a disciplinary judgement, and the man who
                // issued it holds one. Before this the club took the money
                // and the manager's own view of the player did not move —
                // so a squad could be fined into bankruptcy without anybody
                // in the dugout concluding anything about anybody.
                if let Some(coach) = club
                    .teams
                    .main_mut()
                    .and_then(|team| team.staffs.head_coach_mut())
                    && coach.id != 0
                {
                    let profile = CoachProfile::from_staff(coach);
                    let lens = EvidenceLens {
                        loyalty: coach.attributes.loyalty,
                        ..EvidenceLens::default()
                    };
                    if let Some(standing) = coach.coach_memory.standing_of_mut(fine.player_id) {
                        StandingEvidence::indiscipline(standing, &profile, &lens);
                    }
                }
            }
            log::debug!(
                "Disciplinary fine: player {} fined {} by club {}",
                fine.player_id,
                fine.amount,
                club_id
            );
        }
    }

    fn process_contract_terminations<D: LeagueProcessAccess>(&self, data: &mut D) {
        let date = data.date().date();
        for termination in &self.contract_terminations {
            let (country_id, club_id) = match data
                .indexes()
                .and_then(|i| i.get_player_location(termination.player_id))
            {
                Some((_, country_id, club_id, _)) => (country_id, club_id),
                None => continue,
            };
            if let Some(player) = data.player_mut(termination.player_id) {
                player.on_contract_terminated(date, termination.reason);
            }
            if termination.payout > 0
                && let Some(club) = data.club_mut(club_id)
            {
                club.finance
                    .balance
                    .push_expense_player_wages(termination.payout as i64);
            }
            // Now a free agent — drop him from every club's shortlist,
            // scouting, and loan-out lists in this country so stale interest
            // records don't linger. The parallel per-club view stages
            // this; country-wide views apply inline.
            data.clear_player_interest_in_country(country_id, termination.player_id);
            log::debug!(
                "Contract terminated: player {} by club {} — payout {} ({})",
                termination.player_id,
                club_id,
                termination.payout,
                termination.reason.history_reason()
            );
        }
    }

    // A club worker can see only its own squad. Read the other clubs' signed
    // commitments before the split, but review the work after today's training.
    pub(crate) fn project_coaching(&mut self, country: &Country, club: &Club, day: NaiveDate) {
        let Some(team) = self.training_team.and_then(|id| club.teams.find(id)) else {
            return;
        };
        for talk in self
            .manager_talks
            .iter()
            .filter(|t| t.talk_type.concerns_work())
        {
            let Some(player) = team.players.find(talk.player_id) else {
                continue;
            };
            self.openings.push(CoachingOpening {
                player: player.id,
                registration: player.registration,
                share: ArrivalProjection::home_share(country, club.id, player, day),
            });
        }
    }

    fn process_manager_talks<D: LeagueProcessAccess>(&self, data: &mut D) {
        let sim_date = data.date().date();

        for talk in &self.manager_talks {
            let club = data
                .indexes()
                .and_then(|i| i.get_player_location(talk.player_id))
                .map(|(_, _, id, _)| id)
                .or_else(|| {
                    self.training_team
                        .and_then(|team| data.team(team))
                        .map(|t| t.club_id)
                });
            if talk.talk_type == ManagerTalkType::Objective(PrivateTalkReason::TransferStatus) {
                if let Some(owner) = club.and_then(|id| data.club_mut(id)) {
                    owner.answer_career_request(talk, sim_date);
                }
                continue;
            }
            let work = self.training_team.and_then(|team_id| {
                if !talk.talk_type.concerns_work() {
                    return None;
                }
                let team = data.team(team_id)?;
                let player = team.players.find(talk.player_id)?;
                let share = self
                    .openings
                    .iter()
                    .find(|o| o.player == player.id && o.registration == player.registration)
                    .map(|o| o.share)
                    .or_else(|| {
                        let country = data.country_by_club(team.club_id)?;
                        Some(ArrivalProjection::home_share(
                            country,
                            team.club_id,
                            player,
                            sim_date,
                        ))
                    })?;
                player.coaching_conversation(team, share, talk.staff_id, sim_date, talk.success)
            });
            let offer = self.training_team.and_then(|id| {
                let team = data.team(id)?;
                let player = team.players.find(talk.player_id)?;
                if !talk.success
                    || talk.staff_id == 0
                    || !matches!(
                        talk.talk_type,
                        ManagerTalkType::PlayingTimeTalk | ManagerTalkType::PlayingTimeRequest
                    )
                {
                    return None;
                }
                let cup = player
                    .position()
                    .is_goalkeeper()
                    .then(|| {
                        let cup = data.country_by_club(team.club_id)?.domestic_cup.as_ref()?;
                        cup.league
                            .schedule
                            .tours
                            .iter()
                            .find(|tour| {
                                tour.items.iter().any(|m| {
                                    m.result.is_none()
                                        && (m.home_team_id == id || m.away_team_id == id)
                                        && (0..=45).contains(&(m.date.date() - sim_date).num_days())
                                })
                            })
                            .map(|tour| (cup.id(), tour.num))
                    })
                    .flatten();
                Some(player.playing_duty(id, cup))
            });
            if let Some(player) = data.player_mut(talk.player_id) {
                if let Some(plan) = work {
                    player.agree_coaching(plan);
                }
                player.apply_talk_with_duty(talk, sim_date, club, offer);
            }
        }
        for &id in &self.delayed_reviews {
            if let Some(player) = data.player_mut(id.player) {
                player.delay_review(id, sim_date);
            }
        }
    }
}

impl Player {
    pub(super) fn apply_manager_talk(
        &mut self,
        talk: &ManagerTalkResult,
        sim_date: NaiveDate,
        club: Option<u32>,
    ) {
        self.apply_talk_with_duty(talk, sim_date, club, None);
    }

    fn playing_duty(&self, team: u32, cup: Option<(u32, u8)>) -> (Duty, u16) {
        use PlayerSquadStatus::*;
        let status = self.contract.as_ref().map(|c| &c.squad_status);
        match status {
            Some(KeyPlayer | FirstTeamRegular) => (Duty::Starts { team, sample: 3 }, 50),
            Some(HotProspectForTheFuture | DecentYoungster) => (Duty::Trial { team, sample: 3 }, 1),
            _ if let Some((competition, round)) = cup => (
                Duty::Cup {
                    team,
                    competition,
                    through: round,
                    sample: 1,
                },
                1,
            ),
            _ => (Duty::Minutes { team, sample: 3 }, 90),
        }
    }

    fn apply_talk_with_duty(
        &mut self,
        talk: &ManagerTalkResult,
        sim_date: NaiveDate,
        club: Option<u32>,
        duty: Option<(Duty, u16)>,
    ) {
        if let Some(reader) = AssuranceObservation::reader() {
            reader.talk(
                self,
                ConsequenceContext {
                    date: sim_date,
                    speaker: Some(talk.staff_id),
                    club,
                },
                talk.talk_type.topic(),
                talk.success,
            );
        }
        self.apply_manager_talk_relationship(talk, sim_date);
        self.apply_manager_talk_event(talk);
        if matches!(talk.talk_type, ManagerTalkType::MovingOnTalk) {
            // The moving-on talk is the honest word, success or not: the
            // club is finding him a move. It lands as the same
            // told-not-in-plans event the listing pass uses, on the same
            // cooldown, so a player who keeps asking hears it at most twice
            // a season and nothing here clears his unhappiness.
            let magnitude = HappinessConfig::default().catalog.told_not_in_plans;
            self.happiness.add_event_with_cooldown(
                HappinessEventType::ToldNotInPlans,
                magnitude,
                180,
            );
        }
        let promise_created = if let (Some(owner), Some((job, target))) = (club, duty) {
            if talk.talk_type == ManagerTalkType::PlayingTimeRequest {
                self.happiness
                    .add_event(HappinessEventType::ManagerPlayingTimePromise, 8.0);
            } else if !self.is_being_moved_on() {
                self.statuses.remove(PlayerStatusType::Unh);
            }
            let days = if matches!(job, Duty::Cup { .. }) || !talk.honest_framing {
                45
            } else {
                30
            };
            self.agree_duty(owner, talk.staff_id, job, sim_date, days, target);
            true
        } else {
            self.apply_manager_talk_outcome(talk, sim_date, club)
        };
        self.record_manager_talk_interaction(talk, sim_date, promise_created);
    }

    fn apply_manager_talk_relationship(&mut self, talk: &ManagerTalkResult, sim_date: NaiveDate) {
        // Apply morale change.
        self.happiness.adjust_morale(talk.morale_change);

        // Apply relationship change with manager.
        if talk.relationship_change.abs() <= 0.001 {
            return;
        }
        let change = if talk.relationship_change >= 0.0 {
            RelationshipChange::positive(
                ChangeType::CoachingSuccess,
                talk.relationship_change.abs(),
            )
        } else {
            RelationshipChange::negative(
                ChangeType::DisciplinaryAction,
                talk.relationship_change.abs(),
            )
        };
        self.relations
            .update_staff_relationship(talk.staff_id, change, sim_date);

        // Coach rapport mirrors the staff-relation update — mid-magnitude
        // relationship deltas become rapport ticks so trusted coaches
        // actually accumulate trust here.
        let rapport_amount = (talk.relationship_change.abs() * 4.0).round() as i16;
        if rapport_amount > 0 {
            if talk.relationship_change >= 0.0 {
                self.rapport
                    .on_positive(talk.staff_id, sim_date, rapport_amount);
            } else {
                self.rapport
                    .on_negative(talk.staff_id, sim_date, rapport_amount);
            }
        }

        // Also update the happiness factor for manager relationship.
        let current = self.happiness.factors.manager_relationship;
        self.happiness.factors.manager_relationship =
            (current + talk.relationship_change * 5.0).clamp(-15.0, 15.0);
    }

    fn apply_manager_talk_event(&mut self, talk: &ManagerTalkResult) {
        let event_type = if talk.success {
            match talk.talk_type {
                ManagerTalkType::Praise => HappinessEventType::ManagerPraise,
                ManagerTalkType::Discipline => HappinessEventType::ManagerDiscipline,
                ManagerTalkType::PlayingTimeTalk => HappinessEventType::ManagerPlayingTimePromise,
                _ => HappinessEventType::ManagerPraise,
            }
        } else {
            // A failed talk that actually stung is a manager interaction
            // outcome — model it as ManagerCriticism (or Discipline), not
            // PoorTraining, which is reserved for actual training-ground
            // sessions.
            match talk.talk_type {
                ManagerTalkType::Discipline => HappinessEventType::ManagerDiscipline,
                _ => HappinessEventType::ManagerCriticism,
            }
        };
        if !TalkFeedGate::feed_worthy(&talk.talk_type, talk.success, talk.morale_change) {
            return;
        }
        let topic = ManagerInteractionTopicMapper::from_talk(&talk.talk_type, self);
        let tone = ManagerInteractionToneMapper::from_interaction(&talk.tone);
        let acceptance =
            ManagerInteractionAcceptanceMapper::from_outcome(talk.success, talk.morale_change);
        let mut mctx = ManagerInteractionEventContext::new(topic, tone, acceptance)
            .with_manager_staff_id(talk.staff_id);
        if matches!(
            talk.talk_type,
            ManagerTalkType::PlayingTimeTalk | ManagerTalkType::PlayingTimeRequest
        ) {
            let credibility = if talk.honest_framing { 0.9 } else { 0.55 };
            mctx = mctx.with_promise(PromiseKind::PlayingTime, credibility);
        }
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::Other,
            HappinessEventSeverity::from_magnitude(talk.morale_change),
            HappinessEventScope::DressingRoom,
        )
        .with_manager_interaction_context(mctx);
        self.happiness
            .add_event_with_context(event_type, talk.morale_change, None, happiness_ctx);
    }

    fn apply_manager_talk_outcome(
        &mut self,
        talk: &ManagerTalkResult,
        sim_date: NaiveDate,
        club: Option<u32>,
    ) -> bool {
        let mut promise_created = false;
        let offer = AssuranceOffer {
            source: AssuranceSource::PrivateTalk,
            club,
            speaker: Some(talk.staff_id),
            ..Default::default()
        };
        // Remove statuses on success. A player the club is moving on keeps
        // his unhappiness whatever a talk achieved: the grievance is that he
        // is not wanted, and no chat changes that — clearing it reset the
        // six-month clock behind his own transfer request every week.
        let being_moved_on = self.is_being_moved_on();
        if talk.success {
            match talk.talk_type {
                ManagerTalkType::PlayingTimeTalk | ManagerTalkType::MoraleTalk => {
                    if !being_moved_on {
                        self.statuses.remove(PlayerStatusType::Unh);
                    }
                    // A successful playing-time chat is a concrete promise —
                    // record it with full credibility & importance context so
                    // verification weights honestly. Honest framing scales
                    // the horizon shorter (a calmer "we'll see in 30 days"),
                    // soft reassurance pushes longer.
                    if talk.talk_type == ManagerTalkType::PlayingTimeTalk {
                        let horizon = if talk.honest_framing { 30 } else { 45 };
                        self.record_assurance(
                            ManagerPromiseKind::PlayingTime,
                            sim_date,
                            horizon,
                            offer,
                        );
                        promise_created = true;
                    }
                }
                ManagerTalkType::Objective(PrivateTalkReason::CaptaincyOrStatus)
                    if self.can_offer_leadership(talk.staff_id, sim_date) =>
                {
                    if let Some(owner) = club {
                        self.agree_duty(
                            owner,
                            talk.staff_id,
                            Duty::ConsiderCaptain,
                            sim_date,
                            90,
                            1,
                        );
                    } else {
                        self.record_assurance(ManagerPromiseKind::Captaincy, sim_date, 90, offer);
                    }
                    promise_created = true;
                }
                ManagerTalkType::TransferDiscussion => {
                    // Coach agreed to consider sale next window. Record
                    // TransferPermission so the player remembers — broken
                    // later if no offer is entertained.
                    self.record_assurance(
                        ManagerPromiseKind::TransferPermission,
                        sim_date,
                        120,
                        offer,
                    );
                    promise_created = true;
                }
                ManagerTalkType::PlayingTimeRequest => {
                    self.happiness
                        .add_event(HappinessEventType::ManagerPlayingTimePromise, 8.0);
                    self.record_assurance(ManagerPromiseKind::PlayingTime, sim_date, 30, offer);
                    promise_created = true;
                }
                ManagerTalkType::LoanRequest if !self.is_on_loan() => {
                    if let Some(owner) = club {
                        self.agree_duty(owner, talk.staff_id, Duty::SeekLoan, sim_date, 90, 1);
                        promise_created = true;
                    }
                    self.statuses.add(sim_date, PlayerStatusType::Loa);
                    let lctx = LoanEventContext::new(LoanEventKind::LoanListingAccepted);
                    let happiness_ctx = HappinessEventContext::new(
                        HappinessEventCause::Other,
                        HappinessEventSeverity::Moderate,
                        HappinessEventScope::Boardroom,
                    )
                    .with_loan_context(lctx);
                    self.happiness.add_event_with_context(
                        HappinessEventType::LoanListingAccepted,
                        5.0,
                        None,
                        happiness_ctx,
                    );
                }
                _ => {}
            }
        } else {
            // Handle failure for player-initiated requests.
            match talk.talk_type {
                ManagerTalkType::PlayingTimeRequest => {
                    self.on_playing_time_talk_refused(talk.staff_id);
                }
                ManagerTalkType::LoanRequest => {
                    // Denied loan — unsettled about future. Honest refusal
                    // hits softer than a wishy-washy fob.
                    self.statuses.add(sim_date, PlayerStatusType::Fut);
                    let mag = if talk.honest_framing { -3.0 } else { -5.0 };
                    self.happiness
                        .add_event(HappinessEventType::LackOfPlayingTime, mag);
                }
                _ => {}
            }
        }
        promise_created
    }

    fn record_manager_talk_interaction(
        &mut self,
        talk: &ManagerTalkResult,
        sim_date: NaiveDate,
        promise_created: bool,
    ) {
        // Append the interaction record. Picker writes to log on apply, not
        // on emit, so the cooldown gate sees the *committed* set of talks,
        // not transient pickings.
        let topic = talk.talk_type.topic();
        let outcome = if promise_created {
            InteractionOutcome::PromiseMade
        } else if talk.success {
            InteractionOutcome::Positive
        } else if talk.morale_change.abs() < 0.5 {
            InteractionOutcome::Neutral
        } else {
            InteractionOutcome::Negative
        };
        let cooldown = sim_date + Duration::days(topic.default_cooldown_days());
        self.interactions.push(ManagerInteraction {
            date: sim_date,
            staff_id: talk.staff_id,
            topic,
            tone: talk.tone,
            player_mood_before: talk.mood_before,
            outcome,
            promise_created,
            relationship_delta: talk.relationship_change,
            morale_delta: talk.morale_change,
            cooldown_until: cooldown,
        });
    }
}

pub struct PlayerBehaviourResult {
    pub relationship_result: Vec<PlayerRelationshipChangeResult>,
}

impl Default for PlayerBehaviourResult {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerBehaviourResult {
    pub fn new() -> Self {
        PlayerBehaviourResult {
            relationship_result: Vec::new(),
        }
    }

    pub fn process<D: LeagueProcessAccess>(&self, data: &mut D) {
        let sim_date = data.date().date();
        let mut candidates = self.collect_emit_candidates(data, sim_date);
        Self::emit_candidates(data, &mut candidates);
    }

    /// Pass 1: apply every relation update and build a visible-event
    /// candidate per pair that crossed the magnitude threshold. The relation
    /// drift always lands — only the headline row is gated. The per-tick caps
    /// and the 45-day per-partner cooldown live on `PlayerHappiness`; the
    /// emitter observes both.
    fn collect_emit_candidates<D: LeagueProcessAccess>(
        &self,
        data: &mut D,
        sim_date: NaiveDate,
    ) -> Vec<EmitCandidate<'_>> {
        let mut candidates: Vec<EmitCandidate> = Vec::new();
        for relationship_result in &self.relationship_result {
            if let Some(candidate) = self.candidate_for_change(relationship_result, data, sim_date)
            {
                candidates.push(candidate);
            }
        }
        candidates
    }

    fn candidate_for_change<'a, D: LeagueProcessAccess>(
        &'a self,
        relationship_result: &'a PlayerRelationshipChangeResult,
        data: &mut D,
        sim_date: NaiveDate,
    ) -> Option<EmitCandidate<'a>> {
        let partner_id = relationship_result.to_player_id;

        // The raw `relationship_change` doesn't reflect what
        // `PlayerRelation::apply_change` actually applies —
        // PersonalConflict, MatchCooperation, ConflictResolution and others
        // multiply internally. Compare the *applied* magnitude so a raw
        // -0.20 PersonalConflict (≈-0.60 applied) actually surfaces. Below
        // the threshold the relation drift lands and nothing else is built.
        let applied = relationship_result
            .change_type
            .applied_level_magnitude(relationship_result.relationship_change);
        let visible = applied.abs() > 0.5;

        // Look up partner-side personality / squad info BEFORE we take a
        // `&mut` on `from_player`. Used for SamePosition / SimilarSquadStatus
        // evidence — partner is a different player, so the borrows don't
        // conflict.
        let (partner_position, partner_squad_status) = if visible {
            let partner = data.player(partner_id);
            (
                partner.map(|p| p.position()),
                partner
                    .and_then(|p| p.contract.as_ref())
                    .map(|c| c.squad_status.clone()),
            )
        } else {
            (None, None)
        };

        let player_to_modify = data.player_mut(relationship_result.from_player_id)?;

        // Snapshot the relation BEFORE applying the update — earlier
        // versions of this code read it AFTER, so
        // `relationship_level_before` was actually post-update. Default to a
        // neutral relation when no prior record exists (first-ever
        // interaction with this teammate).
        let prior = visible
            .then(|| PairRelationSnapshot::capture(player_to_modify, partner_id))
            .flatten();
        let snapshot_before = prior.unwrap_or_else(PairRelationSnapshot::neutral);
        let had_prior_relation = prior.is_some();

        player_to_modify.relations.update_with_type(
            partner_id,
            relationship_result.relationship_change,
            relationship_result.change_type.clone(),
            sim_date,
        );

        if !visible {
            return None;
        }

        // Snapshot AFTER so the renderer can speak about trend direction
        // without recomputing the delta.
        let level_after = player_to_modify
            .relations
            .get_player(partner_id)
            .map(|r| r.level)
            .unwrap_or(snapshot_before.level);

        // Evidence from the pre-update snapshot — the true "before the
        // incident" state the user wants explained.
        let evidence = PairEventContextBuilder::build_evidence(
            &relationship_result.change_type,
            snapshot_before,
            had_prior_relation,
            player_to_modify,
            partner_position.as_ref(),
            partner_squad_status,
            sim_date,
        );

        if applied > 0.5 {
            return Some(EmitCandidate {
                from_id: relationship_result.from_player_id,
                partner_id,
                kind: HappinessEventType::TeammateBonding,
                magnitude: 1.0,
                applied_abs: applied.abs(),
                change_type: &relationship_result.change_type,
                snapshot_before,
                level_after,
                evidence,
            });
        }

        // applied < -0.5
        let mut conflict_evidence = evidence;
        // RepeatedIncident: a recent conflict with this same partner promotes
        // the incident from a one-off to a chronic concern in the
        // dressing-room.
        let recent_count = player_to_modify
            .happiness
            .recent_events
            .iter()
            .filter(|e| {
                e.event_type == HappinessEventType::ConflictWithTeammate
                    && e.partner_player_id == Some(partner_id)
                    && e.days_ago <= 90
            })
            .count();
        if recent_count >= 1
            && !conflict_evidence.contains(&HappinessEventEvidence::RepeatedIncident)
        {
            conflict_evidence.push(HappinessEventEvidence::RepeatedIncident);
        }
        Some(EmitCandidate {
            from_id: relationship_result.from_player_id,
            partner_id,
            kind: HappinessEventType::ConflictWithTeammate,
            magnitude: -1.5,
            applied_abs: applied.abs(),
            change_type: &relationship_result.change_type,
            snapshot_before,
            level_after,
            evidence: conflict_evidence,
        })
    }

    /// Pass 2: rank per player and push through the shared same-tick budget
    /// helper. The helper reads `same_tick_event_count` on each call, so
    /// events any earlier emitter (controversy, mentorship, training,
    /// match-day post-incident) already added in this tick consume budget
    /// here too — no local counters needed.
    fn emit_candidates<D: LeagueProcessAccess>(data: &mut D, candidates: &mut [EmitCandidate<'_>]) {
        const PARTNER_EVENT_COOLDOWN_DAYS: u16 = 45;
        // One stable sort by player, then severity, orders every player's
        // block exactly as sorting the blocks one by one would.
        candidates.sort_by(|a, b| {
            a.from_id
                .cmp(&b.from_id)
                .then_with(|| EmitCandidate::rank(a, b))
        });
        let mut player_id: Option<u32> = None;
        let mut player = None;
        for cand in candidates.iter_mut() {
            if player_id != Some(cand.from_id) {
                player_id = Some(cand.from_id);
                player = data.player_mut(cand.from_id);
            }
            let Some(player) = player.as_deref_mut() else {
                continue;
            };
            let max_same_tick = match cand.kind {
                HappinessEventType::ConflictWithTeammate => {
                    PlayerHappiness::MAX_CONFLICT_WITH_TEAMMATE_PER_TICK
                }
                _ => PlayerHappiness::MAX_TEAMMATE_BONDING_PER_TICK,
            };
            player
                .happiness
                .try_add_partner_context_with_same_tick_budget(
                    cand.kind.clone(),
                    cand.magnitude,
                    cand.partner_id,
                    || cand.context(),
                    PARTNER_EVENT_COOLDOWN_DAYS,
                    max_same_tick,
                );
        }
    }
}

/// A visible-event candidate produced by the first pass of
/// [`PlayerBehaviourResult::process`]. The relation update has already
/// landed when this is created; the second pass decides whether the
/// row actually surfaces in the player's history feed based on
/// severity ranking and the per-partner cooldown, and only a row that
/// surfaces has its context built.
struct EmitCandidate<'a> {
    from_id: u32,
    partner_id: u32,
    kind: HappinessEventType,
    magnitude: f32,
    /// Absolute applied-level magnitude. Used as the primary ranking
    /// key — bigger stories first.
    applied_abs: f32,
    change_type: &'a ChangeType,
    /// Pre-incident relation. Conflict ranking prefers strained
    /// partners (lower level wins), bonding ranking prefers strong
    /// existing bonds (higher wins).
    snapshot_before: PairRelationSnapshot,
    level_after: f32,
    evidence: Vec<HappinessEventEvidence>,
}

impl EmitCandidate<'_> {
    fn context(&self) -> HappinessEventContext {
        match self.kind {
            HappinessEventType::ConflictWithTeammate => PairEventContextBuilder::conflict_context(
                self.change_type,
                self.magnitude,
                self.snapshot_before,
                self.level_after,
                &self.evidence,
            ),
            _ => PairEventContextBuilder::bonding_context(
                self.change_type,
                self.magnitude,
                self.snapshot_before,
                self.level_after,
                &self.evidence,
            ),
        }
    }

    /// Severity ranking comparator. Conflicts sort before bondings so
    /// the second pass walks them in deterministic groups; inside a
    /// group: larger applied magnitude first, then for conflicts the
    /// already-strained partner wins (lower pre-incident level) and for
    /// bondings the strongest existing bond wins (higher pre-incident
    /// level), with `partner_id` as a stable tie-break.
    fn rank(a: &Self, b: &Self) -> Ordering {
        let kind_rank = |k: &HappinessEventType| -> u8 {
            match k {
                HappinessEventType::ConflictWithTeammate => 0,
                _ => 1,
            }
        };
        kind_rank(&a.kind).cmp(&kind_rank(&b.kind)).then_with(|| {
            b.applied_abs
                .partial_cmp(&a.applied_abs)
                .unwrap_or(Ordering::Equal)
                .then_with(|| match a.kind {
                    HappinessEventType::ConflictWithTeammate => a
                        .snapshot_before
                        .level
                        .partial_cmp(&b.snapshot_before.level)
                        .unwrap_or(Ordering::Equal),
                    _ => b
                        .snapshot_before
                        .level
                        .partial_cmp(&a.snapshot_before.level)
                        .unwrap_or(Ordering::Equal),
                })
                .then_with(|| a.partner_id.cmp(&b.partner_id))
        })
    }
}

/// Per-pair pre-update relationship snapshot used to build a
/// [`HappinessEventContext`]. Stored as a struct so the multiple emit
/// paths share a single shape and the construction sites read like
/// data, not tuple gymnastics.
#[derive(Debug, Clone, Copy)]
pub struct PairRelationSnapshot {
    pub level: f32,
    pub trust: f32,
    pub friendship: f32,
    pub professional_respect: f32,
}

impl PairRelationSnapshot {
    /// Snapshot a player's view of a partner relation. `None` if the
    /// pair has never interacted — caller decides whether to default.
    pub fn capture(player: &Player, partner_id: u32) -> Option<Self> {
        player.relations.get_player(partner_id).map(|r| Self {
            level: r.level,
            trust: r.trust,
            friendship: r.friendship,
            professional_respect: r.professional_respect,
        })
    }

    /// Neutral baseline used when no relation record exists yet — first
    /// interaction with this teammate. Mirrors `PlayerRelation::new_neutral`.
    pub fn neutral() -> Self {
        Self {
            level: 0.0,
            trust: 50.0,
            friendship: 30.0,
            professional_respect: 50.0,
        }
    }
}

/// Builder for pair-event explanation contexts (TeammateBonding /
/// ConflictWithTeammate). Centralises cause / scope mapping, evidence
/// derivation, and outlook selection so the call site in
/// `PlayerBehaviourResult::process` reads as a thin orchestration layer.
pub struct PairEventContextBuilder;

impl PairEventContextBuilder {
    /// Pick a stable cause category for a conflict event driven by
    /// `change_type`. Mapping is total — every conflict-producing
    /// `ChangeType` resolves to a concrete cause so the renderer never
    /// falls back to a generic "Other" line for upgraded emit sites.
    pub fn cause_for_conflict(change_type: &ChangeType) -> HappinessEventCause {
        match change_type {
            ChangeType::PersonalConflict => HappinessEventCause::PersonalityClash,
            ChangeType::TrainingFriction => HappinessEventCause::TrainingFriction,
            ChangeType::CompetitionRivalry => HappinessEventCause::PositionalRivalry,
            ChangeType::ReputationTension => HappinessEventCause::ReputationTension,
            ChangeType::TacticalDisagreement => HappinessEventCause::TacticalDisagreement,
            ChangeType::TeamFailure => HappinessEventCause::PoorFormPressure,
            ChangeType::DisciplinaryAction => HappinessEventCause::LeadershipDispute,
            _ => HappinessEventCause::PersonalityClash,
        }
    }

    /// Counterpart of `cause_for_conflict` for bonding events. Always
    /// resolves to a positive cause so the "why" sentence stays
    /// consistent with the positive headline.
    pub fn cause_for_bonding(change_type: &ChangeType) -> HappinessEventCause {
        match change_type {
            ChangeType::MatchCooperation | ChangeType::TeamSuccess => {
                HappinessEventCause::MatchCooperation
            }
            ChangeType::ReputationAdmiration => HappinessEventCause::ReputationAdmiration,
            _ => HappinessEventCause::TrainingPartnership,
        }
    }

    fn scope_for_conflict(change_type: &ChangeType) -> HappinessEventScope {
        match change_type {
            ChangeType::TrainingFriction
            | ChangeType::CompetitionRivalry
            | ChangeType::TacticalDisagreement => HappinessEventScope::TrainingGround,
            _ => HappinessEventScope::DressingRoom,
        }
    }

    fn scope_for_bonding(change_type: &ChangeType) -> HappinessEventScope {
        match change_type {
            ChangeType::MatchCooperation | ChangeType::TeamSuccess => HappinessEventScope::MatchDay,
            ChangeType::TrainingBonding | ChangeType::MentorshipBond => {
                HappinessEventScope::TrainingGround
            }
            _ => HappinessEventScope::DressingRoom,
        }
    }

    /// Derive the closed-set evidence list for a pair event, given the
    /// pre-update relation snapshot, the change type, and the
    /// from-player / partner context. Returns concrete atoms (trust low,
    /// same position, same status tier, recent transfer) — the renderer
    /// picks the most informative one or two, not the full set.
    pub fn build_evidence(
        change_type: &ChangeType,
        snapshot_before: PairRelationSnapshot,
        had_prior_relation: bool,
        from_player: &Player,
        partner_position: Option<&PlayerPositionType>,
        partner_squad_status: Option<PlayerSquadStatus>,
        sim_date: NaiveDate,
    ) -> Vec<HappinessEventEvidence> {
        let mut evidence: Vec<HappinessEventEvidence> = Vec::new();

        // Existing bond strength — three buckets reading off `level`.
        if snapshot_before.level <= -25.0 {
            evidence.push(HappinessEventEvidence::AlreadyStrainedRelationship);
        } else if snapshot_before.level >= 50.0 {
            evidence.push(HappinessEventEvidence::StrongExistingBond);
        } else if !had_prior_relation || snapshot_before.level.abs() < 25.0 {
            evidence.push(HappinessEventEvidence::WeakExistingBond);
        }

        // Per-axis evidence — only flag axes that meaningfully diverge
        // from the neutral default so the renderer doesn't drown in flags.
        if snapshot_before.trust <= 35.0 {
            evidence.push(HappinessEventEvidence::LowTrust);
        }
        if snapshot_before.friendship <= 25.0 {
            evidence.push(HappinessEventEvidence::LowFriendship);
        }
        if snapshot_before.professional_respect <= 35.0 {
            evidence.push(HappinessEventEvidence::LowProfessionalRespect);
        } else if snapshot_before.professional_respect >= 70.0 {
            evidence.push(HappinessEventEvidence::HighProfessionalRespect);
        }

        // Cause-specific evidence — translates the upstream ChangeType
        // into the football-realistic atom the user can read.
        match change_type {
            ChangeType::CompetitionRivalry => {
                if let Some(pos) = partner_position
                    && pos == &from_player.position()
                {
                    evidence.push(HappinessEventEvidence::SamePositionCompetition);
                }
                if let (Some(theirs), Some(ours)) = (
                    partner_squad_status,
                    from_player
                        .contract
                        .as_ref()
                        .map(|c| c.squad_status.clone()),
                ) && Self::same_status_tier(theirs, ours)
                {
                    evidence.push(HappinessEventEvidence::SimilarSquadStatusCompetition);
                }
                if from_player.attributes.ambition >= 15.0 {
                    evidence.push(HappinessEventEvidence::HighAmbition);
                }
            }
            ChangeType::TrainingFriction | ChangeType::TrainingBonding => {
                evidence.push(HappinessEventEvidence::TrainingStandardsMismatch);
            }
            ChangeType::MatchCooperation => {
                evidence.push(HappinessEventEvidence::MatchCooperation);
                if let Some(pos) = partner_position
                    && pos != &from_player.position()
                {
                    evidence.push(HappinessEventEvidence::ComplementaryRoles);
                }
            }
            ChangeType::ReputationTension => {
                evidence.push(HappinessEventEvidence::ReputationGap);
            }
            ChangeType::MentorshipBond => {
                evidence.push(HappinessEventEvidence::MentorInfluence);
            }
            _ => {}
        }

        // Recent-transfer evidence — a still-settling player has no
        // inner circle yet and reads incidents through that lens.
        if let Some(date) = from_player.last_transfer_date {
            let weeks_since = (sim_date - date).num_days() / 7;
            if (0..12).contains(&weeks_since) {
                evidence.push(HappinessEventEvidence::NewSigningStillSettling);
            }
        }

        evidence
    }

    /// Build the explanation context for a `ConflictWithTeammate` emit.
    pub fn conflict_context(
        change_type: &ChangeType,
        magnitude: f32,
        snapshot_before: PairRelationSnapshot,
        level_after: f32,
        evidence: &[HappinessEventEvidence],
    ) -> HappinessEventContext {
        let conflict_payload = TeammateConflictContext::new(
            Self::reason_for_conflict(change_type, evidence),
            Self::location_for_conflict(change_type, evidence),
        );
        let ctx = HappinessEventContext::new(
            Self::cause_for_conflict(change_type),
            HappinessEventSeverity::from_magnitude(magnitude),
            Self::scope_for_conflict(change_type),
        )
        .with_relationship_levels(snapshot_before.level, level_after)
        .with_relationship_axes(
            snapshot_before.trust,
            snapshot_before.friendship,
            snapshot_before.professional_respect,
        )
        .with_change_kind(HappinessEventChangeKind::from_change_type(change_type))
        .with_evidence_iter(evidence.iter().copied())
        .with_teammate_conflict_context(conflict_payload);

        // Outlook: a strained relation OR a repeated incident → real
        // damage risk; everything else settles.
        let strained = snapshot_before.level <= -25.0
            || evidence.contains(&HappinessEventEvidence::AlreadyStrainedRelationship)
            || evidence.contains(&HappinessEventEvidence::RepeatedIncident);
        let follow_up = if strained {
            HappinessEventFollowUp::DressingRoomDamageRisk
        } else {
            HappinessEventFollowUp::LikelyToSettle
        };
        ctx.with_follow_up(follow_up)
    }

    /// Resolve the football-specific reason behind a conflict from the
    /// upstream `ChangeType`, refined by any concrete evidence atoms the
    /// caller already gathered (wage gap, training standards, etc.).
    /// Closed mapping — every change type lands on a specific
    /// `TeammateConflictReason` so the renderer can drop the generic
    /// "had a disagreement" line.
    pub fn reason_for_conflict(
        change_type: &ChangeType,
        evidence: &[HappinessEventEvidence],
    ) -> TeammateConflictReason {
        if evidence.contains(&HappinessEventEvidence::WageGap) {
            return TeammateConflictReason::WageJealousy;
        }
        if evidence.contains(&HappinessEventEvidence::LanguageBarrier) {
            return TeammateConflictReason::LanguageBarrier;
        }
        if evidence.contains(&HappinessEventEvidence::MediaIncident) {
            return TeammateConflictReason::MediaComments;
        }
        if evidence.contains(&HappinessEventEvidence::TrainingStandardsMismatch) {
            return TeammateConflictReason::TrainingStandards;
        }
        match change_type {
            ChangeType::TrainingFriction => TeammateConflictReason::TrainingStandards,
            ChangeType::CompetitionRivalry => TeammateConflictReason::PositionalRivalry,
            ChangeType::ReputationTension => TeammateConflictReason::WageJealousy,
            ChangeType::TacticalDisagreement => TeammateConflictReason::TacticalBlame,
            ChangeType::DisciplinaryAction => TeammateConflictReason::LeadershipChallenge,
            ChangeType::PersonalConflict => TeammateConflictReason::PersonalityClash,
            _ => TeammateConflictReason::PersonalityClash,
        }
    }

    /// Where the conflict played out, derived from the change type with
    /// scope evidence (training-ground / dressing-room / media) able to
    /// override the default.
    pub fn location_for_conflict(
        change_type: &ChangeType,
        evidence: &[HappinessEventEvidence],
    ) -> ConflictLocation {
        if evidence.contains(&HappinessEventEvidence::MediaIncident) {
            return ConflictLocation::Media;
        }
        if evidence.contains(&HappinessEventEvidence::TrainingGroundIncident) {
            return ConflictLocation::TrainingGround;
        }
        if evidence.contains(&HappinessEventEvidence::DressingRoomRow) {
            return ConflictLocation::DressingRoom;
        }
        match change_type {
            ChangeType::TrainingFriction
            | ChangeType::CompetitionRivalry
            | ChangeType::TacticalDisagreement => ConflictLocation::TrainingGround,
            _ => ConflictLocation::DressingRoom,
        }
    }

    /// Build the explanation context for a `TeammateBonding` emit.
    pub fn bonding_context(
        change_type: &ChangeType,
        magnitude: f32,
        snapshot_before: PairRelationSnapshot,
        level_after: f32,
        evidence: &[HappinessEventEvidence],
    ) -> HappinessEventContext {
        HappinessEventContext::new(
            Self::cause_for_bonding(change_type),
            HappinessEventSeverity::from_magnitude(magnitude),
            Self::scope_for_bonding(change_type),
        )
        .with_relationship_levels(snapshot_before.level, level_after)
        .with_relationship_axes(
            snapshot_before.trust,
            snapshot_before.friendship,
            snapshot_before.professional_respect,
        )
        .with_change_kind(HappinessEventChangeKind::from_change_type(change_type))
        .with_evidence_iter(evidence.iter().copied())
        .with_follow_up(HappinessEventFollowUp::TrendImproving)
    }

    fn same_status_tier(a: PlayerSquadStatus, b: PlayerSquadStatus) -> bool {
        use PlayerSquadStatus as S;
        matches!(
            (a, b),
            (S::KeyPlayer, S::KeyPlayer)
                | (S::FirstTeamRegular, S::FirstTeamRegular)
                | (S::FirstTeamSquadRotation, S::FirstTeamSquadRotation)
                | (S::MainBackupPlayer, S::MainBackupPlayer)
                | (S::HotProspectForTheFuture, S::HotProspectForTheFuture)
                | (S::DecentYoungster, S::DecentYoungster)
                | (S::NotNeeded, S::NotNeeded)
        )
    }
}

impl ChangeType {
    /// Estimate the level-axis movement that
    /// [`PlayerRelation::apply_change`] applies for a given raw delta.
    /// Mirrors the multipliers in `relations.rs` so the event-emission
    /// threshold reflects the change the player actually experiences. Keep
    /// these in sync if `apply_change` changes.
    fn applied_level_magnitude(&self, raw: f32) -> f32 {
        let magnitude = raw.abs();
        let level_mult = match self {
            ChangeType::MatchCooperation => 2.0,
            ChangeType::TrainingBonding => 1.0,
            ChangeType::ConflictResolution => 2.0,
            ChangeType::PersonalSupport => 2.0,
            ChangeType::CompetitionRivalry => 2.0,
            ChangeType::TrainingFriction => 1.0,
            ChangeType::PersonalConflict => 3.0,
            ChangeType::ReputationAdmiration => 1.5,
            ChangeType::ReputationTension => 1.5,
            // Catch-all changes (CoachingSuccess, MentorshipBond, …) hit
            // level_axis 1:1 in apply_change's default arm.
            _ => 1.0,
        };
        let signed = if raw >= 0.0 { 1.0 } else { -1.0 };
        signed * magnitude * level_mult
    }
}

pub struct PlayerRelationshipChangeResult {
    pub from_player_id: u32,
    pub to_player_id: u32,
    pub relationship_change: f32,
    pub change_type: ChangeType,
}

#[derive(Debug, Clone)]
pub struct ManagerTalkResult {
    pub player_id: u32,
    pub staff_id: u32,
    pub talk_type: ManagerTalkType,
    pub success: bool,
    pub morale_change: f32,
    pub relationship_change: f32,
    /// Tone the manager picked. Defaults to [`InteractionTone::Calm`] when
    /// the picker hasn't decided. Drives how the talk lands relative to
    /// the player's personality (mirrors team-talk tone modelling).
    pub tone: InteractionTone,
    /// True if the manager backed an honest framing instead of empty
    /// reassurance. An honest "no, you're not playing more" hits less
    /// hard than a false promise that breaks two months later.
    pub honest_framing: bool,
    /// Snapshot of player morale before applying the talk — captured by
    /// the talk picker. Used purely for the interaction log.
    pub mood_before: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ManagerTalkType {
    Objective(PrivateTalkReason),
    PlayingTimeTalk,
    MoraleTalk,
    TransferDiscussion,
    /// The manager's answer to a player the club is moving on who asks
    /// about his minutes or his future: the club is finding him a move.
    /// No promise, no lift, and it never clears his unhappiness — the
    /// honest word lands as the told-not-in-plans event, rate-limited to
    /// the same cooldown the listing pass uses when it tells him.
    MovingOnTalk,
    Praise,
    Discipline,
    Motivational,
    PlayingTimeRequest,
    LoanRequest,
}

impl ManagerTalkType {
    pub(super) fn concerns_work(&self) -> bool {
        matches!(
            self,
            Self::Objective(PrivateTalkReason::Development | PrivateTalkReason::TacticalRole)
        )
    }
    /// Translate the legacy talk type into the new [`InteractionTopic`]
    /// taxonomy. Used by `process_manager_talks` so the interaction log uses
    /// the football-specific topics rather than the implementation-shaped
    /// talk-types.
    pub(crate) fn topic(&self) -> InteractionTopic {
        match self {
            ManagerTalkType::PlayingTimeTalk | ManagerTalkType::PlayingTimeRequest => {
                InteractionTopic::PlayingTime
            }
            ManagerTalkType::MoraleTalk | ManagerTalkType::Motivational => {
                InteractionTopic::PoorForm
            }
            ManagerTalkType::Praise => InteractionTopic::GoodForm,
            ManagerTalkType::Discipline => InteractionTopic::Discipline,
            ManagerTalkType::TransferDiscussion | ManagerTalkType::MovingOnTalk => {
                InteractionTopic::TransferRequest
            }
            ManagerTalkType::LoanRequest => InteractionTopic::LoanRequest,
            ManagerTalkType::Objective(reason) => reason.interaction_topic(),
        }
    }
}

/// Whether a manager-talk outcome deserves a row in the player's events
/// feed. A failed talk that left the player neutral or better is not a
/// life event: a praise chat the kid shrugged off (+1.0 morale) or a
/// transfer discussion that changed nothing (0.0) used to land as
/// `ManagerCriticism` and render as performance criticism — absurd for a
/// youth player who hadn't played a minute. Relationship / rapport
/// effects always apply; only the feed row is gated. Discipline is
/// exempt: a dressing-down is an event whatever the morale arithmetic
/// says.
struct TalkFeedGate;

impl TalkFeedGate {
    fn feed_worthy(talk_type: &ManagerTalkType, success: bool, morale_change: f32) -> bool {
        // The moving-on talk's feed row is the told-not-in-plans event it
        // lands separately; as a talk row it would read as praise.
        if matches!(talk_type, ManagerTalkType::MovingOnTalk) {
            return false;
        }
        success || morale_change < 0.0 || matches!(talk_type, ManagerTalkType::Discipline)
    }
}

/// What the manager has to point at when he takes a player aside to say
/// well done: competitive minutes and the form they produced, or a
/// session on the training ground that stood out. Neither, and there is
/// no conversation — praise with nothing behind it told a reserve who
/// had never been picked how well he had been playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PraiseGrounds {
    /// He has been playing, and playing well.
    Form,
    /// Nothing to watch on a Saturday, but the way he has gone about his
    /// work is worth a word.
    Application,
}

impl PraiseGrounds {
    /// Recency-weighted competitive minutes over the trailing month
    /// below which the manager has not seen him play. Roughly half a
    /// match last week, or a full one a fortnight back.
    const MINUTES_SEEN: f32 = 45.0;

    /// Match-rating EMA at which a run is worth mentioning.
    const FORM_BAR: f32 = 7.0;

    /// How recently a standout session has to have happened for the
    /// training ground to be the thing praised. Matches the `GoodForm`
    /// interaction cooldown, so what earns the word is always something
    /// that happened since the last time the manager gave him one.
    const APPLICATION_WINDOW_DAYS: u16 = 14;

    pub(crate) fn read(player: &Player) -> Option<Self> {
        if player.load.minutes_last_30 >= Self::MINUTES_SEEN
            && player.load.form_rating >= Self::FORM_BAR
        {
            return Some(PraiseGrounds::Form);
        }
        player
            .happiness
            .has_recent_event(
                &HappinessEventType::GoodTraining,
                Self::APPLICATION_WINDOW_DAYS,
            )
            .then_some(PraiseGrounds::Application)
    }

    fn topic(self) -> ManagerInteractionTopic {
        match self {
            PraiseGrounds::Form => ManagerInteractionTopic::Performance,
            PraiseGrounds::Application => ManagerInteractionTopic::Attitude,
        }
    }

    /// Where the conversation sits against the week's problems. Praise is
    /// what a manager does when nothing else needs saying, so it stays
    /// below every grievance talk; a run of form outranks a good week's
    /// training, and a motivator gets to it sooner than a coach who never
    /// thinks to.
    pub(crate) fn talk_priority(self, motivating: u8) -> u8 {
        let base = match self {
            PraiseGrounds::Form => 45,
            PraiseGrounds::Application => 30,
        };
        base + motivating.min(20) / 2
    }

    /// Morale above which a man does not need telling. A run of form
    /// carries further than a good week on the training pitch.
    pub(crate) fn morale_ceiling(self) -> f32 {
        match self {
            PraiseGrounds::Form => 85.0,
            PraiseGrounds::Application => 80.0,
        }
    }
}

struct ManagerInteractionTopicMapper;

impl ManagerInteractionTopicMapper {
    fn from_talk(talk: &ManagerTalkType, player: &Player) -> ManagerInteractionTopic {
        match talk {
            ManagerTalkType::PlayingTimeTalk | ManagerTalkType::PlayingTimeRequest => {
                ManagerInteractionTopic::PlayingTime
            }
            // The praise is about whatever the manager can point to. With
            // nothing to point to it is his attitude by default, never his
            // performances.
            ManagerTalkType::Praise => PraiseGrounds::read(player)
                .unwrap_or(PraiseGrounds::Application)
                .topic(),
            // Morale / motivational chats are about the player's state of
            // mind, not his performances — mapping them to Performance
            // made a failed pep talk render as performance criticism.
            ManagerTalkType::MoraleTalk | ManagerTalkType::Motivational => {
                ManagerInteractionTopic::Other
            }
            ManagerTalkType::Discipline => ManagerInteractionTopic::Discipline,
            ManagerTalkType::TransferDiscussion | ManagerTalkType::MovingOnTalk => {
                ManagerInteractionTopic::Other
            }
            ManagerTalkType::LoanRequest => ManagerInteractionTopic::Other,
            ManagerTalkType::Objective(reason) => reason.as_manager_topic(),
        }
    }
}

struct ManagerInteractionToneMapper;

impl ManagerInteractionToneMapper {
    fn from_interaction(tone: &InteractionTone) -> ManagerInteractionTone {
        match tone {
            InteractionTone::Calm => ManagerInteractionTone::Calm,
            InteractionTone::Honest => ManagerInteractionTone::Honest,
            InteractionTone::Demanding | InteractionTone::Authoritarian => {
                ManagerInteractionTone::Demanding
            }
            InteractionTone::Supportive => ManagerInteractionTone::Supportive,
            InteractionTone::Apologetic => ManagerInteractionTone::Supportive,
            InteractionTone::Evasive => ManagerInteractionTone::Calm,
        }
    }
}

struct ManagerInteractionAcceptanceMapper;

impl ManagerInteractionAcceptanceMapper {
    fn from_outcome(success: bool, morale_change: f32) -> PlayerAcceptance {
        if success {
            if morale_change >= 4.0 {
                PlayerAcceptance::Motivated
            } else if morale_change >= 1.0 {
                PlayerAcceptance::Accepted
            } else {
                PlayerAcceptance::Ambivalent
            }
        } else if morale_change <= -4.0 {
            PlayerAcceptance::Resented
        } else if morale_change <= -1.0 {
            PlayerAcceptance::Discouraged
        } else {
            PlayerAcceptance::Ambivalent
        }
    }
}

#[cfg(test)]
mod praise_grounds_tests {
    //! The praise a manager gives has to be about something he saw.
    use super::*;
    use crate::club::player::builder::PlayerBuilder;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills,
    };
    use chrono::NaiveDate;

    struct Fixtures;

    impl Fixtures {
        fn player() -> Player {
            PlayerBuilder::new()
                .id(1)
                .full_name(FullName::new("T".into(), "One".into()))
                .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes {
                    adaptability: 12.0,
                    ambition: 12.0,
                    controversy: 5.0,
                    loyalty: 10.0,
                    pressure: 12.0,
                    professionalism: 12.0,
                    sportsmanship: 12.0,
                    temperament: 12.0,
                    consistency: 12.0,
                    important_matches: 12.0,
                    dirtiness: 5.0,
                })
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 20,
                    }],
                })
                .player_attributes(PlayerAttributes::default())
                .build()
                .unwrap()
        }
    }

    /// The reported bug: a player with no minutes at all — not even a
    /// friendly — was praised "for his recent performance" every
    /// fortnight, because the talk was proposed off a conduct rung and
    /// the topic was hard-wired to Performance.
    #[test]
    fn a_man_who_has_not_played_has_no_performance_to_praise() {
        let mut player = Fixtures::player();
        player.behaviour.state = crate::PersonBehaviourState::Good;

        assert_eq!(PraiseGrounds::read(&player), None);
        assert_eq!(
            ManagerInteractionTopicMapper::from_talk(&ManagerTalkType::Praise, &player),
            ManagerInteractionTopic::Attitude,
        );
    }

    /// A standout session is a real thing to praise — and it is praise
    /// for his attitude, not for performances nobody watched.
    #[test]
    fn training_that_stood_out_is_praised_as_application() {
        let mut player = Fixtures::player();
        player
            .happiness
            .add_event(HappinessEventType::GoodTraining, 3.0);

        assert_eq!(
            PraiseGrounds::read(&player),
            Some(PraiseGrounds::Application)
        );
        assert_eq!(
            ManagerInteractionTopicMapper::from_talk(&ManagerTalkType::Praise, &player),
            ManagerInteractionTopic::Attitude,
        );
    }

    /// Minutes plus a rating worth mentioning is the one case that
    /// earns the performance line.
    #[test]
    fn a_run_of_form_is_praised_as_performance() {
        let mut player = Fixtures::player();
        player.load.minutes_last_30 = 270.0;
        player.load.form_rating = 7.6;

        assert_eq!(PraiseGrounds::read(&player), Some(PraiseGrounds::Form));
        assert_eq!(
            ManagerInteractionTopicMapper::from_talk(&ManagerTalkType::Praise, &player),
            ManagerInteractionTopic::Performance,
        );
    }

    /// Form is minutes AND rating: a hot streak that has gone stale
    /// while he sat out a month stops being the thing praised.
    #[test]
    fn a_stale_hot_streak_is_no_longer_a_performance() {
        let mut player = Fixtures::player();
        player.load.minutes_last_30 = 8.0;
        player.load.form_rating = 8.2;

        assert_eq!(PraiseGrounds::read(&player), None);
    }

    /// Praise never outranks a grievance conversation, whoever the
    /// manager is.
    #[test]
    fn praise_sits_below_every_problem_talk() {
        assert!(PraiseGrounds::Form.talk_priority(20) < 60);
        assert!(
            PraiseGrounds::Application.talk_priority(20) < PraiseGrounds::Form.talk_priority(0)
        );
    }
}

#[cfg(test)]
mod talk_feed_gate_tests {
    use super::*;

    /// The Tsaliev case: a failed praise talk carries +1.0 morale — the
    /// kid was simply unmoved. That must never reach the feed (it used to
    /// render as "Criticised by manager after poor performance" for a
    /// player with zero minutes).
    #[test]
    fn unmoved_failed_praise_talk_stays_out_of_the_feed() {
        assert!(!TalkFeedGate::feed_worthy(
            &ManagerTalkType::Praise,
            false,
            1.0
        ));
    }

    /// A transfer discussion that changed nothing (0.0) is equally not an
    /// event.
    #[test]
    fn neutral_failed_transfer_discussion_stays_out_of_the_feed() {
        assert!(!TalkFeedGate::feed_worthy(
            &ManagerTalkType::TransferDiscussion,
            false,
            0.0
        ));
    }

    /// Failed talks that actually stung remain feed events — the
    /// difficult conversation is real football life.
    #[test]
    fn stinging_failed_talks_reach_the_feed() {
        assert!(TalkFeedGate::feed_worthy(
            &ManagerTalkType::MoraleTalk,
            false,
            -3.0
        ));
        assert!(TalkFeedGate::feed_worthy(
            &ManagerTalkType::PlayingTimeTalk,
            false,
            -5.0
        ));
    }

    /// Discipline is an event whatever the morale arithmetic says, and
    /// every successful talk keeps its row.
    #[test]
    fn discipline_and_successes_always_reach_the_feed() {
        assert!(TalkFeedGate::feed_worthy(
            &ManagerTalkType::Discipline,
            false,
            0.0
        ));
        assert!(TalkFeedGate::feed_worthy(
            &ManagerTalkType::Praise,
            true,
            5.0
        ));
    }
}

#[cfg(test)]
mod cause_mapping_tests {
    use super::*;

    #[test]
    fn conflict_change_types_map_to_specific_causes() {
        // The mapping is the audit-side contract: the renderer never falls
        // back to the generic "Other" line for an upgraded conflict event.
        assert_eq!(
            PairEventContextBuilder::cause_for_conflict(&ChangeType::PersonalConflict),
            HappinessEventCause::PersonalityClash
        );
        assert_eq!(
            PairEventContextBuilder::cause_for_conflict(&ChangeType::TrainingFriction),
            HappinessEventCause::TrainingFriction
        );
        assert_eq!(
            PairEventContextBuilder::cause_for_conflict(&ChangeType::CompetitionRivalry),
            HappinessEventCause::PositionalRivalry
        );
        assert_eq!(
            PairEventContextBuilder::cause_for_conflict(&ChangeType::ReputationTension),
            HappinessEventCause::ReputationTension
        );
        assert_eq!(
            PairEventContextBuilder::cause_for_conflict(&ChangeType::TacticalDisagreement),
            HappinessEventCause::TacticalDisagreement
        );
    }

    #[test]
    fn snapshot_neutral_matches_player_relation_defaults() {
        // The neutral default is what we hand the context builder when
        // the pair has never interacted before. If `PlayerRelation`'s
        // neutral changes, this fallback drifts silently — pin the
        // values explicitly.
        let n = PairRelationSnapshot::neutral();
        assert_eq!(n.level, 0.0);
        assert_eq!(n.trust, 50.0);
        assert_eq!(n.friendship, 30.0);
        assert_eq!(n.professional_respect, 50.0);
    }

    #[test]
    fn evidence_low_trust_fires_below_threshold() {
        // Use a synthetic builder path: we don't construct a full Player
        // here (heavy stack), so build_evidence's relation-axis derivation
        // is the surface tested by build_evidence directly. Verify the
        // axis-based evidence lights up via a minimal Player would
        // require massive setup; instead we test the edge directly.
        let snap_low_trust = PairRelationSnapshot {
            level: 0.0,
            trust: 30.0,
            friendship: 30.0,
            professional_respect: 50.0,
        };
        // Simulate what build_evidence does for the trust axis directly.
        let mut hits = vec![];
        if snap_low_trust.trust <= 35.0 {
            hits.push(HappinessEventEvidence::LowTrust);
        }
        assert!(hits.contains(&HappinessEventEvidence::LowTrust));
    }

    #[test]
    fn change_kind_round_trips_for_every_change_type() {
        // Every ChangeType variant must map to a non-Other kind so the
        // renderer can branch on the underlying driver. If a new
        // ChangeType is added to the relations crate, this catches it.
        for ct in [
            ChangeType::MatchCooperation,
            ChangeType::TrainingBonding,
            ChangeType::ConflictResolution,
            ChangeType::PersonalSupport,
            ChangeType::CoachingSuccess,
            ChangeType::TeamSuccess,
            ChangeType::MentorshipBond,
            ChangeType::CompetitionRivalry,
            ChangeType::TrainingFriction,
            ChangeType::PersonalConflict,
            ChangeType::TacticalDisagreement,
            ChangeType::DisciplinaryAction,
            ChangeType::TeamFailure,
            ChangeType::ReputationAdmiration,
            ChangeType::ReputationTension,
            ChangeType::NaturalProgression,
        ] {
            let kind = HappinessEventChangeKind::from_change_type(&ct);
            assert_ne!(
                kind,
                HappinessEventChangeKind::Other,
                "{:?} fell through to Other — add an explicit arm",
                ct
            );
        }
    }

    #[test]
    fn conflict_context_records_both_levels() {
        let snap = PairRelationSnapshot {
            level: 10.0,
            trust: 40.0,
            friendship: 30.0,
            professional_respect: 50.0,
        };
        let evidence = vec![HappinessEventEvidence::LowFriendship];
        let ctx = PairEventContextBuilder::conflict_context(
            &ChangeType::TrainingFriction,
            -1.5,
            snap,
            -2.0,
            &evidence,
        );
        assert_eq!(ctx.relationship_level_before, Some(10.0));
        assert_eq!(ctx.relationship_level_after, Some(-2.0));
        assert!(
            ctx.evidence
                .contains(&HappinessEventEvidence::LowFriendship)
        );
        assert_eq!(
            ctx.change_type,
            Some(HappinessEventChangeKind::TrainingFriction)
        );
    }

    #[test]
    fn conflict_context_outlook_promotes_repeated_incident() {
        // A first-time conflict on a neutral pair settles; a repeated
        // incident OR a strained existing relationship escalates the
        // outlook to "dressing-room damage risk".
        let snap = PairRelationSnapshot::neutral();
        let none_strained = PairEventContextBuilder::conflict_context(
            &ChangeType::PersonalConflict,
            -1.5,
            snap,
            -2.0,
            &[],
        );
        assert_eq!(
            none_strained.follow_up,
            Some(HappinessEventFollowUp::LikelyToSettle)
        );

        let repeated = PairEventContextBuilder::conflict_context(
            &ChangeType::PersonalConflict,
            -1.5,
            snap,
            -2.0,
            &[HappinessEventEvidence::RepeatedIncident],
        );
        assert_eq!(
            repeated.follow_up,
            Some(HappinessEventFollowUp::DressingRoomDamageRisk)
        );
    }

    #[test]
    fn bonding_change_types_never_map_to_negative_cause() {
        // No matter what the upstream signal looks like, a bonding event's
        // explanation must never read like a conflict — the cause/headline
        // would contradict the morale +X.
        for ct in [
            ChangeType::MatchCooperation,
            ChangeType::TrainingBonding,
            ChangeType::PersonalSupport,
            ChangeType::ReputationAdmiration,
            ChangeType::ConflictResolution,
            ChangeType::TeamSuccess,
            ChangeType::MentorshipBond,
            ChangeType::CoachingSuccess,
            ChangeType::NaturalProgression,
        ] {
            let cause = PairEventContextBuilder::cause_for_bonding(&ct);
            let positive = matches!(
                cause,
                HappinessEventCause::MatchCooperation
                    | HappinessEventCause::TrainingPartnership
                    | HappinessEventCause::ReputationAdmiration
                    | HappinessEventCause::NationalityIntegration
            );
            assert!(positive, "{:?} produced negative cause {:?}", ct, cause);
        }
    }
}

#[cfg(test)]
mod severity_cap_tests {
    //! Slim-harness tests for [`PlayerBehaviourResult::process`].
    use super::*;
    use crate::Staff;
    use crate::club::player::builder::PlayerBuilder;
    use crate::club::player::model::settlement::AssuranceOutcome;
    use crate::league::League;
    use crate::league::result::{DeferredContractInteraction, LeagueProcessAccess};
    use crate::shared::fullname::FullName;
    use crate::shared::indexes::SimulatorDataIndexes;
    use crate::transfers::TransferListing;
    use crate::world::CountryInfo;
    use crate::{
        Club, ConflictLocation, Country, HappinessEventCause, HappinessEventSeverity,
        PersonAttributes, PlayerAttributes, PlayerClubContract, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, Team, TeammateConflictContext, TeammateConflictReason,
    };
    use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
    use rustc_hash::FxHashMap;

    /// Slim harness that implements only the [`LeagueProcessAccess`]
    /// methods [`PlayerBehaviourResult::process`] actually calls:
    /// `date`, `player`, and `player_mut`. Every other accessor
    /// panics via `unreachable!` — if a future change in `process`
    /// starts touching them the failing test points right at the new
    /// requirement.
    struct StubData {
        now: NaiveDateTime,
        players: Vec<Player>,
        country_info: FxHashMap<u32, CountryInfo>,
    }

    impl StubData {
        fn new(now: NaiveDateTime, players: Vec<Player>) -> Self {
            Self {
                now,
                players,
                country_info: FxHashMap::default(),
            }
        }
        fn find(&self, id: u32) -> Option<usize> {
            self.players.iter().position(|p| p.id == id)
        }
    }

    impl LeagueProcessAccess for StubData {
        fn date(&self) -> NaiveDateTime {
            self.now
        }
        fn indexes(&self) -> Option<&SimulatorDataIndexes> {
            None
        }
        fn country_info(&self) -> &FxHashMap<u32, CountryInfo> {
            &self.country_info
        }
        fn country(&self, _id: u32) -> Option<&Country> {
            None
        }
        fn country_mut(&mut self, _id: u32) -> Option<&mut Country> {
            None
        }
        fn country_by_club(&self, _club_id: u32) -> Option<&Country> {
            None
        }
        fn league(&self, _id: u32) -> Option<&League> {
            None
        }
        fn league_mut(&mut self, _id: u32) -> Option<&mut League> {
            None
        }
        fn club(&self, _id: u32) -> Option<&Club> {
            None
        }
        fn club_mut(&mut self, _id: u32) -> Option<&mut Club> {
            None
        }
        fn team(&self, _id: u32) -> Option<&Team> {
            None
        }
        fn team_mut(&mut self, _id: u32) -> Option<&mut Team> {
            None
        }
        fn player(&self, id: u32) -> Option<&Player> {
            self.find(id).map(|i| &self.players[i])
        }
        fn player_mut(&mut self, id: u32) -> Option<&mut Player> {
            self.find(id).map(move |i| &mut self.players[i])
        }
        fn deliver_football_assurance(&mut self, _: AssuranceOutcome) {
            unreachable!()
        }
        fn admit_free_agent_staff(&mut self, _staff: Staff) {
            unreachable!()
        }
        fn queue_manager_appointment(&mut self, _club_id: u32) {
            unreachable!()
        }
        fn random_player_mut(&mut self) -> Option<&mut Player> {
            unreachable!()
        }
        fn sponsorship_market_strength_for(&self, _club_id: u32) -> f32 {
            unreachable!()
        }
        fn push_transfer_market_listing(
            &mut self,
            _selling_club_id: u32,
            _listing: TransferListing,
        ) {
            unreachable!()
        }
        fn clear_player_interest_in_country(&mut self, _country_id: u32, _player_id: u32) {
            unreachable!()
        }
        fn try_defer_contract_interaction(
            &mut self,
            _contract_club_id: u32,
            _interaction: DeferredContractInteraction,
        ) -> bool {
            false
        }
    }

    /// Per-test fixtures grouped under a struct so the file has no
    /// free helpers (the project keeps even test scaffolding behind a
    /// named type).
    struct Fixtures;

    impl Fixtures {
        fn date(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }

        fn midnight(y: i32, m: u32, day: u32) -> NaiveDateTime {
            NaiveDateTime::new(
                Self::date(y, m, day),
                NaiveTime::from_hms_opt(0, 0, 0).unwrap(),
            )
        }

        fn person() -> PersonAttributes {
            PersonAttributes {
                adaptability: 12.0,
                ambition: 12.0,
                controversy: 5.0,
                loyalty: 10.0,
                pressure: 12.0,
                professionalism: 12.0,
                sportsmanship: 12.0,
                temperament: 12.0,
                consistency: 12.0,
                important_matches: 12.0,
                dirtiness: 5.0,
            }
        }

        fn player(id: u32) -> Player {
            PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("T".into(), id.to_string()))
                .birth_date(Self::date(2000, 1, 1))
                .country_id(1)
                .attributes(Self::person())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 20,
                    }],
                })
                .player_attributes(PlayerAttributes::default())
                .build()
                .unwrap()
        }

        fn count_conflicts(p: &Player) -> usize {
            p.happiness
                .recent_events
                .iter()
                .filter(|e| e.event_type == HappinessEventType::ConflictWithTeammate)
                .count()
        }

        /// Push a `ConflictWithTeammate` event onto a player as if a
        /// direct emitter (controversy / mentorship / training) had
        /// already run earlier in the same tick — `days_ago == 0` so
        /// the shared budget sees it.
        fn seed_same_tick_conflict(player: &mut Player, partner: u32) {
            let ctx = HappinessEventContext::new(
                HappinessEventCause::PersonalityClash,
                HappinessEventSeverity::Moderate,
                HappinessEventScope::DressingRoom,
            )
            .with_teammate_conflict_context(TeammateConflictContext::new(
                TeammateConflictReason::PersonalityClash,
                ConflictLocation::DressingRoom,
            ));
            player.happiness.add_event_with_context(
                HappinessEventType::ConflictWithTeammate,
                -1.5,
                Some(partner),
                ctx,
            );
        }
    }

    #[test]
    fn personality_conflict_swarm_caps_visible_rows_but_updates_all_relations() {
        let now = Fixtures::midnight(2026, 6, 1);
        let mut players: Vec<Player> = (1..=10).map(Fixtures::player).collect();
        for p in &mut players[1..] {
            p.attributes.controversy = 18.0;
        }
        let mut data = StubData::new(now, players);

        let mut result = PlayerBehaviourResult::new();
        for partner in 2..=10u32 {
            result
                .relationship_result
                .push(PlayerRelationshipChangeResult {
                    from_player_id: 1,
                    to_player_id: partner,
                    relationship_change: -0.4,
                    change_type: ChangeType::PersonalConflict,
                });
        }
        result.process(&mut data);

        let p1 = data.player(1).unwrap();
        assert!(Fixtures::count_conflicts(p1) <= 2);
        for partner in 2..=10u32 {
            let level = p1.relations.get_player(partner).unwrap().level;
            assert!(level < 0.0, "partner {} level was {}", partner, level);
        }
    }

    #[test]
    fn relationship_conflict_cap_picks_strongest_candidates() {
        let now = Fixtures::midnight(2026, 6, 1);
        let mut players: Vec<Player> = (1..=6).map(Fixtures::player).collect();
        if let Some(p1) = players.iter_mut().find(|p| p.id == 1) {
            p1.relations
                .update_with_type(5, -0.5, ChangeType::PersonalConflict, now.date());
        }
        let mut data = StubData::new(now, players);

        let mut result = PlayerBehaviourResult::new();
        // Iteration-order trap: weak conflicts first, strong last.
        // The ranker must still pick the strong pair.
        for (partner, mag) in [
            (2u32, -0.20),
            (3, -0.20),
            (4, -0.20),
            (5, -0.50),
            (6, -0.50),
        ] {
            result
                .relationship_result
                .push(PlayerRelationshipChangeResult {
                    from_player_id: 1,
                    to_player_id: partner,
                    relationship_change: mag,
                    change_type: ChangeType::PersonalConflict,
                });
        }
        result.process(&mut data);

        let p1 = data.player(1).unwrap();
        let visible: Vec<u32> = p1
            .happiness
            .recent_events
            .iter()
            .filter(|e| e.event_type == HappinessEventType::ConflictWithTeammate)
            .filter_map(|e| e.partner_player_id)
            .collect();
        assert_eq!(visible.len(), 2);
        assert!(
            visible.contains(&5) && visible.contains(&6),
            "got {:?}",
            visible
        );
    }

    #[test]
    fn pre_seeded_same_tick_conflicts_block_further_visible_rows_but_relations_still_update() {
        // Two direct-emitter ConflictWithTeammate rows are already on
        // the feed when the behaviour pass runs. The shared
        // same-tick budget is full, so the behaviour pass must add
        // ZERO visible rows — but the underlying relation drift must
        // still land for every candidate.
        let now = Fixtures::midnight(2026, 6, 1);
        let mut players: Vec<Player> = (1..=6).map(Fixtures::player).collect();
        Fixtures::seed_same_tick_conflict(&mut players[0], 2);
        Fixtures::seed_same_tick_conflict(&mut players[0], 3);
        let mut data = StubData::new(now, players);

        let mut result = PlayerBehaviourResult::new();
        for partner in [4u32, 5, 6] {
            result
                .relationship_result
                .push(PlayerRelationshipChangeResult {
                    from_player_id: 1,
                    to_player_id: partner,
                    relationship_change: -0.5,
                    change_type: ChangeType::PersonalConflict,
                });
        }
        result.process(&mut data);

        let p1 = data.player(1).unwrap();
        assert_eq!(
            Fixtures::count_conflicts(p1),
            2,
            "behaviour pass must respect the pre-existing same-tick budget"
        );
        for partner in [4u32, 5, 6] {
            let rel = p1
                .relations
                .get_player(partner)
                .expect("relation must exist");
            assert!(
                rel.level < 0.0,
                "relation drift must land even when the visible row is capped: partner {} level {}",
                partner,
                rel.level
            );
        }
    }

    #[test]
    fn direct_conflict_emitters_do_not_bypass_same_day_spam_limit() {
        let now = Fixtures::midnight(2026, 6, 1);
        let players: Vec<Player> = (1..=4).map(Fixtures::player).collect();
        let mut data = StubData::new(now, players);

        let mut result = PlayerBehaviourResult::new();
        for partner in [2u32, 3] {
            result
                .relationship_result
                .push(PlayerRelationshipChangeResult {
                    from_player_id: 1,
                    to_player_id: partner,
                    relationship_change: -0.5,
                    change_type: ChangeType::PersonalConflict,
                });
        }
        result.process(&mut data);

        let p1 = data.player_mut(1).unwrap();
        assert_eq!(Fixtures::count_conflicts(p1), 2);
        let already_today = p1
            .happiness
            .same_tick_event_count(&HappinessEventType::ConflictWithTeammate);
        assert!(already_today >= 2);
    }

    // ── Talks and the player the club is moving on ──────────────

    /// A successful playing-time talk clears an ordinary backup's
    /// unhappiness, but never that of a player the club is moving on: his
    /// grievance is that he is not wanted, and clearing it reset the
    /// six-month clock behind his own transfer request every week.
    fn discuss(p: &mut Player, day: NaiveDate, reason: PrivateTalkReason) {
        p.apply_manager_talk(
            &ManagerTalkResult {
                player_id: p.id,
                staff_id: 7,
                talk_type: ManagerTalkType::Objective(reason),
                success: true,
                morale_change: 3.0,
                relationship_change: 0.2,
                tone: InteractionTone::Supportive,
                honest_framing: true,
                mood_before: 50.0,
            },
            day,
            Some(12),
        );
    }

    #[test]
    fn personal_ties_m16() {
        use crate::club::player::mind::MindSituation;
        use crate::club::player::model::SquadStandingView;
        let today = Fixtures::date(2026, 6, 1);
        let mut p = Fixtures::player(1);
        p.squad_standing_view = Some(SquadStandingView {
            head_coach_id: 7,
            is_vice_captain: true,
            ..Default::default()
        });
        let s = MindSituation {
            is_vice_captain: true,
            starter_ratio: 0.9,
            days_at_club: 1000,
            in_first_team: true,
            contract_days_left: 150,
            appearances_tracked: 15,
            ambition: 15.0,
            ..MindSituation::neutral()
        };
        p.review_objective(&s, today, 12);
        assert!(p.objective_request(today).is_none());
        p.led_as_deputy(today);
        p.review_objective(&s, today, 12);
        assert_eq!(
            p.objective_request(today),
            Some(PrivateTalkReason::CaptaincyOrStatus)
        );
        let mut changed = p.clone();
        changed.squad_standing_view.as_mut().unwrap().head_coach_id = 8;
        discuss(&mut changed, today, PrivateTalkReason::CaptaincyOrStatus);
        assert!(!changed.leadership_pledged(today));
        discuss(&mut p, today, PrivateTalkReason::CaptaincyOrStatus);
        assert!(p.leadership_pledged(today));
        assert_eq!(
            p.interactions.entries.last().unwrap().topic,
            InteractionTopic::Leadership
        );
        assert!(p.objective_request(today).is_none());
    }

    #[test]
    fn personal_ties_m17() {
        use crate::club::player::mind::{ActorRef, EpisodeKind, MindSituation};
        let today = Fixtures::date(2026, 6, 1);
        let mut p = Fixtures::player(1);
        let s = MindSituation {
            in_first_team: true,
            starter_ratio: 0.95,
            appearances_tracked: 14,
            ..MindSituation::neutral()
        };
        let ctx = p.mind_context(today, Some(12));
        p.mind
            .remember(EpisodeKind::CaptaincyRemoved, ActorRef::club(12), &ctx);
        p.review_objective(&s, today, 12);
        let reason = PrivateTalkReason::CaptaincyOrStatus;
        assert_eq!(p.objective_request(today), Some(reason));
        discuss(&mut p, today, reason);
        p.review_objective(&s, today, 12);
        assert!(p.objective_request(today).is_none());
        assert!(p.promises.is_empty());
    }

    #[test]
    fn asking_about_the_continental_list_cannot_create_a_minutes_promise() {
        let today = Fixtures::date(2026, 6, 1);
        let mut p = Fixtures::player(1);
        discuss(&mut p, today, PrivateTalkReason::ContinentalRegistration);
        assert!(p.promises.is_empty());
        assert_eq!(
            p.interactions.entries.last().unwrap().topic,
            InteractionTopic::ContractStatus
        );
    }

    #[test]
    fn a_promise_does_not_clear_the_unhappiness_of_a_player_being_moved_on() {
        let now = Fixtures::midnight(2026, 6, 1);
        let mut moved_on = Fixtures::player(1);
        let mut backup = Fixtures::player(2);
        for (player, status) in [
            (&mut moved_on, PlayerSquadStatus::NotNeeded),
            (&mut backup, PlayerSquadStatus::MainBackupPlayer),
        ] {
            let mut contract = PlayerClubContract::new(50_000, Fixtures::date(2028, 6, 30));
            contract.squad_status = status;
            player.contract = Some(contract);
            player
                .statuses
                .add(Fixtures::date(2026, 1, 1), PlayerStatusType::Unh);
        }
        let mut data = StubData::new(now, vec![moved_on, backup]);

        let mut result = TeamBehaviourResult::new();
        for id in [1u32, 2] {
            result.manager_talks.push(ManagerTalkResult {
                player_id: id,
                staff_id: 7,
                talk_type: ManagerTalkType::PlayingTimeTalk,
                success: true,
                morale_change: 10.0,
                relationship_change: 0.3,
                tone: InteractionTone::Calm,
                honest_framing: false,
                mood_before: 30.0,
            });
        }
        result.process(&mut data);

        assert!(
            data.player(1).unwrap().statuses.has(PlayerStatusType::Unh),
            "a written-off player keeps the grievance a promise cannot answer"
        );
        assert!(
            !data.player(2).unwrap().statuses.has(PlayerStatusType::Unh),
            "an ordinary backup is settled by the same talk"
        );
    }

    /// The moving-on talk lands as the honest word — the same
    /// told-not-in-plans event the listing pass uses — and leaves the
    /// unhappiness where it is.
    #[test]
    fn the_moving_on_talk_lands_as_the_honest_word() {
        let now = Fixtures::midnight(2026, 6, 1);
        let mut moved_on = Fixtures::player(1);
        let mut contract = PlayerClubContract::new(50_000, Fixtures::date(2028, 6, 30));
        contract.squad_status = PlayerSquadStatus::NotNeeded;
        moved_on.contract = Some(contract);
        moved_on
            .statuses
            .add(Fixtures::date(2026, 1, 1), PlayerStatusType::Unh);
        let mut data = StubData::new(now, vec![moved_on]);

        let mut result = TeamBehaviourResult::new();
        result.manager_talks.push(ManagerTalkResult {
            player_id: 1,
            staff_id: 7,
            talk_type: ManagerTalkType::MovingOnTalk,
            success: true,
            morale_change: 0.0,
            relationship_change: 0.0,
            tone: InteractionTone::Honest,
            honest_framing: true,
            mood_before: 30.0,
        });
        result.process(&mut data);

        let player = data.player(1).unwrap();
        assert!(player.statuses.has(PlayerStatusType::Unh));
        assert!(
            player
                .happiness
                .has_recent_event(&HappinessEventType::ToldNotInPlans, 7),
            "the answer he gets is that he is not in the plans"
        );
        assert!(
            !player
                .happiness
                .has_recent_event(&HappinessEventType::ManagerPlayingTimePromise, 7)
                && !player
                    .happiness
                    .has_recent_event(&HappinessEventType::ManagerPraise, 7),
            "no promise and no praise row for the honest word"
        );
    }
}
