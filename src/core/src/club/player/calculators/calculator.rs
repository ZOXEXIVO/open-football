use super::market_growth::MarketGrowth;
use crate::club::player::statistics::FootballRecord;
use crate::club::staff::perception::RoleAssessment;
use crate::{Person, Player, PlayerPositionType, PlayerSquadStatus, PlayerStatusType};
use chrono::NaiveDate;

pub struct PlayerValueCalculator;

impl PlayerValueCalculator {
    pub fn calculate(
        player: &Player,
        now: NaiveDate,
        price_level: f32,
        league_reputation: u16,
        club_reputation: u16,
    ) -> f64 {
        let base_value = Self::determine_base_value(player);
        let potential = MarketGrowth::ceiling(player, now);
        let upside = Self::potential_factor(
            player.age(now),
            player.player_attributes.current_ability,
            potential,
        );
        Self::with_context(
            player,
            now,
            price_level,
            league_reputation,
            club_reputation,
            base_value * upside,
        )
    }

    pub(crate) fn scouting_estimate(
        player: &Player,
        date: NaiveDate,
        price_level: f32,
        league: u16,
        club: u16,
        performance: RoleAssessment,
    ) -> f64 {
        let read = performance.for_shirt().map(|known| {
            (
                known.level,
                performance
                    .projection()
                    .map_or(0, |r| r.level.round() as u8),
            )
        });
        Self::assessed_estimate(player, date, price_level, league, club, read)
    }

    pub(crate) fn assessed_estimate(
        player: &Player,
        date: NaiveDate,
        price_level: f32,
        league: u16,
        club: u16,
        assessment: Option<(f32, u8)>,
    ) -> f64 {
        let Some((level, ceiling)) = assessment else {
            // With no assessed football the recorded contract is the only individual price anchor.
            return player.contract.as_ref().map_or(0.0, |deal| {
                let years = (deal.expiration - date).num_days().max(0) as f64 / 365.0;
                f64::from(deal.salary) * years.min(4.0)
            });
        };
        let level = level.clamp(1.0, 200.0);
        let upside = Self::potential_factor(player.age(date), level.round() as u8, ceiling);
        let base = 80_000_000.0 * (f64::from(level) / 200.0).powi(4);
        Self::with_context(player, date, price_level, league, club, base * upside)
    }

    fn with_context(
        player: &Player,
        now: NaiveDate,
        price_level: f32,
        league_reputation: u16,
        club_reputation: u16,
        base_value: f64,
    ) -> f64 {
        let age_factor = Self::determine_age_factor(player, now);
        let status_factor = Self::determine_status_factor(player);
        let squad_role_factor = Self::determine_squad_role_factor(player);
        let contract_factor = Self::determine_contract_factor(player, now);
        let performance_factor = Self::determine_performance_factor(player, now, league_reputation);
        let recent_form_factor = Self::determine_recent_form_factor(player);
        let career_factor = Self::determine_career_consistency_factor(player);
        let reputation_factor = Self::determine_reputation_factor(player);
        let position_factor = Self::determine_position_factor(player);
        let league_club_factor =
            Self::determine_league_club_factor(league_reputation, club_reputation);

        let value = base_value
            * age_factor
            * status_factor
            * squad_role_factor
            * contract_factor
            * performance_factor
            * recent_form_factor
            * career_factor
            * reputation_factor
            * position_factor
            * league_club_factor
            * price_level as f64;

        Self::round_market_value(value.max(500.0))
    }

    /// Round to a "clean" market value (like real transfer fees)
    fn round_market_value(value: f64) -> f64 {
        if value >= 10_000_000.0 {
            (value / 1_000_000.0).round() * 1_000_000.0
        } else if value >= 1_000_000.0 {
            (value / 100_000.0).round() * 100_000.0
        } else if value >= 100_000.0 {
            (value / 50_000.0).round() * 50_000.0
        } else if value >= 10_000.0 {
            (value / 10_000.0).round() * 10_000.0
        } else {
            (value / 1_000.0).round() * 1_000.0
        }
    }

    /// Base value from current_ability using a steep exponential curve.
    ///
    /// Cap deliberately sized so the *base* of a CA 119 prime player lands
    /// near 10M, not 23M. The previous 175M cap was calibrated against the
    /// raw curve in isolation; once the multiplicative chain (reputation +
    /// position + age + contract + intl_apps) kicked in, mid-tier players
    /// were leaving the formula at ~3× their realistic transfer-market
    /// value. Base now anchors a CA 200 / skill-15 player at ~92M before
    /// context premiums, which still reaches the €150–200M band that elite
    /// players command after reputation, league, and club factors apply.
    ///
    /// Value tiers (approximate, before other factors):
    ///   ability 20  → ~5K
    ///   ability 40  → ~35K
    ///   ability 60  → ~160K
    ///   ability 80  → ~700K
    ///   ability 100 → ~2.4M
    ///   ability 120 → ~7M
    ///   ability 140 → ~16M
    ///   ability 160 → ~35M
    ///   ability 180 → ~57M
    ///   ability 200 → ~92M
    fn determine_base_value(player: &Player) -> f64 {
        let ability = player.player_attributes.current_ability as f64;

        // Use power-of-4 curve: steep growth that keeps low-ability values tiny
        let normalized = ability / 200.0; // 0.0 to 1.0
        let curve = normalized * normalized * normalized * normalized; // quartic

        // Skill quality: subtle modifier (average of all skill groups, 1-20 range)
        let technical = player.skills.technical.average() as f64;
        let mental = player.skills.mental.average() as f64;
        let physical = player.skills.physical.average() as f64;
        let skill_avg = (technical + mental + physical) / 3.0;
        let skill_factor = 0.85 + (skill_avg / 20.0) * 0.3; // 0.85 to 1.15

        80_000_000.0 * curve * skill_factor
    }

