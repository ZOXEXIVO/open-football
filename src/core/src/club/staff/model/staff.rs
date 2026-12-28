// Assuming rand is available
extern crate rand;
use crate::club::mind::organs::goals::GoalKind;
use crate::club::mind::organs::memory::{ActorRef, EpisodeKind, FactClaim, MindClock};
use crate::club::mind::verdict::{MindOption, ReasonSet};
use crate::club::player::model::assurance::{
    AssuranceObservation, ConsequenceContext, WorkingSpell,
};
use crate::club::staff::coach::PlannedRole;
use crate::club::staff::coach::dossier::closer::{PartingReport, SpellCloser};
use crate::club::staff::coach::standing::StandingRung;
use crate::club::staff::goalkeeping::KeeperRoomPlan;
use crate::club::staff::mind::organs::judgements::CoachDecisionState;
use crate::club::staff::mind::{StaffMind, StaffTickContext};
use crate::club::staff::{
    CoachDossierStore, CoachMemoryStore, CoachSquadPlan, DossierTuning, Dossiers, ReunionSeeder,
    ScarFlags, SeparationCause, SpellOpening,
};
use crate::club::{PersonBehaviour, StaffClubContract, StaffPosition, StaffStatus};
use crate::context::GlobalContext;
use crate::shared::RosterRevision;
use crate::shared::fullname::FullName;
use crate::utils::IntegerUtils;
use crate::utils::random::engine::RandomEngine;
use crate::utils::{DateUtils, SlowStep};
use crate::{
    CoachFocus, PersonAttributes, PersonBehaviourState, PlayerFieldPositionGroup, Relations,
    StaffAttributes, StaffCollectionResult, StaffResponsibility, StaffResult, StaffStub, TeamType,
    TrainingIntensity, TrainingType,
};
use chrono::Weekday;
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::slice::Iter;
use std::slice::IterMut;

#[derive(Debug, Clone)]
pub struct StaffEvent {
    pub event_type: StaffEventType,
    pub days_ago: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StaffEventType {
    TrainingConducted,
    MatchObserved,
    PlayerScouted,
    PositiveInteraction,
    Conflict,
    MentorshipStarted,
    TrustBuilt,
    PerformanceExcellent,
    PerformanceDeclined,
    LicenseUpgrade,
    ProfessionalDevelopment,
    Birthday,
    HighFatigue,
    ContractNegotiation,
    /// Staff attended a recruitment meeting that voted on transfer
    /// targets. Surfaces in the staff event feed so users can see when
    /// scouts have been participating in board-facing decisions.
    RecruitmentMeeting,
    /// Staff publicly recommended a target which the meeting promoted
    /// to the shortlist or sent to the board.
    TargetRecommended,
    /// Staff voted to reject a target which the meeting then dropped.
    TargetRejected,
    /// Staff presented a recruitment dossier to the board for approval.
    BoardPresentation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaffOrigin {
    Generated,
    FormerPlayer { player: u32 },
    Imported { birthday_known: bool },
}

impl StaffOrigin {
    pub fn is_imported(self) -> bool {
        matches!(self, Self::Imported { .. })
    }

    pub fn birthday_known(self) -> bool {
        !matches!(
            self,
            Self::Imported {
                birthday_known: false
            }
        )
    }
}

#[derive(Debug, Clone)]
pub struct Staff {
    pub id: u32,
    pub origin: StaffOrigin,
    pub full_name: FullName,
    pub country_id: u32,
    pub birth_date: NaiveDate,
    pub attributes: PersonAttributes,
    pub behaviour: PersonBehaviour,
    pub staff_attributes: StaffAttributes,
    pub contract: Option<StaffClubContract>,
    pub relations: Relations,
    pub license: StaffLicenseType,
    pub focus: Option<CoachFocus>,

    // New fields for enhanced simulation
    pub fatigue: f32,          // 0-100, affects performance
    pub job_satisfaction: f32, // 0-100, affects retention
    pub recent_performance: StaffPerformance,
    pub coaching_style: CoachingStyle,
    pub training_schedule: Vec<StaffTrainingSession>,
    pub recent_events: Vec<StaffEvent>,

    /// Cumulative specialization days per position group (GK/DEF/MID/FWD).
    /// A coach who spends most sessions training midfielders will eventually
    /// become a "midfield specialist" — they extract extra gains from that
    /// group compared to generalist coaching. Grows over time; never resets.
    ///
    /// Indices match `PlayerFieldPositionGroup` discriminants.
    pub specialization_days: [u32; 4],

    /// Persistent coach decision / coach memory store. Holds the
    /// coach's interpretation of every observed player — recent /
    /// long-form rating EMAs, streak counters, trust signals, and
    /// structured flags. Defaults to empty, so a freshly-generated
    /// coach behaves neutrally until enough observations accumulate.
    pub coach_memory: CoachMemoryStore,

    /// The coach's standing intention for each player he manages — who
    /// he is building around, grooming, resting for the cup, or has
    /// stopped counting on. Revised monthly; cleared when a new manager
    /// takes the seat, because a plan is his opinion and not the club's.
    /// Empty by default, and every consumer falls back to its previous
    /// behaviour on an empty plan.
    pub squad_plan: CoachSquadPlan,

    /// The goalkeeping department's standing plan, held by whoever runs it
    /// — the goalkeeping coach where the club employs one, the manager
    /// where it does not. Covers every keeper at the club rather than one
    /// squad's, because there is only one shirt and the queue for it runs
    /// from the first team down to the under-eighteens. Empty by default,
    /// and every consumer falls back to its previous behaviour on an empty
    /// plan. See [`crate::club::staff::goalkeeping`].
    pub keeper_plan: KeeperRoomPlan,

    /// His running impressions of the squad he works with, and the two
    /// accumulators that go with them — emotional heat and trigger
    /// pressure.
    ///
    /// Lived on `TeamCollection` until S2 of `docs/staff_mind.md`, where
    /// it was rebuilt from nothing every time the head-coach id changed.
    /// Two accumulators that exist precisely to have history, attached
    /// to the club rather than the man. It belongs here, beside
    /// [`Staff::coach_memory`] — the two are one organ.
    ///
    /// [`CoachDecisionState::unbound`] for everyone who never takes a
    /// dugout; bound on the first `ensure_coach_state` that finds him
    /// in the seat.
    pub decision_state: CoachDecisionState,

    /// His mind: what he remembers, what he wants, what he thinks of
    /// every player he has coached, and the five faculties that reason
    /// over them.
    ///
    /// Entirely inline and `Copy` — no allocation at construction and
    /// none on insert, so adding it costs a `Staff::clone` a memcpy
    /// rather than a pointer chase. Runs **alongside** `job_satisfaction`
    /// and `coach_memory` rather than replacing them; see
    /// `docs/staff_mind.md` for what each phase switches over.
    pub mind: StaffMind,

    /// What he carries about every player he has worked with, once they
    /// have parted.
    ///
    /// The four stores above are all about this Saturday, and every one of
    /// them is discarded when a spell ends — a plan for a player who has
    /// left is not an opinion, it is a leak. This is the residue: how long
    /// they were together, what he concluded the man was, what he did to
    /// him and for him, how it ended, and whether he would have him again.
    /// Bounded and evicting, unlike `coach_memory`, because a record of
    /// everybody a coach ever watched is a log rather than a memory.
    ///
    /// Empty for everyone who never takes a dugout, and empty by default,
    /// so every consumer falls back to the behaviour it had before.
    pub dossiers: CoachDossierStore,
}

#[derive(Debug, Clone, Copy)]
struct MoraleDelegation {
    principal: u32,
    assistant: u32,
    from: NaiveDate,
    until: NaiveDate,
}

/// Staff are edited in place through `staffs`; anything that adds or
/// removes one goes through the collection, which moves its revision.
#[derive(Debug, Clone)]
pub struct StaffCollection {
    pub staffs: Vec<Staff>,

    pub responsibility: StaffResponsibility,

    stub: Staff,

    revision: RosterRevision,
    as_of: Option<NaiveDate>,
    morale_delegation: Option<MoraleDelegation>,
}

impl StaffCollection {
    pub fn new(staffs: Vec<Staff>) -> Self {
        StaffCollection {
            staffs,
            responsibility: StaffResponsibility::default(),
            stub: StaffStub::build(),
            revision: RosterRevision::next(),
            as_of: None,
            morale_delegation: None,
        }
    }

    pub fn revision(&self) -> RosterRevision {
        self.revision
    }

    pub fn simulate(&mut self, ctx: &GlobalContext<'_>) -> StaffCollectionResult {
        self.set_date(ctx.simulation.date.date());
        let staff_results = self
            .staffs
            .iter_mut()
            .map(|staff| {
                let step = SlowStep::start();
                let result = staff.simulate(ctx);
                step.finish(|| format!("simulate staff: id: {}", staff.id));
                result
            })
            .collect();

        StaffCollectionResult::new(staff_results)
    }

    pub fn training_coach(&self, team_type: &TeamType) -> &Staff {
        let responsibility_coach = match team_type {
            TeamType::Main => self.responsibility.training.training_first_team,
            _ => self.responsibility.training.training_youth_team,
        };

        // The assigned coach may have left since responsibilities were last reviewed.
        responsibility_coach
            .and_then(|id| self.find(id))
            .unwrap_or_else(|| self.get_by_position(StaffPosition::Coach))
    }

    /// The coach a player of `group` actually works with day to day.
    ///
    /// For everybody but a keeper this is the squad's training coach. A
    /// keeper's day is not: goalkeeping cannot be coached inside an
    /// outfield session, so at every club that employs a specialist the
    /// keepers spend the morning with him and nobody else. Until this
    /// existed, `GoalkeeperTraining` sessions read the goalkeeping
    /// attributes of whichever generalist happened to hold the training
    /// responsibility — an unrelated random number — so employing an
    /// excellent goalkeeping coach did nothing for a club's keepers.
    ///
    /// Falls back to the training coach when the club has no specialist,
    /// which is exactly the old behaviour.
    pub fn training_coach_for(
        &self,
        team_type: &TeamType,
        group: PlayerFieldPositionGroup,
    ) -> &Staff {
        if group == PlayerFieldPositionGroup::Goalkeeper
            && let Some(specialist) = self.goalkeeper_coach()
        {
            return specialist;
        }
        self.training_coach(team_type)
    }

    pub fn head_coach(&self) -> &Staff {
        self.social_head_coach().unwrap_or(&self.stub)
    }

    /// Mutable counterpart of [`head_coach`]. Walks the same fallback
    /// chain (manager → caretaker → assistant) so the persistent
    /// coach memory updates land on the same staff member the
    /// selection layer is reading. Returns `None` only when every
    /// seat is vacant — the read-only [`head_coach`] falls back to a
    /// stub in that case, but the stub has no real club affiliation
    /// and updating its memory would be a no-op.
    pub fn head_coach_mut(&mut self) -> Option<&mut Staff> {
        let id = self.social_head_coach()?.id;
        self.find_mut(id)
    }

    /// Whoever picks this side's team, mutably: the head coach the read-only
    /// [`Self::head_coach`] names, or the stand-in a side with nobody in
    /// the seat is picked by. The stand-in holds a plan for the squad and
    /// nothing else.
    pub fn squad_planner_mut(&mut self) -> &mut Staff {
        let id = self.head_coach().id;
        match self.staffs.iter().position(|s| s.id == id) {
            Some(idx) => &mut self.staffs[idx],
            None => &mut self.stub,
        }
    }

    /// Display name for the head coach, used wherever a decision is
    /// attributed to a person in the UI (decision history, transfer
    /// listing reasons, contract proposals). Falls back to the
    /// `dec_decided_board` i18n key when manager / caretaker / assistant
    /// are all vacant — otherwise `head_coach()` returns the internal
    /// stub and the player page renders "stub stub stub" in the Who
    /// column.
    pub fn head_coach_name(&self) -> String {
        let hc = self.head_coach();
        if hc.id == 0 {
            "dec_decided_board".to_string()
        } else {
            hc.full_name.to_string()
        }
    }

    pub fn contract_resolver(&self, team_type: TeamType) -> &Staff {
        let staff_id = match team_type {
            TeamType::Main => {
                self.responsibility
                    .contract_renewal
                    .handle_first_team_contracts
            }
            TeamType::B | TeamType::Second => {
                self.responsibility
                    .contract_renewal
                    .handle_other_staff_contracts
            }
            _ => {
                self.responsibility
                    .contract_renewal
                    .handle_youth_team_contracts
            }
        };

        self.get_by_id(staff_id.unwrap())
    }

    /// Borrow a staff member by id.
    pub fn find(&self, staff_id: u32) -> Option<&Staff> {
        self.staffs.iter().find(|s| s.id == staff_id)
    }

    /// Mutable variant of `find`.
    pub fn find_mut(&mut self, staff_id: u32) -> Option<&mut Staff> {
        self.staffs.iter_mut().find(|s| s.id == staff_id)
    }

    /// Is this id on the staff?
    pub fn contains(&self, staff_id: u32) -> bool {
        self.staffs.iter().any(|s| s.id == staff_id)
    }

    pub fn iter(&self) -> Iter<'_, Staff> {
        self.staffs.iter()
    }

    pub fn iter_mut(&mut self) -> IterMut<'_, Staff> {
        self.staffs.iter_mut()
    }

