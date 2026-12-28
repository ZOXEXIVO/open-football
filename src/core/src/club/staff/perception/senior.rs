use super::{CoachProfile, FootballObserver, RoleAssessment, RoleReading};
use crate::club::player::statistics::AppearanceCompetition;
use crate::r#match::squad::selection::TacticalDuty;
use crate::{
    ClubLevelAnchor, Person, Player, PlayerFieldPositionGroup, PlayerPlanRole, PlayerPositionType,
    RoleFamiliarity, Team, TeamType,
};
use chrono::{Datelike, NaiveDate};
use rustc_hash::FxHashMap;

/// The coach's evidence for a senior shirt on the day of a decision.
#[derive(Clone, Copy, Default)]
pub(crate) struct SeniorRole {
    pub reading: Option<RoleReading>,
    pub involvement: f32,
    standard: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SeniorContext {
    group: PlayerFieldPositionGroup,
    club: u32,
    standard: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct SeniorEvidence {
    involvement: f32,
    standard: Option<f32>,
}

impl SeniorContext {
    pub(super) fn collect(self, player: &Player, date: NaiveDate) -> SeniorEvidence {
        let mut involvement = 0.0;
        let mut known_standard = 0.0;
        let mut standard_weight = 0.0;
        for row in player.public_appearances(date) {
            let context = &row.context;
            // Older keeper records sometimes name the club and season alone.
            // They document experience, with less precision than a named senior side.
            let club_record = self.group == PlayerFieldPositionGroup::Goalkeeper
                && context.team_type.is_none()
                && context.team_id.is_none()
                && context.club_id.is_some()
                && context.fixture_id.is_none();
            if (!club_record && context.team_type != Some(TeamType::Main))
                || context.national_side.is_some()
                || context.competition == Some(AppearanceCompetition::Friendly)
                || row
                    .position
                    .is_some_and(|p| p.position_group() != self.group)
            {
                continue;
            }
            // Ungraded imports can document participation without documenting starts or minutes.
            let games = f32::from(row.appearances);
            let exposure = row.minutes.map_or_else(
                || {
                    row.starts
                        .map_or(games * 0.4, |starts| f32::from(starts) * 0.7 + games * 0.3)
                },
                |minutes| (minutes as f32 / 90.0).min(games * 1.35),
            );
            let standard = context.observable_standard();
            let comparable = standard.map_or(
                if context.club_id == Some(self.club) {
                    1.0
                } else {
                    0.65
                },
                |level| (1.0 + level - self.standard).clamp(0.25, 1.0),
            );
            let seasons_ago = (date.year() - i32::from(context.season)).max(0) as f32;
            let recency = if club_record {
                // A season total without a known team loses half its relevance in two seasons.
                0.5_f32.powf(seasons_ago / 2.0)
            } else {
                1.0 / (1.0 + seasons_ago * 0.35)
            };
            let weight = exposure * comparable * recency;
            involvement += weight;
            if let Some(level) =
                standard.or_else(|| (context.club_id == Some(self.club)).then_some(self.standard))
            {
                known_standard += weight * level;
                standard_weight += weight;
            }
        }
        SeniorEvidence {
            involvement,
            standard: if standard_weight > 0.0 {
                Some(known_standard / standard_weight)
            } else {
                None
            },
        }
    }
}

impl SeniorRole {
    /// An alternative position needs senior evidence for that particular
    /// job. A primary central role can also carry its usual formation aliases.
    pub(crate) fn for_vacancy(
        player: &Player,
        shirt: PlayerPositionType,
        main: &Team,
        date: NaiveDate,
    ) -> Option<u8> {
        if RoleFamiliarity::conversion(player.position(), shirt) >= 0.8 {
            return Self::read(player, shirt, main, date).level(main, shirt);
        }
        let duty = TacticalDuty::for_shirt(shirt, main.tactics.as_ref());
        let mut minutes = 0;
        let mut weighted = 0.0;
        for row in player.public_appearances(date) {
            if row.position != Some(shirt)
                || row.context.team_type != Some(TeamType::Main)
                || row.context.competition == Some(AppearanceCompetition::Friendly)
                || row.context.date.is_none_or(|d| (date - d).num_days() > 365)
            {
                continue;
            }
            let role = RoleAssessment::fixture(
                player.id,
                row,
                shirt,
                duty,
                FootballObserver::Public,
                date,
            );
            if let Some(read) = role.for_shirt() {
                let played = row.minutes.unwrap_or_default().min(120);
                minutes += played;
                weighted += read.level * played as f32;
            }
        }
        (minutes >= 180).then(|| (weighted / minutes as f32).round() as u8)
    }

    pub fn read(player: &Player, shirt: PlayerPositionType, main: &Team, date: NaiveDate) -> Self {
        let profile = CoachProfile::from_staff(main.staffs.head_coach());
        let observer = FootballObserver::Coach {
            staff: main.staffs.head_coach(),
            profile: &profile,
            club: Some(main.club_id),
            team: Some(main.id),
        };
        let duty = TacticalDuty::for_shirt(shirt, main.tactics.as_ref());
        Self::from_assessment(
            player,
            shirt,
            main,
            date,
            RoleAssessment::read(player, shirt, duty, observer, date),
        )
    }

    pub fn from_assessment(
        player: &Player,
        shirt: PlayerPositionType,
        main: &Team,
        date: NaiveDate,
        assessment: RoleAssessment,
    ) -> Self {
        let context = SeniorContext {
            group: shirt.position_group(),
            club: main.club_id,
            standard: main.reputation.overall_score(),
        };
        let evidence = player.public_assessment.senior(player, context, date);
        Self {
            reading: assessment.for_shirt(),
            involvement: evidence.involvement,
            standard: evidence.standard,
        }
    }

    /// The playing standard he has demonstrated. A career of ungraded senior football
    /// supports a rotation role; the club does not invent a match rating for that career.
    pub fn level(self, main: &Team, shirt: PlayerPositionType) -> Option<u8> {
        if let Some(reading) = self.reading.filter(|r| r.confidence >= 0.20) {
            return Some(reading.level.round() as u8);
        }
        self.documented_level(main, shirt)
    }

    pub(crate) fn documented_level(self, main: &Team, shirt: PlayerPositionType) -> Option<u8> {
        (self.involvement >= 4.0).then(|| {
            let standard = self
                .standard
                .unwrap_or_else(|| main.reputation.overall_score() * 0.75);
            ClubLevelAnchor::for_reputation(standard)
                .regular_floor(shirt.position_group())
                .clamp(1, 200) as u8
        })
    }

    pub fn developmental(player: &Player, date: NaiveDate) -> bool {
        player.age(date) <= 21
            || player
                .plan
                .as_ref()
                .is_some_and(|p| p.role == PlayerPlanRole::Development)
    }
}

/// Best two distinct positional peers. In their absence the club still knows
/// the standard of the competition it is preparing to play in.
pub(crate) struct SeniorStandard {
    best: [[Option<u8>; 2]; 4],
    known: FxHashMap<u32, u8>,
    anchor: ClubLevelAnchor,
}

impl SeniorStandard {
    pub fn of(main: &Team, date: NaiveDate) -> Self {
        Self::from_players(
            main,
            main.players
                .iter()
                .map(|p| (p, SeniorRole::read(p, p.position(), main, date))),
        )
    }

    pub fn from_players<'a>(
        main: &Team,
        players: impl Iterator<Item = (&'a Player, SeniorRole)>,
    ) -> Self {
        let mut standard = Self::empty(main);
        for (player, evidence) in players {
            let shirt = player.position();
            let Some(level) = evidence.level(main, shirt) else {
                continue;
            };
            standard.known.insert(player.id, level);
            standard.include(shirt, level);
        }
        standard
    }

    fn empty(main: &Team) -> Self {
        Self {
            best: [[None; 2]; 4],
            known: FxHashMap::default(),
            anchor: ClubLevelAnchor::for_reputation(main.reputation.overall_score()),
        }
    }

    /// The arrival forecast already has the coach's depth chart. Use the
    /// same two strongest comparisons as the matchday readiness check.
    pub(crate) fn projected(
        team: &Team,
        readings: impl Iterator<Item = (PlayerPositionType, RoleReading)>,
    ) -> Self {
        let mut standard = Self::empty(team);
        for (shirt, reading) in readings {
            if reading.confidence >= 0.20 {
                standard.include(shirt, reading.level.round() as u8);
            }
        }
        standard
    }

    fn include(&mut self, shirt: PlayerPositionType, level: u8) {
        let pair = &mut self.best[shirt.position_group().index()];
        if Some(level) >= pair[0] {
            pair[1] = pair[0];
            pair[0] = Some(level);
        } else if Some(level) > pair[1] {
            pair[1] = Some(level);
        }
    }

    pub fn known(&self, player: u32) -> Option<u8> {
        self.known.get(&player).copied()
    }

    pub fn at(&self, shirt: PlayerPositionType) -> u8 {
        match self.best[shirt.position_group().index()] {
            [Some(a), Some(b)] => u8::midpoint(a, b),
            [Some(a), None] => a,
            _ => self
                .anchor
                .regular_floor(shirt.position_group())
                .clamp(1, 200) as u8,
        }
    }

    pub fn admits(&self, main: &Team, player: &Player, evidence: SeniorRole, band: u8) -> bool {
        let shirt = player.position();
        Self::meets_standard(evidence.level(main, shirt), band, self.at(shirt))
    }

    pub(crate) fn meets_standard(level: Option<u8>, band: u8, standard: u8) -> bool {
        level.is_some_and(|level| level.saturating_add(band) >= standard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerPositionType::DefenderRight;
    use crate::club::player::statistics::TestDisplay;
    use crate::transfers::tests::kit::{TestDate, TestPlayer};
    use chrono::Duration;

    #[test]
    fn senior_exposure_matches_direct_reads_after_moves_new_year_and_corrections() {
        let day = TestDate::on(2030, 12, 29);
        let mut player = TestPlayer::new(1).build();
        TestDisplay::record(&mut player, day, DefenderRight, 7.0);
        TestDisplay::record(&mut player, day + Duration::days(2), DefenderRight, 7.0);
        let home = SeniorContext {
            club: 12,
            group: PlayerFieldPositionGroup::Defender,
            standard: 0.7,
        };
        let check = |p: &Player, context: SeniorContext, days| {
            let date = day + Duration::days(days);
            let got = p.public_assessment.senior(p, context, date);
            assert_eq!(got, context.collect(p, date));
            got
        };
        for days in [-1, 0, 2, 1, 4, 5, 2] {
            check(&player, home, days);
        }
        check(
            &player,
            SeniorContext {
                club: 7,
                standard: 0.9,
                ..home
            },
            2,
        );
        check(
            &player,
            SeniorContext {
                group: PlayerFieldPositionGroup::Forward,
                ..home
            },
            2,
        );
        let before = check(&player, home, 2);
        let mut row = player.statistics.appearance_evidence()[0].clone();
        row.minutes = Some(1);
        player.statistics.add_appearance_evidence(row);
        assert!(check(&player, home, 2).involvement < before.involvement);
    }
}