    /// Age factor: peak value at 25-28, premium for young players, steep decline 30+
    fn determine_age_factor(player: &Player, date: NaiveDate) -> f64 {
        let age = player.age(date);

        match age {
            a if a < 17 => 0.15,
            17 => 0.25,
            18 => 0.40,
            19 => 0.55,
            20 => 0.70,
            21 => 0.82,
            22 => 0.90,
            23 => 0.95,
            24 => 1.0,
            25..=28 => 1.05, // Peak years
            29 => 0.90,
            30 => 0.72,
            31 => 0.55,
            32 => 0.40,
            33 => 0.28,
            34 => 0.18,
            _ => 0.10,
        }
    }

    /// Young players with high potential get a premium. The base bonus
    /// scales with the gap between PA and CA; on top, wonderkids (age ≤ 21
    /// with absolute PA ≥ 150) carry an additional multiplier so a 17-year-
    /// old with PA 200 isn't priced like a journeyman just because his age
    /// factor is small. Without this, the steep `determine_age_factor` curve
    /// (e.g. 0.40 at age 18) silently capped elite young prospects far
    /// below realistic transfer fees.
    fn potential_factor(age: u8, level: u8, ceiling: u8) -> f64 {
        let current = f64::from(level);
        let potential = f64::from(ceiling);
        if age > 28 || current >= potential {
            return 1.0;
        }

        let gap = potential - current;
        let age_bonus = if age < 21 {
            1.5
        } else if age < 24 {
            1.2
        } else {
            1.0
        };

        // Base potential gap: adds 1-40% value for young players
        let gap_factor = 1.0 + (gap / 200.0) * age_bonus * 0.4;

        // Wonderkid premium: amplifies value for the rare ≤21yo whose
        // OBSERVABLE ceiling is exceptional. Believed ceilings compress
        // relative to the old raw-PA scale (an 18yo's estimate rarely
        // exceeds visible ability +30), so the band starts at 135 — an
        // observably elite teenager (visible ~135, ceiling ~160) still
        // prices in the realistic 10–25M wonderkid band market-leading
        // clubs pay. A gem whose ceiling isn't visible yet stays cheap;
        // that's the hidden-information model working as intended.
        let wonderkid_factor = if age <= 21 && potential >= 135.0 {
            let pa_excess = (potential - 135.0).min(50.0); // 0..50
            let age_weight = match age {
                0..=17 => 5.0,
                18 => 4.5,
                19 => 3.5,
                20 => 2.2,
                21 => 1.5,
                _ => 0.0,
            };
            1.0 + (pa_excess / 50.0) * age_weight
        } else {
            1.0
        };

        gap_factor * wonderkid_factor
    }

    /// Player statuses that affect value
    fn determine_status_factor(player: &Player) -> f64 {
        let mut factor = 1.0f64;

        if player.statuses.has(PlayerStatusType::Inj) {
            factor *= 0.6;
        }

        if player.statuses.has(PlayerStatusType::Unh) {
            factor *= 0.75;
        }

        // Advertising a loan does not change underlying value. The market
        // applies any sale and request leverage separately.
        factor
    }

    /// Contract length heavily affects transfer value
    fn determine_contract_factor(player: &Player, date: NaiveDate) -> f64 {
        let contract = match &player.contract {
            Some(contract) => contract,
            None => return 0.1, // Free agent: minimal value
        };

        let days_remaining = (contract.expiration - date).num_days();
        let years_remaining = days_remaining as f64 / 365.0;

        match years_remaining {
            y if y <= 0.0 => 0.1, // Expired
            y if y < 0.5 => 0.3,  // Less than 6 months
            y if y < 1.0 => 0.5,  // Less than 1 year
            y if y < 1.5 => 0.7,  // 1-1.5 years
            y if y < 2.0 => 0.85, // 1.5-2 years
            y if y < 3.0 => 1.0,  // 2-3 years (anchor — the common case)
            y if y < 4.0 => 1.15, // 3-4 years
            y if y < 5.0 => 1.30, // 4-5 years
            _ => 1.45,            // 5+ years — long contract, hard to prise loose
        }
    }

    /// What a man with no football behind him is read at, and what regular
    /// football at an ordinary rating is: thirty appearances land where
    /// the market has always put a season's regular.
    const NO_FOOTBALL: f64 = 0.90;
    const REGULAR_FOOTBALL: f64 = 0.95;
    /// Appearances at which half of that gap is closed.
    const FOOTBALL_HALF: f64 = 8.0;
    /// Value per rating point above the ordinary for his position.
    const RATING_SLOPE: f64 = 0.40;

    /// What the amount of football behind him is worth: saturating, and
    /// never lower for more of it.
    pub fn football_played_factor(appearances: f32) -> f64 {
        let appearances = f64::from(appearances.max(0.0));
        Self::NO_FOOTBALL
            + (Self::REGULAR_FOOTBALL - Self::NO_FOOTBALL) * appearances
                / (appearances + Self::FOOTBALL_HALF)
    }