    pub fn len(&self) -> usize {
        self.staffs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.staffs.is_empty()
    }

    /// Sum of annual salaries across every staff member with a contract.
    /// Mirrors `PlayerCollection::get_annual_salary` so the club finance
    /// tick doesn't have to open-code the iter + filter_map + map + sum
    /// pipeline.
    pub fn get_annual_salary(&self) -> u32 {
        self.staffs
            .iter()
            .filter_map(|s| s.contract.as_ref())
            .map(|c| c.salary)
            .sum()
    }

    /// Borrow the staff member currently holding `position`, if any.
    /// Unlike `get_by_position`, this does NOT fall back to the stub.
    pub fn find_by_position(&self, position: StaffPosition) -> Option<&Staff> {
        self.staffs.iter().find(|s| {
            s.contract
                .as_ref()
                .map(|c| c.position == position)
                .unwrap_or(false)
        })
    }

    /// Mutable counterpart of `find_by_position`.
    pub fn find_mut_by_position(&mut self, position: StaffPosition) -> Option<&mut Staff> {
        self.staffs.iter_mut().find(|s| {
            s.contract
                .as_ref()
                .map(|c| c.position == position)
                .unwrap_or(false)
        })
    }

    pub(crate) fn set_date(&mut self, date: NaiveDate) {
        self.as_of = Some(date);
        if self
            .morale_delegation
            .is_some_and(|d| d.until < date || self.head_coach().id != d.principal)
        {
            self.morale_delegation = None;
        }
    }

    fn serving(&self, staff: &Staff, position: &StaffPosition) -> bool {
        staff.id != 0
            && staff.contract.as_ref().is_some_and(|job| {
                job.status == StaffStatus::Active
                    && job.position == *position
                    && self.as_of.is_none_or(|day| job.expired > day)
            })
    }

    /// The manager can delegate morale conversations for a limited time.
    /// Selection, reviews and promises remain with the manager.
    pub fn delegate_morale(&mut self, assistant: u32, from: NaiveDate, until: NaiveDate) -> bool {
        let Some(principal) = self.manager().map(|manager| manager.id) else {
            return false;
        };
        if from > until
            || !self
                .staffs
                .iter()
                .any(|s| s.id == assistant && self.serving(s, &StaffPosition::AssistantManager))
        {
            return false;
        }
        self.morale_delegation = Some(MoraleDelegation {
            principal,
            assistant,
            from,
            until,
        });
        true
    }

    pub(crate) fn morale_speaker(&self, date: NaiveDate) -> Option<&Staff> {
        let manager = self.social_head_coach()?;
        self.morale_delegation
            .filter(|d| d.principal == manager.id && (d.from..=d.until).contains(&date))
            .and_then(|d| {
                self.staffs.iter().find(|s| {
                    s.id == d.assistant
                        && self.serving(s, &StaffPosition::AssistantManager)
                        && s.contract.as_ref().is_some_and(|c| c.expired > date)
                })
            })
            .or(Some(manager))
    }

    /// Any contracted staff matching one of the supplied positions.
    /// Useful for "find any current coach" or similar role queries.
    pub fn find_by_any_position(&self, positions: &[StaffPosition]) -> Option<&Staff> {
        positions.iter().find_map(|position| {
            self.staffs
                .iter()
                .filter(|s| self.serving(s, position))
                .max_by_key(|s| (s.relevance_score_for(position), u32::MAX - s.id))
        })
    }

    /// The head coach slot — permanent manager OR interim caretaker.
    /// Returns `None` if neither seat is filled.
    pub fn manager(&self) -> Option<&Staff> {
        self.find_by_any_position(&[StaffPosition::Manager, StaffPosition::CaretakerManager])
    }

    /// The "who runs this dressing room this week?" lookup used by every
    /// social pass (manager talks, manager credibility, conflict gating,
    /// social snapshot). Walks Manager → CaretakerManager → AssistantManager
    /// → FirstTeamCoach → Coach so an unfilled manager seat doesn't
    /// silently disable morale talks, preventive interventions, or
    /// credibility drift while a caretaker is in place. Returns `None`
    /// only when every coaching seat is genuinely vacant.
    pub fn social_head_coach(&self) -> Option<&Staff> {
        self.find_by_any_position(&[
            StaffPosition::Manager,
            StaffPosition::CaretakerManager,
            StaffPosition::AssistantManager,
            StaffPosition::FirstTeamCoach,
            StaffPosition::Coach,
        ])
    }

    /// The goalkeeping specialist, when the club employs one.
    ///
    /// Deliberately strict — no fallback to a generalist coach. A club with
    /// no goalkeeping coach genuinely has no goalkeeping department, and
    /// that difference between a well-funded club and a small one is one
    /// worth keeping: the manager then holds the opinion himself, less well
    /// and with nobody at the under-eighteens on his behalf.
    pub fn goalkeeper_coach(&self) -> Option<&Staff> {
        self.find_by_any_position(&[StaffPosition::GoalkeeperCoach])
    }

    /// Whoever holds the goalkeeping department's plan: the specialist when
    /// there is one, otherwise whoever runs the dressing room. Somebody
    /// always has a view of who the number one is, even where nobody is
    /// employed to have it.
    pub fn goalkeeping_lead(&self) -> Option<&Staff> {
        self.goalkeeper_coach().or_else(|| self.social_head_coach())
    }

    /// Mutable counterpart of [`Self::goalkeeping_lead`]. Walks the same
    /// chain so the review writes its plan onto the same man the matchday
    /// brief reads it from. `None` only when every seat is vacant.
    pub fn goalkeeping_lead_mut(&mut self) -> Option<&mut Staff> {
        let id = self.goalkeeping_lead()?.id;
        self.find_mut(id)
    }

    /// The goalkeeping department's standing plan, as anyone outside the
    /// staff module should read it. Empty when nobody has reviewed the
    /// keeper room yet.
    ///
    /// Preferring the current lead but falling back to any holder: the desk
    /// moves when a club hires a specialist or changes manager, and a club's
    /// pecking order is not supposed to reset because of that. The review
    /// keeps exactly one live plan, so the fallback only ever fires in the
    /// gap between a staff change and the next review.
    pub fn keeper_plan(&self) -> Option<&KeeperRoomPlan> {
        self.goalkeeping_lead()
            .map(|s| &s.keeper_plan)
            .filter(|p| !p.is_empty())
            .or_else(|| {
                self.staffs
                    .iter()
                    .map(|s| &s.keeper_plan)
                    .find(|p| !p.is_empty())
            })
    }

    /// Mutable counterpart of `manager`.
    pub fn manager_mut(&mut self) -> Option<&mut Staff> {
        let id = self.manager()?.id;
        self.find_mut(id)
    }

    /// Iterate contracted coaching staff (Manager, assistants, coaches, GK/fitness/youth coaches).
    pub fn coaches(&self) -> impl Iterator<Item = &Staff> {
        self.staffs.iter().filter(|s| {
            s.contract
                .as_ref()
                .map(|c| c.position.is_coaching())
                .unwrap_or(false)
        })
    }

    /// Iterate contracted medical staff (Physio, Head of Physio).
    pub fn medical(&self) -> impl Iterator<Item = &Staff> {
        self.staffs.iter().filter(|s| {
            s.contract
                .as_ref()
                .map(|c| c.position.is_medical())
                .unwrap_or(false)
        })
    }

    /// Iterate contracted scouting staff.
    pub fn scouts(&self) -> impl Iterator<Item = &Staff> {
        self.staffs.iter().filter(|s| {
            s.contract
                .as_ref()
                .map(|c| c.position.is_scouting())
                .unwrap_or(false)
        })
    }

    /// Pick the coaching-staff member that maximises `score_fn`. Used to
    /// choose a caretaker when the manager seat opens up. Returns id
    /// rather than a borrow so callers can then take a mutable borrow
    /// to update the contract without overlapping borrows.
    pub fn best_coach_id<F>(&self, mut score_fn: F) -> Option<u32>
    where
        F: FnMut(&Staff) -> u32,
    {
        self.coaches().max_by_key(|s| score_fn(s)).map(|s| s.id)
    }

