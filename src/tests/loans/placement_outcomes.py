"""Paired census of player access, loan use and costs. Run once per seed.

python -B src/tests/loans/placement_outcomes.py before.log.gz after.log.gz
Use the original player database to distinguish returns from third countries.
Generated players with no known nationality stay in their own category.
"""
import argparse
import csv
import gzip
import json
from collections import Counter, defaultdict
from datetime import date, timedelta
from pathlib import Path
from statistics import median


class Census:
    wanted = (b"run ", b"test result:", b"end ", b"owner ", b"registration ",
              b"contract ", b"delivery ", b"field ", b"campaign ", b"club ",
              b"main_game ", b"search ", b"enquiry ", b"visit ", b"talk ",
              b"lapsed ", b"first_game ", b"tenure ", b"reply ")

    def __init__(self):
        self.fixtures = defaultdict(set)
        self.games = defaultdict(list)
        self.first_game = {}
        self.positions = {}
        self.first_checks = {}
        self.opening = {}
        self.tiers = {}
        self.initial_until = {}
        self.tenures = defaultdict(list)
        self.parent_contacts = {}
        self.country = {}
        self.campaigns = {}
        self.registered = {}
        self.first_registration = {}
        self.receipts = {}
        self.contracts = {}
        self.blocked = {}
        self.search = {}
        self.contacts = defaultdict(set)
        self.seen = set()
        self.days = None
        self.settings = None
        self.build = None
        self.passed = False

    def read(self, path):
        reader = gzip.open if path.suffix == ".gz" else open
        with reader(path, "rb") as stream:
            for line in stream:
                if line.startswith(self.wanted):
                    self.record(line.decode("utf-8").split())
        if not (self.days and self.settings and self.passed):
            raise ValueError(f"{path} lacks a complete run")
        for games in self.games.values():
            games.sort()
        return self

    def record(self, f):
        kind, day = f[:2]
        if kind == "run":
            self.settings = (*f[1:5], f[6])
            self.build = f[5]
        elif kind == "test":
            self.passed = f[2:5] == ["ok.", "1", "passed;"]
        elif kind == "end":
            self.days = day
        elif kind == "club":
            self.country[f[2]] = f[4]
            if len(f) > 5:
                self.tiers[f[2], day[:7]] = int(f[5])
        elif kind == "tenure":
            self.tenures[f[1]].append(f[2:6])
            if self.settings and f[3] == self.settings[0]:
                self.initial_until[f[1], f[2]] = f[4]
        elif kind == "owner":
            player = f[2]
            if self.settings and day == self.settings[0]:
                self.opening.setdefault(player, (f[3], f[4], f[7] == "true"))
            self.seen.add(player)
            self.positions.setdefault(player, f[5] == "Goalkeeper")
            if f[6:8] == ["true", "false"]:
                self.blocked.setdefault(player, (day, f[3], f[5] == "Goalkeeper"))
        elif kind == "main_game":
            self.fixtures[f[2]].add(day)
        elif kind == "first_game":
            self.first_game[f[2]] = day
        elif kind == "field":
            self.games[f[2]].append((day, f[3], f[4] == "true", f[5] == "true", int(f[6])))
        elif kind == "campaign":
            self.campaigns[f[1], f[2], f[3]] = f
        elif kind == "search":
            self.search[f[2]] = day
        elif kind in ("visit", "enquiry"):
            if kind == "visit" or f[-1] == "asked":
                self.contacts[kind].add((f[2], f[3], f[4]))
        elif kind == "talk":
            self.contacts[kind].add((f[5], f[6], f[7]))
            self.parent_contacts.setdefault((f[5], f[6], "talk"), day)
        elif kind == "reply":
            self.parent_contacts.setdefault((f[2], f[3], "reply"), day)
        elif kind == "registration":
            key = f[2], f[3], f[4], f[7]
            if key in self.registered:
                raise ValueError(f"duplicate registration {key}")
            self.registered[key] = f
            self.first_registration.setdefault(f[2], key)
        elif kind == "contract":
            self.contracts[day, f[2], f[3]] = f
        elif kind == "delivery":
            key = tuple(f[3:7])
            if key in self.receipts:
                raise ValueError(f"duplicate settlement {key}")
            self.receipts[key] = f
        if kind in ("search", "visit", "registration") or (
                kind == "enquiry" and f[-1] == "asked") or (
                kind == "lapsed" and f[-1] == "confirmation_booked"):
            event = "confirmation" if kind == "lapsed" else kind
            self.first_checks.setdefault((f[2], event), day)
            self.parent_contacts.setdefault((f[2], f[3], event), day)
            if kind == "visit" and f[-1] == "true":
                self.first_checks.setdefault((f[2], "assessed"), day)
                self.parent_contacts.setdefault((f[2], f[3], "assessed"), day)

    def before_debut(self, through):
        """One count per player before the first senior game observed in this run.

        Include a game on registration day, since the transfer takes place
        before the fixture. Even an earlier zero-minute appearance counts.
        """
        groups = defaultdict(Counter)
        for (player, event), day in self.first_checks.items():
            games = self.games.get(player, ())
            if (through and day > through) or (games and games[0][0] < day):
                continue
            c = groups[self.positions.get(player)]
            c[event] += 1
            if event != "registration":
                continue
            if self.first_game:
                c["unplayed_all_levels"] += self.first_game.get(player, "9999") >= day
            receipt = self.receipts.get(self.first_registration[player])
            if receipt is None or receipt[7] not in ("unused", "played"):
                c["unresolved"] += 1
                continue
            starts, minutes = map(int, receipt[11:13])
            c["used"] += minutes > 0
            c["sustained"] += starts >= 2 or (self.positions.get(player) is False and minutes >= 180)
            c["starts"] += starts
            c["minutes"] += minutes
        return groups

    def senior_path(self, player, until, keeper):
        """Track play after the original ownership ends as a separate outcome."""
        games = self.games.get(player, ())
        if any(minutes > 0 for *_, minutes in games):
            yield "career_played"
        if any(day > until and minutes > 0 for day, _, _, _, minutes in games):
            yield "career_after_exit"
        if any(loan and minutes > 0 for _, _, loan, _, minutes in games):
            yield "career_loan"
        if sum(g[3] for g in games) >= 2 or (
                not keeper and sum(max(0, g[4]) for g in games) >= 180):
            yield "career_sustained"
        # A recorded spell as a free agent is positive evidence of release.
        # An absent player or an unfinished spell tells us nothing about it.
        if (not games or games[0][0] > until) and any(
                club == "0" and route == "free"
                and date.fromisoformat(first) == date.fromisoformat(until) + timedelta(days=1)
                for club, first, _, route in self.tenures.get(player, ())):
            yield "free_before_debut"

    def arrivals(self):
        """Track the first 90 days after an observed change of employer.

        Include free signings. Exclude newly generated players with no
        earlier recorded spell, loans and the five editor purchases.
        """
        groups = defaultdict(Counter)
        for player, spells in self.tenures.items():
            if player not in self.positions:
                continue
            for index, (club, first, last, route) in enumerate(spells):
                if not index or route != "automatic" or club == spells[index - 1][0]:
                    continue
                keeper = self.positions[player]
                c = groups[keeper]
                through = (date.fromisoformat(first) + timedelta(days=89)).isoformat()
                if through > last:
                    c["partial"] += 1
                    continue
                games = [g for g in self.games.get(player, ()) if first <= g[0] <= through]
                dates = sum(first <= d <= through for d in self.fixtures[club])
                if dates < 6:
                    c["short_calendar"] += 1
                    continue
                c["arrivals"] += 1
                home = [g for g in games if g[1] == club and not g[2]]
                starts = sum(g[3] for g in games)
                minutes = sum(max(0, g[4]) for g in games)
                c["owner_debut"] += bool(home)
                c["used"] += bool(games)
                c["starts"] += starts
                c["sustained"] += starts >= 2 or (not keeper and minutes >= 180)
                if home and not home[0][3]:
                    c["owner_sub"] += 1
                    c["isolated"] += len(games) == 1
                    c["later_start"] += any(g[3] and g[0] > home[0][0] for g in games)
        return groups

    def seasons(self, year=None):
        out = defaultdict(Counter)
        events = defaultdict(set)
        for key, f in self.campaigns.items():
            season, owner, player = key
            if year and season != year:
                continue
            keeper = f[6] == "true"
            c = out[keeper]
            c[f[10]] += 1
            if f[10] != "complete":
                continue
            games = [g for g in self.games.get(player, ()) if f[8] <= g[0] <= f[9]]
            if len(games) != int(f[13]):
                raise ValueError(f"unreconciled appearances {key} {len(games)} {f}")
            events[keeper, "complete"].add(key)
            if not games:
                c["unused"] += 1
                c["none_anywhere"] += f[14:16] == ["0", "0"]
                continue
            events[keeper, "used"].add(key)
            starts = sum(g[3] for g in games)
            minutes = sum(max(0, g[4]) for g in games)
            c["used"] += 1
            c["starts"] += starts
            c["minutes"] += minutes
            if starts:
                events[keeper, "started"].add(key)
            if len(games) > 1:
                events[keeper, "repeat"].add(key)
            if starts >= 2 or (not keeper and minutes >= 180):
                c["sustained"] += 1
                events[keeper, "sustained"].add(key)
            debut, club, loan, starter, _ = games[0]
            if starter or loan or club != owner:
                continue
            later = sum(debut < d <= f[9] for d in self.fixtures[owner])
            if later >= 6:
                c["sub"] += 1
                c["isolated"] += len(games) == 1
                c["later_start"] += starts > 0
                events[keeper, "sub"].add(key)
                if len(games) == 1:
                    events[keeper, "isolated"].add(key)
                # The older observer supplies unavailability over the entire
                # campaign. Charge all unavailable games against the later run.
                if later - (int(f[11]) - int(f[12])) >= 6:
                    c["fit_sub"] += 1
                    c["fit_isolated"] += len(games) == 1
                    events[keeper, "fit_sub"].add(key)
        return out, events

    def placements(self, population, nationality):
        out = defaultdict(Counter)
        events = defaultdict(set)
        times = defaultdict(list)
        for player, (day, owner, keeper) in population.items():
            c = out[keeper]
            c["people"] += 1
            if player not in self.seen:
                c["absent"] += 1
                continue
            c["search"] += self.search.get(player, "") >= day
            games = [g for g in self.games.get(player, ()) if g[0] >= day]
            starts = minutes = 0
            for when, club, loan, start, mins in games:
                starts += start
                minutes += max(0, mins)
                route = "loan" if loan else "home" if club == owner else "later_owner"
                c[route + "_minutes"] += max(0, mins)
                if mins > 0:
                    events[keeper, "used"].add(player)
                    events[keeper, route].add(player)
                if (starts >= 2 or (not keeper and minutes >= 180)) and (
                        player not in events[keeper, "sustained"]):
                    events[keeper, "sustained"].add(player)
                    times[keeper].append((date.fromisoformat(when) - date.fromisoformat(day)).days)
            c["starts"] += starts

        for key, reg in self.registered.items():
            player, owner, borrower, _ = key
            if player not in population or reg[1] < population[player][0]:
                continue
            keeper = population[player][2]
            c = out[keeper]
            c["registrations"] += 1
            events[keeper, "placed"].add(player)
            retained, wage = map(int, reg[9:11])
            c["retained_annual"] += retained
            c["borrower_annual"] += wage
            cost = self.cost(reg)
            c[cost] += 1
            receipt = self.receipts.get(key)
            if receipt is None:
                c["missing"] += 1
                continue
            if receipt[1] != reg[1]:
                raise ValueError(f"wrong spell date {key}")
            status = receipt[7]
            c[status] += 1
            if status in ("played", "unused", "open"):
                starts, minutes = map(int, receipt[11:13])
                if starts >= 2 or (not keeper and minutes >= 180):
                    events[keeper, "loan_sustained_to_date"].add(player)
                if status == "open":
                    c["open_starts"] += starts
                    c["open_minutes"] += minutes
                    c["open_with_minutes"] += minutes > 0
            if status not in ("unused", "played"):
                continue
            c["observed"] += 1
            starts, minutes = map(int, receipt[11:13])
            c["loan_starts"] += starts
            c["settled_minutes"] += minutes
            c[cost + "_used"] += minutes > 0
            c["met"] += receipt[-1] == "Some(true)"
            c["missed"] += receipt[-1] == "Some(false)"
            terms = self.contracts.get((reg[1], player, borrower))
            if terms and float(terms[5]) > 0 and int(receipt[8]) > 0:
                c["forecasts"] += 1
                c["abs_error"] += abs(float(terms[5]) - minutes / (90 * int(receipt[8])))
            here = self.country.get(borrower)
            home = self.country.get(owner)
            if not home or not here:
                route = "unknown"
            elif here == home:
                route = "domestic"
            elif player not in nationality:
                route = "unknown_passport"
            elif here == nationality[player]:
                route = "return"
            else:
                route = "third"
            c[route + "_spells"] += 1
            c[route + "_used"] += minutes > 0
            if starts >= 2 or (not keeper and minutes >= 180):
                events[keeper, "loan_sustained"].add(player)
                events[keeper, route + "_sustained"].add(player)
                c["sustained_spells"] += 1
            elif receipt[-1] == "Some(true)":
                c["short_met"] += 1
        for (keeper, label), players in events.items():
            out[keeper][label] = len(players)
        for keeper, c in out.items():
            if times[keeper]:
                c["median_days"] = median(times[keeper])
            if c["forecasts"]:
                c["mae_pct"] = round(100 * c.pop("abs_error") / c["forecasts"], 2)
        return out, events


    @staticmethod
    def cost(reg):
        if float(reg[8]):
            return "paid"
        supported = (not int(reg[10]) and reg[11] in ("None", "Some(0)")
                     and reg[12:14] == ["false", "None"])
        return "supported" if supported else "fee_waived"


