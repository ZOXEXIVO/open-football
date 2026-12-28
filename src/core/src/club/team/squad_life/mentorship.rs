//! A weekly review pairs senior and junior players, then credits only
//! shared, supervised sessions. The participants retain separate records
//! when a placement ends or one of them changes squads.

use crate::PlayerFieldPositionGroup;
use crate::PlayerHappiness;
use crate::club::person::Person;
use crate::club::player::development::Mentoring;
use crate::club::player::development::SkillKey;
use crate::club::player::language::Language;
use crate::club::player::traits::PlayerTrait;
use crate::club::{
    ChangeType, HappinessEventType, MentorshipType, Player, PlayerStatusType, RelationshipChange,
};
use crate::{
    ConflictLocation, HappinessEventCause, HappinessEventContext, HappinessEventEvidence,
    HappinessEventFollowUp, HappinessEventScope, HappinessEventSeverity, TeammateConflictContext,
    TeammateConflictReason,
};
use chrono::Duration;
use chrono::NaiveDate;
use rustc_hash::FxHashSet;
use std::cmp::Ordering;

/// Compatibility threshold below which a candidate mentor/mentee pair is
/// rejected outright. Stops the system from forcing mismatched pairs that
/// would either do nothing or actively hurt the mentee.
pub const MIN_COMPATIBILITY: f32 = 55.0;

#[derive(Clone, Copy, Debug)]
pub struct MentoringPeriod {
    pub team: u32,
    pub partner: u32,
    pub teaching: bool,
    pub focus: SkillKey,
    pub assigned: NaiveDate,
    pub review: NaiveDate,
    pub last_check: Option<NaiveDate>,
    pub last_meeting: Option<NaiveDate>,
    pub meetings: u8,
    pub absences: u8,
    pub ended: Option<NaiveDate>,
}

impl Player {
    pub(crate) fn active_pair(&self) -> Option<&MentoringPeriod> {
        self.decision_history
            .mentoring
            .last()
            .filter(|m| m.ended.is_none())
    }

    pub(crate) fn mentoring_focus(&self) -> Option<SkillKey> {
        let m = self.active_pair()?;
        (!m.teaching && m.meetings >= 3).then_some(m.focus)
    }

    pub(crate) fn mentor_left(&mut self, departing: u32, day: NaiveDate, country: u32) -> bool {
        let Some(m) = self
            .decision_history
            .mentoring
            .last()
            .copied()
            .filter(|m| m.partner == departing && !m.teaching && m.meetings > 0)
        else {
            return false;
        };
        if m.ended.is_some() {
            return m.ended == Some(day);
        }
        let bond = self
            .relations
            .get_player(departing)
            .map_or(50.0, |r| r.friendship);
        self.on_mentor_departed(departing, bond, country != 0 && country == self.country_id);
        self.close_mentoring(day);
        true
    }

    pub(crate) fn close_mentoring(&mut self, date: NaiveDate) {
        if let Some(period) = self.decision_history.mentoring.last_mut()
            && period.ended.is_none()
        {
            period.ended = Some(date);
            self.relations.clear_mentorship(period.partner);
            self.statuses.remove(if period.teaching {
                PlayerStatusType::Lrn
            } else {
                PlayerStatusType::Tut
            });
        }
    }
}

/// One successful tutoring pair this tick.
pub struct MentorshipPairing {
    pub mentor_id: u32,
    pub mentee_id: u32,
}

/// `(index in the squad, score, position group)` per candidate.
type Candidates = Vec<(usize, f32, PlayerFieldPositionGroup)>;

/// Pure scoring helpers — mentor fitness, mentee need, and pair compatibility.
/// Stateless namespace; the orchestrator pulls from here while ranking
/// candidates and matching them.
pub struct MentorshipScorer;

impl MentorshipScorer {
    /// Score a player's fitness as a mentor. High personality, leadership, and
    /// age are what make a good mentor — raw CA is secondary.
    pub fn mentor(player: &Player, now: NaiveDate) -> f32 {
        let age = player.age(now);
        if age < 28 {
            return 0.0;
        }
        let personality = &player.attributes;
        let mental = &player.skills.mental;

        let prof = personality.professionalism;
        let leadership = mental.leadership;
        let determination = mental.determination;
        let influence = mental.teamwork;

        let base = prof * 0.3 + leadership * 0.35 + determination * 0.2 + influence * 0.15;

        // Age premium — 32+ are wiser.
        let age_bonus = if age >= 32 {
            2.0
        } else if age >= 30 {
            1.0
        } else {
            0.0
        };

        // One-club-player trait is a signature mentor trait.
        let trait_bonus = if player.traits.contains(&PlayerTrait::OneClubPlayer) {
            1.5
        } else {
            0.0
        };

        base + age_bonus + trait_bonus
    }