    /// Remove the staff member currently holding `position` and return them
    /// owned. Used by the sacking / poaching paths so the caller can route
    /// the freed staff member into the global free-agent pool. Returns
    /// `None` when no staff member holds that position.
    pub fn take_by_position(&mut self, position: StaffPosition) -> Option<Staff> {
        let idx = self.staffs.iter().position(|s| {
            s.contract
                .as_ref()
                .map(|c| c.position == position)
                .unwrap_or(false)
        })?;
        self.revision = RosterRevision::next();
        Some(self.staffs.remove(idx))
    }

    /// Remove a staff member by id and return them owned. Mirrors
    /// `take_by_position` for cases where the caller already knows the id
    /// (e.g. manager-market poaching where the candidate is selected by
    /// id before the move).
    pub fn take_by_id(&mut self, id: u32) -> Option<Staff> {
        let idx = self.staffs.iter().position(|s| s.id == id)?;
        self.revision = RosterRevision::next();
        Some(self.staffs.remove(idx))
    }

    /// Append a staff member to the collection. Used by the manager-market
    /// pipeline when a free agent or poached coach is signed.
    pub fn push(&mut self, staff: Staff) {
        self.staffs.push(staff);
        self.revision = RosterRevision::next();
    }

    /// Keep only the staff `keep` accepts, in their order.
    pub fn retain(&mut self, keep: impl FnMut(&Staff) -> bool) {
        let before = self.staffs.len();
        self.staffs.retain(keep);
        if self.staffs.len() != before {
            self.revision = RosterRevision::next();
        }
    }

    /// Best `working_with_youngsters` attribute among staff assigned to
    /// youth-development roles (Head of Youth Development, Youth Coach).
    /// Returns `fallback` when no such staff member is on the books —
    /// used by the mentorship pass to scale transfer rates.
    pub fn best_youth_development_wwy(&self, fallback: u8) -> u8 {
        self.staffs
            .iter()
            .filter(|s| {
                s.contract
                    .as_ref()
                    .map(|c| {
                        matches!(
                            c.position,
                            StaffPosition::HeadOfYouthDevelopment | StaffPosition::YouthCoach
                        )
                    })
                    .unwrap_or(false)
            })
            .map(|s| s.staff_attributes.coaching.working_with_youngsters)
            .max()
            .unwrap_or(fallback)
    }

    /// Best `sports_science` attribute across the whole medical department.
    /// Drives preventive-rest eligibility and injury-risk reductions.
    pub fn best_sports_science(&self) -> u8 {
        self.staffs
            .iter()
            .map(|s| s.staff_attributes.medical.sports_science)
            .max()
            .unwrap_or(0)
    }

    /// Best `physiotherapy` attribute across the whole medical department.
    pub fn best_physiotherapy(&self) -> u8 {
        self.staffs
            .iter()
            .map(|s| s.staff_attributes.medical.physiotherapy)
            .max()
            .unwrap_or(0)
    }

    /// Find the most relevant contracted staff member for `position`.
    /// "Relevant" is computed by `Staff::relevance_score_for` — a
    /// per-position blend of coaching / knowledge / medical attributes
    /// (e.g. Manager rewards tactical_knowledge + man_management;
    /// GoalkeeperCoach rewards goalkeeping skills; Physio rewards
    /// physiotherapy + sports_science). Falls back to the stub only
    /// when no contracted staff hold the role.
    fn get_by_position(&self, position: StaffPosition) -> &Staff {
        let mut best: Option<(&Staff, u32)> = None;
        for staff in &self.staffs {
            let Some(contract) = staff.contract.as_ref() else {
                continue;
            };
            if contract.position != position {
                continue;
            }
            let score = staff.relevance_score_for(&position);
            best = match best {
                None => Some((staff, score)),
                Some((_, prev)) if score > prev => Some((staff, score)),
                Some(prev) => Some(prev),
            };
        }
        match best {
            Some((staff, _)) => staff,
            None => &self.stub,
        }
    }

    fn get_by_id(&self, id: u32) -> &Staff {
        self.staffs.iter().find(|staff| staff.id == id).unwrap()
    }
}

#[derive(Debug, Clone)]
pub struct StaffPerformance {
    pub training_effectiveness: f32,  // 0-1 multiplier
    pub player_development_rate: f32, // 0-1 multiplier
    pub injury_prevention_rate: f32,  // 0-1 multiplier
    pub tactical_implementation: f32, // 0-1 multiplier
    pub last_evaluation_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoachingStyle {
    Authoritarian, // Strict discipline, high demands
    #[default]
    Democratic, // Collaborative, player input
    LaissezFaire,  // Hands-off, player autonomy
    Transformational, // Inspirational, vision-focused
    Tactical,      // Detail-oriented, system-focused
}

impl Staff {
    /// His name as the UI lists it, one string so every lookup formats
    /// the same pair of fields.
    pub fn display_name(&self) -> String {
        format!("{} {}", self.full_name.first_name, self.full_name.last_name)
    }

    /// He has no place for the player himself: not in his plans, or put
    /// in the shop window by the club after he had frozen him out. A man
    /// the club is selling whom he still picks is not his call.
    pub fn has_no_place_for(&self, player_id: u32) -> bool {
        match self.squad_plan.role_of(player_id) {
            Some(PlannedRole::NotInPlans) => true,
            Some(PlannedRole::ShopWindow) => self
                .coach_memory
                .standing_of(player_id)
                .is_some_and(|standing| standing.rung == StandingRung::FrozenOut),
            _ => false,
        }
    }

    pub fn new(
        id: u32,
        full_name: FullName,
        country_id: u32,
        birth_date: NaiveDate,
        staff_attributes: StaffAttributes,
        contract: Option<StaffClubContract>,
        attributes: PersonAttributes,
        license: StaffLicenseType,
        focus: Option<CoachFocus>,
    ) -> Self {
        Staff {
            id,
            origin: StaffOrigin::Generated,
            full_name,
            country_id,
            birth_date,
            staff_attributes,
            contract,
            behaviour: PersonBehaviour::default(),
            relations: Relations::new(),
            attributes,
            license,
            focus,
            fatigue: 0.0,
            job_satisfaction: 50.0,
            recent_performance: StaffPerformance::default(),
            coaching_style: CoachingStyle::default(),
            training_schedule: Vec::new(),
            recent_events: Vec::new(),
            specialization_days: [0; 4],
            coach_memory: CoachMemoryStore::new(),
            squad_plan: CoachSquadPlan::new(),
            keeper_plan: KeeperRoomPlan::new(),
            decision_state: CoachDecisionState::unbound(),
            mind: StaffMind::new(),
            dossiers: CoachDossierStore::new(),
        }
    }

    /// Score this staff member's fit for a specific role. The blend
    /// per role is hand-tuned from the FM-style heuristic: each
    /// "important" attribute counts at full weight (10), with one or
    /// two "secondary" attributes at half weight (5). The result is a
    /// dimensionless u32 used by `StaffCollection::get_by_position` to
    /// pick the most relevant candidate among all who hold the role.
    /// Score scales with attribute values (0..20) so a 20-rated coach
    /// always outranks a 10-rated coach in the same seat.
    pub fn relevance_score_for(&self, position: &StaffPosition) -> u32 {
        let coaching = &self.staff_attributes.coaching;
        let knowledge = &self.staff_attributes.knowledge;
        let mental = &self.staff_attributes.mental;
        let medical = &self.staff_attributes.medical;
        let goalkeeping = &self.staff_attributes.goalkeeping;
        let data = &self.staff_attributes.data_analysis;

        // Helper: weighted attribute sum.
        let s = |w: u32, a: u8| w * a as u32;

        match position {
            StaffPosition::Manager
            | StaffPosition::CaretakerManager
            | StaffPosition::AssistantManager => {
                // Tactical brain + man management + ability to read the room.
                s(10, knowledge.tactical_knowledge)
                    + s(10, mental.man_management)
                    + s(8, mental.motivating)
                    + s(7, mental.discipline)
                    + s(5, knowledge.judging_player_ability)
                    + s(4, mental.adaptability)
                    + s(3, mental.determination)
            }
            StaffPosition::Coach | StaffPosition::FirstTeamCoach => {
                // Generalist outfield coach — technical / tactical / mental
                // weighted equally, with fitness as a secondary contributor.
                s(8, coaching.technical)
                    + s(8, coaching.tactical)
                    + s(8, coaching.mental)
                    + s(5, coaching.attacking)
                    + s(5, coaching.defending)
                    + s(4, coaching.fitness)
            }
            StaffPosition::FitnessCoach => {
                // Fitness specialism + sports science cross-talk.
                s(10, coaching.fitness) + s(6, medical.sports_science) + s(4, coaching.mental)
            }
            StaffPosition::GoalkeeperCoach => {
                // GK technical specialism dominates; coaching.technical is
                // the outfield analogue and only counts a little.
                s(8, goalkeeping.shot_stopping)
                    + s(8, goalkeeping.handling)
                    + s(6, goalkeeping.distribution)
                    + s(3, coaching.technical)
            }
            StaffPosition::YouthCoach => {
                // Working with youngsters is the killer attribute here.
                s(10, coaching.working_with_youngsters)
                    + s(6, coaching.technical)
                    + s(6, coaching.tactical)
                    + s(4, coaching.mental)
            }
            StaffPosition::U21Manager | StaffPosition::U19Manager => {
                s(10, coaching.working_with_youngsters)
                    + s(8, knowledge.tactical_knowledge)
                    + s(6, mental.man_management)
                    + s(4, mental.motivating)
            }
            StaffPosition::HeadOfYouthDevelopment => {
                s(10, coaching.working_with_youngsters)
                    + s(7, knowledge.judging_player_potential)
                    + s(5, mental.man_management)
            }
            StaffPosition::Physio => s(10, medical.physiotherapy) + s(6, medical.sports_science),
            StaffPosition::HeadOfPhysio => {
                s(10, medical.physiotherapy)
                    + s(8, medical.sports_science)
                    + s(4, mental.man_management)
            }
            StaffPosition::Scout => {
                s(8, knowledge.judging_player_ability)
                    + s(8, knowledge.judging_player_potential)
                    + s(5, mental.adaptability)
                    + s(4, knowledge.tactical_knowledge)
            }
            StaffPosition::ChiefScout | StaffPosition::HeadOfRecruitment => {
                s(10, knowledge.judging_player_ability)
                    + s(10, knowledge.judging_player_potential)
                    + s(6, mental.adaptability)
                    + s(5, mental.man_management)
                    + s(4, knowledge.tactical_knowledge)
            }
            StaffPosition::DataAnalyst => {
                s(10, data.judging_player_data)
                    + s(8, data.judging_team_data)
                    + s(6, data.presenting_data)
            }
            StaffPosition::DirectorOfFootball => {
                // Strategic role — knowledge of squad construction, plus
                // soft skills to manage the manager.
                s(8, knowledge.judging_player_ability)
                    + s(8, knowledge.judging_player_potential)
                    + s(6, mental.man_management)
                    + s(4, knowledge.tactical_knowledge)
            }
            // Executive / non-coaching roles — very few discriminating
            // attributes; fall back to determination + adaptability so a
            // candidate with usable mental traits still ranks above an
            // empty profile.
            StaffPosition::Chairman
            | StaffPosition::Director
            | StaffPosition::ManagingDirector
            | StaffPosition::GeneralManager
            | StaffPosition::MediaPundit
            | StaffPosition::Free => s(5, mental.determination) + s(4, mental.adaptability),
        }
    }