def opening_population(path, settings):
    """Keep the original position even for players who move on the first tick."""
    players = {}
    expected = None
    checked = passed = False
    with path.open(encoding="utf-8") as file:
        for line in file:
            f = line.split()
            if f[:1] == ["run"]:
                checked = (*f[1:5], f[6]) == settings
            elif f[:1] == ["population"]:
                expected = int(f[2])
            elif f[:1] == ["cohort"]:
                if f[1] in players:
                    raise ValueError(f"{path} repeats opening player {f[1]}")
                players[f[1]] = f[2], int(f[4]), f[5] if len(f) > 5 else None
            elif f[:2] == ["test", "result:"]:
                passed = f[2:5] == ["ok.", "1", "passed;"]
    if not (checked and passed and players) or (expected is not None and len(players) != expected):
        raise ValueError(f"{path} lacks matching opening data")
    return players


def opening_band(path, settings):
    """PA is a diagnostic grouping from the separate opening export only."""
    population = opening_population(path, settings)
    clubs = {player: club for player, (club, pa, _) in population.items() if 80 <= pa <= 120}
    if not clubs:
        raise ValueError(f"{path} has no players with PA 80–120")
    return clubs


def position_events(world, population):
    """Follow senior play anywhere and count each newly loaned player once."""
    if world.registered.keys() != world.receipts.keys():
        raise ValueError("unreconciled loan registrations")
    events = defaultdict(set)
    for player, (_, _, position) in population.items():
        if not position:
            raise ValueError("export opening_market_cohorts again to include positions")
        games = world.games.get(player, ())
        minutes = sum(max(0, g[4]) for g in games)
        if minutes:
            events["played"].add(player)
        if sum(g[3] for g in games) >= 2 or (position != "Goalkeeper" and minutes >= 180):
            events["sustained"].add(player)
        if minutes >= 900:
            events["minutes_900"].add(player)
    for key, reg in world.registered.items():
        player = key[0]
        if player not in population:
            continue
        receipt = world.receipts[key]
        if receipt[1] != reg[1]:
            raise ValueError(f"registration date mismatch for {key}")
        events["new_loan"].add(player)
        if world.first_game and reg[1] <= world.first_game.get(player, "9999"):
            events["loan_before_any_game"].add(player)
        starts, minutes = map(int, receipt[11:13])
        if starts >= 2 or (population[player][2] != "Goalkeeper" and minutes >= 180):
            events["new_loan_sustained"].add(player)
        if minutes >= 900:
            events["new_loan_minutes_900"].add(player)
    return events


