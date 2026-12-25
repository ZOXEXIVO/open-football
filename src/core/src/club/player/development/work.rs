//! Work done on a player's attributes, and the one rule that turns it into
//! ability: progress along his blueprint, read against the headroom his
//! ceilings leave, at his plasticity, as much as he takes in, inside his
//! potential.

use super::allocation::Ratings;
use super::blueprint::SkillBlueprint;
use super::ceilings::PositionalSkillCeilings;
use super::ledger::GrowthSource;
use super::settlement::Settlement;
use super::skills_array::{SKILL_COUNT, SkillKey};
use super::weakness::Weakness;
use crate::club::player::maturation::SkillMaturation;
use crate::club::player::player::Player;
use crate::club::player::training::observation::{GrowthObservation, TrainingObservation};
use crate::utils::DateUtils;
use crate::{PlayerPositionType, PlayerSkills};
use chrono::NaiveDate;

/// What one session gave one player: repetitions of each attribute, and
/// their quality (the coach who took him, the facility, how well he
/// executed the session, the squad's chemistry and his bond with the coach).
#[derive(Debug, Clone, Copy)]
pub struct SessionWork {
    reps: [f32; SKILL_COUNT],
    quality: f32,
}

impl Default for SessionWork {
    fn default() -> Self {
        SessionWork {
            reps: [0.0; SKILL_COUNT],
            quality: 1.0,
        }
    }
}

impl SessionWork {
    pub fn practise(&mut self, key: SkillKey, reps: f32) {
        self.reps[key.idx()] += reps;
    }

    pub fn reps(&self, key: SkillKey) -> f32 {
        self.reps[key.idx()]
    }

    pub fn total_reps(&self) -> f32 {
        self.reps.iter().sum()
    }

    pub fn quality(&self) -> f32 {
        self.quality
    }

    pub fn scale_reps(&mut self, factor: f32) {
        for r in &mut self.reps {
            *r *= factor;
        }
    }

    pub fn scale_quality(&mut self, factor: f32) {
        self.quality *= factor;
    }

    pub(super) fn reps_at(&self, idx: usize) -> f32 {
        self.reps[idx]
    }
}

/// How much recent practice a player can bring into his next game, and
/// how far sustained, well-prepared football has advanced his development.
/// Only the preparation fades. Neither figure grants a skill or a minute.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct MatchPreparation {
    last: Option<NaiveDate>,
    recent: f32,
    experience: f32,
}

impl MatchPreparation {
    // At 40-45 full games a season this takes roughly eight excellent
    // seasons. These are effective games after fit, preparation and
    // absorption, so a difficult spell can take considerably longer.
    const CAREER_GAMES: f32 = 330.;
    // Two more 45-game seasons for keeper craft. This keeps late
    // experience valuable after the body has reached its own peak.
    const KEEPER_GAMES: f32 = 420.;

    /// A week without sessions halves preparation. Use elapsed days so a
    /// layoff, a season break or a change of club needs no special handling.
    fn remaining(&self, date: NaiveDate) -> f32 {
        let Some(last) = self.last else {
            return 0.;
        };
        let days = (date - last).num_days().max(0) as f32;
        self.recent * (-days / 7.).exp2()
    }

    pub fn train(&mut self, date: NaiveDate, reps: f32, quality: f32) {
        // Ordinary drills already earn their own gains. Good coaching,
        // facilities, rapport and execution add to match preparation.
        // One full technical session supplies up to half the remaining room.
        let support = ((quality - 0.65) / 0.75).clamp(0., 1.);
        let dose = (reps / 0.40).clamp(0., 0.5) * support;
        if dose > 0. {
            let recent = self.remaining(date);
            self.recent = recent + (1. - recent) * dose;
            self.last = Some(date);
        }
    }

