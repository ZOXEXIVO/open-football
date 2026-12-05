//! A personal invitation made by a named manager for one real opening.

use crate::PlayerPositionType;
use chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PitchGround {
    PrivateDevelopment,
    Reunion,
    TacticalNeed,
    SportingProject,
    InjuryCover,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PitchClaim {
    Start {
        position: PlayerPositionType,
        share: f32,
        injured_player: Option<u32>,
    },
    PlayPosition(PlayerPositionType),
    Compete(PlayerPositionType),
    Challenge {
        league_id: u32,
        season: u16,
    },
    WinTitle {
        league_id: u32,
        season: u16,
    },
}

/// What the player said to this specific invitation, on a particular day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PitchResponse {
    Accepted,
    RequestedClarity,
    OrdinaryTerms,
    Declined,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PitchReply {
    pub pitch: RecruitmentPitch,
    pub response: PitchResponse,
    pub date: NaiveDate,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecruitmentPitch {
    pub coaching: Option<super::coaching::CoachingBlock>,
    pub manager_id: u32,
    pub club_id: u32,
    pub team_id: u32,
    pub player_id: u32,
    pub opening_id: u32,
    pub proposed_on: NaiveDate,
    pub until: NaiveDate,
    pub ground: PitchGround,
    pub claim: PitchClaim,
    pub importance: f32,
    pub credibility: f32,
    pub affinity: f32,
}

use crate::club::staff::coach::dossier::tuning::DossierTuning;
use crate::league::League;
use crate::transfers::deal::{NegotiationPhase, PersonalTermsOffer, TransferNegotiation};
use crate::transfers::pipeline::{
    RecommendationSource, TransferNeedPriority, TransferNeedReason, TransferRequest,
    TransferRequestStatus,
};
use crate::transfers::view::player::PlayerView;
use crate::{Club, Country, Player, Staff, Team};
use chrono::Duration;

/// The opening the manager considered. A new injury, job, or sporting objective
/// can justify revisiting a refusal; the passing of another week cannot.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ManagerContact {
    manager: u32,
    player: u32,
    reason: TransferNeedReason,
    position: PlayerPositionType,
    injured: Option<u32>,
    shirt: Option<(PlayerPositionType, u8)>,
    league_target: Option<u8>,
}

impl ManagerContact {
    fn opening(
        club: &Club,
        request: &TransferRequest,
        manager: u32,
        player: u32,
        terms: &PersonalTermsOffer,
    ) -> Self {
        let injured = club
            .teams
            .main()
            .and_then(|team| Self::injured(team, request))
            .map(|p| p.id);
        let shirt = terms.playing_time.as_ref().map(|r| {
            (
                r.position,
                if r.share >= 0.65 {
                    2
                } else if r.share >= 0.35 {
                    1
                } else {
                    0
                },
            )
        });
        Self {
            manager,
            player,
            reason: request.reason.clone(),
            position: request.position,
            injured,
            shirt,
            league_target: club
                .board
                .season_targets
                .as_ref()
                .map(|t| t.expected_position)
                .filter(|i| (1..=3).contains(i)),
        }
    }

    fn injured<'a>(team: &'a Team, request: &TransferRequest) -> Option<&'a Player> {
        if request.reason != TransferNeedReason::InjuryCoverLoan {
            return None;
        }
        team.players
            .iter()
            .filter(|p| {
                p.player_attributes.days_until_available() > 0
                    && p.position().position_group() == request.position.position_group()
            })
            .max_by_key(|p| p.player_attributes.days_until_available())
    }

    fn already_considered(&self, request: &TransferRequest) -> bool {
        request.contact_decisions.iter().any(|prev| {
            prev.manager == self.manager
                && prev.player == self.player
                && prev.reason == self.reason
                && prev.position == self.position
                && prev.injured == self.injured
                && prev.league_target == self.league_target
                && (self.shirt.is_none() || self.shirt == prev.shirt)
        })
    }
}

impl RecruitmentPitch {
    /// Read the manager's one decision about this candidate and opening.
    /// Ordinary offers and fallback approaches without a real shirt carry no call.
    pub(crate) fn for_offer(
        country: &Country,
        buyer: u32,
        player: u32,
        request_id: Option<u32>,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
    ) -> (bool, Option<Self>) {
        Self::for_arrival(country, buyer, player, request_id, terms, date, date)
    }