    fn position_group_index(group: PlayerFieldPositionGroup) -> usize {
        match group {
            PlayerFieldPositionGroup::Goalkeeper => 0,
            PlayerFieldPositionGroup::Defender => 1,
            PlayerFieldPositionGroup::Midfielder => 2,
            PlayerFieldPositionGroup::Forward => 3,
        }
    }

    /// Training-gain bonus multiplier for a given position group based on
    /// accumulated specialization days. Returns 1.0 for untrained groups
    /// and up to 1.40 for deeply specialized ones (~1500+ days).
    pub fn specialization_bonus(&self, group: PlayerFieldPositionGroup) -> f32 {
        let idx = Self::position_group_index(group);
        let days = self.specialization_days[idx] as f32;
        if days < 200.0 {
            1.0
        } else if days < 600.0 {
            1.0 + (days - 200.0) / 400.0 * 0.12
        } else if days < 1500.0 {
            1.12 + (days - 600.0) / 900.0 * 0.16
        } else {
            (1.28 + (days - 1500.0) / 2000.0 * 0.12).min(1.40)
        }
    }

    /// Record a training day for this coach focused on `group`.
    /// Called from the team training tick.
    pub fn accrue_specialization(&mut self, group: PlayerFieldPositionGroup, days: u32) {
        let idx = Self::position_group_index(group);
        self.specialization_days[idx] = self.specialization_days[idx].saturating_add(days);
    }

    pub fn add_event(&mut self, event_type: StaffEventType) {
        self.recent_events.push(StaffEvent {
            event_type,
            days_ago: 0,
        });
        if self.recent_events.len() > 10 {
            self.recent_events.remove(0);
        }
    }

    pub fn decay_events(&mut self) {
        for event in &mut self.recent_events {
            event.days_ago += 7;
        }
        self.recent_events.retain(|e| e.days_ago <= 60);
    }

    // ── The mind ────────────────────────────────────────────────
    //
    // Three small doors onto `StaffMind`, so emit sites never have to
    // build a tick context by hand. Everything here runs alongside
    // `job_satisfaction` and `coach_memory`; see `docs/staff_mind.md`.

    /// Everything the mind needs from the world this tick, gathered in
    /// one place. `club_id` is 0 for a man between jobs, which is a real
    /// state rather than a missing one.
    pub fn mind_context(&self, today: NaiveDate, club_id: u32) -> StaffTickContext {
        StaffTickContext::new(today, club_id, &self.attributes, self.job_satisfaction)
    }

    /// Record something that happened to him. The entry point every
    /// emit site uses.
    pub fn remember(&mut self, kind: EpisodeKind, who: ActorRef, today: NaiveDate, club_id: u32) {
        if matches!(
            kind,
            EpisodeKind::AppointedManager | EpisodeKind::PromotedFromWithin
        ) {
            self.reset_squad_plans();
        }
        let ctx = self.mind_context(today, club_id);
        self.mind.remember(kind, who, &ctx);
    }

    /// He has left a club. Memory and his judgements of players travel
    /// with him; his standing with that board, room and crowd does not.
    ///
    /// Call **after** recording the episode that ended the spell, so the
    /// sacking is filed against the club he was still at.
    ///
    /// Every working relationship he had there closes here too — with the
    /// cause supplied, because being sacked and choosing to walk leave a
    /// man feeling differently about the players he is leaving behind.
    pub fn leave_club_as(&mut self, club_id: u32, cause: SeparationCause, today: NaiveDate) {
        for player_id in Dossiers::open_player_ids(&self.dossiers) {
            let report = PartingReport::bare(player_id, club_id, 0);
            if let Some(kind) = SpellCloser::close(self, &report, cause, today) {
                self.remember(kind, ActorRef::player(player_id), today, club_id);
            }
        }
        self.leave_club(club_id);
    }

    /// As [`Self::leave_club_as`], for callers with no date and no cause to
    /// declare. Closes nothing: a spell with no parting recorded is better
    /// left open than closed under a guess, because the cause is what the
    /// dossier is mostly made of.
    pub fn leave_club(&mut self, club_id: u32) {
        self.reset_squad_plans();
        self.mind.on_club_change(club_id);
    }

    fn reset_squad_plans(&mut self) {
        self.squad_plan = CoachSquadPlan::new();
        self.keeper_plan = KeeperRoomPlan::new();
    }

    pub(crate) fn handed_debut(&mut self, player: u32, club: u32, age: u8, day: NaiveDate) {
        self.player_joined_at(player, club, age, day);
        if let Some(record) = self.dossiers.get_mut(player) {
            record.senior_debut.get_or_insert(MindClock::day(day));
        }
    }

    /// He is working with this player from today.
    ///
    /// Returns whether this is somebody new or somebody he knows, so the
    /// caller can fire the reunion events on both sides. Idempotent: called
    /// again for an open spell it does nothing.
    ///
    /// `age` is the player's, and it is needed because how much of an old
    /// read still applies depends on whether the man has crossed a band
    /// since — a boy who grew up elsewhere and a thirty-two-year-old are
    /// both people the coach has to look at again.
    pub fn player_joined_at(
        &mut self,
        player_id: u32,
        club_id: u32,
        age: u8,
        today: NaiveDate,
    ) -> SpellOpening {
        let reader = AssuranceObservation::reader();
        let recorded = reader
            .filter(|_| {
                self.dossiers.len() == self.dossiers.capacity()
                    && self.dossiers.get(player_id).is_none()
            })
            .map(|_| {
                self.dossiers
                    .iter()
                    .map(|r| r.player_id)
                    .collect::<Vec<_>>()
            });
        let opening = Dossiers::open(
            &mut self.dossiers,
            player_id,
            club_id,
            MindClock::day(today),
        );
        if opening.is_reunion() {
            ReunionSeeder::seed(self, player_id, age, today);
        }
        if let (Some(reader), Some(previous)) = (reader, recorded)
            && let Some(lost) = previous
                .into_iter()
                .find(|&id| self.dossiers.get(id).is_none())
        {
            reader.spell(
                lost,
                self,
                ConsequenceContext {
                    date: today,
                    club: Some(club_id),
                    speaker: Some(self.id),
                },
                WorkingSpell::Evicted,
            );
        }
        if opening != SpellOpening::AlreadyOpen
            && let Some(reader) = AssuranceObservation::reader()
        {
            reader.spell(
                player_id,
                self,
                ConsequenceContext {
                    date: today,
                    club: Some(club_id),
                    speaker: Some(self.id),
                },
                WorkingSpell::Opened(opening),
            );
        }
        opening
    }

    /// As [`Self::player_joined_at`], for callers with no age in hand. The
    /// reunion still seeds; it simply cannot apply the age-band discount,
    /// which errs toward the coach trusting his old read.
    pub fn player_joined(
        &mut self,
        player_id: u32,
        club_id: u32,
        today: NaiveDate,
    ) -> SpellOpening {
        let age = Dossiers::of(&self.dossiers, player_id)
            .map(|record| record.age_at_parting)
            .unwrap_or(0);
        self.player_joined_at(player_id, club_id, age, today)
    }

    /// They have stopped working together. Consolidates everything he was
    /// carrying about the man into a dossier and drops the rest.
    ///
    /// Returns the episode he would record about the parting, if it is one
    /// he would remember at all.
    pub fn player_left(
        &mut self,
        report: &PartingReport,
        cause: SeparationCause,
        today: NaiveDate,
    ) -> Option<EpisodeKind> {
        let episode = SpellCloser::close(self, report, cause, today);
        if let Some(reader) = AssuranceObservation::reader() {
            reader.spell(
                report.player_id,
                self,
                ConsequenceContext {
                    date: today,
                    club: Some(report.club_id),
                    speaker: Some(self.id),
                },
                WorkingSpell::Parted(cause),
            );
        }
        episode
    }

    /// What he makes of a player he has worked with before, −1..=1.
    ///
    /// Positive means he would have him again. Reads the dossier and the
    /// convictions together, because they answer different halves of it:
    /// the dossier is how it went, and the convictions are what he decided
    /// it meant.
    pub fn affinity_for(&self, player_id: u32, today: NaiveDate) -> f32 {
        let day = MindClock::day(today);
        let Some(record) = Dossiers::of(&self.dossiers, player_id) else {
            return 0.0;
        };
        let player = ActorRef::player(player_id);
        let scar = record.scar_now(day);
        let poisonous = record.scars.contains(ScarFlags::POISONOUS);

        let base = record.warmth_now(day) * DossierTuning::AFFINITY_W_WARMTH
            + (record.level() - 0.5) * 2.0 * DossierTuning::AFFINITY_W_LEVEL;
        let held_against = if poisonous {
            scar * DossierTuning::AFFINITY_W_SCAR
        } else {
            scar * DossierTuning::AFFINITY_W_SCAR * 0.5
        };
        let convictions = self
            .mind
            .believes(FactClaim::HeIsWorthBuildingAround, player)
            * DossierTuning::AFFINITY_CONVICTION_WORTH
            + self.mind.believes(FactClaim::HeLetMeDown, player)
                * DossierTuning::AFFINITY_CONVICTION_LET_DOWN
            + self.mind.believes(FactClaim::IWasWrongAboutHim, player)
                * DossierTuning::AFFINITY_CONVICTION_WRONG;

        let debut = if record.senior_debut.is_some() && !poisonous {
            0.12 / (1.0 + record.years_apart(day))
        } else {
            0.0
        };
        (base + debut - held_against + convictions).clamp(-1.0, 1.0)
    }

