//! Where the appraisal's two inputs come from.
//!
//! [`crate::transfers::gate::appraisal`] is deliberately world-free — it reasons over a
//! flat [`OfferView`] and a flat [`PlayerStance`] so every row of the
//! calibration tables is a unit test against a plain struct. This module
//! is the other half: the two builders that walk the simulator once and
//! fill those structs in.
//!
//! The split matters most across a border. A domestic negotiation can
//! rebuild the stance live at every round; a cross-border one cannot —
//! the player, his club, his depth chart and his mind all live in another
//! country's borrow by the time personal terms resolve. So the stance is
//! **staged at negotiation creation**, when the seller's country is still
//! in scope, and rides on the negotiation exactly as
//! `foreign_seller_importance` and `foreign_seller_finances` already do.
//! One builder, two call sites, no second model.

use super::options::PlayerOptions;
use crate::club::player::calculators::{ContractValuation, ValuationContext};
use crate::club::player::contract::agent::PlayerAgent;
use crate::club::player::happiness::processing::PlayingTimeFrustrationConfig;
use crate::club::player::language::{Language, LanguageProfile};
use crate::club::player::mind::{MindClock, MindSituation};
use crate::club::player::statistics::StuckCareerScan;
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::ScoutingRegion;
use crate::transfers::deal::offer::{PersonalTermsOffer, PromisedSquadStatus};
use crate::transfers::gate::appraisal::{OfferKind, OfferView, PlayerStance};
use crate::transfers::market::TransferListingOrigin;
use crate::transfers::pipeline::PlayerSummary;
use crate::transfers::{MarketAffinity, MarketMap};
use crate::{Club, Country, HappinessEventType, Player, PlayerSquadStatus, PlayerStatusType, Team};
use chrono::NaiveDate;

/// Everything the stance builder needs that it cannot read off the player.
///
/// Assembled by the caller that already holds the two clubs — the
/// domestic resolver, or the cross-border creation pass.
pub struct StanceInputs<'a> {
    pub player: &'a Player,
    /// The country the player currently plays in.
    pub seller_country: &'a Country,
    pub seller_club: &'a Club,
    /// Who is asking. Used for his memory of them and for the boyhood-club
    /// read; the rest of the buyer's side is on the [`OfferView`].
    pub buyer_club_id: u32,
    /// Buyer club reputation minus seller club reputation, 0..1 scale —
    /// the only thing the agent's lean reads.
    pub rep_diff: f32,
    /// What he is to his current club, 0..1. The ONE importance formula
    /// (`TransferPlausibilityEvaluator::player_importance`), passed in so
    /// the domestic and foreign paths cannot drift apart on it.
    pub importance: f32,
    /// His club has genuinely advertised him — a seller-listed row, not a
    /// synthetic stub backing somebody's cold call.
    pub listed_by_club: bool,
    /// Any real availability signal at all (`Lst`/`Loa`/`Req`/`Unh`,
    /// `NotNeeded`, a seller listing).
    pub available: bool,
    /// Months until his nation's next tournament, `u8::MAX` for none.
    pub months_to_tournament: u8,
    pub date: NaiveDate,
}

/// What the market can honestly see about a player being gettable, TYPE-
/// MATCHED to the deal on the table.
///
/// There were three definitions of "listed". The domestic resolver read
/// the listing's origin and matched permanent-vs-loan; the foreign
/// permanent path read `Lst || Loa` for the advert and
/// `Lst || Loa || Req || Unh || NotNeeded` for the signal. So a
/// LOAN-listed player collected the "his club is advertising him" push
/// toward a PERMANENT move abroad and not toward the same move at home.
///
/// One reading, one place. A permanent advert supports a permanent
/// approach and a loan advert supports a loan; everything else — a
/// request, unhappiness, a squad status of `NotNeeded` — is a signal
/// about the man rather than about the deal, and counts either way.
#[derive(Debug, Clone, Copy, Default)]
pub struct AvailabilityView {
    /// Any real signal at all: an advert for THIS kind of deal, a formal
    /// request, unhappiness, or a club that has written him off.
    pub available_soft: bool,
    /// His club has genuinely advertised him for this kind of deal — not
    /// a synthetic listing created to back somebody's cold call.
    pub listed_by_club: bool,
    pub requested: bool,
    pub unhappy: bool,
}

