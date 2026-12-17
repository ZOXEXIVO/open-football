//! The club's other ways of filling the proposed first-team role.
use super::{ArrivalCandidate, ArrivalProjection, ArrivalTerm};
use crate::club::staff::perception::SeniorRole;
use crate::{Club, ClubLevelAnchor, Country, Person, Player, PlayerPositionType, Team};
use chrono::{Duration, NaiveDate};

pub(super) struct InternalOptions<'a> {
    main: &'a Team,
    shirt: PlayerPositionType,
    date: NaiveDate,
    start: NaiveDate,
    through: NaiveDate,
}

impl InternalOptions<'_> {
    pub(super) fn needed(
        country: &Country,
        club: &Club,
        candidate: ArrivalCandidate,
        shirt: PlayerPositionType,
        date: NaiveDate,
        term: ArrivalTerm,
    ) -> bool {
        let Some(main) = club.teams.main() else {
            return false;
        };
        let horizon = term.start + Duration::days(180);
        let role = InternalOptions {
            main,
            shirt,
            date,
            start: term.start,
            through: term.end.map_or(horizon, |end| end.min(horizon)),
        };
        let slots = main
            .tactics()
            .positions()
            .iter()
            .filter(|&&s| s == shirt)
            .count()
            .max(1);
        let mut senior = 0;
        let mut ready = 0;
        let mut keepers = 0;
        let mut best = 0;
        let mut waiting = false;
        for side in club.teams.iter() {
            for p in side
                .players
                .iter()
                .filter(|p| p.id != candidate.id && role.available(p))
            {
                if shirt.is_goalkeeper() {
                    keepers += 1;
                }
                let Some(level) = role.standard(p) else {
                    continue;
                };
                best = best.max(level);
                if side.id == main.id {
                    senior += 1;
                } else {
                    ready += 1;
                }
                let h = &p.mind.career.history;
                waiting |= h
                    .home
                    .trial
                    .is_some_and(|t| t.position == shirt && t.until >= term.start)
                    || h.unresolved.is_some() && h.home.available
                    || h.campaign.is_some_and(|c| c.needs_games());
            }
        }
        let booked =
            ArrivalProjection::booked_shirts(country, club.id, candidate.id, shirt, date, term);
        // Keep a starter and a deputy for each slot. A ready reserve can
        // supply emergency cover. A genuine upgrade is still worth pursuing.
        let sides = club
            .teams
            .iter()
            .filter(|t| t.league_id.is_some() || t.id == main.id)
            .count();
        if shirt.is_goalkeeper() && keepers + booked > sides * 2 && senior + booked >= 2 {
            return candidate.level >= best.saturating_add(5);
        }
        let covered = senior + booked >= slots * 2;
        let surplus = ready > 0 || senior + booked > slots * 2 || waiting;
        !covered || !surplus || candidate.level >= best.saturating_add(5)
    }

    fn available(&self, p: &Player) -> bool {
        if !p.positions.has_position(self.shirt)
            || p.age(self.start) < 17
            || p.committed_departure()
                .is_some_and(|end| end <= self.through)
            || p.contract_loan
                .as_ref()
                .or(p.contract.as_ref())
                .is_none_or(|c| c.expiration <= self.through)
        {
            return false;
        }
        let recovery = i64::from(p.player_attributes.days_until_available());
        recovery <= (self.start - self.date).num_days().max(0) + 14
    }

    fn standard(&self, p: &Player) -> Option<u8> {
        let read = SeniorRole::read(p, self.shirt, self.main, self.date);
        let level = read.level(self.main, self.shirt)?;
        let regular = ClubLevelAnchor::for_reputation(self.main.reputation.overall_score())
            .regular_floor(self.shirt.position_group())
            .clamp(1, 200) as u8;
        (level.saturating_add(15) >= regular).then_some(level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TeamType;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer, TestTeam};

    #[test]
    fn a_ready_reserve_competes_for_cover_until_a_vacancy_opens() {
        let date = TestDate::today();
        let shirt = PlayerPositionType::Goalkeeper;
        let player = |id| {
            TestPlayer::new(id)
                .age(21)
                .position(shirt)
                .position_level(20)
                .ability(155)
                .skills_match_ability()
                .proven()
                .contract_until(30_000, date + Duration::days(900))
                .build()
        };
        let main = TestTeam::new(1)
            .club_id(1)
            .team_type(TeamType::Main)
            .players(vec![player(11), player(12)])
            .build();
        let reserve = TestTeam::new(2)
            .club_id(1)
            .team_type(TeamType::Reserve)
            .players(vec![player(13)])
            .build();
        let mut country = TestCountry::new(1)
            .clubs(vec![TestClub::new(1).teams(vec![main, reserve]).build()])
            .build();
        let recruit = ArrivalCandidate::observed(&player(14), date);
        let needed = |world: &Country, level| {
            InternalOptions::needed(
                world,
                &world.clubs[0],
                ArrivalCandidate { level, ..recruit },
                shirt,
                date,
                ArrivalTerm {
                    start: date,
                    end: None,
                },
            )
        };
        assert!(!needed(&country, 110));
        assert!(needed(&country, 195));
        country.clubs[0]
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(12)
            .unwrap()
            .contract
            .as_mut()
            .unwrap()
            .expiration = date + Duration::days(90);
        assert!(needed(&country, 110));
    }
}
