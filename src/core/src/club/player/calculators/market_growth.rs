use crate::club::player::development::SkillKey;
use crate::{Person, Player, PlayerFieldPositionGroup};
use chrono::NaiveDate;

/// Growth premium used when the economy sets a player's market value.
pub(super) struct MarketGrowth;

impl MarketGrowth {
    pub(super) fn ceiling(player: &Player, date: NaiveDate) -> u8 {
        let visible_ca = player
            .skills
            .calculate_ability_for_position(player.position());
        let age = player.age(date);
        let group = player.position().position_group();
        let age_room = Self::age_growth_room(age, group);

        let mentals = &player.skills.mental;
        let attitude_avg = (mentals.determination
            + player.attributes.professionalism
            + mentals.work_rate
            + player.attributes.ambition)
            / 4.0;
        let attitude_factor = ((attitude_avg - 8.0) / 12.0).clamp(0.0, 1.0);
        let ceiling_avg =
            (mentals.composure + mentals.decisions + mentals.anticipation + mentals.concentration)
                / 4.0;
        let ceiling_factor = ((ceiling_avg - 8.0) / 12.0).clamp(0.0, 1.0);
        let trend = Self::training_trend_signal(player);

        let realisation = (attitude_factor * 0.55 + trend * 0.15).clamp(0.0, 1.0);
        let combined = (realisation * 0.55 + ceiling_factor * 0.45).clamp(0.0, 1.0);

        let projected =
            visible_ca as f32 + (age_room * combined).max(Self::recent_growth(player, date));
        (projected.round() as i16).clamp(visible_ca as i16, 200) as u8
    }

    fn age_growth_room(age: u8, group: PlayerFieldPositionGroup) -> f32 {
        let base = match age {
            0..=15 => 70.0,
            16 => 60.0,
            17 => 52.0,
            18 => 44.0,
            19 => 35.0,
            20 => 27.0,
            21 => 20.0,
            22 => 14.0,
            23 => 9.0,
            24 => 6.0,
            25 => 3.5,
            26 => 2.0,
            27 => 1.0,
            _ => 0.5,
        };
        let late_dev_bonus = if age >= 24 {
            match group {
                PlayerFieldPositionGroup::Goalkeeper => 3.5,
                PlayerFieldPositionGroup::Defender => 2.0,
                PlayerFieldPositionGroup::Midfielder => 1.0,
                PlayerFieldPositionGroup::Forward => 0.0,
            }
        } else {
            0.0
        };
        base + late_dev_bonus
    }

    fn recent_growth(player: &Player, date: NaiveDate) -> f32 {
        let year = player.development.ledger.read(date);
        if year.known {
            (year.gain * 10.0 / SkillKey::ALL.len() as f32).clamp(0.0, 20.0)
        } else {
            0.0
        }
    }

    fn training_trend_signal(player: &Player) -> f32 {
        let records = player.training_history.records();
        if records.is_empty() {
            return 0.0;
        }
        let oldest = &records[0].skills;
        let current = &player.skills;
        let tech = current.technical.average() - oldest.technical.average();
        let mental = current.mental.average() - oldest.mental.average();
        let physical = current.physical.average() - oldest.physical.average();
        let raw = (tech + mental + physical) / 3.0;
        (raw / 1.5).clamp(-0.5, 0.5)
    }
}