    /// Score how badly a player needs mentoring. Low-personality, low-experience
    /// youngsters are the priority.
    pub fn mentee_need(player: &Player, now: NaiveDate) -> f32 {
        let age = player.age(now);
        if age > 22 {
            return 0.0;
        }
        let personality = &player.attributes;
        // Players with weak personality benefit the most from mentoring.
        let personality_gap = 20.0 - ((personality.professionalism + personality.ambition) / 2.0);
        let age_factor = (22 - age) as f32; // younger = more need
        let low_caps = if player.player_attributes.international_apps == 0 {
            1.0
        } else {
            0.0
        };
        let needs_support = player.current_loan_adjustment(now).is_some_and(|s| s < 0.0);
        personality_gap + age_factor * 0.5 + low_caps + if needs_support { 6.0 } else { 0.0 }
    }

    /// Compatibility score for a (mentor, mentee) pair. 0..100 axis. Pairs
    /// scoring below [`MIN_COMPATIBILITY`] are skipped — better no pair than
    /// a mismatched one that does nothing or actively hurts the mentee.
    pub fn compatibility(mentor: &Player, mentee: &Player, now: NaiveDate) -> f32 {
        let mut score = 50.0f32;

        // Same position group → mentor knows the role and can pass on craft.
        if mentor.position().position_group() == mentee.position().position_group() {
            score += 20.0;
        }

        // Shared language — without it, the day-to-day mentoring barely lands.
        score += 8.0 * mentee.mind.professional.seek_help(mentor.id, now);
        let shared_lang = Self::languages_overlap(mentor, mentee);
        if shared_lang
            && mentee
                .placement()
                .is_some_and(|l| l.parent.partner == Some(mentor.id))
        {
            score += 12.0;
        }
        if shared_lang {
            score += 15.0;
        } else {
            score -= 10.0;
        }

        if mentor.attributes.professionalism >= 15.0 {
            score += 10.0;
        }
        if mentor.skills.mental.leadership >= 15.0 {
            score += 8.0;
        }

        let mentor_age = mentor.age(now) as i32;
        let mentee_age = mentee.age(now) as i32;
        let age_gap = (mentor_age - mentee_age).abs();
        if (8..=16).contains(&age_gap) {
            score += 6.0;
        }

        if mentee.attributes.professionalism <= 10.0 && mentor.attributes.professionalism >= 15.0 {
            score += 8.0;
        }

        // Mentor toxicity penalties.
        if mentor.attributes.controversy > 14.0 {
            score -= 15.0;
        }
        if mentor.attributes.temperament < 8.0 {
            score -= 10.0;
        }

        // Existing strained relation between the two — a forced pair would
        // backfire even if every other axis lines up.
        if let Some(rel) = mentor.relations.get_player(mentee.id)
            && (rel.level <= -50.0 || rel.trust <= 20.0)
        {
            score -= 25.0;
        }

        score
    }

    pub(crate) fn languages_overlap(a: &Player, b: &Player) -> bool {
        let a_set: FxHashSet<Language> = a
            .languages
            .iter()
            .filter(|l| l.is_native || l.proficiency >= 60)
            .map(|l| l.language)
            .collect();
        if a_set.is_empty() {
            return false;
        }
        b.languages
            .iter()
            .any(|l| (l.is_native || l.proficiency >= 60) && a_set.contains(&l.language))
    }
}

/// Orchestrates the weekly mentorship pass: ranks candidates via
/// [`MentorshipScorer`], greedily pairs them, and applies personality drift
/// (or friction, for toxic mentors) on the mentee side.
pub struct MentorshipProcessor;

