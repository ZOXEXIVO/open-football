use crate::club::staff::perception::SeniorRole;
use crate::club::team::tactics::coverage::ShirtAssignments;
use crate::r#match::squad::selection::PitchLine;
use crate::{Club, ClubLevelAnchor, Player, PlayerPositionType, PlayerStatusType, RoleFamiliarity};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;
use std::cmp::Reverse;

/// Distinct players for the simultaneous shirts in the seller's formation.
pub(super) struct FormationCover<'a> {
    players: Vec<&'a Player>,
    levels: Vec<Vec<Option<u8>>>,
    vacancy: usize,
}

impl<'a> FormationCover<'a> {
    pub fn read(
        club: &'a Club,
        departing: u32,
        shirt: PlayerPositionType,
        date: NaiveDate,
        committed: &[u32],
    ) -> Option<Self> {
        let main = club.teams.main()?;
        let tactics = main.tactics();
        let slots = tactics.positions();
        let vacancy = slots.iter().position(|&s| s == shirt).or_else(|| {
            slots
                .iter()
                .position(|&s| PitchLine::of(s) == PitchLine::of(shirt))
        })?;
        let players: Vec<_> = club
            .teams
            .iter()
            .flat_map(|t| t.players.iter())
            .filter(|p| {
                p.id != departing
                    && !committed.contains(&p.id)
                    && p.pending_pre_contract().is_none()
                    && !p.statuses.has(PlayerStatusType::Trn)
                    && !p.statuses.has(PlayerStatusType::Bid)
                    && !p.player_attributes.is_injured
                    && !p.statuses.has(PlayerStatusType::Int)
                    && !p.statuses.has(PlayerStatusType::IntU21)
                    && !p
                        .contract_loan
                        .as_ref()
                        .is_some_and(|c| c.loan_to_club_id.is_some_and(|id| id != club.id))
            })
            .collect();
        let anchor = ClubLevelAnchor::for_reputation(main.reputation.overall_score());
        let plan = &main.staffs.head_coach().squad_plan;
        let mut readings = FxHashMap::default();
        let mut level_at = |p: &Player, slot| {
            *readings
                .entry((p.id, slot))
                .or_insert_with(|| SeniorRole::read(p, slot, main, date).level(main, slot))
        };
        let levels = slots
            .iter()
            .enumerate()
            .map(|(index, &slot)| {
                let incumbent = main.players.iter().find(|p| {
                    p.id != departing
                        && plan
                            .entry(p.id)
                            .is_some_and(|e| e.place == 0 && e.shirt == Some(slot))
                });
                let required = incumbent
                    .and_then(|p| level_at(p, slot))
                    .unwrap_or_else(|| {
                        anchor.regular_floor(slot.position_group()).clamp(1, 200) as u8
                    });
                players
                    .iter()
                    .map(|p| {
                        if index == vacancy {
                            return SeniorRole::for_vacancy(p, shirt, main, date);
                        }
                        let fit = RoleFamiliarity::level_for_slot(&p.positions, slot);
                        let same_line = PitchLine::of(slot).is_some_and(|l| l.is_covered_by(p));
                        if fit < 12.0 && !(same_line && fit >= 9.0) {
                            return None;
                        }
                        let direct = level_at(p, slot);
                        // A documented senior can carry his level to another familiar shirt.
                        let level = direct.or_else(|| level_at(p, p.position()))?;
                        (level.saturating_add(15) >= required).then_some(level)
                    })
                    .collect()
            })
            .collect();
        Some(Self {
            players,
            levels,
            vacancy,
        })
    }

    /// The best player for the vacant shirt whose selection still leaves a complete XI.
    pub fn successor(&self) -> Option<(&'a Player, u8)> {
        self.successor_from(|_| true)
    }

    pub fn has_signing_since(&self, since: NaiveDate, today: NaiveDate) -> bool {
        self.players.iter().any(|p| {
            p.last_transfer_date
                .is_some_and(|date| (since..=today).contains(&date))
        })
    }

    pub fn successor_from(&self, eligible: impl Fn(&Player) -> bool) -> Option<(&'a Player, u8)> {
        self.successor_meeting(eligible, |_, _| true)
    }

    pub fn successor_meeting(
        &self,
        eligible: impl Fn(&Player) -> bool,
        fits: impl Fn(&Player, u8) -> bool,
    ) -> Option<(&'a Player, u8)> {
        let mut candidates: Vec<_> = self.levels[self.vacancy]
            .iter()
            .enumerate()
            .filter_map(|(i, level)| level.map(|l| (i, l)))
            .collect();
        candidates.sort_by_key(|&(i, l)| (Reverse(l), self.players[i].id));
        candidates
            .into_iter()
            .find(|&(i, level)| {
                eligible(self.players[i])
                    && fits(self.players[i], level)
                    && self.fill_others(Some(i), &eligible)
            })
            .map(|(i, l)| (self.players[i], l))
    }

    pub fn other_shirts(&self, reserved: Option<usize>) -> bool {
        self.fill_others(reserved, &|_| true)
    }

    fn fill_others(&self, reserved: Option<usize>, eligible: &impl Fn(&Player) -> bool) -> bool {
        let mut assignments = ShirtAssignments::new(self.players.len());
        (0..self.levels.len())
            .filter(|&s| s != self.vacancy)
            .all(|s| {
                assignments.fill(s, |slot, player| {
                    Some(player) != reserved
                        && eligible(self.players[player])
                        && self.levels[slot][player].is_some()
                })
            })
    }
}
