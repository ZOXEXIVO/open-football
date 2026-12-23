//! Opening census only. No ticks, sessions or draws from the gameplay stream.
use super::comparison::Comparison;
use super::season::{Place, Season};
use super::{
    DatabaseLoader, Player, RandomEngine, Run, SimulatorData, SkillKey, Skills, Table, TeamType,
};
use database::{DatabaseEntity, OdbPlayer};
use simulator_core::PlayerSkills;
use simulator_core::club::player::development::SkillBlueprint;
use simulator_core::utils::DateUtils;
use std::collections::{BTreeMap, HashMap};
use std::env::var_os;
use std::fs::{File, read_to_string};
use std::io::{BufWriter, Write};
use std::path::Path;

pub(super) struct Profiles;

impl Profiles {
    const CASES: [u32; 2] = [2000588349, 2000241044];

    fn values(skills: PlayerSkills) -> Skills {
        let mut values = [0.; SkillKey::ALL.len()];
        for (slot, (_, value)) in values.iter_mut().zip(skills.iter_all()) {
            *slot = value;
        }
        values
    }

    fn key(prices: &Skills) -> [bool; SkillKey::ALL.len()] {
        let mean = prices.iter().sum::<f32>() / prices.iter().filter(|&&w| w > 0.).count() as f32;
        prices.map(|w| w > mean)
    }

    fn spread(values: &Skills, keys: &[bool], keeper: bool) -> f32 {
        let range = if keeper { 37..50 } else { 0..14 };
        let (lo, hi) = range
            .filter(|&i| keys[i] && values[i] > 0.)
            .fold((20_f32, 0_f32), |(lo, hi), i| {
                (lo.min(values[i]), hi.max(values[i]))
            });
        (hi - lo).max(0.)
    }

    pub fn run(run: &Run, world: &SimulatorData) {
        assert!(run.country.is_none() && run.seed == 17 && run.workers == 16);
        let db = DatabaseLoader::load();
        let mut trials = Experiments::new(run);
        let records: HashMap<_, _> = db
            .players_odb
            .as_ref()
            .unwrap()
            .records()
            .map(|r| (r.id, r))
            .collect();
        let mut cases = BufWriter::new(File::create(run.output.join("cases.jsonl")).unwrap());
        let mut table = run.table("profiles.txt",
            "id kind age position ca stored scored pa supplied estimated18 supplied18 range target_range raw target retained");
        let mut sample = [0; 3];
        let mut bands = BTreeMap::<String, Spread>::new();
        let mut named = 0;
        for (p, club, _, place) in Season::players(world) {
            let r = records.get(&p.id).copied();
            let kind = match place {
                Place::Academy | Place::Squad(TeamType::U18 | TeamType::U19)
                    if p.is_generated() =>
                {
                    "academy"
                }
                _ if p.is_generated() => "procedural",
                _ => "record",
            };
            let pos = p.position();
            let ca = r.map_or(0, |row| row.current_ability);
            let age = DateUtils::age(p.birth_date, run.start);
            let score = p.skills.calculate_ability_for_position(pos);
            let pa = p.player_attributes.potential_ability;
            let source = r.map_or([0.; 50], |row| Self::values(row.recorded_skills()));
            let count = source[..36].iter().filter(|&&v| v > 0.).count();
            let values = Season::values(p);
            let prices = PlayerSkills::ability_weights(pos);
            let keys = Self::key(prices);
            if let Some(record) = r {
                trials.compare(&Import {
                    db: &db,
                    record,
                    club,
                    player: p,
                    source,
                    age,
                    count,
                });
                assert_eq!(values, Season::values(p));
            }
            let range = Self::spread(&values, &keys, pos.is_goalkeeper());
            let targets = SkillBlueprint::targets(&p.development.blueprint.weights(), pos, pa);
            let target_range = Self::spread(&targets, &keys, pos.is_goalkeeper());
            let retained = SkillKey::ALL.map(|k| values[k.idx()].max(targets[k.idx()]));
            let raw = |v| SkillBlueprint::score(pos, v);
            let high = |supplied| {
                (0..14)
                    .filter(|&i| (source[i] > 0.) == supplied && values[i] >= 18.)
                    .count()
            };
            let coverage = match count {
                0..=1 => "sparse",
                2..=35 => "partial",
                _ => "complete",
            };
            let ability = if r.is_none() { score } else { ca };
            let band = match ability {
                0..=79 => "0-79",
                80..=100 => "80-100",
                101..=124 => "101-124",
                125..=155 => "125-155",
                _ => "156-200",
            };
            let label = format!("{kind} {age} {pos:?} {band} {coverage}");
            let group = bands.entry(label).or_default();
            group.ranges.push(range);
            group.high += usize::from(high(false) > 0);
            group.supplied += usize::from(high(true) > 0);
            writeln!(table, "{} {kind} {age} {pos:?} {ca} {} {score} {pa} {count} {} {} {range} {target_range} {} {} {}",
                p.id, p.player_attributes.current_ability, high(false), high(true), raw(&values), raw(&targets), raw(&retained)).unwrap();
            if !pos.is_goalkeeper() && (15..=18).contains(&age) && (80..=100).contains(&ca) {
                sample[usize::from(count > 1) + usize::from(count == 36)] += 1;
            }
            if Self::CASES.contains(&p.id) {
                let r = r.unwrap();
                Comparison::export(&mut cases, run, p, score);
                println!(
                    "{} club={club} positions={:?} history={:?} supplied={count} raw={} target={} retained={} targets={targets:?}",
                    p.id,
                    r.positions,
                    r.history,
                    raw(&values),
                    raw(&targets),
                    raw(&retained)
                );
                named += 1;
            }
        }
        assert_eq!(named, 2);
        assert_eq!(sample, [715, 951, 307], "reference membership changed");
        let mut output = run.table(
            "ranges.txt",
            "kind age position ability coverage players estimated18 supplied18 range10 median p90",
        );
        for (label, group) in bands {
            group.write(label, &mut output);
        }
        drop(trials);
        drop(table);
        if let Some(reference) = var_os("SKILL_REFERENCE") {
            Self::paired(run, Path::new(&reference));
        }
        println!("next_draw={}", RandomEngine::gen_f32());
    }