impl AvailabilityView {
    /// Read a player. `listing_origin` is the origin of the listing the
    /// negotiation is bound to, when there is one; `None` on a path that
    /// has no listing in scope.
    pub fn read(
        player: &Player,
        is_loan: bool,
        listing_origin: Option<TransferListingOrigin>,
    ) -> Self {
        let advertised_permanent = player.statuses.has(PlayerStatusType::Lst)
            || matches!(
                listing_origin,
                Some(TransferListingOrigin::SellerListed)
                    | Some(TransferListingOrigin::PlayerAsked)
                    | Some(TransferListingOrigin::EndOfContract)
            );
        let advertised_loan = player.statuses.has(PlayerStatusType::Loa)
            || matches!(listing_origin, Some(TransferListingOrigin::LoanOutListed));
        let requested = player.statuses.has(PlayerStatusType::Req);
        // The row he asked for is not the club selling him. His request
        // already says he wants to go; counting it again as the club's wish
        // pushed a man twice toward any offer at all.
        let asked_for_it = matches!(listing_origin, Some(TransferListingOrigin::PlayerAsked))
            || (listing_origin.is_none() && requested);
        let listed_by_club = if is_loan {
            advertised_loan
        } else {
            advertised_permanent && !asked_for_it
        };
        let unhappy = player.statuses.has(PlayerStatusType::Unh);
        let not_needed = player
            .contract
            .as_ref()
            .is_some_and(|c| matches!(c.squad_status, PlayerSquadStatus::NotNeeded));
        AvailabilityView {
            available_soft: listed_by_club || requested || unhappy || not_needed,
            listed_by_club,
            requested,
            unhappy,
        }
    }
}

/// Builds the player's side of the appraisal.
pub struct PlayerStanceBuilder;

impl PlayerStanceBuilder {
    /// Days of a `WantsReturnHome` mood that still count as current. The
    /// mood fires on a 60-day cooldown, so three windows is a man who has
    /// been saying it all season rather than one bad month.
    const HOME_MOOD_WINDOW: u16 = 180;

    pub fn build(inputs: &StanceInputs<'_>) -> PlayerStance {
        let player = inputs.player;
        let date = inputs.date;
        let country = inputs.seller_country;

        // The mind's own weekly picture, rebuilt from the same builder the
        // faculties read — never a second copy that can drift. Cheap: it is
        // fields, not scans.
        let mut situation = player.mind_situation(date, country.id, &country.code);
        situation.months_to_tournament = inputs.months_to_tournament;

        let seller_rep_score = inputs
            .seller_club
            .teams
            .main()
            .map(|t| t.reputation.overall_score())
            .unwrap_or(0.3);
        let seller_league_rep = country
            .club_league(inputs.seller_club.id)
            .map(|league| league.reputation)
            .unwrap_or(0);

        let current_wage = player.contract.as_ref().map(|c| c.salary).unwrap_or(0);
        // What a man of his standing is worth at the level he is playing
        // at now. Paired with what he is actually paid, this is what turns
        // "a 50 % cut" into "back to fair value" for the legacy earner and
        // into "a raise" for the underpaid starter.
        let fair_wage_at_current = ContractValuation::from_performance(
            player,
            &ValuationContext {
                age: situation.age,
                club_reputation_score: seller_rep_score,
                league_reputation: seller_league_rep,
                squad_status: player
                    .contract
                    .as_ref()
                    .map(|c| c.squad_status.clone())
                    .unwrap_or(PlayerSquadStatus::FirstTeamRegular),
                current_salary: current_wage,
                months_remaining: player
                    .contract
                    .as_ref()
                    .map(|c| ((c.expiration - date).num_days() / 30) as i32)
                    .unwrap_or(0),
                has_market_interest: inputs.available,
            },
            AbilityEstimator::level_on(player, date),
        )
        .expected_wage;

        let tenure_days = StuckCareerScan::club_tenure_days(player, date)
            .unwrap_or(i64::from(u16::MAX))
            .clamp(0, i64::from(u16::MAX)) as u16;

        let mind_ctx = player.mind_context(date, Some(inputs.seller_club.id));
        let options = PlayerOptions::read(country, inputs.seller_club, player, date, true);
        let market_resignation =
            options.pressure(player.market_resignation(date), inputs.buyer_club_id);

        let stance = PlayerStance {
            options,
            current_wage: current_wage as f64,
            fair_wage_at_current: fair_wage_at_current as f64,
            market_resignation,
            importance: inputs.importance,
            big_stage_inclination: player.big_stage_inclination,
            nationality_country_id: player.country_id,
            nationality_region: player.home_region(),
            available_soft: inputs.available,
            unhappy: player.statuses.has(PlayerStatusType::Unh),
            requested: player.statuses.has(PlayerStatusType::Req),
            asks_for_a_bigger_stage: player.asks_only_for_a_bigger_stage(),
            listed_by_club: inputs.listed_by_club,
            at_favourite_club: player.favorite_clubs.contains(&inputs.seller_club.id),
            borrower_role_trust: player.borrower_role_trust(inputs.buyer_club_id, date),
            previous_loan_adjustment: player.previous_loan_adjustment(inputs.buyer_club_id, date),
            buyer_sentiment: player
                .mind
                .club_sentiment(inputs.buyer_club_id, &mind_ctx)
                .clamp(-1.0, 1.0),
            buyer_is_favourite: player.favorite_clubs.contains(&inputs.buyer_club_id),
            language_profile: player.language_profile(),
            seller_continent_id: country.continent_id,
            seller_country_id: country.id,
            seller_region: ScoutingRegion::from_country(country.continent_id, &country.code),
            level_floor: player.level_floor_at_pressure(
                date,
                seller_league_rep,
                market_resignation,
            ),
            club_standing: seller_rep_score,
            ..PlayerStance::neutral()
        };

        let mut stance = stance.with_situation(&situation);
        // The player's feelings about his role stay personal. Compare the
        // proposed job against the senior football he could actually lose.
        stance.starter_ratio = options.home;
        stance
            .with_mind(
                &player.mind,
                Self::home_mood_desire(player, &situation),
                MindClock::day(date),
            )
            .with_agent(&PlayerAgent::for_player(player), inputs.rep_diff)
            // `club_tenure_days` is the honest anchor for a stay — a loan
            // return re-stamps `last_transfer_date`, which would otherwise
            // read a five-year servant as a brand-new signing twice a year
            // (memory `loan_pipeline`).
            .with_tenure(tenure_days)
    }