    pub fn play(&mut self, date: NaiveDate, matches: f32, absorption: f32) -> f32 {
        let ready = self.remaining(date);
        let learned = matches * ready * absorption / Self::CAREER_GAMES;
        self.experience = (self.experience + learned).min(Self::KEEPER_GAMES / Self::CAREER_GAMES);
        1. + 2. * ready * self.experience()
    }

    pub fn experience(&self) -> f32 {
        // A few good sessions cannot replace missed seasons of football.
        self.experience.min(1.).powi(2)
    }

    /// The same prepared minutes bring goalkeeping craft to maturity
    /// more slowly. Other families and the response to work keep 330.
    pub fn keeper_experience(&self) -> f32 {
        (self.experience * (Self::CAREER_GAMES / Self::KEEPER_GAMES))
            .min(1.)
            .powi(2)
    }
}

/// How much of the work that reaches him a player takes in: his character
/// (professionalism, ambition, determination, work rate) and the state of
/// his body (condition, jadedness, the recovery he owes).
pub(super) struct Absorption;

impl Absorption {
    pub(super) fn of(player: &Player) -> f32 {
        Self::character(player) * Self::body(player)
    }

    fn character(player: &Player) -> f32 {
        let weighted = player.attributes.professionalism * 0.40
            + player.attributes.ambition * 0.25
            + player.skills.mental.determination * 0.20
            + player.skills.mental.work_rate * 0.15;
        0.4 + weighted / 20.0 * 1.2
    }

    fn body(player: &Player) -> f32 {
        let condition =
            (player.player_attributes.condition_percentage() as f32 / 100.0).clamp(0.0, 1.0);
        let jaded = (player.player_attributes.jadedness.max(0) as f32 / 10_000.0).clamp(0.0, 1.0);
        let debt = (player.load.recovery_debt / 800.0).clamp(0.0, 1.0);
        ((0.55 + condition * 0.45) * (1.0 - jaded * 0.35) * (1.0 - debt * 0.2)).clamp(0.4, 1.0)
    }
}

/// Effective training and match work can arrive in bursts. Limit how
/// quickly it can become lasting ability, using the remaining skill-derived
/// gap. Unused room expires, so a long break cannot fund a breakout week.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct DevelopmentPace {
    pub(super) last: Option<NaiveDate>,
    pub(super) available: f64,
    /// Keep a sub-rating remainder for the next day. Repeated taps on a
    /// saturated day cannot concentrate rounding dust into one attribute.
    pub(super) saturated: bool,
}

impl DevelopmentPace {
    pub(super) fn part(self, share: f64) -> Self {
        Self {
            last: self.last,
            available: self.available * share,
            saturated: self.saturated,
        }
    }

    // A few very productive weeks are possible, even for an occasional
    // starter. Allow up to six weeks between spells, never an entire year.
    const DAYS: f64 = 42.;

    /// A fixed fraction of the career rate, tapering only with this
    /// group's remaining amount. Settlement debits the stored gain.
    pub(super) fn allowance(
        &mut self,
        date: NaiveDate,
        fraction: f64,
        remaining: f64,
        football: f32,
    ) -> f64 {
        if fraction <= 0. {
            return 0.;
        }
        if self.saturated && self.last.is_some_and(|last| last >= date) {
            return 0.;
        }
        self.saturated = false;
        // A group cannot draw on spare pace elsewhere. Keep a little
        // more of the bounded rate available before football is banked.
        let annual =
            fraction * (21. + 9. * f64::from(football)) * remaining / (remaining + 10. * fraction);
        let daily = annual / 365.25;
        let days = self
            .last
            .map_or(Self::DAYS, |last| (date - last).num_days().max(0) as f64);
        self.last = Some(self.last.map_or(date, |last| last.max(date)));
        self.available = (self.available + days * daily).min(Self::DAYS * daily);
        self.available
    }

    #[cfg(test)]
    fn share(&mut self, date: NaiveDate, gap: f64, football: f32, wanted: f64) -> f64 {
        let available = self.allowance(date, 1., gap, football);
        self.available = (available - wanted).max(0.);
        (available / wanted).min(1.)
    }
}