    /// How fast one more appearance moves his value at this record, as a
    /// share of what the first one moves it: 1.0 with nothing behind him,
    /// falling toward nothing as the record fills.
    pub fn football_leverage(appearances: f32) -> f32 {
        let half = Self::FOOTBALL_HALF as f32;
        let through = half / (appearances.max(0.0) + half);
        through * through
    }

    /// A value through `knots`, straight between them and flat outside.
    fn along(knots: &[(f64, f64)], x: f64) -> f64 {
        let (first, last) = (knots[0], knots[knots.len() - 1]);
        if x <= first.0 {
            return first.1;
        }
        if x >= last.0 {
            return last.1;
        }
        let at = knots
            .iter()
            .position(|k| x < k.0)
            .unwrap_or(knots.len() - 1);
        let (lo, hi) = (knots[at - 1], knots[at]);
        lo.1 + (hi.1 - lo.1) * (x - lo.0) / (hi.0 - lo.0)
    }

    /// Football over this season and the last: how much of it, how well,
    /// and what it produced. A continuous record, so no appearance and no
    /// change of season moves the value by a band. League-aware:
    /// deviations from neutral (1.0) are scaled by league strength so a
    /// goal in a top-5 league is worth more to the market than a goal in a
    /// semi-pro division. Half-weight when no league context is available
    /// (academy, free agents, calibration tests).
    fn determine_performance_factor(
        player: &Player,
        now: NaiveDate,
        league_reputation: u16,
    ) -> f64 {
        let record = FootballRecord::of(player, now);
        let group = player.position().position_group();
        let mut factor = Self::football_played_factor(record.appearances);

        let edge = f64::from(record.rating_edge(group));
        factor *= (1.0 + Self::RATING_SLOPE * edge).clamp(0.70, 1.30);

        // What his football produced, weighed by how much of it there is.
        if record.appearances > 0.0 {
            let per_game = |n: f32| f64::from(n / record.appearances);
            let (goals, assists) = (per_game(record.goals), per_game(record.assists));
            let produced = if player.position().is_forward() {
                Self::along(&[(0.05, 0.8), (0.2, 1.0), (0.4, 1.1), (0.6, 1.2)], goals)
            } else if player.position().is_midfielder() {
                Self::along(&[(0.1, 1.0), (0.3, 1.05), (0.5, 1.15)], goals + assists)
            } else {
                1.0
            };
            factor *= 1.0 + (produced - 1.0) * f64::from(record.confidence());
        }

        // International experience. Intentionally lighter than reputation —
        // these signals overlap (a heavily-capped player accumulates
        // reputation), so stacking a 1.20× cap-count premium on top of a
        // 1.20× reputation premium double-counted the same prestige.
        let intl_apps = player.player_attributes.international_apps;
        if intl_apps > 50 {
            factor *= 1.10;
        } else if intl_apps > 20 {
            factor *= 1.06;
        } else if intl_apps > 5 {
            factor *= 1.03;
        }

        // League-aware scaling: deviations from neutral (1.0) get more
        // weight in stronger leagues, less in weaker ones. A goal in Serie A
        // is a stronger market signal than the same number in a semi-pro
        // division. Half-weight floor when no league context is provided.
        let league_weight = 0.5 + 0.5 * (league_reputation as f64 / 10_000.0).clamp(0.0, 1.0);
        1.0 + (factor - 1.0) * league_weight
    }

    /// Squad-status premium/discount. Owner-side leverage signal: a club's
    /// designated KeyPlayer is more expensive to prise away than a backup
    /// at the same CA. NotNeeded players carry an explicit "we'd take
    /// less" tag — they get a real discount on intrinsic value, separate
    /// from the Lst/Req/Unh market discounts applied in `window.rs`.
    fn determine_squad_role_factor(player: &Player) -> f64 {
        let Some(contract) = &player.contract else {
            return 1.0;
        };
        match contract.squad_status {
            PlayerSquadStatus::KeyPlayer => 1.10,
            PlayerSquadStatus::FirstTeamRegular => 1.05,
            PlayerSquadStatus::HotProspectForTheFuture => 1.05,
            PlayerSquadStatus::FirstTeamSquadRotation => 1.0,
            PlayerSquadStatus::DecentYoungster => 0.97,
            PlayerSquadStatus::MainBackupPlayer => 0.95,
            PlayerSquadStatus::NotNeeded => 0.85,
            PlayerSquadStatus::Invalid
            | PlayerSquadStatus::NotYetSet
            | PlayerSquadStatus::SquadStatusCount => 1.0,
        }
    }

    /// Recent-form EMA multiplier. Complements the longer-horizon
    /// `determine_performance_factor` (season average rating) with a short-window
    /// signal that reacts to current form. A blazing run is worth a modest
    /// premium; a cold streak is a discount. Zero form (pre-season / no match
    /// data yet) returns 1.0 — neutral.
    fn determine_recent_form_factor(player: &Player) -> f64 {
        let form = player.load.form_rating;
        if form <= 0.0 {
            return 1.0;
        }
        // Around 6.0 is neutral, 7.5+ hot, 5.5- cold. Kept lighter than the
        // season-average factor so two signals don't double-penalise a bad
        // stretch inside an otherwise-fine season.
        match form {
            f if f >= 8.0 => 1.10,
            f if f >= 7.5 => 1.06,
            f if f >= 7.0 => 1.03,
            f if f >= 6.5 => 1.00,
            f if f >= 6.0 => 0.98,
            f if f >= 5.5 => 0.94,
            _ => 0.88,
        }
    }

