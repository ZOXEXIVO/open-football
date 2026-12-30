use core::club::team::squad_life::SquadLadder;
pub mod routes;

use crate::{ApiResult, GameAppData};
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use core::club::player::calculators::WageCalculator;
use core::club::player::mind::SpellChange;
use core::club::player::transfer::ReleaseContext;
use core::country::result::transfers::{
    DeferredTransfer, GlobalFreeAgentPool, LoanEditError, TransferExecutor,
};
use core::shared::{Currency, CurrencyValue};
use core::transfers::deal::offer::PromisedSquadStatus;
use core::transfers::deal::reason::TransferReason;
use core::transfers::pipeline::approach::ApproachPass;
use core::transfers::{CompletedTransfer, TransferType};
use core::{Person, Player, PlayerSquadStatus, SimulatorData, Team};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct PlayerPathParam {
    pub player_id: u32,
}

/// Extended team info that includes club/team IDs for transfer history recording.
struct ExtTeamInfo {
    club_id: u32,
    team_id: u32,
    info: core::TeamInfo,
}

struct TeamLookup;

impl TeamLookup {
    fn by_indices(
        sim: &core::SimulatorData,
        ci: usize,
        coi: usize,
        cli: usize,
    ) -> Option<ExtTeamInfo> {
        let club = &sim.continents[ci].countries[coi].clubs[cli];
        let main_team = club
            .teams
            .teams
            .iter()
            .find(|t| t.team_type == core::TeamType::Main)
            .or(club.teams.teams.first())?;
        let league = main_team
            .league_id
            .and_then(|lid| sim.league(lid))
            .map(|l| (l.name.clone(), l.slug.clone()));
        Some(ExtTeamInfo {
            club_id: club.id,
            team_id: main_team.id,
            info: core::TeamInfo {
                name: main_team.name.clone(),
                slug: main_team.slug.clone(),
                reputation: main_team.reputation.world,
                league_name: league.as_ref().map(|l| l.0.clone()).unwrap_or_default(),
                league_slug: league.map(|l| l.1).unwrap_or_default(),
            },
        })
    }

    /// Stats-history identity of the team a player physically occupies
    /// (`teams[ti]`), mirroring the seeder's rule (`ClubSeedingContext::
    /// team_info_for`): Main / B / Second compete under their own brand, so
    /// they keep their own slug + league, while Reserve / U18..U23 squads
    /// alias to the club's Main team.
    ///
    /// The history layer keys every career spell by `team_slug`, so a release
    /// / transfer / loan must mark the player's OWN active spell departed. The
    /// plain `TeamLookup::by_indices` always returns the club Main team —
    /// correct for an aliased youth/Reserve player, but WRONG for a B/Second
    /// player: it leaves that player's real spell `departed_date: None`, so
    /// the projection treats it as the still-active spell and hides the
    /// genuinely-new destination club on the History page as phantom noise.
    fn source_history(
        sim: &core::SimulatorData,
        ci: usize,
        coi: usize,
        cli: usize,
        ti: usize,
    ) -> Option<core::TeamInfo> {
        let team = sim.continents[ci].countries[coi].clubs[cli]
            .teams
            .teams
            .get(ti)?;
        if !team.team_type.is_own_team() {
            // Aliased squad — same identity the seeder gave the spell: the
            // club's Main team.
            return Self::by_indices(sim, ci, coi, cli).map(|t| t.info);
        }
        let league = team
            .league_id
            .and_then(|lid| sim.league(lid))
            .map(|l| (l.name.clone(), l.slug.clone()));
        Some(core::TeamInfo {
            name: team.name.clone(),
            slug: team.slug.clone(),
            reputation: team.reputation.world,
            league_name: league.as_ref().map(|l| l.0.clone()).unwrap_or_default(),
            league_slug: league.map(|l| l.1).unwrap_or_default(),
        })
    }

    /// Reputation of the league a signing club's main team plays in — the
    /// input `WageCalculator` prices his new wage against. Missing data falls
    /// through to 0, which still produces a wage at the bottom of its scale.
    fn destination_league_reputation(
        sim: &core::SimulatorData,
        ci: usize,
        coi: usize,
        cli: usize,
    ) -> u16 {
        let country = &sim.continents[ci].countries[coi];
        country.clubs[cli]
            .teams
            .main()
            .and_then(|t| t.league_id)
            .and_then(|lid| country.leagues.leagues.iter().find(|l| l.id == lid))
            .map(|l| l.reputation)
            .unwrap_or(0)
    }
}

// ── Move on free ───────────────────────────────────────────────

/// The source side of a manual release, captured before the player leaves
/// the roster.
struct ReleaseSnapshot {
    ci: usize,
    coi: usize,
    cli: usize,
    ti: usize,
    from_info: core::TeamInfo,
    from_club_id: u32,
    from_team_id: u32,
    from_team_name: String,
    country_id: u32,
    country_reputation: u16,
    league_reputation: u16,
    team_reputation_world: u16,
}

impl ReleaseSnapshot {
    fn capture(sim: &core::SimulatorData, player_id: u32) -> Option<Self> {
        let (ci, coi, cli, ti) = sim.find_player_position(player_id)?;

        // Identity of the team the player actually plays for — a B/Second
        // player departs their own spell, not the club Main team.
        let from_info = TeamLookup::source_history(sim, ci, coi, cli, ti)?;

        // Physical-team identity for the transfer-history record (the same
        // source the automatic sweep stamps on its departures) plus the
        // reputation inputs the market-state snapshot needs — all captured
        // before the player leaves the roster.
        let country = &sim.continents[ci].countries[coi];
        let club = &country.clubs[cli];
        let team = &club.teams.teams[ti];
        let league_reputation = team
            .league_id
            .and_then(|lid| country.leagues.leagues.iter().find(|l| l.id == lid))
            .map(|l| l.reputation)
            .unwrap_or(country.reputation);

        Some(Self {
            ci,
            coi,
            cli,
            ti,
            from_info,
            from_club_id: club.id,
            from_team_id: team.id,
            from_team_name: team.name.clone(),
            country_id: country.id,
            country_reputation: country.reputation,
            league_reputation,
            team_reputation_world: team.reputation.world,
        })
    }

    fn take_player(&self, sim: &mut core::SimulatorData, player_id: u32) -> Option<core::Player> {
        sim.continents[self.ci].countries[self.coi].clubs[self.cli]
            .teams
            .teams[self.ti]
            .players
            .take_player(&player_id)
    }

    /// Market-state snapshot — the same `ReleaseContext` the automatic
    /// sweep stamps. Unlike the sweep (whose upstream pipelines already
    /// cleared the contract), the real contract is still present here, so
    /// salary and squad status are read off it; the sweep's wage-estimate
    /// fallback only covers a contractless edge case.
    fn seed_free_agent_market(&self, player: &mut core::Player, date: chrono::NaiveDate) {
        let club_score = (self.team_reputation_world as f32 / 10_000.0).clamp(0.0, 1.0);
        let last_salary = player
            .contract
            .as_ref()
            .map(|c| c.salary)
            .unwrap_or_else(|| {
                WageCalculator::expected_annual_wage(
                    player,
                    player.age(date),
                    club_score,
                    self.league_reputation,
                )
            });
        let last_squad_status = player
            .contract
            .as_ref()
            .map(|c| c.squad_status.clone())
            .unwrap_or(PlayerSquadStatus::FirstTeamSquadRotation);
        if player.free_agent_state().is_none() {
            player.enter_free_agent_market(ReleaseContext {
                date,
                last_club_id: Some(self.from_club_id),
                last_country_id: Some(self.country_id),
                last_country_reputation: self.country_reputation,
                last_league_reputation: self.league_reputation,
                last_club_reputation_score: club_score,
                last_salary,
                last_squad_status,
            });
        }
    }

    fn record_release(
        &self,
        sim: &mut SimulatorData,
        player: &core::Player,
        date: chrono::NaiveDate,
    ) {
        let completed = CompletedTransfer::new(
            player.id,
            player.full_name.to_string(),
            self.from_club_id,
            self.from_team_id,
            self.from_team_name.clone(),
            0,
            String::from("Free Agent"),
            date,
            CurrencyValue::new(0.0, Currency::Usd),
            TransferType::Free,
        )
        .with_reason(TransferReason::key("dec_reason_released_free"));
        sim.continents[self.ci].countries[self.coi]
            .transfer_market
            .transfer_history
            .push(completed);
    }
}

struct PlayerEditor;