def compare_positions(before, after, population, path):
    if (before.settings, before.days) != (after.settings, after.days):
        raise ValueError("the seed, date range, workers, engine and countries must match")
    left, right = (position_events(world, population) for world in (before, after))
    groups = defaultdict(set)
    for player, (_, pa, position) in population.items():
        band = "below_80" if pa < 80 else "80_120" if pa <= 120 else "above_120"
        for group in ("all", band):
            groups[group, position].add(player)
            groups[group, "all"].add(player)
    metrics = ["played", "sustained", "minutes_900", "new_loan",
               "new_loan_sustained", "new_loan_minutes_900"]
    if before.first_game and after.first_game:
        metrics.append("loan_before_any_game")
    with path.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
        writer.writerow("pa position players metric baseline candidate gained lost".split())
        for (group, position), people in sorted(groups.items()):
            for metric in metrics:
                old, new = people & left[metric], people & right[metric]
                writer.writerow((group, position, len(people), metric, len(old), len(new),
                                 len(new - old), len(old - new)))


def opening_results(world, clubs):
    """Keep opening-owner outcomes separate from later career outcomes."""
    month = world.settings[0][:7]
    people = {}
    flags = defaultdict(set)
    for player, club in clubs.items():
        opening = world.opening.get(player)
        if not opening or opening[2] or opening[0] != club:
            continue
        until = world.initial_until.get((player, club))
        if not until:
            raise ValueError(f"missing opening spell for {player} at {club}")
        role = "GK" if world.positions[player] else "out"
        tier = world.tiers[club, month]
        people[player] = (club, role, tier, until)
        flags[player].add("people")
        flags[player].update(world.senior_path(player, until, world.positions[player]))
        if opening[1] != "Main":
            flags[player].add("reserve")
        games = world.games.get(player, ())
        debut = games[0][0] if games else "9999"
        if debut > until:
            flags[player].add("no_senior_game")
        for event in ("search", "enquiry", "reply", "assessed", "confirmation", "talk"):
            day = world.parent_contacts.get((player, club, event))
            if day and day <= until:
                flags[player].add(event)
                if day <= debut:
                    flags[player].add("pre_" + event)

    idle = defaultdict(set)
    for (year, owner, player), row in world.campaigns.items():
        if player not in people or row[10] != "complete":
            continue
        club, _, _, until = people[player]
        if owner == club and row[9] <= until and row[13] == "0":
            idle[player].add(int(year))
    for player, years in idle.items():
        flags[player].add("unused_season")
        if any(year + 1 in years for year in years):
            flags[player].add("unused_twice")

    for key, row in world.registered.items():
        player, owner, borrower, _ = key
        if player not in people:
            continue
        club, role, _, until = people[player]
        day = row[1]
        if owner != club or until < day:
            continue
        results = {"registered", world.cost(row)}
        if world.tiers[borrower, day[:7]] > world.tiers[owner, day[:7]]:
            results.add("lower")
        receipt = world.receipts[key]
        if receipt[1] != day:
            raise ValueError(f"registration date mismatch for {key}")
        if receipt[7] in ("played", "unused", "open"):
            starts, minutes = map(int, receipt[11:13])
            if minutes > 0:
                results.add("played")
                if "supported" in results:
                    results.add("supported_played")
            if starts >= 2 or (role == "out" and minutes >= 180):
                results.add("sustained")
        flags[player].update(results)
        games = world.games.get(player, ())
        if not games or day <= games[0][0]:
            flags[player].update("pre_" + event for event in results)
            if world.first_game and day <= world.first_game.get(player, "9999"):
                flags[player].add("no_games_registered")
    return people, flags