    /// His own standing in the game, 0..1.
    ///
    /// `Staff` carries no explicit reputation field, so this mirrors the
    /// inference [`ManagerCandidateScorer::score_free_agent`] already
    /// makes from composite coaching skill — deliberately the same
    /// formula, so a manager's read of himself and the market's read of
    /// him cannot disagree.
    ///
    /// [`ManagerCandidateScorer::score_free_agent`]: crate::club::board::manager::ManagerCandidateScorer::score_free_agent
    pub fn manager_standing(&self) -> f32 {
        let skill = self.staff_attributes.coaching.tactical as u32
            + self.staff_attributes.mental.man_management as u32
            + self.staff_attributes.mental.motivating as u32
            + self.staff_attributes.coaching.mental as u32
            + self.staff_attributes.knowledge.tactical_knowledge as u32;
        (skill as f32 / 100.0).clamp(0.0, 1.0)
    }
    pub fn simulate(&mut self, ctx: &GlobalContext<'_>) -> StaffResult {
        let now = ctx.simulation.date;
        let mut result = StaffResult::new(self.id);

        // Weekly event decay
        if ctx.simulation.is_week_beginning() {
            self.decay_events();
        }

        // Birthday handling - improves mood
        if DateUtils::is_birthday(self.birth_date, now.date()) {
            self.behaviour.try_increase();
            self.job_satisfaction = (self.job_satisfaction + 5.0).min(100.0);
            self.add_event(StaffEventType::Birthday);
        }

        // Process contract status and negotiations
        self.process_contract(&mut result, now);

        // Update fatigue based on workload
        self.update_fatigue(ctx, &mut result);

        // Process training responsibilities
        self.process_training_duties(ctx, &mut result);

        // Update job satisfaction
        self.update_job_satisfaction(ctx);

        // Check for burnout or resignation triggers
        self.check_resignation_triggers(&mut result);

        // Process relationships with players and other staff
        self.process_relationships(ctx, &mut result);

        // Handle performance evaluation
        if self.should_evaluate_performance(now.date()) {
            self.evaluate_performance(ctx, &mut result);
        }

        // Process professional development
        self.process_professional_development(ctx, &mut result);

        // Scouting duties for scouts
        self.process_scouting(ctx, &mut result);

        // The mind's quiet pass: the weekly goal review and the monthly
        // consolidation that banks what recent episodes meant before
        // they fade. Deliberately situationless — the faculties only
        // reflect where the board and the squad are both in hand, which
        // is `Club::run_manager_mind`. A neutral situation is not a
        // neutral input.
        // Monthly: a coach's read of a man he has not seen softens, and
        // the standing he holds him at drifts back toward nothing. This is
        // the pass the store's own doc comment always claimed ran here and
        // which in fact only ever ran after a match — so a manager between
        // jobs, or one whose squad had not played, kept a three-month-old
        // grudge at full strength.
        if ctx.simulation.is_month_beginning() {
            self.coach_memory.decay_for(now.date(), Some(self.id));
            self.coach_memory.new_month();
        }

        let club_id = ctx.club.as_ref().map(|club| club.id).unwrap_or(0);
        self.mind.tick(&self.mind_context(now.date(), club_id));

        result
    }

    fn process_contract(&mut self, result: &mut StaffResult, now: NaiveDateTime) {
        let mut negotiation_started = false;

        if let Some(ref mut contract) = self.contract {
            const THREE_MONTHS_DAYS: i64 = 90;
            const SIX_MONTHS_DAYS: i64 = 180;

            let days_remaining = contract.days_to_expiration(now);

            // Check if contract expired
            if days_remaining <= 0 {
                contract.status = StaffStatus::ExpiredContract;
                result.contract.expired = true;

                // Decide if staff wants to renew
                if self.wants_renewal() {
                    result.contract.wants_renewal = true;
                    result.contract.requested_salary = self.calculate_desired_salary();
                } else {
                    result.contract.leaving = true;
                }
            }
            // Contract expiring soon - start negotiations
            else if days_remaining < SIX_MONTHS_DAYS {
                if days_remaining < THREE_MONTHS_DAYS && !result.contract.negotiating {
                    // Urgent renewal needed
                    result.contract.negotiating = true;
                    result.contract.urgent = true;
                    negotiation_started = true;

                    if self.job_satisfaction < 40.0 {
                        // Unhappy - likely to leave
                        result.contract.likely_to_leave = true;
                    }
                }

                // Staff member initiates renewal discussion
                if self.attributes.ambition > 15.0
                    && self.recent_performance.training_effectiveness > 0.7
                {
                    result.contract.wants_improved_terms = true;
                    result.contract.requested_salary = contract.salary as f32 * 1.3;
                }
            }
        } else {
            // No contract - staff is likely temporary or consultant
            result.contract.no_contract = true;

            if self.recent_performance.training_effectiveness > 0.8 {
                // Performing well, should offer contract
                result.contract.deserves_contract = true;
            }
        }

        if negotiation_started {
            self.add_event(StaffEventType::ContractNegotiation);
        }
    }

    fn update_fatigue(&mut self, ctx: &GlobalContext<'_>, result: &mut StaffResult) {
        // Calculate workload based on responsibilities
        let workload = self.calculate_workload(ctx);

        // Increase fatigue based on workload
        self.fatigue += workload;

        // Daily natural recovery
        self.fatigue -= 2.0;

        // Recovery on weekends
        if ctx.simulation.date.weekday() == Weekday::Sun
            || ctx.simulation.date.weekday() == Weekday::Sat
        {
            self.fatigue -= 5.0;
        }

        // Vacation periods provide significant recovery (off-season)
        let season = ctx
            .country
            .as_ref()
            .map(|c| c.season_dates)
            .unwrap_or_default();
        if season.is_off_season(ctx.simulation.date.date()) {
            self.fatigue = (self.fatigue - 30.0).max(0.0);
        }

        // Clamp fatigue to 0-100
        self.fatigue = self.fatigue.clamp(0.0, 100.0);

        // High fatigue affects performance and morale
        if self.fatigue > 80.0 {
            self.recent_performance.training_effectiveness *= 0.8;
            self.job_satisfaction -= 2.0;
            self.add_event(StaffEventType::HighFatigue);
        }

        // Extreme fatigue can lead to health issues
        if self.fatigue > 95.0 && RandomEngine::gen_f32() < 0.05 {
            result.health_issue = Some(HealthIssue::StressRelated);
        }
    }

    fn process_training_duties(&mut self, ctx: &GlobalContext<'_>, result: &mut StaffResult) {
        // Only process if staff has coaching responsibilities
        if !self.has_coaching_duties() {
            return;
        }

        // Plan training sessions for the week
        if ctx.simulation.is_week_beginning() {
            self.training_schedule = self.plan_weekly_training(ctx);
            result.training.sessions_planned = self.training_schedule.len() as u8;
        }

        // Execute today's training if scheduled
        let today_session = self
            .get_todays_training(ctx.simulation.date)
            .map(|s| (s.session_type.clone(), s.intensity.clone()));

        if let Some((session_type, intensity)) = today_session {
            // Training effectiveness based on various factors
            let effectiveness = self.calculate_training_effectiveness();

            result.training.session_conducted = true;
            result.training.effectiveness = effectiveness;
            result.training.session_type = session_type;
            self.add_event(StaffEventType::TrainingConducted);

            // Track which players attended
            if let Some(team_id) = ctx.team.as_ref().map(|t| t.id) {
                result.training.team_id = Some(team_id);
            }

            // Fatigue from conducting training
            self.fatigue += match intensity {
                TrainingIntensity::VeryLight => 1.0,
                TrainingIntensity::Light => 2.0,
                TrainingIntensity::Moderate => 3.0,
                TrainingIntensity::High => 4.0,
                TrainingIntensity::VeryHigh => 5.0,
            };
        }
    }

    fn update_job_satisfaction(&mut self, ctx: &GlobalContext<'_>) {
        let mut satisfaction_change = 0.0;

        // Positive factors
        if self.recent_performance.training_effectiveness > 0.75 {
            satisfaction_change += 1.0; // Good performance
        }

        if self.behaviour.state == PersonBehaviourState::Good {
            satisfaction_change += 0.5; // Good relationships
        }

        // Check team performance if applicable
        if let Some(_club) = ctx.club.as_ref() {
            // Would need team performance metrics
            // satisfaction_change += team_performance_factor;
        }

        // Negative factors
        if self.fatigue > 70.0 {
            satisfaction_change -= 2.0; // Overworked
        }

        if let Some(contract) = &self.contract
            && self.is_underpaid(contract.salary)
        {
            satisfaction_change -= 1.5; // Salary dissatisfaction
        }

        // Apply change with dampening
        self.job_satisfaction =
            (self.job_satisfaction + satisfaction_change * 0.5).clamp(0.0, 100.0);
    }

    /// Net argument at or above which he has decided to go.
    ///
    /// Reachable only by a man several faculties agree is finished:
    /// security below [`AmbitionMind::DOOMED`], a dressing room he has
    /// lost, or strain that has outlasted his appetite. A settled
    /// manager produces no argument at all.
    ///
    /// [`AmbitionMind::DOOMED`]: crate::club::staff::mind::AmbitionMind::DOOMED
    const WALKS_AWAY: f32 = 0.60;

    /// And below which he has decided to stay, and does not need a die
    /// roll on a bad week to tell him otherwise.
    const STAYS: f32 = -0.20;

    fn check_resignation_triggers(&self, result: &mut StaffResult) {
        // What he actually thinks about walking away.
        //
        // This is the site §2.4 of `docs/staff_mind.md` is about: a
        // manager leaving used to be `job_satisfaction` moving on four
        // step-functions and then `rand::random::<f32>() < prob`. A man
        // walking away is the end of a process, and the process is the
        // strain, the appetite and the read of his own position that
        // `WelfareMind` and `AmbitionMind` have been accumulating all
        // season.
        //
        // Conservative by construction, like `candidate_accepts_terms`:
        // a member of staff whose faculties have no view produces an
        // **empty** verdict and gets the old path untouched. That is
        // every physio, every scout, and every manager whose job is
        // going fine — so the baseline is preserved where nothing is
        // wrong, and the mind only speaks where something is.
        let verdict = self.mind.deliberate(MindOption::Resign);
        if verdict.is_empty() {
            self.roll_for_resignation(result);
            return;
        }

        let net = verdict.net();
        if net >= Self::WALKS_AWAY {
            result.resignation_risk = true;
            result.resigned = true;
            result.resignation_reason = Some(self.resignation_reason(&verdict));
            return;
        }
        if net <= Self::STAYS {
            // Reasons to stay — supporters behind him, a build he is in
            // the middle of — and no roll at all. The old path had no way
            // to express this: every tick was another chance to quit.
            return;
        }
        self.roll_for_resignation(result);
    }

    /// The legacy path, kept whole for everyone the mind has nothing to
    /// say about.
    fn roll_for_resignation(&self, result: &mut StaffResult) {
        let resignation_probability = self.calculate_resignation_probability();

        if resignation_probability > 0.0 && RandomEngine::gen_f32() < resignation_probability {
            result.resignation_risk = true;

            if resignation_probability > 0.5 {
                result.resigned = true;
                result.resignation_reason = Some(self.determine_resignation_reason());
            }
        }
    }

