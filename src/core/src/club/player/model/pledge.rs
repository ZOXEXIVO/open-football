use crate::club::player::happiness::PromiseKind;
use crate::club::player::interaction::{
    InteractionOutcome, InteractionTone, InteractionTopic, ManagerInteraction,
};
use crate::club::player::player::ManagerPromiseKind;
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

/// The words he signed for, the evidence available to the speaker and the
/// player's own response if asked to change those terms.
#[derive(Debug, Clone, Copy)]
pub struct RecruitmentPledge {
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
    baseline_eligible: u16,
    baseline_starts: u16,
}

impl RecruitmentPledge {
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
    pub(crate) fn shared_start_debt(&self, eligible: u16, starts: u16) -> Option<f32> {
        let PitchClaim::Start { share, .. } = self.pitch.claim else {
            return None;
        };
        let (eligible, starts) = match self.outcome {
            None => (
                eligible.saturating_sub(self.baseline_eligible),
                starts.saturating_sub(self.baseline_starts),
            ),
            Some(PledgeOutcome::Kept | PledgeOutcome::Missed) => (self.eligible, self.starts),
            _ => return None,
        };
        (eligible >= 3).then_some(f32::from(eligible) * share - f32::from(starts))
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
                p.pitch.manager_id == pitch.manager_id
                    && p.pitch.club_id == pitch.club_id
                    && p.pitch.opening_id == pitch.opening_id
                    && p.pitch.proposed_on == pitch.proposed_on
            })
        {
            return;
        }
        self.bind_recruitment_claim(pitch, signed_on);
        self.decision_history
            .recruitment_pledges
            .push(RecruitmentPledge {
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
                baseline_eligible: self.happiness.eligible_official_matches_since_join,
                baseline_starts: self.happiness.starts_since_join,
            });
        self.record_pledge_interaction(
            pitch.manager_id,
            signed_on,
            InteractionOutcome::PromiseMade,
            0.0,
        );
    }

    fn bind_recruitment_claim(&mut self, pitch: RecruitmentPitch, signed_on: NaiveDate) {
        if let Some(kind) = RecruitmentPledge::manager_promise(pitch.claim) {
            let share = match pitch.claim {
                PitchClaim::Start { share, .. } => Some((100.0 * share).round() as u16),
                _ => None,
            };
            self.record_promise_full(
                kind,
                signed_on,
                (pitch.until - signed_on).num_days().max(0),
                Some(pitch.manager_id),
                share,
                false,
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

    pub(crate) fn observe_pledge_assignment(
        &mut self,
        club: u32,
        date: NaiveDate,
        slot: Option<PlayerPositionType>,
    ) {
        let Some(slot) = slot else { return };
        for pledge in &mut self.decision_history.recruitment_pledges {
            if pledge.outcome.is_some()
                || pledge.pitch.club_id != club
                || date < pledge.signed_on
                || date > pledge.pitch.until
            {
                continue;
            }
            if let PitchClaim::PlayPosition(position) = pledge.pitch.claim {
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
        if willing {
            self.finish_recruitment_pledge(index, PledgeOutcome::Renegotiated, date);
            let mut revised = pledge;
            revised.pitch.claim = alternative;
            revised.signed_on = date;
            revised.baseline_eligible = self.happiness.eligible_official_matches_since_join;
            revised.baseline_starts = self.happiness.starts_since_join;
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
            self.decision_history.recruitment_pledges.push(revised);
        }
    }

    pub(crate) fn review_recruitment_role(
        &mut self,
        club: u32,
        manager: u32,
        date: NaiveDate,
        available: &[u32],
    ) {
        for index in 0..self.decision_history.recruitment_pledges.len() {
            let pledge = &mut self.decision_history.recruitment_pledges[index];
            if pledge.outcome.is_some() {
                continue;
            }
            pledge.eligible = self
                .happiness
                .eligible_official_matches_since_join
                .saturating_sub(pledge.baseline_eligible);
            pledge.starts = self
                .happiness
                .starts_since_join
                .saturating_sub(pledge.baseline_starts);
            if pledge.pitch.club_id != club || pledge.pitch.manager_id != manager {
                self.finish_recruitment_pledge(index, PledgeOutcome::Withdrawn, date);
            } else if date > pledge.pitch.until {
                if let Some(outcome) = pledge.review() {
                    self.finish_recruitment_pledge(index, outcome, date);
                }
            } else if pledge.revision.is_none() {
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
        for index in 0..self.decision_history.recruitment_pledges.len() {
            let pledge = &mut self.decision_history.recruitment_pledges[index];
            if pledge.outcome.is_some() {
                continue;
            }
            pledge.eligible = self
                .happiness
                .eligible_official_matches_since_join
                .saturating_sub(pledge.baseline_eligible);
            pledge.starts = self
                .happiness
                .starts_since_join
                .saturating_sub(pledge.baseline_starts);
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
        let p = *p;
        let speaker = p.pitch.manager_id;
        self.promises.retain(|promise| {
            !(Some(promise.kind) == RecruitmentPledge::manager_promise(p.pitch.claim)
                && promise.made_on == p.signed_on
                && promise.made_by_staff_id == Some(speaker))
        });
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
        if p.shared_loan_role {
            // The same word already informs this borrower's sporting credibility.
            self.record_pledge_interaction(speaker, date, reaction, 0.0);
            return;
        }
        let delta = ((if kept { 2.0 } else { -4.0 }) * weight).round() as i16;
        self.record_pledge_interaction(speaker, date, reaction, f32::from(delta));
        let kind = match p.pitch.claim {
            PitchClaim::Start { .. } => PromiseKind::PlayingTime,
            PitchClaim::PlayPosition(_) | PitchClaim::Compete(_) => PromiseKind::TacticalRole,
            PitchClaim::WinTitle { .. } | PitchClaim::Challenge { .. } => PromiseKind::Other,
        };
        if kept {
            self.rapport.on_positive(speaker, date, delta);
            self.remember_promise_episodes(date, Some(p.pitch.club_id), &[(speaker, weight)], &[]);
            self.apply_promise_morale(weight, 0.0, kind);
        } else {
            self.rapport.on_negative(speaker, date, -delta);
            self.remember_promise_episodes(date, Some(p.pitch.club_id), &[], &[(speaker, weight)]);
            self.apply_promise_morale(0.0, weight, kind);
        }
    }

    pub(crate) fn review_title_pledge(
        &mut self,
        league: u32,
        season: u16,
        played: u8,
        fixtures: u16,
        gap: u8,
        finished: Option<bool>,
        date: NaiveDate,
    ) {
        for index in 0..self.decision_history.recruitment_pledges.len() {
            let pledge = &mut self.decision_history.recruitment_pledges[index];
            if pledge.outcome.is_some() || pledge.signed_on > date {
                continue;
            }
            if matches!(pledge.pitch.claim, PitchClaim::Challenge { league_id, season: year } | PitchClaim::WinTitle { league_id, season: year }
                if league_id == league && year < season)
            {
                self.finish_recruitment_pledge(index, PledgeOutcome::Unobservable, date);
                continue;
            }
            let win = match pledge.pitch.claim {
                PitchClaim::Challenge {
                    league_id,
                    season: year,
                } if league_id == league && year == season => false,
                PitchClaim::WinTitle {
                    league_id,
                    season: year,
                } if league_id == league && year == season => true,
                _ => continue,
            };
            let left = fixtures.saturating_sub(u16::from(played));
            if played >= 4
                && 3 * u16::from(played) >= 2 * fixtures
                && u16::from(gap) <= (left * 3).clamp(3, 6)
            {
                pledge.late_contention = true;
            }
            if let Some(won) = finished {
                let result = if won || (!win && pledge.late_contention) {
                    PledgeOutcome::Kept
                } else {
                    PledgeOutcome::Missed
                };
                self.finish_recruitment_pledge(index, result, date);
            }
        }
    }
}