    /// The player's side, from a market summary alone.
    ///
    /// The cross-border LOAN market never holds the player — it works off
    /// the world pool the way a scouting network does — so this is the
    /// stance a borrowing club can honestly build about a man it has only
    /// read about. Everything it cannot know stays at its no-view default,
    /// and on a loan that costs almost nothing: money and sport are halved
    /// anyway, and what actually decides the answer is the shirt, the
    /// push, and whether he is being asked to go home.
    ///
    /// `importance` is the ONE importance formula, passed in from the
    /// staged plausibility read the loan scan already runs.
    ///
    /// # What still differs from the live builder
    ///
    /// Everything a market summary cannot carry stays at its no-view
    /// default, and the residual list is short and deliberate:
    ///
    /// | axis | live | from a summary |
    /// |---|---|---|
    /// | `nt_stake` | tournament clock × standing | 0 — a borrower abroad does not know his federation's calendar |
    /// | `agent_bias` | [`PlayerAgent`] on this move | 0 — the agent is not on the pool |
    /// | `buyer_sentiment` | his memory of the buying club | 0 |
    /// | `at_favourite_club` / `buyer_is_favourite` | his own list | false |
    /// | `secure_future_pressure` | the mind's `SecureMyFuture` | 0 |
    /// | `playing_time_gap` | `starter − standing_expectation` (wage-aware) | `starter − expected_start_share` (role only) |
    ///
    /// Everything else — money, personality, the shirt, the push, the
    /// stay, where he is from — now travels, so a loyalty-18 boyhood-club
    /// Brazilian reads the same abroad as at home.
    pub fn from_summary(
        summary: &PlayerSummary,
        importance: f32,
        seller_region: ScoutingRegion,
    ) -> PlayerStance {
        Self::for_buyer(summary, importance, seller_region, 0)
    }

    pub(crate) fn for_buyer(
        summary: &PlayerSummary,
        importance: f32,
        seller_region: ScoutingRegion,
        buyer: u32,
    ) -> PlayerStance {
        let pressure = summary
            .options
            .pressure(summary.seller_ctx.market_resignation, buyer);
        PlayerStance {
            options: summary.options,
            // His own three drives, not a stand-in. `determination` was
            // standing in for ambition and loyalty/adaptability sat at the
            // neutral 0.5, so the same man read differently across a
            // border.
            ambition_drive: (summary.ambition as f32 / 20.0).clamp(0.0, 1.0),
            loyalty_drive: (summary.loyalty as f32 / 20.0).clamp(0.0, 1.0),
            adaptability_drive: (summary.adaptability as f32 / 20.0).clamp(0.0, 1.0),
            big_stage_inclination: summary.seller_ctx.big_stage_inclination,
            importance,
            own_level: summary.observable_level,
            position_group: summary.position_group,
            starter_ratio: summary
                .options
                .known
                .map_or(summary.starter_share, |_| summary.options.home),
            // Against what his ROLE implies, the way the live builder's
            // `MindSituation::playing_time_gap` does — not against a flat
            // half, which read every rotation player as a man being
            // frozen out.
            playing_time_gap: (summary.starter_share
                - PlayingTimeFrustrationConfig::expected_start_share(Some(
                    &summary.seller_ctx.squad_status,
                )))
            .clamp(-1.0, 1.0),
            market_resignation: pressure,
            nationality_country_id: summary.nationality_country_id,
            nationality_region: summary.nationality_region,
            days_at_club: summary.tenure_days,
            return_home_desire: summary.return_home_desire,
            available_soft: summary.is_listed || summary.is_loan_listed,
            unhappy: summary.seller_ctx.is_unhappy,
            requested: summary.seller_ctx.is_transfer_requested,
            asks_for_a_bigger_stage: summary.asks_for_a_bigger_stage,
            listed_by_club: summary.is_loan_listed,
            // The mind's own restlessness, carried on the summary — the
            // posting is the club's decision and is already read through
            // `home_return_wanted` on the home axis, so it is not a second
            // channel into the push. A posted man usually has the want as
            // well; taking the MAX keeps the two from counting twice.
            leave_pressure: summary
                .leave_pressure
                .max(if summary.home_return_wanted { 0.6 } else { 0.0 })
                .clamp(0.0, 1.0),
            stay_pressure: summary.stay_pressure.clamp(0.0, 1.0),
            // The arc he is living out, staged on the summary — a
            // borrowing country cannot reach his mind any more than it
            // can reach his club's depth chart.
            plan: summary.career_plan,
            language_profile: summary.language_profile,
            buyer_is_favourite: false,
            buyer_sentiment: 0.0,
            ambitions: Default::default(),
            seller_continent_id: summary.continent_id,
            seller_country_id: summary.country_id,
            seller_region,
            level_floor: summary.options.floor(
                summary.level_floor,
                summary.seller_ctx.market_resignation,
                buyer,
            ),
            anchors: summary.anchors,
            club_standing: summary.seller_ctx.club_reputation_score,
            ..PlayerStance::on_contract(
                summary.age,
                summary.contract_months_remaining,
                summary.salary,
            )
        }
    }

