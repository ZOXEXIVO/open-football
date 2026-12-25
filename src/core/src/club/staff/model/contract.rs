use crate::TeamType;
use crate::context::SimulationContext;
pub use chrono::prelude::{DateTime, Datelike, NaiveDate, Utc};
use serde::Deserialize;

/// Recorded job names can be more specific than the duties we simulate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum StaffTitle {
    Manager,
    AssistantManager,
    Coach,
    FitnessCoach,
    GoalkeeperCoach,
    HeadOfYouthDevelopment,
    ChiefScout,
    Scout,
    Physio,
    HeadOfPhysio,
    Chairman,
    Director,
    ManagingDirector,
    DirectorOfFootball,
    PerformanceAnalyst,
    HeadPerformanceAnalyst,
    RecruitmentAnalyst,
    Doctor,
    SportsScientist,
    HeadDoctor,
    HeadOfSportsScience,
    Owner,
    TechnicalDirector,
    LoanManager,
    SetPieceCoach,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaffAppointment {
    pub title: StaffTitle,
    /// Original post, even when this club fields a different age group.
    pub squad: Option<TeamType>,
}

impl StaffAppointment {
    pub fn position(self) -> StaffPosition {
        use StaffTitle::*;
        match self.title {
            Manager => match self.squad {
                None | Some(TeamType::Main) => StaffPosition::Manager,
                Some(TeamType::U19) => StaffPosition::U19Manager,
                Some(TeamType::U21) => StaffPosition::U21Manager,
                Some(side) if side.is_youth() => StaffPosition::YouthCoach,
                Some(_) => StaffPosition::Coach,
            },
            AssistantManager => StaffPosition::AssistantManager,
            Coach | SetPieceCoach => StaffPosition::Coach,
            FitnessCoach => StaffPosition::FitnessCoach,
            GoalkeeperCoach => StaffPosition::GoalkeeperCoach,
            HeadOfYouthDevelopment => StaffPosition::HeadOfYouthDevelopment,
            Scout => StaffPosition::Scout,
            ChiefScout => StaffPosition::ChiefScout,
            Physio | Doctor | SportsScientist => StaffPosition::Physio,
            HeadOfPhysio | HeadDoctor | HeadOfSportsScience => StaffPosition::HeadOfPhysio,
            Chairman | Owner => StaffPosition::Chairman,
            Director | LoanManager => StaffPosition::Director,
            ManagingDirector => StaffPosition::ManagingDirector,
            DirectorOfFootball | TechnicalDirector => StaffPosition::DirectorOfFootball,
            PerformanceAnalyst | HeadPerformanceAnalyst | RecruitmentAnalyst => {
                StaffPosition::DataAnalyst
            }
        }
    }

