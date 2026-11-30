use super::contacts::Invitation;
use chrono::NaiveDate;
use core::SimulatorData;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tenure {
    present: Option<bool>,
    representative: Option<u32>,
}

impl Tenure {
    fn read(data: &SimulatorData, club_id: u32, speaker: u32) -> Self {
        let club = data.club(club_id);
        Self {
            present: club.map(|c| {
                c.teams
                    .iter()
                    .any(|t| t.staffs.iter().any(|s| s.id == speaker))
            }),
            representative: club
                .and_then(|c| c.teams.recruitment_manager())
                .map(|s| s.id),
        }
    }

    fn change(self, prior: Option<Self>, speaker: u32) -> &'static str {
        let Some(old) = prior else {
            return "first_observed";
        };
        match (old.present, self.present) {
            (Some(true), Some(false)) => "left_club",
            (Some(false), Some(true)) => "joined_club",
            (Some(true), Some(true))
                if old.representative == Some(speaker) && self.representative != Some(speaker) =>
            {
                "replaced_as_representative"
            }
            (Some(true), Some(true))
                if self.representative == Some(speaker) && old.representative != Some(speaker) =>
            {
                "became_representative"
            }
            (Some(_), Some(_)) => "representative_changed",
            _ => "staff_presence_unknown",
        }
    }
}

type Roster = (u32, u32);

#[derive(Clone, Copy)]
struct PlayerStay {
    date: NaiveDate,
    place: Option<Roster>,
    continuous: Option<bool>,
}

impl PlayerStay {
    fn read(
        previous: Option<Self>,
        place: Option<Roster>,
        club: u32,
        date: NaiveDate,
        signed: NaiveDate,
    ) -> Self {
        let continuous = match (previous, place) {
            (Some(previous), Some(place)) if previous.place == Some(place) => {
                if date == previous.date
                    || Some(date) == previous.date.succ_opt()
                    || previous.continuous == Some(false)
                {
                    previous.continuous
                } else {
                    None
                }
            }
            (None, Some((current, _))) if date == signed => Some(current == club),
            (Some(previous), Some(_)) if previous.place.is_some() => Some(false),
            (Some(previous), _) if previous.continuous == Some(false) => Some(false),
            _ => None,
        };
        Self {
            date,
            place,
            continuous,
        }
    }
}

#[derive(Default)]
pub(super) struct SpeakerWatch {
    watched: BTreeMap<(u32, u32), Option<Tenure>>,
    changed: BTreeSet<(u32, u32)>,
    stays: BTreeMap<(Invitation, NaiveDate), PlayerStay>,
}

impl SpeakerWatch {
    pub(super) fn record(&mut self, club: u32, speaker: u32) {
        self.watched.entry((club, speaker)).or_default();
    }

    pub(super) fn observe(&mut self, data: &SimulatorData, date: NaiveDate) {
        self.changed.clear();
        for (&(club, speaker), prior) in &mut self.watched {
            let now = Tenure::read(data, club, speaker);
            if *prior == Some(now) {
                continue;
            }
            if prior.is_some_and(|old| {
                old.present == now.present
                    && old.representative != Some(speaker)
                    && now.representative != Some(speaker)
            }) {
                *prior = Some(now);
                continue;
            }
            println!(
                "pathway speaker-tenure date={date} club={club} manager={speaker} event={} previous_present={:?} present={:?} previous_representative={:?} representative={:?}",
                now.change(*prior, speaker),
                prior.and_then(|s| s.present),
                now.present,
                prior.and_then(|s| s.representative),
                now.representative
            );
            *prior = Some(now);
            self.changed.insert((club, speaker));
        }
    }

    pub(super) fn pledge(
        &mut self,
        invite: Invitation,
        signed: NaiveDate,
        date: NaiveDate,
        place: Option<Roster>,
        finished: bool,
    ) {
        let (player, manager, club, opening, proposed) = invite;
        let key = (invite, signed);
        let before = self.stays.get(&key).copied();
        let now = PlayerStay::read(before, place, club, date, signed);
        if before.is_none()
            || before.is_some_and(|old| old.place != place)
            || self.changed.contains(&(club, manager))
            || finished
        {
            println!(
                "pathway pledge-location date={date} player={player} manager={manager} club={club} opening={opening} proposed={proposed} signed={signed} player_club={:?} player_team={:?} same_team_since_signature={:?}",
                place.map(|p| p.0),
                place.map(|p| p.1),
                now.continuous
            );
        }
        if finished {
            self.stays.remove(&key);
        } else {
            self.stays.insert(key, now);
        }
    }

    pub(super) fn report(&self) {
        println!(
            "pathway speaker-coverage granularity=daily tracked_club_speakers={}",
            self.watched.len()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_the_speaker_and_leaving_the_club_have_distinct_evidence() {
        let first = Tenure {
            present: Some(true),
            representative: Some(4),
        };
        let replaced = Tenure {
            present: Some(true),
            representative: Some(9),
        };
        let departed = Tenure {
            present: Some(false),
            representative: Some(9),
        };
        let unknown = Tenure {
            present: None,
            representative: None,
        };
        assert_eq!(
            replaced.change(Some(first), 4),
            "replaced_as_representative"
        );
        assert_eq!(departed.change(Some(replaced), 4), "left_club");
        assert_eq!(unknown.change(Some(replaced), 4), "staff_presence_unknown");
        assert_eq!(departed.change(None, 4), "first_observed");
        let signed = NaiveDate::from_ymd_opt(2028, 1, 1).unwrap();
        let next = signed.succ_opt().unwrap();
        let later = next.succ_opt().unwrap();
        let at_signing = PlayerStay::read(None, Some((10, 20)), 10, signed, signed);
        let stayed = PlayerStay::read(Some(at_signing), Some((10, 20)), 10, next, signed);
        assert_eq!(stayed.continuous, Some(true));
        let demoted = PlayerStay::read(Some(stayed), Some((10, 21)), 10, later, signed);
        assert_eq!(demoted.continuous, Some(false));
        assert_eq!(
            PlayerStay::read(Some(demoted), Some((10, 20)), 10, later, signed).continuous,
            Some(false)
        );
        assert_eq!(
            PlayerStay::read(Some(stayed), None, 10, later, signed).continuous,
            None
        );
        assert_eq!(
            PlayerStay::read(None, Some((10, 20)), 10, next, signed).continuous,
            None
        );
        assert_eq!(
            PlayerStay::read(Some(at_signing), Some((10, 20)), 10, later, signed).continuous,
            None
        );
    }
}
