//! Starting places a youth coach can offer after considering the club's own players.
use crate::club::academy::ClubAcademy;
use crate::{Club, PlayerFieldPositionGroup, PlayerPositionType, StaffPosition, TeamType};
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug)]
pub(crate) struct YouthPlace {
    pub(crate) team: u32,
    pub(crate) coach: u32,
    pub(crate) position: PlayerPositionType,
    pub(crate) max_age: u8,
}

impl YouthPlace {
    fn covers(&self, group: PlayerFieldPositionGroup, age: u8) -> bool {
        self.position.position_group() == group
            && (YouthRecruitment::MIN_AGE..=self.max_age).contains(&age)
    }
}

#[derive(Default)]
pub(crate) struct YouthRecruitment {
    places: Vec<YouthPlace>,
}

impl YouthRecruitment {
    pub(crate) const MIN_AGE: u8 = 16;

    pub(crate) fn at(club: &Club, date: NaiveDate) -> Self {
        let mut places = Vec::new();
        // An academy graduate belongs to the youngest playing side he fits. Count him
        // there before its coach asks the club to look outside for the same position.
        let mut graduates = [0; PlayerFieldPositionGroup::COUNT];
        for p in club
            .academy
            .players
            .iter()
            .filter(|p| club.academy.is_graduation_eligible(p, date))
        {
            graduates[p.position().position_group().index()] += 1;
        }
        let delegated = club.teams.main().and_then(|main| {
            let id = main
                .staffs
                .responsibility
                .incoming_transfers
                .find_and_make_offers_youth_team?;
            club.teams
                .iter()
                .find_map(|team| team.staffs.find(id))
                .map(|staff| staff.id)
        });
        for kind in [TeamType::U18, TeamType::U19] {
            let Some(team) = club
                .teams
                .iter()
                .find(|t| t.team_type == kind && t.has_playing_programme(date))
            else {
                continue;
            };
            let max_age = kind.max_age().expect("youth age limit");
            let coach = delegated.or_else(|| {
                team.staffs
                    .find_by_position(StaffPosition::U19Manager)
                    .or_else(|| team.staffs.manager())
                    .or_else(|| team.staffs.find_by_position(StaffPosition::YouthCoach))
                    .or_else(|| team.staffs.social_head_coach())
                    .map(|s| s.id)
            });
            let mut covered = [0; PlayerFieldPositionGroup::COUNT];
            for p in team
                .players
                .iter()
                .filter(|p| kind.accepts_development_age(p.birth_date, date) && !p.move_is_agreed())
            {
                covered[p.position().position_group().index()] += 1;
            }
            let mut room = ClubAcademy::SOFT_MAX_YOUTH_SIZE.saturating_sub(team.players.len());
            let mut vacancies = [None; PlayerFieldPositionGroup::COUNT];
            for &position in team.tactics().positions() {
                let i = position.position_group().index();
                if covered[i] > 0 {
                    covered[i] -= 1;
                } else if graduates[i] > 0 && room > 0 {
                    graduates[i] -= 1;
                    room -= 1;
                } else {
                    vacancies[i].get_or_insert(position);
                }
            }
            if let Some(coach) = coach {
                places.extend(vacancies.into_iter().flatten().take(room).map(|position| {
                    YouthPlace {
                        team: team.id,
                        coach,
                        position,
                        max_age,
                    }
                }));
            }
        }
        Self { places }
    }

    pub(crate) fn place(&self, group: PlayerFieldPositionGroup, age: u8) -> Option<YouthPlace> {
        self.places.iter().copied().find(|p| p.covers(group, age))
    }

    pub(crate) fn offers(&self, team: u32, group: PlayerFieldPositionGroup, age: u8) -> bool {
        self.places
            .iter()
            .any(|p| p.team == team && p.covers(group, age))
    }

    pub(crate) fn reserve(&mut self, team: u32, group: PlayerFieldPositionGroup) {
        self.places
            .retain(|p| p.team != team || p.position.position_group() != group);
    }
}
