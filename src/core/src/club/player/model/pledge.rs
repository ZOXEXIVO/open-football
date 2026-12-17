use super::assurance::{AssuranceObservation, AssuranceOffer, AssuranceSource, SignedEvent};
use super::settlement::{AssuranceId, AssuranceOutcome};
use crate::club::player::interaction::{
    InteractionOutcome, InteractionTone, InteractionTopic, ManagerInteraction,
};
use crate::club::player::player::ManagerPromiseKind;
use crate::transfers::deal::coaching::CoachingBlock;
use crate::transfers::deal::pitch::{PitchClaim, RecruitmentPitch};
use crate::{Player, PlayerPositionType};
use chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PledgeOutcome {
    Kept,
    Missed,
    Withdrawn,
    Renegotiated,
    Unobservable,
}

#[derive(Clone, Copy)]
pub(crate) enum TitleEvidence {
    Standings {
        late_contention: bool,
        playoff: bool,
    },
    Champion {
        won: bool,
    },
}

impl TitleEvidence {
    pub(crate) fn standings(played: u8, fixtures: u16, gap: u8, playoff: bool) -> Self {
        let played = u16::from(played);
        let remaining = fixtures.saturating_sub(played);
        let late_contention = played >= 4
            && 3 * u32::from(played) >= 2 * u32::from(fixtures)
            && u16::from(gap) <= remaining.saturating_mul(3).clamp(3, 6);
        Self::Standings {
            late_contention,
            playoff,
        }
    }
}

/// The words he signed for, the evidence available to the speaker and the
/// player's own response if asked to change those terms.
#[derive(Debug, Clone, Copy)]
pub struct RecruitmentPledge {
    pub registration: u32,
    /// The successor who discussed the remaining work, and the player's answer.
    pub coaching_succession: Option<(NaiveDate, u32, bool)>,
    pub coaching_days: u16,
    pub eligible_coaching_days: u16,
    pub last_coaching_opportunity: Option<NaiveDate>,
    pub last_coaching_day: Option<NaiveDate>,
    pub coaching_review: Option<(NaiveDate, PledgeOutcome)>,
    pub pitch: RecruitmentPitch,
    pub signed_on: NaiveDate,
    pub reviewed_on: Option<NaiveDate>,
    pub outcome: Option<PledgeOutcome>,
    pub eligible: u16,
    pub starts: u16,
    pub known_assignments: u16,
    pub in_position: u16,
    pub last_position: Option<PlayerPositionType>,
    pub revision: Option<(NaiveDate, PitchClaim, bool)>,
    pub shared_loan_role: bool,
    pub late_contention: bool,
}

impl RecruitmentPledge {
    pub(crate) fn covers(&self, promise: &super::ManagerPromise) -> bool {
        self.outcome.is_none() && self.matches_term(promise)
    }

    fn matches_term(&self, promise: &super::ManagerPromise) -> bool {
        let link = AssuranceSource::SignedPledge {
            opening: self.pitch.opening_id,
            proposed_on: self.pitch.proposed_on,
        };
        (promise.origin.source == link || promise.origin.source == AssuranceSource::Unspecified)
            && promise
                .origin
                .club
                .is_none_or(|club| club == self.pitch.club_id)
            && self.registration == promise.origin.registration
            && self.signed_on == promise.made_on
            && promise.made_by_staff_id == Some(self.pitch.manager_id)
            && Self::manager_promise(self.pitch.claim) == Some(promise.kind)
    }

    fn observe(&self, date: NaiveDate, event: SignedEvent) {
        if let Some(reader) = AssuranceObservation::reader() {
            reader.signed(date, self, event);
        }
    }

    pub(super) fn manager_promise(claim: PitchClaim) -> Option<ManagerPromiseKind> {
        match claim {
            PitchClaim::Start { .. } => Some(ManagerPromiseKind::StartingRole),
            PitchClaim::PlayPosition(_) => Some(ManagerPromiseKind::PreferredPosition),
            PitchClaim::Challenge { .. } | PitchClaim::WinTitle { .. } => {
                Some(ManagerPromiseKind::SportingProject)
            }
            _ => None,
        }
    }

