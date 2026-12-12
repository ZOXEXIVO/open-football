use super::TransferLabels;
use crate::I18n;
use core::SimulatorData;
use core::transfers::deal::TransferNegotiation;
use core::transfers::deal::future::{LoanPurchase, PurchaseEnd, PurchaseState};
use core::utils::FormattingUtils;
use std::cmp::Reverse;

pub(super) struct PurchaseRow {
    pub route: String,
    pub stage: String,
    pub dates: String,
}
impl PurchaseRow {
    pub(super) fn for_player(data: &SimulatorData, id: u32, tr: &I18n) -> Vec<Self> {
        let mut talks: Vec<_> = data
            .post_loan_negotiations(id)
            .filter(|(n, p)| p.signed.is_some() || n.status.is_active())
            .collect();
        talks.sort_by_key(|(_, p)| (Reverse(p.signed), p.id));
        talks
            .into_iter()
            .filter_map(|(n, p)| Self::of(n, p, data, tr))
            .collect()
    }
    fn of(
        talk: &TransferNegotiation,
        sale: &LoanPurchase,
        data: &SimulatorData,
        tr: &I18n,
    ) -> Option<Self> {
        let seller = &data.club(talk.selling_club_id)?.name;
        let buyer = &data.club(talk.buying_club_id)?.name;
        let route = format!(
            "{} → {} · {}",
            seller,
            buyer,
            FormattingUtils::format_money(talk.current_offer.base_fee.amount)
        );
        let mut facts = Vec::new();
        if let Some(host) = data.club(sale.id.spell.borrower) {
            facts.push(format!("{} · {}", tr.t("loan"), host.name));
        }
        if let Some(day) = sale.signed {
            facts.push(format!(
                "{} {}",
                tr.t("monitoring_status_signed"),
                tr.format_date(day)
            ));
        }
        facts.push(
            tr.t("career_period")
                .replace("{start}", &tr.format_date(sale.earliest))
                .replace("{end}", &tr.format_date(sale.deadline)),
        );
        let stage = match sale.state {
            PurchaseState::Negotiating | PurchaseState::Cleared => {
                TransferLabels::negotiation_phase(&talk.phase)
            }
            PurchaseState::Conditional => "career_option",
            PurchaseState::Agreed => "career_after_loan",
            PurchaseState::Waiting { returned, .. } => {
                facts.push(
                    tr.t("career_returned")
                        .replace("{date}", &tr.format_date(returned)),
                );
                "career_waiting"
            }
            PurchaseState::Completed(day) => {
                facts.push(tr.format_date(day));
                "career_completed"
            }
            PurchaseState::Cancelled(day, reason) => {
                facts.push(tr.format_date(day));
                facts.push(tr.t(Self::reason(reason)).to_owned());
                "career_cancelled"
            }
        };
        Some(Self {
            route,
            stage: tr.t(stage).to_owned(),
            dates: facts.join(" · "),
        })
    }
    fn reason(reason: PurchaseEnd) -> &'static str {
        match reason {
            PurchaseEnd::OptionExercised => "career_exercised",
            PurchaseEnd::PriorCommitment | PurchaseEnd::OtherOffer => "career_other",
            PurchaseEnd::LoanChanged => "career_changed",
            PurchaseEnd::OwnerLostRights => "career_rights",
            PurchaseEnd::Retired => "career_retired",
            PurchaseEnd::Deadline => "career_expired",
            PurchaseEnd::RegistrationRefused => "career_refused",
        }
    }
    pub(super) fn fixture(
        data: &SimulatorData,
        player: u32,
        club: u32,
        scout: u32,
        tr: &I18n,
    ) -> Option<String> {
        let plan = &data.club(club)?.transfer_plan;
        let seen = plan
            .monitorings_for_player(player)
            .into_iter()
            .filter(|r| r.scout_staff_id == scout)
            .filter_map(|r| r.basis.as_ref())
            .filter(|b| b.attended)
            .filter_map(|b| b.evidence.as_ref())
            .map(|report| &report.example)
            .max_by_key(|row| row.context.date)?;
        let ctx = &seen.context;
        let opponent = data.team(ctx.opponent_team_id?)?;
        let date = tr.format_date(ctx.date?);
        if ctx.side.name.is_empty() || opponent.name.is_empty() {
            return None;
        }
        let mut text = format!("{} · {} – {}", date, ctx.side.name, opponent.name);
        if let Some(position) = seen.position {
            text.push_str(" · ");
            text.push_str(tr.t(position.as_i18n_key()));
        }
        Some(text)
    }
}
