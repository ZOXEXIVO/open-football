use core::utils::DateUtils;
use core::{
    Player, PlayerFieldPositionGroup, PlayerPositionType, PlayerStatusType, SimulatorData, Team,
};
use std::cmp::Ordering;

pub(super) struct SquadMember<'a> {
    pub player: &'a Player,
    pub borrower: Option<&'a Team>,
    pub primary: PlayerPositionType,
}

impl<'a> SquadMember<'a> {
    pub fn select(data: &'a SimulatorData, team: &'a Team) -> Vec<Self> {
        let mut members: Vec<_> = team
            .players()
            .into_iter()
            .filter(|player| !player.statuses.get().contains(&PlayerStatusType::Ret))
            .map(|player| Self::new(player, None))
            .collect();

        // Outgoing loans live on the borrowing team's roster. Keep that
        // team so the List can attribute appearances to the fielding side.
        let other_teams = data
            .continents
            .iter()
            .flat_map(|continent| &continent.countries)
            .flat_map(|country| &country.clubs)
            .flat_map(|club| &club.teams.teams)
            .filter(|other| other.id != team.id);
        for borrower in other_teams {
            for player in &borrower.players.players {
                if player
                    .contract_loan
                    .as_ref()
                    .and_then(|loan| loan.loan_from_team_id)
                    == Some(team.id)
                {
                    members.push(Self::new(player, Some(borrower)));
                }
            }
        }

        members.sort_by(|a, b| a.primary.partial_cmp(&b.primary).unwrap_or(Ordering::Equal));
        members
    }

    fn new(player: &'a Player, borrower: Option<&'a Team>) -> Self {
        Self {
            player,
            borrower,
            primary: player.position(),
        }
    }
}

pub(super) struct SquadIdentity {
    pub id: u32,
    pub slug: String,
    pub last_name: String,
    pub first_name: String,
    pub position: String,
    pub age: u8,
    pub country_slug: String,
    pub country_code: String,
    pub country_name: String,
    pub generated: bool,
}

impl SquadIdentity {
    pub fn of(data: &SimulatorData, player: &Player) -> Self {
        let (country_slug, country_code, country_name) =
            Self::country_info(data, player.country_id);
        Self {
            id: player.id,
            slug: player.slug(),
            first_name: player.full_name.display_first_name().to_owned(),
            last_name: player.full_name.display_last_name().to_owned(),
            position: player.positions.display_positions_compact(),
            age: DateUtils::age(player.birth_date, data.date.date()),
            country_slug,
            country_code,
            country_name,
            generated: player.is_generated(),
        }
    }

    fn country_info(data: &SimulatorData, country_id: u32) -> (String, String, String) {
        data.country(country_id)
            .map(|c| (c.slug.clone(), c.code.clone(), c.name.clone()))
            .or_else(|| {
                data.country_info
                    .get(&country_id)
                    .map(|i| (i.slug.clone(), i.code.clone(), i.name.clone()))
            })
            .unwrap_or_default()
    }
}

pub(super) struct CardGroup {
    pub heading: &'static str,
    pub players: Vec<SquadIdentity>,
}

impl CardGroup {
    pub fn collect(data: &SimulatorData, team: &Team) -> Vec<Self> {
        use PlayerFieldPositionGroup::*;
        let mut groups = PlayerFieldPositionGroup::ALL.map(|group| Self {
            heading: match group {
                Goalkeeper => "squad_goalkeepers",
                Defender => "squad_defenders",
                Midfielder => "squad_midfielders",
                Forward => "squad_forwards",
            },
            players: Vec::new(),
        });
        for member in SquadMember::select(data, team) {
            let group = member.primary.position_group();
            groups[group.index()]
                .players
                .push(SquadIdentity::of(data, member.player));
        }
        groups
            .into_iter()
            .filter(|group| !group.players.is_empty())
            .collect()
    }
}
