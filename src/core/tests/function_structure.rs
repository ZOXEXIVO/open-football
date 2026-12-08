//! Architecture tests for production function structure.
//!
//! The scanner itself lives in `build/function_structure.rs` so the `core`
//! build script and this test compile one implementation. The build gate is
//! the primary enforcement; this test keeps the rule runnable in isolation
//! and owns the ignored baseline regenerator.
//!
//! This file also owns the tick-shape gate: `Club::simulate` and
//! `ClubTick::run` are parsed and rejected if a loop, a sort/ranking call, a
//! roster mutation or a cadence branch reappears in them.

#[path = "../../../build/function_structure.rs"]
mod function_structure;

use function_structure::FunctionStructureCheck;
use std::env;
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::process;
use syn::visit::{self, Visit};
use syn::{
    Block, Expr, ExprForLoop, ExprIf, ExprLoop, ExprMatch, ExprMethodCall, ExprWhile, File,
    ImplItem, Item, Path as SynPath, Type,
};

#[test]
fn production_code_has_no_module_level_functions() {
    let mut check = FunctionStructureCheck::workspace();
    check.run();
}

#[test]
#[ignore = "regenerates build/function-structure-baseline.txt"]
fn regenerate_baseline() {
    let mut check = FunctionStructureCheck::workspace();
    check.scan();
    check.write_baseline();
}

const FORBIDDEN_METHODS: &[&str] = &[
    "sort",
    "sort_by",
    "sort_by_key",
    "sort_unstable",
    "sort_unstable_by",
    "sort_unstable_by_key",
    "min",
    "max",
    "min_by",
    "max_by",
    "min_by_key",
    "max_by_key",
    "retain",
    "swap_remove",
    "truncate",
    "drain",
    "append",
    "splice",
    "push",
    "remove",
    "insert",
    "clear",
    "extend",
];

const CADENCE_NAMES: &[&str] = &[
    "is_week_beginning",
    "is_month_beginning",
    "is_season_start",
    "calendar",
    "Cadence",
];

#[derive(Default)]
struct ShapeVisitor {
    violations: Vec<String>,
}

impl<'ast> Visit<'ast> for ShapeVisitor {
    fn visit_expr_for_loop(&mut self, node: &'ast ExprForLoop) {
        self.violations.push("loop: for".to_string());
        visit::visit_expr_for_loop(self, node);
    }

    fn visit_expr_while(&mut self, node: &'ast ExprWhile) {
        self.violations.push("loop: while".to_string());
        visit::visit_expr_while(self, node);
    }