    /// Why he went, read off the loudest thing he was arguing.
    ///
    /// Falls back to the legacy thresholds when the strongest reason
    /// maps to nothing — so the reason is never less specific than it
    /// used to be.
    fn resignation_reason(&self, verdict: &ReasonSet) -> ResignationReason {
        let Some(loudest) = verdict.strongest() else {
            return self.determine_resignation_reason();
        };
        match loudest.goal {
            GoalKind::RetireFromTheGame => ResignationReason::Retirement,
            GoalKind::GetABiggerJob | GoalKind::TakeANationalJob => {
                ResignationReason::BetterOpportunity
            }
            GoalKind::RestoreOrderInTheRoom => ResignationReason::PersonalReasons,
            GoalKind::GetOutOfHere if self.mind.welfare.is_burnt_out() => {
                ResignationReason::Burnout
            }
            GoalKind::GetOutOfHere | GoalKind::BeBackedInTheMarket | GoalKind::KeepThisJob => {
                ResignationReason::LowSatisfaction
            }
            _ => self.determine_resignation_reason(),
        }
    }
    fn process_relationships(&mut self, ctx: &GlobalContext<'_>, result: &mut StaffResult) {
        if !ctx.simulation.is_week_beginning() {
            return;
        }
        let Some(event) = StaffWeekAmongThePlayers::roll(self.job_satisfaction) else {
            return;
        };
        self.add_event(match event {
            RelationshipEvent::PositiveInteraction => StaffEventType::PositiveInteraction,
            RelationshipEvent::Conflict => StaffEventType::Conflict,
            RelationshipEvent::MentorshipStarted => StaffEventType::MentorshipStarted,
            RelationshipEvent::TrustBuilt => StaffEventType::TrustBuilt,
        });
        result.relationship_event = Some(event);
    }

    fn evaluate_performance(&mut self, ctx: &GlobalContext<'_>, result: &mut StaffResult) {
        // Monthly performance evaluation
        let prev_effectiveness = self.recent_performance.training_effectiveness;

        // Calculate new performance metrics
        self.recent_performance = self.calculate_performance_metrics(ctx);
        self.recent_performance.last_evaluation_date = Some(ctx.simulation.date.date());

        // Report performance change
        if self.recent_performance.training_effectiveness > prev_effectiveness + 0.1 {
            result.performance_improved = true;
        } else if self.recent_performance.training_effectiveness < prev_effectiveness - 0.1 {
            result.performance_declined = true;
            self.add_event(StaffEventType::PerformanceDeclined);
        }

        // Board/management reaction to performance
        if self.recent_performance.training_effectiveness > 0.8 {
            self.job_satisfaction += 5.0;
            self.add_event(StaffEventType::PerformanceExcellent);
        }
    }

    fn process_professional_development(
        &mut self,
        ctx: &GlobalContext<'_>,
        result: &mut StaffResult,
    ) {
        // Check for license upgrade opportunities
        if self.should_upgrade_license() && RandomEngine::gen_f32() < 0.01 {
            // Small daily chance
            result.license_upgrade_available = true;
            self.add_event(StaffEventType::LicenseUpgrade);

            if self.attributes.ambition > 15.0 {
                result.wants_license_upgrade = true;
            }
        }

        // Learning from experience
        if ctx.simulation.is_month_beginning() {
            self.improve_attributes_from_experience();
        }

        // Attending courses or conferences
        if self.is_on_course(ctx.simulation.date.date()) {
            result.on_professional_development = true;
            self.fatigue = (self.fatigue - 5.0).max(0.0); // Courses are refreshing
            self.add_event(StaffEventType::ProfessionalDevelopment);
        }
    }

    fn process_scouting(&mut self, _ctx: &GlobalContext<'_>, _result: &mut StaffResult) {
        // Real scouting is now handled at country level (Country::process_scouting)
        // which has access to all clubs and players for cross-club evaluation.
    }

    // Helper methods

    fn wants_renewal(&self) -> bool {
        self.job_satisfaction > 40.0 && self.behaviour.state != PersonBehaviourState::Poor
    }

    fn calculate_desired_salary(&self) -> f32 {
        let base = self.contract.as_ref().map(|c| c.salary).unwrap_or(50000) as f32;
        let performance_multiplier = 1.0 + (self.recent_performance.training_effectiveness - 0.5);
        let ambition_multiplier = 1.0 + (self.attributes.ambition / 20.0) * 0.3;

        base * performance_multiplier * ambition_multiplier
    }

    fn calculate_workload(&self, _ctx: &GlobalContext<'_>) -> f32 {
        // Base workload from position
        let position_load = match self.contract.as_ref().map(|c| &c.position) {
            Some(StaffPosition::Manager) => 5.0,
            Some(StaffPosition::AssistantManager) => 4.0,
            Some(StaffPosition::Coach) => 3.0,
            Some(StaffPosition::FitnessCoach) => 2.5,
            Some(StaffPosition::GoalkeeperCoach) => 2.0,
            Some(StaffPosition::Scout) | Some(StaffPosition::ChiefScout) => 2.0,
            Some(StaffPosition::Physio) => 3.0,
            _ => 2.0,
        };

        // Additional load from training sessions
        let training_load = self.training_schedule.len() as f32 * 0.3;

        position_load + training_load
    }

    fn has_coaching_duties(&self) -> bool {
        matches!(
            self.contract.as_ref().map(|c| &c.position),
            Some(StaffPosition::Manager)
                | Some(StaffPosition::AssistantManager)
                | Some(StaffPosition::Coach)
                | Some(StaffPosition::FitnessCoach)
                | Some(StaffPosition::GoalkeeperCoach)
                | Some(StaffPosition::FirstTeamCoach)
                | Some(StaffPosition::YouthCoach)
        )
    }

    fn plan_weekly_training(&self, _ctx: &GlobalContext<'_>) -> Vec<StaffTrainingSession> {
        // Simplified training plan
        vec![
            // Monday - Recovery
            StaffTrainingSession {
                session_type: TrainingType::Recovery,
                intensity: TrainingIntensity::Light,
                duration_minutes: 60,
            },
            // Tuesday - Technical
            StaffTrainingSession {
                session_type: TrainingType::BallControl,
                intensity: TrainingIntensity::Moderate,
                duration_minutes: 90,
            },
            // Wednesday - Tactical
            StaffTrainingSession {
                session_type: TrainingType::TeamShape,
                intensity: TrainingIntensity::Moderate,
                duration_minutes: 90,
            },
            // Thursday - Physical
            StaffTrainingSession {
                session_type: TrainingType::Endurance,
                intensity: TrainingIntensity::High,
                duration_minutes: 75,
            },
            // Friday - Match preparation
            StaffTrainingSession {
                session_type: TrainingType::Positioning,
                intensity: TrainingIntensity::Light,
                duration_minutes: 60,
            },
        ]
    }

    fn get_todays_training(&self, date: NaiveDateTime) -> Option<&StaffTrainingSession> {
        // Map weekday to training session
        let weekday = date.weekday();
        let index = match weekday {
            Weekday::Mon => 0,
            Weekday::Tue => 1,
            Weekday::Wed => 2,
            Weekday::Thu => 3,
            Weekday::Fri => 4,
            _ => return None, // No training on weekends
        };

        self.training_schedule.get(index)
    }

    fn calculate_training_effectiveness(&self) -> f32 {
        let base = (self.staff_attributes.coaching.technical as f32
            + self.staff_attributes.coaching.tactical as f32
            + self.staff_attributes.coaching.fitness as f32
            + self.staff_attributes.coaching.mental as f32)
            / 80.0;

        let fatigue_penalty = if self.fatigue > 50.0 {
            1.0 - ((self.fatigue - 50.0) / 100.0)
        } else {
            1.0
        };

        let morale_bonus = self.job_satisfaction / 100.0;

        (base * fatigue_penalty * morale_bonus).clamp(0.1, 1.0)
    }

    fn is_underpaid(&self, salary: u32) -> bool {
        // Compare to market rate based on attributes and performance
        let expected_salary = self.calculate_market_value();
        salary < (expected_salary as u32)
    }

    fn calculate_market_value(&self) -> f32 {
        // Base salary by position and license
        let base = match self.license {
            StaffLicenseType::ContinentalPro => 100000.0,
            StaffLicenseType::ContinentalA => 70000.0,
            StaffLicenseType::ContinentalB => 50000.0,
            StaffLicenseType::ContinentalC => 35000.0,
            StaffLicenseType::NationalA => 30000.0,
            StaffLicenseType::NationalB => 25000.0,
            StaffLicenseType::NationalC => 20000.0,
        };

        let skill_multiplier = (self.staff_attributes.coaching.tactical as f32
            + self.staff_attributes.coaching.technical as f32)
            / 40.0
            + 0.5;

        base * skill_multiplier * self.recent_performance.training_effectiveness
    }

    fn calculate_resignation_probability(&self) -> f32 {
        let mut prob: f32 = 0.0;

        // Job satisfaction is primary factor
        if self.job_satisfaction < 20.0 {
            prob += 0.3;
        } else if self.job_satisfaction < 35.0 {
            prob += 0.1;
        }

        // Extreme fatigue
        if self.fatigue > 90.0 {
            prob += 0.2;
        }

        // Poor relationships
        if self.behaviour.state == PersonBehaviourState::Poor {
            prob += 0.15;
        }

        // Contract issues
        if self.contract.is_none() {
            prob += 0.1;
        } else if let Some(contract) = &self.contract
            && self.is_underpaid(contract.salary)
        {
            prob += 0.1;
        }

        prob.min(0.9) // Cap at 90% chance
    }

    fn determine_resignation_reason(&self) -> ResignationReason {
        if self.job_satisfaction < 30.0 {
            ResignationReason::LowSatisfaction
        } else if self.fatigue > 85.0 {
            ResignationReason::Burnout
        } else if self.behaviour.state == PersonBehaviourState::Poor {
            ResignationReason::PersonalReasons
        } else {
            ResignationReason::BetterOpportunity
        }
    }

    fn should_evaluate_performance(&self, date: NaiveDate) -> bool {
        // Monthly evaluation
        if let Some(last_eval) = self.recent_performance.last_evaluation_date {
            (date - last_eval).num_days() >= 30
        } else {
            true // First evaluation
        }
    }

    fn calculate_performance_metrics(&self, ctx: &GlobalContext<'_>) -> StaffPerformance {
        // Simplified calculation - would need actual team/player data
        StaffPerformance {
            training_effectiveness: self.calculate_training_effectiveness(),
            player_development_rate: (self.staff_attributes.coaching.working_with_youngsters
                as f32
                / 20.0),
            injury_prevention_rate: (self.staff_attributes.medical.sports_science as f32 / 20.0),
            tactical_implementation: (self.staff_attributes.coaching.tactical as f32 / 20.0),
            last_evaluation_date: Some(ctx.simulation.date.date()),
        }
    }

    fn should_upgrade_license(&self) -> bool {
        // Check if eligible for license upgrade
        match self.license {
            StaffLicenseType::NationalC => self.staff_attributes.coaching.tactical > 10,
            StaffLicenseType::NationalB => {
                self.staff_attributes.coaching.tactical > 12
                    && self.staff_attributes.coaching.technical > 12
            }
            StaffLicenseType::NationalA => {
                self.staff_attributes.coaching.tactical > 14
                    && self.staff_attributes.coaching.technical > 14
            }
            _ => false, // Continental licenses need special conditions
        }
    }

