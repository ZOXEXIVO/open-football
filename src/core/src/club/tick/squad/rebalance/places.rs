use super::{SeniorStandard, SquadSize};
use crate::club::staff::coach::{PlannedRole, SquadDepthChart};
use crate::r#match::squad::selection::PitchLine;
use crate::{Player, PlayerPositionType, RoleFamiliarity, Team};
use chrono::NaiveDate;
use rustc_hash::FxHashSet;
use std::cmp::Reverse;

struct Place {
    shirt: PlayerPositionType,
    incumbent: Option<u32>,
    level: Option<u8>,
    locked: bool,
}

pub(super) struct FirstTeamPlaces {
    places: Vec<Place>,
}

impl FirstTeamPlaces {
    pub(super) fn new(main: &Team, standard: &SeniorStandard, date: NaiveDate) -> Self {
        let players: Vec<_> = main.players.iter().collect();
        let chart = SquadDepthChart::build(
            &players,
            &main.tactics(),
            main.staffs.keeper_plan(),
            None,
            0.0,
            date,
        );
        let mut places = Vec::new();
        for shirt in chart
            .shirts()
            .iter()
            .filter(|s| s.slot != PlayerPositionType::Goalkeeper)
        {
            let mut candidates = shirt
                .men
                .iter()
                .filter_map(|(id, _)| main.players.find(*id))
                .filter(|p| Self::can_cover(p, shirt.slot));
            for _ in 0..2 {
                let incumbent = candidates.next();
                places.push(Place {
                    shirt: shirt.slot,
                    incumbent: incumbent.map(|p| p.id),
                    level: incumbent.and_then(|p| standard.known(p.id)),
                    locked: incumbent.is_some_and(|p| Self::protected(main, p, date)),
                });
            }
        }
        // The matchday chart can use emergency cover elsewhere in the
        // formation. Account for those unallocated natural deputies before
        // offering the same vacancy again at the next review.
        let mut assigned: FxHashSet<_> = places.iter().filter_map(|p| p.incumbent).collect();
        for place in places.iter_mut().filter(|p| p.incumbent.is_none()) {
            if let Some(p) = players
                .iter()
                .copied()
                .filter(|p| !assigned.contains(&p.id) && p.position() == place.shirt)
                .max_by_key(|p| (standard.known(p.id), Reverse(p.id)))
            {
                assigned.insert(p.id);
                place.incumbent = Some(p.id);
                place.level = standard.known(p.id);
                place.locked = Self::protected(main, p, date);
            }
        }
        Self { places }
    }

    fn can_cover(p: &Player, shirt: PlayerPositionType) -> bool {
        RoleFamiliarity::level_for_slot(&p.positions, shirt) >= 14.0
            || PitchLine::of(shirt) == Some(PitchLine::Forward)
                && p.position() == PlayerPositionType::Striker
    }

    pub(super) fn planned(main: &Team, player: &Player) -> bool {
        main.staffs
            .head_coach()
            .squad_plan
            .entry(player.id)
            .is_some_and(|e| {
                matches!(
                    e.role,
                    PlannedRole::Cornerstone | PlannedRole::Starter | PlannedRole::Rotation
                )
            })
    }

    pub(super) fn protected(main: &Team, p: &Player, date: NaiveDate) -> bool {
        Self::senior_job(main, p, date)
            || (!p.is_on_loan() && p.signing_protection_active(date))
            || p.move_is_agreed()
    }

    pub(super) fn senior_job(main: &Team, p: &Player, date: NaiveDate) -> bool {
        Self::planned(main, p)
            || p.is_picked(date)
            || if let Some(loan) = &p.contract_loan {
                loan.loan_playing_time
                    .as_ref()
                    .is_some_and(|role| role.share > 0.0)
            } else {
                p.has_protected_senior_signing(date)
            }
    }

    pub(super) fn offer(
        &self,
        p: &Player,
        level: u8,
        vacancy_only: bool,
        can_release: impl Fn(u32) -> bool,
    ) -> Option<usize> {
        self.places
            .iter()
            .enumerate()
            .filter(|(_, place)| !place.locked)
            .filter_map(|(i, place)| {
                let familiarity = RoleFamiliarity::level_for_slot(&p.positions, place.shirt);
                let improves = place.level.is_some_and(|old| {
                    level > old.saturating_add(SquadSize::PROMOTION_CLEAR_MARGIN)
                });
                (Self::can_cover(p, place.shirt)
                    && (place.incumbent.is_none() || !vacancy_only && improves)
                    && place.incumbent.is_none_or(&can_release))
                .then_some((
                    (
                        place.incumbent.is_some(),
                        Reverse(familiarity as u8),
                        place.level,
                        i,
                    ),
                    i,
                ))
            })
            .min_by_key(|(key, _)| *key)
            .map(|(_, i)| i)
    }

    pub(super) fn holds(&self, id: u32) -> bool {
        self.places.iter().any(|p| p.incumbent == Some(id))
    }

    pub(super) fn occupant(&self, i: usize) -> Option<u32> {
        self.places[i].incumbent
    }

    pub(super) fn fill(&mut self, i: usize) {
        self.places[i].locked = true;
    }
}
