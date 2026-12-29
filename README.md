<img src=".docs/images/banner.jpg" alt="Open Football Banner" width="900">

# Open Football

https://open-football.org

Football world simulator built for people who want to watch the game
evolve by itself.

It simulates clubs, leagues, matches, players, transfers, reputations, finances, and
long-term football dynamics without manual match control.

The goal is not to create another manager game, but to build a realistic simulation engine
where football ecosystems can run, develop, and surprise you on their own.

Tired of Football Manager changing its interface, editor workflow, and database format
every year?

Open Football is built around a stable structure: the interface and data model
stay familiar while the simulation logic, mechanics, and football intelligence keep
improving.
 
<a href="https://open-football.org">
  TRY </a> or <a href="https://github.com/ZOXEXIVO/open-football/releases">
   download
</a> for run it on your PC / Server


Watch the video about it

<a href="https://youtu.be/HYV0YQAaQe4">
  <img src=".docs/images/video-preview.png" alt="Watch the Open Football video on YouTube" width="640">
</a>

## What Makes It Different

Open Football is focused on simulation first.

- Matches are resolved by the engine, not by user input.
- Clubs and leagues exist inside a connected football ecosystem.
- Transfers, squad building, finances, and reputation all influence long-term outcomes.
- The app is distributed as a single self-contained binary.
- The web interface lets you explore leagues, clubs, players, match details, and simulation results.

The project is designed to answer questions like:

- Which club becomes dominant after several simulated seasons?
- How does a transfer affect a player's career and a club's future?
- Can data-driven match simulation produce believable league tables and results?
- What happens when an entire football world keeps running without intervention?


## Features

Open the [full feature tree](.docs/images/features.svg) for 1,104 examples.
In the standalone SVG, select a section number to return to the index.