    /// How badly he wants to go home, from the channels the mind does NOT
    /// own: the legacy `WantsReturnHome` mood and raw cultural isolation.
    ///
    /// Taken as the floor under the mind's own `GoHome` pressure rather
    /// than added to it, so a player who is homesick in both models is not
    /// counted twice (Part VIII, "double-counting push").
    pub fn home_mood_desire(player: &Player, situation: &MindSituation) -> f32 {
        let recent = player
            .happiness
            .recent_events
            .iter()
            .filter(|e| {
                e.event_type == HappinessEventType::WantsReturnHome
                    && e.days_ago <= Self::HOME_MOOD_WINDOW
            })
            .map(|e| {
                // Fades over the window rather than switching off at its
                // edge — a mood from last week is louder than one from
                // five months ago.
                1.0 - (e.days_ago as f32 / Self::HOME_MOOD_WINDOW as f32).clamp(0.0, 1.0)
            })
            .fold(0.0_f32, f32::max);
        let isolation = if situation.is_culturally_isolated() {
            0.45
        } else if situation.is_abroad && !situation.speaks_local_language {
            0.25
        } else {
            0.0
        };
        recent.max(isolation).clamp(0.0, 1.0)
    }
}

/// Builds the buyer's side of the appraisal.
pub struct OfferViewBuilder;

impl OfferViewBuilder {
    /// Terms the player can compare with other live offers for the same registration.
    pub(crate) fn apply_terms(
        offer: &mut OfferView,
        country: &Country,
        player: u32,
        terms: Option<&PersonalTermsOffer>,
        stance: &PlayerStance,
        map: &MarketMap,
    ) {
        if let Some(terms) = terms {
            Self::football(offer, terms, stance);
        }
        let team = country
            .clubs
            .iter()
            .find(|c| c.id == offer.buyer_club_id)
            .and_then(|c| c.teams.main());
        if let Some(team) = team {
            let coach = team.staffs.head_coach();
            if let Some(record) = coach.dossiers.get(player).filter(|r| !r.open) {
                offer.reunion = record.reunion_stance();
            }
            offer.settling_support =
                Self::support_at(country, team, player, stance.language_profile, terms, map);
        }
        offer.contract_years = terms.and_then(|t| t.contract_years);
        offer.pitch = terms.and_then(|t| t.pitch);
        offer.alternative_share = stance
            .options
            .other(offer.buyer_club_id)
            .map(|job| job.expected());
    }

    /// A loan compares the borrower's offer with the parent coach's plan.
    /// On a purchase, the new parent may have its own development plan, or
    /// simply a reserved first-team role with no separate home estimate.
    fn football(offer: &mut OfferView, terms: &PersonalTermsOffer, stance: &PlayerStance) {
        let role = terms.playing_time.as_ref();
        let current = stance.starter_ratio;
        offer.projected_role = role.map(|r| r.position);
        if offer.kind.is_loan() {
            offer.projected_shares = role.map(|r| (r.share, terms.home_share.unwrap_or(current)));
        } else if let Some(back) = &terms.loan_back {
            offer.projected_role = Some(back.role.position);
            offer.projected_shares = Some((back.role.share, current));
        } else if let Some(home) = terms.home_share {
            let away = terms.possible_placement.map_or(home, |p| {
                let review = terms
                    .placement_review_on
                    .is_some_and(|date| date < p.through);
                home + (p.projected_share - home).max(0.0) * if review { 0.25 } else { 0.15 }
            });
            offer.projected_shares = Some((away, current));
        } else {
            offer.projected_shares = role.map(|r| (r.share, current));
        }
    }