    fn paired(run: &Run, reference: &Path) {
        let masked = |root: &Path| {
            let meta = read_to_string(root.join("run.txt")).expect("missing profile census");
            assert!(meta.contains("database=c2a6a9a6173bda56 mode=profiles start=2026-08-01 days=0 seed=17 workers=16 rayon=1 scope=world"));
            let mut rows = BTreeMap::new();
            for row in read_to_string(root.join("masked.txt"))
                .unwrap()
                .lines()
                .skip(1)
            {
                let (key, error) = row.rsplit_once(' ').unwrap();
                assert!(
                    rows.insert(key.to_owned(), error.parse::<f32>().unwrap())
                        .is_none()
                );
            }
            rows
        };
        let original = masked(reference);
        let current = masked(&run.output);
        let membership = |root: &Path| {
            let data = read_to_string(root.join("profiles.txt")).expect("missing opening profiles");
            let mut ids = BTreeMap::new();
            for row in data.lines().skip(1) {
                let cells: Vec<_> = row.split_whitespace().take(9).collect();
                if cells[1] == "record" {
                    let group = format!("{} {} {} {}", cells[2], cells[3], cells[4], cells[8]);
                    assert!(ids.insert(cells[0].to_owned(), group).is_none());
                }
            }
            ids
        };
        assert!(
            membership(reference) == membership(&run.output),
            "recorded membership changed"
        );
        assert!(
            !original.is_empty() && original.keys().eq(current.keys()),
            "masked membership changed"
        );
        let mut out = run.table(
            "errors.txt",
            "id age ca position split keys excluded original revised change",
        );
        for (key, before) in original {
            let after = current[&key];
            writeln!(out, "{key} {before} {after} {}", after - before).unwrap();
        }
    }
}

#[derive(Default)]
struct Spread {
    ranges: Vec<f32>,
    high: usize,
    supplied: usize,
}

impl Spread {
    fn write(mut self, label: String, out: &mut Table) {
        self.ranges.sort_by(f32::total_cmp);
        let n = self.ranges.len();
        let median = (self.ranges[(n - 1) / 2] + self.ranges[n / 2]) * 0.5;
        let p90 = self.ranges[(9 * n).div_ceil(10) - 1];
        let wide = self.ranges.iter().filter(|&&r| r >= 10.).count();
        writeln!(
            out,
            "{label} {n} {} {} {wide} {median} {p90}",
            self.high, self.supplied
        )
        .unwrap();
    }
}

struct Import<'a> {
    db: &'a DatabaseEntity,
    record: &'a OdbPlayer,
    player: &'a Player,
    club: u32,
    age: u8,
    source: Skills,
    count: usize,
}