    pub(crate) fn football_pitch(&self) -> bool {
        matches!(
            self.pitch.claim,
            PitchClaim::Start { .. } | PitchClaim::Compete(_) | PitchClaim::PlayPosition(_)
        )
    }

    /// A shared loan term can promise starts only until a named incumbent
    /// recovers. Keep that part of the evidence inside its own calendar.
    pub(crate) fn shared_start_debt(&self) -> Option<f32> {
        let PitchClaim::Start { share, .. } = self.pitch.claim else {
            return None;
        };
        if self
            .outcome
            .is_some_and(|result| !matches!(result, PledgeOutcome::Kept | PledgeOutcome::Missed))
        {
            return None;
        }
        (self.eligible >= 3).then_some(f32::from(self.eligible) * share - f32::from(self.starts))
    }

    fn review(&self) -> Option<PledgeOutcome> {
        let kept = match self.pitch.claim {
            PitchClaim::Start { share, .. } if self.eligible >= 3 => {
                f32::from(self.starts) >= (share * f32::from(self.eligible)).ceil()
            }
            PitchClaim::PlayPosition(_) if self.known_assignments >= 3 => {
                u32::from(self.in_position) * 2 > u32::from(self.known_assignments)
            }
            // He agreed to compete. With no guarantee there is no basis for
            // rewarding or penalising a coach for how often he picked him.
            PitchClaim::Compete(_) => return Some(PledgeOutcome::Unobservable),
            PitchClaim::Start { .. } | PitchClaim::PlayPosition(_) => {
                return Some(PledgeOutcome::Unobservable);
            }
            PitchClaim::Challenge { .. } | PitchClaim::WinTitle { .. } => return None,
        };
        Some(if kept {
            PledgeOutcome::Kept
        } else {
            PledgeOutcome::Missed
        })
    }
}

impl Player {
    pub(crate) fn accept_recruitment_pitch(
        &mut self,
        pitch: RecruitmentPitch,
        signed_on: NaiveDate,
        shared: bool,
    ) {
        if pitch.player_id != self.id
            || self.decision_history.recruitment_pledges.iter().any(|p| {
                p.registration == self.registration
                    && p.pitch.manager_id == pitch.manager_id
                    && p.pitch.club_id == pitch.club_id
                    && p.pitch.opening_id == pitch.opening_id
                    && p.pitch.proposed_on == pitch.proposed_on
            })
        {
            return;
        }
        self.bind_recruitment_claim(pitch, signed_on);
        if let Some(block) = pitch.coaching {
            block.assign(self, signed_on);
        }
        let pledge = RecruitmentPledge {
            registration: self.registration,
            coaching_succession: None,
            coaching_days: 0,
            last_coaching_day: None,
            coaching_review: None,
            eligible_coaching_days: 0,
            last_coaching_opportunity: None,
            pitch,
            signed_on,
            reviewed_on: None,
            outcome: None,
            eligible: 0,
            starts: 0,
            known_assignments: 0,
            in_position: 0,
            last_position: None,
            revision: None,
            shared_loan_role: shared && matches!(pitch.claim, PitchClaim::Start { .. }),
            late_contention: false,
        };
        pledge.observe(signed_on, SignedEvent::Signed);
        self.decision_history.recruitment_pledges.push(pledge);
        self.record_pledge_interaction(
            pitch.manager_id,
            signed_on,
            if matches!(pitch.claim, PitchClaim::Compete(_)) && pitch.coaching.is_none() {
                InteractionOutcome::Positive
            } else {
                InteractionOutcome::PromiseMade
            },
            0.0,
        );
    }

    pub(crate) fn coaching_at(&self, date: NaiveDate) -> Option<CoachingBlock> {
        self.decision_history
            .recruitment_pledges
            .iter()
            .rev()
            .filter(|p| p.signed_on <= date && p.coaching_review.is_none())
            .filter_map(|p| p.pitch.coaching)
            .find(|b| b.starts_on <= date && b.review_on >= date)
            .or_else(|| {
                self.current_coaching()
                    .and_then(|p| p.block)
                    .filter(|b| b.starts_on <= date && date <= b.review_on)
            })
    }