    /// Career consistency: players with a track record of mediocre performance across
    /// multiple seasons should not command premium fees. This prevents the "stepping stone"
    /// effect where a player's value inflates purely from moving to bigger clubs without
    /// ever performing well.
    ///
    /// Only applies to players with 2+ seasons of history. Young players (<22) are exempt
    /// since their career is still developing.
    fn determine_career_consistency_factor(player: &Player) -> f64 {
        let history = &player.statistics_history.items;

        // Need meaningful history to judge
        let rated_seasons: Vec<_> = history
            .iter()
            .filter(|h| h.statistics.played >= 10 && h.statistics.average_rating > 0.0)
            .collect();

        if rated_seasons.len() < 2 {
            return 1.0; // Not enough data
        }

        // Career rating is a transfer-valuation input, so anchor each
        // season on the regressed value before averaging — even a 10-app
        // season with raw 7.6 leaves a few tenths of regression on the
        // table, and short loan stints regress further toward the neutral.
        let pos = player.position().position_group();
        let total_games: u32 = rated_seasons
            .iter()
            .map(|h| h.statistics.played as u32)
            .sum();
        let weighted_rating: f64 = rated_seasons
            .iter()
            .map(|h| h.statistics.average_rating_realistic(pos) as f64 * h.statistics.played as f64)
            .sum::<f64>()
            / total_games as f64;

        // Career average rating impact:
        //   7.5+ → 1.10 (proven elite performer)
        //   7.0+ → 1.0  (solid career, no adjustment)
        //   6.9+ → 0.92 (slightly below par over career)
        //   6.8+ → 0.85 (consistently mediocre — significant discount)
        //   <6.8 → 0.75 (poor career record)
        if weighted_rating > 7.5 {
            1.10
        } else if weighted_rating > 7.0 {
            1.0
        } else if weighted_rating > 6.9 {
            0.92
        } else if weighted_rating > 6.8 {
            0.85
        } else {
            0.75
        }
    }

    /// Player reputation premium — smooth curve in 0.95..1.45 (the body is
    /// near-neutral for small/mid clubs; only the elite tier stretches up).
    ///
    /// Replaces the previous step function (1.0 / 1.05 / 1.15 / 1.30) which
    /// flattened anyone above rep 2000 to the same 1.30× ceiling. That cliff
    /// priced a Russian-league striker (rep ~5300) the same as a global
    /// superstar (rep 9500+) and was the largest single inflator alongside
    /// the base-value cap.
    ///
    /// Examples:
    ///   rep    200 → 0.951
    ///   rep   1000 → 0.958
    ///   rep   2000 → 0.973
    ///   rep   5000 → 1.054
    ///   rep   7500 → 1.191
    ///   rep   9000 → 1.327
    ///   rep  10000 → 1.450
    fn determine_reputation_factor(player: &Player) -> f64 {
        let rep = (player.player_attributes.current_reputation as f64).max(0.0);
        let normalized = (rep / 10_000.0).clamp(0.0, 1.0);
        // Keep the smooth low/mid body (0.25·n^1.5) exactly as calibrated, and
        // ADD a top-only stretch (0.25·n^4) so genuine icons separate from
        // merely-very-good players: a rep-9000 name now reads well above a
        // rep-7500 one instead of both compressing toward the old 1.20
        // ceiling. The n^4 term is negligible below ~0.7 normalized, so small
        // and mid clubs are unaffected; only the elite tier stretches.
        let factor = 0.95 + 0.25 * normalized.powf(1.5) + 0.25 * normalized.powf(4.0);
        factor.clamp(0.95, 1.45)
    }

    /// League and club reputation factor.
    ///
    /// A player's market value is heavily influenced by the
    /// league and club they play in. The same player is worth far more at a Serie A
    /// club than at a Maltese Premier League club.
    ///
    /// League reputation (0-10000) and club reputation (0-10000) are blended:
    ///   - league_reputation contributes 60% (the market/TV money/visibility)
    ///   - club_reputation contributes 40% (brand, finances, exposure)
    ///
    /// The resulting factor ranges from ~0.15 (weakest leagues) to ~1.30 (elite).
    /// This means a player at a top-5 league club is worth ~8x more than the same
    /// player in a semi-professional league.
    ///
    /// Examples (approximate):
    ///   Serie A (8750) + Juventus (8500)  → factor ~1.25
    ///   Eredivisie (6500) + Ajax (7000)   → factor ~0.85
    ///   Maltese PL (2800) + Valletta (3000) → factor ~0.30
    ///   Amateur (1000) + local club (1000)  → factor ~0.15
    fn determine_league_club_factor(league_reputation: u16, club_reputation: u16) -> f64 {
        let league_rep = league_reputation as f64;
        let club_rep = club_reputation as f64;

        // No context available (academy players, free agents) — neutral factor
        if league_rep == 0.0 && club_rep == 0.0 {
            return 1.0;
        }

        // Blend: 60% league, 40% club (league visibility drives market value more)
        let blended = league_rep * 0.6 + club_rep * 0.4;
        let normalized = blended / 10000.0; // 0.0 to 1.0

        // S-curve mapping: stronger separation between tiers
        // Uses a power curve with offset to create FM-like value tiers:
        //   normalized 0.10 (rep ~1000) → ~0.15
        //   normalized 0.25 (rep ~2500) → ~0.28
        //   normalized 0.40 (rep ~4000) → ~0.45
        //   normalized 0.55 (rep ~5500) → ~0.65
        //   normalized 0.70 (rep ~7000) → ~0.88
        //   normalized 0.85 (rep ~8500) → ~1.15
        //   normalized 1.00 (rep 10000) → ~1.30
        let factor = 0.15 + 1.15 * normalized * normalized;

        factor.clamp(0.15, 1.30)
    }