    fn improve_attributes_from_experience(&mut self) {
        let is_scout = self
            .contract
            .as_ref()
            .map(|c| matches!(c.position, StaffPosition::Scout | StaffPosition::ChiefScout))
            .unwrap_or(false);

        if is_scout {
            // Scouts sharpen judging skills by doing the job.
            // Higher ceiling for Chief Scouts means faster gains at the top end.
            if RandomEngine::gen_f32() < 0.25 {
                let improvement = 1;
                match IntegerUtils::random(0, 3) {
                    0 => {
                        self.staff_attributes.knowledge.judging_player_ability =
                            (self.staff_attributes.knowledge.judging_player_ability + improvement)
                                .min(20)
                    }
                    1 => {
                        self.staff_attributes.knowledge.judging_player_potential =
                            (self.staff_attributes.knowledge.judging_player_potential + improvement)
                                .min(20)
                    }
                    _ => {
                        self.staff_attributes.data_analysis.judging_player_data =
                            (self.staff_attributes.data_analysis.judging_player_data + improvement)
                                .min(20)
                    }
                }
            }
            return;
        }

        // Slow improvement over time
        if RandomEngine::gen_f32() < 0.3 {
            // Small chance of improvement each month
            let improvement = 1;

            // Improve a random coaching attribute
            match IntegerUtils::random(0, 6) {
                0 => {
                    self.staff_attributes.coaching.attacking =
                        (self.staff_attributes.coaching.attacking + improvement).min(20)
                }
                1 => {
                    self.staff_attributes.coaching.defending =
                        (self.staff_attributes.coaching.defending + improvement).min(20)
                }
                2 => {
                    self.staff_attributes.coaching.tactical =
                        (self.staff_attributes.coaching.tactical + improvement).min(20)
                }
                3 => {
                    self.staff_attributes.coaching.technical =
                        (self.staff_attributes.coaching.technical + improvement).min(20)
                }
                4 => {
                    self.staff_attributes.coaching.fitness =
                        (self.staff_attributes.coaching.fitness + improvement).min(20)
                }
                _ => {
                    self.staff_attributes.coaching.mental =
                        (self.staff_attributes.coaching.mental + improvement).min(20)
                }
            }
        }
    }

    fn is_on_course(&self, date: NaiveDate) -> bool {
        // Simplified - courses in January
        date.month() == 1 && date.day() >= 15 && date.day() <= 20
    }
}

#[derive(Debug, Clone, Default)]
pub struct StaffContractResult {
    pub expired: bool,
    pub no_contract: bool,
    pub negotiating: bool,
    pub urgent: bool,
    pub wants_renewal: bool,
    pub wants_improved_terms: bool,
    pub likely_to_leave: bool,
    pub leaving: bool,
    pub deserves_contract: bool,
    pub requested_salary: f32,
}

#[derive(Debug, Clone, Default)]
pub struct StaffTrainingResult {
    pub sessions_planned: u8,
    pub session_conducted: bool,
    pub effectiveness: f32,
    pub session_type: TrainingType,
    pub team_id: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResignationReason {
    LowSatisfaction,
    Burnout,
    PersonalReasons,
    BetterOpportunity,
    Retirement,
}

#[derive(Debug, Clone)]
pub enum HealthIssue {
    StressRelated,
    PhysicalInjury,
    Illness,
}

#[derive(Debug, Clone)]
pub enum RelationshipEvent {
    PositiveInteraction,
    Conflict,
    MentorshipStarted,
    TrustBuilt,
}

/// One staff member's week among the players, rolled every Monday.
///
/// Which way it goes slides off his job satisfaction rather than
/// stepping over it: a settled coach builds things, a disillusioned one
/// breaks them, and every reading in between is reachable. Nothing
/// happening is by far the commonest week.
pub struct StaffWeekAmongThePlayers;

impl StaffWeekAmongThePlayers {
    /// An ordinary good week with somebody. The floor keeps it possible
    /// for a coach who hates the job — he still has to take sessions.
    const POSITIVE: f32 = 0.10;
    const POSITIVE_FLOOR: f32 = 0.4;
    /// Friction, at zero satisfaction and fading to nothing as the job
    /// stops grating.
    const CONFLICT: f32 = 0.05;
    /// The two heavier turns, which need a coach who is invested:
    /// taking somebody under his wing, and a real step up in a working
    /// relationship.
    const MENTORSHIP: f32 = 0.015;
    const TRUST: f32 = 0.02;

