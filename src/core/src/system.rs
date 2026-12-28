//! Identity, cadence, metadata, outcomes, traces and the ordered schedule.

use std::collections::HashMap;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::time::{Duration, Instant};

pub use crate::calendar::TickCalendar;

/// Stable identity for a tick system.
///
/// Ids are static strings: a schedule validates dependencies by id before it
/// runs, and the trace reports the same value a test asserts against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SystemId(&'static str);

impl SystemId {
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl Display for SystemId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        formatter.write_str(self.0)
    }
}

/// When a system is due.
///
/// A cadence is declared by the system and gated by one [`TickCalendar`] for
/// the whole run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cadence {
    Daily,
    Weekly,
    WeeklyOrMonthly,
    Monthly,
    SeasonStart,
    OnDemand,
}

impl Cadence {
    /// Whether this cadence participates in a scheduled tick at all. An
    /// on-demand system is only run by its explicit entry point.
    pub const fn is_scheduled(self) -> bool {
        !matches!(self, Self::OnDemand)
    }
}

/// Identity, cadence and ordering metadata shared by every scope.
pub trait SystemMeta {
    fn id(&self) -> SystemId;

    fn cadence(&self) -> Cadence;

    /// Systems this one needs to have run first. The schedule rejects a plan
    /// where a dependency is absent or appears after its dependent.
    fn dependencies(&self) -> &'static [SystemId] {
        &[]
    }
}

impl<T: SystemMeta + ?Sized> SystemMeta for Box<T> {
    fn id(&self) -> SystemId {
        (**self).id()
    }

    fn cadence(&self) -> Cadence {
        (**self).cadence()
    }

    fn dependencies(&self) -> &'static [SystemId] {
        (**self).dependencies()
    }
}

/// Calendar and diagnostic policy for a prepared scope.
pub trait TickContext {
    fn calendar(&self) -> TickCalendar;

    /// Direct schedule calls return a trace. A simulation that discards
    /// every report can skip both clock reads and the report buffer.
    fn trace_systems(&self) -> bool {
        true
    }
}

/// How much a system changed and decided during one run. A system that only
/// mutates its own state reports zero decisions and its state-change count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SystemOutcome {
    pub decisions: u32,
    pub state_changes: u32,
}

impl SystemOutcome {
    pub const fn new(decisions: u32, state_changes: u32) -> Self {
        Self {
            decisions,
            state_changes,
        }
    }

    pub const fn unchanged() -> Self {
        Self::new(0, 0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemReport {
    pub id: SystemId,
    pub cadence: Cadence,
    pub order: usize,
    pub elapsed: Duration,
    pub decisions: u32,
    pub state_changes: u32,
}

impl SystemReport {
    pub const fn new(
        id: SystemId,
        cadence: Cadence,
        elapsed: Duration,
        outcome: SystemOutcome,
    ) -> Self {
        Self {
            id,
            cadence,
            order: 0,
            elapsed,
            decisions: outcome.decisions,
            state_changes: outcome.state_changes,
        }
    }

    pub const fn with_order(mut self, order: usize) -> Self {
        self.order = order;
        self
    }
}

/// Diagnostic trace of one schedule run.
///
/// Game logic never reads the trace. Tests use it to lock the declared order
/// and to observe what each system decided and changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemTrace {
    reports: Vec<SystemReport>,
}

impl SystemTrace {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a report at the next position in the run. The trace owns the
    /// order, so a system cannot claim one.
    pub fn record(&mut self, report: SystemReport) {
        let order = self.reports.len();
        self.reports.push(report.with_order(order));
    }

    pub fn reports(&self) -> &[SystemReport] {
        &self.reports
    }

    pub fn iter(&self) -> impl Iterator<Item = &SystemReport> {
        self.reports.iter()
    }

    pub fn ids(&self) -> impl Iterator<Item = SystemId> + '_ {
        self.reports.iter().map(|report| report.id)
    }

    pub fn total_decisions(&self) -> u32 {
        self.reports.iter().map(|report| report.decisions).sum()
    }

    pub fn total_state_changes(&self) -> u32 {
        self.reports.iter().map(|report| report.state_changes).sum()
    }

    pub fn len(&self) -> usize {
        self.reports.len()
    }

    pub fn is_empty(&self) -> bool {
        self.reports.is_empty()
    }
}

/// Ordered, validated system plans.
///
/// The schedule is the only place a tick's order is stated. Construction
/// rejects a plan whose declared dependencies are absent or out of order, so a
/// bad plan fails before any aggregate is mutated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemScheduleError {
    DuplicateSystem {
        system: SystemId,
    },
    MissingDependency {
        system: SystemId,
        dependency: SystemId,
    },
    DependencyAfterDependent {
        system: SystemId,
        dependency: SystemId,
    },
}

