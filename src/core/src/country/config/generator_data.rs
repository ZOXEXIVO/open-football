use crate::shared::FullName;
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct CountryGeneratorData {
    /// `Arc` so the per-tick `GlobalContext` name pools (see
    /// `CountryContext::people_names`) are shared, not deep-cloned, when
    /// the context fans out per club / team / player.
    pub people_names: Arc<PeopleNameGeneratorData>,
    /// Names reserved for senior and U21 cover, excluding existing internationals.
    pub national_team_names: Arc<[FullName]>,
}

impl CountryGeneratorData {
    pub fn new(first_names: Vec<String>, last_names: Vec<String>, nicknames: Vec<String>) -> Self {
        CountryGeneratorData {
            people_names: Arc::new(PeopleNameGeneratorData {
                first_names,
                last_names,
                nicknames,
            }),
            national_team_names: Arc::default(),
        }
    }

    pub fn empty() -> Self {
        Self::default()
    }
}

#[derive(Clone, Default)]
pub struct PeopleNameGeneratorData {
    pub first_names: Vec<String>,
    pub last_names: Vec<String>,
    pub nicknames: Vec<String>,
}