impl MentorshipProcessor {
    /// Walk the main team and build mentorship pairings. Each mentor teaches
    /// at most one mentee per pass, and each mentee has exactly one mentor.
    /// Returns the pairings that were applied this tick so callers can surface
    /// them to the UI / result stream.
    pub fn process(
        players: &mut [Player],
        date: NaiveDate,
        head_of_youth_wwy: u8,
        team: u32,
    ) -> Vec<MentorshipPairing> {
        let mut pairings = Self::ongoing(players, date, team);
        let (mut mentors, mut mentees) = Self::score_candidates(players, date);
        // Sort by score — best mentors/mentees first.
        mentors.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
        mentees.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
        for (i, j, compat) in Self::match_pairs(players, date, &mentors, &mentees) {
            Self::assign(players, i, j, team, date);
            pairings.push((i, j, compat));
        }

        // Head of Youth Development amplifies transfer rate: elite HoY → +25%.
        let hoy_factor = 1.0 + (head_of_youth_wwy as f32 / 20.0 - 0.5).max(0.0) * 0.5;
        let mut applied: Vec<MentorshipPairing> = Vec::with_capacity(pairings.len());

        for (mentor_idx, mentee_idx, compat) in &pairings {
            let Some(date) = Self::meeting(players, *mentor_idx, *mentee_idx, date, team) else {
                continue;
            };
            let mentor_id = players[*mentor_idx].id;
            let mentee_id = players[*mentee_idx].id;
            let (mentor_prof, mentor_amb, mentor_det, mentor_controversy) = {
                let mentor = &players[*mentor_idx];
                (
                    mentor.attributes.professionalism,
                    mentor.attributes.ambition,
                    mentor.skills.mental.determination,
                    mentor.attributes.controversy,
                )
            };

            // Bad-mentor rule: low professionalism / high controversy mentors
            // can sour the mentee instead of guiding them. 20% deterministic
            // weekly chance of negative influence.
            let bad_mentor = mentor_prof < 8.0 || mentor_controversy > 16.0;
            let bad_roll = Self::bad_mentor_roll(mentor_id, mentee_id, date) < 0.20;

            // Step size scales with compatibility tier.
            let (step_factor, bond_mag) = if *compat >= 75.0 {
                (1.0, 0.20)
            } else {
                // 55..74 tier
                (0.6, 0.10)
            };
            let step = 0.020 * step_factor * hoy_factor;

            let mentee = &mut players[*mentee_idx];
            if bad_mentor && bad_roll {
                mentee.apply_bad_mentorship(mentor_id, date);
            } else {
                mentee.apply_healthy_mentorship(
                    mentor_id,
                    mentor_prof,
                    mentor_amb,
                    mentor_det,
                    step,
                    bond_mag,
                    *compat,
                    date,
                );
            }
            if !(bad_mentor && bad_roll) {
                let mentor = &mut players[*mentor_idx];
                mentor.mentored_on(date);
                mentor.relations.update_with_type(
                    mentee_id,
                    bond_mag,
                    ChangeType::MentorshipBond,
                    date,
                );
            }
            applied.push(MentorshipPairing {
                mentor_id,
                mentee_id,
            });
        }

        applied
    }

    fn assign(players: &mut [Player], i: usize, j: usize, team: u32, day: NaiveDate) {
        let focus = match players[j].position().position_group() {
            PlayerFieldPositionGroup::Defender | PlayerFieldPositionGroup::Goalkeeper => {
                SkillKey::Positioning
            }
            PlayerFieldPositionGroup::Midfielder => SkillKey::Decisions,
            PlayerFieldPositionGroup::Forward => SkillKey::OffTheBall,
        };
        for (who, other, teaching) in [(i, j, true), (j, i, false)] {
            let partner = players[other].id;
            let p = &mut players[who];
            p.decision_history.mentoring.push(MentoringPeriod {
                team,
                partner,
                teaching,
                focus,
                assigned: day,
                review: day + Duration::weeks(12),
                last_check: None,
                last_meeting: None,
                meetings: 0,
                absences: 0,
                ended: None,
            });
            p.statuses.add(
                day,
                if teaching {
                    PlayerStatusType::Lrn
                } else {
                    PlayerStatusType::Tut
                },
            );
        }
    }

