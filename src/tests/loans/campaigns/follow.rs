use super::{Campaigns, Career, Day, TeamType};
use std::fs::read_to_string;

#[derive(Default, Debug)]
struct Follow {
    observed: bool,
    departed: bool,
    released: bool,
    home: u32,
    loan: u32,
    elsewhere: u32,
    appearances: u32,
    starts: u32,
    entered: Option<i64>,
    played: Option<i64>,
    first_start: Option<i64>,
}

impl Career {
    fn follow(&self, owner: u32, anchor: Day, first: Day, last: Day) -> Follow {
        let mut next = first;
        let mut use_ = Follow::default();
        for spell in &self.spells {
            if spell.last <= anchor || spell.first > last {
                continue;
            }
            use_.released |= spell.route == "free";
            use_.departed |= spell.owner != owner && spell.owner != 0;
            if spell.first <= next && next <= spell.last {
                next = spell.last.succ_opt().unwrap();
            }
        }
        let dates = first..=last;
        use_.observed = next > last && !self.missing.iter().any(|d| dates.contains(d));
        for g in self
            .games
            .iter()
            .filter(|g| g.side == TeamType::Main && dates.contains(&g.date))
        {
            let days = (g.date - anchor).num_days();
            use_.appearances += 1;
            use_.entered.get_or_insert(days);
            if g.start {
                use_.starts += 1;
                use_.first_start.get_or_insert(days);
            }
            let Some(minutes) = g.minutes else {
                use_.observed = false;
                continue;
            };
            if minutes > 0 {
                use_.played.get_or_insert(days);
            }
            if g.loan {
                use_.loan += minutes;
            } else if g.club == owner {
                use_.home += minutes;
            } else {
                use_.elsewhere += minutes;
            }
        }
        use_
    }
}

impl Campaigns {
    /// Hold the entrant's calendar fixed, including after a change of employer.
    /// No later year can repair a hole in a consecutive run.
    pub(super) fn follow(&self, label: &str, player: u32, owner: u32, year: i32, career: &Career) {
        let Some(&anchor) = self
            .seasons
            .get(&(owner, year))
            .and_then(|s| s.dates.last())
        else {
            return;
        };
        let mut streak = true;
        for offset in 1..=4 {
            let Some(season) = self
                .seasons
                .get(&(owner, year + offset))
                .filter(|s| s.closed && !s.missing)
            else {
                println!("{label} {year} {owner} {player} {offset} unknown");
                streak = false;
                continue;
            };
            let first = season.dates[0];
            let last = *season.dates.last().unwrap();
            let f = career.follow(owner, anchor, first, last);
            streak &= f.observed && f.appearances == 0;
            let status = if f.observed { "complete" } else { "unknown" };
            println!(
                "{label} {year} {owner} {player} {offset} {status} {first} {last} {streak} {} {} {} {} {} {} {} {} {} {}",
                f.departed,
                f.released,
                f.home,
                f.loan,
                f.elsewhere,
                f.appearances,
                f.starts,
                f.entered.unwrap_or(-1),
                f.played.unwrap_or(-1),
                f.first_start.unwrap_or(-1)
            );
        }
    }

    /// Read the comparison cohort only after the last simulated day. The
    /// original owner supplies the calendar even if this player moved sooner.
    pub(in crate::tests::loans) fn matched(&self, path: &str) {
        for line in read_to_string(path).unwrap().lines() {
            let mut cells = line.split_whitespace();
            let year = cells.next().unwrap().parse().unwrap();
            let owner = cells.next().unwrap().parse().unwrap();
            let player = cells.next().unwrap().parse().unwrap();
            if let Some(person) = self.people.get(&player) {
                self.follow("matched", player, owner, year, person);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Game;
    use super::*;
    use chrono::Duration;

    #[test]
    fn follow_through_release_sale_and_return_with_a_zero_minute_debut() {
        let mut c = Career::default();
        let anchor = Day::from_ymd_opt(2027, 5, 1).unwrap();
        let day = |n| anchor + Duration::days(n);
        for n in 1..=50 {
            let owner = match n {
                1..=30 => 1,
                31..=40 => 0,
                _ => 3,
            };
            c.registered(
                day(n),
                owner,
                false,
                true,
                if owner == 0 { "free" } else { "automatic" },
            );
        }
        for (n, club, loan, start, minutes) in [
            (3, 1, false, false, 0),
            (7, 2, true, false, 1),
            (11, 2, true, true, 80),
            (27, 1, false, false, 15),
            (43, 3, false, true, 90),
        ] {
            c.games.push(Game {
                date: day(n),
                club,
                loan,
                start,
                minutes: Some(minutes),
                side: TeamType::Main,
            });
        }
        let f = c.follow(1, anchor, day(1), day(50));
        assert!(f.observed && f.released && f.departed);
        assert_eq!((f.home, f.loan, f.elsewhere, f.starts), (15, 81, 90, 2));
        assert_eq!(
            (f.entered, f.played, f.first_start),
            (Some(3), Some(7), Some(11))
        );
        let wait = c.follow(1, anchor, day(31), day(40));
        assert!(wait.observed && wait.released && wait.appearances == 0);
        assert!(!c.follow(1, anchor, day(40), day(51)).observed);
    }
}
