//! Same young keeper, appearances and ratings, different working conditions.
//! The public history records games. Use full starts on the ordinary calendar
//! as a controlled comparison, without inferring actual minutes or coaching.
use super::*;

struct Progress {
    craft: f32,
    judgement: f32,
    visible: usize,
    reflexes: f32,
    handling: f32,
    decisions: f32,
    minutes: u32,
}

impl Progress {
    fn report(id: u32, name: &str, path: &[Self; 4]) {
        for (i, s) in path.iter().enumerate() {
            println!(
                "keeper {id} {name} year={} minutes={} craft={} judgement={} visible={} reflexes={:.4} handling={:.4} decisions={:.4}",
                i + 1,
                s.minutes,
                s.craft,
                s.judgement,
                s.visible,
                s.reflexes,
                s.handling,
                s.decisions
            );
        }
    }

    fn read(initial: &Values, career: &Career) -> Self {
        let end = career.player.skills_to_array();
        let gained = |k: SkillKey| end[k.idx()] - initial[k.idx()];
        let keeper = SK_GK_AERIAL_REACH..=SK_GK_THROWING;
        Self {
            craft: keeper.clone().map(|i| end[i] - initial[i]).sum(),
            judgement: SkillKey::JUDGEMENT.map(gained).into_iter().sum(),
            visible: keeper
                .filter(|&i| end[i].floor() > initial[i].floor())
                .count(),
            reflexes: gained(SkillKey::GkReflexes),
            handling: gained(SkillKey::GkHandling),
            decisions: gained(SkillKey::Decisions),
            minutes: career.official_minutes,
        }
    }

    fn career(profile: &Profile, club: Club, starts: [u32; 4]) -> [Self; 4] {
        RandomEngine::with_country_stream(u64::from(profile.id), || {
            let mut c = Career::new(profile.build(), club, Role::Unused, profile.start);
            let initial = c.player.skills_to_array();
            array::from_fn(|year| {
                let end = profile
                    .start
                    .with_year(profile.start.year() + year as i32 + 1)
                    .unwrap();
                c.rating = [6.57, 6.19, 6.10, 6.24][year];
                let total = [40, 40, 40, 41][year];
                let mut n = 0;
                while c.date < end {
                    c.role = Role::Unused;
                    if Calendar::fixture(c.date) == Some(false) {
                        let count = starts[year];
                        if (n + 1) * count / total > n * count / total {
                            c.role = Role::Starter;
                        }
                        n += 1;
                    }
                    c.day();
                    c.date = c.date.succ_opt().unwrap();
                }
                assert_eq!(n, total);
                assert_eq!(c.official_minutes, starts[..=year].iter().sum::<u32>() * 90);
                assert!(
                    c.player
                        .skills
                        .calculate_ability_for_position(c.player.position())
                        <= profile.potential
                );
                Self::read(&initial, &c)
            })
        })
    }
}

#[test]
fn keepers_learn_on_lower_division_loans_and_benefit_from_coaching() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let p: Profile = from_str(include_str!("../huli.json")).unwrap();
    let starts = [16, 4, 24, 41];
    let local = Club {
        standard: 0.40,
        ..Club::MINNOW
    };
    let loan = Progress::career(&p, local, starts);
    let same_league = Club {
        coaching: Club::ELITE.coaching,
        facilities: Club::ELITE.facilities,
        ..local
    };
    let supported = Progress::career(&p, same_league, starts);
    let weaker = Progress::career(
        &p,
        Club {
            standard: 0.30,
            ..local
        },
        starts,
    );
    let unused = Progress::career(&p, local, [0; 4]);
    let small = Progress::career(&p, Club::MINNOW, starts);
    let elite = Progress::career(&p, Club::ELITE, starts);

    for (name, path) in [
        ("training", &unused),
        ("loan", &loan),
        ("weaker", &weaker),
        ("supported", &supported),
        ("small", &small),
        ("elite", &elite),
    ] {
        Progress::report(p.id, name, path);
    }

    for path in [&weaker, &loan, &supported, &small, &elite] {
        assert_eq!(path[3].minutes, 7650);
        for years in path.windows(2) {
            assert!(years[1].craft > years[0].craft);
            assert!(years[1].judgement > years[0].judgement);
            assert!(years[1].reflexes > years[0].reflexes);
            assert!(years[1].handling > years[0].handling);
            assert!(years[1].decisions > years[0].decisions);
        }
        assert!(path[3].visible > 0);
    }
    for year in 0..4 {
        let training = &unused[year];
        let basic = &loan[year];
        let better = &supported[year];
        assert_eq!(training.minutes, 0);
        assert!(training.craft > 0. && training.judgement > 0.);
        assert!(basic.craft > training.craft && basic.judgement > training.judgement);
        assert!(better.craft > basic.craft && better.judgement > basic.judgement);
    }
}

#[test]
fn a_regular_keeper_at_a_small_club_keeps_learning_into_his_thirties() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let p: Profile = from_str(include_str!("../huli.json")).unwrap();
    RandomEngine::with_country_stream(u64::from(p.id), || {
        let mut career = Career::new(p.build(), Club::MINNOW, Role::Starter, p.start);
        let mut before = career.player.skills_to_array();
        let mut minutes = 0;
        for age in [22, 25, 30, 32, 35] {
            let end = p.start.with_year(p.birth.year() + age).unwrap();
            career = career.run_until(end);
            let gain = Progress::read(&before, &career);
            assert!(gain.minutes > minutes);
            assert!(gain.craft > 0., "age {age}, keeping {}", gain.craft);
            assert!(
                gain.judgement > 0.,
                "age {age}, judgement {}",
                gain.judgement
            );
            let after = career.player.skills_to_array();
            if age == 30 {
                let pace = SkillKey::Pace.idx();
                assert!(after[pace] < before[pace]);
                assert!(gain.decisions > 0.);
            }
            before = after;
            minutes = gain.minutes;
        }
    });
}

#[test]
fn an_idle_keeper_cannot_earn_skills_just_by_growing_older() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let p: Profile = from_str(include_str!("../huli.json")).unwrap();
    let career = Career::new(p.build(), Club::MINNOW, Role::Free, p.start);
    let initial = career.player.skills_to_array();
    let end = p.start.with_year(p.start.year() + 4).unwrap();
    let idle = career.run_until(end);
    let after = idle.player.skills_to_array();
    assert_eq!(&initial[SK_GK_AERIAL_REACH..], &after[SK_GK_AERIAL_REACH..]);
    for key in SkillKey::JUDGEMENT {
        assert_eq!(initial[key.idx()], after[key.idx()]);
    }
    assert_eq!(idle.development_minutes, 0);
}

#[test]
#[ignore = "four seasons of lower-division appearances for a frozen country panel"]
fn keeper_loan_table() {
    let profiles = Panel::openings();
    let _seed = RandomEngine::hold_seed_for_test(profiles[0].seed);
    let local = Club {
        standard: 0.40,
        ..Club::MINNOW
    };
    let supported = Club {
        coaching: Club::ELITE.coaching,
        facilities: Club::ELITE.facilities,
        ..local
    };
    profiles
        .par_iter()
        .filter(|p| p.position.is_goalkeeper())
        .for_each(|p| {
            let starts = [16, 4, 24, 41];
            for (name, club, games) in [
                ("training", local, [0; 4]),
                ("loan", local, starts),
                ("supported", supported, starts),
            ] {
                let path = Progress::career(p, club, games);
                Progress::report(p.id, name, &path);
            }
        });
}