impl Import<'_> {
    fn location(&self) -> (u32, &str) {
        let country = self
            .db
            .club_by_id(self.club)
            .map_or(self.record.country_id, |c| c.country_id);
        self.db
            .countries
            .iter()
            .find(|c| c.id == country)
            .map_or((1, ""), |c| (c.continent_id, &c.code))
    }
}

struct Experiments {
    stages: Table,
    floor: Table,
    hidden: Table,
}

impl Experiments {
    fn new(run: &Run) -> Self {
        Self {
            stages: run.table(
                "stages.txt",
                "id key origin supplied generated fitted overlaid flexed final target",
            ),
            floor: run.table(
                "floor.txt",
                "id slots original alternative cost technique_equivalent",
            ),
            hidden: run.table("masked.txt", "id age ca position split keys excluded mae"),
        }
    }

    fn compare(&mut self, input: &Import) {
        let p = input.player;
        if Profiles::CASES.contains(&p.id) {
            self.stages(input);
        }
        if p.position().is_goalkeeper() || input.count != 36 {
            return;
        }
        let ca = input.record.current_ability;
        if (18..=29).contains(&input.age) && (125..=155).contains(&ca) {
            self.floor(input);
        }
        if ((15..=18).contains(&input.age) && (80..=100).contains(&ca))
            || ((20..=29).contains(&input.age) && (125..=155).contains(&ca))
        {
            self.mask(input);
        }
    }

    fn stages(&mut self, input: &Import) {
        use SkillKey::*;
        let p = input.player;
        let (continent, code) = input.location();
        let [source, generated, fitted, overlaid, flexed] = input
            .record
            .skill_stages(p.position(), continent, code)
            .map(Profiles::values);
        let values = Season::values(p);
        let targets = SkillBlueprint::targets(
            &p.development.blueprint.weights(),
            p.position(),
            p.player_attributes.potential_ability,
        );
        for key in SkillKey::ALL {
            let i = key.idx();
            let origin = match key {
                MatchReadiness => "readiness",
                _ if values[i] == 0. => "absent",
                _ if source[i] == 0. => "estimated",
                GkFirstTouch | GkPassing if source[i] != values[i] => "shared_adjusted",
                GkFirstTouch | GkPassing => "shared",
                _ if source[i] != values[i] => "adjusted",
                _ => "recorded",
            };
            writeln!(
                self.stages,
                "{} {key:?} {origin} {} {} {} {} {} {} {}",
                p.id,
                source[i],
                generated[i],
                fitted[i],
                overlaid[i],
                flexed[i],
                values[i],
                targets[i]
            )
            .unwrap();
        }
    }

    fn floor(&mut self, input: &Import) {
        let pos = input.player.position();
        let mut alternative = input.source;
        let mut slots = 0;
        for value in &mut alternative[..14] {
            if *value < 6. {
                *value = 6.;
                slots += 1;
            }
        }
        let original = SkillBlueprint::score(pos, &input.source);
        let raised = SkillBlueprint::score(pos, &alternative);
        let cost = raised - original;
        let prices = PlayerSkills::ability_weights(pos);
        let unit = 19. * prices[SkillKey::Technique.idx()] / prices.iter().sum::<f32>();
        let equivalent = if unit > 0. {
            (cost / unit).to_string()
        } else {
            "?".into()
        };
        writeln!(
            self.floor,
            "{} {slots} {original} {raised} {cost} {equivalent}",
            input.player.id
        )
        .unwrap();
    }

    fn mask(&mut self, input: &Import) {
        let p = input.player;
        let pos = p.position();
        let (continent, code) = input.location();
        let estimate = Profiles::values(input.record.masked_skills(
            pos,
            p.player_attributes.potential_ability,
            continent,
            code,
        ));
        let keys = Profiles::key(PlayerSkills::ability_weights(pos));
        let mut errors = Vec::new();
        let mut excluded = 0;
        for i in (0..14).filter(|&i| keys[i]) {
            if input.source[i] > 0. {
                errors.push((estimate[i] - input.source[i]).abs());
            } else {
                excluded += 1;
            }
        }
        assert!(!errors.is_empty());
        let mae = errors.iter().sum::<f32>() / errors.len() as f32;
        let split = if p.id.is_multiple_of(5) {
            "holdout"
        } else {
            "calibration"
        };
        writeln!(
            self.hidden,
            "{} {} {} {pos:?} {split} {} {excluded} {mae}",
            p.id,
            input.age,
            input.record.current_ability,
            errors.len()
        )
        .unwrap();
    }
}