/// Holds a profile's ability at his potential: a change that would score
/// past it keeps its losses and gives back its gains in proportion.
pub(super) struct PotentialBudget;

impl PotentialBudget {
    pub(super) fn hold(
        player: &Player,
        before: &[f32; SKILL_COUNT],
        after: [f32; SKILL_COUNT],
    ) -> [f32; SKILL_COUNT] {
        let position = player.position();
        let potential = player.player_attributes.potential_ability;
        let ca_of = |arr: &[f32; SKILL_COUNT]| -> u8 {
            let mut probe = player.skills;
            probe.write_from_array(arr);
            probe.calculate_ability_for_position(position)
        };
        if ca_of(&after) <= potential {
            return after;
        }
        let blend = |t: f32| -> [f32; SKILL_COUNT] {
            let mut out = *before;
            for i in 0..SKILL_COUNT {
                let d = after[i] - before[i];
                out[i] = before[i] + if d > 0.0 { d * t } else { d };
            }
            out
        };
        if ca_of(&blend(0.0)) >= potential {
            return blend(0.0);
        }
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..8 {
            let mid = (lo + hi) * 0.5;
            if ca_of(&blend(mid)) > potential {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        blend(lo)
    }
}

impl Weakness {
    /// Scale useful work by the player's remaining range. Experience helps
    /// with the last part in matches, but neither source can cross the limit.
    fn gain(
        &self,
        key: SkillKey,
        value: f32,
        target: f32,
        ceiling: f32,
        work: f32,
        experience: Option<f32>,
    ) -> f32 {
        if value <= 0. || value >= ceiling || work <= 0. {
            return 0.;
        }
        let floor = SkillBlueprint::ZERO.min(target * 0.5);
        let range = (target - floor).max(0.5);
        let headroom = ((ceiling - value) / (ceiling - floor).max(0.5)).clamp(0.0, 1.0);
        let response = experience.map_or(headroom, |played| {
            headroom + played * (headroom.sqrt() - headroom)
        });
        let priority = 1. + self.need(key, value);
        (work * response * priority * range).min(ceiling - value)
    }
}

impl PositionalSkillCeilings {
    fn for_work(
        p: &Player,
        age: f32,
        weights: &Ratings,
        level: f32,
        work: &Ratings,
        source: GrowthSource,
    ) -> Self {
        let wanted = |i: usize| work[i] > 0.;
        if source == GrowthSource::Matches {
            let held = Self::held_shares(p, age);
            Self::sized_where(p, age, &held, weights, Some(level), wanted)
        } else {
            Self::training_where(p, age, weights, Some(level), wanted)
        }
    }
}

impl Player {
    /// Turn `work` (progress per attribute before his plasticity, his
    /// absorption and his headroom) into attribute change. Each attribute
    /// moves by a share of his own range, from the scale's zero (or half
    /// its target, if lower) to its target at his potential. The rate slows
    /// near a ceiling. Scale unusually fast gains within their own
    /// spending group. Matches alone can use the whole limit.
    pub(super) fn grow(
        &mut self,
        work: &[f32; SKILL_COUNT],
        date: NaiveDate,
        played: Option<PlayerPositionType>,
    ) {
        let prices = played.map(PlayerSkills::ability_weights);
        let source = if prices.is_some() {
            GrowthSource::Matches
        } else {
            GrowthSource::Sessions
        };
        let age = DateUtils::age_in_years(self.birth_date, date);
        let maturity_age = self.development.age(age);
        let (weights, level) = self.development.profile(self);
        let ceilings = PositionalSkillCeilings::for_work(self, age, &weights, level, work, source);
        let absorb = Absorption::of(self);
        let before = self.skills_to_array();
        let weaknesses = Weakness::new(&before, self.position().is_goalkeeper());
        let score = SkillBlueprint::score(self.position(), &before);
        let remaining = self
            .player_attributes
            .potential_ability
            .saturating_sub(score.round().clamp(1., 200.) as u8);
        let experience = prices.map(|_| self.development.preparation.experience());
        let position = self.position();
        let mut after = before;
        let mut excluded = 0;
        let mut below_precision = 0;
        for i in 0..SKILL_COUNT {
            let value = before[i];
            if work[i] <= 0.0 || value <= 0.0 || PositionalSkillCeilings::is_condition(i) {
                continue;
            }
            // Unpriced gains alone would otherwise bypass the budget.
            if remaining == 0
                && (PlayerSkills::ability_weights(position)[i] == 0.
                    || weaknesses.need(SkillKey::ALL[i], value) > 0.)
            {
                excluded |= 1 << i;
                continue;
            }
            let ceiling = ceilings.at(i);
            if value >= ceiling {
                continue;
            }
            let target = (level * weights[i]).clamp(1.0, 20.0);
            let plasticity = SkillMaturation::plasticity(
                maturity_age - SkillMaturation::attribute_shift(i),
                PositionalSkillCeilings::maturation_group(i),
            );
            let effort = work[i] * plasticity * absorb;
            let gain =
                weaknesses.gain(SkillKey::ALL[i], value, target, ceiling, effort, experience);
            after[i] = value + gain;
            if gain > 0. && after[i] == value {
                below_precision |= 1 << i;
            }
        }
        let observation = TrainingObservation::reader().map(|observer| {
            let allocation = self.development.allocation.as_ref().unwrap();
            let high = SkillKey::ALL.map(|k| allocation.high[k.idx()].max(before[k.idx()]));
            (observer, allocation.position, high)
        });
        let event = self.apply_growth(before, after, source, score, Some(date));
        if let Some((observer, opening_position, prior_high)) = observation {
            let settled = self.skills_to_array();
            observer.growth(
                self,
                GrowthObservation {
                    prices,
                    source,
                    work: Some(work),
                    limits: Some(&ceilings),
                    remaining,
                    targets: weights.map(|w| (level * w).clamp(1., 20.)),
                    before: &before,
                    proposed: &after,
                    date,
                    opening_position,
                    played,
                    prior_high,
                    groups: event.groups,
                    position_fraction: event.valuation.fraction,
                    over: event.over,
                    clipped: event.clipped,
                    excluded,
                    below_precision,
                    cost: event.costs(&prior_high, &settled),
                    settled,
                },
            );
        }
    }

    /// Land changes once for every source. Weekly changes and mentoring use
    /// the lifetime reserve without drawing on the session and match rate.
    pub(super) fn settle(
        &mut self,
        before: Ratings,
        after: Ratings,
        source: GrowthSource,
        date: NaiveDate,
    ) {
        let raw = SkillBlueprint::score(self.position(), &before);
        let trace = TrainingObservation::reader()
            .filter(|o| o.trace_changes(self.id))
            .map(|observer| {
                let allocation = self.development.allocation.as_ref().unwrap();
                (observer, allocation.position, allocation.high)
            });
        let event = self.apply_growth(before, after, source, raw, None);
        if let Some((observer, opening_position, prior_high)) = trace {
            let settled = self.skills_to_array();
            observer.growth(
                self,
                GrowthObservation {
                    date,
                    opening_position,
                    source,
                    played: None,
                    prices: None,
                    work: None,
                    limits: None,
                    remaining: self
                        .player_attributes
                        .potential_ability
                        .saturating_sub(raw.round().clamp(1., 200.) as u8),
                    targets: self.development.targets(self),
                    before: &before,
                    proposed: &after,
                    prior_high,
                    settled,
                    groups: event.groups,
                    cost: event.costs(&prior_high, &settled),
                    position_fraction: event.valuation.fraction,
                    over: event.over,
                    clipped: event.clipped,
                    excluded: 0,
                    below_precision: 0,
                },
            );
        }
    }

    fn apply_growth(
        &mut self,
        before: Ratings,
        proposed: Ratings,
        source: GrowthSource,
        raw: f32,
        date: Option<NaiveDate>,
    ) -> Settlement {
        let position = self.position();
        let pa = self.player_attributes.potential_ability;
        let pace = date.map(|day| (day, self.development.football.share()));
        let a = self
            .development
            .allocation
            .as_mut()
            .expect("blueprint before growth");
        a.protect(&before);
        let mut event = Settlement::new(a, position, pa, raw);
        let allowed = event.limit(a, &before, &proposed, source, pace);
        let after = PotentialBudget::hold(self, &before, allowed);
        event.clipped = after != allowed;
        let a = self.development.allocation.as_mut().unwrap();
        event.charge(a, &after);
        self.skills.write_from_array(&after);
        self.development.ledger.record(source, &before, &after);
        self.player_attributes.current_ability =
            self.skills.calculate_ability_for_position(position).min(pa);
        event
    }
}

#[cfg(test)]
mod tests {
    use super::{DevelopmentPace, SKILL_COUNT, SkillKey, Weakness};
    use chrono::{Duration, NaiveDate};

    #[test]
    fn comparable_work_favours_the_lowest_rating_regardless_of_skill_name() {
        use SkillKey::*;
        for keys in [
            [Marking, Dribbling, Heading],
            [Heading, Marking, Dribbling],
            [Dribbling, Heading, Marking],
            [Positioning, Decisions, Vision],
            [Strength, Pace, Agility],
            [GkPassing, GkReflexes, GkHandling],
        ] {
            let mut values = [12.; SKILL_COUNT];
            for (key, v) in keys.into_iter().zip([3., 5., 15.]) {
                values[key.idx()] = v;
            }
            let needs = Weakness::new(&values, keys[0] == GkPassing);
            let [low, mid, high] = keys.map(|key| {
                let v = values[key.idx()];
                let gain = |work, limit| needs.gain(key, v, v + 2., limit, work, None);
                assert_eq!(gain(0., v + 2.), 0.);
                assert_eq!(gain(0.02, v), 0.);
                assert!(gain(0.02, v + 0.1) < gain(0.02, v + 2.));
                assert_eq!(gain(100., v + 2.), 2.);
                gain(0.02, v + 2.)
            });
            assert!(low > mid && mid > high && high > 0.);
            assert_eq!(needs.need(keys[0], 16.), 0.);
            assert_eq!(needs.gain(keys[0], 0., 5., 3., 1., None), 0.);
        }
    }

    #[test]
    fn more_room_and_sustained_football_raise_the_rate_without_granting_work() {
        let start = NaiveDate::from_ymd_opt(2026, 6, 30).unwrap();
        let learn = |gap, football| {
            let mut pace = DevelopmentPace::default();
            pace.share(start, gap, football, 50.) * 50.
        };
        assert_eq!(learn(0., 1.), 0.);
        assert!(learn(15., 1.) < learn(90., 1.));
        assert!(learn(90., 0.) < learn(90., 1.));
        let mut pace = DevelopmentPace::default();
        assert_eq!(pace.share(start, 90., 1., 0.02), 1.);
        assert!(pace.share(start, 90., 1., 50.) * 50. < learn(90., 1.));
        assert_eq!(pace.share(start, 90., 1., 1.), 0.);
        let july = start.succ_opt().unwrap();
        let one_day = pace.share(july, 90., 1., 1.);
        assert!(one_day > 0. && one_day < 0.1);
        assert_eq!(pace.share(start, 90., 1., 1.), 0.);
        assert_eq!(pace.share(july, 90., 1., 1.), 0.);
        let back = july + Duration::weeks(60);
        assert_eq!(pace.share(back, 90., 1., 50.) * 50., learn(90., 1.));
    }
}