    /// Only known colleagues, a language spoken in this squad, and a role he can cover
    /// can reduce the cost of settling. The player can read this across a national border.
    pub(crate) fn support_at(
        country: &Country,
        team: &Team,
        player: u32,
        language: LanguageProfile,
        terms: Option<&PersonalTermsOffer>,
        map: &MarketMap,
    ) -> f32 {
        let own_languages = language.conversational_mask;
        let mut spoken = 0u64;
        let mut friendship = 0.0_f32;
        for teammate in team.players.iter().filter(|p| p.id != player) {
            spoken |= LanguageProfile::from_languages(&teammate.languages).conversational_mask;
            if let Some(tie) = teammate.relations.get_player(player) {
                friendship = friendship.max((tie.friendship / 100.0).clamp(0.0, 1.0));
            }
        }
        // Staff have a home country recorded. Use its known working languages in the same
        // way as a player's nationality language baseline when no staff language history exists.
        let coach = team.staffs.head_coach();
        let native = map
            .facts(coach.country_id)
            .map(|facts| facts.code.as_str())
            .or_else(|| {
                (coach.country_id != 0 && coach.country_id == country.id)
                    .then_some(country.code.as_str())
            });
        let understands_coach =
            native.is_some_and(|code| Language::country_language_mask(code) & own_languages != 0);
        let communication = if own_languages == 0 || spoken == 0 {
            0.0
        } else if own_languages & spoken != 0 {
            0.04
        } else {
            -0.10
        };
        let tactical = terms
            .and_then(|t| t.arrival_assessment.zip(t.playing_time.as_ref()))
            .map_or(0.0, |(candidate, role)| {
                (candidate.roles.level(role.position) / 20.0 - 0.75) * 0.10
            });
        communication + friendship * 0.14 + tactical + if understands_coach { 0.05 } else { 0.0 }
    }