    pub fn title_key(self) -> &'static str {
        match self.title {
            StaffTitle::Manager => "staff_manager",
            StaffTitle::SetPieceCoach => "staff_set_piece_coach",
            StaffTitle::Doctor => "staff_doctor",
            StaffTitle::SportsScientist => "staff_sports_scientist",
            StaffTitle::HeadDoctor => "staff_head_doctor",
            StaffTitle::HeadOfSportsScience => "staff_head_of_sports_science",
            StaffTitle::Owner => "staff_owner",
            StaffTitle::LoanManager => "staff_loan_manager",
            StaffTitle::TechnicalDirector => "staff_technical_director",
            StaffTitle::PerformanceAnalyst => "staff_performance_analyst",
            StaffTitle::HeadPerformanceAnalyst => "staff_head_performance_analyst",
            StaffTitle::RecruitmentAnalyst => "staff_recruitment_analyst",
            _ => self.position().as_i18n_key(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StaffPosition {
    Free,
    Coach,
    Chairman,
    Director,
    ManagingDirector,
    DirectorOfFootball,
    Physio,
    Scout,
    Manager,
    AssistantManager,
    MediaPundit,
    GeneralManager,
    FitnessCoach,
    GoalkeeperCoach,
    U21Manager,
    ChiefScout,
    YouthCoach,
    HeadOfPhysio,
    U19Manager,
    FirstTeamCoach,
    HeadOfYouthDevelopment,
    CaretakerManager,
    /// Modern analytics role — reads match data, informs tactical prep
    /// and recruitment shortlists.
    DataAnalyst,
    /// Regulator of the player recruitment pipeline.
    HeadOfRecruitment,
}

impl StaffPosition {
    /// Is this role involved in day-to-day player coaching?
    pub fn is_coaching(&self) -> bool {
        matches!(
            self,
            Self::Coach
                | Self::FirstTeamCoach
                | Self::YouthCoach
                | Self::GoalkeeperCoach
                | Self::FitnessCoach
                | Self::AssistantManager
                | Self::Manager
        )
    }

    /// Medical roles — govern injury recovery speed and training risk.
    pub fn is_medical(&self) -> bool {
        matches!(self, Self::Physio | Self::HeadOfPhysio)
    }

    /// Scouting roles — govern player report accuracy and pool expansion.
    pub fn is_scouting(&self) -> bool {
        matches!(
            self,
            Self::Scout | Self::ChiefScout | Self::HeadOfRecruitment | Self::DataAnalyst
        )
    }

    /// Executive roles — non-coaching decision makers above the manager.
    pub fn is_executive(&self) -> bool {
        matches!(
            self,
            Self::Chairman
                | Self::Director
                | Self::ManagingDirector
                | Self::DirectorOfFootball
                | Self::GeneralManager
        )
    }

    /// Youth pipeline roles — academy development and intake.
    pub fn is_youth(&self) -> bool {
        matches!(
            self,
            Self::HeadOfYouthDevelopment | Self::YouthCoach | Self::U19Manager | Self::U21Manager
        )
    }

    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            Self::Manager => "staff_manager",
            Self::AssistantManager => "staff_assistant_manager",
            Self::CaretakerManager => "staff_caretaker_manager",
            Self::Coach => "staff_coach",
            Self::FirstTeamCoach => "staff_first_team_coach",
            Self::FitnessCoach => "staff_fitness_coach",
            Self::GoalkeeperCoach => "staff_goalkeeper_coach",
            Self::YouthCoach => "staff_youth_coach",
            Self::U21Manager => "staff_u21_manager",
            Self::U19Manager => "staff_u19_manager",
            Self::Scout => "staff_scout",
            Self::ChiefScout => "staff_chief_scout",
            Self::Physio => "staff_physio",
            Self::HeadOfPhysio => "staff_head_of_physio",
            Self::Chairman => "staff_chairman",
            Self::Director => "staff_director",
            Self::ManagingDirector => "staff_managing_director",
            Self::DirectorOfFootball => "staff_director_of_football",
            Self::GeneralManager => "staff_general_manager",
            Self::HeadOfYouthDevelopment => "staff_head_of_youth_dev",
            Self::MediaPundit => "staff_media_pundit",
            Self::DataAnalyst => "staff_data_analyst",
            Self::HeadOfRecruitment => "staff_head_of_recruitment",
            Self::Free => "staff_free",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StaffStatus {
    Active,
    ExpiredContract,
}

#[derive(Debug, Clone)]
pub struct StaffClubContract {
    pub expired: NaiveDate,
    pub salary: u32,
    pub position: StaffPosition,
    pub appointment: Option<StaffAppointment>,
    pub status: StaffStatus,
}

impl StaffClubContract {
    pub fn new(
        salary: u32,
        expired: NaiveDate,
        position: StaffPosition,
        status: StaffStatus,
    ) -> Self {
        StaffClubContract {
            salary,
            expired,
            position,
            appointment: None,
            status,
        }
    }

    pub fn reassign(&mut self, position: StaffPosition) {
        self.position = position;
        self.appointment = None;
    }

    /// A staff contract is expired once its end date is on or before the
    /// current simulation date. The previous implementation had the
    /// comparison reversed (`expired >= today`), so it reported live
    /// contracts as expired and lapsed ones as active. Matches the
    /// `expired <= today` convention used by the free-agent harvest and by
    /// `days_to_expiration <= 0`.
    pub fn is_expired(&self, context: &SimulationContext) -> bool {
        self.expired <= context.date.date()
    }

    pub fn simulate(&mut self, context: &SimulationContext) {
        if context.check_contract_expiration() && self.is_expired(context) {
            self.status = StaffStatus::ExpiredContract;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_on(date: NaiveDate) -> SimulationContext {
        SimulationContext::new(date.and_hms_opt(0, 0, 0).unwrap())
    }

    fn contract_expiring(end: NaiveDate) -> StaffClubContract {
        StaffClubContract::new(50_000, end, StaffPosition::Coach, StaffStatus::Active)
    }

    #[test]
    fn not_expired_before_end_date() {
        let contract = contract_expiring(NaiveDate::from_ymd_opt(2030, 6, 30).unwrap());
        let ctx = ctx_on(NaiveDate::from_ymd_opt(2030, 6, 29).unwrap());
        assert!(!contract.is_expired(&ctx));
    }

    #[test]
    fn expired_on_end_date() {
        let end = NaiveDate::from_ymd_opt(2030, 6, 30).unwrap();
        let contract = contract_expiring(end);
        assert!(contract.is_expired(&ctx_on(end)));
    }

    #[test]
    fn expired_after_end_date() {
        let contract = contract_expiring(NaiveDate::from_ymd_opt(2030, 6, 30).unwrap());
        let ctx = ctx_on(NaiveDate::from_ymd_opt(2030, 7, 1).unwrap());
        assert!(contract.is_expired(&ctx));
    }
}
