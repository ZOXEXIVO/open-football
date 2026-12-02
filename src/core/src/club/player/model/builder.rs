use crate::club::player::language::PlayerLanguage;
use crate::club::player::traits::PlayerTrait;
use crate::club::{
    PersonBehaviour, PlayerAttributes, PlayerClubContract, PlayerMailbox, PlayerSkills,
    PlayerTraining,
};
use crate::shared::fullname::FullName;
use crate::{
    PersonAttributes, Player, PlayerDecisionHistory, PlayerFoots, PlayerHappiness, PlayerPositions,
    PlayerPreferredFoot, PlayerStatistics, PlayerStatisticsHistory, PlayerStatus,
    PlayerTrainingHistory, Relations,
};
use chrono::NaiveDate;

// Builder for Player
#[derive(Default, Clone)]
pub struct PlayerBuilder {
    id: Option<u32>,
    full_name: Option<FullName>,
    birth_date: Option<NaiveDate>,
    country_id: Option<u32>,
    behaviour: Option<PersonBehaviour>,
    attributes: Option<PersonAttributes>,
    happiness: Option<PlayerHappiness>,
    statuses: Option<PlayerStatus>,
    skills: Option<PlayerSkills>,
    contract: Option<Option<PlayerClubContract>>,
    contract_loan: Option<Option<PlayerClubContract>>,
    positions: Option<PlayerPositions>,
    preferred_foot: Option<PlayerPreferredFoot>,
    foots: Option<PlayerFoots>,
    player_attributes: Option<PlayerAttributes>,
    mailbox: Option<PlayerMailbox>,
    training: Option<PlayerTraining>,
    training_history: Option<PlayerTrainingHistory>,
    relations: Option<Relations>,
    statistics: Option<PlayerStatistics>,
    friendly_statistics: Option<PlayerStatistics>,
    cup_statistics: Option<PlayerStatistics>,
    statistics_history: Option<PlayerStatisticsHistory>,
    decision_history: Option<PlayerDecisionHistory>,
    languages: Option<Vec<PlayerLanguage>>,
    favorite_clubs: Option<Vec<u32>>,
    traits: Option<Vec<PlayerTrait>>,
    generated: Option<bool>,
    made_senior_debut: Option<bool>,
    last_transfer_date: Option<NaiveDate>,
}