[![Open Football overview of 552 features in 161 topics across 21 areas, from match simulation and player careers to the editor and 3D replays.](.docs/images/features.svg#overview)](.docs/images/features.svg)

## For Football Manager Scouts and Database Editors

Are you a Football Manager scout, researcher, or database editor?

If you are tired of recreating and maintaining custom Football Manager databases for
different game versions, Open Football gives you a more stable simulation base.

Its data model is designed to keep evolving while preserving a consistent structure, so
long-term database work can stay useful instead of being rebuilt every cycle.

You no longer need to get used to a new interface with every version. The interface and
database structure stay stable and familiar; only the simulation logic and football
mechanics continue to change and improve.

## Transfer and Loan Experiments

Open Football also includes an editor-oriented workflow for football experiments.

You can transfer or loan any player to any club, run the simulation, and watch what
happens next.

Try a realistic rebuild, test a wonderkid in a stronger league, or create a strange
scenario like Messi at Wolverhampton and see whether the squad, league, tactics,
finances, and match engine can turn it into success.

## Features

- Autonomous football simulation
- Club, league, and country hierarchy
- Match simulation with detailed match pages
- Player profiles and generated player development
- Club pages with squad and financial context
- League tables and competition views
- Transfer and squad evaluation logic
- Web UI with desktop and mobile layouts
- High CPU scalability for large simulation workloads

[Full feature list](.docs/images/features.svg)

## Screenshots

[Player page example](https://open-football.org/en/players/43274977-moise-kean)

![Player page](.docs/images/player.jpg "Player page")

[WATCH real match](https://open-football.org/en/match/2026-08-01_329_324)


![Match page](.docs/images/match.jpg "Match page")
![Match view](.docs/images/match.avif "Match view")

[Tactics page example](https://open-football.org/en/teams/napoli)

![Player page](.docs/images/tactics.jpg "Player page")

[Club page example](https://open-football.org/en/teams/napoli)

![Club page](.docs/images/club.jpg "Club page")

[Club newspaper page example](https://open-football.org/en/teams/juventus/newspaper)

![Newspaper page](.docs/images/newspaper_juventus.jpg "Newspaper page")

[Awards page](https://open-football.org/en/leagues/italian-serie-a/awards)

![League awards page](.docs/images/awards.jpg "League awards page")

![Player personal page](.docs/images/player_personal.jpg "Player personal page")

[League page example](https://open-football.org/en/leagues/italian-serie-a)

![League page](.docs/images/league.jpg "League page")


[Mobile view example](https://open-football.org/en/leagues/italian-serie-a)

<img src=".docs/images/mobile.png?v=1" alt="Mobile team page" width="300">


### Single binary with full-functional simulator

You can run it on your local computer with a
[single binary file](https://github.com/ZOXEXIVO/open-football/releases).

You can run it on your local PC or remote server (and open it with {SERVER_IP}:18000)

<img src=".docs/images/single_binary.png" alt="Open Football Banner" width="900">

## Running Locally

Download a release build and run the
[single binary](https://github.com/ZOXEXIVO/open-football/releases).

It contains the simulator and the web application.

Open Football can use all available CPU cores during heavy simulations.

It has been tested on machines with very high core counts, including 256 CPU cores, but it
also runs on normal consumer CPUs.

![256 CPU core utilization](.docs/images/cores.png "256 CPU core utilization")

## Full match recordings

Run `cargo run --locked --profile profile_match` for a game build that
records every fixture from kickoff through added time. Run it from a
separate working directory to keep its `match_results` apart from other
saves. The normal builds keep their usual highlights settings.

The analysis build checks ball and player positions every 10 ms and
records changes at replay precision, including player states, movement
between highlights and match events. Stationary positions are deduplicated.
The game stores compressed five-minute chunks. Build remote match workers
with the same profile to get the same sampling rate.

To play just the eight opening fixtures used in the positioning review,
run this command from the repository root with a fresh output directory.

```sh
cargo run --locked --profile profile_match -p database --example position_review -- target/position-review/round
```

The example writes uncompressed `positions.json`, `passes.json` and
`result.json` for each game, plus a shared `names.json`. Allow about
210 MB per game for these files. Reusing the directory replaces those
fixtures. Full recordings also increase memory use during simulation.

For a team-by-team audit, play every home and away pairing of those 16
clubs. Each club plays 30 matches with its opening squad. The fixtures
are independent, so fatigue and injuries do not carry between games.

```sh
cargo run --locked --profile profile_match -p database --example team_audit -- target/match-profiling/round
```

Allow about 15 GB for 240 full recordings. Each fixture has a compressed
`positions.json.gz`, an event log and a result. The audit checks the
scoreline against the goal timeline, player totals and own goals. It
also checks attempts, shots on target and opposing saves. It prints team
averages and calibration ranges and saves `team-totals.json`. Reusing
the directory skips completed games and reruns the checks. Use a fresh
directory after changing the engine or squads.

## Profiling

Run either command from the repository root. Each builds in release mode
and enables only its own profiler.

| Command | Default workload | Report |
|---|---|---|
| `cargo profile-simulation` | Five seasons with `match-stub` | Daily simulation phases, worker times, CPU usage and allocations |
| `cargo profile-match` | 30 seeded matches at level 14 | Match tick phases and allocations per match |

For a shorter run, set `OF_DAYS` for the [simulation](src/database/examples/profile-simulation/README.md)
or pass the match count and squad level, e.g. `cargo profile-match 5 14`.
The match benchmark includes squad construction in its allocation totals.
For a plain benchmark use `cargo run --locked --release --manifest-path .dev/match/Cargo.toml -- bench 5 14`.

Both profilers are off in ordinary debug and release builds. The Cargo
features have the same names as the commands. No environment switch is
needed to enable either profiler. For stack traces with a sampling tool,
set `CARGO_PROFILE_RELEASE_DEBUG=true` and `CARGO_PROFILE_RELEASE_STRIP=false`
for that run.

## Database

Open Football uses a structured football database maintained in a separate repository:

**https://github.com/ZOXEXIVO/open-football-database**

If you want to improve club data, player details, league structures, country data, or add
new leagues, please open a pull request in the database repository.

Keeping the data separate makes it easier to update the football world without changing
the simulator code.

The simulator currently combines real structured data with generated player data where
detailed real-world attributes are not available yet.

The long-term goal is to keep expanding the database with better coverage, richer player
information, and more leagues.

## Project Structure

- `src/core` - core simulation logic, including match simulation
- `src/database` - data loading and generation logic
- `src/web` - HTTP server, API routes, and Askama templates
- `.dev/match` - development utilities for fast match-result checks and duration profiling

## License

Apache License 2.0
