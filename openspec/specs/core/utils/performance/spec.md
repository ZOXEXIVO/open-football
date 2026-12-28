# core/utils/performance Specification

## Purpose
Provides an opt-in wall/CPU profiler for the daily world-simulation tick, measuring phase and stage timings and the busy-core width of each profiled region with zero overhead when disabled.

## Requirements

### Requirement: Opt-in wall/CPU performance profiling for the simulation tick
The system SHALL provide an opt-in profiler, enabled by the `profile-simulation` Cargo feature, that measures both wall time and process CPU time for named regions of the daily simulation tick, and SHALL leave zero measurable overhead when disabled.

#### Scenario: Profiling is disabled
- **WHEN** the build omits `profile-simulation`
- **THEN** profiling calls execute the wrapped work directly without recording any timing data or starting a background sampling thread

#### Scenario: Profiling is enabled for a driving-thread region
- **WHEN** a region on the tick's driving thread is profiled as a "phase"
- **THEN** its accumulated wall time and process CPU time are recorded, and the ratio of CPU time to wall time reflects the average number of cores busy during that phase

#### Scenario: Profiling is enabled for a parallel region
- **WHEN** a region running inside a parallel worker pool is profiled as a "stage"
- **THEN** the summed time across every worker and the single slowest item are recorded, so the ratio of the sum to the maximum indicates the widest that stage could ever run

### Requirement: Independent simulation and match profiles
The profiling commands SHALL enable their respective Cargo features without requiring a second runtime switch. Ordinary builds SHALL omit both profilers.

#### Scenario: Profile the simulation
- **WHEN** a developer runs `cargo profile-simulation`
- **THEN** the runner uses `match-stub` and reports named simulation phases and worker stages, CPU use and allocations
- **AND** the runner defaults to five seasons and omits the match profiler

#### Scenario: Profile the match engine
- **WHEN** a developer runs `cargo profile-match`
- **THEN** the benchmark reports named match tick phases and allocator traffic
- **AND** each match starts with fresh phase counters and the simulation sampler stays disabled

### Requirement: Per-phase busy-core width reporting
When profiling is enabled, the system SHALL sample the process's CPU cycle consumption at a fixed interval and SHALL report, per profiled phase, how much of its wall time ran at each range of busy-core counts, distinguishing a phase that is uniformly wide from one with a long single-core straggler tail.

#### Scenario: A phase runs at consistently high parallelism
- **WHEN** a phase's sampled windows show cycle consumption near the host's full core count throughout its duration
- **THEN** nearly all of its wall time is attributed to the highest core-count bucket

#### Scenario: A phase has a straggler tail
- **WHEN** a phase runs at high parallelism for part of its duration and at very low parallelism for the remainder
- **THEN** the reported wall time is split across both a high-core bucket and a low-core bucket, revealing the tail that an average core count alone would hide

### Requirement: Allocation accounting per profiled region
When profiling is enabled and the host binary has installed an allocation probe, the profiler SHALL record, for every phase and stage, the number of heap allocations, the number of reallocations and the bytes requested while it ran, and SHALL report them beside its wall and CPU time. A phase SHALL count allocations made on every thread while it ran. A stage SHALL count those made on the worker that ran each item, summed over its items.

Without a probe, or with profiling disabled, the profiler SHALL read no allocation counter.

#### Scenario: A probe is installed and profiling is enabled
- **WHEN** a profiled run completes in a binary that installed an allocation probe
- **THEN** every phase and stage row of the report shows allocations, reallocations and bytes beside its wall and CPU time
- **AND** the phase rows' allocations add up to the allocations the probe counted for the whole tick, within the allocations made outside any phase

#### Scenario: No probe is installed
- **WHEN** profiling is enabled in a binary that installed no allocation probe
- **THEN** the report shows wall and CPU time only, and no region reads an allocation counter

#### Scenario: Profiling is disabled
- **WHEN** the build omits `profile-simulation`, even if a probe is installed
- **THEN** no allocation counter is read by the profiler