    fn ongoing(players: &mut [Player], day: NaiveDate, team: u32) -> Vec<(usize, usize, f32)> {
        let mut ongoing = Vec::new();
        for i in 0..players.len() {
            let Some(period) = players[i].active_pair().copied() else {
                continue;
            };
            let partner = players.iter().position(|p| {
                p.id == period.partner
                    && p.active_pair()
                        .is_some_and(|m| m.partner == players[i].id && m.team == team)
            });
            let stale = (day - period.last_meeting.unwrap_or(period.assigned)).num_days() >= 35;
            if let Some(j) = partner
                && period.team == team
                && day < period.review
                && !stale
            {
                if period.teaching {
                    ongoing.push((
                        i,
                        j,
                        MentorshipScorer::compatibility(&players[i], &players[j], day),
                    ));
                }
            } else {
                players[i].close_mentoring(day);
            }
        }
        ongoing
    }

    fn meeting(
        players: &mut [Player],
        i: usize,
        j: usize,
        day: NaiveDate,
        team: u32,
    ) -> Option<NaiveDate> {
        let period = players[i].active_pair()?;
        if period
            .last_check
            .is_some_and(|last| (day - last).num_days() < 7)
        {
            return None;
        }
        let since = period.last_check.map_or(period.assigned, |last| {
            (last + Duration::days(1)).max(day - Duration::days(6))
        });
        let meeting =
            players[i]
                .training_history
                .shared_work(&players[j].training_history, team, since, day);
        for who in [i, j] {
            let p = &mut players[who];
            let entry = p.decision_history.mentoring.last_mut()?;
            entry.last_check = Some(day);
            if let Some(session) = meeting {
                if entry.meetings == 0 {
                    p.relations.set_mentorship(
                        entry.partner,
                        if entry.teaching {
                            MentorshipType::Mentee
                        } else {
                            MentorshipType::Mentor
                        },
                    );
                }
                entry.meetings += 1;
                entry.last_meeting = Some(session);
            } else if day != entry.assigned {
                entry.absences += 1;
            }
        }
        meeting
    }

    fn score_candidates(players: &[Player], date: NaiveDate) -> (Candidates, Candidates) {
        let mut mentors = Candidates::new();
        let mut mentees = Candidates::new();
        for (idx, p) in players.iter().enumerate() {
            // Already paired? Let the existing pairing finish before
            // re-pairing.
            if p.active_pair().is_some()
                || p.statuses.has(PlayerStatusType::Inj)
                || p.statuses.is_on_international_duty()
                || p.player_attributes.is_injured
                || p.decision_history
                    .mentoring
                    .last()
                    .is_some_and(|m| m.ended == Some(date))
            {
                continue;
            }
            let group = p.position().position_group();
            let m_score = MentorshipScorer::mentor(p, date);
            if m_score > 10.0 && !p.statuses.has(PlayerStatusType::Lrn) {
                mentors.push((idx, m_score, group));
            }
            let n_score = MentorshipScorer::mentee_need(p, date);
            if n_score > 6.0 && !p.statuses.has(PlayerStatusType::Tut) {
                mentees.push((idx, n_score, group));
            }
        }
        (mentors, mentees)
    }

    fn match_pairs(
        players: &[Player],
        date: NaiveDate,
        mentors: &[(usize, f32, PlayerFieldPositionGroup)],
        mentees: &[(usize, f32, PlayerFieldPositionGroup)],
    ) -> Vec<(usize, usize, f32)> {
        // Greedy same-position-group matching, gated on compatibility.
        let mut used_mentors: Vec<bool> = vec![false; mentors.len()];
        let mut pairings: Vec<(usize, usize, f32)> = Vec::new();
        for (mentee_idx, _, mentee_group) in mentees {
            // Find best compatibility-scoring mentor in same group.
            let mut best: Option<(usize, f32)> = None;
            for (mi, (mentor_idx, _, mentor_group)) in mentors.iter().enumerate() {
                if used_mentors[mi] {
                    continue;
                }
                if mentor_group != mentee_group {
                    continue;
                }
                let compat = MentorshipScorer::compatibility(
                    &players[*mentor_idx],
                    &players[*mentee_idx],
                    date,
                );
                if compat < MIN_COMPATIBILITY {
                    continue;
                }
                match best {
                    Some((_, b)) if b >= compat => {}
                    _ => best = Some((mi, compat)),
                }
            }
            if let Some((mi, compat)) = best {
                let mentor_idx = mentors[mi].0;
                pairings.push((mentor_idx, *mentee_idx, compat));
                used_mentors[mi] = true;
            }
        }
        pairings
    }
}

