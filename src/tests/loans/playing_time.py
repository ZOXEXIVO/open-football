"""Report appearances, unresolved routes and repeated loan approaches in the loan census.

Run with a .log or .log.gz and an optional --player. Read-only, including on
legacy traces where eligibility and the assigned side were not observed.
"""
import argparse
import gzip
import json
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from datetime import date, timedelta
from pathlib import Path


def rows(path):
    reader = gzip.open if path.suffix == ".gz" else open
    with reader(path, "rt", encoding="utf-8") as stream:
        for line in stream:
            if line.strip():
                yield line.split()


@dataclass
class Use:
    dates: list = field(default_factory=list)
    matches: list = field(default_factory=list)
    chances: dict = field(default_factory=dict)
    missing: set = field(default_factory=set)

    def report(self, owner, first, last, joined, keeper):
        actions = sorted(g for g in self.matches if first <= g[0] <= last)
        debut = min((d for d, c, *_ in self.matches if c == owner and joined <= d <= last),
                    default=None)
        start = actions[0][0] if actions else None
        later = [d for d in self.dates if start and start < d <= last]
        eligible = [d for d in later if self.chances.get(d, (None,))[0] is True]
        played = {g[0] for g in actions}
        known = not any(first <= d <= last for d in self.missing)
        minutes = sum(max(0, g[4]) for g in actions)
        starts = sum(g[3] for g in actions)
        return dict(first=start, debut=debut, uses=len(actions), starts=starts,
                    next=actions[1][0] if len(actions) > 1 else None,
                    first_start=next((d for d, _, _, s, _ in actions if s), None),
                    isolated=known and len(actions) == 1 and not actions[0][3],
                    complete=known and all(g[4] >= 0 for g in actions),
                    short_entries=sum(not g[3] and 0 <= g[4] < 30 for g in actions),
                    minutes=minutes, sustained=starts >= 2 or (not keeper and minutes >= 180),
                    remaining=len(later), eligible=len(eligible),
                    unknown=sum(d not in self.chances or d in self.missing for d in later),
                    omissions=sum(d not in played for d in eligible),
                    unused_bench=sum(self.chances[d][1] and d not in played for d in eligible))


@dataclass
class Enquiry:
    origins: set = field(default_factory=set)
    checks: Counter = field(default_factory=Counter)
    obstacles: list = field(default_factory=list)
    quotes: list = field(default_factory=list)
    visits: set = field(default_factory=set)
    negotiations: set = field(default_factory=set)
    spells: dict = field(default_factory=dict)

    def record(self, f):
        kind = f[0]
        if kind == "check":
            # The monthly bitset identifies dates, not the order within a day.
            self.origins.add(f[5])
            self.checks[f[5], f[6]] += int(f[8])
        elif kind == "enquiry":
            self.origins.add(f[5])
            self.obstacles.append((f[1], f[-1], *f[6:-1]))
        elif kind == "reply":
            self.origins.add("Invitation")
            self.obstacles.append((f[1], *f[5:]))
        elif kind == "package":
            terms = tuple(f[5:])
            if not self.quotes or self.quotes[-1][1] != terms:
                self.quotes.append((f[1], terms))
        elif kind == "visit":
            self.visits.add((f[1], *f[5:]))
        elif kind == "talk":
            self.origins.add(f[8])
            self.negotiations.add((f[2], f[3]))
        elif kind == "registration":
            self.spells.setdefault(f[7], dict(date=f[1], terms=f[8:]))
        elif kind == "delivery":
            self.spells.setdefault(f[6], {}).update(status=f[7], eligible=int(f[8]),
                                                    starts=int(f[11]), minutes=int(f[12]))