    pub(crate) fn attend_coaching(
        &mut self,
        date: NaiveDate,
        block: CoachingBlock,
        attended: bool,
    ) {
        if let Some(pledge) = self
            .decision_history
            .recruitment_pledges
            .iter_mut()
            .rev()
            .find(|p| {
                p.coaching_review.is_none()
                    && p.pitch.coaching == Some(block)
                    && p.signed_on <= date
                    && block.starts_on <= date
                    && date <= block.review_on
            })
        {
            if pledge.last_coaching_opportunity.is_none_or(|d| d < date) {
                pledge.eligible_coaching_days = pledge.eligible_coaching_days.saturating_add(1);
                pledge.last_coaching_opportunity = Some(date);
            }
            if attended && pledge.last_coaching_day.is_none_or(|d| d < date) {
                pledge.coaching_days = pledge.coaching_days.saturating_add(1);
                pledge.last_coaching_day = Some(date);
            }
        }
    }

    fn review_coaching(&mut self, club: u32, date: NaiveDate) {
        for i in 0..self.decision_history.recruitment_pledges.len() {
            let pledge = &mut self.decision_history.recruitment_pledges[i];
            let Some(block) = pledge.pitch.coaching else {
                continue;
            };
            if pledge.coaching_review.is_some() {
                continue;
            }
            let outcome = if pledge.coaching_days >= block.days {
                PledgeOutcome::Kept
            } else if date > block.review_on {
                if pledge.eligible_coaching_days < block.days {
                    PledgeOutcome::Unobservable
                } else {
                    PledgeOutcome::Missed
                }
            } else if pledge.pitch.club_id != club {
                PledgeOutcome::Withdrawn
            } else {
                continue;
            };
            pledge.coaching_review = Some((date, outcome));
            pledge.observe(date, SignedEvent::CoachingReviewed);
            let speaker = pledge.pitch.manager_id;
            let receipt = AssuranceOutcome::new(
                AssuranceId::signed(pledge, true),
                date,
                block.review_on,
                block.days,
                Some((pledge.coaching_days, block.days)),
                outcome == PledgeOutcome::Kept,
            );
            let weight = pledge.pitch.importance.max(0.25) * (0.5 + pledge.pitch.credibility);
            let (response, delta) = match outcome {
                PledgeOutcome::Kept => (InteractionOutcome::Positive, 2),
                PledgeOutcome::Missed => (InteractionOutcome::Negative, -3),
                _ => (InteractionOutcome::Neutral, 0),
            };
            self.record_pledge_interaction(speaker, date, response, delta as f32);
            if delta > 0 {
                self.rapport.on_positive(speaker, date, delta);
            } else if delta < 0 {
                self.rapport.on_negative(speaker, date, -delta);
            }
            if delta != 0 {
                self.record_settlement(receipt, weight);
            }
        }
    }

    fn bind_recruitment_claim(&mut self, pitch: RecruitmentPitch, signed_on: NaiveDate) {
        if let Some(kind) = RecruitmentPledge::manager_promise(pitch.claim) {
            let share = match pitch.claim {
                PitchClaim::Start { share, .. } => Some((100.0 * share).round() as u16),
                _ => None,
            };
            self.record_assurance(
                kind,
                signed_on,
                (pitch.until - signed_on).num_days().max(0),
                AssuranceOffer {
                    source: AssuranceSource::SignedPledge {
                        opening: pitch.opening_id,
                        proposed_on: pitch.proposed_on,
                    },
                    club: Some(pitch.club_id),
                    speaker: Some(pitch.manager_id),
                    target: share,
                    public: false,
                },
            );
        }
    }

    fn record_pledge_interaction(
        &mut self,
        speaker: u32,
        date: NaiveDate,
        outcome: InteractionOutcome,
        delta: f32,
    ) {
        self.interactions.push(ManagerInteraction {
            staff_id: speaker,
            date,
            topic: InteractionTopic::TacticalRole,
            tone: InteractionTone::Honest,
            outcome,
            player_mood_before: self.happiness.morale,
            promise_created: outcome == InteractionOutcome::PromiseMade,
            relationship_delta: delta,
            morale_delta: 0.0,
            cooldown_until: date,
        });
    }

