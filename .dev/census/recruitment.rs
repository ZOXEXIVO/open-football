use super::PathwayCensus;
use chrono::NaiveDate;
use core::club::finance::DevelopmentHolding;
use core::{Club, Player, SimulatorData, TeamType};
use std::collections::{BTreeSet, HashMap};

impl PathwayCensus {
    /// Immutable club files and actual owner accounts can still be reconciled after a sale or release.
    pub fn report_recruitment(data: &SimulatorData) {
        let countries: HashMap<_, _> = data
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| c.clubs.iter().map(|club| (club.id, c.id)))
            .collect();
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            for club in &country.clubs {
                Self::report_interest(club, country.id, &countries);
                Self::report_owners(data, club);
            }
        }
    }

    fn report_interest(club: &Club, country_id: u32, countries: &HashMap<u32, u32>) {
        let mut files: Vec<_> = club.transfer_plan.appearance_interest.iter().collect();
        files.sort_unstable_by_key(|(id, _)| **id);
        for (id, rows) in files {
            for r in rows {
                let example = &r.evidence.example;
                let ctx = &example.context;
                let origin = ctx.club_id.and_then(|id| countries.get(&id));
                let reach =
                    origin.map_or(
                        "unknown",
                        |&id| {
                            if id == country_id { "home" } else { "foreign" }
                        },
                    );
                println!(
                    "appearance_interest player={id} observer={} country={} reach={reach} stage={:?} day={} club={:?} competition={:?} tournament={} round={:?} apps={} minutes={:?} fixture={:?}",
                    club.id,
                    country_id,
                    r.stage,
                    r.decided_on,
                    ctx.club_id,
                    ctx.competition,
                    ctx.competition_slug,
                    ctx.round,
                    r.evidence.side_total.appearances,
                    r.evidence.side_total.minutes,
                    ctx.fixture_id
                );
            }
        }
    }

    fn report_owners(data: &SimulatorData, club: &Club) {
        let mut owners: Vec<_> = club.finance.development.players.iter().collect();
        owners.sort_unstable_by_key(|(id, _)| **id);
        for (id, spells) in owners {
            for h in spells {
                Self::report_holding(*id, club.id, h);
                if let Some(player) = data
                    .player(*id)
                    .or_else(|| data.free_agents.find(*id))
                    .or_else(|| data.retired_player(*id))
                {
                    let end = h.sold.or(h.released).unwrap_or(data.date.date());
                    Self::report_player(player, club.id, h, end);
                }
                for review in &h.returns {
                    println!(
                        "development_return player={id} owner={} borrower={} date={} stage={:?} home_share={:.2} outside={:?} filled={:?} bid={:?}",
                        club.id,
                        review.borrower,
                        review.day,
                        review.stage,
                        review.home_share,
                        review.outside_target,
                        review.covered_request,
                        review.bid
                    );
                }
            }
        }
    }

    fn report_holding(id: u32, owner: u32, h: &DevelopmentHolding) {
        println!(
            "development_cash player={id} owner={} signed={} purpose={:?} acquisition={:?} wage={} agent={} bonus={} loan_fees={} sale={} sellon_in={} sellon_out={} sold={:?} released={:?} net={:?}",
            owner,
            h.acquired,
            h.original.development_objective(),
            h.acquisition,
            h.wages,
            h.agent,
            h.signing_bonus,
            h.loan_fees,
            h.sale_receipts,
            h.sell_on_received,
            h.sell_on_paid,
            h.sold,
            h.released,
            h.realised_net()
        );
        if let Some(a) = h.original.prospect_appraisal {
            println!(
                "development_forecast player={id} owner={} signed={} home_share={:.2} destinations={:?} first_cost={:.0} resale={:.0} review={}",
                owner,
                h.acquired,
                a.home_share,
                a.destinations.map(|d| d.map(|p| p.club)),
                a.expected_cost,
                a.expected_receipts,
                a.review_on
            );
        }
    }

    fn report_player(player: &Player, owner: u32, h: &DevelopmentHolding, end: NaiveDate) {
        let id = player.id;
        for club_id in std::iter::once(owner)
            .chain(h.returns.iter().map(|r| r.borrower))
            .collect::<BTreeSet<_>>()
        {
            if let Some(match_row) = player
                .career_appearance_evidence()
                .filter(|a| {
                    a.context.club_id == Some(club_id)
                        && a.context.fixture_id.is_some()
                        && a.context.team_type == Some(TeamType::Main)
                        && a.context
                            .date
                            .is_some_and(|on| on >= h.acquired && on <= end)
                })
                .min_by_key(|a| a.context.date)
            {
                println!(
                    "development_match player={id} owner={} signed={} fielding={} day={:?} fixture={:?} competition={} starts={:?} minutes={:?}",
                    owner,
                    h.acquired,
                    club_id,
                    match_row.context.date,
                    match_row.context.fixture_id,
                    match_row.context.competition_slug,
                    match_row.starts,
                    match_row.minutes
                );
            }
        }
        for r in player
            .decision_history
            .recruitment_pledges
            .iter()
            .filter(|r| r.signed_on >= h.acquired && r.signed_on <= end)
        {
            if let Some(block) = r.pitch.coaching {
                println!(
                    "development_coaching player={id} owner={} signed={} manager={} club={} focus={:?} due={} attended={} eligible={} target={} review={:?}",
                    owner,
                    h.acquired,
                    r.pitch.manager_id,
                    r.pitch.club_id,
                    block.focus,
                    block.review_on,
                    r.coaching_days,
                    r.eligible_coaching_days,
                    block.days,
                    r.coaching_review
                );
            }
        }
        for loan in player
            .statistics_history
            .completed_loans
            .iter()
            .filter(|l| {
                l.parent_club_id == owner
                    && l.started.is_some_and(|on| on >= h.acquired && on <= end)
            })
        {
            println!(
                "development_loan player={id} owner={} signed={} borrower={} start={:?} ended={} promised_share={:?} eligible={} starts={} minutes={} verdict={:?} settling={:?}",
                owner,
                h.acquired,
                loan.borrower_club_id,
                loan.started,
                loan.ended,
                loan.promised_share,
                loan.spell.eligible_fixtures,
                loan.spell.starts,
                loan.spell.minutes,
                loan.spell.verdict,
                loan.settling
            );
        }
    }
}