impl PlayerBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn id(mut self, id: u32) -> Self {
        self.id = Some(id);
        self
    }

    pub fn full_name(mut self, full_name: FullName) -> Self {
        self.full_name = Some(full_name);
        self
    }

    pub fn birth_date(mut self, birth_date: NaiveDate) -> Self {
        self.birth_date = Some(birth_date);
        self
    }

    pub fn country_id(mut self, country_id: u32) -> Self {
        self.country_id = Some(country_id);
        self
    }

    pub fn behaviour(mut self, behaviour: PersonBehaviour) -> Self {
        self.behaviour = Some(behaviour);
        self
    }

    pub fn attributes(mut self, attributes: PersonAttributes) -> Self {
        self.attributes = Some(attributes);
        self
    }

    pub fn happiness(mut self, happiness: PlayerHappiness) -> Self {
        self.happiness = Some(happiness);
        self
    }

    pub fn statuses(mut self, statuses: PlayerStatus) -> Self {
        self.statuses = Some(statuses);
        self
    }

    /// Anchor the player's spell at his current club. Left unset the player
    /// carries no anchor, which every tenure reader treats as "unknown" —
    /// see [`Player::years_at_club`]. Database hydration passes a date only
    /// when the record actually evidences one.
    pub fn last_transfer_date(mut self, date: Option<NaiveDate>) -> Self {
        self.last_transfer_date = date;
        self
    }

    pub fn skills(mut self, skills: PlayerSkills) -> Self {
        self.skills = Some(skills);
        self
    }

    pub fn contract(mut self, contract: Option<PlayerClubContract>) -> Self {
        self.contract = Some(contract);
        self
    }

    pub fn contract_loan(mut self, contract_loan: Option<PlayerClubContract>) -> Self {
        self.contract_loan = Some(contract_loan);
        self
    }

    pub fn positions(mut self, positions: PlayerPositions) -> Self {
        self.positions = Some(positions);
        self
    }

    pub fn preferred_foot(mut self, preferred_foot: PlayerPreferredFoot) -> Self {
        self.preferred_foot = Some(preferred_foot);
        self
    }

    pub fn foots(mut self, foots: PlayerFoots) -> Self {
        self.foots = Some(foots);
        self
    }

    pub fn player_attributes(mut self, player_attributes: PlayerAttributes) -> Self {
        self.player_attributes = Some(player_attributes);
        self
    }

    pub fn mailbox(mut self, mailbox: PlayerMailbox) -> Self {
        self.mailbox = Some(mailbox);
        self
    }

    pub fn training(mut self, training: PlayerTraining) -> Self {
        self.training = Some(training);
        self
    }

    pub fn training_history(mut self, training_history: PlayerTrainingHistory) -> Self {
        self.training_history = Some(training_history);
        self
    }

    pub fn relations(mut self, relations: Relations) -> Self {
        self.relations = Some(relations);
        self
    }

    pub fn statistics(mut self, statistics: PlayerStatistics) -> Self {
        self.statistics = Some(statistics);
        self
    }

    pub fn statistics_history(mut self, statistics_history: PlayerStatisticsHistory) -> Self {
        self.statistics_history = Some(statistics_history);
        self
    }

    pub fn decision_history(mut self, decision_history: PlayerDecisionHistory) -> Self {
        self.decision_history = Some(decision_history);
        self
    }

    pub fn languages(mut self, languages: Vec<PlayerLanguage>) -> Self {
        self.languages = Some(languages);
        self
    }

    pub fn favorite_clubs(mut self, favorite_clubs: Vec<u32>) -> Self {
        self.favorite_clubs = Some(favorite_clubs);
        self
    }

    pub fn traits(mut self, traits: Vec<PlayerTrait>) -> Self {
        self.traits = Some(traits);
        self
    }

    pub fn generated(mut self, generated: bool) -> Self {
        self.generated = Some(generated);
        self
    }

    pub fn made_senior_debut(mut self, made_senior_debut: bool) -> Self {
        self.made_senior_debut = Some(made_senior_debut);
        self
    }

    pub fn build(self) -> Result<Player, String> {
        let skills = self.skills.ok_or("skills is required")?;
        let positions = self.positions.ok_or("positions is required")?;
        let player_attributes = self
            .player_attributes
            .ok_or("player_attributes is required")?;
        let traits = self.traits.unwrap_or_else(|| {
            PlayerTrait::generate(
                &skills,
                &positions.positions,
                player_attributes.current_ability,
            )
        });
        let preferred_foot = self.preferred_foot.unwrap_or(PlayerPreferredFoot::Right);
        let foots = self
            .foots
            .unwrap_or_else(|| PlayerFoots::from_preferred(&preferred_foot));
        let mut player = Player::skeleton(
            self.id.ok_or("id is required")?,
            self.full_name.ok_or("full_name is required")?,
            self.birth_date.ok_or("birth_date is required")?,
            self.country_id.ok_or("country_id is required")?,
            skills,
            positions,
            player_attributes,
        );
        player.behaviour = self.behaviour.unwrap_or_default();
        player.attributes = self.attributes.ok_or("attributes is required")?;
        player.happiness = self.happiness.unwrap_or_default();
        player.statuses = self.statuses.unwrap_or_default();
        player.contract = self.contract.unwrap_or(None);
        player.contract_loan = self.contract_loan.unwrap_or(None);
        player.preferred_foot = preferred_foot;
        player.foots = foots;
        player.mailbox = self.mailbox.unwrap_or_default();
        player.training = self.training.unwrap_or_default();
        player.training_history = self.training_history.unwrap_or_default();
        player.relations = self.relations.unwrap_or_default();
        player.statistics = self.statistics.unwrap_or_default();
        player.friendly_statistics = self.friendly_statistics.unwrap_or_default();
        player.cup_statistics = self.cup_statistics.unwrap_or_default();
        player.statistics_history = self.statistics_history.unwrap_or_default();
        player.decision_history = self.decision_history.unwrap_or_default();
        player.languages = self.languages.unwrap_or_default();
        player.last_transfer_date = self.last_transfer_date;
        player.favorite_clubs = self.favorite_clubs.unwrap_or_default();
        player.traits = traits;
        player.generated = self.generated.unwrap_or(false);
        player.made_senior_debut = self.made_senior_debut.unwrap_or(false);
        Ok(player)
    }
}
