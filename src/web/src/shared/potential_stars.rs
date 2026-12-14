use chrono::NaiveDate;
use core::club::staff::mind::organs::judgements::PlayerJudgement;
use core::club::staff::perception::{AbilityEstimator, CoachEye, RoleReading};
use core::{ClubLevelAnchor, Player, Staff, Team, TeamType};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StarRating {
    pub known: bool,
    pub full: u8,
    pub half: bool,
    pub empty: u8,
    pub confidence: u8,
    pub source: &'static str,
    pub provisional: bool,
}

impl StarRating {
    fn from_reading(reading: Option<RoleReading>, source: &'static str) -> Self {
        const BOUNDARIES: [f32; 8] = [55., 70., 85., 100., 115., 135., 155., 175.];
        let halves = reading.map_or(0, |r| {
            2 + BOUNDARIES.partition_point(|&cut| r.level >= cut) as u8
        });
        Self {
            known: reading.is_some(),
            full: halves / 2,
            half: halves % 2 == 1,
            empty: (10 - halves) / 2,
            confidence: reading.map_or(0, |r| (r.confidence * 100.0) as u8),
            source,
            provisional: reading.is_some_and(|r| r.confidence < PlayerJudgement::FIRM_CONFIDENCE),
        }
    }

    pub fn status_key(&self) -> &'static str {
        if self.provisional {
            "assessment_provisional"
        } else {
            "assessment_established"
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PotentialStarsView {
    pub current: StarRating,
    pub potential: StarRating,
    pub current_level: Option<f32>,
    pub projected_level: Option<f32>,
}

impl PotentialStarsView {
    pub fn public(player: &Player, date: NaiveDate) -> Self {
        let read = AbilityEstimator::on(player, date);
        Self::from_readings(
            player,
            (read.for_shirt(), read.projection()),
            "assessment_public",
        )
    }

    pub fn for_team(player: &Player, team: &Team, date: NaiveDate) -> Self {
        let coach = Self::responsible(team, team.team_type);
        Self::for_club(player, coach, Some(team.club_id), Some(team.id), date)
    }

    pub fn for_academy(player: &Player, team: &Team, date: NaiveDate) -> Self {
        Self::for_club(
            player,
            Self::responsible(team, TeamType::U18),
            Some(team.club_id),
            None,
            date,
        )
    }

    fn responsible(team: &Team, group: TeamType) -> &Staff {
        let head = team.staffs.head_coach();
        if head.id == 0 && group.is_youth() {
            team.staffs.training_coach(&group)
        } else {
            head
        }
    }

    pub fn for_club(
        player: &Player,
        coach: &Staff,
        club: Option<u32>,
        team: Option<u32>,
        date: NaiveDate,
    ) -> Self {
        if coach.id == 0 {
            return Self::public(player, date);
        }
        Self::from_readings(
            player,
            CoachEye::ratings(player, coach, club, team, date),
            "staff_coach",
        )
    }

    fn from_readings(
        player: &Player,
        pair: (Option<RoleReading>, Option<RoleReading>),
        source: &'static str,
    ) -> Self {
        let report = |mut r: RoleReading| {
            r.level = ClubLevelAnchor::reporting_level(r.level, player.position().position_group());
            r
        };
        let current = pair.0.map(report);
        let projection = pair.1.map(report);
        Self {
            current: StarRating::from_reading(current, source),
            potential: StarRating::from_reading(projection, source),
            current_level: current.map(|r| r.level),
            projected_level: projection.map(|r| r.level),
        }
    }

    pub fn descending(a: Option<f32>, b: Option<f32>) -> Ordering {
        match (a, b) {
            (Some(a), Some(b)) => b.total_cmp(&a),
            _ => b.is_some().cmp(&a.is_some()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl StarRating {
        fn from_ability_scale(value: u8) -> Self {
            Self::from_reading(
                Some(RoleReading {
                    level: f32::from(value),
                    confidence: 1.0,
                }),
                "assessment_public",
            )
        }
    }

    #[test]
    fn club_ratings_follow_the_current_coach_and_confirm_each_field_separately() {
        use crate::shared::performance_fixture::PerformanceFixture;
        use core::club::mind::organs::memory::ActorRef;

        let date = NaiveDate::from_ymd_opt(2030, 6, 18).unwrap();
        let mut player =
            PerformanceFixture::player(1, "Striker", core::PlayerPositionType::Striker);
        let mut coach = core::StaffStub::build();
        let view = |p: &Player, c: &core::Staff| {
            PotentialStarsView::for_club(p, c, Some(10), Some(100), date)
        };
        assert!(!view(&player, &coach).current.known);
        coach.id = 42;
        let first = view(&player, &coach);
        assert!(first.current.provisional && first.potential.provisional);
        player.player_attributes.current_ability = 200;
        player.player_attributes.potential_ability = 200;
        player.skills = core::PlayerSkills::flat_for_ability(200);
        assert_eq!(view(&player, &coach).current, first.current);
        assert_eq!(view(&player, &coach).potential, first.potential);

        let mut successor = coach.clone();
        successor.id = 43;
        successor
            .staff_attributes
            .knowledge
            .judging_player_potential = 19;
        let ctx = successor.mind_context(date, 10);
        successor
            .mind
            .form_judgement(ActorRef::player(player.id), 0.6, 0.8, &ctx);
        let remembered = view(&player, &successor);
        assert_eq!((remembered.current.full, remembered.potential.full), (3, 4));
        assert!(remembered.current.provisional && remembered.potential.provisional);
        assert_ne!(first.current.full, remembered.current.full);

        for day in 0..3 {
            PerformanceFixture::played(
                &mut player,
                date - chrono::Duration::days(day),
                &format!("recent-{day}"),
                7.3,
            );
        }
        let recent = view(&player, &successor);
        assert!(recent.current.known && recent.potential.provisional);
        for day in 8..38 {
            PerformanceFixture::played(
                &mut player,
                date - chrono::Duration::days(day),
                &format!("earlier-{day}"),
                6.8,
            );
        }
        let established = view(&player, &successor);
        assert!(established.potential.known && !established.potential.provisional);
        assert!(established.potential.full >= established.current.full);
    }

    #[test]
    fn half_star_scale_maps_ability_correctly() {
        let elite = StarRating::from_ability_scale(200);
        assert_eq!((elite.full, elite.half, elite.empty), (5, false, 0));

        let mid = StarRating::from_ability_scale(100);
        assert_eq!((mid.full, mid.half, mid.empty), (3, false, 2));

        let none = StarRating::from_ability_scale(0);
        assert_eq!((none.full, none.half, none.empty), (1, false, 4));

        // Half-star resolution separates players the whole-star scale
        // collapsed: CA 170 (4.5★) must outrank CA 150 (4★).
        assert!(StarRating::from_ability_scale(170) > StarRating::from_ability_scale(150));
    }

    #[test]
    fn each_cut_is_inclusive_and_unrounded_and_missing_sorts_last() {
        for (i, cut) in [55., 70., 85., 100., 115., 135., 155., 175.]
            .into_iter()
            .enumerate()
        {
            let score = |level| {
                let r = StarRating::from_reading(
                    Some(RoleReading {
                        level,
                        confidence: 0.5,
                    }),
                    "assessment_public",
                );
                2 * r.full + u8::from(r.half)
            };
            assert_eq!(score(cut - 0.01), 2 + i as u8);
            assert_eq!(score(cut), 3 + i as u8);
            assert_eq!(score(cut + 0.01), score(cut));
        }
        let mut order = [None, Some(95.2), Some(95.3), Some(1.)];
        order.sort_by(|a, b| PotentialStarsView::descending(*a, *b));
        assert_eq!(order, [Some(95.3), Some(95.2), Some(1.), None]);
    }

    #[test]
    fn campaigns_reach_each_band_in_both_columns_in_every_position() {
        use crate::shared::performance_fixture::PerformanceFixture;
        use chrono::Duration;
        use core::PlayerPositionType::{DefenderCenter, Goalkeeper, MidfielderCenter, Striker};
        let date = NaiveDate::from_ymd_opt(2030, 6, 18).unwrap();
        let campaigns = [
            (800, 5.9),
            (1100, 6.6),
            (2900, 6.6),
            (4300, 6.6),
            (5500, 6.6),
            (6800, 6.6),
            (8300, 6.7),
            (9200, 7.0),
            (9500, 7.7),
        ];
        for slot in [Goalkeeper, DefenderCenter, MidfielderCenter, Striker] {
            for (i, (standing, grade)) in campaigns.into_iter().enumerate() {
                let mut p = PerformanceFixture::player(71, "Starter", slot);
                for day in 0..18 {
                    let at = date - Duration::days(day * 5);
                    PerformanceFixture::display(
                        &mut p,
                        at,
                        &at.to_string(),
                        grade,
                        Some(standing),
                        TeamType::Main,
                    );
                }
                let view = PotentialStarsView::public(&p, date);
                for r in [view.current, view.potential] {
                    assert_eq!(
                        2 * r.full + u8::from(r.half),
                        2 + i as u8,
                        "{slot:?} {view:?}"
                    );
                    assert!(r.known && !r.provisional);
                }
            }
        }
    }

    #[test]
    fn segments_always_sum_to_five_stars() {
        for v in (0..=200).step_by(5) {
            let s = StarRating::from_ability_scale(v);
            assert_eq!(
                s.full + s.half as u8 + s.empty,
                5,
                "segments must fill the 5-star row for value {v}"
            );
        }
    }
}