def compare_band(before, after, clubs):
    a, left = opening_results(before, clubs)
    b, right = opening_results(after, clubs)
    if {p: v[:3] for p, v in a.items()} != {p: v[:3] for p, v in b.items()}:
        raise ValueError("the opening players, clubs, positions or tiers changed")
    for scope in ("all", "top", "top_reserve"):
        for position in ("GK", "out"):
            cohort = {p for p, (_, role, tier, _) in a.items()
                      if role == position and (scope == "all" or tier == 1)
                      and (scope != "top_reserve" or "reserve" in left[p] & right[p])}
            old, new, gains, losses = (Counter() for _ in range(4))
            for p in cohort:
                old.update(left[p])
                new.update(right[p])
                gains.update(right[p] - left[p])
                losses.update(left[p] - right[p])
            if not before.first_game or not after.first_game:
                for counts in (gains, losses):
                    counts.pop("no_games_registered", None)
            yield dict(group="opening_80_120_" + scope, position=position, before=old,
                       after=new, gains=gains, losses=losses)


def compare(before, after, nationality, year=None):
    if (before.settings, before.days) != (after.settings, after.days):
        raise ValueError("the seed, date range, workers, engine and countries must match")
    old_debut = before.before_debut(before.days)
    new_debut = after.before_debut(after.days)
    old_arrivals = before.arrivals()
    new_arrivals = after.arrivals()
    for role, name in ((True, "GK"), (False, "out"), (None, "unknown")):
        yield dict(group="before_debut", position=name, before=old_debut[role], after=new_debut[role])
        if role is not None:
            yield dict(group="arrivals", position=name, before=old_arrivals[role], after=new_arrivals[role])
    for group, left, right in (
            ("campaigns", before.seasons(year), after.seasons(year)),
            ("blocked_fixed", before.placements(before.blocked, nationality),
             after.placements(before.blocked, nationality)),
            ("blocked_own", before.placements(before.blocked, nationality),
             after.placements(after.blocked, nationality))):
        for keeper in (True, False):
            a, b = left[0][keeper], right[0][keeper]
            delta = {}
            if group != "blocked_own":
                for role, label in left[1].keys() | right[1].keys():
                    if role != keeper:
                        continue
                    old, new = left[1][role, label], right[1][role, label]
                    if group == "campaigns":
                        shared = left[1][role, "complete"] & right[1][role, "complete"]
                        old, new = old & shared, new & shared
                    delta[label] = dict(common=len(old & new), gains=len(new - old), losses=len(old - new))
            yield dict(group=group, position="GK" if keeper else "out", before=a, after=b, delta=delta)
            if group == "campaigns":
                fixed = left[1][keeper, "fit_sub"] & right[1][keeper, "complete"]
                outcomes = {}
                for event in ("used", "repeat", "started", "sustained"):
                    old = left[1][keeper, event] & fixed
                    new = right[1][keeper, event] & fixed
                    outcomes[event] = dict(before=len(old), after=len(new),
                                           gains=len(new - old), losses=len(old - new))
                yield dict(group="fixed_first_sub", position="GK" if keeper else "out",
                           people=len(fixed), outcomes=outcomes)