    pub(crate) fn observe_pledge_fixture(
        &mut self,
        team: u32,
        date: NaiveDate,
        started: bool,
        slot: Option<PlayerPositionType>,
    ) {
        if let Some(trial) = &mut self.mind.career.history.home.trial
            && trial.senior_team == Some(team)
            && trial.scheduled(date)
        {
            trial.eligible = true;
        }
        if let Some(slot) = slot {
            for p in &mut self.promises {
                if p.kind == ManagerPromiseKind::PreferredPosition
                    && p.made_on <= date
                    && date <= p.deadline
                    && let Some(wanted) = p.origin.position
                {
                    p.origin.known_assignments = p.origin.known_assignments.saturating_add(1);
                    p.origin.in_position = p
                        .origin
                        .in_position
                        .saturating_add(u16::from(slot == wanted));
                }
            }
        }
        for pledge in &mut self.decision_history.recruitment_pledges {
            if pledge.outcome.is_some()
                || pledge.pitch.team_id != team
                || !pledge.football_pitch()
                || date < pledge.signed_on
                || date > pledge.pitch.until
            {
                continue;
            }
            pledge.eligible = pledge.eligible.saturating_add(1);
            pledge.starts = pledge.starts.saturating_add(u16::from(started));
            if let (PitchClaim::PlayPosition(position), Some(slot)) = (pledge.pitch.claim, slot) {
                pledge.known_assignments = pledge.known_assignments.saturating_add(1);
                pledge.in_position = pledge
                    .in_position
                    .saturating_add(u16::from(position == slot));
                pledge.last_position = Some(slot);
            }
        }
    }

    /// Record a change only when the player accepts it. A refusal stays on the
    /// original record and the coach is still judged against his original words.
    pub(crate) fn consider_pledge_revision(
        &mut self,
        index: usize,
        alternative: PitchClaim,
        date: NaiveDate,
    ) {
        let Some(pledge) = self
            .decision_history
            .recruitment_pledges
            .get(index)
            .copied()
        else {
            return;
        };
        if pledge.outcome.is_some() || pledge.revision.is_some() || date >= pledge.pitch.until {
            return;
        }
        let willing = match alternative {
            PitchClaim::PlayPosition(pos) => {
                self.positions.get_level(pos) >= 15
                    && pledge.pitch.affinity > 0.15
                    && self.attributes.adaptability >= self.attributes.ambition
            }
            PitchClaim::Compete(_) => {
                !pledge.shared_loan_role
                    && self.attributes.adaptability > self.attributes.ambition + 3.0
                    && pledge.pitch.affinity >= 0.25
            }
            _ => false,
        };
        self.decision_history.recruitment_pledges[index].revision =
            Some((date, alternative, willing));
        self.decision_history.recruitment_pledges[index]
            .observe(date, SignedEvent::RevisionOffered);
        if willing {
            self.finish_recruitment_pledge(index, PledgeOutcome::Renegotiated, date);
            let mut revised = pledge;
            revised.pitch.claim = alternative;
            // A new football term leaves the original coaching undertaking with its speaker.
            revised.pitch.coaching = None;
            revised.signed_on = date;
            revised.eligible = 0;
            revised.starts = 0;
            revised.known_assignments = 0;
            revised.in_position = 0;
            revised.last_position = None;
            revised.revision = None;
            self.bind_recruitment_claim(revised.pitch, date);
            self.record_pledge_interaction(
                revised.pitch.manager_id,
                date,
                InteractionOutcome::PromiseMade,
                0.0,
            );
            revised.observe(date, SignedEvent::RevisedTerms);
            self.decision_history.recruitment_pledges.push(revised);
        }
    }