    /// Position-based value adjustment.
    /// Includes base position premium and versatility bonus for multi-position players.
    /// Players who can play both flanks (e.g. M L/R) or multiple roles are more valuable.
    fn determine_position_factor(player: &Player) -> f64 {
        let base = if player.position().is_goalkeeper() {
            0.7 // Goalkeepers typically valued less
        } else if player.position().is_forward() {
            // Modest striker premium — strikers also accrue reputation from
            // goals, which already feeds `determine_reputation_factor`. The
            // old 1.15× compounded with the rep ceiling and pushed mid-tier
            // forwards well above their realistic transfer band.
            1.05
        } else {
            1.0
        };

        // Versatility bonus: players with multiple qualified positions are more valuable.
        // Formation-slot variants (DCL/DCR for DC, MCL/MCR for MC) don't count.
        let unique_base_positions = player
            .positions
            .playable()
            .filter(|p| {
                !matches!(
                    p,
                    PlayerPositionType::DefenderCenterLeft
                        | PlayerPositionType::DefenderCenterRight
                        | PlayerPositionType::MidfielderCenterLeft
                        | PlayerPositionType::MidfielderCenterRight
                )
            })
            .count();

        let versatility_bonus = match unique_base_positions {
            0..=1 => 1.0,
            2 => 1.05, // +5% for two real positions
            3 => 1.10, // +10% for three
            _ => 1.15, // +15% for four or more
        };

        base * versatility_bonus
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;
    use std::mem::take;

    #[test]
    fn base_value_low_ability_is_cheap() {
        // ability 40 with avg skill ~5: base_value ~118K with the
        // 80M cap. After age/contract factors this becomes <100K final.
        let normalized: f64 = 40.0 / 200.0;
        let curve = normalized.powi(4);
        let skill_factor = 0.85 + (5.0 / 20.0) * 0.3;
        let value = 80_000_000.0 * curve * skill_factor;
        assert!(value < 200_000.0, "ability 40 base_value = {}", value);
    }

    #[test]
    fn base_value_high_ability_is_expensive() {
        // ability 160 with avg skill ~15 should still be tens of
        // millions before context multipliers (35M base + ~1.7×
        // elite-context multipliers ≈ 60M, comfortably in the 50–80M
        // band a CA 160 player commands at a top club).
        let normalized: f64 = 160.0 / 200.0;
        let curve = normalized.powi(4);
        let skill_factor = 0.85 + (15.0 / 20.0) * 0.3;
        let value = 80_000_000.0 * curve * skill_factor;
        assert!(value > 30_000_000.0, "ability 160 base_value = {}", value);
    }

    #[test]
    fn round_market_value_rounds_correctly() {
        assert_eq!(
            PlayerValueCalculator::round_market_value(15_432_100.0),
            15_000_000.0
        );
        assert_eq!(
            PlayerValueCalculator::round_market_value(1_567_000.0),
            1_600_000.0
        );
        assert_eq!(
            PlayerValueCalculator::round_market_value(237_000.0),
            250_000.0
        );
        assert_eq!(
            PlayerValueCalculator::round_market_value(43_000.0),
            40_000.0
        );
        assert_eq!(PlayerValueCalculator::round_market_value(7_500.0), 8_000.0);
    }

    /// Build a fully-formed test player from `PlayerGenerator`, then
    /// surgically reset the fields the valuation tests care about so
    /// the result is deterministic. Generator handles all the deep
    /// initialisation we'd otherwise have to copy into the test file.
    fn make_valuation_player(
        now: NaiveDate,
        ca: u8,
        pa: u8,
        age: u8,
        position: PlayerPositionType,
    ) -> Player {
        use crate::PeopleNameGeneratorData;
        use crate::club::player::generators::PlayerGenerator;

        let names = PeopleNameGeneratorData {
            first_names: vec!["T".to_string()],
            last_names: vec!["Tester".to_string()],
            nicknames: Vec::new(),
        };
        let mut player = PlayerGenerator::generate(1, now, position, 100, &names);

        let bd = NaiveDate::from_ymd_opt(now.year() - age as i32, 6, 15).unwrap_or(now);
        player.birth_date = bd;

        player.player_attributes.current_ability = ca;
        player.player_attributes.potential_ability = pa.max(ca);
        player.player_attributes.current_reputation = 800;
        player.player_attributes.world_reputation = 800;
        player.player_attributes.home_reputation = 1000;
        player.player_attributes.international_apps = 0;

        if let Some(c) = player.contract.as_mut() {
            c.expiration = NaiveDate::from_ymd_opt(now.year() + 3, now.month(), 1).unwrap();
            c.squad_status = PlayerSquadStatus::FirstTeamSquadRotation;
        }

        // Reset noisy/random state from the generator so tests are
        // deterministic.
        player.statuses = crate::PlayerStatus::new();
        player.statistics = crate::PlayerStatistics::default();
        player.statistics_history = crate::PlayerStatisticsHistory::default();

        player
    }

    fn d(year: i32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, 7, 1).unwrap()
    }

    /// `played` league starts at an ordinary rating.
    fn with_ordinary_season(mut player: Player, played: u16) -> Player {
        player.statistics.played = played;
        for _ in 0..played {
            player.statistics.record_match_rating(6.9, 90, true);
        }
        player
    }