impl PlayerEditor {
    /// Direct editor override: releases the player to the global free-agent
    /// pool unconditionally, deliberately bypassing the
    /// `AutomaticReleaseEligibility` gate the AI release pipelines must pass.
    /// Everything else matches the automatic sweep
    /// (`SimulatorData::sweep_released_to_free_agents`): the same
    /// `dec_reason_released_free` transfer-history entry, the same
    /// `ReleaseContext` market-state snapshot (so free-agent recruitment
    /// pressure and retirement logic treat the player identically), and the
    /// same release-flavoured cleanup of stale listings, team transfer
    /// lists, scouting interest, and live negotiations.
    ///
    /// Returns `false` when the player isn't rostered on any team.
    fn move_on_free(sim: &mut SimulatorData, player_id: u32) -> bool {
        let date = sim.date.date();
        let Some(snapshot) = ReleaseSnapshot::capture(sim, player_id) else {
            return false;
        };
        let Some(mut player) = snapshot.take_player(sim, player_id) else {
            return false;
        };

        // Snapshot in-flight competitive stats onto the source club's
        // career row before the player leaves it; otherwise those games
        // would later be misattributed to the destination — or, in the
        // global-pool path, to a synthetic "Free Agent" row.
        player.on_release(&snapshot.from_info, date);
        snapshot.seed_free_agent_market(&mut player, date);

        player.contract = None;
        player.contract_loan = None;
        // Canonical end-of-spell reset — the same one the AI release
        // sweep and transfer completion paths run: transient transfer
        // statuses (Lst / Loa / Frt / Req / Unh / ...) plus happiness.
        player.reset_on_club_change();
        player.on_spell_change(SpellChange::release(snapshot.from_club_id), 0, date);

        snapshot.record_release(sim, &player, date);
        sim.free_agents.push(player);

        // The departed player must vanish from every market surface — open
        // listings end Cancelled, team transfer lists drop their rows,
        // scouting interest is cleared, live negotiations are rejected —
        // exactly like the automatic sweep's release cleanup.
        ApproachPass::cleanup_player_release_interest(sim, player_id);

        sim.reconcile_indexes();
        true
    }
}

pub struct PlayerActions;

impl PlayerActions {
    /// The answer to an action that either applies or finds nothing to act on.
    fn applied(applied: Option<bool>) -> StatusCode {
        if applied == Some(true) {
            StatusCode::OK
        } else {
            StatusCode::NOT_FOUND
        }
    }

    pub async fn move_on_free_action(
        State(state): State<GameAppData>,
        Path(params): Path<PlayerPathParam>,
    ) -> ApiResult<StatusCode> {
        let moved = state
            .world
            .edit(move |sim| PlayerEditor::move_on_free(sim, params.player_id))
            .await?;
        Ok(Self::applied(moved))
    }

    // ── Clear unhappy ──────────────────────────────────────────────

    pub async fn clear_unhappy_action(
        State(state): State<GameAppData>,
        Path(params): Path<PlayerPathParam>,
    ) -> ApiResult<StatusCode> {
        let cleared = state
            .world
            .edit(move |sim| PlayerEditor::clear_unhappy(sim, params.player_id))
            .await?;
        Ok(Self::applied(cleared))
    }

    // ── Toggle force match selection ───────────────────────────────

    pub async fn toggle_force_match_selection_action(
        State(state): State<GameAppData>,
        Path(params): Path<PlayerPathParam>,
    ) -> ApiResult<StatusCode> {
        let toggled = state
            .world
            .edit(move |sim| PlayerEditor::toggle_force_match_selection(sim, params.player_id))
            .await?;
        Ok(Self::applied(toggled))
    }

    // ── Clear injury ────────────────────────────────────────────────

    pub async fn clear_injury_action(
        State(state): State<GameAppData>,
        Path(params): Path<PlayerPathParam>,
    ) -> ApiResult<StatusCode> {
        let cleared = state
            .world
            .edit(move |sim| PlayerEditor::clear_injury(sim, params.player_id))
            .await?;
        Ok(Self::applied(cleared))
    }

    // ── Cancel loan ─────────────────────────────────────────────────
}

impl PlayerEditor {
    fn clear_unhappy(sim: &mut SimulatorData, player_id: u32) -> bool {
        let Some(player) = sim.player_mut(player_id) else {
            return false;
        };
        player.statuses.remove(core::PlayerStatusType::Unh);
        player.happiness.clear();
        true
    }

    fn toggle_force_match_selection(sim: &mut SimulatorData, player_id: u32) -> bool {
        let Some(player) = sim.player_mut(player_id) else {
            return false;
        };
        player.is_force_match_selection = !player.is_force_match_selection;
        true
    }

    fn clear_injury(sim: &mut SimulatorData, player_id: u32) -> bool {
        let Some(player) = sim.player_mut(player_id) else {
            return false;
        };
        player.player_attributes.is_injured = false;
        player.player_attributes.injury_days_remaining = 0;
        player.player_attributes.injury_type = None;
        player.player_attributes.recovery_days_remaining = 0;
        true
    }
}

/// Direct editor override: ends a player's loan early and sends him back to
/// the club that owns him. Returns `false` when he is not out on loan, or
/// either club cannot be found.
impl PlayerEditor {
    fn cancel_loan(sim: &mut SimulatorData, player_id: u32) -> bool {
        sim.cancel_player_loan(player_id)
    }
}

impl PlayerActions {
    pub async fn cancel_loan_action(
        State(state): State<GameAppData>,
        Path(params): Path<PlayerPathParam>,
    ) -> ApiResult<StatusCode> {
        let cancelled = state
            .world
            .edit(move |sim| PlayerEditor::cancel_loan(sim, params.player_id))
            .await?;
        Ok(Self::applied(cancelled))
    }
}

// ── Change contract ─────────────────────────────────────────────

/// ISO date the `<input type="date">` in the edit dialog speaks.
const DATE_FMT: &str = "%Y-%m-%d";

/// Terms as the edit dialog needs them: ISO dates an `<input type="date">`
/// takes verbatim and raw salaries a number field round-trips, rather than
/// the formatted money the contract page renders.
#[derive(Serialize)]
pub struct ContractTermsDto {
    pub salary: u32,
    pub expiration: String,
    /// Present only while the player is out on loan — the borrowing club's
    /// own deal, which the dialog edits in a second form under the first.
    pub loan: Option<LoanTermsDto>,
    /// Today in the game world, so the dialog can floor both date pickers.
    pub today: String,
}

#[derive(Serialize)]
pub struct LoanTermsDto {
    pub salary: u32,
    pub expiration: String,
}

impl PlayerActions {
    pub async fn contract_terms_action(
        State(state): State<GameAppData>,
        Path(params): Path<PlayerPathParam>,
    ) -> impl IntoResponse {
        let world = state.world.snapshot();

        let sim = match world.as_deref() {
            Some(data) => data,
            None => return StatusCode::NOT_FOUND.into_response(),
        };

        let player = match sim.player(params.player_id) {
            Some(p) => p,
            None => return StatusCode::NOT_FOUND.into_response(),
        };

        // A free agent has nothing to edit — the menu already hides the item,
        // this is the same answer for anyone who calls the endpoint anyway.
        let contract = match player.contract.as_ref() {
            Some(c) => c,
            None => return StatusCode::NOT_FOUND.into_response(),
        };

        Json(ContractTermsDto {
            salary: contract.salary,
            expiration: contract.expiration.format(DATE_FMT).to_string(),
            loan: player.contract_loan.as_ref().map(|l| LoanTermsDto {
                salary: player.roster_wage(),
                expiration: l.expiration.format(DATE_FMT).to_string(),
            }),
            today: sim.date.date().format(DATE_FMT).to_string(),
        })
        .into_response()
    }
}

#[derive(Deserialize)]
pub struct ChangeContractRequest {
    pub expiration: String,
    pub salary: u32,
    /// Both loan fields are sent together or not at all — the dialog only
    /// grows the second form for a player who is actually out on loan.
    pub loan_expiration: Option<String>,
    pub loan_salary: Option<u32>,
}

impl PlayerActions {
    pub async fn change_contract_action(
        State(state): State<GameAppData>,
        Path(params): Path<PlayerPathParam>,
        Json(body): Json<ChangeContractRequest>,
    ) -> ApiResult<StatusCode> {
        let Ok(expiration) = NaiveDate::parse_from_str(&body.expiration, DATE_FMT) else {
            return Ok(StatusCode::BAD_REQUEST);
        };

        let loan_expiration = match body.loan_expiration.as_deref() {
            Some(raw) => match NaiveDate::parse_from_str(raw, DATE_FMT) {
                Ok(date) => Some(date),
                Err(_) => return Ok(StatusCode::BAD_REQUEST),
            },
            None => None,
        };

        let changed = state
            .world
            .edit(move |sim| {
                PlayerEditor::change_contract(
                    sim,
                    params.player_id,
                    &body,
                    expiration,
                    loan_expiration,
                )
            })
            .await?;
        Ok(changed.unwrap_or(StatusCode::NOT_FOUND))
    }
}

