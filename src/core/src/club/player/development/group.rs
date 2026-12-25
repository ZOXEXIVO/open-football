//! A lasting skill has one spending group. Training redistribution and
//! maturation still use their own families.
use super::skills_array::SkillKey;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DevelopmentGroup {
    Technical,
    Goalkeeping,
    Judgement,
    OtherMental,
    Explosive,
    StrengthAndStamina,
}

impl DevelopmentGroup {
    pub const COUNT: usize = 6;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Technical,
        Self::Goalkeeping,
        Self::Judgement,
        Self::OtherMental,
        Self::Explosive,
        Self::StrengthAndStamina,
    ];

    pub const fn of(key: SkillKey) -> Option<Self> {
        use SkillKey::*;
        Some(match key {
            Corners | Crossing | Dribbling | Finishing | FirstTouch | FreeKicks | Heading
            | LongShots | LongThrows | Marking | Passing | PenaltyTaking | Tackling | Technique => {
                Self::Technical
            }
            GkAerialReach | GkCommandOfArea | GkCommunication | GkEccentricity | GkFirstTouch
            | GkHandling | GkKicking | GkOneOnOnes | GkPassing | GkPunching | GkReflexes
            | GkRushingOut | GkThrowing => Self::Goalkeeping,
            Anticipation | Composure | Concentration | Decisions | OffTheBall | Positioning
            | Teamwork | Vision => Self::Judgement,
            Aggression | Bravery | Determination | Flair | Leadership | WorkRate => {
                Self::OtherMental
            }
            Acceleration | Agility | Balance | Jumping | NaturalFitness | Pace => Self::Explosive,
            Strength | Stamina => Self::StrengthAndStamina,
            MatchReadiness => return None,
        })
    }
}
