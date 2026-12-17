use super::{BTreeMap, Entry, Event, Follow, HashSet, Path, Run, write};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Population {
    Own,
    Baseline,
}

#[derive(Default)]
pub(super) struct Tables {
    campaigns: BTreeMap<String, Totals>,
    loans: BTreeMap<String, Loans>,
}

#[derive(Default)]
struct Loans {
    registrations: usize,
    players: HashSet<(u32, u32)>,
    open: usize,
    incomplete: usize,
    eligible: usize,
    unused: usize,
    targets: usize,
    met: usize,
    early: usize,
    starts: u64,
    minutes: u64,
}

#[derive(Default)]
struct Totals {
    enrolled: usize,
    observed: usize,
    consecutive: usize,
    streak_known: usize,
    unused: usize,
    absent: usize,
    loan: usize,
    home: usize,
    elsewhere: usize,
    moves: usize,
    released: usize,
    moved_idle: usize,
    starters: usize,
    starts: u64,
    minutes: [u64; 3],
    times: [Vec<i64>; 3],
    reviewed: usize,
    search: usize,
    no_contact: usize,
    pairs: usize,
    seen: usize,
    talks: usize,
    registered: usize,
    full_support: usize,
    early: usize,
}

impl Tables {
    pub(super) fn check_sample(run: &Run) {
        let mut table = Tables::default();
        table.add("test", 17, run, &run.entrants, Population::Own);
        let first = &table.campaigns["test\t17\town\tkeeper\tall\t1"];
        assert_eq!(
            (first.observed, first.streak_known, first.consecutive),
            (1, 1, 1)
        );
        assert_eq!(
            (
                first.pairs,
                first.no_contact,
                first.registered,
                first.full_support
            ),
            (1, 0, 1, 1)
        );
        let next = &table.campaigns["test\t17\town\tkeeper\tall\t2"];
        assert_eq!((next.enrolled, next.observed, next.streak_known), (1, 0, 0));
        let spells = &table.loans["test\t17\town\tkeeper"];
        assert_eq!(
            (spells.eligible, spells.unused, spells.targets, spells.met),
            (1, 1, 1, 0)
        );
    }

    pub fn add(
        &mut self,
        name: &str,
        seed: u32,
        run: &Run,
        baseline: &BTreeMap<u32, Entry>,
        source: Population,
    ) {
        let own = source == Population::Own;
        let entrants = if own { &run.entrants } else { baseline };
        let series = if own || name == "unused-baseline" {
            &run.follow
        } else {
            &run.matched
        };
        let population = if own { "own" } else { "matched" };
        for e in entrants.values() {
            let role = if e.keeper { "keeper" } else { "outfield" };
            let mut streak = Some(true);
            for step in 1..=4 {
                let f = series.get(&(e.key, step));
                streak = streak.zip(f).map(|(prev, f)| prev && f.apps == 0);
                for group in ["all", e.route, e.exposure] {
                    if step != 1 && group != "all" {
                        continue;
                    }
                    for sample in [seed, 0] {
                        let key =
                            format!("{name}\t{sample}\t{population}\t{role}\t{group}\t{step}");
                        let t = self.campaigns.entry(key).or_default();
                        t.enrolled += 1;
                        t.absent += usize::from(e.absent);
                        let Some(f) = f else { continue };
                        t.record(f, streak);
                        if step == 1 {
                            t.contacts(run, e, f);
                        }
                    }
                }
            }
        }
        for (&(player, owner, _, _), d) in &run.deliveries {
            let role = entrants
                .get(&player)
                .filter(|e| e.key.1 == owner && e.close < d.start)
                .map(|e| if e.keeper { "keeper" } else { "outfield" });
            for class in own
                .then_some(("world", "all"))
                .into_iter()
                .chain(role.map(|class| (population, class)))
            {
                for sample in [seed, 0] {
                    let l = self
                        .loans
                        .entry(format!("{name}\t{sample}\t{}\t{}", class.0, class.1))
                        .or_default();
                    l.registrations += 1;
                    l.players.insert((seed, player));
                    l.early += usize::from(d.early);
                    if !d.closed {
                        l.open += 1;
                        continue;
                    }
                    if !d.eligible {
                        l.incomplete += 1;
                        continue;
                    }
                    l.eligible += 1;
                    l.unused += usize::from(d.unused);
                    l.targets += usize::from(d.target.is_some());
                    l.met += usize::from(d.target == Some(true));
                    l.starts += u64::from(d.starts);
                    l.minutes += d.minutes;
                }
            }
        }
    }

