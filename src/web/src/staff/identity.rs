use crate::I18n;
use core::utils::DateUtils;
use core::{SimulatorData, Staff, TeamType};

pub(crate) struct StaffIdentity;

impl StaffIdentity {
    pub(crate) fn name(staff: &Staff) -> String {
        let name = &staff.full_name;
        format!("{} {}", name.display_first_name(), name.display_last_name())
            .trim()
            .to_owned()
    }

    pub(crate) fn role(staff: &Staff, i18n: &I18n) -> String {
        let Some(contract) = &staff.contract else {
            return i18n.t("staff_free").to_string();
        };
        let Some(job) = contract.appointment else {
            return i18n.t(contract.position.as_i18n_key()).to_string();
        };
        let title = i18n.t(job.title_key());
        if let Some(side) = job.squad.filter(|s| *s != TeamType::Main) {
            format!("{title} ({})", i18n.t(side.as_i18n_key()))
        } else {
            title.to_owned()
        }
    }

    pub(crate) fn age(data: &SimulatorData, staff: &Staff, i18n: &I18n) -> String {
        if staff.origin.birthday_known() {
            DateUtils::age(staff.birth_date, data.date.date()).to_string()
        } else {
            i18n.t("unknown").to_string()
        }
    }

    pub(crate) fn country(data: &SimulatorData, id: u32) -> (String, String, String) {
        if let Some(country) = data.country(id) {
            (
                country.slug.clone(),
                country.code.clone(),
                country.name.clone(),
            )
        } else if let Some(info) = data.country_info.get(&id) {
            (info.slug.clone(), info.code.clone(), info.name.clone())
        } else {
            Default::default()
        }
    }
}
