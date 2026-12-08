use crate::I18n;
use chrono::NaiveDate;
use core::club::board::mandate::ProspectObjective;
use core::club::finance::DevelopmentHolding;
use core::{Club, Player, SimulatorData, TeamType};
use std::cmp::Reverse;

pub(super) struct DevelopmentCareer {
    pub date: NaiveDate,
    pub owner: String,
    pub objective: &'static str,
    pub facts: Vec<String>,
    pub accounts: [DevelopmentAccount; 2],
    pub outcome: Option<String>,
}

pub struct DevelopmentAccount {
    pub title: &'static str,
    pub entries: Vec<(&'static str, Option<i64>)>,
}

impl DevelopmentCareer {
    pub(super) fn for_player(data: &SimulatorData, player: &Player, i18n: &I18n) -> Vec<Self> {
        let mut rows = Vec::new();
        for club in data
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| &c.clubs)
        {
            let Some(spells) = club.finance.development.players.get(&player.id) else {
                continue;
            };
            for holding in spells {
                let Some(objective) = holding.original.development_objective() else {
                    continue;
                };
                let mut facts = Self::intent(data, holding, i18n);
                facts.extend(Self::placements(data, club, holding, player, i18n));
                for review in &holding.returns {
                    facts.push(
                        i18n.t("development_return_decision")
                            .replace("{date}", &review.day.to_string())
                            .replace("{stage}", i18n.t(review.stage.as_i18n_key()))
                            .replace("{share}", &(100.0 * review.home_share).round().to_string()),
                    );
                }
                rows.push(Self {
                    date: holding.acquired,
                    owner: club.name.clone(),
                    objective: match objective {
                        ProspectObjective::FirstTeam => "development_future_first_team",
                        ProspectObjective::Resale => "development_future_sale",
                    },
                    facts,
                    accounts: Self::accounts(holding),
                    outcome: Self::outcome(holding, i18n),
                });
            }
        }
        rows.sort_by_key(|s| Reverse(s.date));
        rows
    }

    fn intent(data: &SimulatorData, holding: &DevelopmentHolding, i18n: &I18n) -> Vec<String> {
        let Some(a) = holding.original.prospect_appraisal else {
            return Vec::new();
        };
        let mut facts = vec![
            i18n.t("development_signing_forecast")
                .replace("{date}", &a.review_on.to_string())
                .replace("{share}", &(a.home_share * 100.0).round().to_string())
                .replace("{cost}", &format!("$ {:.0}", a.expected_cost))
                .replace("{receipts}", &format!("$ {:.0}", a.expected_receipts)),
        ];
        for destination in a.destinations.iter().flatten() {
            if let Some(club) = data.club(destination.club) {
                facts.push(
                    i18n.t("development_possible_borrower")
                        .replace("{club}", &club.name)
                        .replace(
                            "{share}",
                            &(destination.projected_share * 100.0).round().to_string(),
                        ),
                );
            }
        }
        facts
    }

    fn placements(
        data: &SimulatorData,
        club: &Club,
        holding: &DevelopmentHolding,
        player: &Player,
        i18n: &I18n,
    ) -> Vec<String> {
        let mut facts = Vec::new();
        let in_spell = |day: NaiveDate| {
            day >= holding.acquired
                && holding
                    .sold
                    .or(holding.released)
                    .is_none_or(|end| day <= end)
        };
        for loan in &player.statistics_history.completed_loans {
            if loan.parent_club_id != club.id || !in_spell(loan.ended) {
                continue;
            }
            let name = data
                .club(loan.borrower_club_id)
                .map_or_else(|| format!("#{}", loan.borrower_club_id), |c| c.name.clone());
            let mut evidence = i18n
                .t("development_loan_review")
                .replace("{club}", &name)
                .replace("{date}", &loan.ended.to_string())
                .replace("{eligible}", &loan.spell.eligible_fixtures.to_string())
                .replace("{starts}", &loan.spell.starts.to_string())
                .replace("{minutes}", &loan.spell.minutes.to_string());
            if let Some(share) = loan.promised_share {
                evidence.push_str(" · ");
                evidence.push_str(
                    &i18n
                        .t("development_agreed_share")
                        .replace("{share}", &(100.0 * share).round().to_string()),
                );
            }
            facts.push(evidence);
            let mut at_home = player.career_appearance_evidence().filter(|a| {
                !a.is_loan
                    && a.context.team_type == Some(TeamType::Main)
                    && a.context.club_id == Some(club.id)
                    && a.context.date.is_some_and(|date| {
                        date >= loan.ended
                            && in_spell(date)
                            && !player
                                .statistics_history
                                .completed_loans
                                .iter()
                                .any(|next| {
                                    next.parent_club_id == club.id
                                        && next.started.is_some_and(|start| {
                                            start >= loan.ended && start <= date
                                        })
                                })
                    })
            });
            if let Some(first) = at_home.next() {
                let mut minutes = first.minutes;
                let mut debut = first.context.date.unwrap_or(loan.ended);
                for appearance in at_home {
                    minutes = minutes
                        .zip(appearance.minutes)
                        .map(|(m, n)| m.saturating_add(n));
                    if let Some(date) = appearance.context.date {
                        debut = debut.min(date);
                    }
                }
                let mut line = i18n
                    .t("development_return_appearance")
                    .replace("{date}", &debut.to_string());
                if let Some(n) = minutes {
                    line.push_str(" · ");
                    line.push_str(&i18n.t("appearance_minutes").replace("{n}", &n.to_string()));
                }
                facts.push(line);
            }
        }
        if let Some(loan) = player.contract_loan.as_ref().filter(|l| {
            l.loan_from_club_id == Some(club.id)
                && holding.sold.is_none()
                && holding.released.is_none()
        }) && let Some(borrower) = loan.loan_to_club_id.and_then(|id| data.club(id))
        {
            let mut facts_row = format!(
                "{} · {} · {}",
                i18n.t("loan"),
                borrower.name,
                loan.expiration
            );
            if let Some(role) = &loan.loan_playing_time {
                facts_row.push_str(" · ");
                facts_row.push_str(
                    &i18n
                        .t("development_agreed_share")
                        .replace("{share}", &(role.share * 100.0).round().to_string()),
                );
            }
            facts.push(facts_row);
        }
        facts
    }

    fn accounts(h: &DevelopmentHolding) -> [DevelopmentAccount; 2] {
        [
            DevelopmentAccount {
                title: "development_paid",
                entries: vec![
                    ("development_transfer_fee", h.acquisition),
                    ("development_wages", Some(h.wages)),
                    ("development_agent_fee", Some(h.agent)),
                    ("bonus_signing", Some(h.signing_bonus)),
                    ("development_sell_on_paid", Some(h.sell_on_paid)),
                ],
            },
            DevelopmentAccount {
                title: "development_received",
                entries: vec![
                    ("development_loan_fees", Some(h.loan_fees)),
                    ("development_sale_proceeds", Some(h.sale_receipts)),
                    ("development_sell_on_received", Some(h.sell_on_received)),
                ],
            },
        ]
    }

    fn outcome(h: &DevelopmentHolding, i18n: &I18n) -> Option<String> {
        let date = h.sold.or(h.released)?;
        let key = if h.sold.is_some() {
            "development_sold_net"
        } else {
            "development_release_net"
        };
        let net = h
            .realised_net()
            .map_or_else(|| i18n.t("unknown").to_owned(), |v| format!("$ {v}"));
        Some(
            i18n.t(key)
                .replace("{date}", &date.to_string())
                .replace("{net}", &net),
        )
    }
}