impl PlayerEditor {
    fn change_contract(
        sim: &mut SimulatorData,
        player_id: u32,
        body: &ChangeContractRequest,
        expiration: NaiveDate,
        loan_expiration: Option<NaiveDate>,
    ) -> StatusCode {
        let today = sim.date.date();

        // A deal that has already run out is not a deal — the expiry pass
        // would release the player on the next tick and the edit would
        // read as having done nothing. Both dates are checked before
        // anything is written, so a bad loan date can't leave the club
        // contract changed behind a 400.
        if expiration <= today || loan_expiration.is_some_and(|d| d <= today) {
            return StatusCode::BAD_REQUEST;
        }

        let player = match sim.player_mut(player_id) {
            Some(p) => p,
            None => return StatusCode::NOT_FOUND,
        };

        let contract = match player.contract.as_mut() {
            Some(c) => c,
            None => return StatusCode::NOT_FOUND,
        };

        contract.salary = body.salary;
        contract.expiration = expiration;

        if let Some(loan) = player.contract_loan.as_mut() {
            if let Some(loan_expiration) = loan_expiration {
                // A loan hangs off the parent deal and cannot outlive it:
                // the day the contract ends the player is a free agent and
                // there is nothing left for the borrowing club to hold.
                loan.expiration = loan_expiration.min(expiration);
            }
            loan.set_loan_wage(body.loan_salary.unwrap_or(loan.salary), contract.salary);
        }

        player.on_contract_terms_changed();
        StatusCode::OK
    }
}

// ── Player value ────────────────────────────────────────────────

#[derive(Serialize)]
pub struct PlayerValueDto {
    pub value: u32,
}

impl PlayerActions {
    pub async fn value_action(
        State(state): State<GameAppData>,
        Path(params): Path<PlayerPathParam>,
    ) -> impl IntoResponse {
        let world = state.world.snapshot();
        let Some(sim) = world.as_deref() else {
            return StatusCode::NOT_FOUND.into_response();
        };
        if sim.player(params.player_id).is_none() {
            return StatusCode::NOT_FOUND.into_response();
        }

        let value = sim
            .player_with_team(params.player_id)
            .map(|(player, team)| Self::market_value(sim, player, team))
            .unwrap_or(0);
        Json(PlayerValueDto { value }).into_response()
    }

    fn market_value(sim: &SimulatorData, player: &Player, team: &Team) -> u32 {
        let league_reputation = team
            .league_id
            .and_then(|lid| sim.league(lid))
            .map(|l| l.reputation)
            .unwrap_or(0);

        player
            .value(
                sim.date.date(),
                league_reputation,
                team.reputation.market_value_score(),
            )
            .max(0.0)
            .round() as u32
    }
}

// ── Transfer ────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct TransferRequest {
    pub to_club_id: u32,
    pub fee: Option<u32>,
}

struct TransferPlan {
    dci: usize,
    dcoi: usize,
    dcli: usize,
    dest: ExtTeamInfo,
    seller: Option<(u32, ExtTeamInfo)>,
    player_name: String,
    role: PlayerSquadStatus,
}

impl TransferPlan {
    fn build(
        sim: &mut SimulatorData,
        player_id: u32,
        to_club_id: u32,
        date: chrono::NaiveDate,
    ) -> Result<Self, StatusCode> {
        let (dci, dcoi, dcli, dti) = sim
            .find_club_main_team(to_club_id)
            .ok_or(StatusCode::NOT_FOUND)?;
        let dest = TeamLookup::by_indices(sim, dci, dcoi, dcli).ok_or(StatusCode::NOT_FOUND)?;
        let seller = Self::seller(sim, player_id, to_club_id)?;
        let (player_name, role) =
            Self::destination_role(sim, player_id, &seller, (dci, dcoi, dcli, dti), date)?;

        Ok(Self {
            dci,
            dcoi,
            dcli,
            dest,
            seller,
            player_name,
            role,
        })
    }

    /// The selling side: the club that owns him, or nobody for a man in the
    /// free-agent pool. Only the club that owns a player can sell him, so a
    /// player out on loan and a move to the club he is already at are
    /// refused with nothing changed.
    fn seller(
        sim: &SimulatorData,
        player_id: u32,
        to_club_id: u32,
    ) -> Result<Option<(u32, ExtTeamInfo)>, StatusCode> {
        let Some((ci, coi, cli, _)) = sim.find_player_position(player_id) else {
            return Ok(None);
        };
        let source = TeamLookup::by_indices(sim, ci, coi, cli).ok_or(StatusCode::NOT_FOUND)?;
        let unavailable = sim
            .player(player_id)
            .is_some_and(|p| p.is_on_loan() || p.future_purchase.is_some());
        if unavailable || source.club_id == to_club_id {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok(Some((sim.continents[ci].countries[coi].id, source)))
    }

    /// The role the destination's depth chart gives him, read before he
    /// arrives. It goes onto the contract as the promise, so the plan his
    /// new club writes is formed from the role the UI shows.
    fn destination_role(
        sim: &SimulatorData,
        player_id: u32,
        seller: &Option<(u32, ExtTeamInfo)>,
        dest_pos: (usize, usize, usize, usize),
        date: chrono::NaiveDate,
    ) -> Result<(String, PlayerSquadStatus), StatusCode> {
        let (dci, dcoi, dcli, dti) = dest_pos;
        let player = match seller {
            Some(_) => sim.player(player_id),
            None => sim.free_agents.iter().find(|p| p.id == player_id),
        }
        .ok_or(StatusCode::NOT_FOUND)?;
        let dest_team = &sim.continents[dci].countries[dcoi].clubs[dcli].teams.teams[dti];
        let group = player.position().position_group();
        let ladder = SquadLadder::on(dest_team, date);
        let role = ladder
            .assess(player)
            .map_or(PlayerSquadStatus::NotYetSet, |level| {
                if dest_team.team_type.owns_squad_status() {
                    ladder.arrival_status(level, player.age(date), group)
                } else {
                    let mut levels = ladder.group(group).to_vec();
                    levels.push(level);
                    PlayerSquadStatus::calculate_for_team(
                        dest_team.team_type,
                        &PlayerSquadStatus::NotYetSet,
                        level,
                        player.age(date),
                        group,
                        &levels,
                    )
                }
            });
        Ok((player.full_name.to_string(), role))
    }

    fn complete(
        self,
        sim: &mut SimulatorData,
        player_id: u32,
        to_club_id: u32,
        fee: f64,
        date: chrono::NaiveDate,
    ) -> bool {
        let (selling_country_id, selling_club_id) = match &self.seller {
            Some((country_id, source)) => (*country_id, source.club_id),
            None => (0, 0),
        };
        let transfer = DeferredTransfer::unnegotiated(
            player_id,
            selling_country_id,
            selling_club_id,
            sim.continents[self.dci].countries[self.dcoi].id,
            to_club_id,
            fee,
            TeamLookup::destination_league_reputation(sim, self.dci, self.dcoi, self.dcli),
            PromisedSquadStatus::of_status(&self.role),
        );
        let completed = match self.seller {
            Some(_) => TransferExecutor::editor_transfer(sim, &transfer, date),
            None => GlobalFreeAgentPool::editor_signing(sim, &transfer, date),
        };
        if !completed {
            return false;
        }

        let entry = match self.seller {
            Some((_, source)) => CompletedTransfer::new(
                player_id,
                self.player_name,
                source.club_id,
                source.team_id,
                source.info.name,
                self.dest.club_id,
                self.dest.info.name,
                date,
                CurrencyValue::new(fee, Currency::Usd),
                if fee > 0.0 {
                    TransferType::Permanent
                } else {
                    TransferType::Free
                },
            ),
            None => CompletedTransfer::new(
                player_id,
                self.player_name,
                0,
                0,
                String::from("Free Agent"),
                self.dest.club_id,
                self.dest.info.name,
                date,
                CurrencyValue::new(0.0, Currency::Usd),
                TransferType::Free,
            ),
        };
        // Convention (matches the AI pipeline at `transfers/market.rs`): a
        // transfer-history entry lives in the *buying* country only. Pushing
        // to both sides would double-render on the buying team's transfer
        // page, which iterates every country's history to make foreign sales
        // visible.
        sim.continents[self.dci].countries[self.dcoi]
            .transfer_market
            .transfer_history
            .push(entry.with_reason(TransferReason::key("signing_reason_manual")));

        true
    }
}

impl PlayerEditor {
    /// Direct editor move: the player joins `to_club_id` permanently, stated
    /// as a fact rather than put as a request. It completes through the
    /// signing path the simulation's own transfers use. The editor bypasses
    /// age, international clearance, window, negotiation, budget and squad
    /// room checks for this move.
    ///
    /// Only the club that owns a player can sell him, so a player out on loan
    /// and a move to the club he is already at are refused with nothing
    /// changed. An unknown player or club is a 404.
    fn transfer(sim: &mut SimulatorData, player_id: u32, to_club_id: u32, fee: f64) -> StatusCode {
        let date = sim.date.date();
        let plan = match TransferPlan::build(sim, player_id, to_club_id, date) {
            Ok(plan) => plan,
            Err(status) => return status,
        };
        let fee = if plan.seller.is_some() { fee } else { 0.0 };
        if !plan.complete(sim, player_id, to_club_id, fee, date) {
            // The plan already resolved the player and both sides of the move.
            return StatusCode::BAD_REQUEST;
        }

        sim.reconcile_indexes();
        StatusCode::OK
    }
}

impl PlayerActions {
    pub async fn transfer_action(
        State(state): State<GameAppData>,
        Path(params): Path<PlayerPathParam>,
        Json(body): Json<TransferRequest>,
    ) -> ApiResult<StatusCode> {
        let fee = body.fee.unwrap_or(0) as f64;
        let transferred = state
            .world
            .edit(move |sim| PlayerEditor::transfer(sim, params.player_id, body.to_club_id, fee))
            .await?;
        Ok(transferred.unwrap_or(StatusCode::NOT_FOUND))
    }
}

// ── Loan ────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct LoanRequest {
    pub to_club_id: u32,
    pub seasons: Option<u32>,
}