    pub(crate) fn for_arrival(
        country: &Country,
        buyer: u32,
        player: u32,
        request_id: Option<u32>,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
        joining: NaiveDate,
    ) -> (bool, Option<Self>) {
        let Some(club) = country.clubs.iter().find(|c| c.id == buyer) else {
            return (false, None);
        };
        let Some(team) = club.teams.main() else {
            return (false, None);
        };
        let Some(manager) = club.teams.recruitment_manager() else {
            return (false, None);
        };
        let source = PlayerView::find_player_in_country(country, player);
        let preferred_position = source
            .map(Player::position)
            .or_else(|| terms.arrival_assessment.map(|p| p.position))
            .or_else(|| club.transfer_plan.known_player(player).map(|m| m.position));
        let position = terms
            .playing_time
            .as_ref()
            .map(|r| r.position)
            .or(preferred_position);
        let Some(request) = Self::opening(club, player, request_id, position) else {
            return (false, None);
        };
        let affinity = manager.affinity_for(player, date);
        let Some(interest) = Self::interest(club, manager, request, player, affinity) else {
            return (false, None);
        };
        if ManagerContact::opening(club, request, manager.id, player, terms)
            .already_considered(request)
        {
            return (true, None);
        }
        if Self::draw(manager.id, buyer, player, request.id) >= interest {
            return (true, None);
        }
        let Some((ground, claim, until, credibility)) = Self::claim(
            country,
            team,
            club,
            manager,
            request,
            preferred_position,
            terms,
            affinity,
            date,
            joining,
        ) else {
            return (true, None);
        };
        let importance = match claim {
            PitchClaim::Challenge { .. } | PitchClaim::WinTitle { .. } => {
                source.map_or(0.5, |p| p.attributes.ambition / 20.0)
            }
            PitchClaim::PlayPosition(pos) => {
                preferred_position.map_or(0.55, |p| if p == pos { 0.90 } else { 0.35 })
            }
            _ => 0.45 + 0.30 * request.urgency.clamp(0.0, 1.0) + 0.20 * affinity.max(0.0),
        };
        (
            true,
            Some(Self {
                coaching: super::coaching::CoachingBlock::offer(
                    team, source, terms, joining, until,
                ),
                manager_id: manager.id,
                club_id: buyer,
                team_id: team.id,
                player_id: player,
                opening_id: request.id,
                proposed_on: date,
                until,
                ground,
                claim,
                importance: importance.clamp(0.0, 1.0),
                credibility,
                affinity,
            }),
        )
    }

    /// Chance of intervening for a player the manager or recruitment staff know.
    fn interest(
        club: &Club,
        manager: &Staff,
        request: &TransferRequest,
        player: u32,
        affinity: f32,
    ) -> Option<f32> {
        let suggested = club.transfer_plan.staff_recommendations.iter().any(|r| {
            r.player_id == player
                && r.recommender_staff_id == manager.id
                && r.source == RecommendationSource::HeadCoach
        });
        let knows = affinity >= DossierTuning::AFFINITY_REQUEST_MIN
            || suggested
            || request.named_target == Some(player);
        let reported = club
            .transfer_plan
            .known_player(player)
            .is_some_and(|m| m.confidence >= 0.65)
            || club
                .transfer_plan
                .scouting_reports
                .iter()
                .any(|r| r.player_id == player && r.confidence >= 0.65);
        if !knows && !reported {
            return None;
        }
        let urgent = request.priority == TransferNeedPriority::Critical;
        Some(if affinity >= DossierTuning::AFFINITY_REQUEST_MIN {
            0.85
        } else if suggested {
            0.50
        } else if urgent {
            0.22
        } else {
            0.08
        })
    }

    fn opening(
        club: &Club,
        player: u32,
        request_id: Option<u32>,
        position: Option<PlayerPositionType>,
    ) -> Option<&TransferRequest> {
        let plan = &club.transfer_plan;
        let id = request_id.or_else(|| {
            plan.shortlists
                .iter()
                .find(|s| s.candidates.iter().any(|p| p.player_id == player))
                .map(|s| s.transfer_request_id)
        });
        plan.transfer_requests
            .iter()
            .filter(|r| {
                r.board_approved != Some(false)
                    && !matches!(
                        r.status,
                        TransferRequestStatus::Fulfilled | TransferRequestStatus::Abandoned
                    )
            })
            .filter(|r| {
                id.map_or_else(
                    || position.is_some_and(|p| p.position_group() == r.position.position_group()),
                    |id| id == r.id,
                )
            })
            .min_by_key(|r| (r.priority.dashboard_sort_bucket(), r.id))
    }

