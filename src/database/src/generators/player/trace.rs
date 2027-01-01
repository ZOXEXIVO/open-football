//! Diagnostic replays use a private, ID-seeded stream. Nothing is retained on a player.
use super::*;

impl OdbPlayer {
    /// Generated, CA-fitted, overlaid and flexed profiles before any final
    /// whole-profile correction. Compare with the real opening for the last step.
    pub fn skill_stages(
        &self,
        pos: PlayerPositionType,
        continent: u32,
        code: &str,
    ) -> [PlayerSkills; 5] {
        let age = self.age_in_years(WorldStart::generation_date());
        let ca = self.current_ability.min(200);
        let mut rng = HydrationRng::from_seed(self.id.into());
        let generated = PlayerGenerator::estimate(
            self,
            age,
            pos,
            SkillAgeProfile::recorded(ca, age),
            continent,
            code,
            &mut rng,
        );
        let recorded = RecordedSkills::from_attrs(
            &self
                .attrs
                .as_ref()
                .map(|a| a.player.clone())
                .unwrap_or_default(),
        );
        let mut fitted = generated;
        SkillRescaler::to_target_ca(&mut fitted, pos, ca);
        let mut overlaid = fitted;
        recorded.overlay(&mut overlaid);
        let mut flexed = overlaid;
        if ca > 0 && !recorded.is_empty() {
            flexed.fit_to_ability(pos, ca, 20., Some(&recorded.values));
        }
        [recorded.values, generated, fitted, overlaid, flexed]
    }

    /// Keep biography, body, positions, hidden traits and determination.
    pub fn masked_skills(
        &self,
        pos: PlayerPositionType,
        pa: u8,
        continent: u32,
        code: &str,
    ) -> PlayerSkills {
        let mut masked = self.clone();
        if let Some(attrs) = &mut masked.attrs {
            let p = &mut attrs.player;
            let determination = p.mental.determination;
            p.technical = Default::default();
            p.physical = Default::default();
            p.goalkeeping = Default::default();
            p.mental = Default::default();
            p.mental.determination = determination;
        }
        let age = masked.age_in_years(WorldStart::generation_date());
        PlayerGenerator::hydrate_skills(
            &masked,
            age,
            pos,
            SkillAgeProfile::recorded(masked.current_ability.min(200), age),
            pa,
            continent,
            code,
            &mut HydrationRng::from_seed(masked.id.into()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DatabaseGenerator, DatabaseLoader};
    use core::utils::DateUtils;
    use core::utils::random::engine::RandomEngine;
    use core::world::CountryWorkers;
    use rayon::ThreadPoolBuilder;
    use std::collections::HashMap;
    use std::num::NonZeroUsize;

    #[test]
    #[ignore = "dated calibration, in an isolated process"]
    fn calibrate_technical_taper() {
        let start = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        WorldStart::pin_generation_date(start).unwrap();
        ThreadPoolBuilder::new()
            .num_threads(1)
            .build_global()
            .unwrap();
        RandomEngine::set_seed(17);
        CountryWorkers::configure(NonZeroUsize::new(16).unwrap()).unwrap();
        let db = DatabaseLoader::load();
        let records: HashMap<_, _> = db
            .players_odb
            .as_ref()
            .unwrap()
            .records()
            .filter(|r| {
                !r.id.is_multiple_of(5)
                    && (80..=100).contains(&r.current_ability)
                    && (15..=18).contains(&DateUtils::age(r.birth_date, start))
            })
            .map(|r| (r.id, r))
            .collect();
        let data = DatabaseGenerator::generate(&db);
        let squad = data
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| &c.clubs)
            .flat_map(|club| {
                club.teams
                    .iter()
                    .flat_map(move |t| t.players.iter().map(move |p| (p, club.id)))
            });
        let mut sample = Vec::new();
        for (p, club) in squad.chain(data.free_agents.iter().map(|p| (p, 0))) {
            let Some(&record) = records.get(&p.id) else {
                continue;
            };
            if p.position().is_goalkeeper() {
                continue;
            }
            let country = db
                .club_by_id(club)
                .map_or(record.country_id, |c| c.country_id);
            let location = db
                .countries
                .iter()
                .find(|c| c.id == country)
                .map_or((1, ""), |c| (c.continent_id, c.code.as_str()));
            let count = record
                .recorded_skills()
                .iter_all()
                .take(36)
                .filter(|(_, v)| *v > 0.)
                .count();
            if count < 36 {
                sample.push((p, record, location, count));
            }
        }
        assert_eq!(sample.len(), 1307);
        for step in 0..=50 {
            let taper = step as f32 * 0.05;
            let mut ranges = Vec::new();
            let mut high = [0; 2];
            let mut winger = None;
            for &(p, r, (continent, code), count) in &sample {
                let pos = p.position();
                let age = r.age_in_years(start);
                let mut profile = SkillAgeProfile::recorded(r.current_ability, age);
                profile.technical_taper = taper;
                let skills = PlayerGenerator::hydrate_skills(
                    r,
                    age,
                    pos,
                    profile,
                    p.player_attributes.potential_ability,
                    continent,
                    code,
                    &mut HydrationRng::from_seed(r.id.into()),
                );
                let source = r.recorded_skills();
                if skills
                    .iter_all()
                    .zip(source.iter_all())
                    .take(14)
                    .any(|((_, v), (_, s))| v >= 18. && s == 0.)
                {
                    high[usize::from(count > 1)] += 1;
                }
                if count <= 1 {
                    let prices = PlayerSkills::ability_weights(pos);
                    let mean = prices.iter().sum::<f32>()
                        / prices.iter().filter(|&&w| w > 0.).count() as f32;
                    let (lo, hi) = skills
                        .iter_all()
                        .take(14)
                        .zip(prices)
                        .filter(|(_, w)| **w > mean)
                        .fold((20_f32, 0_f32), |(a, b), ((_, v), _)| (a.min(v), b.max(v)));
                    ranges.push(hi - lo);
                }
                if r.id == 2000588349 {
                    winger = Some((skills.technical.crossing, skills.technical.dribbling));
                }
            }
            ranges.sort_by(f32::total_cmp);
            assert_eq!(ranges.len(), 582);
            let median = (ranges[290] + ranges[291]) * 0.5;
            let tails = ranges.iter().filter(|&&v| v >= 10.).count();
            let (c, d) = winger.unwrap();
            // Rank 312 is a one-sided 95% upper bound for the median of
            // 582 players. A point estimate right on the limit is fragile.
            println!(
                "taper {taper:.2} {} {} {tails} {median:.4} {c:.3} {d:.3} upper={:.4}",
                high[0], high[1], ranges[311]
            );
        }
    }
}