impl PlayerEditor {
    fn loan(
        sim: &mut SimulatorData,
        player_id: u32,
        to_club_id: u32,
        seasons: Option<u32>,
    ) -> StatusCode {
        match TransferExecutor::editor_loan(sim, player_id, to_club_id, seasons.unwrap_or(1)) {
            Ok(()) => StatusCode::OK,
            Err(LoanEditError::NotFound) => StatusCode::NOT_FOUND,
            Err(LoanEditError::InvalidLoan) => StatusCode::BAD_REQUEST,
        }
    }
}

impl PlayerActions {
    pub async fn loan_action(
        State(state): State<GameAppData>,
        Path(params): Path<PlayerPathParam>,
        Json(body): Json<LoanRequest>,
    ) -> ApiResult<StatusCode> {
        let loaned = state
            .world
            .edit(move |sim| {
                PlayerEditor::loan(sim, params.player_id, body.to_club_id, body.seasons)
            })
            .await?;
        Ok(loaned.unwrap_or(StatusCode::NOT_FOUND))
    }
}

// ── List clubs (for dropdowns) ──────────────────────────────────

#[derive(Serialize)]
pub struct ClubListItem {
    pub id: u32,
    pub name: String,
    pub country: String,
}

#[derive(Deserialize)]
pub struct ClubsQuery {
    pub q: Option<String>,
    pub exclude: Option<u32>,
}

impl PlayerActions {
    pub async fn list_clubs_action(
        State(state): State<GameAppData>,
        Query(query): Query<ClubsQuery>,
    ) -> Json<Vec<ClubListItem>> {
        let world = state.world.snapshot();

        let mut clubs = Vec::new();
        let exclude_id = query.exclude.unwrap_or(0);

        if let Some(sim) = world.as_deref() {
            let filter = query.q.as_deref().unwrap_or("").to_lowercase();
            for continent in &sim.continents {
                for country in &continent.countries {
                    for club in &country.clubs {
                        if club.id == exclude_id {
                            continue;
                        }
                        if filter.is_empty() || club.name.to_lowercase().contains(&filter) {
                            clubs.push(ClubListItem {
                                id: club.id,
                                name: club.name.clone(),
                                country: country.name.clone(),
                            });
                        }
                    }
                }
            }
        }

        clubs.sort_by(|a, b| a.name.cmp(&b.name));
        Json(clubs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::get::tests::ProfileFixture;
    use crate::shared::performance_fixture::PerformanceFixture;
    use axum::body::Body;
    use axum::http::Request;
    use axum::http::StatusCode;
    use chrono::Duration;
    use chrono::{NaiveDate, NaiveTime};
    use core::PlayerClubContract;
    use core::club::ClubAcademy;
    use core::club::board::mandate::{MandateAuthor, MandateExit, MandatePurpose, SigningMandate};
    use core::club::board::targets::SeasonTargets;
    use core::club::player::builder::PlayerBuilder;
    use core::competitions::global::GlobalCompetitions;
    use core::continent::Continent;
    use core::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use core::shared::Location;
    use core::shared::fullname::FullName;
    use core::transfers::{TransferListing, TransferListingStatus, TransferListingType};
    use core::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, Country, PersonAttributes,
        Player, PlayerAttributes, PlayerCollection, PlayerFieldPositionGroup, PlayerPlan,
        PlayerPosition, PlayerPositionType, PlayerPositions, PlayerSkills, StaffCollection,
        TeamBuilder, TeamCollection, TeamReputation, TeamType, TrainingSchedule, TransferItem,
    };
    use std::sync::Arc;
    use tokio::runtime::Builder;
    use tower::ServiceExt;

    /// World fixture for the manual-release action: one country (id 1)
    /// with one league (id 1), one club (id 100) whose Main team (id 10)
    /// rosters a single contracted player (id 1, salary 80k,
    /// MainBackupPlayer).
    struct Fixture;

    impl Fixture {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 6, 12).unwrap()
        }

