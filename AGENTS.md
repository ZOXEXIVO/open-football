# Agent guide

## What a build checks

`.cargo/config.toml` makes clippy the compiler for workspace crates, so every
`cargo build`, `check`, `run` and `test` fails on a production function over
100 lines and on any rustc or default clippy warning, in every profile and
feature set. Measured on a one-line `core` edit under `--profile fast`, this
adds no time that rises above the noise (about 64 s with or without it).

Clippy also denies `absolute_paths`: every type or item is named through a
`use` import, never an inline `crate::…` or `std::…` path, so a signature
reads the same wherever the item moves to.

Every crate root forbids the line cap outside test builds, so no `allow` or
`expect` can lift it. A new crate takes `[lints] workspace = true` and:

```rust
#![cfg_attr(not(test), forbid(clippy::too_many_lines))]
#![cfg_attr(test, allow(clippy::too_many_lines))]
```

Set any other lint aside for one item, with `expect` and a reason.

Module-level functions are build errors too: `core`'s build script runs the
shared scanner in `build/function_structure.rs` on every build (a few seconds
of parsing when a source changes). Legacy directory names are caught by the
architecture test.

## Module layout and naming

These rules are normative for every crate in the repository. The shared
function-structure scanner (`core`'s build script and `cargo test -p core
--test function_structure`) enforces the ban on module-level functions; the
architecture test also enforces the directory-name rules.

- A domain module is named after the domain (`club`, `country`, `league`,
  `transfers`, …). Its aggregate lives at the module root or in `model/`;
  `builder.rs` and `context.rs` are its siblings.
- `core/` and `local/` are not module names. Name the responsibility:
  `model/` for the aggregate and its data, `tick/` for a scope's ordered
  tick and its processors, `phase/` for a world-day phase list, and `result/`
  for result state plus the code that drains it. A scope whose tick is one
  file names it `tick.rs`.
- `system.rs` and `calendar.rs` at the crate root are the domain-neutral
  simulation kernel (`SystemId`, `Cadence`, `TickCalendar`, `SystemMeta`,
  `SystemOutcome`, `SystemReport`, `SystemTrace`, `SystemSchedule`). Every
  scope imports the kernel from `crate::system` or `crate::calendar`, and
  every scope schedule runs its due systems through
  `SystemSchedule::run_with` instead of copying the due, timing and trace
  loop. There is no `systems/` directory: the kernel is not a per-domain
  module.
- A directory and the type it owns share a name: `CountryTicks` lives in
  `country/tick`, `CountryResult` in `country/result`, `League` in
  `league/model`, `Player` in `club/player/model`, `Club` in `club`.
- `result/` never owns domain behaviour or tick orchestration. It owns the
  result types and their application path.
- Do not create catch-all `misc`, `helpers`, or domain-level `utils`
  modules. Name the concern (`standings`, `awards`, `scouting`, `growth`).
  `shared/` is only for code genuinely shared by sibling modules; crate-level
  `shared` and `utils` namespaces are for cross-domain primitives only.
- `common/` and `process/` are not module names. Use `shared/` when the code
  really is shared by the sibling modules of one domain, or name the concrete
  concern.
- Tick phases live in their own file named after the phase, not in a shared
  `mod.rs`. A phase family becomes a directory under `tick/` (or under
  `world/tick/` for the world day).
- Tests live beside the code they test (`#[cfg(test)] mod tests` or
  `tests.rs`); production naming rules have no test-only exceptions.

Canonical country tree:

```text
country/
├── builder.rs
├── context.rs
├── country.rs
├── tick/
│   ├── awards.rs
│   ├── clubs.rs
│   ├── league.rs
│   ├── market.rs
│   ├── media.rs
│   ├── period.rs
│   ├── preseason.rs
│   ├── registration.rs
│   ├── reputation.rs
│   ├── results.rs
│   └── statistics.rs
├── result/
├── economy/
├── media/
├── national/
└── rules/
```

The architecture test rejects `core`, `local`, `common` and `process`
directories in every crate source tree, so new modules cannot reintroduce the
legacy names.
