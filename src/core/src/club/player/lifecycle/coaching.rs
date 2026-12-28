//! A former player's coaching application at the club where he retires.
use crate::club::staff::model::StaffOrigin;
use crate::transfers::scouting::desk::StaffIdSequence;
use crate::{
    ChangeType, Club, Player, RelationshipChange, Staff, StaffClubContract, StaffLicenseType,
    StaffPosition, StaffStatus, StaffStub,
};
use chrono::{Months, NaiveDate};

impl Club {
    pub(crate) fn consider_retiring_coach(
        &mut self,
        player: &mut Player,
        day: NaiveDate,
    ) -> Option<u32> {
        let history = &player.decision_history;
        if !player.retired
            || history.staff_career.is_some()
            || history.coaching_interest.is_none_or(|d| d > day)
        {
            return None;
        }
        let youth = self.teams.youth_index()?;
        let team = &self.teams.teams[youth];
        if team.players.players.is_empty()
            || team.staffs.iter().any(|s| {
                s.contract.as_ref().is_some_and(|job| {
                    job.position == StaffPosition::YouthCoach
                        && job.status == StaffStatus::Active
                        && job.expired > day
                })
            })
        {
            return None;
        }
        let meetings: u32 = history
            .mentoring
            .iter()
            .filter(|p| p.teaching)
            .map(|p| u32::from(p.meetings))
            .sum();
        let experience: u32 = player
            .statistics_history
            .items
            .iter()
            .map(|r| u32::from(r.statistics.total_games()))
            .chain(
                player
                    .statistics_history
                    .current
                    .iter()
                    .map(|r| u32::from(r.statistics.total_games())),
            )
            .sum();
        let leadership = player.skills.mental.leadership;
        if meetings < 6
            || experience < 20
            || leadership < 11.0
            || player.attributes.professionalism < 11.0
        {
            return None;
        }
        let mut attributes = StaffStub::build().staff_attributes;
        let foundation = (experience / 50).min(5) as u8 + 3;
        let practice = (meetings / 4).min(5) as u8;
        let coaching = &mut attributes.coaching;
        coaching.working_with_youngsters = foundation + practice;
        coaching.technical = foundation;
        coaching.tactical = foundation;
        coaching.mental = foundation + practice / 2;
        attributes.mental.man_management = (leadership * 0.5) as u8;
        attributes.mental.determination = player.skills.mental.determination as u8;
        attributes.knowledge.tactical_knowledge = foundation;
        let contract = StaffClubContract::new(
            12_000,
            day.checked_add_months(Months::new(12))?,
            StaffPosition::YouthCoach,
            StaffStatus::Active,
        );
        let id = StaffIdSequence::next();
        let mut coach = Staff::new(
            id,
            player.full_name.clone(),
            player.country_id,
            player.birth_date,
            attributes,
            Some(contract),
            player.attributes,
            StaffLicenseType::NationalC,
            None,
        );
        coach.origin = StaffOrigin::FormerPlayer { player: player.id };
        coach.relations = player.relations.clone();
        for team in &mut self.teams.teams {
            for pupil in &mut team.players.players {
                if history
                    .mentoring
                    .iter()
                    .any(|m| m.teaching && m.partner == pupil.id && m.meetings > 0)
                {
                    let change = RelationshipChange::positive(ChangeType::MentorshipBond, 1.0);
                    pupil.relations.update_staff_relationship(id, change, day);
                    if pupil.active_pair().is_some_and(|p| p.partner == player.id) {
                        pupil.close_mentoring(day);
                    }
                }
            }
        }
        player.close_mentoring(day);
        player.decision_history.staff_career = Some((id, day));
        self.teams.teams[youth].staffs.push(coach);
        Some(id)
    }
}