    /// A disposition bound to the opening and the people, independent of
    /// iteration order, counteroffers and the date of the weekly meeting.
    fn draw(manager: u32, club: u32, player: u32, opening: u32) -> f32 {
        use std::hash::{Hash, Hasher};
        let mut hash = rustc_hash::FxHasher::default();
        (manager, club, player, opening).hash(&mut hash);
        (hash.finish() >> 40) as f32 / 16_777_216.0
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "A claim is grounded in both parties and the agreed football for this opening"
    )]
    fn claim(
        country: &Country,
        team: &Team,
        club: &Club,
        manager: &Staff,
        request: &TransferRequest,
        preferred_position: Option<PlayerPositionType>,
        terms: &PersonalTermsOffer,
        affinity: f32,
        date: NaiveDate,
        joining: NaiveDate,
    ) -> Option<(PitchGround, PitchClaim, NaiveDate, f32)> {
        let role = terms.playing_time.as_ref();
        let position = role.map_or(request.position, |r| r.position);
        let until = terms.loan_end.unwrap_or(joining + Duration::days(365));
        let credibility = manager.manager_standing();
        let reunion = affinity >= DossierTuning::AFFINITY_REQUEST_MIN;
        let ground = if reunion {
            PitchGround::Reunion
        } else {
            PitchGround::TacticalNeed
        };
        if request.reason == TransferNeedReason::InjuryCoverLoan {
            let injured = ManagerContact::injured(team, request)?;
            let end = (date
                + Duration::days(i64::from(injured.player_attributes.days_until_available())))
            .min(until);
            if end <= joining {
                return None;
            }
            if let Some(r) = role.filter(|r| r.share >= 0.50) {
                return Some((
                    PitchGround::InjuryCover,
                    PitchClaim::Start {
                        position,
                        share: r.share,
                        injured_player: Some(injured.id),
                    },
                    end,
                    credibility,
                ));
            }
            return Some((
                PitchGround::InjuryCover,
                PitchClaim::Compete(position),
                end,
                credibility,
            ));
        }
        if let Some((claim, end, title_credibility)) =
            Self::title(country, team, club, manager, joining, until)
        {
            return Some((PitchGround::SportingProject, claim, end, title_credibility));
        }
        let claim = match role {
            Some(r) if r.share >= 0.65 && request.priority == TransferNeedPriority::Critical => {
                PitchClaim::Start {
                    position,
                    share: r.share,
                    injured_player: None,
                }
            }
            Some(r) if r.share >= 0.35 && preferred_position == Some(position) && reunion => {
                PitchClaim::PlayPosition(position)
            }
            _ => PitchClaim::Compete(position),
        };
        Some((ground, claim, until, credibility))
    }

    fn title(
        country: &Country,
        team: &Team,
        club: &Club,
        manager: &Staff,
        date: NaiveDate,
        until: NaiveDate,
    ) -> Option<(PitchClaim, NaiveDate, f32)> {
        let target = club.board.season_targets.as_ref()?.expected_position;
        if target == 0 || target > 3 {
            return None;
        }
        let league = country
            .leagues
            .leagues
            .iter()
            .find(|l| Some(l.id) == team.league_id && !l.friendly && !l.is_cup)?;
        let end = league.settings.next_season_end(date)?;
        if end > until {
            return None;
        }
        let belief = Self::title_credibility(league, team, manager);
        let season = u16::try_from(
            league
                .settings
                .season_calendar()
                .season_of(end)
                .opening_year,
        )
        .ok()?;
        let claim = if target == 1 && manager.attributes.ambition >= 17.0 {
            PitchClaim::WinTitle {
                league_id: league.id,
                season,
            }
        } else {
            PitchClaim::Challenge {
                league_id: league.id,
                season,
            }
        };
        Some((claim, end, belief))
    }

    fn title_credibility(league: &League, team: &Team, manager: &Staff) -> f32 {
        let rows = &league.table.rows;
        let position = rows
            .iter()
            .position(|r| r.team_id == team.id && r.played > 0);
        let standing = position.map_or(team.reputation.overall_score(), |i| {
            1.0 - i as f32 / rows.len().max(1) as f32
        });
        (0.5 * standing + 0.3 * team.reputation.overall_score() + 0.2 * manager.manager_standing())
            .clamp(0.0, 1.0)
    }

    /// Save the decision on the search, so a fresh bid for the same player
    /// cannot ring him again after a refused or expired negotiation.
    pub(crate) fn record_decision(
        country: &mut Country,
        buyer: u32,
        player: u32,
        request_id: Option<u32>,
        terms: &PersonalTermsOffer,
    ) {
        let source_position =
            PlayerView::find_player_in_country(country, player).map(Player::position);
        let Some(club) = country.clubs.iter_mut().find(|c| c.id == buyer) else {
            return;
        };
        let Some(manager) = club.teams.recruitment_manager().map(|s| s.id) else {
            return;
        };
        let position = terms
            .playing_time
            .as_ref()
            .map(|r| r.position)
            .or(source_position)
            .or_else(|| club.transfer_plan.known_player(player).map(|m| m.position));
        let Some(request) = Self::opening(club, player, request_id, position) else {
            return;
        };
        let contact = ManagerContact::opening(club, request, manager, player, terms);
        if contact.already_considered(request) {
            return;
        }
        let id = request.id;
        if let Some(request) = club
            .transfer_plan
            .transfer_requests
            .iter_mut()
            .find(|r| r.id == id)
        {
            request.contact_decisions.push(contact);
        }
    }

    /// Save the response to the actual proposal. Medical or club refusals
    /// never appear here as the player's decision.
    pub(crate) fn reply(talk: &mut TransferNegotiation, response: PitchResponse, date: NaiveDate) {
        let Some(pitch) = talk
            .current_offer
            .personal_terms
            .as_ref()
            .and_then(|t| t.pitch)
        else {
            return;
        };
        if !talk
            .pitch_replies
            .iter()
            .any(|r| r.pitch == pitch && r.response == response)
        {
            talk.pitch_replies.push(PitchReply {
                pitch,
                response,
                date,
            });
        }
    }

    pub(crate) fn clarify(talk: &mut TransferNegotiation, date: NaiveDate) -> bool {
        let Some(terms) = talk.current_offer.personal_terms.as_ref() else {
            return false;
        };
        let Some(pitch) = terms.pitch else {
            return false;
        };
        let Some(role) = terms.playing_time.as_ref() else {
            return false;
        };
        // An invitation to compete can be clarified into a specific
        // positional undertaking, but only for the actual, available shirt.
        if !matches!(pitch.claim,PitchClaim::Compete(pos) if pos==role.position)
            || role.share < 0.35
            || pitch.importance < 0.55
            || !talk.pitch_replies.is_empty()
        {
            return false;
        }
        let position = role.position;
        Self::reply(talk, PitchResponse::RequestedClarity, date);
        talk.counter_offers.push(talk.current_offer.clone());
        if let Some(pitch) = talk
            .current_offer
            .personal_terms
            .as_mut()
            .and_then(|t| t.pitch.as_mut())
        {
            pitch.claim = PitchClaim::PlayPosition(position);
        }
        talk.advance_personal_terms_round(date);
        true
    }

    pub(crate) fn remove_pledge(talk: &mut TransferNegotiation, date: NaiveDate) {
        Self::reply(talk, PitchResponse::OrdinaryTerms, date);
        talk.counter_offers.push(talk.current_offer.clone());
        if let Some(terms) = talk.current_offer.personal_terms.as_mut() {
            terms.pitch = None;
        }
    }

    /// The player accepted a named speaker's proposal. If that manager has gone,
    /// return the unsigned offer to the player with the old invitation on file.
    pub(crate) fn reopen_after_manager_change(
        country: &mut Country,
        id: u32,
        date: NaiveDate,
    ) -> bool {
        let Some(talk) = country.transfer_market.negotiations.get(&id) else {
            return false;
        };
        let Some(pitch) = talk
            .current_offer
            .personal_terms
            .as_ref()
            .and_then(|t| t.pitch)
        else {
            return false;
        };
        let current = country
            .clubs
            .iter()
            .find(|c| c.id == talk.buying_club_id)
            .and_then(|c| c.teams.recruitment_manager())
            .map(|s| s.id);
        let specialist_available = pitch.coaching.is_none_or(|block| {
            country
                .clubs
                .iter()
                .find(|club| club.id == talk.buying_club_id)
                .and_then(|club| club.teams.main())
                .is_some_and(|team| block.available(team, date))
        });
        if current == Some(pitch.manager_id) && specialist_available {
            return false;
        }
        let Some(talk) = country.transfer_market.negotiations.get_mut(&id) else {
            return false;
        };
        talk.counter_offers.push(talk.current_offer.clone());
        if let Some(terms) = talk.current_offer.personal_terms.as_mut() {
            terms.pitch = None;
            terms.pitch_eligible = None;
        }
        talk.advance_to_personal_terms(date);
        true
    }

    pub(crate) fn before_personal_terms(country: &mut Country, id: u32, date: NaiveDate) {
        let Some(talk) = country.transfer_market.negotiations.get(&id) else {
            return;
        };
        if !matches!(talk.phase, NegotiationPhase::PersonalTerms { .. }) {
            return;
        }
        let (buyer, player) = (talk.buying_club_id, talk.player_id);
        let mut terms = talk
            .current_offer
            .personal_terms
            .clone()
            .unwrap_or_default();
        if terms.pitch_eligible.is_some() || terms.pitch.is_some() {
            return;
        }
        let (eligible, pitch) = Self::for_offer(country, buyer, player, None, &terms, date);
        terms.pitch_eligible = Some(eligible);
        terms.pitch = pitch;
        if eligible {
            Self::record_decision(country, buyer, player, pitch.map(|p| p.opening_id), &terms);
        }
        if let Some(talk) = country.transfer_market.negotiations.get_mut(&id) {
            talk.current_offer.personal_terms = Some(terms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::board::SeasonTargets;
    use crate::club::mind::organs::memory::MindClock;
    use crate::club::player::interaction::InteractionOutcome;
    use crate::club::player::model::pledge::PledgeOutcome;
    use crate::club::staff::coach::dossier::record::{PlayerDossier, SeparationCause};
    use crate::club::staff::coach::projection::BorrowerPlayingTime;
    use crate::transfers::deal::TransferOffer;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestPlayer, TestTeam};
    use crate::{
        PlayerSquadStatus, StaffClubContract, StaffCollection, StaffPosition, StaffStatus,
        StaffStub, TeamType,
    };

    struct Fixture;

    impl Fixture {
        fn world() -> (Country, NaiveDate, u32, PersonalTermsOffer) {
            let date = NaiveDate::from_ymd_opt(2026, 1, 3).unwrap();
            let mut manager = StaffStub::build();
            manager.id = 31;
            manager.contract = Some(StaffClubContract::new(
                35000,
                date + Duration::days(800),
                StaffPosition::Manager,
                StaffStatus::Active,
            ));
            let day = MindClock::day(date);
            let mut old = PlayerDossier::opened(67, 2, day - 550);
            old.set_reads(0.95, 1.0, 7.7, 0.9, 0.7, 0.8, 0.8);
            old.set_warmth(0.9);
            old.add_matches(80);
            old.close(SeparationCause::IMovedOn, 2, 25, day - 7);
            manager.dossiers.insert(old, day);
            let mut buyer = TestClub::new(1)
                .players(vec![TestPlayer::new(44).build()])
                .build();
            buyer.teams.main_mut().unwrap().staffs = StaffCollection::new(vec![manager]);
            let opening = (1..100)
                .find(|id| RecruitmentPitch::draw(31, 1, 67, *id) < 0.85)
                .unwrap();
            let req = TransferRequest::new(
                opening,
                PlayerPositionType::Striker,
                TransferNeedPriority::Important,
                TransferNeedReason::FormationGap,
                60,
                90,
                250_000.0,
            );
            buyer.transfer_plan.transfer_requests.push(req);
            let seller = TestClub::new(2)
                .players(vec![
                    TestPlayer::new(67).build(),
                    TestPlayer::new(68).build(),
                ])
                .build();
            let country = TestCountry::new(1).clubs(vec![buyer, seller]).build();
            let terms = PersonalTermsOffer {
                playing_time: Some(BorrowerPlayingTime {
                    position: PlayerPositionType::Striker,
                    position_slot: 0,
                    share: 0.7,
                    status: PlayerSquadStatus::FirstTeamRegular,
                }),
                ..Default::default()
            };
            (country, date, opening, terms)
        }
    }

    #[test]
    fn recruitment_prefers_the_manager_to_an_earlier_coach_on_the_roster() {
        let (mut country, date, opening, terms) = Fixture::world();
        let staff = &mut country.clubs[0].teams.main_mut().unwrap().staffs;
        let mut coach = staff.staffs[0].clone();
        coach.id = 32;
        coach.contract.as_mut().unwrap().position = StaffPosition::FirstTeamCoach;
        staff.staffs.insert(0, coach);
        let pitch = RecruitmentPitch::for_offer(&country, 1, 67, Some(opening), &terms, date)
            .1
            .unwrap();
        assert_eq!(pitch.manager_id, 31);
    }

    #[test]
    fn a_signed_word_survives_the_speakers_departure_and_settles_against_its_evidence() {
        let (mut country, date, opening, terms) = Fixture::world();
        let staff = &mut country.clubs[0].teams.main_mut().unwrap().staffs;
        staff.staffs[0].contract.as_mut().unwrap().position = StaffPosition::Coach;
        let pitch = RecruitmentPitch::for_offer(&country, 1, 67, Some(opening), &terms, date)
            .1
            .unwrap();
        assert_eq!(pitch.manager_id, 31);
        let mut player = country.clubs[1]
            .teams
            .main_mut()
            .unwrap()
            .players
            .take_player(&67)
            .unwrap();
        player.accept_recruitment_pitch(pitch, date, false);
        player.observe_pledge_fixture(pitch.team_id, date, false, None);
        let teams = &mut country.clubs[0].teams;
        teams.main_mut().unwrap().players.add(player);
        teams.review_recruitment_roles(date);
        let player = teams.main_mut().unwrap().players.take_player(&67).unwrap();
        assert!(
            player.decision_history.recruitment_pledges[0]
                .outcome
                .is_none()
        );
        teams.teams.push(
            TestTeam::new(101)
                .club_id(1)
                .team_type(TeamType::Reserve)
                .players(vec![player])
                .build(),
        );
        teams.review_recruitment_roles(date + Duration::days(1));
        let player = teams.by_id(101).players.find(67).unwrap();
        assert!(
            player.decision_history.recruitment_pledges[0]
                .outcome
                .is_none()
        );
        let trust = player.rapport.score(31);

        let staff = &mut teams.main_mut().unwrap().staffs;
        let mut successor = staff.take_by_id(31).unwrap();
        successor.id = 32;
        successor.contract.as_mut().unwrap().position = StaffPosition::Manager;
        staff.push(successor);
        let replaced = date + Duration::days(2);
        teams.review_recruitment_roles(replaced);
        teams.review_recruitment_roles(replaced);
        let player = teams.by_id(101).players.find(67).unwrap();
        let [pledge] = &player.decision_history.recruitment_pledges[..] else {
            panic!("the original signature should remain on the player");
        };
        assert_eq!(pledge.pitch, pitch);
        assert_eq!(pledge.signed_on, date);
        assert_eq!(pledge.eligible, 1);
        assert_eq!(pledge.reviewed_on, None);
        assert_eq!(pledge.outcome, None);
        assert_eq!(
            (player.rapport.score(31), player.rapport.score(32)),
            (trust, 0)
        );
        assert!(
            player
                .interactions
                .entries
                .iter()
                .all(|e| e.date != replaced)
        );
        let due = pitch.until + Duration::days(1);
        teams.review_recruitment_roles(due);
        teams.review_recruitment_roles(due);
        let player = teams.by_id(101).players.find(67).unwrap();
        assert_eq!(
            player.decision_history.recruitment_pledges[0].outcome,
            Some(PledgeOutcome::Unobservable)
        );
        let reviews: Vec<_> = player
            .interactions
            .entries
            .iter()
            .filter(|e| e.date == due)
            .collect();
        assert_eq!(reviews.len(), 1);
        assert_eq!(
            (reviews[0].staff_id, reviews[0].outcome),
            (31, InteractionOutcome::Neutral)
        );
    }

    #[test]
    fn named_manager_rings_once_and_an_ordinary_offer_needs_no_call() {
        let (mut country, date, id, terms) = Fixture::world();
        assert_eq!(
            RecruitmentPitch::for_offer(&country, 1, 68, Some(id), &terms, date),
            (false, None)
        );
        let first = RecruitmentPitch::for_offer(&country, 1, 67, Some(id), &terms, date)
            .1
            .unwrap();
        assert_eq!(first.manager_id, 31);
        assert_eq!(first.ground, PitchGround::Reunion);
        assert_eq!(
            first.claim,
            PitchClaim::PlayPosition(PlayerPositionType::Striker)
        );
        let offer = TransferOffer::default().with_personal_terms(terms);
        let mut talk = TransferNegotiation::new(3, 67, 0, 2, 1, offer, date, 0.4, 0.5, 25, 0.5);
        talk.advance_to_personal_terms(date);
        country.transfer_market.negotiations.insert(3, talk);
        RecruitmentPitch::before_personal_terms(&mut country, 3, date);
        RecruitmentPitch::before_personal_terms(&mut country, 3, date + Duration::days(7));
        let talk = country.transfer_market.negotiations.get_mut(&3).unwrap();
        talk.counter_offer(TransferOffer::default());
        assert_eq!(
            talk.current_offer.personal_terms.as_ref().unwrap().pitch,
            Some(first)
        );
        country.clubs[0].teams.main_mut().unwrap().staffs.staffs[0].id = 32;
        assert!(RecruitmentPitch::reopen_after_manager_change(
            &mut country,
            3,
            date
        ));
        let revised = &country.transfer_market.negotiations[&3];
        assert!(
            revised
                .current_offer
                .personal_terms
                .as_ref()
                .unwrap()
                .pitch
                .is_none()
        );
        assert!(
            revised
                .counter_offers
                .iter()
                .any(|o| o.personal_terms.as_ref().and_then(|t| t.pitch) == Some(first))
        );
        country.clubs[0].teams.main_mut().unwrap().staffs.staffs[0].id = 31;
        let ordinary = PersonalTermsOffer::default();
        assert_eq!(
            RecruitmentPitch::for_offer(
                &country,
                1,
                67,
                Some(id),
                &ordinary,
                date + Duration::days(7)
            ),
            (true, None)
        );
        assert_eq!(
            country.clubs[0].transfer_plan.transfer_requests[0]
                .contact_decisions
                .len(),
            1
        );
        let mut new_role = Fixture::world().3;
        new_role.playing_time.as_mut().unwrap().share = 0.22;
        let renewed = RecruitmentPitch::for_offer(
            &country,
            1,
            67,
            Some(id),
            &new_role,
            date + Duration::days(7),
        )
        .1
        .unwrap();
        assert!(matches!(renewed.claim, PitchClaim::Compete(_)));
    }

    #[test]
    fn ordinary_permanent_free_and_loan_negotiations_receive_the_managers_terms() {
        use crate::club::staff::coach::projection::ArrivalCandidate;
        for (seller, loan) in [(2, false), (0, false), (2, true)] {
            let (mut country, date, opening, mut terms) = Fixture::world();
            let target = country.clubs[1]
                .teams
                .main_mut()
                .unwrap()
                .players
                .take_player(&67)
                .unwrap();
            terms.arrival_assessment = Some(ArrivalCandidate::observed(&target, date));
            let end = date + Duration::days(80);
            terms.loan_end = loan.then_some(end);
            if seller != 0 {
                country.clubs[1]
                    .teams
                    .main_mut()
                    .unwrap()
                    .players
                    .add(target);
            }
            let offer = TransferOffer::default().with_personal_terms(terms);
            let mut talk =
                TransferNegotiation::new(3, 67, 0, seller, 1, offer, date, 0.4, 0.5, 25, 0.5);
            talk.is_loan = loan;
            talk.advance_to_personal_terms(date);
            country.transfer_market.negotiations.insert(3, talk);
            RecruitmentPitch::before_personal_terms(&mut country, 3, date);
            let pitch = country.transfer_market.negotiations[&3]
                .current_offer
                .personal_terms
                .as_ref()
                .unwrap()
                .pitch
                .unwrap();
            assert_eq!(
                (pitch.manager_id, pitch.opening_id, pitch.player_id),
                (31, opening, 67)
            );
            assert_eq!(
                pitch.claim,
                PitchClaim::PlayPosition(PlayerPositionType::Striker)
            );
            if loan {
                assert_eq!(pitch.until, end);
            }
        }
    }

    #[test]
    fn a_familiar_squad_and_its_current_coach_change_the_players_read_of_identical_domestic_offers()
    {
        use crate::club::player::language::{Language, LanguageProfile, PlayerLanguage};
        use crate::transfers::MarketMap;
        use crate::transfers::gate::appraisal::{
            AppraisalConfig, OfferView, PlayerOfferAppraisal, PlayerStance,
        };
        use crate::transfers::gate::stance::OfferViewBuilder;
        let (mut country, _, _, terms) = Fixture::world();
        country.code = "es".into();
        let languages = vec![PlayerLanguage::native(Language::Spanish)];
        let player = PlayerStance {
            seller_country_id: country.id,
            language_profile: LanguageProfile::from_languages(&languages),
            ..PlayerStance::neutral()
        };
        let assess = |country: &Country| {
            let mut view = OfferView {
                buyer_club_id: 1,
                buyer_country_id: country.id,
                ..OfferView::neutral()
            };
            OfferViewBuilder::apply_terms(
                &mut view,
                country,
                67,
                Some(&terms),
                &player,
                &MarketMap::default(),
            );
            PlayerOfferAppraisal::appraise(&player, &view, 0.0, &AppraisalConfig::default())
        };
        let team = country.clubs[0].teams.main_mut().unwrap();
        team.players.find_mut(44).unwrap().languages =
            vec![PlayerLanguage::native(Language::Japanese)];
        team.staffs.head_coach_mut().unwrap().country_id = 0;
        let unfamiliar = assess(&country);
        let team = country.clubs[0].teams.main_mut().unwrap();
        team.players.find_mut(44).unwrap().languages = languages;
        team.staffs.head_coach_mut().unwrap().country_id = country.id;
        let familiar = assess(&country);
        country.clubs[0]
            .teams
            .main_mut()
            .unwrap()
            .staffs
            .head_coach_mut()
            .unwrap()
            .country_id = 0;
        let successor = assess(&country);
        assert!(familiar.place > successor.place && successor.place > unfamiliar.place);
        assert!(familiar.utility > unfamiliar.utility);
    }

    #[test]
    fn the_pitch_appraisal_reads_only_live_offers_from_other_buyers_for_his_shirt() {
        use crate::transfers::deal::NegotiationStatus;
        use crate::transfers::gate::appraisal::{OfferView, PlayerStance};
        use crate::transfers::gate::stance::OfferViewBuilder;
        let (mut country, date, opening, mut terms) = Fixture::world();
        terms.pitch = RecruitmentPitch::for_offer(&country, 1, 67, Some(opening), &terms, date).1;
        for (id, player, buyer, share, status) in [
            (1, 67, 1, 0.95, NegotiationStatus::Pending),
            (2, 67, 3, 0.9, NegotiationStatus::Rejected),
            (3, 68, 4, 1.0, NegotiationStatus::Pending),
            (4, 67, 5, 0.75, NegotiationStatus::Pending),
            (5, 67, 6, 0.60, NegotiationStatus::Countered),
        ] {
            let mut alternative = terms.clone();
            alternative.playing_time.as_mut().unwrap().share = share;
            let offer = TransferOffer::default().with_personal_terms(alternative);
            let mut talk =
                TransferNegotiation::new(id, player, 0, 2, buyer, offer, date, 0.5, 0.5, 25, 0.5);
            talk.status = status;
            country.transfer_market.negotiations.insert(id, talk);
        }
        let mut view = OfferView {
            buyer_club_id: 1,
            ..OfferView::neutral()
        };
        use crate::transfers::MarketMap;
        OfferViewBuilder::apply_terms(
            &mut view,
            &country,
            67,
            Some(&terms),
            &PlayerStance::neutral(),
            &MarketMap::default(),
        );
        assert_eq!(view.pitch, terms.pitch);
        assert_eq!(view.alternative_share, Some(0.75));
    }

    #[test]
    fn player_can_clarify_decline_or_continue_without_a_pledge() {
        let (country, date, id, mut terms) = Fixture::world();
        let mut pitch = RecruitmentPitch::for_offer(&country, 1, 67, Some(id), &terms, date)
            .1
            .unwrap();
        pitch.claim = PitchClaim::Compete(PlayerPositionType::Striker);
        pitch.importance = 0.8;
        terms.pitch = Some(pitch);
        let offer = TransferOffer::default().with_personal_terms(terms);
        let mut talk = TransferNegotiation::new(3, 67, 0, 2, 1, offer, date, 0.4, 0.5, 25, 0.5);
        talk.advance_to_personal_terms(date);
        let mut refused = talk.clone();
        RecruitmentPitch::reply(&mut refused, PitchResponse::Declined, date);
        RecruitmentPitch::reply(&mut refused, PitchResponse::Declined, date);
        assert_eq!(refused.pitch_replies.len(), 1);
        assert_eq!(refused.pitch_replies[0].pitch, pitch);
        assert!(RecruitmentPitch::clarify(&mut talk, date));
        assert!(!RecruitmentPitch::clarify(&mut talk, date));
        let clarified = talk
            .current_offer
            .personal_terms
            .as_ref()
            .unwrap()
            .pitch
            .unwrap();
        assert_eq!(
            clarified.claim,
            PitchClaim::PlayPosition(PlayerPositionType::Striker)
        );
        assert_eq!(clarified.manager_id, pitch.manager_id);
        RecruitmentPitch::remove_pledge(&mut talk, date);
        assert!(
            talk.current_offer
                .personal_terms
                .as_ref()
                .unwrap()
                .pitch
                .is_none()
        );
        assert_eq!(
            talk.pitch_replies[0].response,
            PitchResponse::RequestedClarity
        );
        assert_eq!(talk.pitch_replies[1].response, PitchResponse::OrdinaryTerms);
        assert_eq!(talk.pitch_replies[1].pitch, clarified);
    }

    #[test]
    fn a_cover_term_an_invitation_and_two_title_claims_have_different_endpoints() {
        let (mut country, date, id, mut terms) = Fixture::world();
        country.clubs[0].transfer_plan.transfer_requests[0].reason =
            TransferNeedReason::InjuryCoverLoan;
        let injured = &mut country.clubs[0].teams.main_mut().unwrap().players.players[0];
        injured.player_attributes.is_injured = true;
        injured.player_attributes.injury_days_remaining = 90;
        injured.player_attributes.recovery_days_remaining = 14;
        let mut recovering = injured.clone();
        recovering.id = 45;
        recovering.player_attributes.is_injured = false;
        recovering.player_attributes.injury_days_remaining = 0;
        recovering.player_attributes.recovery_days_remaining = 30;
        country.clubs[0]
            .teams
            .main_mut()
            .unwrap()
            .players
            .add(recovering);
        let ask = |country: &Country, terms: &PersonalTermsOffer| {
            RecruitmentPitch::for_offer(country, 1, 67, Some(id), terms, date)
                .1
                .unwrap()
        };
        let cover = ask(&country, &terms);
        assert_eq!(cover.until, date + Duration::days(104));
        assert!(
            matches!(cover.claim,PitchClaim::Start{injured_player:Some(44),share,..} if share==0.7)
        );
        terms.playing_time.as_mut().unwrap().share = 0.22;
        assert!(matches!(
            ask(&country, &terms).claim,
            PitchClaim::Compete(_)
        ));
        country.clubs[0].transfer_plan.transfer_requests[0].reason =
            TransferNeedReason::QualityUpgrade;
        country.clubs[0].board.season_targets = Some(SeasonTargets {
            expected_position: 2,
            ..Default::default()
        });
        let challenge = ask(&country, &terms);
        assert!(matches!(
            challenge.claim,
            PitchClaim::Challenge { league_id: 1, .. }
        ));
        country.clubs[0]
            .board
            .season_targets
            .as_mut()
            .unwrap()
            .expected_position = 1;
        country.clubs[0].teams.main_mut().unwrap().staffs.staffs[0]
            .attributes
            .ambition = 19.0;
        assert!(matches!(
            ask(&country, &terms).claim,
            PitchClaim::WinTitle { league_id: 1, .. }
        ));
        let joining = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let pitch = RecruitmentPitch::for_arrival(&country, 1, 67, Some(id), &terms, date, joining)
            .1
            .unwrap();
        assert_eq!(pitch.proposed_on, date);
        assert!(matches!(
            pitch.claim,
            PitchClaim::WinTitle { season: 2026, .. }
        ));
        assert!(pitch.until > joining);
    }
}
