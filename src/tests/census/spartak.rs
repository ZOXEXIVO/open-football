use super::{BTreeMap, MatchResult, SimulatorData, TeamType};

#[derive(Default)]
pub(super) struct SpartakKeepers {
    starts: BTreeMap<(u32, u32), usize>,
}

impl SpartakKeepers {
    const KEEPERS: [u32; 4] = [58087414, 58119592, 2000372586, 2000521925];

    pub(super) fn record(&mut self, game: &MatchResult) {
        if let Some(raw) = &game.details {
            for sheet in [&raw.left_team_players, &raw.right_team_players] {
                for &id in &Self::KEEPERS {
                    if sheet.main.contains(&id) {
                        *self.starts.entry((id, sheet.team_id)).or_default() += 1;
                    }
                }
            }
        }
    }

    pub(super) fn report(&self, world: &SimulatorData, day: u32) {
        let club = world.club(1529).expect("shipped Spartak Moscow");
        let order = club
            .keeper_plan()
            .map(|plan| (plan.number_one(), plan.deputy()));
        if day == 1 {
            assert_eq!(
                order,
                Some((Some(58119592), Some(58087414))),
                "opening keeper order"
            );
        }
        for (index, id) in Self::KEEPERS.into_iter().enumerate() {
            let home = club.teams.iter().find(|t| t.players.find(id).is_some());
            if matches!(day, 0 | 3) {
                let expected = if index < 2 {
                    TeamType::Main
                } else {
                    TeamType::Second
                };
                assert_eq!(home.map(|t| t.team_type), Some(expected), "keeper {id}");
            }
            let assignment = world.player(id).and_then(|p| p.matchday_assignment);
            let starts: Vec<_> = self.starts.range((id, 0)..=(id, u32::MAX)).collect();
            println!(
                "spartak day={day} player={id} home={:?} order={order:?} assignment={assignment:?} starts={starts:?}",
                home.map(|t| (t.team_type, t.id))
            );
        }
    }
}