impl Display for SystemScheduleError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        match *self {
            Self::DuplicateSystem { system } => {
                write!(formatter, "system {system} is registered twice")
            }
            Self::MissingDependency { system, dependency } => {
                write!(
                    formatter,
                    "system {system} requires missing system {dependency}"
                )
            }
            Self::DependencyAfterDependent { system, dependency } => write!(
                formatter,
                "system {system} requires {dependency}, which runs after it"
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SystemSchedule<S> {
    systems: Vec<S>,
}

impl<S: SystemMeta> SystemSchedule<S> {
    pub fn new(systems: Vec<S>) -> Result<Self, SystemScheduleError> {
        let mut positions = HashMap::with_capacity(systems.len());
        for (position, system) in systems.iter().enumerate() {
            if positions.insert(system.id(), position).is_some() {
                return Err(SystemScheduleError::DuplicateSystem {
                    system: system.id(),
                });
            }
        }

        for (position, system) in systems.iter().enumerate() {
            for dependency in system.dependencies() {
                let Some(&dependency_position) = positions.get(dependency) else {
                    return Err(SystemScheduleError::MissingDependency {
                        system: system.id(),
                        dependency: *dependency,
                    });
                };
                if dependency_position >= position {
                    return Err(SystemScheduleError::DependencyAfterDependent {
                        system: system.id(),
                        dependency: *dependency,
                    });
                }
            }
        }

        Ok(Self { systems })
    }

    pub fn systems(&self) -> &[S] {
        &self.systems
    }

    pub fn iter(&self) -> impl Iterator<Item = &S> {
        self.systems.iter()
    }

    pub fn due(&self, calendar: &TickCalendar) -> impl Iterator<Item = &S> {
        let calendar = *calendar;
        self.systems
            .iter()
            .filter(move |system| calendar.is_due(system.cadence()))
    }

    pub fn len(&self) -> usize {
        self.systems.len()
    }

    pub fn is_empty(&self) -> bool {
        self.systems.is_empty()
    }

    pub fn into_systems(self) -> Vec<S> {
        self.systems
    }

    /// The one due/timing/trace loop. Every scope delegates here.
    ///
    /// The subject, context and result are generic because the kernel names no
    /// domain type; `apply` supplies the scope's system call.
    pub fn run_with<Sbj, Ctx, Out>(
        &self,
        subject: &mut Sbj,
        ctx: &Ctx,
        out: &mut Out,
        mut apply: impl FnMut(&S, &mut Sbj, &Ctx, &mut Out) -> SystemOutcome,
    ) -> SystemTrace
    where
        Ctx: TickContext,
    {
        let mut trace = SystemTrace::new();
        let recording = ctx.trace_systems();
        for system in self.due(&ctx.calendar()) {
            let started = recording.then(Instant::now);
            let outcome = apply(system, subject, ctx, out);
            if let Some(started) = started {
                trace.record(SystemReport::new(
                    system.id(),
                    system.cadence(),
                    started.elapsed(),
                    outcome,
                ));
            }
        }
        trace
    }
}

#[cfg(test)]
mod id_tests {
    use super::SystemId;

    #[test]
    fn id_keeps_its_name_and_orders_by_it() {
        let daily = SystemId::new("club.daily");
        let weekly = SystemId::new("club.weekly");

        assert_eq!(daily.as_str(), "club.daily");
        assert_eq!(daily.to_string(), "club.daily");
        assert_eq!(daily, SystemId::new("club.daily"));
        assert!(daily < weekly);
    }
}

#[cfg(test)]
mod meta_tests {
    use std::time::Duration;

    use super::{Cadence, SystemId, SystemMeta, SystemOutcome, SystemReport};

    struct Stub;

    impl SystemMeta for Stub {
        fn id(&self) -> SystemId {
            SystemId::new("stub.daily")
        }

        fn cadence(&self) -> Cadence {
            Cadence::Daily
        }
    }

    #[test]
    fn metadata_is_identity_and_cadence() {
        let stub = Stub;

        assert_eq!(stub.id().as_str(), "stub.daily");
        assert_eq!(stub.cadence(), Cadence::Daily);
        assert!(stub.dependencies().is_empty());
    }

    #[test]
    fn report_carries_order_counts_and_timing() {
        let outcome = SystemOutcome::new(3, 7);
        let report = SystemReport::new(
            SystemId::new("stub.daily"),
            Cadence::Daily,
            Duration::from_millis(12),
            outcome,
        )
        .with_order(4);

        assert_eq!(report.id.as_str(), "stub.daily");
        assert_eq!(report.cadence, Cadence::Daily);
        assert_eq!(report.order, 4);
        assert_eq!(report.decisions, 3);
        assert_eq!(report.state_changes, 7);
        assert_eq!(report.elapsed, Duration::from_millis(12));
    }
}

#[cfg(test)]
mod trace_tests {
    use std::time::Duration;

    use super::{Cadence, SystemId, SystemOutcome, SystemReport, SystemTrace};

    fn report(name: &'static str, cadence: Cadence, decisions: u32, changes: u32) -> SystemReport {
        SystemReport::new(
            SystemId::new(name),
            cadence,
            Duration::from_millis(1),
            SystemOutcome::new(decisions, changes),
        )
    }

    #[test]
    fn records_identity_cadence_order_and_counts() {
        let mut trace = SystemTrace::new();
        trace.record(report("daily", Cadence::Daily, 2, 5));
        trace.record(report("weekly", Cadence::Weekly, 1, 3));

        let reports = trace.reports();
        assert_eq!(reports[0].id.as_str(), "daily");
        assert_eq!(reports[0].cadence, Cadence::Daily);
        assert_eq!(reports[0].order, 0);
        assert_eq!(reports[0].decisions, 2);
        assert_eq!(reports[0].state_changes, 5);

        assert_eq!(reports[1].id.as_str(), "weekly");
        assert_eq!(reports[1].cadence, Cadence::Weekly);
        assert_eq!(reports[1].order, 1);
        assert_eq!(reports[1].decisions, 1);
        assert_eq!(reports[1].state_changes, 3);

        assert_eq!(trace.total_decisions(), 3);
        assert_eq!(trace.total_state_changes(), 8);
        assert_eq!(
            trace.ids().collect::<Vec<_>>(),
            vec![SystemId::new("daily"), SystemId::new("weekly"),]
        );
    }
}

#[cfg(test)]
mod schedule_tests {
    use chrono::NaiveDate;

    use super::{
        Cadence, SystemId, SystemMeta, SystemOutcome, SystemSchedule, SystemScheduleError,
        TickCalendar, TickContext,
    };

    const A: SystemId = SystemId::new("test.a");
    const B: SystemId = SystemId::new("test.b");
    const C: SystemId = SystemId::new("test.c");

    #[derive(Debug)]
    struct TestSystem {
        id: SystemId,
        cadence: Cadence,
        dependencies: &'static [SystemId],
    }

    impl TestSystem {
        const fn new(id: SystemId, cadence: Cadence, dependencies: &'static [SystemId]) -> Self {
            Self {
                id,
                cadence,
                dependencies,
            }
        }
    }

    impl SystemMeta for TestSystem {
        fn id(&self) -> SystemId {
            self.id
        }

        fn cadence(&self) -> Cadence {
            self.cadence
        }

        fn dependencies(&self) -> &'static [SystemId] {
            self.dependencies
        }
    }

    struct TestContext {
        calendar: TickCalendar,
    }

    impl TestContext {
        const fn new(calendar: TickCalendar) -> Self {
            Self { calendar }
        }
    }

    impl TickContext for TestContext {
        fn calendar(&self) -> TickCalendar {
            self.calendar
        }
    }

    fn calendar(week: bool, month: bool) -> TickCalendar {
        TickCalendar::new(
            NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date"),
            week,
            month,
            false,
        )
    }

    #[test]
    fn a_partial_schedule_with_satisfied_dependencies_is_valid() {
        let schedule = SystemSchedule::new(vec![
            TestSystem::new(A, Cadence::Daily, &[]),
            TestSystem::new(C, Cadence::Weekly, &[A]),
        ])
        .expect("plan is valid");

        assert_eq!(schedule.len(), 2);
        assert_eq!(schedule.systems()[1].dependencies(), &[A]);
    }

    #[test]
    fn a_missing_dependency_is_rejected() {
        let error = SystemSchedule::new(vec![TestSystem::new(A, Cadence::Daily, &[B])])
            .expect_err("missing dependency must fail");

        assert_eq!(
            error,
            SystemScheduleError::MissingDependency {
                system: A,
                dependency: B,
            }
        );
    }

    #[test]
    fn a_dependency_declared_after_its_dependent_is_rejected() {
        let error = SystemSchedule::new(vec![
            TestSystem::new(A, Cadence::Daily, &[B]),
            TestSystem::new(B, Cadence::Daily, &[]),
        ])
        .expect_err("out-of-order dependency must fail");

        assert_eq!(
            error,
            SystemScheduleError::DependencyAfterDependent {
                system: A,
                dependency: B,
            }
        );
    }

    #[test]
    fn duplicate_systems_are_rejected() {
        let error = SystemSchedule::new(vec![
            TestSystem::new(A, Cadence::Daily, &[]),
            TestSystem::new(A, Cadence::Weekly, &[]),
        ])
        .expect_err("duplicate system must fail");

        assert_eq!(error, SystemScheduleError::DuplicateSystem { system: A });
    }

    #[test]
    fn gating_keeps_declared_order() {
        let schedule = SystemSchedule::new(vec![
            TestSystem::new(A, Cadence::Daily, &[]),
            TestSystem::new(B, Cadence::Weekly, &[A]),
            TestSystem::new(C, Cadence::Monthly, &[]),
        ])
        .expect("plan is valid");

        let due: Vec<_> = schedule
            .due(&calendar(true, true))
            .map(SystemMeta::id)
            .collect();
        assert_eq!(due, vec![A, B, C]);

        let due: Vec<_> = schedule
            .due(&calendar(false, false))
            .map(SystemMeta::id)
            .collect();
        assert_eq!(due, vec![A]);
    }

    #[test]
    fn run_with_gates_daily_and_weekly_systems() {
        let schedule = SystemSchedule::new(vec![
            TestSystem::new(A, Cadence::Daily, &[]),
            TestSystem::new(B, Cadence::Weekly, &[A]),
        ])
        .expect("plan is valid");
        let mut subject = 0u32;
        let mut out = Vec::new();

        let ctx = TestContext::new(calendar(false, false));
        let trace = schedule.run_with(&mut subject, &ctx, &mut out, |system, _, _, out| {
            out.push(system.id());
            SystemOutcome::unchanged()
        });
        assert_eq!(trace.ids().collect::<Vec<_>>(), vec![A]);

        let ctx = TestContext::new(calendar(true, false));
        let trace = schedule.run_with(&mut subject, &ctx, &mut out, |system, _, _, out| {
            out.push(system.id());
            SystemOutcome::unchanged()
        });
        assert_eq!(trace.ids().collect::<Vec<_>>(), vec![A, B]);
    }

    #[test]
    fn untraced_run_applies_the_same_due_systems_without_allocating_reports() {
        struct Untraced;
        impl TickContext for Untraced {
            fn calendar(&self) -> TickCalendar {
                calendar(true, false)
            }

            fn trace_systems(&self) -> bool {
                false
            }
        }

        let schedule = SystemSchedule::new(vec![
            TestSystem::new(A, Cadence::Daily, &[]),
            TestSystem::new(B, Cadence::Monthly, &[]),
            TestSystem::new(C, Cadence::Weekly, &[A]),
        ])
        .unwrap();
        let mut applied = Vec::new();
        let mut subject = 0;
        let trace = schedule.run_with(&mut subject, &Untraced, &mut applied, |s, n, _, out| {
            *n += 1;
            out.push(s.id());
            SystemOutcome::new(1, 1)
        });
        assert_eq!(subject, 2);
        assert_eq!(applied, [A, C]);
        assert_eq!(trace.reports.capacity(), 0);
    }

    #[test]
    fn run_with_records_the_trace_in_run_order() {
        let schedule = SystemSchedule::new(vec![
            TestSystem::new(A, Cadence::Daily, &[]),
            TestSystem::new(B, Cadence::Weekly, &[A]),
        ])
        .expect("plan is valid");
        let mut subject = 0u32;
        let mut out = Vec::new();
        let ctx = TestContext::new(calendar(true, false));

        let trace = schedule.run_with(&mut subject, &ctx, &mut out, |system, _, _, out| {
            out.push(system.id());
            SystemOutcome::new(1, 1)
        });

        assert_eq!(out, vec![A, B]);
        assert_eq!(
            trace
                .reports()
                .iter()
                .map(|report| (report.id, report.order))
                .collect::<Vec<_>>(),
            vec![(A, 0), (B, 1)]
        );
        assert_eq!(trace.total_decisions(), 2);
        assert_eq!(trace.total_state_changes(), 2);
    }

    #[test]
    fn run_with_skips_a_system_that_is_never_due() {
        let schedule = SystemSchedule::new(vec![
            TestSystem::new(A, Cadence::Daily, &[]),
            TestSystem::new(B, Cadence::OnDemand, &[]),
        ])
        .expect("plan is valid");
        let mut subject = 0u32;
        let mut out = Vec::new();
        let ctx = TestContext::new(calendar(true, true));

        let trace = schedule.run_with(&mut subject, &ctx, &mut out, |system, _, _, out| {
            out.push(system.id());
            SystemOutcome::unchanged()
        });

        assert_eq!(out, vec![A]);
        assert_eq!(trace.ids().collect::<Vec<_>>(), vec![A]);
    }
}
