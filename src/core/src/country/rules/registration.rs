//! Domestic list submissions are separate from the team sheet.
use crate::club::player::model::registration::{
    ListDecision, NextSubmission, Submission, TrainingCredit,
};
use crate::club::staff::perception::SeniorRole;
use crate::competitions::rules::Registration;
use crate::competitions::{AssociationId, EditionId};
use crate::{
    Club, HappinessEventType, Player, PlayerStatusType, RegulationEventContext,
    RegulationOutcomeKind, RegulationSlotKind,
};
use chrono::{Datelike, NaiveDate};
use std::cmp::Reverse;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct DomesticSheet {
    pub edition: EditionId,
    club: u32,
    pub effective: NaiveDate,
    youth_from: Option<NaiveDate>,
    players: Arc<Vec<(u32, u32)>>,
}

#[derive(Clone, Copy)]
struct Candidate {
    id: u32,
    spell: u32,
    group: usize,
    observed: u8,
    first_team: bool,
    keeper: bool,
    restricted: bool,
    review: bool,
}

impl DomesticSheet {
    pub fn admits(&self, player: &Player, club: u32, day: NaiveDate) -> bool {
        self.club == club
            && self.effective <= day
            && (self.players.contains(&(player.id, player.registration))
                || self
                    .youth_from
                    .is_some_and(|date| player.birth_date >= date))
    }

    pub(crate) fn submit(
        club: &mut Club,
        edition: EditionId,
        rule: Registration,
        day: NaiveDate,
        wales: Option<u32>,
    ) {
        let AssociationId::Domestic(home) = edition.association else {
            return;
        };
        let (senior, unrestricted, youth_from) = match rule {
            Registration::English {
                senior,
                unrestricted,
            } => (
                usize::from(senior),
                usize::from(unrestricted),
                NaiveDate::from_ymd_opt(i32::from(edition.start_year) - 21, 1, 1),
            ),
            Registration::Passport { limit } => (usize::MAX, usize::from(limit), None),
            _ => {
                club.domestic_squad = None;
                return;
            }
        };
        let Some(main) = club.teams.main() else {
            return;
        };
        let mut candidates = Vec::new();
        for (side, p) in club.teams.players_by_side() {
            if youth_from.is_some_and(|cutoff| p.birth_date >= cutoff) || p.is_retired() {
                continue;
            }
            let credit = if youth_from.is_some() {
                p.playing_record.training(p.birth_date, day, false, |s| {
                    s.association == edition.association
                        || wales.is_some_and(|id| s.association == AssociationId::Domestic(id))
                })
            } else if p.passport(home) {
                TrainingCredit::Qualified
            } else {
                TrainingCredit::TooShort
            };
            let role = p.position();
            let declared = main
                .staffs
                .keeper_plan()
                .is_some_and(|plan| plan.number_one() == Some(p.id) || plan.deputy() == Some(p.id));
            candidates.push(Candidate {
                id: p.id,
                spell: p.registration,
                group: role.position_group().index(),
                observed: SeniorRole::read(p, role, main, day)
                    .level(main, role)
                    .unwrap_or_default(),
                first_team: side.id == main.id,
                keeper: declared,
                restricted: credit != TrainingCredit::Qualified,
                review: credit == TrainingCredit::Unknown,
            });
        }
        let selected = Self::pick(&mut candidates, senior, unrestricted);
        let sheet = Self {
            edition,
            club: club.id,
            effective: day,
            youth_from,
            players: Arc::new(selected),
        };
        sheet.publish(club, &candidates);
        club.domestic_squad = Some(sheet);
    }

    fn pick(candidates: &mut [Candidate], limit: usize, restricted: usize) -> Vec<(u32, u32)> {
        candidates.sort_unstable_by_key(|p| Reverse((p.keeper, p.first_team, p.observed, p.id)));
        let mut chosen = Vec::new();
        let mut counted = 0;
        let mut cover = [2, 6, 6, 3];
        for fill in [false, true] {
            for p in candidates.iter() {
                if chosen.len() == limit {
                    return chosen;
                }
                if (!fill && cover[p.group] == 0)
                    || (p.restricted && counted == restricted)
                    || chosen.contains(&(p.id, p.spell))
                {
                    continue;
                }
                chosen.push((p.id, p.spell));
                counted += usize::from(p.restricted);
                if !fill {
                    cover[p.group] -= 1;
                }
            }
        }
        chosen
    }

    pub(crate) fn scheduled(day: NaiveDate) -> bool {
        matches!((day.month(), day.day()), (1, 1) | (2, 1) | (9, 1))
    }

    fn next(day: NaiveDate) -> Option<NextSubmission> {
        [day.year(), day.year() + 1]
            .into_iter()
            .flat_map(|year| {
                [1, 2, 9]
                    .into_iter()
                    .filter_map(move |month| NaiveDate::from_ymd_opt(year, month, 1))
            })
            .find(|date| *date > day)
            .map(NextSubmission::Domestic)
    }

    pub(crate) fn record_arrival(&self, player: &mut Player, day: NaiveDate) {
        if self.admits(player, self.club, day) {
            return;
        }
        player.playing_record.decisions.push(Submission {
            edition: self.edition,
            club: self.club,
            registration: player.registration,
            effective: day,
            decision: ListDecision::AwaitingSubmission,
            next: Self::next(day),
        });
    }

    fn publish(&self, club: &mut Club, candidates: &[Candidate]) {
        let Some(main) = club.teams.main_mut() else {
            return;
        };
        for player in main.players.iter_mut() {
            let admitted = self.admits(player, club.id, self.effective);
            let decision = if self.youth_from.is_some_and(|d| player.birth_date >= d) {
                ListDecision::Youth
            } else if admitted {
                ListDecision::Senior
            } else if candidates.iter().any(|c| c.id == player.id && c.review) {
                ListDecision::UnverifiedHistory
            } else {
                ListDecision::OutsideQuota
            };
            let last = player.playing_record.decisions.iter().rev().find(|row| {
                row.edition == self.edition
                    && row.registration == player.registration
                    && row.club == club.id
            });
            let unchanged = last.is_some_and(|s| s.decision == decision);
            if unchanged && last.is_some_and(|s| s.effective == self.effective) {
                continue;
            }
            player.playing_record.decisions.push(Submission {
                edition: self.edition,
                club: club.id,
                registration: player.registration,
                effective: self.effective,
                decision,
                next: if admitted {
                    None
                } else {
                    Self::next(self.effective)
                },
            });
            if unchanged {
                continue;
            }
            if admitted {
                player.statuses.remove(PlayerStatusType::Unr);
            } else {
                player.statuses.add(self.effective, PlayerStatusType::Unr);
                let quota = if self.youth_from.is_some() {
                    RegulationSlotKind::HomegrownQuota
                } else {
                    RegulationSlotKind::InternationalRegistration
                };
                player.on_registration_event(
                    HappinessEventType::SquadRegistrationOmitted,
                    RegulationEventContext::new(RegulationOutcomeKind::Omitted, quota),
                    0,
                );
            }
        }
    }
}
