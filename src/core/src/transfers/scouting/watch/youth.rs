use super::{
    BreakoutPerformanceSignal, Club, FileReading, MarketMap, MoveTerms, NaiveDate, PlayerSummary,
    PursuitAction, Suitor, TacticalDuty, TransferMovePlausibility,
};
use crate::transfers::gate::TransferPlausibilityReason as Reason;
use crate::transfers::pipeline::{ClubTransferPlan, TransferRequestStatus};
use crate::transfers::squad::youth::YouthRecruitment;

/// A private question about one job. The registration holder can change during observation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct YouthLead {
    pub owner: u32,
    pub duty: TacticalDuty,
    pub loan: bool,
    pub observed: NaiveDate,
}

impl YouthLead {
    pub(crate) fn qualifies(s: &PlayerSummary) -> bool {
        s.youth.as_ref().is_some_and(|y| {
            y.standout.is_some()
                || BreakoutPerformanceSignal::youth(y, s.age).is_breakout()
                || BreakoutPerformanceSignal::duty(y)
                    >= BreakoutPerformanceSignal::BREAKOUT_THRESHOLD
        })
    }

    fn opening(club: &Club, s: &PlayerSummary, date: NaiveDate) -> Option<(TacticalDuty, bool)> {
        let plan = &club.transfer_plan;
        if let Some(r) = plan.transfer_requests.iter().find(|r| {
            !matches!(
                r.status,
                TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
            ) && s.role_levels.can_play(r.position)
        }) {
            return Some((r.duty, r.youth_team().is_none()));
        }
        if let Some(slot) = plan.brief.as_ref().and_then(|b| {
            b.slots.iter().find(|slot| {
                s.role_levels.can_play(slot.position)
                    && (slot.age_band.0..=slot.age_band.1).contains(&s.age)
            })
        }) {
            return Some((TacticalDuty::for_shirt(slot.position, None), true));
        }
        let place = YouthRecruitment::at(club, date).place(s.position_group, s.age)?;
        Some((TacticalDuty::for_shirt(place.position, None), false))
    }

    pub(crate) fn read(
        suitor: &Suitor<'_>,
        s: &PlayerSummary,
        map: &MarketMap,
        date: NaiveDate,
    ) -> Option<(Self, FileReading)> {
        let club = suitor.club;
        let owner = s.seller_id()?;
        if owner == club.id || s.club_id == club.id || club.is_rival(owner) || !Self::qualifies(s) {
            return None;
        }
        let (duty, senior) = Self::opening(club, s, date)?;
        let campaign = s.youth.as_ref()?;
        let exceptional = campaign
            .standout
            .as_ref()
            .filter(|o| o.example.exceptional_youth_game(date));
        if exceptional.is_none()
            && !BreakoutPerformanceSignal::youth(campaign, s.age).is_breakout()
            && campaign.duties[duty.index()]
                .duty
                .is_none_or(|d| d.confidence < 0.25 || d.level < 70.0)
        {
            return None;
        }
        let read = |terms: MoveTerms| {
            FileReading::of(
                &TransferMovePlausibility::read(suitor, s, terms.when_available(s), map),
                date,
            )
        };
        let purchase = read(MoveTerms::purchase(true));
        let affordable = s.estimated_value <= suitor.spend()
            && !matches!(
                purchase.stopped_by,
                Some(
                    Reason::UnaffordableFee | Reason::UnaffordableWages | Reason::ProtectedByOwner
                )
            );
        let borrowing = senior.then(|| read(MoveTerms::loan(true))).filter(|r| {
            r.allows(PursuitAction::KeepFile)
                && (s.loan.is_none() || r.stopped_by == Some(Reason::FutureEnquiry))
                && !matches!(
                    r.stopped_by,
                    Some(
                        Reason::UnaffordableWages
                            | Reason::UnaffordableFee
                            | Reason::NoSportingUpside
                    )
                )
        });
        let loan = borrowing.is_some_and(|b| !affordable || b.stage > purchase.stage);
        let reading = if loan { borrowing? } else { purchase };
        if !reading.allows(PursuitAction::KeepFile) || (!loan && !affordable) {
            return None;
        }
        Some((
            Self {
                owner,
                duty,
                loan,
                observed: exceptional
                    .and_then(|o| o.example.context.date)
                    .unwrap_or(campaign.latest),
            },
            reading,
        ))
    }
}

impl ClubTransferPlan {
    pub(crate) fn youth_lead(&self, player: u32) -> Option<YouthLead> {
        self.scout_monitoring
            .iter()
            .filter(|m| m.player_id == player && m.is_active_interest())
            .filter_map(|m| m.youth_lead)
            .max_by_key(|l| l.observed)
    }

    pub(crate) fn scouting_terms(&self, player: &PlayerSummary, unsolicited: bool) -> MoveTerms {
        if self
            .youth_lead(player.player_id)
            .is_some_and(|l| l.loan && player.seller_id() == Some(l.owner))
        {
            MoveTerms::loan(unsolicited)
        } else {
            MoveTerms::purchase(unsolicited)
        }
        .when_available(player)
    }
}
