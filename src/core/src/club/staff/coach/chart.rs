//! Who the coach would play in every shirt of his formation, and who
//! stands behind each of them.

use crate::club::staff::coach::memory::CoachMemoryStore;
use crate::club::staff::coach::standing::StandingRead;
use crate::club::staff::goalkeeping::KeeperRoomPlan;
use crate::club::staff::perception::{FootballObserver, RoleAssessment};
use crate::r#match::squad::selection::TacticalDuty;
use crate::utils::SlotAssignment;
use crate::{Player, PlayerPositionType, RoleFamiliarity, Tactics};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;

/// One man's place in the chart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartPlace {
    /// Index of his shirt in the formation.
    pub shirt: usize,
    pub slot: PlayerPositionType,
    /// Men planned ahead of him for the shirt: 0 is the first choice.
    pub place: usize,
    /// What the coach makes of him in that shirt: the level he can see,
    /// scaled by how well the man plays the position and moved by the trust
    /// he has earned.
    pub standing: f32,
}

/// The men planned for one shirt, first choice first.
#[derive(Debug, Clone)]
pub struct ShirtDepth {
    pub slot: PlayerPositionType,
    pub men: Vec<(u32, f32)>,
    pub(crate) assessments: FxHashMap<u32, RoleAssessment>,
}

impl ShirtDepth {
    pub(crate) fn reading(&self, player: u32) -> RoleAssessment {
        self.assessments.get(&player).copied().unwrap_or_default()
    }

    pub(crate) fn belief(&self, player: u32) -> f32 {
        (self.reading(player).supported_growth() / 25.0).clamp(0.0, 1.0)
    }
}

/// Built from what the coach can observe, never from hidden ability. Every
/// player is planned in one shirt: the one where the squad needs him most.
#[derive(Debug, Clone, Default)]
pub struct SquadDepthChart {
    shirts: Vec<ShirtDepth>,
    places: FxHashMap<u32, ChartPlace>,
}

pub(super) type SquadReadings = FxHashMap<u32, ([[RoleAssessment; 3]; 4], u32)>;

struct ChartEvidence<'a> {
    tactics: &'a Tactics,
    roles: &'a SquadReadings,
    memory: Option<&'a CoachMemoryStore>,
    development: f32,
}

impl ChartEvidence<'_> {
    /// What the coach makes of a man in one shirt.
    fn standing(&self, player: &Player, slot: PlayerPositionType) -> f32 {
        let (roles, shirts) = &self.roles[&player.id];
        let duty = TacticalDuty::for_shirt(slot, Some(self.tactics));
        let read = roles[slot.position_group().index()][duty.index()];
        let transfer = if player.position() == slot || shirts & (1 << slot as u32) != 0 {
            1.0
        } else {
            0.6
        };
        let primary = roles[player.position().position_group().index()]
            [TacticalDuty::for_shirt(player.position(), Some(self.tactics)).index()];
        let level = read
            .for_shirt()
            .or_else(|| primary.for_shirt())
            .map_or(90.0, |r| {
                r.level * (0.6 + 0.4 * transfer) - 4.0 * (1.0 - r.confidence)
            });
        let familiarity =
            RoleFamiliarity::credit_at(RoleFamiliarity::level_for_slot(&player.positions, slot));
        let belief = self.development * read.supported_growth().min(SquadDepthChart::BELIEF_REACH);
        (level + belief) * familiarity
            + StandingRead::chart_margin(self.memory.and_then(|m| m.standing_of(player.id)))
    }
}

impl SquadDepthChart {
    /// What a shirt is worth to a man who cannot play it: far enough below
    /// any standing that the assignment gives it to anyone else first.
    const CANNOT_PLAY: f32 = -1.0e4;

    /// Levels a man the staff wholly believe in gains on the chart of a
    /// side that exists only to develop players.
    const BELIEF_REACH: f32 = 20.0;

    /// `development` is how far the side exists to develop players
    /// ([`crate::TeamType::development_weight`]): there the staff's belief
    /// in a man counts toward his standing as well as what he is today.
    pub fn build(
        players: &[&Player],
        tactics: &Tactics,
        keepers: Option<&KeeperRoomPlan>,
        memory: Option<&CoachMemoryStore>,
        development: f32,
        today: NaiveDate,
    ) -> Self {
        Self::for_observer(
            players,
            tactics,
            keepers,
            memory,
            development,
            today,
            FootballObserver::Public,
        )
    }

