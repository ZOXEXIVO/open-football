use super::players::OdbPersonAttrs;
use chrono::NaiveDate;
use core::club::staff::StaffTitle;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Deserialize)]
pub struct OdbStaff {
    pub id: u32,
    pub first_name: String,
    pub last_name: String,
    pub country_id: u32,
    pub birth_date: Option<NaiveDate>,
    pub club_id: u32,
    pub position: StaffTitle,
    pub team_type_hint: Option<String>,
    pub squad: Option<String>,
    #[serde(default)]
    pub player_staff: bool,
    pub current_ability: Option<u8>,
    pub potential_ability: Option<i16>,
    #[serde(default)]
    pub attrs: OdbStaffAttrs,
    #[serde(default)]
    pub contract: OdbStaffContract,
}

#[derive(Debug, Default, Deserialize)]
pub struct OdbStaffContract {
    pub salary: Option<u32>,
    pub started: Option<NaiveDate>,
    pub expiration: Option<NaiveDate>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct OdbStaffAttrs {
    pub person: OdbPersonAttrs,
    pub staff: OdbStaffRatings,
}

#[derive(Debug, Default, Deserialize)]
pub struct OdbStaffRatings {
    pub attacking: Option<u8>,
    pub defending: Option<u8>,
    pub fitness: Option<u8>,
    pub tactical: Option<u8>,
    pub technical: Option<u8>,
    pub possession: Option<u8>,
    pub set_pieces: Option<u8>,
    pub working_with_youngsters: Option<u8>,
    pub goalkeeping: Option<u8>,
    pub people_management: Option<u8>,
    pub motivating: Option<u8>,
    pub judging_player_ability: Option<u8>,
    pub judging_player_potential: Option<u8>,
    pub tactical_knowledge: Option<u8>,
    pub judging_player_data: Option<u8>,
    pub physiotherapy: Option<u8>,
    pub sports_science: Option<u8>,
}

/// References into the cached document. A staff appointment is independent
/// of the player's registration, including for a player-coach on loan.
#[derive(Default)]
pub struct StaffOdb<'a> {
    by_club: HashMap<u32, Vec<&'a OdbStaff>>,
    max_id: Option<u32>,
}

impl<'a> StaffOdb<'a> {
    pub fn new(records: &'a [OdbStaff]) -> Self {
        let mut index = Self::default();
        for row in records {
            index.by_club.entry(row.club_id).or_default().push(row);
            index.max_id = index.max_id.max(Some(row.id));
        }
        index
    }

    pub fn for_club(&self, club_id: u32) -> &[&'a OdbStaff] {
        self.by_club.get(&club_id).map_or(&[], Vec::as_slice)
    }

    pub fn max_staff_id(&self) -> Option<u32> {
        self.max_id
    }
}