    /// The move as the buying club is putting it.
    ///
    /// Everything about the player comes off the STANCE, never off a
    /// `&Player` — the buyer's country cannot reach him on a cross-border
    /// deal, and a builder that needed him would have had to be written
    /// twice. `seller_region` / `seller_continent_id` come off the stance
    /// too, so the place term is priced against where he actually lives
    /// rather than where the negotiation happens to be resolved.
    pub fn build(
        kind: OfferKind,
        buyer_country: &Country,
        buyer_club_id: u32,
        stance: &PlayerStance,
        offered_wage: f64,
        promised_status: Option<PromisedSquadStatus>,
        sporting_drop: f32,
        // The buying club's reputation `overall_score`, 0..1 — the one
        // thing the offer needs about the buyer that its country cannot
        // supply, and what places the player in ITS bands.
        buyer_reputation: f32,
        market_map: &MarketMap,
    ) -> OfferView {
        let buyer_region =
            ScoutingRegion::from_country(buyer_country.continent_id, &buyer_country.code);
        let language_affinity = stance
            .language_profile
            .affinity_for(Language::country_language_mask(&buyer_country.code));
        let league_level = buyer_country
            .club_league(buyer_club_id)
            .map(|league| league.reputation)
            .unwrap_or(0);
        OfferView {
            kind,
            buyer_club_id,
            buyer_country_id: buyer_country.id,
            buyer_continent_id: buyer_country.continent_id,
            buyer_region,
            offered_wage,
            promised_status,
            projected_shares: None,
            available_from: None,
            loan: None,
            contract_years: None,
            projected_role: None,
            continental_entry: buyer_country
                .club(buyer_club_id)
                .and_then(|club| club.continental_squads.open_to_signing()),
            settling_support: 0.0,
            pitch: None,
            alternative_share: None,
            sporting_drop,
            league_level,
            prestige_drop: stance.seller_region.league_prestige() - buyer_region.league_prestige(),
            crosses_continent: stance.seller_continent_id != buyer_country.continent_id,
            language_affinity,
            // His own map of the place, not the buyer's map of him: where
            // his compatriots go, where a diaspora of his lives, and the
            // language he already has. A world with no geography loaded
            // reads every destination as familiar, which is what the model
            // did before the country cards existed.
            place_familiarity: if market_map.is_silent() {
                1.0
            } else {
                MarketAffinity::player_affinity(
                    market_map,
                    stance.nationality_country_id,
                    buyer_country.id,
                    language_affinity,
                )
            },
            is_favourite_club: stance.buyer_is_favourite,
            deadline_urgency: 0.0,
            release_clause_triggered: false,
            returning_to_seller: 0.0,
            reunion: 0.0,
            band_offered: stance.band_at(buyer_reputation),
            buyer_standing: buyer_reputation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PathwayStage;
    use crate::club::player::ability::position::PositionCoverage;
    use crate::club::player::language::LanguageProfile;
    use crate::club::player::mind::{
        AnchorView, CareerPlanView, CareerSummit, MindClock, MindSituation, PlayerMind,
    };
    use crate::club::player::transfer::LevelFloor;
    use crate::transfers::gate::appraisal::{AppraisalConfig, PlayerOfferAppraisal};
    use crate::transfers::pipeline::SellerPlausibilityContext;
    use crate::transfers::squad::standing::CareerRecordSnapshot;
    use crate::transfers::view::player::PlayerSummaryBuilder;
    use crate::{PlayerFieldPositionGroup, PlayerPositionType, PlayerPreferredFoot, RoleLevels};

    #[test]
    fn a_fee_agreement_is_not_a_competing_job_for_the_same_buyer() {
        use crate::club::player::mind::access::{Blockage, CareerAccess};
        use crate::shared::{Currency, CurrencyValue};
        use crate::transfers::deal::{TransferNegotiation, TransferOffer};
        use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
        use chrono::Duration;

        let date = TestDate::today();
        let mut p = TestPlayer::new(1)
            .age(22)
            .contract_until(120_000, date + Duration::days(730))
            .build();
        let access = CareerAccess {
            club: 9,
            available: true,
            settled: true,
            cause: Some(Blockage::NoProgramme),
            fixtures: Some(0),
            senior_fixture: true,
            ..Default::default()
        };
        for week in (0..=52).rev() {
            p.mind
                .career
                .history
                .observe(9, date - Duration::weeks(week), access);
        }
        let mut country = TestCountry::new(1)
            .league_reputation(8500)
            .clubs(vec![TestClub::new(9).players(vec![p.clone()]).build()])
            .build();
        let read = |country: &Country, p: &Player| {
            PlayerStanceBuilder::build(&StanceInputs {
                player: p,
                seller_country: country,
                seller_club: &country.clubs[0],
                buyer_club_id: 3,
                rep_diff: -0.3,
                importance: 0.1,
                listed_by_club: false,
                available: true,
                months_to_tournament: u8::MAX,
                date,
            })
        };
        let proposal = |buyer| {
            let fee = CurrencyValue {
                amount: 10_000.0,
                currency: Currency::Usd,
            };
            TransferNegotiation::new(
                buyer,
                1,
                0,
                9,
                buyer,
                TransferOffer::new(fee, buyer, date),
                date,
                0.7,
                0.4,
                22,
                0.6,
            )
        };
        let initial = read(&country, &p);
        assert!(initial.market_resignation > 0.0);
        assert_eq!(p.happiness.starter_ratio, 0.5);
        assert_eq!(initial.starter_ratio, 0.0);
        let mut untested = p.clone();
        untested.mind.career.history = Default::default();
        assert_eq!(read(&country, &untested).starter_ratio, 0.5);
        untested.happiness.appearances_tracked = MindSituation::TRACKED_APPS;
        untested.happiness.starter_ratio = 0.75;
        assert_eq!(read(&country, &untested).starter_ratio, 0.75);
        let other = TestClub::new(10).build();
        assert_eq!(untested.market_start_share(&other), 0.0);
        p.on_availability_interest(date);
        p.statuses.add(date, PlayerStatusType::Bid);
        let mut first = proposal(3);
        first.is_loan = true;
        first.advance_to_personal_terms(date);
        country.transfer_market.negotiations.insert(3, first);
        country.transfer_market.negotiations.insert(4, proposal(4));
        let sole = read(&country, &p);
        assert_eq!(sole.market_resignation, initial.market_resignation);
        assert_eq!(sole.level_floor, initial.level_floor);
        country
            .transfer_market
            .negotiations
            .get_mut(&4)
            .unwrap()
            .advance_to_personal_terms(date);
        assert_eq!(
            read(&country, &p).market_resignation,
            sole.market_resignation
        );
        let offer = &mut country
            .transfer_market
            .negotiations
            .get_mut(&4)
            .unwrap()
            .current_offer;
        use crate::PlayerSquadStatus;
        use crate::club::staff::coach::projection::BorrowerPlayingTime;
        offer.personal_terms = Some(PersonalTermsOffer {
            playing_time: Some(BorrowerPlayingTime {
                position: p.position(),
                position_slot: 0,
                share: 0.65,
                status: PlayerSquadStatus::FirstTeamRegular,
            }),
            annual_wage: Some(120_000),
            contract_years: Some(2),
            ..Default::default()
        });
        let rival = read(&country, &p);
        assert!(rival.market_resignation < sole.market_resignation);
        assert!(rival.level_floor.floor() > sole.level_floor.floor());
        country
            .transfer_market
            .negotiations
            .get_mut(&4)
            .unwrap()
            .reject();
        assert_eq!(
            read(&country, &p).market_resignation,
            sole.market_resignation
        );
    }

    #[test]
    fn a_reserved_role_survives_the_move_from_an_offer_to_the_players_decision() {
        use crate::PlayerSquadStatus;
        use crate::club::staff::coach::projection::BorrowerPlayingTime;
        let stance = PlayerStance {
            starter_ratio: 0.1,
            ..PlayerStance::neutral()
        };
        let mut terms = PersonalTermsOffer {
            playing_time: Some(BorrowerPlayingTime {
                position: PlayerPositionType::MidfielderLeft,
                position_slot: 0,
                share: 0.67,
                status: PlayerSquadStatus::FirstTeamRegular,
            }),
            ..Default::default()
        };
        let mut offer = OfferView {
            kind: OfferKind::Permanent,
            ..OfferView::neutral()
        };
        OfferViewBuilder::football(&mut offer, &terms, &stance);
        assert_eq!(
            offer.projected_role,
            Some(PlayerPositionType::MidfielderLeft)
        );
        assert_eq!(offer.projected_shares, Some((0.67, 0.1)));
        terms.home_share = Some(0.25);
        OfferViewBuilder::football(&mut offer, &terms, &stance);
        assert_eq!(offer.projected_shares, Some((0.25, 0.1)));
        offer.kind = OfferKind::Loan;
        OfferViewBuilder::football(&mut offer, &terms, &stance);
        assert_eq!(offer.projected_shares, Some((0.67, 0.25)));
        terms.playing_time = None;
        OfferViewBuilder::football(&mut offer, &terms, &stance);
        assert_eq!(offer.projected_shares, None);
        assert_eq!(offer.projected_role, None);
    }

    /// A market summary of a homesick loyal Brazilian at an English club:
    /// three starts in a season, a formed want, and the personality the
    /// live builder would read straight off the player.
    #[test]
    fn a_domestic_and_a_staged_stance_read_the_same_anchors() {
        let today = MindClock::day(chrono::NaiveDate::from_ymd_opt(2030, 6, 1).unwrap());
        let situation = MindSituation {
            age: 25,
            ambition: 18.0,
            own_level: 150,
            ceiling: 170,
            club_reputation: 0.6,
            ..MindSituation::neutral()
        };
        let mut mind = PlayerMind::new();
        mind.career.seed_anchors(
            &situation,
            7,
            Some(CareerSummit {
                league_reputation: 9_000,
                club_id: 7,
                club_standing: 0.6,
                reached_on: today,
                last_regular_on: today,
                level_then: 150,
            }),
            true,
            today,
        );

        let domestic = PlayerStance {
            age: 25,
            own_level: 150,
            ..PlayerStance::neutral()
        }
        .with_mind(&mind, 0.0, today);
        let summary = PlayerSummary {
            anchors: mind.career.anchor_view(today, 25, 150),
            ..brazilian_at_arsenal()
        };
        let staged =
            PlayerStanceBuilder::from_summary(&summary, 0.35, ScoutingRegion::WesternEurope);

        assert!(domestic.anchors.dream.is_some());
        assert_eq!(domestic.anchors.held_summit, 9_000);
        assert_eq!(domestic.anchors, staged.anchors);
        assert_eq!(
            staged.club_standing,
            summary.seller_ctx.club_reputation_score
        );
        assert_eq!(
            summary.level_floor.standing.min(9_000.0),
            staged.level_floor.standing.min(9_000.0)
        );
    }

    fn brazilian_at_arsenal() -> PlayerSummary {
        let mut s = PlayerSummary {
            loan_access: Default::default(),
            options: Default::default(),
            loan: None,
            listed_loan_fee: None,
            placement_contacts: None,
            experience: Default::default(),
            youth: None,
            placement: None,
            completed_loans: Vec::new(),
            player_id: 1,
            club_id: 100,
            preferred_foot: PlayerPreferredFoot::Right,
            country_id: 1,
            continent_id: 1,
            region: ScoutingRegion::WesternEurope,
            country_code: "GB".to_string(),
            nationality_country_id: 55,
            nationality_continent_id: Some(7),
            nationality_region: Some(ScoutingRegion::SouthAmerica),
            starter_share: 0.12,
            tenure_days: 400,
            return_home_desire: 0.7,
            home_return_wanted: true,
            ambition: 14,
            loyalty: 18,
            adaptability: 6,
            leave_pressure: 0.55,
            stay_pressure: 0.1,
            parent_loan: None,
            career_plan: CareerPlanView::none(),
            anchors: AnchorView::default(),
            asks_for_a_bigger_stage: false,
            parent_subsidy: 0.0,
            loan_support: Default::default(),
            registration: 0,
            player_name: "Test".to_string(),
            club_name: "Test Club".to_string(),
            position: PlayerPositionType::Striker,
            position_group: PlayerFieldPositionGroup::Forward,
            coverage: PositionCoverage::single(PlayerPositionType::Striker),
            role_levels: RoleLevels::natural(PlayerPositionType::Striker),
            age: 21,
            estimated_value: 8_000_000.0,
            is_listed: false,
            is_loan_listed: true,
            public_roles: None,
            skill_ability: 120,
            planned_share: None,
            observed_ceiling: 120,
            recent_growth: 0.0,
            observable_level: 120,
            pathway_stage: PathwayStage::Rotation,
            average_rating: 6.6,
            goals: 1,
            assists: 0,
            appearances: 8,
            negotiating_ambition: 12.0,
            current_reputation: 3000,
            home_reputation: 3000,
            world_reputation: 3000,
            country_reputation: 8000,
            club_world_reputation: 8000,
            club_best_in_group: 160,
            is_injured: false,
            contract_months_remaining: 36,
            salary: 900_000,
            language_profile: LanguageProfile::default(),
            international_apps: 0,
            career_record: CareerRecordSnapshot::default(),
            seller_ctx: SellerPlausibilityContext {
                club_reputation_score: 0.8,
                league_reputation: 8000,
                league_id: None,
                position_group_rank: 3,
                squad_status: PlayerSquadStatus::HotProspectForTheFuture,
                is_transfer_requested: false,
                is_unhappy: false,
                in_debt: false,
                days_on_market: 0,
                market_resignation: 0.0,
                club_matches_played: 30,
                big_stage_inclination: 0.3,
                is_marketed: false,
            },
            level_floor: LevelFloor::none(),
            asking_wage: 0.0,
            refusal_price: 0.0,
        };
        s.level_floor = PlayerSummaryBuilder::level_floor(&s);
        s
    }

    /// B5 — the same man, read live and read off a summary, has to agree.
    ///
    /// The eight axes the cross-border stance used to guess (ambition off
    /// `determination`, loyalty and adaptability at the neutral 0.5, the
    /// playing-time gap against a flat half, the push from the posting
    /// flag alone) made a loyalty-18 boyhood-club Brazilian read as a
    /// 0.125 attachment abroad against 0.35+ at home.
    #[test]
    fn a_stance_from_a_summary_agrees_with_the_live_one_on_a_loan() {
        let summary = brazilian_at_arsenal();
        let staged =
            PlayerStanceBuilder::from_summary(&summary, 0.35, ScoutingRegion::WesternEurope);

        // What the live builder would produce for the same player: the
        // drives off his attributes, the wants off his mind, the gap
        // against what his role implies.
        let live = PlayerStance {
            ambition_drive: 14.0 / 20.0,
            loyalty_drive: 18.0 / 20.0,
            adaptability_drive: 6.0 / 20.0,
            leave_pressure: 0.55,
            stay_pressure: 0.1,
            playing_time_gap: 0.12 - 0.10,
            ..staged
        };

        assert!((staged.loyalty_drive - live.loyalty_drive).abs() < 1e-6);
        assert!((staged.ambition_drive - live.ambition_drive).abs() < 1e-6);
        assert!((staged.adaptability_drive - live.adaptability_drive).abs() < 1e-6);
        assert!((staged.playing_time_gap - live.playing_time_gap).abs() < 0.02);

        let loan_home = OfferView {
            kind: OfferKind::Loan,
            offered_wage: PlayerOfferAppraisal::anchor(&staged),
            buyer_country_id: 55,
            buyer_region: ScoutingRegion::SouthAmerica,
            promised_status: Some(PromisedSquadStatus::FirstTeamRegular),
            crosses_continent: true,
            ..OfferView::neutral()
        };
        let cfg = AppraisalConfig::default();
        let a = PlayerOfferAppraisal::appraise(&staged, &loan_home, 0.0, &cfg);
        let b = PlayerOfferAppraisal::appraise(&live, &loan_home, 0.0, &cfg);
        assert!(
            (a.utility - b.utility).abs() < 0.05,
            "staged {:.3} vs live {:.3}",
            a.utility,
            b.utility
        );
        assert!(a.accepts(), "he goes home: {}", a.explain());
    }

    /// B14 — one reading of "listed", type-matched to the deal. A
    /// loan-listed man is advertised for a LOAN, not for a sale.
    #[test]
    fn a_listing_supports_the_kind_of_deal_it_advertises() {
        let cfg = AppraisalConfig::default();
        let _ = cfg;
        let summary = brazilian_at_arsenal();
        // The summary path reads the same rule.
        let stance =
            PlayerStanceBuilder::from_summary(&summary, 0.35, ScoutingRegion::WesternEurope);
        assert!(
            stance.listed_by_club,
            "he is loan-listed and this is a loan"
        );
    }
}