impl Player {
    fn apply_bad_mentorship(&mut self, mentor_id: u32, date: NaiveDate) {
        self.decision_history.last_mentoring_session = Some((date, mentor_id, false));
        // Negative influence — pull mentee's professionalism down a notch and
        // record training friction with the mentor.
        self.attributes.professionalism =
            (self.attributes.professionalism - 0.010).clamp(0.0, 20.0);
        self.relations
            .update_with_type(mentor_id, -0.15, ChangeType::TrainingFriction, date);

        // Repeated incidents (last 30 days had a similar event) escalate to a
        // visible ConflictWithTeammate event.
        let recent_friction = self
            .happiness
            .recent_events
            .iter()
            .filter(|e| {
                e.event_type == HappinessEventType::ConflictWithTeammate
                    && e.partner_player_id == Some(mentor_id)
                    && e.days_ago <= 30
            })
            .count();
        if recent_friction < 1 {
            return;
        }

        let mag = -1.5;
        let snapshot = self
            .relations
            .get_player(mentor_id)
            .map(|r| (r.level, r.trust, r.friendship, r.professional_respect));
        let mut ctx = HappinessEventContext::new(
            HappinessEventCause::LeadershipDispute,
            HappinessEventSeverity::from_magnitude(mag),
            HappinessEventScope::TrainingGround,
        )
        .with_evidence(HappinessEventEvidence::MentorInfluence)
        .with_evidence(HappinessEventEvidence::RepeatedIncident)
        .with_follow_up(HappinessEventFollowUp::ManagerInterventionRisk)
        .with_teammate_conflict_context(TeammateConflictContext::new(
            TeammateConflictReason::LeadershipChallenge,
            ConflictLocation::TrainingGround,
        ));
        if let Some((level, trust, friendship, prof)) = snapshot {
            ctx = ctx
                .with_relationship_levels(level, level)
                .with_relationship_axes(trust, friendship, prof);
        }
        // 30-day partner cooldown + shared same-tick conflict budget via the
        // central helper.
        self.happiness
            .try_add_partner_context_with_same_tick_budget(
                HappinessEventType::ConflictWithTeammate,
                mag,
                mentor_id,
                || ctx,
                30,
                PlayerHappiness::MAX_CONFLICT_WITH_TEAMMATE_PER_TICK,
            );
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_healthy_mentorship(
        &mut self,
        mentor_id: u32,
        mentor_professionalism: f32,
        mentor_ambition: f32,
        mentor_determination: f32,
        step: f32,
        bond_mag: f32,
        compatibility: f32,
        date: NaiveDate,
    ) {
        self.decision_history.last_mentoring_session = Some((date, mentor_id, true));
        // Healthy mentoring — drift personality and bond.
        self.on_mentored(
            &Mentoring {
                professionalism: mentor_professionalism,
                ambition: mentor_ambition,
                determination: mentor_determination,
                step,
            },
            date,
        );
        self.relations
            .update_with_type(mentor_id, bond_mag, ChangeType::MentorshipBond, date);

        // Partner-tagged event — tier 75+ is meaningful enough to log. Routes
        // through the central budget+cooldown helper so repeated healthy
        // mentorship can't spam the bonding feed, and so the row shares the
        // same-tick bonding ceiling with the behaviour-pass and
        // training-friction emitters.
        if compatibility < 75.0 {
            return;
        }
        let mag = 0.6;
        let snapshot = self
            .relations
            .get_player(mentor_id)
            .map(|r| (r.level, r.trust, r.friendship, r.professional_respect));
        let mut ctx = HappinessEventContext::new(
            HappinessEventCause::TrainingPartnership,
            HappinessEventSeverity::from_magnitude(mag),
            HappinessEventScope::TrainingGround,
        )
        .with_evidence(HappinessEventEvidence::MentorInfluence)
        .with_follow_up(HappinessEventFollowUp::TrendImproving);
        if let Some((level, trust, friendship, prof)) = snapshot {
            ctx = ctx
                .with_relationship_levels(level, level)
                .with_relationship_axes(trust, friendship, prof);
        }
        self.happiness
            .try_add_partner_context_with_same_tick_budget(
                HappinessEventType::TeammateBonding,
                mag,
                mentor_id,
                || ctx,
                30,
                PlayerHappiness::MAX_TEAMMATE_BONDING_PER_TICK,
            );
    }
}

impl MentorshipProcessor {
    /// Deterministic 0..1 roll for the bad-mentor test. Same mentor + mentee +
    /// date returns the same number — keeps tests reproducible.
    fn bad_mentor_roll(mentor_id: u32, mentee_id: u32, date: NaiveDate) -> f32 {
        use chrono::Datelike;
        let h = (mentor_id as u64)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add((mentee_id as u64).wrapping_mul(0xC6BC_279E_9286_5A2B))
            .wrapping_add(date.num_days_from_ce() as u64);
        let frac = ((h >> 13) as u32 as f32) / (u32::MAX as f32);
        frac.clamp(0.0, 0.999)
    }
}

// `RelationshipChange` is referenced in match-event helpers via the public
// re-export. Re-exporting here so this file stays self-contained.
#[allow(dead_code)]
type _RelationshipChangeAlias = RelationshipChange;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::builder::PlayerBuilder;
    use crate::club::player::personality::language::Language;
    use crate::club::player::personality::language::PlayerLanguage;
    use crate::shared::fullname::FullName;
    use crate::{
        HappinessEventScope, HappinessEventSeverity, HappinessEventType, PersonAttributes,
        PlayerAttributes, PlayerPosition, PlayerPositionType, PlayerPositions, PlayerSkills,
    };