class Trace:
    def __init__(self, player):
        self.player = str(player)
        self.use = Use()
        self.campaigns = []
        self.games = defaultdict(list)
        self.missing = defaultdict(set)
        self.chances = defaultdict(dict)
        self.routes = defaultdict(Enquiry)
        self.decisions = []
        self.performances = defaultdict(set)
        self.public = {}

    def record(self, f):
        kind = f[0]
        if kind == "main_game":
            self.games[f[2]].append(f[1])
            if f[4] != "true":
                self.missing[f[2]].add(f[1])
            return
        index = {"delivery": 3, "campaign": 3, "talk": 5}.get(kind, 2)
        if len(f) <= index or f[index] != self.player:
            return
        if kind == "standout":
            self.performances[f[3], f[4]].add((f[1], *f[5:]))
        if kind == "snapshot":
            self.public[f[1]] = int(f[6])
        if kind == "enquiry":
            self.routes[f[3], f[4]].record(f)
        if kind == "field":
            self.use.matches.append((f[1], f[3], f[4] == "true", f[5] == "true", int(f[6])))
        elif kind == "campaign":
            self.campaigns.append(f)
        elif kind == "chance":
            self.chances[f[3]][f[1]] = (f[6] == "true", f[7] == "true")
            self.decisions.append(f)
        elif kind in ("plan", "programme", "guest", "search", "owner_review", "home_trial",
                      "trial_sheet", "projection", "followup", "authority", "standout", "enquiry", "markets",
                      "snapshot", "preference", "lapsed", "permission", "job", "gloves", "recheck"):
            self.decisions.append(f)
        elif kind in ("check", "package", "registration", "reply", "delivery", "visit", "talk"):
            offset = {"delivery": 4, "talk": 6}.get(kind, 3)
            self.routes[f[offset], f[offset+1]].record(f)

    def standout_reports(self):
        for (owner, fixture), events in sorted(self.performances.items()):
            ordered = sorted(events)
            since = min((e[2] for e in ordered if e[1] == "staff"), default=ordered[0][0])
            route = {e[2] for e in ordered if e[1] == "scouting"}
            visits = [(club, visit) for club in sorted(route)
                      for visit in sorted(self.routes.get((owner, club), Enquiry()).visits)
                      if visit[0] >= since]
            observed = [n for day, n in self.public.items() if day >= since]
            yield (owner, fixture), dict(reviews=ordered, later_visits=visits,
                                         public_peak=max(observed, default=None),
                                         subsequent_use=sorted(g for g in self.use.matches
                                                               if g[0] > since))

    def reports(self):
        for f in self.campaigns:
            owner, joined, left = f[2], f[4], f[5]
            self.use.dates = self.games[owner]
            self.use.chances = self.chances[owner]
            self.use.missing = self.missing[owner]
            yield (f[1], owner, joined, f[7], f[10]), self.use.report(
                owner, max(joined, f[8]), min(left, f[9]), joined, f[6] == "true")


def juventus(path):
    """Report each of the monitored registrations across the full run."""
    players = ("2000383909", "2000456939", "2000515716", "2000372588",
               "2000556531", "2000425725")
    country = {}
    seen = defaultdict(set)
    youth = defaultdict(set)
    dates = defaultdict(list)
    result = {p: Counter() for p in players}
    routes = {p: defaultdict(set) for p in players}
    for f in rows(path):
        kind = f[0]
        if kind == "club":
            country[f[2]] = f[3]
        if len(f) < 5 or f[2] not in result:
            continue
        _, day, player, club, item = f[:5]
        c = result[player]
        pairs = routes[player]
        if kind == "snapshot":
            seen[player].add(day)
            c["offered_days"] += float(f[5]) >= 0
            c["no_fee_days"] += float(f[5]) == 0
            c["public_days"] += int(f[6]) > 0
            c["public_peak"] = max(c["public_peak"], int(f[6]))
            c["last_squad"] = item
            c["last_club"] = club
        elif kind == "chance" and club == "1139":
            dates[player].append((day, f[6] == "true"))
        elif kind == "guest" and f[5] != "Main":
            youth[player, club].add(day)
        elif kind == "field":
            # The match log includes scheduled youth games and friendlies.
            # Only first-team appearances count towards an agreed senior role.
            route = "loan" if item == "true" else "home" if club == "1139" else "later_owner"
            c[route + "_appearances"] += 1
            c[route + "_starts"] += f[5] == "true"
            c[route + "_minutes"] += max(0, int(f[6]))
            yesterday = date.fromisoformat(day) - timedelta(days=1)
            c[route + "_after_guest"] += yesterday.isoformat() in youth[player, club]
        elif kind == "played":
            team = "owner" if club == "1139" else (
                "other" if club not in ("98036631", "98036632") else "development")
            if team == "owner" and f[5] == "true":
                continue
            c.setdefault(team + "_first", day)
            c[team + "_games"] += 1
            c[team + "_starts"] += f[6] == "true"
            if f[7] == "None":
                c[team + "_unknown_minutes"] += 1
            else:
                c[team + "_minutes"] += int(f[7][5:-1])
        elif kind == "enquiry" and f[-1] == "asked":
            pairs["asking"].add(item)
        elif kind == "reply":
            pairs["replied"].add(item)
            c["replies"] += 1
            c["no_role"] += f[5] == "NoRole"
        elif kind == "visit":
            c["visits"] += 1
            c["assessments"] += f[6] == "true"
        elif kind == "package":
            pairs["quote"].add(item)
        elif kind == "registration":
            c["registrations"] += 1
            pairs["borrower"].add(item)
        elif kind == "followup":
            c["owner_reviews"] += 1
    for p, counts in result.items():
        counts["days"] = len(seen[p])
        if "owner_first" in counts and dates[p]:
            counts["later_eligible"] = sum(ok and day > counts["owner_first"]
                                           for day, ok in dates[p])
        for kind in ("asking", "replied", "quote", "borrower"):
            clubs = routes[p][kind]
            counts[kind] = len(clubs)
            counts[kind + "_abroad"] = sum(country.get(b, "it") != "it" for b in clubs)
            counts[kind + "_countries"] = sorted({country.get(b, "?") for b in clubs})
    return result