    #[test]
    fn a_debut_does_not_lower_market_value() {
        let now = d(2025);
        let unused = make_valuation_player(now, 130, 140, 24, PlayerPositionType::MidfielderCenter);
        let debutant = with_ordinary_season(unused.clone(), 1);

        let before = PlayerValueCalculator::calculate(&unused, now, 1.0, 7000, 7000);
        let after = PlayerValueCalculator::calculate(&debutant, now, 1.0, 7000, 7000);
        assert!(
            after >= before,
            "one ordinary appearance took the value from {before} to {after}"
        );
    }

    #[test]
    fn a_regulars_value_does_not_move_when_the_season_is_archived() {
        use crate::club::player::statistics::TeamInfo;
        use crate::league::Season;

        let last_day = NaiveDate::from_ymd_opt(2026, 6, 30).unwrap();
        let first_day = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let mut regular = with_ordinary_season(
            make_valuation_player(last_day, 130, 140, 26, PlayerPositionType::MidfielderCenter),
            30,
        );
        let before = PlayerValueCalculator::calculate(&regular, last_day, 1.0, 7000, 7000);

        let team = TeamInfo {
            name: "Club".to_string(),
            slug: "club".to_string(),
            reputation: 7000,
            league_name: "League".to_string(),
            league_slug: "league".to_string(),
        };
        regular.on_season_end(Season::new(2025), &team, first_day);
        let after = PlayerValueCalculator::calculate(&regular, first_day, 1.0, 7000, 7000);

        let moved = (after - before).abs() / before;
        assert!(
            moved <= 0.05,
            "archiving the season moved the value by {:.0}%: {before} to {after}",
            moved * 100.0
        );
    }

    #[test]
    fn one_poor_cameo_moves_the_value_by_a_small_amount() {
        let now = d(2025);
        let unused = make_valuation_player(now, 130, 140, 24, PlayerPositionType::MidfielderCenter);
        let mut cameo = unused.clone();
        cameo.statistics.played_subs = 1;
        cameo.statistics.record_match_rating(5.4, 20, false);

        let before = PlayerValueCalculator::calculate(&unused, now, 1.0, 7000, 7000);
        let after = PlayerValueCalculator::calculate(&cameo, now, 1.0, 7000, 7000);
        let moved = (after - before).abs() / before;
        assert!(
            moved <= 0.03,
            "twenty poor minutes moved the value by {:.1}%",
            moved * 100.0
        );
    }

    #[test]
    fn a_year_of_football_is_worth_more_than_a_year_on_the_bench() {
        let now = d(2025);
        let benched =
            make_valuation_player(now, 130, 140, 26, PlayerPositionType::MidfielderCenter);
        let played = with_ordinary_season(benched.clone(), 30);

        let on_the_bench = PlayerValueCalculator::calculate(&benched, now, 1.0, 7000, 7000);
        let on_the_pitch = PlayerValueCalculator::calculate(&played, now, 1.0, 7000, 7000);
        assert!(
            on_the_pitch > on_the_bench,
            "{on_the_pitch} against {on_the_bench}"
        );
    }

    #[test]
    fn more_football_of_the_same_quality_never_lowers_the_value_and_no_count_is_a_step() {
        let now = d(2025);
        let base = make_valuation_player(now, 130, 140, 26, PlayerPositionType::DefenderCenter);
        // Unrounded, so a step cannot hide in the rounding of a fee.
        let factor = |played: u16| {
            let player = with_ordinary_season(base.clone(), played);
            PlayerValueCalculator::determine_performance_factor(&player, now, 7000)
        };
        let mut previous = factor(0);
        for played in 1..=40 {
            let next = factor(played);
            assert!(
                next >= previous,
                "{played} appearances read below {}",
                played - 1
            );
            // The old bands were five to fifteen per cent apart.
            assert!(
                next - previous <= 0.02,
                "appearance {played} moved the factor by {:.3}",
                next - previous
            );
            previous = next;
        }
    }

    #[test]
    fn football_long_gone_counts_for_less_the_longer_he_has_been_without() {
        use crate::club::player::statistics::TeamInfo;
        use crate::league::Season;

        let now = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let team = TeamInfo {
            name: "Club".to_string(),
            slug: "club".to_string(),
            reputation: 7000,
            league_name: "League".to_string(),
            league_slug: "league".to_string(),
        };
        let mut regular = with_ordinary_season(
            make_valuation_player(now, 130, 140, 26, PlayerPositionType::MidfielderCenter),
            30,
        );
        regular.on_season_end(Season::new(2025), &team, now);
        let idle = |days: u16| {
            let mut player = regular.clone();
            player.player_attributes.days_since_last_match = days;
            PlayerValueCalculator::determine_performance_factor(&player, now, 7000)
        };
        assert_eq!(idle(30), idle(80), "a close season costs nothing");
        assert!(idle(200) < idle(80));
        assert!(idle(360) < idle(200));
    }

    #[test]
    fn football_at_the_club_he_left_this_season_still_counts() {
        use crate::club::player::CurrentSeasonEntry;

        let now = d(2025);
        let settled = with_ordinary_season(
            make_valuation_player(now, 130, 140, 26, PlayerPositionType::MidfielderCenter),
            20,
        );
        let mut moved = settled.clone();
        let spell = take(&mut moved.statistics);
        moved.statistics_history.current.push(CurrentSeasonEntry {
            team_name: "Old".to_string(),
            team_slug: "old".to_string(),
            team_reputation: 7000,
            league_name: "League".to_string(),
            league_slug: "league".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: spell,
            joined_date: NaiveDate::from_ymd_opt(2024, 8, 1).unwrap(),
            departed_date: Some(NaiveDate::from_ymd_opt(2025, 1, 15).unwrap()),
            seq_id: 1,
        });
        assert_eq!(
            PlayerValueCalculator::determine_performance_factor(&moved, now, 7000),
            PlayerValueCalculator::determine_performance_factor(&settled, now, 7000),
        );
    }