        fn sim() -> SimulatorData {
            let attrs = PlayerAttributes {
                current_ability: 90,
                potential_ability: 90,
                ..Default::default()
            };
            let mut contract =
                PlayerClubContract::new(80_000, NaiveDate::from_ymd_opt(2027, 6, 30).unwrap());
            contract.squad_status = PlayerSquadStatus::MainBackupPlayer;
            let player = PlayerBuilder::new()
                .id(1)
                .full_name(FullName::new("Test".to_string(), "Player".to_string()))
                .birth_date(NaiveDate::from_ymd_opt(1996, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 20,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(contract))
                .build()
                .unwrap();
            let team = TeamBuilder::new()
                .id(10)
                .league_id(Some(1))
                .club_id(100)
                .name("Main".to_string())
                .slug("main".to_string())
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(vec![player]))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(500, 500, 4_000))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap();
            let club = Club::new(
                100,
                "Club".to_string(),
                Location::new(1),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![team]),
                ClubFacilities::default(),
            );
            let league = League::new(
                1,
                "L".to_string(),
                "l".to_string(),
                1,
                500,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            );
            let country = Country::builder()
                .id(1)
                .code("EN".to_string())
                .slug("en".to_string())
                .name("England".to_string())
                .continent_id(1)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![club])
                .build()
                .unwrap();
            let continent = Continent::new(1, "Europe".to_string(), vec![country], Vec::new());
            SimulatorData::new(
                Self::date().and_hms_opt(12, 0, 0).unwrap(),
                vec![continent],
                GlobalCompetitions::new(Vec::new()),
            )
        }
    }

    #[test]
    fn move_on_free_seeds_market_state_history_and_cleanup() {
        let mut sim = Fixture::sim();
        // Stale market state pointing at the player: an open country
        // listing and a team transfer-list row.
        sim.continents[0].countries[0]
            .transfer_market
            .add_listing(TransferListing::new(
                1,
                100,
                10,
                CurrencyValue::new(250_000.0, Currency::Usd),
                Fixture::date(),
                TransferListingType::Transfer,
            ));
        sim.continents[0].countries[0].clubs[0].teams.teams[0]
            .transfer_list
            .add(TransferItem::new(
                1,
                CurrencyValue::new(250_000.0, Currency::Usd),
            ));

        assert!(PlayerEditor::move_on_free(&mut sim, 1));

        let released = sim
            .free_agents
            .iter()
            .find(|p| p.id == 1)
            .expect("manual release must move the player into the global pool");
        assert!(released.contract.is_none());
        let state = released
            .free_agent_state()
            .expect("manual release must seed the free-agent market state");
        assert_eq!(state.last_club_id, Some(100));
        assert_eq!(
            state.last_salary, 80_000,
            "the real contract salary is carried, not an estimate"
        );
        assert!(matches!(
            state.last_squad_status,
            PlayerSquadStatus::MainBackupPlayer
        ));
        assert_eq!(state.free_since, Fixture::date());

        let country = &sim.continents[0].countries[0];
        let entry = country
            .transfer_market
            .transfer_history
            .iter()
            .find(|t| t.player_id == 1)
            .expect("manual release must record transfer history");
        assert_eq!(entry.reason.key, "dec_reason_released_free");
        assert_eq!(entry.from_club_id, 100);

        // Same release-flavoured cleanup the automatic sweep runs.
        let listing = country
            .transfer_market
            .listings
            .iter()
            .find(|l| l.player_id == 1)
            .unwrap();
        assert_eq!(
            listing.status,
            TransferListingStatus::Cancelled,
            "the stale listing must end Cancelled, not stay Available"
        );
        assert!(
            country.clubs[0].teams.teams[0]
                .transfer_list
                .listed_player_ids()
                .is_empty(),
            "the team transfer list must drop the released player"
        );
    }

    #[test]
    fn move_on_free_unknown_player_is_rejected() {
        let mut sim = Fixture::sim();
        assert!(!PlayerEditor::move_on_free(&mut sim, 999));
        assert!(sim.free_agents.is_empty());
    }

    #[test]
    fn a_cleared_injury_is_in_the_next_snapshot() {
        let mut sim = Fixture::sim();
        let attributes = &mut sim.player_mut(1).unwrap().player_attributes;
        attributes.is_injured = true;
        attributes.injury_days_remaining = 12;
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let _runtime_guard = runtime.enter();
        let i18n = Arc::new(crate::I18nManager::new());
        let state = GameAppData {
            database: Arc::new(database::DatabaseLoader::load()),
            world: crate::World::start(Some(sim), Arc::clone(&i18n)),
            news_i18n: Arc::new(crate::NewsI18nManager::new()),
            events_i18n: Arc::new(crate::EventI18nManager::new(&i18n)),
            i18n,
            workers: crate::WorkerRegistry::empty(),
            ai: crate::AiConfig::new(),
        };
        let app = routes::PlayerActionsRoutes::create().with_state(state.clone());
        let request = Request::post("/api/players/1/clear-injury")
            .body(Body::empty())
            .unwrap();

        let response = runtime.block_on(app.oneshot(request)).unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let world = state.world.snapshot().unwrap();
        let attributes = &world.player(1).unwrap().player_attributes;
        assert!(!attributes.is_injured);
        assert_eq!(attributes.injury_days_remaining, 0);
    }

    /// World fixture for the manual transfer: one league (id 1) and three
    /// clubs — the owner (100, Main team 10), the buyer (200, Main team 20)
    /// and a borrower (300, Main team 30). Player 1, a thirty-year-old
    /// central midfielder, belongs to the owner on a mandate its board paid
    /// for. The buyer fields two better midfielders, so its depth chart
    /// makes him a first-team regular.
    struct TransferFixture;

    impl TransferFixture {
        const OWNER: u32 = 100;
        const BUYER: u32 = 200;
        const BORROWER: u32 = 300;
        const FEE: f64 = 2_500_000.0;

        fn midfielder(id: u32, ability: u8) -> Player {
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Test".to_string(), format!("Player{id}")))
                .birth_date(NaiveDate::from_ymd_opt(1996, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 20,
                    }],
                })
                .player_attributes(PlayerAttributes {
                    current_ability: ability,
                    potential_ability: ability,
                    ..Default::default()
                })
                .contract(Some(PlayerClubContract::new(
                    80_000,
                    NaiveDate::from_ymd_opt(2028, 6, 30).unwrap(),
                )))
                .build()
                .unwrap();
            for week in 1..=8 {
                let date = Fixture::date() - Duration::weeks(week);
                PerformanceFixture::played(
                    &mut player,
                    date,
                    &format!("season-{id}-{week}"),
                    6.5 + (f32::from(ability) - 93.0) / 23.0,
                );
            }
            player
        }

        /// The owner's own purchase, a season and more into its mandate.
        fn bought_by_owner() -> Player {
            let mut player = Self::midfielder(1, 90);
            let issued = Fixture::date() - Duration::days(400);
            player.plan = Some(PlayerPlan::from_mandate(
                SigningMandate::new(
                    MandatePurpose::Starter,
                    PlayerFieldPositionGroup::Midfielder,
                    29,
                    issued,
                    MandateAuthor::Board,
                )
                .with_money(4_000_000.0, 960_000.0),
                issued,
            ));
            player
        }

        fn club(id: u32, team_id: u32, players: Vec<Player>) -> Club {
            let team = TeamBuilder::new()
                .id(team_id)
                .league_id(Some(1))
                .club_id(id)
                .name(format!("Main{id}"))
                .slug(format!("main-{id}"))
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(500, 500, 4_000))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap();
            Club::new(
                id,
                format!("Club{id}"),
                Location::new(1),
                ClubFinances::new(50_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![team]),
                ClubFacilities::default(),
            )
        }

        fn world(owner: Vec<Player>, borrower: Vec<Player>) -> SimulatorData {
            let buyer = vec![Self::midfielder(21, 120), Self::midfielder(22, 120)];
            let league = League::new(
                1,
                "L".to_string(),
                "l".to_string(),
                1,
                500,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            );
            let country = Country::builder()
                .id(1)
                .code("EN".to_string())
                .slug("en".to_string())
                .name("England".to_string())
                .continent_id(1)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![
                    Self::club(Self::OWNER, 10, owner),
                    Self::club(Self::BUYER, 20, buyer),
                    Self::club(Self::BORROWER, 30, borrower),
                ])
                .build()
                .unwrap();
            let continent = Continent::new(1, "Europe".to_string(), vec![country], Vec::new());
            SimulatorData::new(
                Fixture::date().and_hms_opt(12, 0, 0).unwrap(),
                vec![continent],
                GlobalCompetitions::new(Vec::new()),
            )
        }

        fn check_loan_pages(mut sim: SimulatorData, slug: &str, date: NaiveDate) {
            use crate::routes::ServerRoutes;
            use crate::{
                AiConfig, EventI18nManager, I18nManager, NewsI18nManager, WorkerRegistry, World,
            };
            use axum::body::to_bytes;
            use core::r#match::{MatchResult, MatchResultRaw, PlayerMatchEndStats, Score};
            use database::DatabaseLoader;
            sim.date = date.and_hms_opt(12, 0, 0).unwrap();
            let league = sim.league_mut(1).unwrap();
            for week in 0..5 {
                let mut raw = MatchResultRaw::with_match_time(90 * 60_000);
                raw.left_team_players.team_id = 32;
                raw.left_team_players.main.push(501);
                raw.right_team_players.team_id = 20;
                raw.player_stats.insert(
                    501,
                    PlayerMatchEndStats::neutral(PlayerFieldPositionGroup::Midfielder, 90, 7.5),
                );
                league.matches.push(
                    MatchResult {
                        id: format!("youth-{week}"),
                        league_id: 1,
                        league_slug: league.slug.clone(),
                        home_team_id: 32,
                        away_team_id: 20,
                        details: Some(raw),
                        score: Score::new(32, 20),
                        friendly: true,
                    },
                    date - Duration::weeks(week),
                );
            }
            Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
                let i18n = Arc::new(I18nManager::new());
                let state = GameAppData {
                    database: Arc::new(DatabaseLoader::load()),
                    world: World::start(Some(sim), Arc::clone(&i18n)),
                    events_i18n: Arc::new(EventI18nManager::new(&i18n)),
                    news_i18n: Arc::new(NewsI18nManager::new()), i18n,
                    workers: WorkerRegistry::empty(), ai: AiConfig::new(),
                };
                let app = ServerRoutes::create().with_state(state);
                for (path, snippets) in [
                    (format!("/en/players/{slug}"), vec!["Borrower U20", "loan-in", "/en/teams/main-100"]),
                    (format!("/en/players/{slug}/contract"), vec!["Loan Wage", "Wage contribution", "Loan Expiry"]),
                    ("/en/teams/borrower-32".into(), vec!["data-player-id=\"501\" class=\"sq-loan-in sq-force-pick"]),
                    (format!("/en/players/{slug}/events"), vec!["Moved because his position was covered", "Main300", "Borrower U20"]),
                    ("/en/leagues/en/l".into(), vec!["class=\"ps-team\"><a href=\"/en/teams/borrower-32\">Borrower U20</a>", "class=\"ps-apps\">5"]),
                ] {
                    let request = Request::get(&path).body(Body::empty()).unwrap();
                    let response = app.clone().oneshot(request).await.unwrap();
                    assert_eq!(response.status(),StatusCode::OK,"{path}");
                    let html = String::from_utf8(to_bytes(response.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap();
                    if path.ends_with("/contract") {
                        assert!(!html.contains(">Match fee<"));
                    }
                    for snippet in snippets { assert!(html.contains(snippet), "{path} missing {snippet}"); }
                }
            });
        }

        fn sim() -> SimulatorData {
            Self::world(vec![Self::bought_by_owner()], Vec::new())
        }

        fn international_youth_move() -> SimulatorData {
            let mut player = Self::midfielder(1, 90);
            player.birth_date = NaiveDate::from_ymd_opt(2010, 1, 1).unwrap();
            let mut sim = Self::world(vec![player], Vec::new());
            let mut buyer = sim.continents[0].countries[0].clubs.remove(1);
            buyer.teams.main_mut().unwrap().league_id = None;
            let italy = Country::builder()
                .id(2)
                .code("IT".into())
                .slug("italy".into())
                .name("Italy".into())
                .continent_id(1)
                .leagues(LeagueCollection::new(Vec::new()))
                .clubs(vec![buyer])
                .build()
                .unwrap();
            sim.continents[0].countries.push(italy);
            sim.reconcile_indexes();
            sim.initialize_registration();
            sim
        }

        /// The same player, out on loan at the borrower.
        fn sim_on_loan() -> SimulatorData {
            let mut loanee = Self::bought_by_owner();
            if let Some(parent) = loanee.contract.as_mut() {
                parent.loan_to_club_id = Some(Self::BORROWER);
            }
            loanee.contract_loan = Some(PlayerClubContract::new_loan(
                40_000,
                NaiveDate::from_ymd_opt(2027, 5, 31).unwrap(),
                Self::OWNER,
                10,
                Self::BORROWER,
            ));
            Self::world(Vec::new(), vec![loanee])
        }

        fn club_of(sim: &SimulatorData, club_id: u32) -> &Club {
            sim.continents[0].countries[0]
                .clubs
                .iter()
                .find(|c| c.id == club_id)
                .unwrap()
        }

        fn club_of_mut(sim: &mut SimulatorData, club_id: u32) -> &mut Club {
            sim.continents[0].countries[0]
                .clubs
                .iter_mut()
                .find(|c| c.id == club_id)
                .unwrap()
        }

        fn held_by(sim: &SimulatorData, club_id: u32, player_id: u32) -> Option<&Player> {
            Self::club_of(sim, club_id)
                .teams
                .teams
                .iter()
                .flat_map(|t| t.players.players.iter())
                .find(|p| p.id == player_id)
        }

        fn history_row(sim: &SimulatorData, player_id: u32) -> Option<&CompletedTransfer> {
            sim.continents[0].countries[0]
                .transfer_market
                .transfer_history
                .iter()
                .find(|t| t.player_id == player_id)
        }

        fn get_value(
            sim: SimulatorData,
            player_id: u32,
        ) -> (StatusCode, Option<serde_json::Value>) {
            use crate::{
                AiConfig, EventI18nManager, GameAppData, I18nManager, NewsI18nManager,
                WorkerRegistry, World,
            };
            use axum::body::to_bytes;
            use database::DatabaseLoader;
            use std::sync::Arc;

            let runtime = Builder::new_current_thread().enable_all().build().unwrap();
            let _runtime_guard = runtime.enter();
            let i18n = Arc::new(I18nManager::new());
            let state = GameAppData {
                database: Arc::new(DatabaseLoader::load()),
                world: World::start(Some(sim), Arc::clone(&i18n)),
                events_i18n: Arc::new(EventI18nManager::new(&i18n)),
                news_i18n: Arc::new(NewsI18nManager::new()),
                i18n,
                workers: WorkerRegistry::empty(),
                ai: AiConfig::new(),
            };
            runtime.block_on(async {
                let app = routes::PlayerActionsRoutes::create().with_state(state);
                let request = Request::get(format!("/api/players/{player_id}/value"))
                    .body(Body::empty())
                    .unwrap();
                let response = app.oneshot(request).await.unwrap();
                let status = response.status();
                let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
                let json = serde_json::from_slice(&body).ok();
                (status, json)
            })
        }
    }

    #[test]
    fn player_value_route_returns_rounded_market_value() {
        let sim = TransferFixture::sim();
        let today = sim.date.date();
        let expected = {
            let (player, team) = sim.player_with_team(1).unwrap();
            let league_reputation = team
                .league_id
                .and_then(|lid| sim.league(lid))
                .map(|l| l.reputation)
                .unwrap_or(0);
            player
                .value(
                    today,
                    league_reputation,
                    team.reputation.market_value_score(),
                )
                .max(0.0)
                .round() as u32
        };
        assert!(expected > 0);

        let (status, json) = TransferFixture::get_value(sim, 1);
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json.unwrap()["value"].as_u64(), Some(u64::from(expected)));
    }

    #[test]
    fn player_value_route_rejects_unknown_player() {
        let (status, json) = TransferFixture::get_value(TransferFixture::sim(), 999);
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(json.is_none());
    }

    #[test]
    fn player_value_route_returns_zero_for_unattached_player() {
        let mut sim = TransferFixture::sim();
        assert!(PlayerEditor::move_on_free(&mut sim, 1));

        let (status, json) = TransferFixture::get_value(sim, 1);
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json.unwrap()["value"].as_u64(), Some(0));
    }

    #[test]
    fn manual_transfer_completes_through_the_buying_clubs_signing_path() {
        let mut sim = TransferFixture::sim();

        assert_eq!(
            PlayerEditor::transfer(&mut sim, 1, TransferFixture::BUYER, TransferFixture::FEE),
            StatusCode::OK
        );

        let today = Fixture::date();
        let signed = TransferFixture::held_by(&sim, TransferFixture::BUYER, 1)
            .expect("the player joins the buying club");
        assert!(TransferFixture::held_by(&sim, TransferFixture::OWNER, 1).is_none());
        assert!(matches!(
            signed.contract.as_ref().map(|c| &c.squad_status),
            Some(PlayerSquadStatus::FirstTeamRegular)
        ));
        let plan = signed.plan.as_ref().expect("the buying club writes a plan");
        assert_eq!(plan.started, today, "the plan is the buyer's, dated today");
        assert_eq!(plan.mandate.issued, today);
        assert_eq!(
            plan.mandate.purpose,
            MandatePurpose::Starter,
            "a first-team regular is bought to start"
        );
        assert!(
            signed
                .decision_history
                .items
                .iter()
                .any(|d| d.decision == "dec_transfer_completed"),
            "the move is on his decision record"
        );

        let owner = TransferFixture::club_of(&sim, TransferFixture::OWNER);
        assert_eq!(owner.finance.season_fees.received, TransferFixture::FEE);
        assert!(
            owner
                .board
                .mandate_ledger
                .rows()
                .iter()
                .any(|r| r.player_id == 1 && matches!(r.exit, MandateExit::Sold(_))),
            "the seller closes the mandate it bought him on"
        );

        let buyer = TransferFixture::club_of(&sim, TransferFixture::BUYER);
        assert_eq!(buyer.finance.season_fees.paid, TransferFixture::FEE);
        assert_eq!(buyer.transfer_plan.spent, TransferFixture::FEE);

        let row = TransferFixture::history_row(&sim, 1).expect("the deal is in transfer history");
        assert_eq!(row.reason.key, "signing_reason_manual");
        assert_eq!(row.from_club_id, TransferFixture::OWNER);
        assert_eq!(row.to_club_id, TransferFixture::BUYER);
    }

    #[test]
    fn manual_transfer_approves_an_international_move_at_sixteen() {
        let sim = TransferFixture::international_youth_move();
        let player = sim.player(1).unwrap();
        assert!(!player.cleared_to_register(Some(1), 2, TransferFixture::BUYER, Fixture::date()));

        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let _runtime_guard = runtime.enter();
        let state = ProfileFixture::state(sim);
        let app = routes::PlayerActionsRoutes::create().with_state(state.clone());
        let request = Request::post("/api/players/1/transfer")
            .header("content-type", "application/json")
            .body(Body::from(r#"{"to_club_id":200,"fee":100000}"#))
            .unwrap();
        let response = runtime.block_on(app.oneshot(request)).unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let world = state.world.snapshot().unwrap();
        let (signed, team) = world.player_with_team(1).unwrap();
        assert_eq!(team.club_id, TransferFixture::BUYER);
        assert!(signed.playing_record.approvals.is_empty());
        assert!(!signed.cleared_to_register(Some(2), 1, TransferFixture::OWNER, Fixture::date()));
        assert!(
            !world
                .club(TransferFixture::OWNER)
                .unwrap()
                .teams
                .contains_player(1)
        );
        let history = &world.country(2).unwrap().transfer_market.transfer_history;
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].reason.key, "signing_reason_manual");
        assert_eq!(history[0].fee.amount, 100_000.0);
    }

    #[test]
    fn manual_loan_approves_a_second_international_move_at_sixteen() {
        let mut sim = TransferFixture::international_youth_move();
        assert_eq!(
            PlayerEditor::transfer(&mut sim, 1, TransferFixture::BUYER, TransferFixture::FEE),
            StatusCode::OK
        );
        let player = sim.player(1).unwrap();
        assert!(!player.cleared_to_register(
            Some(2),
            1,
            TransferFixture::BORROWER,
            Fixture::date()
        ));
        let expiry = player.contract.as_ref().unwrap().expiration;

        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let _runtime_guard = runtime.enter();
        let state = ProfileFixture::state(sim);
        let app = routes::PlayerActionsRoutes::create().with_state(state.clone());
        let request = Request::post("/api/players/1/loan")
            .header("content-type", "application/json")
            .body(Body::from(r#"{"to_club_id":300,"seasons":1}"#))
            .unwrap();
        let response = runtime.block_on(app.oneshot(request)).unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let world = state.world.snapshot().unwrap();
        let (loanee, team) = world.player_with_team(1).unwrap();
        assert_eq!(team.club_id, TransferFixture::BORROWER);
        assert_eq!(loanee.contract.as_ref().unwrap().expiration, expiry);
        let loan = loanee.contract_loan.as_ref().unwrap();
        assert_eq!(loan.loan_from_club_id, Some(TransferFixture::BUYER));
        assert_eq!(loan.loan_to_club_id, Some(TransferFixture::BORROWER));
        assert!(loanee.playing_record.approvals.is_empty());
        assert!(!loanee.cleared_to_register(Some(1), 2, TransferFixture::BUYER, Fixture::date()));
        let history = &world.country(1).unwrap().transfer_market.transfer_history;
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].reason.key, "signing_reason_manual");
    }

    #[test]
    fn manual_signing_approves_the_same_international_move_after_release() {
        let mut sim = TransferFixture::international_youth_move();
        assert!(PlayerEditor::move_on_free(&mut sim, 1));
        let player = sim.player(1).unwrap();
        assert!(!player.cleared_to_register(None, 2, TransferFixture::BUYER, Fixture::date()));
        assert_eq!(
            PlayerEditor::transfer(&mut sim, 1, TransferFixture::BUYER, TransferFixture::FEE),
            StatusCode::OK
        );
        assert!(sim.free_agents.is_empty());
        let history = &sim.country(2).unwrap().transfer_market.transfer_history;
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].fee.amount, 0.0);
    }

    #[test]
    fn manual_transfer_rejects_missing_entities() {
        let mut sim = TransferFixture::sim();
        for (player, club) in [(999, TransferFixture::BUYER), (1, 999)] {
            assert_eq!(
                PlayerEditor::transfer(&mut sim, player, club, 0.0),
                StatusCode::NOT_FOUND
            );
        }
        assert!(TransferFixture::held_by(&sim, TransferFixture::OWNER, 1).is_some());
        assert!(TransferFixture::history_row(&sim, 1).is_none());
    }

    #[test]
    fn manual_signings_bypass_the_minimum_age_for_this_contract_only() {
        for free in [false, true] {
            let mut sim = TransferFixture::sim();
            sim.player_mut(1).unwrap().birth_date = NaiveDate::from_ymd_opt(2010, 1, 1).unwrap();
            sim.initialize_registration();
            assert!(!sim.player(1).unwrap().permits_contract(Fixture::date(), 3));
            if free {
                assert!(PlayerEditor::move_on_free(&mut sim, 1));
            }
            assert_eq!(
                PlayerEditor::transfer(&mut sim, 1, TransferFixture::BUYER, 0.0),
                StatusCode::OK
            );
            let signed = TransferFixture::held_by(&sim, TransferFixture::BUYER, 1).unwrap();
            assert!(signed.contract.is_some());
            assert!(!signed.permits_contract(Fixture::date(), 3));
            assert!(sim.free_agents.is_empty());
        }
    }

    #[test]
    fn manual_transfer_ignores_a_full_squad_and_an_empty_budget() {
        let mut sim = TransferFixture::sim();
        let buyer = TransferFixture::club_of_mut(&mut sim, TransferFixture::BUYER);
        buyer.finance.transfer_budget = Some(CurrencyValue::new(0.0, Currency::Usd));
        buyer.board.season_targets = Some(SeasonTargets {
            max_squad_size: 2,
            ..Default::default()
        });
        assert!(!buyer.finance.can_afford_transfer(TransferFixture::FEE));
        let balance_before = buyer.finance.balance.balance;

        assert_eq!(
            PlayerEditor::transfer(&mut sim, 1, TransferFixture::BUYER, TransferFixture::FEE),
            StatusCode::OK
        );

        assert!(TransferFixture::held_by(&sim, TransferFixture::BUYER, 1).is_some());
        let buyer = TransferFixture::club_of(&sim, TransferFixture::BUYER);
        assert_eq!(buyer.finance.season_fees.paid, TransferFixture::FEE);
        assert_eq!(
            buyer.finance.balance.balance,
            balance_before - TransferFixture::FEE as i64,
            "the fee leaves the buyer's cash"
        );
        assert_eq!(buyer.transfer_plan.spent, TransferFixture::FEE);
    }

    #[test]
    fn manual_transfer_to_his_own_club_is_refused_and_changes_nothing() {
        let mut sim = TransferFixture::sim();

        assert_eq!(
            PlayerEditor::transfer(&mut sim, 1, TransferFixture::OWNER, TransferFixture::FEE),
            StatusCode::BAD_REQUEST
        );

        let kept = TransferFixture::held_by(&sim, TransferFixture::OWNER, 1)
            .expect("he stays where he is");
        assert!(
            kept.plan
                .as_ref()
                .is_some_and(|p| p.started < Fixture::date()),
            "the owner's plan is untouched"
        );
        let owner = TransferFixture::club_of(&sim, TransferFixture::OWNER);
        assert_eq!(owner.finance.season_fees.received, 0.0);
        assert_eq!(owner.finance.season_fees.paid, 0.0);
        assert!(TransferFixture::history_row(&sim, 1).is_none());
    }

    #[test]
    fn editing_a_loan_updates_wages_and_the_contribution_together() {
        let mut sim = TransferFixture::sim_on_loan();
        let expiry = Fixture::date() + Duration::days(365);
        for (parent, borrower, expected_amount, expected_share) in [
            (100_000, Some(20_000), 20_000, 20),
            (80_000, None, 20_000, 25),
            (2_000, Some(2_400), 2_000, 100),
        ] {
            let request = ChangeContractRequest {
                expiration: expiry.to_string(),
                salary: parent,
                loan_expiration: None,
                loan_salary: borrower,
            };
            assert_eq!(
                PlayerEditor::change_contract(&mut sim, 1, &request, expiry, None),
                StatusCode::OK
            );
            let player = sim.player(1).unwrap();
            let loan = player.contract_loan.as_ref().unwrap();
            assert_eq!(loan.salary, expected_amount);
            assert_eq!(loan.loan_wage_contribution_pct, Some(expected_share));
            assert_eq!(player.roster_wage() + player.owner_wage(), parent);
        }
    }

    #[test]
    fn manual_loan_validates_the_move_before_changing_either_club() {
        let mut sim = TransferFixture::sim();
        let original = sim.player(1).unwrap().contract.as_ref().unwrap().expiration;
        for (destination, status) in [
            (TransferFixture::OWNER, StatusCode::BAD_REQUEST),
            (999, StatusCode::NOT_FOUND),
        ] {
            assert_eq!(PlayerEditor::loan(&mut sim, 1, destination, None), status);
            assert_eq!(
                sim.player_with_team(1).unwrap().1.club_id,
                TransferFixture::OWNER
            );
            let p = sim.player(1).unwrap();
            assert!(p.contract_loan.is_none());
            assert_eq!(p.contract.as_ref().unwrap().expiration, original);
            assert!(
                sim.country(1)
                    .unwrap()
                    .transfer_market
                    .transfer_history
                    .is_empty()
            );
        }
        assert_eq!(
            PlayerEditor::loan(&mut sim, 1, TransferFixture::BORROWER, Some(8)),
            StatusCode::BAD_REQUEST
        );
        let refused = sim.player(1).unwrap();
        assert_eq!(refused.contract.as_ref().unwrap().expiration, original);
        assert!(refused.contract_loan.is_none());
        for (seasons, expected_year) in [(None, 2027), (Some(0), 2027), (Some(8), 2031)] {
            let mut world = sim.clone();
            // The five-season ceiling is only reachable with a separate
            // parent contract covering the whole requested spell.
            if expected_year == 2031 {
                world
                    .player_mut(1)
                    .unwrap()
                    .contract
                    .as_mut()
                    .unwrap()
                    .expiration = NaiveDate::from_ymd_opt(2031, 6, 30).unwrap();
            }
            assert_eq!(
                PlayerEditor::loan(&mut world, 1, TransferFixture::BORROWER, seasons),
                StatusCode::OK
            );
            assert_eq!(
                PlayerEditor::loan(&mut world, 1, TransferFixture::BUYER, seasons),
                StatusCode::BAD_REQUEST
            );
            let loan = world.player(1).unwrap().contract_loan.as_ref().unwrap();
            assert_eq!(
                loan.expiration,
                NaiveDate::from_ymd_opt(expected_year, 5, 31).unwrap()
            );
            assert_eq!(loan.loan_to_club_id, Some(TransferFixture::BORROWER));
            assert_eq!(loan.loan_match_fee, None);
            assert!(loan.salary > 0 && loan.loan_wage_contribution_pct.is_some());
            let rows = &world.country(1).unwrap().transfer_market.transfer_history;
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].reason.key, "signing_reason_manual");
            assert_eq!(rows[0].fee.amount, 0.0);
            assert_eq!(
                world.player_with_team(1).unwrap().1.club_id,
                TransferFixture::BORROWER
            );
            for id in [
                TransferFixture::OWNER,
                TransferFixture::BUYER,
                TransferFixture::BORROWER,
            ] {
                let before = &sim.club(id).unwrap().finance.balance;
                let after = &world.club(id).unwrap().finance.balance;
                assert_eq!(
                    (
                        after.balance,
                        after.income_loan_fees,
                        after.expense_loan_fees
                    ),
                    (
                        before.balance,
                        before.income_loan_fees,
                        before.expense_loan_fees
                    )
                );
            }
        }
    }

    #[test]
    fn manual_loan_winger_moves_to_u20_at_the_borrowers_next_review() {
        use core::context::{GlobalContext, SimulationContext};
        use core::r#match::squad::selection::SelectionContext;
        use core::{MatchTacticType, Tactics};
        let date = Fixture::date();
        let review = date + Duration::days(3);
        for forced in [false, true] {
            let winger = |id, level| {
                let mut p = TransferFixture::midfielder(id, level);
                p.positions.positions[0].position = PlayerPositionType::MidfielderRight;
                p.skills = PlayerSkills::flat_for_ability(level);
                p.player_attributes.condition = 10_000;
                p.player_attributes.fitness = 10_000;
                p
            };
            let mut young = winger(501, 44);
            young.birth_date = NaiveDate::from_ymd_opt(2007, 1, 1).unwrap();
            young.statistics = Default::default();
            let mut cover: Vec<_> = (51..63).map(|id| winger(id, 120)).collect();
            for (id, position) in [
                (70, PlayerPositionType::Goalkeeper),
                (71, PlayerPositionType::Goalkeeper),
                (72, PlayerPositionType::DefenderLeft),
                (73, PlayerPositionType::DefenderCenter),
                (74, PlayerPositionType::DefenderCenter),
                (75, PlayerPositionType::DefenderRight),
                (76, PlayerPositionType::MidfielderLeft),
                (77, PlayerPositionType::MidfielderCenter),
                (78, PlayerPositionType::MidfielderCenter),
                (79, PlayerPositionType::Striker),
                (80, PlayerPositionType::Striker),
            ] {
                let mut senior = winger(id, 125);
                senior.positions.positions[0].position = position;
                cover.push(senior);
            }
            let mut sim = TransferFixture::world(vec![young], cover);
            let club = TransferFixture::club_of_mut(&mut sim, TransferFixture::BORROWER);
            club.teams.teams[0].tactics = Some(Tactics::new(MatchTacticType::T442));
            for (id, kind) in [(31, TeamType::U18), (32, TeamType::U20)] {
                let mut youth = TransferFixture::club(club.id, id, Vec::new())
                    .teams
                    .teams
                    .remove(0);
                youth.team_type = kind;
                youth.name = format!("Borrower {kind:?}");
                youth.slug = format!("borrower-{id}");
                club.teams.teams.push(youth);
            }
            sim.reconcile_indexes();
            assert_eq!(
                PlayerEditor::loan(&mut sim, 501, TransferFixture::BORROWER, Some(1)),
                StatusCode::OK
            );
            assert_eq!(
                PlayerEditor::loan(&mut sim, 501, TransferFixture::BUYER, Some(1)),
                StatusCode::BAD_REQUEST
            );
            if forced {
                assert!(PlayerEditor::toggle_force_match_selection(&mut sim, 501));
            }
            let club = TransferFixture::club_of_mut(&mut sim, TransferFixture::BORROWER);
            assert!(club.teams.main().unwrap().players.contains(501));
            club.simulate(
                GlobalContext::new(SimulationContext::new(review.and_hms_opt(0, 0, 0).unwrap()))
                    .with_country(1)
                    .with_club(club.id, "Borrower"),
            );
            sim.reconcile_indexes();
            let (player, team) = sim.player_with_team(501).unwrap();
            assert_eq!(team.team_type, TeamType::U20);
            let loan = player.contract_loan.as_ref().unwrap();
            assert_eq!(
                (loan.started, loan.loan_from_club_id, loan.loan_to_club_id),
                (Some(date), Some(100), Some(300))
            );
            assert_eq!(player.is_force_match_selection, forced);
            let ctx = SelectionContext {
                date: review,
                ..Default::default()
            };
            let sheet = team.get_rotation_match_squad_with_reserves(&[], &ctx);
            if forced {
                assert!(sheet.main_squad.iter().any(|p| p.id == 501));
                TransferFixture::check_loan_pages(sim.clone(), &player.slug(), review);
            }
            assert_eq!(
                sim.country(1)
                    .unwrap()
                    .transfer_market
                    .transfer_history
                    .iter()
                    .filter(|t| t.player_id == 501)
                    .count(),
                1
            );
            assert!(PlayerEditor::cancel_loan(&mut sim, 501));
            assert!(!PlayerEditor::cancel_loan(&mut sim, 501));
            let (returned, team) = sim.player_with_team(501).unwrap();
            assert_eq!(team.club_id, TransferFixture::OWNER);
            assert!(returned.contract_loan.is_none());
            assert_eq!(returned.statistics_history.completed_loans.len(), 1);
        }
    }

    #[test]
    fn a_player_on_loan_is_sold_by_the_owner_not_the_borrower() {
        let mut sim = TransferFixture::sim_on_loan();

        assert_eq!(
            PlayerEditor::transfer(&mut sim, 1, TransferFixture::BUYER, TransferFixture::FEE),
            StatusCode::BAD_REQUEST
        );
        assert!(
            TransferFixture::held_by(&sim, TransferFixture::BORROWER, 1)
                .is_some_and(|p| p.is_on_loan()),
            "the refusal leaves him on loan where he was"
        );
        assert_eq!(sim.post_loan_negotiations(1).count(), 0);
        assert_eq!(
            TransferFixture::club_of(&sim, TransferFixture::BORROWER)
                .finance
                .season_fees
                .received,
            0.0
        );
        assert!(TransferFixture::history_row(&sim, 1).is_none());

        assert!(PlayerEditor::cancel_loan(&mut sim, 1));
        assert_eq!(
            PlayerEditor::transfer(&mut sim, 1, TransferFixture::BUYER, TransferFixture::FEE),
            StatusCode::OK
        );

        assert!(TransferFixture::held_by(&sim, TransferFixture::BUYER, 1).is_some());
        assert_eq!(
            TransferFixture::club_of(&sim, TransferFixture::OWNER)
                .finance
                .season_fees
                .received,
            TransferFixture::FEE,
            "the club that owns him is paid"
        );
        assert_eq!(
            TransferFixture::club_of(&sim, TransferFixture::BORROWER)
                .finance
                .season_fees
                .received,
            0.0
        );
        let row = TransferFixture::history_row(&sim, 1).expect("the sale is in transfer history");
        assert_eq!(row.from_club_id, TransferFixture::OWNER);
    }

    #[test]
    fn manual_signing_from_the_free_agent_pool_completes_as_a_signing() {
        let mut sim = TransferFixture::sim();
        let mut free_agent = TransferFixture::midfielder(5, 90);
        free_agent.contract = None;
        sim.free_agents.push(free_agent);

        assert_eq!(
            PlayerEditor::transfer(&mut sim, 5, TransferFixture::BUYER, 0.0),
            StatusCode::OK
        );

        assert!(sim.free_agents.is_empty(), "he leaves the pool");
        let signed = TransferFixture::held_by(&sim, TransferFixture::BUYER, 5)
            .expect("the pool player joins the buying club");
        assert!(matches!(
            signed.contract.as_ref().map(|c| &c.squad_status),
            Some(PlayerSquadStatus::FirstTeamRegular)
        ));
        let plan = signed.plan.as_ref().expect("the buying club writes a plan");
        assert_eq!(plan.started, Fixture::date());
        assert_eq!(plan.mandate.purpose, MandatePurpose::Starter);
        assert!(
            signed
                .decision_history
                .items
                .iter()
                .any(|d| d.decision == "dec_free_agent_signed")
        );

        let row =
            TransferFixture::history_row(&sim, 5).expect("the signing is in transfer history");
        assert_eq!(row.reason.key, "signing_reason_manual");
        assert_eq!(row.from_club_id, 0);
        assert_eq!(row.to_club_id, TransferFixture::BUYER);
    }
}
