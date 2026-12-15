"""Summarise pathways.tsv without replaying the simulation.

Use --min 80 --max 110 for [80, 110), --unknown for missing entry ratings.
The population and first-blockage cohorts overlap and are always separate.
"""
import argparse
import csv
import sys
import unittest
from collections import Counter, defaultdict
from pathlib import Path


class PathwayReport:
    dimensions = ("country", "age", "role", "position", "ambition", "tier",
                  "stature", "keeper", "destination_tier", "cause", "entry_year")
    dates = ("regular_day", "loan_day", "permanent_day", "release_day")
    totals = ("eligible", "starts", "minutes", "senior_minutes", "parent_minutes",
              "loans", "unused", "unemployed_days", "changes", "requests",
              "renewals", "check_renewals")
    counts = ("complete", "retired", "incomplete", "unknown", "unknown_ability",
              "same_owner_idle", "no_football", "no_senior", "no_parent",
              "unreviewed", "missed_review", "unknown_reason", "chose_stay",
              "left_owner", "free", "lower_destination", "no_job_after_release")

    def __init__(self, lower=None, upper=None, unknown=False, group=()):
        self.lower, self.upper = lower, upper
        self.unknown, self.group = unknown, group
        self.rows = defaultdict(Counter)

    def includes(self, rating):
        if self.unknown:
            return rating == 0
        if self.lower is None and self.upper is None:
            return True
        return (rating > 0 and (self.lower is None or self.lower <= rating)
                and (self.upper is None or rating < self.upper))

    def observe(self, row):
        rating = int(row["ability"])
        if not self.includes(rating):
            return
        origin = "population" if row["cause"] == "population" else "blocked"
        row["entry_year"] = row["entry"][:4]
        key = (origin, int(row["seasons"]), *(row[field] for field in self.group))
        result = self.rows[key]
        result[row["status"]] += 1
        result["unknown_ability"] += rating == 0
        if row["status"] != "complete":
            return
        for field in self.totals:
            result[field] += int(row[field])
        for field in ("same_owner_idle", "missed_review", "left_owner", "free"):
            result[field] += row[field] == "true"
        for field in self.dates:
            day = int(row[field])
            if day >= 0:
                result[field] += 1
                result[field + "_sum"] += day
        result["no_football"] += int(row["minutes"]) == 0
        result["no_senior"] += int(row["senior_minutes"]) == 0
        result["no_parent"] += int(row["parent_minutes"]) == 0
        result["unreviewed"] += int(row["reviews"]) == 0
        result["unknown_reason"] += row["reason"] == "unknown"
        result["chose_stay"] += int(row["stay_day"]) >= 0
        result["lower_destination"] += int(row["destination_tier"]) >= 3
        result["no_job_after_release"] += int(row["release_day"]) >= 0 and row["free"] == "true"

    def write(self, stream):
        writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
        times = tuple(key for field in self.dates for key in (field + "_count", field + "_mean"))
        writer.writerow(("cohort", "seasons", *self.group, *self.counts, *self.totals, *times))
        for key, result in sorted(self.rows.items()):
            fields = [result[f] for f in self.counts + self.totals]
            for field in self.dates:
                n = result[field]
                fields.extend((n, round(result[field + "_sum"] / n, 2) if n else "NA"))
            writer.writerow((*key, *fields))

    @classmethod
    def main(cls):
        parser = argparse.ArgumentParser(description=__doc__)
        parser.add_argument("table", type=Path)
        parser.add_argument("--min", type=int)
        parser.add_argument("--max", type=int)
        parser.add_argument("--unknown", action="store_true")
        parser.add_argument("--group", choices=cls.dimensions, nargs="+", default=())
        args = parser.parse_args()
        if args.unknown and (args.min is not None or args.max is not None):
            parser.error("Choose either unknown ratings or a range")
        result = cls(args.min, args.max, args.unknown, args.group)
        with args.table.open(encoding="utf-8", newline="") as stream:
            for row in csv.DictReader(stream, delimiter="\t"):
                result.observe(row)
        result.write(sys.stdout)


class RangeTest(unittest.TestCase):
    def test_boundaries_and_unknowns(self):
        for report, expected in (
                (PathwayReport(), [0, 78, 109, 110, 150]),
                (PathwayReport(unknown=True), [0]),
                (PathwayReport(upper=110), [78, 109]),
                (PathwayReport(lower=110), [110, 150]),
                (PathwayReport(90, 111), [109, 110])):
            self.assertEqual([x for x in (0, 78, 109, 110, 150) if report.includes(x)], expected)


if __name__ == "__main__":
    if sys.argv[1:] == ["--test"]:
        unittest.main(argv=[sys.argv[0]])
    else:
        PathwayReport.main()
