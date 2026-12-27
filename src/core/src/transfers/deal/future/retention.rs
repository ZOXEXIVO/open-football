use crate::club::board::mandate::{MandatePurpose, MinutesCurve, SigningMandate};
use crate::club::staff::coach::SquadDepthChart;
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::club::staff::perception::{CoachProfile, FootballObserver, SeniorRole};
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::gate::build::Suitor;
use crate::transfers::pipeline::{PlayerSummary, TransferNeedPriority};
use crate::transfers::squad::plan::{BriefTier, MoneySlack, PlanningCadence};
use crate::transfers::value::upgrade::TargetBelief;
use crate::transfers::view::club::ClubView;
use crate::{ClubLevelAnchor, Country, PlayerPositionType, PlayerSquadStatus, Team};
use chrono::NaiveDate;

/// A borrower knows the player's work first hand. Starts trigger this review,
/// but the assessment must stand on its own without the participation fallback.
pub(crate) struct Retention {
    pub(super) role: BorrowerPlayingTime,
    pub(super) limit: f64,
}

impl Retention {
    /// An emergency conversion can fill a hole for a match. Only project a
    /// permanent job in a position he holds or its tactical equivalent.
    fn candidate(target: &PlayerSummary) -> PlayerSummary {
        let mut candidate = target.clone();
        candidate.role_levels.retain(|slot| {
            let duty = TacticalDuty::for_shirt(slot, None);
            PlayerPositionType::ALL
                .iter()
                .any(|&held| target.coverage.covers(held) && duty.fits_shirt(slot, held))
        });
        candidate
    }

    pub(super) fn assess(
        country: &Country,
        buyer: u32,
        target: &PlayerSummary,
        wage: u32,
        date: NaiveDate,
    ) -> Option<Self> {
        let loan = target.loan.as_deref()?;
        let club = country.club(buyer)?;
        let (side, player) = club
            .teams
            .loanees()
            .find(|(_, p)| p.id == target.player_id)?;
        if !loan.current(player, side, date) {
            return None;
        }
        let (arrival, _) = loan.delivery(country, date).ok()?;
        let suitor = Suitor::of(country, club, date);
        let role = suitor.post_loan_role(&Self::candidate(target), arrival)?;
        let team = club.teams.main()?;
        let reading = SeniorRole::read(player, role.position, team, date).reading?;
        let anchor = ClubLevelAnchor::for_reputation(suitor.standing);
        let group = role.position.position_group();
        let (required, purpose) = match role.status {
            PlayerSquadStatus::KeyPlayer => (anchor.key_floor(group), MandatePurpose::Starter),
            PlayerSquadStatus::FirstTeamRegular => {
                (anchor.regular_floor(group), MandatePurpose::Starter)
            }
            PlayerSquadStatus::FirstTeamSquadRotation => {
                (anchor.rotation_floor(group), MandatePurpose::Rotation)
            }
            PlayerSquadStatus::MainBackupPlayer => {
                (anchor.rotation_floor(group), MandatePurpose::Cover)
            }
            _ => return None,
        };
        if reading.confidence < 0.20 || reading.level < f32::from(required) {
            return None;
        }
        let floor = f32::from(anchor.rotation_floor(group));
        let displaced = Self::alternative(team, player.id, &role, date, arrival, floor)?;
        if role.share <= 0.0 || reading.level <= displaced {
            return None;
        }
        let mut mandate = SigningMandate::new(
            purpose,
            group,
            target.age,
            date,
            club.board.mandate_author(),
        )
        .for_owner(&club.philosophy);
        mandate.minutes = MinutesCurve::fixed(role.share);
        let belief = TargetBelief {
            group,
            tier: if matches!(purpose, MandatePurpose::Cover) {
                BriefTier::C
            } else {
                BriefTier::B
            },
            believed_level: reading.level,
            believed_ceiling: reading.level,
            // The coach has already weighted the actual deputy and starter
            // at this share. Do not estimate a second drop to a deputy.
            incumbent_level: displaced,
            replacement_level: displaced,
            confidence: reading.confidence,
            league_gap: 0.0,
            age: target.age,
            annual_wage: f64::from(wage),
        };
        let envelope = club.board.fee_envelope(
            &mandate,
            &belief,
            &MoneySlack::after_release(club, date, 0.0, 0.0, player.roster_wage()),
            0.0, // No recruitment request reserved funds for this signing.
            PlanningCadence::deadline_window(country, date).days_left_fraction(),
        );
        let stretch = club.board.stretch(&TransferNeedPriority::Optional).value();
        let value = envelope.ceiling(stretch);
        let spend = suitor.spend();
        let available = ClubView::available_upfront(country, buyer, player.id).unwrap_or(spend);
        if ![value, spend, available].into_iter().all(f64::is_finite) {
            return None;
        }
        let limit = value.min(spend).min(available).floor();
        (limit > 0.0).then_some(Self { role, limit })
    }

    /// Judge the same slot without the loan registration. At a partial
    /// share, use the actual deputy when the coach has one.
    fn alternative(
        team: &Team,
        except: u32,
        role: &BorrowerPlayingTime,
        date: NaiveDate,
        arrival: NaiveDate,
        floor: f32,
    ) -> Option<f32> {
        let players: Vec<_> = team
            .players
            .iter()
            .filter(|p| p.id != except && p.committed_departure().is_none_or(|d| d > arrival))
            .collect();
        let staff = team.staffs.head_coach();
        let chart = SquadDepthChart::for_observer(
            &players,
            &team.tactics(),
            team.staffs.keeper_plan(),
            Some(&staff.coach_memory),
            team.team_type.development_weight(),
            date,
            FootballObserver::Coach {
                staff,
                profile: &CoachProfile::from_staff(staff),
                club: Some(team.club_id),
                team: Some(team.id),
            },
        );
        let shirt = chart
            .shirts()
            .iter()
            .filter(|s| s.slot == role.position)
            .nth(role.position_slot)?;
        let mut levels = shirt.men.iter().map(|(id, _)| {
            shirt
                .reading(*id)
                .for_shirt()
                .map_or(floor, |r| r.level.max(floor))
        });
        let starter = levels.next().unwrap_or(floor);
        let deputy = levels.next().unwrap_or(floor);
        let share = (role.share / MinutesCurve::STARTER_SHARE).clamp(0.0, 1.0);
        Some(deputy + (starter - deputy) * share)
    }
}