    pub(crate) fn for_observer(
        players: &[&Player],
        tactics: &Tactics,
        keepers: Option<&KeeperRoomPlan>,
        memory: Option<&CoachMemoryStore>,
        development: f32,
        today: NaiveDate,
        observer: FootballObserver<'_>,
    ) -> Self {
        let roles = Self::observe(players.iter().copied(), today, observer);
        Self::from_readings(players, tactics, keepers, memory, development, &roles)
    }

    pub(super) fn observe<'a>(
        players: impl Iterator<Item = &'a Player>,
        today: NaiveDate,
        observer: FootballObserver<'_>,
    ) -> SquadReadings {
        players
            .map(|p| (p.id, RoleAssessment::for_chart(p, observer, today)))
            .collect()
    }

    pub(super) fn from_readings(
        players: &[&Player],
        tactics: &Tactics,
        keepers: Option<&KeeperRoomPlan>,
        memory: Option<&CoachMemoryStore>,
        development: f32,
        roles: &SquadReadings,
    ) -> Self {
        let evidence = ChartEvidence {
            tactics,
            roles,
            memory,
            development,
        };
        let slots = tactics.positions();
        let mut shirts: Vec<ShirtDepth> = slots
            .iter()
            .map(|&slot| ShirtDepth {
                slot,
                men: Vec::new(),
                assessments: FxHashMap::default(),
            })
            .collect();

        Self::fill_keeper_shirt(&mut shirts, players, slots, keepers, &evidence);
        Self::fill_outfield_shirts(&mut shirts, players, slots, &evidence);

        for depth in &mut shirts {
            let group = depth.slot.position_group().index();
            let duty = TacticalDuty::for_shirt(depth.slot, Some(tactics)).index();
            depth.assessments = depth
                .men
                .iter()
                .map(|&(id, _)| (id, evidence.roles[&id].0[group][duty]))
                .collect();
        }
        let places = Self::places_of(&shirts);
        SquadDepthChart { shirts, places }
    }

    /// The gloves follow the goalkeeping department's declared order
    /// where it has one, and the coach's own eye behind it.
    fn fill_keeper_shirt(
        shirts: &mut [ShirtDepth],
        players: &[&Player],
        slots: &[PlayerPositionType],
        keepers: Option<&KeeperRoomPlan>,
        evidence: &ChartEvidence<'_>,
    ) {
        if let Some(goal) = slots
            .iter()
            .position(|slot| *slot == PlayerPositionType::Goalkeeper)
        {
            let declared = |id: u32| -> usize {
                let order = keepers.map(|plan| [plan.number_one(), plan.deputy(), plan.third()]);
                order
                    .and_then(|order| order.iter().position(|k| *k == Some(id)))
                    .unwrap_or(usize::MAX)
            };
            let mut room: Vec<(u32, f32)> = players
                .iter()
                .filter(|p| p.positions.is_goalkeeper())
                .map(|p| (p.id, evidence.standing(p, PlayerPositionType::Goalkeeper)))
                .collect();
            room.sort_by(|a, b| {
                declared(a.0)
                    .cmp(&declared(b.0))
                    .then(b.1.total_cmp(&a.1))
                    .then(a.0.cmp(&b.0))
            });
            shirts[goal].men = room;
        }
    }

    /// Outfield shirts are filled a string at a time: one assignment
    /// names the first choices, the next names the men behind them from
    /// whoever is left, until everyone is planned somewhere. Nobody is
    /// planned for a shirt he cannot play: a shirt the squad has no one
    /// for is left to the day's team sheet.
    fn fill_outfield_shirts(
        shirts: &mut [ShirtDepth],
        players: &[&Player],
        slots: &[PlayerPositionType],
        evidence: &ChartEvidence<'_>,
    ) {
        let outfield: Vec<usize> = (0..slots.len())
            .filter(|i| slots[*i] != PlayerPositionType::Goalkeeper)
            .collect();
        let familiarity = |player: &Player, slot: PlayerPositionType| -> f32 {
            RoleFamiliarity::level_for_slot(&player.positions, slot)
        };
        let mut pool: Vec<&Player> = players
            .iter()
            .copied()
            .filter(|p| !p.positions.is_goalkeeper())
            .collect();
        pool.sort_by_key(|p| p.id);
        // A player's score in each shirt is independent of who was
        // assigned in the previous round. Keep the remaining rows in ID
        // order so an equal score still breaks the same way.
        let width = outfield.len();
        let mut scores = Vec::with_capacity(pool.len() * width);
        for &p in &pool {
            let agreed = p
                .contract_loan
                .as_ref()
                .and_then(|c| c.loan_playing_time.as_ref())
                .and_then(|terms| terms.shirt_in(slots));
            for &shirt in &outfield {
                let score = if agreed.is_none_or(|promised| promised == shirt)
                    && RoleFamiliarity::credit_at(familiarity(p, slots[shirt])) > 0.0
                {
                    evidence.standing(p, slots[shirt])
                } else {
                    Self::CANNOT_PLAY
                };
                scores.push(score);
            }
        }
        let mut placed = vec![false; pool.len()];
        while !pool.is_empty() && !outfield.is_empty() {
            placed.fill(false);
            let string = SlotAssignment::solve(&scores, width, &placed);
            for (i, candidate) in string.into_iter().enumerate() {
                let Some(candidate) = candidate else {
                    continue;
                };
                let score = scores[candidate * outfield.len() + i];
                if score <= Self::CANNOT_PLAY {
                    continue;
                }
                shirts[outfield[i]].men.push((pool[candidate].id, score));
                placed[candidate] = true;
            }
            if !placed.contains(&true) {
                break;
            }
            let mut kept = 0;
            for (row, &assigned) in placed.iter().enumerate() {
                if !assigned {
                    pool[kept] = pool[row];
                    scores.copy_within(row * width..(row + 1) * width, kept * width);
                    kept += 1;
                }
            }
            pool.truncate(kept);
            scores.truncate(kept * width);
            placed.truncate(kept);
        }

        Self::place_unfamiliar(shirts, pool, &outfield, slots, evidence);
    }

    /// A man who can play no shirt of this shape stands last behind the
    /// one he is least unfamiliar with, among those somebody holds.
    fn place_unfamiliar(
        shirts: &mut [ShirtDepth],
        pool: Vec<&Player>,
        outfield: &[usize],
        slots: &[PlayerPositionType],
        evidence: &ChartEvidence<'_>,
    ) {
        let familiarity = |player: &Player, slot: PlayerPositionType| -> f32 {
            RoleFamiliarity::level_for_slot(&player.positions, slot)
        };
        for player in pool {
            let shirt = outfield.iter().copied().max_by(|a, b| {
                let key = |shirt: usize| {
                    (
                        !shirts[shirt].men.is_empty(),
                        familiarity(player, slots[shirt]),
                    )
                };
                let (held_a, level_a) = key(*a);
                let (held_b, level_b) = key(*b);
                held_a.cmp(&held_b).then(level_a.total_cmp(&level_b))
            });
            if let Some(shirt) = shirt {
                let standing = evidence.standing(player, slots[shirt]);
                shirts[shirt].men.push((player.id, standing));
            }
        }
    }

    fn places_of(shirts: &[ShirtDepth]) -> FxHashMap<u32, ChartPlace> {
        shirts
            .iter()
            .enumerate()
            .flat_map(|(shirt, depth)| {
                depth
                    .men
                    .iter()
                    .enumerate()
                    .map(move |(place, (id, standing))| {
                        (
                            *id,
                            ChartPlace {
                                shirt,
                                slot: depth.slot,
                                place,
                                standing: *standing,
                            },
                        )
                    })
            })
            .collect()
    }

    pub fn shirts(&self) -> &[ShirtDepth] {
        &self.shirts
    }

    pub fn place_of(&self, player_id: u32) -> Option<&ChartPlace> {
        self.places.get(&player_id)
    }

    /// The first choice for the shirt a player is planned in, and his
    /// standing there.
    pub fn first_choice_ahead_of(&self, player_id: u32) -> Option<(u32, f32)> {
        let place = self.places.get(&player_id)?;
        self.shirts[place.shirt]
            .men
            .first()
            .copied()
            .filter(|(id, _)| *id != player_id)
    }

    /// The best standing any first choice holds.
    pub fn top_standing(&self) -> f32 {
        self.shirts
            .iter()
            .filter_map(|shirt| shirt.men.first())
            .map(|(_, standing)| *standing)
            .fold(0.0, f32::max)
    }

    /// The mean standing of everyone in the chart: what the squad is.
    pub fn squad_standing(&self) -> f32 {
        if self.places.is_empty() {
            return 0.0;
        }
        self.places
            .values()
            .map(|place| place.standing)
            .sum::<f32>()
            / self.places.len() as f32
    }
}