def follow_first_loans(opening, longer, clubs, output):
    """Track the original registration even if the player has since moved again."""
    if (opening.settings != longer.settings or opening.build != longer.build
            or longer.days < opening.days or not opening.first_game or not longer.first_game):
        raise ValueError("use two runs of the same build and settings with all-level game dates")
    registered = {k: v for k, v in longer.registered.items() if v[1] < opening.days}
    games = {p: [g for g in rows if g[0] < opening.days]
             for p, rows in longer.games.items() if rows and rows[0][0] < opening.days}
    first = {p: day for p, day in longer.first_game.items() if day < opening.days}
    if registered != opening.registered or games != opening.games or first != opening.first_game:
        raise ValueError("the extended replay diverged before the opening cutoff")
    if longer.registered.keys() != longer.receipts.keys():
        raise ValueError("missing or unmatched loan delivery record")
    people, _ = opening_results(opening, clubs)
    rows = []
    for player, key in opening.first_registration.items():
        reg = opening.registered[key]
        day = reg[1]
        if opening.first_game.get(player, "9999") < day:
            continue
        _, owner, borrower, index = key
        receipt = longer.receipts[key]
        if receipt[1] != day:
            raise ValueError(f"registration and delivery dates differ for {key}")
        keeper = opening.positions[player]
        term = longer.contracts.get((day, player, borrower))
        starts, minutes = map(int, receipt[11:13])
        sustained = starts >= 2 or (not keeper and minutes >= 180)
        top = player in people and people[player][2] == 1
        rows.append([
            player, "GK" if keeper else "out", day, owner, opening.country[owner],
            opening.tiers[owner, day[:7]], borrower, opening.country[borrower],
            opening.tiers[borrower, day[:7]], index, opening.cost(reg), int(reg[8]),
            int(reg[9]), int(reg[10]), term[6] if term else "none", receipt[7],
            receipt[2], receipt[8], starts, minutes, int(sustained), receipt[-1], int(top)
        ])
    with output.open("w", encoding="utf-8", newline="") as file:
        writer = csv.writer(file, delimiter="\t", lineterminator="\n")
        writer.writerow(("player position signed owner owner_country owner_tier borrower "
                         "borrower_country borrower_tier registration cost fee retained_annual "
                         "borrower_annual minimum_appearances status through eligible starts "
                         "minutes sustained promise opening_top_80_120").split())
        writer.writerows(sorted(rows, key=lambda row: (row[2], row[0])))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--year")
    parser.add_argument("--cohort", type=Path, help="matching opening_market_cohorts log")
    export = parser.add_mutually_exclusive_group()
    export.add_argument("--follow-first-loans", type=Path, metavar="TSV",
                        help="follow blank-record loans from a short run in its extended replay")
    export.add_argument("--by-position", type=Path, metavar="TSV",
                        help="compare all opening players by position and PA band")
    parser.add_argument("--database", type=Path, default="src/database/src/data/database.db")
    args = parser.parse_args()
    if args.by_position:
        if not args.cohort:
            parser.error("--by-position requires the opening --cohort to match all players")
        before = Census().read(args.before)
        population = opening_population(args.cohort, before.settings)
        compare_positions(before, Census().read(args.after), population, args.by_position)
        return
    if args.follow_first_loans:
        if not args.cohort:
            parser.error("--follow-first-loans requires the opening --cohort to label the PA group")
        opening = Census().read(args.before)
        clubs = opening_band(args.cohort, opening.settings)
        follow_first_loans(opening, Census().read(args.after), clubs, args.follow_first_loans)
        return
    with gzip.open(args.database, "rt", encoding="utf-8") as file:
        country = {str(p["id"]): str(p["country_id"]) for p in json.load(file)["players"]
                   if p.get("country_id")}
    before = Census().read(args.before)
    after = Census().read(args.after)
    rows = list(compare(before, after, country, args.year))
    if args.cohort:
        rows.extend(compare_band(before, after, opening_band(args.cohort, before.settings)))
    print(json.dumps(rows, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