    pub(crate) fn successor_development_talk(
        &self,
        team: &crate::Team,
        coach: &crate::Staff,
        date: NaiveDate,
    ) -> Option<(usize, RecruitmentPitch, bool)> {
        let (index, original) = self
            .decision_history
            .recruitment_pledges
            .iter()
            .enumerate()
            .rev()
            .find(|(_, p)| {
                p.pitch.club_id == team.club_id
                    && p.pitch.manager_id != coach.id
                    && p.pitch.coaching.is_some()
                    && p.coaching_review.is_none()
                    && p.coaching_succession.is_none()
                    && p.pitch
                        .coaching
                        .is_some_and(|b| date < b.review_on && p.coaching_days < b.days)
            })?;
        let block =
            original
                .pitch
                .coaching?
                .remaining_at(team, self.id, original.coaching_days, date);
        let affinity = coach.affinity_for(self.id, date);
        let pitch = RecruitmentPitch {
            manager_id: coach.id,
            team_id: team.id,
            proposed_on: date,
            coaching: block,
            claim: PitchClaim::Compete(self.position()),
            affinity,
            credibility: coach.manager_standing(),
            ..original.pitch
        };
        let football = matches!(original.pitch.claim, PitchClaim::Compete(_))
            || !original.shared_loan_role
                && self.attributes.adaptability > self.attributes.ambition + 3.0
                && affinity >= 0.25;
        let agreed = block.is_some() && football && self.rapport.score(coach.id) >= 0;
        Some((index, pitch, agreed))
    }

    pub(crate) fn answer_successor(
        &mut self,
        index: usize,
        pitch: RecruitmentPitch,
        agreed: bool,
        day: NaiveDate,
    ) {
        use crate::transfers::deal::pitch::{PitchReply, PitchResponse};
        let Some(original) = self.decision_history.recruitment_pledges.get_mut(index) else {
            return;
        };
        if original.coaching_succession.is_some() {
            return;
        }
        original.coaching_succession = Some((day, pitch.manager_id, agreed));
        original.observe(day, SignedEvent::SuccessorAnswer);
        self.decision_history.development_talks.push(PitchReply {
            date: day,
            pitch,
            response: if agreed {
                PitchResponse::Accepted
            } else {
                PitchResponse::Declined
            },
        });
        if agreed {
            original.coaching_review = Some((day, PledgeOutcome::Renegotiated));
            original.observe(day, SignedEvent::CoachingReviewed);
            if original.outcome.is_none() {
                self.finish_recruitment_pledge(index, PledgeOutcome::Renegotiated, day);
            }
            self.accept_recruitment_pitch(pitch, day, false);
        }
    }

    pub(crate) fn review_recruitment_role(
        &mut self,
        club: u32,
        manager: u32,
        date: NaiveDate,
        available: &[u32],
    ) {
        self.review_coaching(club, date);
        for index in 0..self.decision_history.recruitment_pledges.len() {
            let pledge = &mut self.decision_history.recruitment_pledges[index];
            if pledge.outcome.is_some() {
                continue;
            }
            if pledge.pitch.club_id != club {
                self.finish_recruitment_pledge(index, PledgeOutcome::Withdrawn, date);
            } else if date > pledge.pitch.until {
                if let Some(outcome) = pledge.review() {
                    self.finish_recruitment_pledge(index, outcome, date);
                }
            } else if pledge.pitch.manager_id == manager && pledge.revision.is_none() {
                let alternative = match pledge.pitch.claim {
                    PitchClaim::PlayPosition(_)
                        if pledge.known_assignments >= 3 && pledge.in_position == 0 =>
                    {
                        pledge.last_position.map(PitchClaim::PlayPosition)
                    }
                    PitchClaim::Start {
                        position,
                        injured_player: Some(id),
                        ..
                    } if available.contains(&id) => Some(PitchClaim::Compete(position)),
                    _ => None,
                };
                if let Some(claim) = alternative {
                    self.consider_pledge_revision(index, claim, date);
                }
            }
        }
    }

    pub(crate) fn close_recruitment_pledges(&mut self, date: NaiveDate) {
        self.review_coaching(0, date);
        self.close_signed_terms(date, |_| true);
    }

    pub(crate) fn close_bought_loan_terms(&mut self, borrower: u32, date: NaiveDate) {
        let signed = self.contract_loan.as_ref().and_then(|loan| loan.started);
        self.review_coaching(borrower, date);
        self.close_signed_terms(date, |p| {
            p.shared_loan_role && p.pitch.club_id == borrower && Some(p.signed_on) == signed
        });
    }