    pub fn write(self, dir: &Path) {
        let mut rows = String::from(
            "build seed population position group follow_year entrants unavailable_throughout censored complete unused streak_denominator streak home_played loan_played elsewhere_played left released departure_without_appearance starters starts home_minutes loan_minutes elsewhere_minutes n_debut median_debut_days n_played median_played_days n_started median_start_days plan search no_contact pairs assessed talks registered full_support early_return\n",
        );
        for (prefix, mut t) in self.campaigns {
            let first = prefix.ends_with("\t1");
            let mut row = prefix;
            for n in [
                t.enrolled,
                t.absent,
                t.enrolled - t.observed,
                t.observed,
                t.unused,
                t.streak_known,
                t.consecutive,
                t.home,
                t.loan,
                t.elsewhere,
                t.moves,
                t.released,
                t.moved_idle,
                t.starters,
            ] {
                row.push_str(&format!("\t{n}"));
            }
            for n in [t.starts, t.minutes[0], t.minutes[1], t.minutes[2]] {
                row.push_str(&format!("\t{n}"));
            }
            for list in &mut t.times {
                list.sort_unstable();
                let n = list.len();
                let median = if n == 0 {
                    "NA".to_owned()
                } else {
                    ((list[(n - 1) / 2] + list[n / 2]) as f64 / 2.).to_string()
                };
                row.push_str(&format!("\t{n}\t{median}"));
            }
            for n in [
                t.reviewed,
                t.search,
                t.no_contact,
                t.pairs,
                t.seen,
                t.talks,
                t.registered,
                t.full_support,
                t.early,
            ] {
                row.push_str(&if first {
                    format!("\t{n}")
                } else {
                    "\tNA".to_owned()
                });
            }
            rows.push_str(&row);
            rows.push('\n');
        }
        write(dir.join("unused-campaigns.tsv"), rows.replace(' ', "\t")).unwrap();
        let mut spells = String::from(
            "build seed population position registrations players open other_excluded eligible unused targets met early starts minutes\n",
        );
        for (prefix, l) in self.loans {
            spells.push_str(&format!(
                "{prefix}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                l.registrations,
                l.players.len(),
                l.open,
                l.incomplete,
                l.eligible,
                l.unused,
                l.targets,
                l.met,
                l.early,
                l.starts,
                l.minutes
            ));
        }
        write(dir.join("unused-delivery.tsv"), spells.replace(' ', "\t")).unwrap();
    }
}

impl Totals {
    fn record(&mut self, f: &Follow, streak: Option<bool>) {
        self.observed += 1;
        self.streak_known += usize::from(streak.is_some());
        self.consecutive += usize::from(streak == Some(true));
        self.unused += usize::from(f.apps == 0);
        self.home += usize::from(f.home > 0);
        self.loan += usize::from(f.loan > 0);
        self.elsewhere += usize::from(f.other > 0);
        self.moves += usize::from(f.left);
        self.released += usize::from(f.released);
        self.moved_idle += usize::from((f.released || f.left) && f.apps == 0);
        self.starters += usize::from(f.starts > 0);
        self.starts += u64::from(f.starts);
        for (n, minutes) in self.minutes.iter_mut().zip([f.home, f.loan, f.other]) {
            *n += u64::from(minutes);
        }
        for (days, t) in self.times.iter_mut().zip(f.times) {
            if t >= 0 {
                days.push(t);
            }
        }
    }

    fn contacts(&mut self, run: &Run, e: &Entry, f: &Follow) {
        let (_, owner, player) = e.key;
        let mut clubs = HashSet::new();
        let mut negotiations = HashSet::new();
        let (mut plan, mut search, mut seen, mut signed, mut free) =
            (false, false, false, false, false);
        for &(day, event) in run.events.get(&(player, owner)).into_iter().flatten() {
            if day <= e.close || day > f.close {
                continue;
            }
            match event {
                Event::Plan => plan = true,
                Event::Review => search = true,
                Event::Visit(club, assessed) => {
                    clubs.insert(club);
                    seen |= assessed;
                }
                Event::Contact(club) => {
                    clubs.insert(club);
                }
                Event::Talk(country, id, club) => {
                    clubs.insert(club);
                    negotiations.insert((country, id));
                }
                Event::Registration(club, supported) => {
                    clubs.insert(club);
                    signed = true;
                    free |= supported;
                }
            }
        }
        self.reviewed += usize::from(plan);
        self.search += usize::from(search);
        self.pairs += clubs.len();
        self.no_contact += usize::from(clubs.is_empty());
        self.seen += usize::from(seen);
        self.talks += negotiations.len();
        self.registered += usize::from(signed);
        self.full_support += usize::from(free);
        let early = run
            .deliveries
            .range((player, owner, 0, 0)..=(player, owner, u32::MAX, u32::MAX))
            .any(|(_, d)| d.start > e.close && d.start <= f.close && d.early);
        self.early += usize::from(early);
    }
}
