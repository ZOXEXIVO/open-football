use crate::club::board::mandate::MandateIncumbent;
use crate::club::staff::coach::SquadDepthChart;
use crate::club::staff::coach::projection::ArrivalCandidate;
use crate::club::staff::perception::{AbilityEstimator, CoachProfile, FootballObserver};
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::deal::offer::ArrivalTerm;
use crate::transfers::pipeline::{
    PlayerSummary, TransferNeedPriority, TransferNeedReason, TransferRequest,
    TransferRequestSource, TransferRequestStatus,
};
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::squad::development::DevelopmentCapacity;
use crate::transfers::squad::plan::{BriefSlot, BriefTier};
use crate::transfers::squad::youth::YouthRecruitment;
use crate::{
    Club, ClubLevelAnchor, Country, Person, PlayerPositionType, PlayerSquadStatus, RoleLevels,
    TeamType,
};
use chrono::{Duration, NaiveDate};

/// The coach's alternatives for the current recruitment period. The player
/// and his price are deliberately absent when setting a senior shirt's terms.
pub(crate) struct AdviceJobs {
    chart: SquadDepthChart,
    youth: YouthRecruitment,
}

impl AdviceJobs {
    pub(crate) fn at(club: &Club, date: NaiveDate) -> Self {
        let chart = club
            .teams
            .main()
            .map(|team| {
                let coach = team.staffs.head_coach();
                let profile = CoachProfile::from_staff(coach);
                let available = team
                    .players
                    .iter()
                    .filter(|p| {
                        p.player_attributes.days_until_available() <= 30
                            && p.committed_departure().is_none_or(|d| d > date)
                    })
                    .collect::<Vec<_>>();
                SquadDepthChart::for_observer(
                    &available,
                    &team.tactics(),
                    team.staffs.keeper_plan(),
                    Some(&coach.coach_memory),
                    0.0,
                    date,
                    FootballObserver::Staff {
                        profile: &profile,
                        club: Some(club.id),
                        team: Some(team.id),
                    },
                )
            })
            .unwrap_or_default();
        Self {
            chart,
            youth: YouthRecruitment::at(club, date),
        }
    }

    pub(crate) fn live(r: &TransferRequest) -> bool {
        !matches!(
            r.status,
            TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
        )
    }

    pub(crate) fn proposals(
        &self,
        club: &Club,
        row: &PlayerSummary,
        date: NaiveDate,
    ) -> Vec<TransferRequest> {
        let mut jobs = Vec::new();
        if let Some(place) = self.youth.place(row.position_group, row.age)
            && let Some(team) = club.teams.main()
        {
            let anchor = ClubLevelAnchor::for_reputation(team.reputation.overall_score());
            let starter = anchor.starter_level(row.position_group);
            let mut r = TransferRequest::new(
                0,
                place.position,
                TransferNeedPriority::Optional,
                TransferNeedReason::DevelopmentSigning,
                starter.saturating_sub(40).max(1),
                starter.saturating_sub(15),
                0.0,
            );
            r.source = TransferRequestSource::YouthTeam {
                team: place.team,
                coach: place.coach,
                max_age: place.max_age,
            };
            r.promised_status = PlayerSquadStatus::HotProspectForTheFuture;
            r.preferred_age_max = place.max_age;
            jobs.push(r);
        }
        if let Some(brief) = &club.transfer_plan.brief {
            for slot in &brief.slots {
                if row.role_levels.can_play(slot.position) {
                    jobs.push(
                        TransferRequest::new(
                            0,
                            slot.position,
                            slot.priority.clone(),
                            slot.reason.clone(),
                            slot.min_ability(),
                            slot.ideal_ability(),
                            slot.envelope,
                        )
                        .briefed(slot),
                    );
                }
            }
        }
        let mut shirts: Vec<_> = self
            .chart
            .shirts()
            .iter()
            .filter(|s| row.role_levels.can_play(s.slot))
            .collect();
        shirts.sort_by(|a, b| {
            row.role_levels
                .level(b.slot)
                .total_cmp(&row.role_levels.level(a.slot))
                .then((a.slot as usize).cmp(&(b.slot as usize)))
        });
        shirts.dedup_by_key(|s| s.slot);
        jobs.extend(
            shirts
                .iter()
                .filter_map(|s| self.senior(club, s.slot, date)),
        );
        jobs.extend(shirts.iter().filter_map(|s| self.cover(club, s.slot)));
        jobs
    }