    fn close_signed_terms(
        &mut self,
        date: NaiveDate,
        applies: impl Fn(&RecruitmentPledge) -> bool,
    ) {
        for index in 0..self.decision_history.recruitment_pledges.len() {
            let pledge = &mut self.decision_history.recruitment_pledges[index];
            if pledge.outcome.is_some() || !applies(pledge) {
                continue;
            }
            let result = if date >= pledge.pitch.until {
                pledge.review().unwrap_or(PledgeOutcome::Unobservable)
            } else {
                PledgeOutcome::Withdrawn
            };
            self.finish_recruitment_pledge(index, result, date);
        }
    }

    pub(crate) fn finish_recruitment_pledge(
        &mut self,
        index: usize,
        outcome: PledgeOutcome,
        date: NaiveDate,
    ) {
        let p = &mut self.decision_history.recruitment_pledges[index];
        if p.outcome.is_some() {
            return;
        }
        p.outcome = Some(outcome);
        p.reviewed_on = Some(date);
        p.observe(date, SignedEvent::SportingTermReviewed);
        let p = *p;
        let speaker = p.pitch.manager_id;
        self.promises.retain(|promise| !p.matches_term(promise));
        let kept = outcome == PledgeOutcome::Kept;
        if !(kept || outcome == PledgeOutcome::Missed) {
            self.record_pledge_interaction(speaker, date, InteractionOutcome::Neutral, 0.0);
            return;
        }
        let weight = p.pitch.importance * (0.5 + p.pitch.credibility);
        let reaction = if kept {
            InteractionOutcome::Positive
        } else {
            InteractionOutcome::Negative
        };
        let evidence = match p.pitch.claim {
            PitchClaim::Start { share, .. } => {
                Some((p.starts, (share * f32::from(p.eligible)).ceil() as u16))
            }
            PitchClaim::PlayPosition(_) => Some((p.in_position, p.known_assignments / 2 + 1)),
            _ => None,
        };
        let receipt = AssuranceOutcome::new(
            AssuranceId::signed(&p, false),
            date,
            p.pitch.until,
            evidence.map_or(0, |e| e.1),
            evidence,
            kept,
        );
        if p.shared_loan_role {
            // The borrower already applies the loan morale and rapport. The named
            // coach still owns the same football undertaking.
            self.remember_settlement(receipt, weight);
            self.record_pledge_interaction(speaker, date, reaction, 0.0);
            return;
        }
        let delta = ((if kept { 2.0 } else { -4.0 }) * weight).round() as i16;
        self.record_pledge_interaction(speaker, date, reaction, f32::from(delta));
        if kept {
            self.rapport.on_positive(speaker, date, delta);
        } else {
            self.rapport.on_negative(speaker, date, -delta);
        }
        self.record_settlement(receipt, weight);
    }

    pub(crate) fn review_title_pledge(
        &mut self,
        team: u32,
        leagues: &[u32],
        season: u16,
        evidence: TitleEvidence,
        date: NaiveDate,
    ) {
        for index in 0..self.decision_history.recruitment_pledges.len() {
            let pledge = &mut self.decision_history.recruitment_pledges[index];
            if pledge.outcome.is_some() || pledge.pitch.team_id != team || pledge.signed_on > date {
                continue;
            }
            let (year, needs_win) = match pledge.pitch.claim {
                PitchClaim::Challenge { league_id, season } if leagues.contains(&league_id) => {
                    (season, false)
                }
                PitchClaim::WinTitle { league_id, season } if leagues.contains(&league_id) => {
                    (season, true)
                }
                _ => continue,
            };
            if year < season && !matches!(evidence, TitleEvidence::Standings { playoff: true, .. })
            {
                self.finish_recruitment_pledge(index, PledgeOutcome::Unobservable, date);
            } else if year == season {
                let result = match evidence {
                    TitleEvidence::Standings {
                        late_contention, ..
                    } => {
                        pledge.late_contention |= late_contention;
                        continue;
                    }
                    TitleEvidence::Champion { won }
                        if won || (!needs_win && pledge.late_contention) =>
                    {
                        PledgeOutcome::Kept
                    }
                    TitleEvidence::Champion { .. } => PledgeOutcome::Missed,
                };
                self.finish_recruitment_pledge(index, result, date);
            }
        }
    }
}
