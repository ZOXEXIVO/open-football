use std::ops::RangeInclusive;

pub(super) struct SeasonBands;

impl SeasonBands {
    /// Squad-selection reference ranges are for the tier and competition named here.
    pub(super) fn team_sheets(rotation: [[u64; 2]; 4], top_eleven: f64, benches: [u64; 2]) {
        let bands = [
            ("tier1.league_to_league", 1.5..=3.0),
            ("tier1.into_cup", 4.0..=6.5),
            ("tier1.into_continental", 3.0..=5.0),
            ("tier1.four_days_or_less", 3.0..=5.0),
        ];
        for ((metric, band), [changes, sheets]) in bands.into_iter().zip(rotation) {
            Self::show(metric, changes as f64 / sheets as f64, band);
        }
        Self::show("tier1.top_eleven_start_pct", top_eleven, 68.0..=77.0);
        Self::show(
            "tiers1_2.league_subs",
            benches[0] as f64 / benches[1] as f64,
            3.3..=4.2,
        );
    }

    pub(super) fn keepers(tier: u8, share: f64, used: f64, clubs_at_85: f64, cup: [u32; 2]) {
        let (share_band, used_band, clubs_band) = if tier == 1 {
            (77.5..=83.0, 1.9..=2.5, 43.0..=60.0)
        } else {
            (77.5..=86.0, 1.75..=2.45, 43.0..=71.0)
        };
        Self::show(&format!("tier{tier}.keeper_start_pct"), share, share_band);
        Self::show(&format!("tier{tier}.keepers_per_club"), used, used_band);
        Self::show(
            &format!("tier{tier}.clubs_at_85_pct"),
            clubs_at_85,
            clubs_band,
        );
        if tier == 1 {
            Self::show(
                "tier1.first_keeper_cup_pct",
                100.0 * f64::from(cup[0]) / f64::from(cup[1]),
                35.0..=65.0,
            );
        }
    }

    pub(super) fn fixtures(
        games: u32,
        goals: [u64; 2],
        draws: u64,
        goalless: u64,
        first: [u64; 2],
    ) {
        let games = f64::from(games);
        let scored = (goals[0] + goals[1]) as f64;
        Self::show("world.goals_per_match", scored / games, 2.6..=2.9);
        Self::show("world.draw_pct", 100.0 * draws as f64 / games, 22.0..=28.0);
        Self::show(
            "world.goalless_pct",
            100.0 * goalless as f64 / games,
            5.0..=8.0,
        );
        Self::show(
            "world.home_goals_pct",
            100.0 * goals[0] as f64 / scored,
            53.0..=58.0,
        );
        Self::show(
            "world.first_sub_minute",
            first[0] as f64 / first[1] as f64,
            55.0..=66.0,
        );
    }

    fn show(metric: &str, value: f64, band: RangeInclusive<f64>) {
        let verdict = if !value.is_finite() {
            "unknown"
        } else if band.contains(&value) {
            "inside"
        } else {
            "outside"
        };
        println!("metric={metric} value={value:.3} band={band:?} verdict={verdict}");
    }
}