def enquiries(path):
    """Count first contacts and later activity for the same player, owner and borrower."""
    interest = defaultdict(Counter)
    first = defaultdict(dict)
    assessed, signed = {}, {}
    for f in rows(path):
        if f[0] not in ("enquiry", "visit", "registration"):
            continue
        day, player, owner, club = f[1:5]
        pair = player, owner, club
        if f[0] == "enquiry" and f[-1] == "asked":
            role = "GK" if f[7] == "Goalkeeper" else "out"
            interest[role][player] += 1
            first[role][pair] = min(first[role].get(pair, day), day)
        elif f[0] == "visit" and f[-1] == "true":
            assessed[pair] = max(assessed.get(pair, day), day)
        elif f[0] == "registration":
            signed[pair] = max(signed.get(pair, day), day)
    result = {}
    for role, counts in sorted(interest.items()):
        contacts = first[role]
        result[role] = dict(
            enquiries=sum(counts.values()), players=len(counts), pairs=len(contacts),
            peak=max(counts.values()), top_ten=sum(n for _, n in counts.most_common(10)),
            assessed=sum(assessed.get(pair, "") >= day for pair, day in contacts.items()),
            signed=sum(signed.get(pair, "") >= day for pair, day in contacts.items()),
        )
    return result


def visits(path):
    """Distinguish diary activity, graded reports and the people they reached."""
    scouts = defaultdict(set)
    closed, assessed, signed, booked = {}, {}, {}, {}
    observations = 0
    for fields in rows(path):
        kind = fields[0]
        if kind not in ("lapsed", "reply", "visit", "registration"):
            continue
        day, player, owner, buyer = fields[1:5]
        pair = player, owner, buyer
        if kind == "lapsed" and fields[5] == "relocated":
            closed[pair] = min(closed.get(pair, day), day)
        if kind == "reply" and fields[6] == "booked":
            booked[pair] = max(booked.get(pair, day), day)
        if kind == "visit" and fields[6] == "true":
            observations += 1
            scouts[buyer, fields[5]].add(player)
            assessed[pair] = max(assessed.get(pair, day), day)
        if kind == "registration":
            signed[pair] = max(signed.get(pair, day), day)

    def subsequent(events):
        return sum(events.get(pair, "") >= day for pair, day in closed.items())

    return dict(observations=observations, scouts=len(scouts),
                players=len({p for p, _, _ in assessed}), pairs=len(assessed),
                borrowers=len({b for _, _, b in assessed}),
                players_per_scout=dict(sorted(Counter(map(len, scouts.values())).items())),
                interrupted_pairs=len(closed), later_booked=subsequent(booked),
                later_assessed=subsequent(assessed), later_signed=subsequent(signed))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    focus = parser.add_mutually_exclusive_group(required=True)
    focus.add_argument("--player", type=int)
    focus.add_argument("--juventus", action="store_true")
    focus.add_argument("--enquiries", action="store_true")
    focus.add_argument("--visits", action="store_true")
    args = parser.parse_args()
    if args.visits:
        print(json.dumps(visits(args.log), indent=2))
        return
    if args.enquiries:
        print(json.dumps(enquiries(args.log), indent=2))
        return
    if args.juventus:
        print(json.dumps(juventus(args.log), indent=2))
        return
    trace = Trace(args.player)
    for row in rows(args.log):
        trace.record(row)
    for event in sorted(trace.decisions, key=lambda x: x[1]):
        print(" ".join(event))
    for label, linked in trace.standout_reports():
        print("performance", *label, linked)
    for label, totals in trace.reports():
        print(*label, totals)
    for key, route in sorted(trace.routes.items()):
        print(*key, route)


if __name__ == "__main__":
    main()