    /// Fixture factory for the mentorship tests. Kept behind a named
    /// struct so the file holds no bare free helpers.
    struct Fixtures;

    impl Fixtures {
        fn date(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }

        /// Personality block tuned so a player built from it is neither
        /// `bad_mentor` (prof < 8 || controversy > 16) nor a hot-head.
        fn calm_pro() -> PersonAttributes {
            PersonAttributes {
                adaptability: 14.0,
                ambition: 12.0,
                controversy: 5.0,
                loyalty: 12.0,
                pressure: 12.0,
                professionalism: 16.0,
                sportsmanship: 14.0,
                temperament: 14.0,
                consistency: 14.0,
                important_matches: 12.0,
                dirtiness: 5.0,
            }
        }

        fn build(
            id: u32,
            birth: NaiveDate,
            person: PersonAttributes,
            leadership: f32,
            determination: f32,
            teamwork: f32,
        ) -> Player {
            let mut skills = PlayerSkills::default();
            skills.mental.leadership = leadership;
            skills.mental.determination = determination;
            skills.mental.teamwork = teamwork;
            let mut p = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("T".into(), id.to_string()))
                .birth_date(birth)
                .country_id(1)
                .attributes(person)
                .skills(skills)
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 20,
                    }],
                })
                .player_attributes(PlayerAttributes::default())
                .build()
                .unwrap();
            // Shared native language so MentorshipScorer::compatibility
            // grants the +15 language bonus.
            p.languages.push(PlayerLanguage::native(Language::English));
            p
        }

        /// Veteran mentor — professional, calm, leadership-strong.
        fn mentor(id: u32, today: NaiveDate) -> Player {
            Self::build(
                id,
                today
                    .checked_sub_signed(chrono::Duration::days(365 * 32))
                    .unwrap_or(today),
                Self::calm_pro(),
                17.0,
                15.0,
                14.0,
            )
        }

        /// Young mentee — low prof so the mentor lift is steep and the
        /// compatibility bonus for "low-prof mentee + high-prof mentor"
        /// kicks in.
        fn mentee(id: u32, today: NaiveDate) -> Player {
            let mut weak = Self::calm_pro();
            weak.professionalism = 9.0;
            weak.ambition = 12.0;
            Self::build(
                id,
                today
                    .checked_sub_signed(chrono::Duration::days(365 * 19))
                    .unwrap_or(today),
                weak,
                7.0,
                12.0,
                10.0,
            )
        }

        fn count_bonding(p: &Player, partner: u32) -> usize {
            p.happiness
                .recent_events
                .iter()
                .filter(|e| {
                    e.event_type == HappinessEventType::TeammateBonding
                        && e.partner_player_id == Some(partner)
                })
                .count()
        }

        fn count_conflicts(p: &Player) -> usize {
            p.happiness
                .recent_events
                .iter()
                .filter(|e| e.event_type == HappinessEventType::ConflictWithTeammate)
                .count()
        }

        /// Pre-seed a same-tick `TeammateBonding` row so the shared
        /// budget on the mentee already has prior occupancy when the
        /// healthy mentorship path tries to push its own row.
        fn seed_same_tick_bonding(player: &mut Player, partner: u32) {
            let ctx = HappinessEventContext::new(
                HappinessEventCause::TrainingPartnership,
                HappinessEventSeverity::Minor,
                HappinessEventScope::TrainingGround,
            );
            player.happiness.add_event_with_context(
                HappinessEventType::TeammateBonding,
                0.6,
                Some(partner),
                ctx,
            );
        }
    }

    #[test]
    fn ten_shared_weeks_count_once_and_a_move_closes_the_pair() {
        use crate::TrainingType;
        use crate::club::player::mind::GoalKind;
        use crate::club::player::mind::objective::{Action, Measure, Objective};
        use crate::club::player::training::observation::TrainingPlace;
        use crate::club::player::training::{DrillReport, SessionReport};
        let start = Fixtures::date(2026, 1, 1);
        let mut players = vec![Fixtures::mentor(1, start), Fixtures::mentee(2, start)];
        let passing = players[1].skills.technical.passing;
        players[0].mind.career.objective = Some(Objective {
            reason: GoalKind::RetireOnMyTerms,
            plan: None,
            club: 1,
            action: Action::Mentor,
            measure: Measure::Mentoring,
            baseline: 0,
            progress: 0,
            target: 2,
            chosen: start,
            review: start + Duration::weeks(12),
            fallback: None,
            strength: 1.0,
        });
        for n in 0..12 {
            let day = start + Duration::weeks(n);
            for p in &mut players {
                if p.id == 2 && matches!(n, 3 | 8) {
                    continue;
                }
                p.training_history.record_session(&SessionReport {
                    drill: Some(DrillReport {
                        effort: 12.0,
                        focus: 13.0,
                        execution: 11.0,
                    }),
                    registration: p.registration,
                    date: day,
                    place: TrainingPlace {
                        club: Some(1),
                        team: Some(11),
                    },
                    session: TrainingType::TeamShape,
                    ordinal: 0,
                    coach: 31,
                    position: p.position(),
                    grade: 14.0,
                });
            }
            MentorshipProcessor::process(&mut players, day, 15, 11);
            assert!(MentorshipProcessor::process(&mut players, day, 15, 11).is_empty());
            if n == 1 {
                assert_eq!(players[0].mind.career.objective.unwrap().progress, 2)
            }
        }
        let m = players[0].active_pair().unwrap();
        assert_eq!((m.meetings, m.absences), (10, 2));
        assert!(players[1].mentoring_focus().is_some());
        assert_eq!(players[1].skills.technical.passing, passing);
        assert_eq!(players[1].statistics.total_games(), 0);
        let mut stranger = Fixtures::mentee(4, start);
        let exit = start + Duration::weeks(12);
        assert!(players[1].mentor_left(1, exit, 1));
        assert!(players[1].mentor_left(1, exit, 1));
        assert!(!stranger.mentor_left(1, exit, 1));
        let losses = |p: &Player| {
            p.happiness
                .recent_events
                .iter()
                .filter(|e| e.event_type == HappinessEventType::MentorDeparted)
                .count()
        };
        assert_eq!((losses(&players[1]), losses(&stranger)), (1, 0));
        players[0] = Fixtures::mentor(3, start);
        MentorshipProcessor::process(&mut players, start + Duration::weeks(12), 15, 11);
        assert!(players[1].active_pair().is_none());
        MentorshipProcessor::process(&mut players, start + Duration::weeks(13), 15, 11);
        assert_eq!(players[1].active_pair().unwrap().partner, 3);
        assert_eq!(players[1].decision_history.mentoring[0].meetings, 10);
    }

    #[test]
    fn repeated_healthy_mentorship_does_not_spam_bonding_rows() {
        // 30 weekly mentorship ticks with the same healthy pair must
        // produce at most one visible TeammateBonding row: the 30-day
        // per-partner cooldown on the central emit helper holds even
        // when Tut is cleared between ticks (without the cooldown the
        // helper would emit ~30 rows, all `days_ago == 0` because no
        // decay runs in the test).
        let start = Fixtures::date(2026, 1, 1);
        let mentor_id = 1u32;
        let mentee_id = 2u32;
        let mut players = vec![
            Fixtures::mentor(mentor_id, start),
            Fixtures::mentee(mentee_id, start),
        ];

        for week in 0..30 {
            let day = start
                .checked_add_signed(chrono::Duration::days(week * 7))
                .unwrap();
            for p in players.iter_mut() {
                p.statuses.remove(PlayerStatusType::Tut);
                p.statuses.remove(PlayerStatusType::Lrn);
            }
            MentorshipProcessor::process(&mut players, day, 15, 11);
        }

        let mentee = players.iter().find(|p| p.id == mentee_id).unwrap();
        assert!(
            Fixtures::count_bonding(mentee, mentor_id) <= 1,
            "partner cooldown must collapse repeated healthy mentorship to one visible row (got {})",
            Fixtures::count_bonding(mentee, mentor_id)
        );
    }

    #[test]
    fn mentorship_bonding_respects_same_tick_budget() {
        // Pre-seed the bonding budget so the central same-tick helper
        // is already at cap when mentorship runs. The healthy path
        // would otherwise emit a TeammateBonding row for this pair —
        // it must refuse because the budget is full.
        let start = Fixtures::date(2026, 1, 1);
        let mentor_id = 1u32;
        let mentee_id = 2u32;
        let mut players = vec![
            Fixtures::mentor(mentor_id, start),
            Fixtures::mentee(mentee_id, start),
        ];

        if let Some(mentee) = players.iter_mut().find(|p| p.id == mentee_id) {
            for partner in [97u32, 98, 99] {
                Fixtures::seed_same_tick_bonding(mentee, partner);
            }
        }

        MentorshipProcessor::process(&mut players, start, 15, 11);

        let mentee = players.iter().find(|p| p.id == mentee_id).unwrap();
        assert_eq!(
            Fixtures::count_bonding(mentee, mentor_id),
            0,
            "mentorship bonding must defer when the same-tick budget is full"
        );
        // The pre-existing bonding rows remain — the budget caps
        // additions, it doesn't evict.
        let total_bonding = mentee
            .happiness
            .recent_events
            .iter()
            .filter(|e| e.event_type == HappinessEventType::TeammateBonding)
            .count();
        assert_eq!(total_bonding, 3);
    }

    #[test]
    fn mentorship_negative_conflict_respects_same_tick_budget() {
        // Two same-tick conflict rows are already on the mentee's
        // feed. A bad-mentor pair with prior friction would normally
        // emit a third ConflictWithTeammate row on the healthy path's
        // alternate branch — the central budget must refuse it.
        let start = Fixtures::date(2026, 1, 1);
        let mentor_id = 1u32;
        let mentee_id = 2u32;

        // Toxic mentor: low prof flips `bad_mentor` true; everything
        // else stays calm so the pair still scores above the
        // compatibility floor.
        let mut toxic = Fixtures::calm_pro();
        toxic.professionalism = 5.0;
        let mentor = Fixtures::build(
            mentor_id,
            start
                .checked_sub_signed(chrono::Duration::days(365 * 32))
                .unwrap(),
            toxic,
            17.0,
            15.0,
            14.0,
        );
        let mut mentee = Fixtures::mentee(mentee_id, start);

        // Recent friction: pre-seed a partner-tagged conflict so the
        // negative-mentorship branch escalates to the visible
        // ConflictWithTeammate row.
        let friction_ctx = HappinessEventContext::new(
            HappinessEventCause::LeadershipDispute,
            HappinessEventSeverity::Moderate,
            HappinessEventScope::TrainingGround,
        );
        mentee.happiness.add_event_with_context(
            HappinessEventType::ConflictWithTeammate,
            -1.0,
            Some(mentor_id),
            friction_ctx.clone(),
        );
        // Fill the rest of the same-tick conflict budget with rows
        // tagged to other partners so the helper sees the cap is hit.
        for partner in [98u32, 99] {
            mentee.happiness.add_event_with_context(
                HappinessEventType::ConflictWithTeammate,
                -1.0,
                Some(partner),
                friction_ctx.clone(),
            );
        }
        let before = Fixtures::count_conflicts(&mentee);
        assert!(before >= 2, "test setup should fill the same-tick budget");

        let mut players = vec![mentor, mentee];
        MentorshipProcessor::process(&mut players, start, 15, 11);

        let mentee = players.iter().find(|p| p.id == mentee_id).unwrap();
        assert_eq!(
            Fixtures::count_conflicts(mentee),
            before,
            "mentorship must not push a third visible conflict row when the same-tick budget is full"
        );
    }
}
