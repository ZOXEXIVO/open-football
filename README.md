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


[![Open Football simulation tree showing 192 mechanics and 384 examples across eight domains and 64 subsystems.](.docs/images/features.svg)](.docs/images/features.svg)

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