    fn roll(job_satisfaction: f32) -> Option<RelationshipEvent> {
        let warmth = (job_satisfaction / 100.0).clamp(0.0, 1.0);
        let odds = [
            (RelationshipEvent::Conflict, Self::CONFLICT * (1.0 - warmth)),
            (
                RelationshipEvent::MentorshipStarted,
                Self::MENTORSHIP * warmth,
            ),
            (RelationshipEvent::TrustBuilt, Self::TRUST * warmth),
            (
                RelationshipEvent::PositiveInteraction,
                Self::POSITIVE * (Self::POSITIVE_FLOOR + (1.0 - Self::POSITIVE_FLOOR) * warmth),
            ),
        ];
        let mut roll = RandomEngine::gen_f32();
        for (event, chance) in odds {
            if roll < chance {
                return Some(event);
            }
            roll -= chance;
        }
        None
    }
}

#[derive(Debug, Clone)]
pub enum StaffLicenseType {
    ContinentalPro,
    ContinentalA,
    ContinentalB,
    ContinentalC,
    NationalA,
    NationalB,
    NationalC,
}

// Default implementations
impl Default for StaffPerformance {
    fn default() -> Self {
        StaffPerformance {
            training_effectiveness: 0.5,
            player_development_rate: 0.5,
            injury_prevention_rate: 0.5,
            tactical_implementation: 0.5,
            last_evaluation_date: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StaffTrainingSession {
    pub session_type: TrainingType,
    pub intensity: TrainingIntensity,
    pub duration_minutes: u16,
}

// Additional helper trait implementations
impl StaffClubContract {
    pub fn days_to_expiration(&self, now: NaiveDateTime) -> i64 {
        (self.expired - now.date()).num_days()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StaffStatus;
    use crate::club::mind::organs::memory::{ActorRef, EpisodeKind, MindEpisode};
    use crate::club::mind::verdict::MindOption;
    use crate::club::staff::mind::{StaffSubMind, WelfareMind};
    use crate::club::staff::{StaffAppointment, StaffTitle};

    fn make_contracted_staff(id: u32, position: StaffPosition) -> Staff {
        let mut staff = StaffStub::build();
        staff.id = id;
        staff.contract = Some(StaffClubContract::new(
            50_000,
            chrono::NaiveDate::from_ymd_opt(2030, 6, 30).unwrap(),
            position,
            StaffStatus::Active,
        ));
        staff
    }

    #[test]
    fn a_new_job_carries_preferences_and_personal_history_but_starts_with_a_fresh_plan() {
        use crate::club::staff::CoachProfile;
        use crate::r#match::engine::teamplay::coach::CoachCard;
        use chrono::Days;
        let day = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let mut coach = make_contracted_staff(7, StaffPosition::Manager);
        coach.staff_attributes.coaching.fitness = 18;
        coach.staff_attributes.coaching.working_with_youngsters = 19;
        coach.staff_attributes.mental.man_management = 20;
        let card = CoachCard::of_head_coach(&coach).unwrap();
        let profile = CoachProfile::from_staff(&coach);
        for id in [11, 12] {
            coach.player_joined_at(id, 1, 18, day);
            coach
                .squad_plan
                .force_role(id, PlannedRole::Cornerstone, day);
        }
        coach.handed_debut(11, 1, 18, day);
        assert!(!coach.squad_plan.is_empty());
        let next = day + Days::new(360);
        coach.leave_club_as(1, SeparationCause::IMovedOn, next);
        coach.remember(EpisodeKind::AppointedManager, ActorRef::club(2), next, 2);
        assert!(coach.squad_plan.is_empty());
        assert_eq!(coach.squad_plan.total_share(), 0.0);
        assert_eq!(CoachCard::of_head_coach(&coach), Some(card));
        let current = CoachProfile::from_staff(&coach);
        assert_eq!(current.youth_preference, profile.youth_preference);
        assert_eq!(current.man_management, profile.man_management);
        assert_eq!(current.conservatism, profile.conservatism);
        assert!(coach.affinity_for(11, next) > coach.affinity_for(12, next));
        let record = coach.dossiers.get_mut(11).unwrap();
        assert!(record.reunion_stance() > 0.0);
        record.scars.insert(ScarFlags::WENT_PUBLIC);
        record.refresh_scar_strength(15.0);
        assert!(record.reunion_stance() < 0.0);
        assert!(coach.affinity_for(11, next) < coach.affinity_for(12, next));
        assert!(coach.squad_plan.is_empty());
    }

    #[test]
    fn authority_tracks_contracts_and_limits_delegation_to_the_serving_manager() {
        let day = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let mut collection = StaffCollection::new(vec![
            make_contracted_staff(1, StaffPosition::Coach),
            make_contracted_staff(2, StaffPosition::AssistantManager),
            make_contracted_staff(3, StaffPosition::CaretakerManager),
        ]);
        collection.set_date(day);
        assert!(collection.delegate_morale(2, day, day.succ_opt().unwrap()));
        assert_eq!(collection.morale_speaker(day).unwrap().id, 2);
        assert_eq!(collection.head_coach().id, 3);
        collection
            .staffs
            .push(make_contracted_staff(4, StaffPosition::Manager));
        for _ in 0..2 {
            collection.staffs.reverse();
            collection.set_date(day);
            assert_eq!(collection.head_coach().id, 4);
            assert_eq!(collection.squad_planner_mut().id, 4);
            assert_eq!(collection.head_coach_mut().unwrap().id, 4);
            assert_eq!(collection.manager_mut().unwrap().id, 4);
            assert_eq!(collection.morale_speaker(day).unwrap().id, 4);
        }
        collection
            .find_mut(4)
            .unwrap()
            .contract
            .as_mut()
            .unwrap()
            .expired = day;
        assert_eq!(collection.morale_speaker(day).unwrap().id, 3);
        collection.staffs.clear();
        assert!(collection.social_head_coach().is_none());
        assert!(collection.head_coach_mut().is_none());
        assert!(collection.morale_speaker(day).is_none());
    }

    #[test]
    fn appointment_changes_leave_the_person_intact() {
        let mut staff = make_contracted_staff(10, StaffPosition::Physio);
        assert!(!staff.origin.is_imported());
        assert!(staff.origin.birthday_known());
        staff.origin = StaffOrigin::Imported {
            birthday_known: false,
        };
        let job = staff.contract.as_mut().unwrap();
        assert!(job.appointment.is_none());
        job.appointment = Some(StaffAppointment {
            title: StaffTitle::Doctor,
            squad: Some(TeamType::U20),
        });
        job.reassign(StaffPosition::HeadOfPhysio);
        assert!(job.appointment.is_none());
        staff.contract = make_contracted_staff(20, StaffPosition::Coach).contract;
        assert!(staff.contract.unwrap().appointment.is_none());
        assert!(staff.origin.is_imported() && !staff.origin.birthday_known());
        assert_eq!(staff.id, 10);
    }

    #[test]
    fn manager_selection_picks_highest_tactical_man_management() {
        let mut weak = make_contracted_staff(1, StaffPosition::Manager);
        let mut strong = make_contracted_staff(2, StaffPosition::Manager);
        weak.staff_attributes.knowledge.tactical_knowledge = 5;
        weak.staff_attributes.mental.man_management = 5;
        strong.staff_attributes.knowledge.tactical_knowledge = 18;
        strong.staff_attributes.mental.man_management = 17;
        // Insert "weak" first so the old "first match" logic would pick it.
        let collection = StaffCollection::new(vec![weak, strong]);
        // get_by_position is the routing-by-relevance entry point; the
        // separate `manager()` helper uses `find_by_any_position` which
        // is intentionally first-match for the seat-filling check.
        let chosen = collection.get_by_position(StaffPosition::Manager);
        assert_eq!(chosen.id, 2);
    }

    #[test]
    fn goalkeeper_coach_selection_prefers_gk_specialism_over_outfield_skills() {
        // Both are GoalkeeperCoaches. One is a strong outfield coach but
        // mediocre GK specialist; the other is a weak outfield coach but
        // strong GK specialist. Selection must follow the GK signal.
        let mut outfield_strong = make_contracted_staff(1, StaffPosition::GoalkeeperCoach);
        outfield_strong.staff_attributes.coaching.technical = 18;
        outfield_strong.staff_attributes.goalkeeping.shot_stopping = 5;
        outfield_strong.staff_attributes.goalkeeping.handling = 5;
        outfield_strong.staff_attributes.goalkeeping.distribution = 5;

        let mut gk_specialist = make_contracted_staff(2, StaffPosition::GoalkeeperCoach);
        gk_specialist.staff_attributes.coaching.technical = 5;
        gk_specialist.staff_attributes.goalkeeping.shot_stopping = 18;
        gk_specialist.staff_attributes.goalkeeping.handling = 17;
        gk_specialist.staff_attributes.goalkeeping.distribution = 16;

        let collection = StaffCollection::new(vec![outfield_strong, gk_specialist]);
        let chosen = collection.get_by_position(StaffPosition::GoalkeeperCoach);
        assert_eq!(chosen.id, 2);
    }

    #[test]
    fn physio_selection_prefers_physiotherapy_and_sports_science() {
        let mut weak = make_contracted_staff(1, StaffPosition::Physio);
        weak.staff_attributes.medical.physiotherapy = 5;
        weak.staff_attributes.medical.sports_science = 5;
        let mut strong = make_contracted_staff(2, StaffPosition::Physio);
        strong.staff_attributes.medical.physiotherapy = 18;
        strong.staff_attributes.medical.sports_science = 16;
        let collection = StaffCollection::new(vec![weak, strong]);
        let chosen = collection.get_by_position(StaffPosition::Physio);
        assert_eq!(chosen.id, 2);
    }

    #[test]
    fn scout_selection_prefers_judging_attributes() {
        let mut generalist = make_contracted_staff(1, StaffPosition::Scout);
        generalist.staff_attributes.knowledge.judging_player_ability = 6;
        generalist
            .staff_attributes
            .knowledge
            .judging_player_potential = 6;
        generalist.staff_attributes.mental.adaptability = 18;
        let mut specialist = make_contracted_staff(2, StaffPosition::Scout);
        specialist.staff_attributes.knowledge.judging_player_ability = 17;
        specialist
            .staff_attributes
            .knowledge
            .judging_player_potential = 18;
        specialist.staff_attributes.mental.adaptability = 8;
        let collection = StaffCollection::new(vec![generalist, specialist]);
        let chosen = collection.get_by_position(StaffPosition::Scout);
        assert_eq!(chosen.id, 2);
    }

    #[test]
    fn youth_coach_selection_prefers_working_with_youngsters() {
        let mut technical = make_contracted_staff(1, StaffPosition::YouthCoach);
        technical.staff_attributes.coaching.working_with_youngsters = 5;
        technical.staff_attributes.coaching.technical = 18;
        technical.staff_attributes.coaching.tactical = 18;
        let mut youth_focus = make_contracted_staff(2, StaffPosition::YouthCoach);
        youth_focus
            .staff_attributes
            .coaching
            .working_with_youngsters = 18;
        youth_focus.staff_attributes.coaching.technical = 8;
        youth_focus.staff_attributes.coaching.tactical = 8;
        let collection = StaffCollection::new(vec![technical, youth_focus]);
        let chosen = collection.get_by_position(StaffPosition::YouthCoach);
        assert_eq!(chosen.id, 2);
    }

    #[test]
    fn empty_position_falls_back_to_stub() {
        // Collection has no managers — a Manager lookup should return
        // the stub (id 0), not panic.
        let coach = make_contracted_staff(1, StaffPosition::Coach);
        let collection = StaffCollection::new(vec![coach]);
        let chosen = collection.get_by_position(StaffPosition::Manager);
        assert_eq!(chosen.id, 0);
    }

    // ── Resignation: the die roll, and what replaced it ─────────────
    //
    // `docs/staff_mind.md` §2.4. The old path was four step-functions on
    // `job_satisfaction` and then `rand::random::<f32>() < prob`. What
    // follows pins the three zones the mind introduced, and the one that
    // matters most is the first: where the mind is silent, nothing about
    // the old behaviour changed.

    /// A contented manager: nothing for `calculate_resignation_probability`
    /// to add up, and nothing for any faculty to say.
    fn settled_manager() -> Staff {
        let mut staff = make_contracted_staff(1, StaffPosition::Manager);
        staff.job_satisfaction = 70.0;
        staff.fatigue = 10.0;
        staff
    }

    #[test]
    fn a_manager_with_nothing_wrong_never_resigns_and_never_hears_from_his_mind() {
        let staff = settled_manager();
        assert!(
            staff.mind.deliberate(MindOption::Resign).is_empty(),
            "an untroubled mind has no argument to make"
        );

        // The old path, unchanged: probability 0, so the roll can never
        // fire however many times it is taken.
        for _ in 0..200 {
            let mut result = StaffResult::new(staff.id);
            staff.check_resignation_triggers(&mut result);
            assert!(!result.resigned);
            assert!(!result.resignation_risk);
        }
    }

    #[test]
    fn a_finished_manager_walks_without_a_die_roll() {
        // Burnt out, out of appetite, and reading his own position as
        // hopeless — three faculties agreeing. This is the process the
        // coin flip was standing in for.
        let mut staff = settled_manager();
        staff.mind.welfare = WelfareMind::default();
        for _ in 0..40 {
            staff.mind.welfare.observe(
                &MindEpisode::new(
                    EpisodeKind::LostTheDressingRoom,
                    ActorRef::club(7),
                    7,
                    1_000,
                    -0.9,
                    0.9,
                ),
                &mut staff.mind.organs,
            );
        }
        assert!(staff.mind.welfare.is_burnt_out());

        // Deterministic: the same input, two hundred times, one answer.
        for _ in 0..200 {
            let mut result = StaffResult::new(staff.id);
            staff.check_resignation_triggers(&mut result);
            assert!(result.resigned, "he has decided, and it is not a coin flip");
            assert_eq!(
                result.resignation_reason,
                Some(ResignationReason::Burnout),
                "and the reason is the loudest thing he was arguing"
            );
        }
    }

    #[test]
    fn reasons_to_stay_stop_the_roll_a_bad_week_used_to_win() {
        // Low satisfaction, so the legacy probability is non-zero and the
        // old path would keep rolling every single tick. But the
        // supporters are with him and he is not finished — the third
        // zone, which the old path had no way to express.
        let mut staff = settled_manager();
        staff.job_satisfaction = 15.0;
        assert!(
            staff.calculate_resignation_probability() > 0.0,
            "the legacy path would be rolling here"
        );

        for _ in 0..30 {
            staff.mind.authority.observe(
                &MindEpisode::new(
                    EpisodeKind::SupportersSangMyName,
                    ActorRef::fans(7),
                    7,
                    1_000,
                    0.8,
                    0.8,
                ),
                &mut staff.mind.organs,
            );
        }
        let verdict = staff.mind.deliberate(MindOption::Resign);
        assert!(!verdict.is_empty() && verdict.net() <= Staff::STAYS);

        for _ in 0..200 {
            let mut result = StaffResult::new(staff.id);
            staff.check_resignation_triggers(&mut result);
            assert!(
                !result.resigned,
                "a man with the crowd behind him does not quit on a bad week"
            );
        }
    }
}

#[cfg(test)]
mod staff_week_among_the_players_tests {
    use super::*;

    /// The pass hung off `date.hour() == 12` for a clock that never
    /// leaves midnight, so no staff member ever had a week with
    /// anybody. Whatever else it does, it has to produce something.
    #[test]
    fn a_settled_coach_eventually_has_a_week_worth_recording() {
        let any = (0..400).any(|_| StaffWeekAmongThePlayers::roll(80.0).is_some());
        assert!(any);
    }

    /// The old code stepped over job satisfaction at 40 and 70. It
    /// slides now, and the direction is the whole point: a coach who
    /// likes the job does not pick fights.
    #[test]
    fn a_happy_coach_never_picks_a_fight() {
        for _ in 0..2_000 {
            assert!(!matches!(
                StaffWeekAmongThePlayers::roll(100.0),
                Some(RelationshipEvent::Conflict)
            ));
        }
    }

    /// And a disillusioned one never takes anybody under his wing.
    #[test]
    fn a_disillusioned_coach_invests_in_nobody() {
        for _ in 0..2_000 {
            assert!(!matches!(
                StaffWeekAmongThePlayers::roll(0.0),
                Some(RelationshipEvent::MentorshipStarted) | Some(RelationshipEvent::TrustBuilt)
            ));
        }
    }

    /// Most weeks nothing happens. A pass that fired every week for
    /// every staff member is how the feed filled with noise before.
    #[test]
    fn most_weeks_are_quiet() {
        let happened = (0..4_000)
            .filter(|_| StaffWeekAmongThePlayers::roll(100.0).is_some())
            .count();
        assert!(happened < 4_000 / 4, "{happened} of 4000");
    }
}
