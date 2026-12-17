use super::{Campaigns, Day};
use simulator_core::{Player, Team};

impl Campaigns {
    /// A review can repeat without changing the invitation. Record what the
    /// coach could see then, separately from the team that took the field.
    pub(in crate::tests::loans) fn review(
        day: Day,
        side: &Team,
        p: &Player,
        registration: u32,
        main: Option<&Team>,
    ) {
        let h = &p.mind.career.history;
        let owner = h.owner;
        let player = p.id;
        let year = h.campaign.map_or(0, |c| c.year);
        if let Some(c) = h.campaign
            && c.reviewed == Some(day)
            && let Some(d) = c.decision
        {
            let action = format!("{:?}", d.action).replace(' ', "");
            println!(
                "owner_review {day} {player} {owner} {registration} {year} {action} {} {:?} {:?} {} {} {} {} {:?} {:?} {:?} {:?}",
                d.due,
                side.team_type,
                p.position(),
                h.home.available,
                h.home.eligible,
                h.home.cover,
                h.waiting_days,
                h.outreach.map(|o| o.obstacle),
                h.outreach.map(|o| o.due),
                h.missed_trial,
                p.mind.career.objective.map(|o| o.action),
            );
        }
        let Some(t) = h
            .home
            .trial
            .filter(|_| owner == side.club_id && !p.is_on_loan())
        else {
            return;
        };
        println!(
            "home_trial {day} {player} {owner} {registration} {year} {:?} {} {:?} {:?} {} {} {:?}",
            t.started, t.until, t.position, t.fixture, t.starts, t.minutes, t.last_fixture
        );
        let Some(main) = main else { return };
        let window = &main.fixture_window;
        for (family, run) in [
            ("domestic", &window.domestic),
            ("continental", &window.continental),
        ] {
            for f in run
                .upcoming
                .iter()
                .filter(|f| f.date > day && f.date <= t.until)
            {
                let conflict = side.id != main.id && side.fixture_window.plays_on(f.date);
                let rivals = main
                    .players
                    .iter()
                    .filter(|q| {
                        q.id != player
                            && q.can_trial_at(t.position)
                            && !q.player_attributes.is_injured
                    })
                    .count();
                println!(
                    "trial_fixture {day} {player} {owner} {registration} {} {family} {} {conflict} {rivals}",
                    f.date, f.importance
                );
            }
        }
    }
}
