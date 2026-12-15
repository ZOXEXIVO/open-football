"""Read the opt-in loan log. Counts refer to decisions unless marked distinct.

A screen is a named potential opening, a quote has passed the first checks,
and a registration requires the receiving club's record. Grouping a role uses
the requested shirt for screens and the offered or signed shirt afterwards.
"""
import argparse
import csv
import sys
from collections import Counter, defaultdict
from pathlib import Path


class LoanReport:
    def __init__(self, group):
        self.group = group
        self.clubs = {}
        self.jobs = {}
        self.quoted = set()
        self.talks = {}
        self.contracts = {}
        self.receipts = set()
        self.usage = {}
        self.stats = defaultdict(Counter)
        self.distinct = defaultdict(set)
        self.complete = False

    def key(self, role, league, tier):
        parts = dict(position=role, league=league, tier=tier,
                     role="GK" if role == "Goalkeeper" else "outfield")
        return tuple(parts[column] for column in self.group)

    def read(self, fields):
        if not fields:
            return
        kind = fields[0]
        if kind == "club":
            self.clubs[fields[2]] = (fields[6], fields[5])
        elif kind == "quote":
            self.quoted.add(tuple(fields[1:5]))
        elif kind == "reply":
            _, day, player, owner, club, first, reply, role, league, tier = fields
            key = self.key(role, league, tier)
            triple = player, owner, club
            self.jobs[triple] = key
            self.distinct[key, "screened"].add(triple)
            self.distinct[key, "players"].add(player)
            self.distinct[key, "borrowers"].add(club)
            self.stats[key]["first_" + first] += 1
            self.stats[key]["reply_" + reply] += 1
            if (day, *triple) in self.quoted:
                self.distinct[key, "quoted"].add(triple)
                self.quoted.remove((day, *triple))
        elif kind == "visit":
            key = self.jobs[tuple(fields[2:5])]
            self.stats[key]["visits"] += 1
            self.stats[key]["assessments"] += fields[6] == "true"
        elif kind == "talk":
            deal = fields[2], fields[3]
            if deal not in self.talks:
                role = fields[15].removeprefix("Some(").removesuffix(")")
                key = self.key(role, *self.clubs.get(fields[7], ("0", "0")))
                self.talks[deal] = fields[8]
                self.stats[key]["talks"] += 1
                self.stats[key]["invited_talks"] += fields[8] == "Invitation"
        elif kind == "contract":
            club = fields[3]
            key = self.key(fields[4], *self.clubs.get(club, ("0", "0")))
            deal = fields[12], fields[13].removeprefix("Some(").removesuffix(")")
            self.contracts[tuple(fields[1:4])] = key, deal
        elif kind == "move" and fields[5] == "loan":
            self.receipts.add((fields[1], fields[2], fields[4]))
        elif kind == "usage":
            self.usage[tuple(fields[1:4])] = fields
        elif kind == "test" and fields[1:3] == ["result:", "ok."]:
            self.complete = True

    def finish(self):
        if not self.complete or self.quoted or self.receipts != self.contracts.keys() or self.receipts != self.usage.keys():
            raise ValueError("Incomplete run or unmatched quote, contract, receipt or usage")
        for (key, name), parties in self.distinct.items():
            self.stats[key]["distinct_" + name] = len(parties)
        for spell, (key, deal) in self.contracts.items():
            line = self.usage[spell]
            counts = self.stats[key]
            counts["registered"] += 1
            counts["invited_registered"] += self.talks.get(deal) == "Invitation"
            eligible, played, starts, minutes, _, missing = map(int, line[6:12])
            counts["eligible"] += eligible
            counts["starts"] += starts
            counts["minutes"] += minutes
            if line[5] == "true" and eligible and not missing:
                counts["closed_eligible"] += 1
                counts["unused"] += played == 0

    @classmethod
    def main(cls):
        parser = argparse.ArgumentParser(description=__doc__)
        parser.add_argument("logs", nargs="+", type=Path)
        parser.add_argument("--group", choices=("role", "position", "league", "tier"),
                            nargs="*", default=("role", "tier"))
        args = parser.parse_args()
        rows = {}
        for path in args.logs:
            report = cls(args.group)
            with path.open(encoding="utf-8-sig") as file:
                for line in file:
                    report.read(line.split())
            report.finish()
            for group, values in report.stats.items():
                rows[str(path), *group] = values
        metrics = sorted({key for row in rows.values() for key in row})
        writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
        writer.writerow(("log", *args.group, *metrics))
        for key, counts in sorted(rows.items()):
            writer.writerow((*key, *(counts[name] for name in metrics)))


if __name__ == "__main__":
    LoanReport.main()