    #[test]
    fn elite_league_club_values_player_far_above_minnow() {
        // Same physical player, two market contexts. The elite-league /
        // elite-club price should dwarf the lowly-league / small-club
        // price. The previous 0/0 callers flattened these to identical
        // values.
        let now = d(2025);
        let player = make_valuation_player(now, 130, 140, 26, PlayerPositionType::MidfielderCenter);

        let elite_value = PlayerValueCalculator::calculate(&player, now, 1.0, 9000, 9000);
        let small_value = PlayerValueCalculator::calculate(&player, now, 1.0, 2000, 2000);

        assert!(
            elite_value >= small_value * 3.0,
            "elite-context value {} should be at least 3x small-context {}",
            elite_value,
            small_value
        );
    }

    #[test]
    fn passing_real_seller_context_changes_value_vs_neutral() {
        // The 0/0 path returns the neutral 1.0 league_club_factor —
        // exactly the bug the audit flagged. Compare against a clearly
        // non-neutral context (a low-rep seller) so the test isn't
        // fooled by the curve happening to graze 1.0 around the
        // upper-mid tier.
        let now = d(2025);
        let player = make_valuation_player(now, 120, 130, 25, PlayerPositionType::MidfielderCenter);

        let neutral = PlayerValueCalculator::calculate(&player, now, 1.0, 0, 0);
        let with_low_context = PlayerValueCalculator::calculate(&player, now, 1.0, 2500, 2500);
        let with_high_context = PlayerValueCalculator::calculate(&player, now, 1.0, 9500, 9500);

        assert!(
            with_low_context < neutral * 0.5,
            "low-rep seller context should sharply discount vs neutral (neutral={}, low={})",
            neutral,
            with_low_context
        );
        assert!(
            with_high_context > neutral * 1.05,
            "elite seller context should premium vs neutral (neutral={}, high={})",
            neutral,
            with_high_context
        );
    }

    #[test]
    fn listed_and_requested_players_are_discounted() {
        // Lst → 0.9× and Req → 0.85× applied at the market layer
        // (window.rs). Verify the wrapper does what the calculator
        // doesn't, and that the discounts compound when both flags
        // are set.
        use crate::transfers::value::PlayerValuationCalculator as Vp;
        let now = d(2025);
        let mut player =
            make_valuation_player(now, 130, 135, 26, PlayerPositionType::MidfielderCenter);

        let baseline = Vp::calculate_value_with_price_level(&player, now, 1.0, 7000, 7000).amount;

        player.statuses.add(now, PlayerStatusType::Lst);
        let listed = Vp::calculate_value_with_price_level(&player, now, 1.0, 7000, 7000).amount;
        assert!(
            listed < baseline,
            "listed player value {} should be below baseline {}",
            listed,
            baseline
        );

        player.statuses.add(now, PlayerStatusType::Req);
        let requested = Vp::calculate_value_with_price_level(&player, now, 1.0, 7000, 7000).amount;
        assert!(
            requested < listed,
            "transfer-requested + listed value {} should fall further below {}",
            requested,
            listed
        );
    }

    #[test]
    fn key_player_costs_more_than_backup_at_same_ca() {
        // Two identical CA-130 midfielders, one tagged KeyPlayer, the
        // other MainBackupPlayer. The key player must command a
        // measurable premium — squad role is genuine seller leverage.
        let now = d(2025);
        let mut key =
            make_valuation_player(now, 130, 135, 27, PlayerPositionType::MidfielderCenter);
        let mut backup =
            make_valuation_player(now, 130, 135, 27, PlayerPositionType::MidfielderCenter);

        if let Some(c) = key.contract.as_mut() {
            c.squad_status = PlayerSquadStatus::KeyPlayer;
            // Long contract — adds to the key-player premium.
            c.expiration = NaiveDate::from_ymd_opt(now.year() + 4, now.month(), 1).unwrap();
        }
        if let Some(c) = backup.contract.as_mut() {
            c.squad_status = PlayerSquadStatus::MainBackupPlayer;
        }

        let key_val = PlayerValueCalculator::calculate(&key, now, 1.0, 7000, 7000);
        let backup_val = PlayerValueCalculator::calculate(&backup, now, 1.0, 7000, 7000);

        assert!(
            key_val > backup_val * 1.1,
            "KeyPlayer value {} must clearly exceed MainBackupPlayer {} at same CA",
            key_val,
            backup_val
        );
    }

