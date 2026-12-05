use chrono::NaiveDate;
use core::club::staff::mind::organs::judgements::PlayerJudgement;
use core::club::staff::perception::{
    CoachEye, CoachProfile, FootballObserver, RoleAssessment, RoleReading,
};
use core::r#match::squad::selection::TacticalDuty;
use core::{Player, Staff};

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
        let value = reading.map_or(0, |r| r.level.round() as u8);
        let halves = ((f32::from(value) / 20.0).round() as u8).min(10);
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

pub struct PotentialStarsView {
    pub current: StarRating,
    pub potential: StarRating,
    pub projected_level: u8,
}

impl PotentialStarsView {
    pub fn public(player: &Player, date: NaiveDate) -> Self {
        let read = Self::read(player, FootballObserver::Public, date);
        Self::from_assessment(read, None, "assessment_public")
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
        let profile = CoachProfile::from_staff(coach);
        let read = Self::read(
            player,
            FootballObserver::Staff {
                profile: &profile,
                club,
                team,
            },
            date,
        );
        let estimate = (read.for_shirt().is_none() || read.projection().is_none()).then(|| {
            CoachEye::first_impression(
                player,
                coach,
                &profile,
                read.for_shirt().map(|r| r.level),
                date,
            )
        });
        Self::from_assessment(read, estimate, "staff_coach")
    }

    fn read(player: &Player, observer: FootballObserver<'_>, date: NaiveDate) -> RoleAssessment {
        RoleAssessment::read(
            player,
            player.position(),
            TacticalDuty::Support,
            observer,
            date,
        )
    }

    fn from_assessment(
        read: RoleAssessment,
        estimate: Option<(f32, f32)>,
        source: &'static str,
    ) -> Self {
        let tentative = |level| RoleReading {
            level,
            confidence: 0.0,
        };
        let current = read
            .for_shirt()
            .or_else(|| estimate.map(|(level, _)| tentative(level)));
        let projection = read
            .projection()
            .or_else(|| estimate.map(|(_, ceiling)| tentative(ceiling)))
            .map(|mut growth| {
                growth.level = growth.level.max(current.map_or(0.0, |r| r.level));
                growth
            });
        Self {
            current: StarRating::from_reading(current, source),
            potential: StarRating::from_reading(projection, source),
            projected_level: projection.map_or(0, |r| r.level.round() as u8),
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
        let ctx = successor.mind_context(date, 10);
        successor
            .mind
            .form_judgement(ActorRef::player(player.id), 0.6, 0.8, &ctx);
        let remembered = view(&player, &successor);
        assert_eq!((remembered.current.full, remembered.potential.full), (3, 4));
        assert!(remembered.current.provisional && remembered.potential.provisional);
        assert_ne!(first.current.full, remembered.current.full);

        for day in 0..24 {
            PerformanceFixture::played(
                &mut player,
                date - chrono::Duration::days(day),
                &format!("recent-{day}"),
                7.3,
            );
        }
        let recent = view(&player, &successor);
        assert!(recent.current.known && !recent.current.provisional);
        assert!(recent.potential.provisional);
        for day in 120..150 {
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
        assert_eq!((mid.full, mid.half, mid.empty), (2, true, 2));

        let none = StarRating::from_ability_scale(0);
        assert_eq!((none.full, none.half, none.empty), (0, false, 5));

        // Half-star resolution separates players the whole-star scale
        // collapsed: CA 170 (4.5★) must outrank CA 150 (4★).
        assert!(StarRating::from_ability_scale(170) > StarRating::from_ability_scale(150));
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
