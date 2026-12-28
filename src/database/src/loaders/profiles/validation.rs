use super::RuleLoader;
use chrono::NaiveDate;
use core::competitions::rules::{
    ClubFormat, ClubRules, ContinentalFormat, FootballRules, NationalRules,
};
use core::continent::national::qualification::Qualification;
use core::league::LeagueSettings;
use core::{AssociationId, CompetitionId, QualifyingPosition, ScheduleConfig};
use std::collections::{BTreeMap, BTreeSet};

impl RuleLoader<'_> {
    pub(super) fn validate(&self, rules: &FootballRules) -> Result<(), String> {
        let mut years = BTreeSet::new();
        let mut versions = BTreeSet::new();
        for row in &rules.national_profiles {
            let config = &row.config;
            let name = format!(
                "{} ({}) edition {} v{}",
                config.name, config.id, row.from_year, config.profile_version
            );
            if row.from_year == 0
                || config.profile_version == 0
                || !years.insert((config.id, row.from_year))
                || !versions.insert((config.id, config.profile_version))
            {
                return Err(format!("{name}: missing or duplicate year/version"));
            }
            self.validate_national(row, rules)
                .map_err(|why| format!("{name}: {why}"))?;
        }
        for (&competition, rows) in &rules.club_profiles {
            let mut years = BTreeSet::new();
            let mut versions = BTreeSet::new();
            for row in rows {
                let name = format!("{competition:?} edition {} v{}", row.from_year, row.version);
                if row.from_year == 0
                    || row.version == 0
                    || !years.insert(row.from_year)
                    || !versions.insert(row.version)
                {
                    return Err(format!("{name}: missing or duplicate year/version"));
                }
                Self::validate_club(row).map_err(|why| format!("{name}: {why}"))?;
            }
        }
        self.validate_evidence(rules)
    }

    fn validate_national(&self, row: &NationalRules, rules: &FootballRules) -> Result<(), String> {
        let config = &row.config;
        if !(1..=100).contains(&config.cycle_years) || config.cycle_offset >= config.cycle_years {
            return Err("invalid qualifying cycle".into());
        }
        let field = &config.tournament;
        let groups = field.group_count;
        let size = field.teams_per_group;
        if !(1..=256).contains(&groups)
            || !(2..=128).contains(&size)
            || groups * size != field.total_teams
        {
            return Err(format!(
                "{} entrants cannot fill {groups} groups of {size}",
                field.total_teams
            ));
        }
        if !(1..size).contains(&field.advance_per_group)
            || field.best_third_placed > groups
            || (field.best_third_placed > 0 && (size < 3 || field.advance_per_group != 2))
        {
            return Err("invalid group advancement or best-third route".into());
        }
        let bracket = field.advance_per_group * groups + field.best_third_placed;
        if !(2..=32).contains(&bracket) || !bracket.is_power_of_two() {
            return Err(format!(
                "{bracket} qualifiers cannot fill a knockout bracket"
            ));
        }
        let mut quotas = BTreeMap::new();
        let mut places = u64::from(row.playoff_places);
        for zone in &config.qualifying.zones {
            let id = zone.continent_id;
            if !self.confederations.contains(&id)
                || quotas.insert(id, zone.spots).is_some()
                || config.continent_id.is_some_and(|owner| owner != id)
            {
                return Err(format!(
                    "unknown, duplicate or out-of-scope qualifying zone {id}"
                ));
            }
            if !(1..=256).contains(&zone.max_groups)
                || !(2..=128).contains(&zone.teams_per_group_target)
                || zone.qualifiers_per_group.is_empty()
                || zone.qualifiers_per_group.len() > 2
                || !zone
                    .qualifiers_per_group
                    .contains(&QualifyingPosition::Winner)
                || (zone.qualifiers_per_group.len() == 2
                    && !zone
                        .qualifiers_per_group
                        .contains(&QualifyingPosition::RunnerUp))
                || (zone.qualifiers_per_group.len() == 2 && zone.best_runners_up != 0)
                || zone.best_third_placed > zone.max_groups
                || zone.best_runners_up > zone.max_groups
            {
                return Err(format!("invalid qualifying route for zone {id}"));
            }
            let supplied = zone.max_groups * zone.qualifiers_per_group.len() as u32
                + zone.best_runners_up
                + zone.best_third_placed;
            if supplied < zone.spots {
                return Err(format!(
                    "zone {id} missing {} qualifying routes",
                    zone.spots - supplied
                ));
            }
            places += u64::from(zone.spots);
        }
        let total = u64::from(field.total_teams);
        if places != total {
            let reason = if places < total { "missing" } else { "excess" };
            return Err(format!(
                "{places} routes for {total} entrants: {} {reason} places",
                total.abs_diff(places)
            ));
        }
        Self::validate_calendar(
            &config.schedule,
            size.next_multiple_of(2) - 1,
            bracket.ilog2(),
        )?;
        Self::validate_access(row, rules, &quotas)
    }

    fn validate_access(
        row: &NationalRules,
        rules: &FootballRules,
        quotas: &BTreeMap<u32, u32>,
    ) -> Result<(), String> {
        let mut playoff = BTreeMap::new();
        let mut entries = 0u64;
        for route in &row.intercontinental {
            let id = route.confederation;
            if route.entrants == 0
                || !quotas.contains_key(&id)
                || playoff.insert(id, route.entrants).is_some()
            {
                return Err(format!("missing or duplicate playoff route for zone {id}"));
            }
            entries += u64::from(route.entrants);
        }
        if (row.playoff_places == 0) != (entries == 0)
            || entries < 2 * u64::from(row.playoff_places)
        {
            return Err(format!(
                "missing playoff routes for {} places ({entries} entrants)",
                row.playoff_places
            ));
        }
        for (&year, hosts) in &row.hosts_by_year {
            let mut seen = BTreeSet::new();
            let mut left = quotas.clone();
            if year < row.from_year
                || !row.config.should_start_cycle(i32::from(year) - 2)
                || hosts.is_empty()
            {
                return Err(format!(
                    "edition {year}: missing hosts or invalid host date"
                ));
            }
            for &host in hosts {
                let quota = rules.confederation(host).and_then(|id| left.get_mut(&id));
                if !seen.insert(host) || quota.as_deref().is_none_or(|&n| n == 0) {
                    return Err(format!(
                        "edition {year}: unknown, duplicate or unallocated host {host}"
                    ));
                }
                if let Some(q) = quota {
                    *q -= 1;
                }
            }
        }
        let mut guests = BTreeSet::new();
        for &guest in &row.guests {
            if !guests.insert(guest)
                || row.config.continent_id.is_none()
                || rules
                    .confederation(guest)
                    .is_none_or(|id| quotas.contains_key(&id))
            {
                return Err(format!("unknown or ineligible guest {guest}"));
            }
        }
        for (&id, &places) in quotas {
            let eligible = rules.affiliations.values().filter(|&&c| c == id).count() + guests.len();
            let required = u64::from(places) + u64::from(*playoff.get(&id).unwrap_or(&0));
            if (eligible as u64) < required {
                return Err(format!(
                    "zone {id} has only {eligible} eligible associations for {required} routes"
                ));
            }
        }
        Self::qualifying_capacity(row, rules)?;
        Ok(())
    }

    fn qualifying_capacity(row: &NationalRules, rules: &FootballRules) -> Result<(), String> {
        let config = &row.config;
        // Check a normal cycle as well as each host allocation. Hosting can
        // change both the number of groups and the necessary playoff rounds.
        let mut year = u32::from(row.from_year.max(2000));
        while year % config.cycle_years != config.cycle_offset
            || row.hosts_by_year.contains_key(&(year as u16))
        {
            year += 1;
            if year > u32::from(u16::MAX) {
                return Err("no qualifying year fits this profile".into());
            }
        }
        for year in row.hosts_by_year.keys().copied().chain([year as u16]) {
            for zone in &config.qualifying.zones {
                let id = zone.continent_id;
                let entrants = rules
                    .affiliations
                    .values()
                    .filter(|&&conf| conf == id)
                    .count()
                    + row.guests.len();
                let hosts = row
                    .hosts(year)
                    .iter()
                    .filter(|&&host| rules.confederation(host) == Some(id))
                    .count();
                Qualification::validate_calendar(row, year, zone, entrants, hosts)
                    .map_err(|why| format!("qualifying for {year}: {why}"))?;
            }
        }
        Ok(())
    }

    fn validate_calendar(
        schedule: &ScheduleConfig,
        groups: u32,
        knockouts: u32,
    ) -> Result<(), String> {
        if schedule.qualifying_dates.is_empty() {
            return Err("missing qualifying date".into());
        }
        let mut qualifying = BTreeSet::new();
        for date in &schedule.qualifying_dates {
            if !(0..=1).contains(&date.year_offset)
                || NaiveDate::from_ymd_opt(2025, date.month, date.day).is_none()
                || !qualifying.insert((date.year_offset, date.month, date.day))
            {
                return Err(format!("invalid or duplicate qualifying date {date:?}"));
            }
        }
        let mut last = None;
        for (stage, dates, needed) in [
            ("group", &schedule.tournament_group_dates, groups),
            ("knockout", &schedule.tournament_knockout_dates, knockouts),
        ] {
            let mut calendar = BTreeSet::new();
            for template in dates {
                let day = NaiveDate::from_ymd_opt(2025, template.month, template.day)
                    .ok_or_else(|| format!("invalid {stage} date {template:?}"))?;
                if template.year_offset != 2 || template.month < 6 || !calendar.insert(day) {
                    return Err(format!(
                        "duplicate or out-of-window {stage} date {template:?}"
                    ));
                }
            }
            let mut placed = 0;
            for day in calendar {
                if last.is_none_or(|previous: NaiveDate| {
                    (day - previous).num_days() > i64::from(schedule.clear_days)
                }) {
                    last = Some(day);
                    placed += 1;
                    if placed == needed {
                        break;
                    }
                }
            }
            if placed != needed {
                return Err(format!(
                    "missing {stage} date after {last:?}: {placed} of {needed} rounds fit"
                ));
            }
        }
        Ok(())
    }

    fn validate_club(row: &ClubRules) -> Result<(), String> {
        match &row.format {
            ClubFormat::League {
                settings,
                contested_promotions,
                playoff_entrants,
            } => {
                if *contested_promotions > settings.promotion_spots
                    || (*contested_promotions == 0) != (*playoff_entrants == 0)
                    || (*contested_promotions > 0
                        && (*playoff_entrants <= *contested_promotions
                            || !playoff_entrants.is_power_of_two()))
                {
                    return Err("invalid promotion playoff route".into());
                }
                if let Some(group) = &settings.league_group
                    && (group.total_groups == 0
                        || group
                            .playoff
                            .as_ref()
                            .is_some_and(|p| p.qualifiers_per_group == 0))
                {
                    return Err("invalid league group or playoff count".into());
                }
                Self::league_dates(settings)
            }
            ClubFormat::Cup { settings, .. } => Self::league_dates(settings),
            ClubFormat::Continental(format) => Self::continental_format(format),
        }
    }

    fn league_dates(settings: &LeagueSettings) -> Result<(), String> {
        for half in [settings.season_starting_half, settings.season_ending_half] {
            for (day, month) in [
                (half.from_day, half.from_month),
                (half.to_day, half.to_month),
            ] {
                if NaiveDate::from_ymd_opt(2000, month.into(), day.into()).is_none() {
                    return Err(format!("invalid season date {month}-{day}"));
                }
            }
        }
        Ok(())
    }

    fn continental_format(f: &ContinentalFormat) -> Result<(), String> {
        if u16::from(f.direct_places) + u16::from(f.qualifying_places) != u16::from(f.field) {
            return Err(format!(
                "direct and qualifying routes do not fill {} places",
                f.field
            ));
        }
        if f.groups == 0
            || f.field == 0
            || !f.field.is_multiple_of(f.groups)
            || f.pots == 0
            || !f.field.is_multiple_of(f.pots)
            || f.max_opponents_per_association == 0
            || f.matches_per_club == 0
            || !f.matches_per_club.is_multiple_of(2)
            || (f.groups == 1
                && (f.matches_per_club >= f.field || !f.matches_per_club.is_multiple_of(f.pots)))
            || (f.groups > 1
                && u16::from(f.matches_per_club) != 2 * u16::from(f.field / f.groups - 1))
        {
            return Err("invalid groups, pot sizes or opponent count".into());
        }
        let knockout = u16::from(f.automatic) + u16::from(f.playoff_teams / 2);
        if !f.playoff_teams.is_multiple_of(2)
            || knockout < 2
            || !knockout.is_power_of_two()
            || u16::from(f.automatic) + u16::from(f.playoff_teams) > u16::from(f.field)
        {
            return Err("invalid knockout bracket".into());
        }
        if NaiveDate::from_ymd_opt(2025, f.draw_month.into(), f.draw_day.into()).is_none() {
            return Err(format!("invalid draw date {}-{}", f.draw_month, f.draw_day));
        }
        Ok(())
    }

    fn validate_evidence(&self, rules: &FootballRules) -> Result<(), String> {
        let evidence = &rules.opening;
        let clubs: BTreeSet<_> = self.db.clubs.iter().map(|club| club.id).collect();
        let players: BTreeSet<_> = self.db.players.iter().map(|player| player.id).collect();
        let valid = |player, club, association, from, through, source: &str| {
            players.contains(&player)
                && clubs.contains(&club)
                && from <= through
                && !source.trim().is_empty()
                && matches!(association, AssociationId::Domestic(id) if rules.affiliations.contains_key(&id))
        };
        for r in &evidence.registrations {
            if !valid(
                r.player_id,
                r.club_id,
                r.association,
                r.from,
                r.through,
                &r.source,
            ) {
                return Err(format!(
                    "invalid registration evidence for player {} at {}",
                    r.player_id, r.club_id
                ));
            }
        }
        for r in &evidence.exceptions {
            if !valid(
                r.player_id,
                r.club_id,
                r.association,
                r.approved_on,
                r.through,
                &r.source,
            ) {
                return Err(format!(
                    "invalid clearance for player {} at {}",
                    r.player_id, r.club_id
                ));
            }
        }
        for (id, countries) in &evidence.additional_citizenship {
            if !players.contains(id)
                || countries
                    .iter()
                    .any(|id| !rules.affiliations.contains_key(id))
            {
                return Err(format!("unknown player or citizenship for {id}"));
            }
        }
        for rivalry in &evidence.rivalries {
            if rivalry.clubs[0] == rivalry.clubs[1]
                || !rivalry.clubs.iter().all(|id| clubs.contains(id))
                || rivalry.source.trim().is_empty()
            {
                return Err(format!("invalid rivalry evidence {:?}", rivalry.clubs));
            }
        }
        let mut editions = BTreeSet::new();
        for row in &evidence.entries {
            let edition = row.edition;
            let ids: BTreeSet<_> = row.club_ids.iter().copied().collect();
            let profile = rules.club(edition.competition, edition.start_year);
            if !editions.insert(edition)
                || rules.edition(edition.competition, edition.start_year) != Some(edition)
                || row.source.trim().is_empty()
                || !ids.is_subset(&clubs)
                || ids.len() != row.club_ids.len()
                || !matches!(profile.map(|p| &p.format), Some(ClubFormat::Continental(f)) if usize::from(f.field) == ids.len())
            {
                return Err(format!(
                    "{edition:?}: invalid opening entry count, source or club id"
                ));
            }
        }
        for row in &evidence.honours {
            let edition = row.edition;
            if matches!(edition.competition, CompetitionId::National(_))
                || rules.edition(edition.competition, edition.start_year) != Some(edition)
                || !clubs.contains(&row.club_id)
                || row.source.trim().is_empty()
            {
                return Err(format!(
                    "{edition:?}: invalid honour source or club {}",
                    row.club_id
                ));
            }
        }
        Ok(())
    }
}