    fn visit_expr_loop(&mut self, node: &'ast ExprLoop) {
        self.violations.push("loop: loop".to_string());
        visit::visit_expr_loop(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        let method = node.method.to_string();
        if FORBIDDEN_METHODS
            .iter()
            .any(|forbidden| *forbidden == method)
        {
            self.violations.push(format!("forbidden call {method}"));
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_if(&mut self, node: &'ast ExprIf) {
        if mentions_cadence(&node.cond) {
            self.violations.push("cadence branch".to_string());
        }
        visit::visit_expr_if(self, node);
    }

    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        if mentions_cadence(&node.expr) {
            self.violations.push("cadence branch".to_string());
        }
        visit::visit_expr_match(self, node);
    }
}

#[derive(Default)]
struct CadenceFinder {
    found: bool,
}

impl<'ast> Visit<'ast> for CadenceFinder {
    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        let method = node.method.to_string();
        if CADENCE_NAMES.contains(&method.as_str()) {
            self.found = true;
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_path(&mut self, node: &'ast syn::Path) {
        if let Some(segment) = node.segments.last() {
            let name = segment.ident.to_string();
            if CADENCE_NAMES.contains(&name.as_str()) {
                self.found = true;
            }
        }
        visit::visit_path(self, node);
    }
}

fn mentions_cadence(expr: &Expr) -> bool {
    let mut finder = CadenceFinder::default();
    finder.visit_expr(expr);
    finder.found
}

fn type_name(ty: &Type) -> Option<String> {
    let Type::Path(path) = ty else {
        return None;
    };
    path.path
        .segments
        .last()
        .map(|segment| segment.ident.to_string())
}

fn method_block<'a>(file: &'a File, self_ty: &str, method: &str) -> Option<&'a Block> {
    file.items.iter().find_map(|item| {
        let Item::Impl(item_impl) = item else {
            return None;
        };
        if type_name(&item_impl.self_ty).as_deref() != Some(self_ty) {
            return None;
        }
        item_impl.items.iter().find_map(|item| {
            let ImplItem::Fn(function) = item else {
                return None;
            };
            (function.sig.ident == method).then_some(&function.block)
        })
    })
}

fn tick_shape_violations(source: &str, self_ty: &str, method: &str) -> Vec<String> {
    let file = syn::parse_file(source).expect("fixture must parse");
    let Some(block) = method_block(&file, self_ty, method) else {
        return vec![format!("missing {self_ty}::{method}")];
    };
    let mut visitor = ShapeVisitor::default();
    visitor.visit_block(block);
    visitor.violations
}

const VIOLATING_TICK: &str = r#"
impl Club {
    pub fn simulate(&mut self) {
        for player in self.teams.teams.iter_mut() {
            player.players.sort_by(|a, b| a.id.cmp(&b.id));
        }
        if self.context.simulation.is_week_beginning() {
            self.teams.teams.retain(|team| team.id > 0);
        }
    }
}
"#;

const TICK_MODULE: &str = include_str!("../src/club/tick/tick/mod.rs");
const CLUB_TICK_RUN: &str = include_str!("../src/club/tick/tick/system.rs");
const TEAM_MODEL: &str = include_str!("../src/club/team/model/team.rs");
const BOARD_TICK: &str = include_str!("../src/club/board/board.rs");
const ACADEMY_TICK: &str = include_str!("../src/club/academy/academy.rs");
const FINANCE_TICK: &str = include_str!("../src/club/finance/balance.rs");
const TREASURY_TICK: &str = include_str!("../src/club/tick/treasury/monthly.rs");

#[test]
fn tick_shape_gate_rejects_loops_ranking_roster_mutation_and_cadence() {
    let violations = tick_shape_violations(VIOLATING_TICK, "Club", "simulate");

    assert!(violations.iter().any(|violation| violation == "loop: for"));
    assert!(
        violations
            .iter()
            .any(|violation| violation == "forbidden call sort_by")
    );
    assert!(
        violations
            .iter()
            .any(|violation| violation == "forbidden call retain")
    );
    assert!(
        violations
            .iter()
            .any(|violation| violation == "cadence branch")
    );
}

#[test]
fn club_simulate_is_a_single_delegation() {
    let file = syn::parse_file(TICK_MODULE).expect("tick module must parse");
    let block = method_block(&file, "Club", "simulate").expect("Club::simulate must exist");

    assert_eq!(block.stmts.len(), 1, "Club::simulate must delegate once");
    assert!(
        tick_shape_violations(TICK_MODULE, "Club", "simulate").is_empty(),
        "Club::simulate grew a forbidden shape"
    );
}

#[test]
fn club_tick_run_is_prepare_run_finish() {
    assert!(
        tick_shape_violations(CLUB_TICK_RUN, "ClubTick", "run").is_empty(),
        "ClubTick::run grew a forbidden shape"
    );
}

#[test]
fn team_simulate_is_a_single_delegation() {
    let file = syn::parse_file(TEAM_MODEL).expect("team model must parse");
    let block = method_block(&file, "Team", "simulate").expect("Team::simulate must exist");

    assert_eq!(block.stmts.len(), 1, "Team::simulate must delegate once");
    assert!(
        tick_shape_violations(TEAM_MODEL, "Team", "simulate").is_empty(),
        "Team::simulate grew a forbidden shape"
    );
}

#[test]
fn operations_facades_stay_delegations() {
    let cases = [
        (BOARD_TICK, "ClubBoard", "simulate"),
        (ACADEMY_TICK, "ClubAcademy", "simulate"),
        (FINANCE_TICK, "ClubFinances", "simulate"),
        (TREASURY_TICK, "Club", "process_monthly_finances"),
    ];

    for (source, self_ty, method) in cases {
        let file = syn::parse_file(source).expect("operations module must parse");
        let block = method_block(&file, self_ty, method)
            .unwrap_or_else(|| panic!("{self_ty}::{method} must exist"));

        assert!(
            block.stmts.len() <= 6,
            "{self_ty}::{method} stopped being a short delegation"
        );
        assert!(
            tick_shape_violations(source, self_ty, method).is_empty(),
            "{self_ty}::{method} grew a loop, ranking call or cadence branch"
        );
    }
}

const SCOPE_SCHEDULES: &[(&str, &str, &str)] = &[
    (
        "club/player/tick.rs",
        include_str!("../src/club/player/tick.rs"),
        "PlayerSchedule",
    ),
    (
        "club/team/tick.rs",
        include_str!("../src/club/team/tick.rs"),
        "TeamSchedule",
    ),
    (
        "club/tick/tick/system.rs",
        include_str!("../src/club/tick/tick/system.rs"),
        "ClubSchedule",
    ),
    (
        "club/tick/squad/system.rs",
        include_str!("../src/club/tick/squad/system.rs"),
        "SquadSchedule",
    ),
    (
        "club/tick/treasury/system.rs",
        include_str!("../src/club/tick/treasury/system.rs"),
        "TreasurySchedule",
    ),
    (
        "club/board/system.rs",
        include_str!("../src/club/board/system.rs"),
        "BoardSchedule",
    ),
    (
        "club/academy/system.rs",
        include_str!("../src/club/academy/system.rs"),
        "AcademySchedule",
    ),
    (
        "club/finance/system.rs",
        include_str!("../src/club/finance/system.rs"),
        "FinanceSchedule",
    ),
];

const KERNEL_SYSTEM: &str = include_str!("../src/system.rs");
const KERNEL_CALENDAR: &str = include_str!("../src/calendar.rs");

const COPIED_LOOP_SCHEDULE: &str = r#"
impl CopiedSchedule {
    pub fn run(&self, club: &mut Club, ctx: &Ctx, out: &mut Out) -> SystemTrace {
        let mut trace = SystemTrace::new();
        for system in self.systems.due(&ctx.calendar()) {
            let started = Instant::now();
            let outcome = system.run(club, ctx, out);
            trace.record(SystemReport::new(
                system.id(),
                system.cadence(),
                started.elapsed(),
                outcome,
            ));
        }
        trace
    }
}
"#;

#[derive(Default)]
struct ScheduleDelegation {
    calls_run_with: bool,
    raw_loop_parts: Vec<String>,
}

impl<'ast> Visit<'ast> for ScheduleDelegation {
    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        let method = node.method.to_string();
        match method.as_str() {
            "run_with" => self.calls_run_with = true,
            "due" | "record" => self.raw_loop_parts.push(method),
            _ => {}
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_path(&mut self, node: &'ast SynPath) {
        for segment in &node.segments {
            let name = segment.ident.to_string();
            if name == "Instant" || name == "SystemReport" {
                self.raw_loop_parts.push(name);
            }
        }
        visit::visit_path(self, node);
    }
}

fn schedule_delegation_violations(source: &str, self_ty: &str) -> Vec<String> {
    let file = syn::parse_file(source).expect("schedule fixture must parse");
    let Some(block) = method_block(&file, self_ty, "run") else {
        return vec![format!("missing {self_ty}::run")];
    };
    let mut check = ScheduleDelegation::default();
    check.visit_block(block);
    let mut violations = check.raw_loop_parts;
    if !check.calls_run_with {
        violations.push("missing run_with".to_string());
    }
    violations
}

fn item_name(item: &Item) -> Option<String> {
    match item {
        Item::Struct(item) => Some(item.ident.to_string()),
        Item::Enum(item) => Some(item.ident.to_string()),
        Item::Trait(item) => Some(item.ident.to_string()),
        _ => None,
    }
}

#[test]
fn kernel_types_are_defined_in_the_crate_level_system_module() {
    let file = syn::parse_file(KERNEL_SYSTEM).expect("kernel must parse");
    let defined: Vec<_> = file.items.iter().filter_map(item_name).collect();

    for expected in [
        "SystemId",
        "Cadence",
        "SystemMeta",
        "SystemOutcome",
        "SystemReport",
        "SystemTrace",
        "SystemSchedule",
        "SystemScheduleError",
        "TickContext",
    ] {
        assert!(
            defined.iter().any(|name| name == expected),
            "kernel type {expected} must be defined in src/system.rs"
        );
    }

    let calendar = syn::parse_file(KERNEL_CALENDAR).expect("calendar must parse");
    assert!(
        calendar
            .items
            .iter()
            .filter_map(item_name)
            .any(|name| name == "TickCalendar"),
        "TickCalendar must be defined in src/calendar.rs"
    );

    let legacy_systems = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/systems");
    assert!(
        !legacy_systems.exists(),
        "the kernel must live at the crate root, not in src/systems/"
    );

    let legacy = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/club/system.rs");
    assert!(
        !legacy.exists(),
        "the kernel must not return to club/system.rs"
    );
}

#[test]
fn scope_schedules_delegate_to_the_shared_runner() {
    for (path, source, self_ty) in SCOPE_SCHEDULES {
        let violations = schedule_delegation_violations(source, self_ty);
        assert!(
            violations.is_empty(),
            "{path}::{self_ty}::run must call run_with instead of copying the loop; found {violations:?}"
        );
    }
}

#[test]
fn a_schedule_that_copies_the_loop_is_rejected() {
    let violations = schedule_delegation_violations(COPIED_LOOP_SCHEDULE, "CopiedSchedule");

    for marker in [
        "due",
        "record",
        "Instant",
        "SystemReport",
        "missing run_with",
    ] {
        assert!(
            violations.iter().any(|violation| violation == marker),
            "the gate missed {marker:?}; found {violations:?}"
        );
    }
}

#[test]
fn a_process_directory_is_rejected() {
    let root = env::temp_dir().join(format!("open-football-structure-{}", process::id()));
    let src = root.join("src");
    fs::create_dir_all(src.join("process")).expect("create fixture");
    let check = FunctionStructureCheck::new(root.clone());

    let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
        check.walk_module_names(&src);
    }));
    let _ = fs::remove_dir_all(&root);

    assert!(
        outcome.is_err(),
        "a process directory must fail the module-name gate"
    );
}