    fn senior(
        &self,
        club: &Club,
        shirt: PlayerPositionType,
        date: NaiveDate,
    ) -> Option<TransferRequest> {
        let team = club.teams.main()?;
        let peers = self.chart.shirts().iter().filter(|s| s.slot == shirt);
        let first = peers
            .clone()
            .filter_map(|s| s.men.first())
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let incumbent = first.and_then(|(id, standing)| Some((team.players.find(*id)?, *standing)));
        let baseline = ClubLevelAnchor::for_reputation(team.reputation.overall_score())
            .starter_level(shirt.position_group());
        let (tier, purpose, floor, promise) = if let Some((_, level)) = incumbent {
            (
                BriefTier::B,
                TransferNeedReason::QualityUpgrade,
                (level.round() as i16 + BriefTier::B.min_gain())
                    .max(i16::from(baseline) - BriefTier::B.level_tolerance()),
                PlayerSquadStatus::FirstTeamRegular,
            )
        } else {
            (
                BriefTier::B,
                TransferNeedReason::FormationGap,
                i16::from(baseline) - BriefSlot::EMPTY_SHIRT_TOLERANCE,
                PlayerSquadStatus::FirstTeamRegular,
            )
        };
        let mut r = TransferRequest::new(
            0,
            shirt,
            TransferNeedPriority::Optional,
            purpose,
            floor.clamp(1, 200) as u8,
            baseline.max(floor.clamp(1, 200) as u8),
            0.0,
        );
        r.duty = TacticalDuty::for_shirt(shirt, Some(&team.tactics()));
        r.tier = tier;
        r.promised_status = promise;
        r.min_gain = tier.min_gain();
        r.incumbent = incumbent.map(|(p, _)| MandateIncumbent {
            player_id: p.id,
            age: p.age(date),
        });
        Some(r)
    }

    fn cover(&self, club: &Club, shirt: PlayerPositionType) -> Option<TransferRequest> {
        let team = club.teams.main()?;
        let peers = self.chart.shirts().iter().filter(|s| s.slot == shirt);
        if !peers.clone().any(|s| s.men.len() == 1) {
            return None;
        }
        let anchor = ClubLevelAnchor::for_reputation(team.reputation.overall_score());
        let floor = (i16::from(anchor.starter_level(shirt.position_group()))
            - BriefTier::C.level_tolerance())
        .clamp(1, 200) as u8;
        let mut r = TransferRequest::new(
            0,
            shirt,
            TransferNeedPriority::Important,
            TransferNeedReason::DepthCover,
            floor,
            anchor.starter_level(shirt.position_group()),
            0.0,
        );
        r.duty = TacticalDuty::for_shirt(shirt, Some(&team.tactics()));
        r.promised_status = PlayerSquadStatus::MainBackupPlayer;
        r.tier = BriefTier::C;
        Some(r)
    }

    fn internal_cover(club: &Club, r: &TransferRequest, date: NaiveDate) -> bool {
        club.teams.iter().any(|team| {
            team.players.iter().any(|p| {
                (r.internal_cover == Some(p.id)
                    || team.team_type != TeamType::Main
                        && RoleLevels::of(&p.positions).can_play(r.position)
                        && AbilityEstimator::level_on(p, date) >= r.min_ability)
                    && p.player_attributes.days_until_available() == 0
                    && !p.move_is_agreed()
            })
        })
    }

    pub(crate) fn open(
        &self,
        country: &Country,
        club: &Club,
        r: &TransferRequest,
        candidate: ArrivalCandidate,
        date: NaiveDate,
    ) -> bool {
        if !candidate.roles.can_play(r.position)
            || r.reason == TransferNeedReason::StaffRecommendation
        {
            return false;
        }
        if let Some(id) = r.youth_team() {
            return DevelopmentCapacity::in_country(club, country, Some(candidate.id), date)
                .youth
                .offers(id, r.position.position_group(), candidate.age);
        }
        if r.reason == TransferNeedReason::DepthCover && Self::internal_cover(club, r, date) {
            return false;
        }
        let peers = self.chart.shirts().iter().filter(|s| s.slot == r.position);
        let depth = peers.clone().map(|s| s.men.len()).min().unwrap_or(0);
        if matches!(
            r.reason,
            TransferNeedReason::DepthCover | TransferNeedReason::FormationGap
        ) {
            let cap = if r.reason == TransferNeedReason::DepthCover {
                2
            } else {
                1
            };
            let term = ArrivalTerm {
                start: date,
                end: Some(date + Duration::days(365)),
            };
            if depth
                + ArrivalProjection::booked_shirts(
                    country,
                    club.id,
                    candidate.id,
                    r.position,
                    date,
                    term,
                )
                >= cap
            {
                return false;
            }
        }
        if matches!(
            r.reason,
            TransferNeedReason::QualityUpgrade | TransferNeedReason::SquadInvestment
        ) && let Some((id, incumbent)) = peers
            .filter_map(|s| s.men.first())
            .min_by(|a, b| a.1.total_cmp(&b.1))
            && (r.incumbent.is_some_and(|p| p.player_id != *id)
                || f32::from(candidate.level)
                    < incumbent + f32::from(r.min_gain.max(BriefTier::B.min_gain())))
        {
            return false;
        }
        ArrivalProjection::has_role(country, club.id, candidate, r, date)
    }
}