    /// Flatten every skill to `value` so the observable profile is
    /// deterministic — the generator scatters skills, and valuation now
    /// prices the OBSERVABLE ceiling rather than hidden PA.
    fn flatten_skills(player: &mut Player, value: f32) {
        let technical = &mut player.skills.technical;
        technical.corners = value;
        technical.crossing = value;
        technical.dribbling = value;
        technical.finishing = value;
        technical.first_touch = value;
        technical.free_kicks = value;
        technical.heading = value;
        technical.long_shots = value;
        technical.long_throws = value;
        technical.marking = value;
        technical.passing = value;
        technical.penalty_taking = value;
        technical.tackling = value;
        technical.technique = value;
        let mental = &mut player.skills.mental;
        mental.aggression = value;
        mental.anticipation = value;
        mental.bravery = value;
        mental.composure = value;
        mental.concentration = value;
        mental.decisions = value;
        mental.determination = value;
        mental.flair = value;
        mental.leadership = value;
        mental.off_the_ball = value;
        mental.positioning = value;
        mental.teamwork = value;
        mental.vision = value;
        mental.work_rate = value;
        let physical = &mut player.skills.physical;
        physical.acceleration = value;
        physical.agility = value;
        physical.balance = value;
        physical.jumping = value;
        physical.natural_fitness = value;
        physical.pace = value;
        physical.stamina = value;
        physical.strength = value;
    }

    #[test]
    fn elite_wonderkid_is_not_undervalued_by_age_factor() {
        // An OBSERVABLY elite 18yo: visible ability ~135-140 plus the
        // growth signals scouts read (strong determination, work rate,
        // game intelligence). The market can't see hidden PA any more —
        // an invisible ceiling no longer commands a fee, but a visible
        // wonderkid must still clear realistic wonderkid pricing despite
        // the steep age factor (0.40 at 18).
        let now = d(2025);
        let mut player =
            make_valuation_player(now, 135, 180, 18, PlayerPositionType::MidfielderCenter);
        flatten_skills(&mut player, 13.5);
        player.skills.mental.determination = 17.0;
        player.skills.mental.work_rate = 16.0;
        player.skills.mental.composure = 16.0;
        player.skills.mental.decisions = 16.0;
        player.skills.mental.anticipation = 16.0;
        player.skills.mental.concentration = 16.0;
        player.attributes.ambition = 16.0;
        player.attributes.professionalism = 16.0;

        let value = PlayerValueCalculator::calculate(&player, now, 1.0, 9000, 9000);

        assert!(
            value >= 12_000_000.0,
            "elite wonderkid value {} too low — age factor should not flatten observably elite youth",
            value
        );
    }

    /// Regression: the live game was reporting CA 119 / PA 125 prime-age
    /// strikers at top-tier domestic clubs (Spartak Moscow / Russian PL,
    /// rep ~6500/7600) at €20M+ — roughly 3× their real-world
    /// transfer-market value (Levi Garcia, transfermarkt €7.5m). The
    /// recalibration combines a base-cap reduction (175M→80M), a smooth
    /// reputation curve (0.95..1.20 instead of a 1.30 cliff), and a
    /// reduced ST premium so this archetype lands in the 6–10M band.
    #[test]
    fn prime_striker_in_strong_league_no_apps_is_not_inflated() {
        let now = d(2026);
        let mut player = make_valuation_player(now, 119, 125, 28, PlayerPositionType::Striker);
        player.player_attributes.current_reputation = 5369;
        player.player_attributes.world_reputation = 2594;
        player.player_attributes.home_reputation = 5953;
        player.player_attributes.international_apps = 60; // top intl tier

        let value = PlayerValueCalculator::calculate(&player, now, 1.0, 6500, 7600);

        assert!(
            value <= 12_000_000.0,
            "prime ST CA119 in strong-league context valued at {} — should land in 6–10M band",
            value
        );
        assert!(
            value >= 4_000_000.0,
            "prime ST CA119 in strong-league context valued at {} — too low, formula over-corrected",
            value
        );
    }

    #[test]
    fn league_strength_amplifies_performance_value() {
        // Same prolific scoring season. The market should pay more for
        // those goals in a top league than in a weaker one. Compares
        // performance-driven uplift (deviation from neutral 1.0)
        // alone — league_club_factor is held constant by passing the
        // same blended `club_reputation` in both calls.
        let now = d(2025);
        let mut player = make_valuation_player(now, 120, 125, 27, PlayerPositionType::Striker);
        // 30 goals / 30 games with a strong rating — exactly the
        // scenario that should price up in a strong league.
        player.statistics.played = 30;
        player.statistics.goals = 18;
        player.statistics.assists = 4;
        player.statistics.average_rating = 7.6;

        let strong = PlayerValueCalculator::calculate(&player, now, 1.0, 9000, 7000);
        let weak = PlayerValueCalculator::calculate(&player, now, 1.0, 2000, 7000);

        assert!(
            strong > weak,
            "strong-league value {} should exceed weak-league {} for the same scorer",
            strong,
            weak
        );
    }

    #[test]
    fn squad_role_factor_orders_statuses_correctly() {
        // Pure unit test of the role factor — KeyPlayer > Regular >
        // Rotation > Backup > NotNeeded. Pinning calibration so the
        // ordering can't silently invert.
        use PlayerSquadStatus::*;
        let now = d(2025);
        let mut p = make_valuation_player(now, 120, 125, 26, PlayerPositionType::MidfielderCenter);

        let with_status = |status: PlayerSquadStatus, p: &mut Player| {
            if let Some(c) = p.contract.as_mut() {
                c.squad_status = status;
            }
            PlayerValueCalculator::determine_squad_role_factor(p)
        };

        assert!(with_status(KeyPlayer, &mut p) > with_status(FirstTeamRegular, &mut p));
        assert!(
            with_status(FirstTeamRegular, &mut p) > with_status(FirstTeamSquadRotation, &mut p)
        );
        assert!(
            with_status(FirstTeamSquadRotation, &mut p) > with_status(MainBackupPlayer, &mut p)
        );
        assert!(with_status(MainBackupPlayer, &mut p) > with_status(NotNeeded, &mut p));
    }
}
