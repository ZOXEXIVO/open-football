import csv
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from playing_time import Trace, enquiries, juventus, visits
from placement_outcomes import (
    Census, compare, compare_band, compare_positions, follow_first_loans,
    opening_band, opening_population,
)


class PlayingTime(unittest.TestCase):
    def test_repeat_visits_count_once_per_scout_and_require_the_same_borrower_after_a_move(self):
        with TemporaryDirectory() as folder:
            path = Path(folder) / "visits.log"
            path.write_text("""
                reply 2026-08-01 1 11 22 Unassessed booked
                lapsed 2026-08-04 1 11 22 relocated
                visit 2026-08-05 1 11 22 88 false
                visit 2026-08-06 1 11 23 88 true
                registration 2026-08-08 1 11 23
                lapsed 2026-08-04 2 11 22 relocated
                reply 2026-08-05 2 11 22 Unassessed booked
                visit 2026-08-06 2 11 22 88 true
                visit 2026-08-08 2 11 22 88 true
                registration 2026-08-12 2 11 22
                visit 2026-08-10 2 11 23 88 true
            """, encoding="utf-8")
            self.assertEqual(visits(path), dict(
                observations=4, scouts=2, players=2, pairs=3, borrowers=2,
                players_per_scout={1: 1, 2: 1}, interrupted_pairs=2,
                later_booked=1, later_assessed=1, later_signed=1,
            ))

    def test_positions_include_day_one_exits_and_follow_players_across_spells(self):
        before, after = Census(), Census()
        for world in (before, after):
            world.record("run 2026-08-01 17 8 match-stub build all deals".split())
            world.record("end 2027-05-31".split())
            world.record("first_game 2026-08-02 2 10 U20".split())
        before.record("field 2026-08-02 1 11 false true 90".split())
        after.record("field 2026-08-03 2 20 true true 90".split())
        after.record("field 2026-08-05 2 30 true true 90".split())
        after.record("field 2026-08-07 3 40 true true 90".split())
        after.record("first_game 2026-08-07 3 40 Main".split())
        for player, club, day in [(2, 20, "03"), (2, 30, "05"), (3, 40, "07")]:
            after.record(f"registration 2026-08-{day} {player} 10 {club} 2 None 1".split())
            after.record((f"delivery 2026-08-{day} 2027-05-30 {player} 10 {club} 1 "
                          "open 10 1 1 1 90 None").split())
        with TemporaryDirectory() as folder:
            path = Path(folder) / "opening.log"
            out = Path(folder) / "positions.tsv"
            path.write_text("run 2026-08-01 17 8 match-stub build all off\n"
                            "population 2 3 0\ncohort 1 10 2006-01-01 79 DefenderLeft\n"
                            "cohort 2 10 2006-01-01 120 MidfielderLeft\n"
                            "cohort 3 10 2007-01-01 121 Goalkeeper\ntest result: ok. 1 passed;\n")
            opening = opening_population(path, before.settings)
            compare_positions(before, after, opening, out)
            with out.open() as stream:
                rows = {(pa, pos, metric): tuple(map(int, [count, *values]))
                        for pa, pos, count, metric, *values in list(csv.reader(stream, delimiter="\t"))[1:]}
            self.assertEqual(rows["all", "all", "played"], (3, 1, 2, 2, 1))
            self.assertEqual(rows["80_120", "MidfielderLeft", "sustained"], (1, 0, 1, 1, 0))
            self.assertEqual(rows["all", "all", "new_loan"], (3, 0, 2, 2, 0))
            self.assertEqual(rows["all", "all", "new_loan_sustained"], (3, 0, 0, 0, 0))
            self.assertEqual(rows["all", "all", "loan_before_any_game"], (3, 0, 1, 1, 0))
            after.days = "2027-05-30"
            with self.assertRaisesRegex(ValueError, "must match"):
                compare_positions(before, after, opening, out)
            path.write_text(path.read_text().replace("population 2 3", "population 2 5"))
            with self.assertRaisesRegex(ValueError, "lacks matching"):
                opening_population(path, before.settings)

    def test_repeat_enquiries_count_once_per_route_and_check_dates(self):
        with TemporaryDirectory() as folder:
            path = Path(folder) / "interest.log"
            path.write_text("""
                enquiry 2026-08-03 9 10 11 Foreign 0 MidfielderLeft Attack 2027-05-01 0 asked
                enquiry 2026-08-04 9 10 11 Foreign 0 MidfielderLeft Attack 2027-05-01 0 screen
                enquiry 2026-08-05 9 10 11 Foreign 0 MidfielderLeft Attack 2027-05-01 0 asked
                enquiry 2026-08-05 9 10 12 Foreign 0 MidfielderLeft Attack 2027-05-01 0 asked
                enquiry 2026-08-05 7 10 12 Foreign 0 Goalkeeper Defend 2027-05-01 0 asked
                visit 2026-08-02 9 10 12 33 true
                visit 2026-08-04 9 10 11 33 true
                visit 2026-08-06 7 10 12 35 false
                registration 2026-08-08 9 10 11
                registration 2026-08-08 9 18 12
            """, encoding="utf-8")
            data = enquiries(path)
            self.assertEqual(data["out"], dict(enquiries=3, players=1, pairs=2,
                                               peak=3, top_ten=3, assessed=1, signed=1))
            self.assertEqual(data["GK"]["assessed"], 0)
            self.assertEqual(data["GK"]["signed"], 0)
        trace = Trace(9)
        event = "gloves 2026-08-08 9 11 102 true 102 8 9 102 7".split()
        trace.record(event)
        self.assertEqual(trace.decisions, [event])

    def test_projection_reviews_only_appear_in_the_subjects_private_trace(self):
        trace = Trace(9)
        review = "recheck 2026-08-15 9 11 2026-08-15 MidfielderRight 86 None [(1, 98, 0)]".split()
        trace.record(review)
        trace.record("recheck 2026-08-15 1 11 2026-08-15 MidfielderRight 98 None []".split())
        self.assertEqual(trace.decisions, [review])
        self.assertFalse(trace.routes)
        self.assertFalse(trace.public)

    def test_follow_blank_records_keeps_the_first_spell_and_rejects_a_changed_replay(self):
        opening, longer = Census(), Census()
        for world in (opening, longer):
            for row in [
                "run 2026-08-01 17 8 match-stub build all deals",
                "club 2026-08-01 10 it 1 1",
                "club 2026-08-01 20 be 2 2",
                "owner 2026-08-01 1 10 U20 DefenderRight true false",
                "owner 2026-08-01 2 10 U20 Goalkeeper true false",
                "tenure 1 10 2026-08-01 2026-09-15 initial",
                "first_game 2026-08-07 2 10 U18",
                "first_game 2026-08-08 1 20 Main",
                "field 2026-08-08 1 20 true true 90",
                "registration 2026-08-08 1 10 20 2 Some(4) 1 0 30000 0 Some(0) false None",
                "registration 2026-08-08 2 10 20 2 Some(5) 1 0 21000 0 None false None",
                "delivery 2026-08-08 2026-09-15 2 10 20 1 open 2 1 1 0 0 None",
            ]:
                world.record(row.split())
        opening.days = "2026-09-16"
        opening.record("delivery 2026-08-08 2026-09-15 1 10 20 1 open 2 1 1 1 90 None".split())
        longer.days = "2027-05-31"
        longer.record("delivery 2026-08-08 2026-12-31 1 10 20 1 played 12 9 9 7 570 Some(true)".split())
        longer.record("registration 2027-01-08 1 10 20 2 Some(7) 2 0 30000 0 None false None".split())
        longer.record("delivery 2027-01-08 2027-05-30 1 10 20 2 unused 9 0 0 0 0 Some(false)".split())
        with TemporaryDirectory() as folder:
            path = Path(folder) / "first.tsv"
            follow_first_loans(opening, longer, {"1": "10"}, path)
            with path.open(encoding="utf-8") as file:
                row, = csv.DictReader(file, delimiter="\t")
            self.assertEqual((row["player"], row["registration"], row["starts"]), ("1", "1", "7"))
            self.assertEqual((row["sustained"], row["opening_top_80_120"]), ("1", "1"))
            longer.first_game["1"] = "2026-08-03"
            with self.assertRaisesRegex(ValueError, "diverged"):
                follow_first_loans(opening, longer, {"1": "10"}, path)

    def test_senior_loan_minutes_exclude_a_guest_game_the_day_before(self):
        with TemporaryDirectory() as folder:
            path = Path(folder) / "case.log"
            path.write_text("""
                club 2026-08-01 9 si 795 1
                registration 2026-08-15 2000372588 1139 9 795
                played 2026-08-21 2000372588 11 100430 true true Some(75)
                guest 2026-08-21 2000372588 9 11 U18 100430
                played 2026-08-22 2000372588 9 430 false true Some(90)
                field 2026-08-22 2000372588 9 true true 90
                field 2026-08-29 2000372588 9 true false 3
            """, encoding="utf-8")
            result = juventus(path)["2000372588"]
        self.assertEqual(result["borrower_countries"], ["si"])
        self.assertEqual(result["loan_appearances"], 2)
        self.assertEqual(result["loan_starts"], 1)
        self.assertEqual(result["loan_minutes"], 93)
        self.assertEqual(result["loan_after_guest"], 1)
        self.assertEqual(result["owner_games"], 0)

    def test_potential_is_grouped_after_play_and_stops_at_the_first_owner_change(self):
        baseline, candidate = Census(), Census()
        for world in (baseline, candidate):
            for row in [
                "run 2026-08-01 17 8 match-stub build 1,2 full",
                "club 2026-08-01 10 it 1 1",
                "club 2026-08-01 20 be 2 2",
                "owner 2026-08-01 1 10 U20 DefenderRight true false",
                "owner 2026-08-01 2 10 Main Goalkeeper false false",
                "owner 2026-08-01 3 10 U20 DefenderRight false true",
                "tenure 1 10 2026-08-01 2028-07-01 initial",
                "tenure 2 10 2026-08-01 2026-08-05 initial",
                "visit 2026-08-02 1 10 20 42 true",
                "visit 2026-08-03 1 10 20 42 true",
                "visit 2026-08-06 2 10 20 42 true",
            ]:
                world.record(row.split())
        with TemporaryDirectory() as folder:
            path = Path(folder) / "opening.log"
            path.write_text("run 2026-08-01 17 8 match-stub build 1,2 off\n"
                            "cohort 1 10 2006-01-01 80\ncohort 2 10 2006-01-01 120\n"
                            "cohort 3 10 2007-01-01 110\ncohort 4 10 2005-01-01 121\n"
                            "cohort 5 10 2006-01-01 79\ntest result: ok. 1 passed;\n")
            clubs = opening_band(path, baseline.settings)
            self.assertEqual(set(clubs), {"1", "2", "3"})
        for year in ("2026", "2027"):
            baseline.record(f"campaign {year} 10 1 x x false initial {year}-08-02 {year}-12-01 complete 16 15 0 0 1".split())
        candidate.record("registration 2026-08-08 1 10 20 2 Some(1) 3 0 30000 0 Some(0) false None".split())
        candidate.record("delivery 2026-08-08 2027-01-01 1 10 20 3 played 6 3 3 2 193".split())
        candidate.record("first_game 2026-08-08 1 20 Main".split())
        candidate.record("field 2026-08-08 1 20 true true 90".split())
        candidate.record("tenure 2 0 2026-08-06 2026-08-14 free".split())
        candidate.record("field 2026-08-19 2 30 false true 90".split())
        candidate.record("field 2026-08-26 2 30 false true 90".split())
        _, _, gk, out, reserves_gk, reserves = compare_band(baseline, candidate, clubs)
        self.assertEqual(reserves_gk["after"]["people"], 0)
        self.assertEqual(reserves["after"]["people"], 1)
        self.assertEqual(reserves["after"]["career_loan"], 1)
        self.assertEqual(gk["after"]["free_before_debut"], 1)
        self.assertEqual(gk["after"]["no_senior_game"], 1)
        self.assertEqual(gk["after"]["career_after_exit"], 1)
        self.assertEqual(gk["after"]["career_sustained"], 1)
        self.assertEqual(gk["before"]["people"], 1)
        self.assertEqual(gk["before"]["assessed"], 0)
        self.assertEqual(out["before"]["assessed"], 1)
        self.assertEqual(out["losses"]["unused_twice"], 1)
        self.assertEqual(out["gains"]["pre_lower"], 1)
        self.assertEqual(out["gains"]["pre_supported_played"], 1)
        self.assertEqual(out["gains"]["pre_sustained"], 1)
        self.assertEqual(out["after"]["no_games_registered"], 1)
        self.assertNotIn("no_games_registered", out["gains"])

    def test_loans_before_a_first_senior_game_include_reserves_and_exclude_zero_minute_entries(self):
        trial = Census()
        for player in ("1", "2", "3"):
            trial.record(f"owner 01 {player} 10 U20 MidfielderRight true false None".split())
            trial.record(f"search 02 {player} 10".split())
            trial.record(f"registration 06 {player} 10 20 123 Some(9) 1 0".split())
            trial.record(f"delivery 06 15 {player} 10 20 1 played 6 3 3 2 193".split())
        trial.record("field 03 1 10 false false 0".split())
        trial.record("first_game 03 1 10 Main".split())
        trial.record("first_game 05 2 10 U18".split())
        trial.record("first_game 06 3 20 Main".split())
        trial.record("field 06 3 20 true true 90".split())
        trial.record("lapsed 04 3 10 20 confirmation_booked".split())
        trial.record("visit 05 3 10 20 41 true".split())
        counts = trial.before_debut("10")[False]
        self.assertEqual((counts["search"], counts["registration"], counts["sustained"]), (3, 2, 2))
        self.assertEqual((counts["confirmation"], counts["assessed"], counts["unplayed_all_levels"]), (1, 1, 1))

    def test_two_starts_on_a_live_loan_count_as_use_but_do_not_settle_a_promise(self):
        trial = Census()
        trial.record("owner 01 8 10 U20 Goalkeeper true false None".split())
        trial.record("registration 06 8 10 20 123 Some(9) 1 0 30000 0 Some(0) false None".split())
        trial.record("delivery 06 15 8 10 20 1 open 4 2 2 2 180 None None None".split())
        c = trial.placements(trial.blocked, {})[0][True]
        self.assertEqual((c["loan_sustained"], c["loan_sustained_to_date"]), (0, 1))
        self.assertEqual((c["observed"], c["met"], c["open_starts"]), (0, 0, 2))

    def test_arrival_after_release_and_matched_second_chance(self):
        a, b = Census(), Census()
        for world in (a, b):
            for s in ("owner 2026-08-01 9 10 Main MidfielderRight false false",
                      "tenure 9 0 2026-08-01 2026-08-05 free",
                      "tenure 9 10 2026-08-06 2027-06-30 automatic",
                      "field 2026-08-07 9 10 false false 0"):
                world.record(s.split())
            for day in range(7, 14):
                world.record(f"main_game 2026-08-{day:02d} 10 5 true".split())
        b.record("field 2026-08-08 9 10 false true 90".split())
        b.record("field 2026-08-09 9 10 false true 90".split())
        for world, apps in ((a, 1), (b, 3)):
            world.record(("campaign 2026 10 9 2026-08-06 2027-06-30 false automatic "
                          f"2026-08-07 2026-08-13 complete 7 7 {apps} 0 0").split())
        rows = {r["group"]: r for r in compare(a, b, {}) if r["position"] == "out"}
        self.assertEqual(rows["arrivals"]["before"]["isolated"], 1)
        self.assertEqual(rows["arrivals"]["after"]["later_start"], 1)
        self.assertEqual(rows["fixed_first_sub"]["people"], 1)
        self.assertEqual(rows["fixed_first_sub"]["outcomes"]["sustained"]["gains"], 1)

    def test_matched_players_and_distinct_spells(self):
        baseline, candidate = Census(), Census()
        for world in (baseline, candidate):
            for row in [
                "owner 2026-08-01 8 10 U20 Goalkeeper true false None",
                "owner 2026-08-02 8 10 U20 Goalkeeper true false None",
                "owner 2026-08-01 9 10 U20 MidfielderRight true false None",
                "club 2026-08-01 10 it 776",
                "club 2026-08-01 20 be 123",
                "registration 2026-08-07 8 10 20 123 Some(1) 3 0 30000 0 Some(0) false None",
                "delivery 2026-08-07 2026-11-30 8 10 20 3 played 6 1 1 1 90 2 2 Some(true)",
                "registration 2027-01-03 8 10 20 123 Some(2) 4 0 30000 3000 None false None",
                "delivery 2027-01-03 2027-05-01 8 10 20 4 played 8 1 1 1 90 1 1 Some(false)",
            ]:
                world.record(row.split())
        candidate.record("registration 2027-01-03 9 10 20 123 Some(3) 2 0 10000 0 None false None".split())
        candidate.record("delivery 2027-01-03 2027-05-01 9 10 20 2 played 10 4 4 0 180 1 1 Some(true)".split())
        result = {(r["group"], r["position"]): r for r in compare(baseline, candidate, {"8": "791"})}
        keepers = result["blocked_fixed", "GK"]["after"]
        self.assertEqual((keepers["people"], keepers["search"]), (1, 0))
        self.assertEqual((keepers["loan_sustained"], keepers["short_met"]), (0, 1))
        self.assertEqual((keepers["third_used"], keepers["retained_annual"]), (2, 60000))
        self.assertEqual((keepers["fee_waived"], keepers["supported"]), (1, 1))
        wide = result["blocked_fixed", "out"]
        self.assertEqual(wide["after"]["unknown_passport_used"], 1)
        self.assertEqual(wide["delta"]["loan_sustained"]["gains"], 1)

    def feed(self, series):
        trace = Trace(8)
        for line in series.strip().splitlines():
            trace.record(line.split())
        return trace

    def test_arrival_without_a_search_and_zero_minute_start_to_the_season(self):
        trace = self.feed("""
            campaign 2026 10 8 02 09 false manual 01 08 partial 4 2 1 0 1
            main_game 02 10 cup true
            field 02 8 10 false false 0
            main_game 03 10 league true
            chance 03 8 10 10 11 false false league Injured
            main_game 04 10 league true
            chance 04 8 10 10 11 true true league Eligible
            programme 05 8 10 11 U20 Some(true) manual
            guest 06 8 10 12 U18 32
        """)
        (label, record), = trace.reports()
        self.assertEqual(label, ("2026", "10", "02", "manual", "partial"))
        self.assertEqual((record["debut"], record["first"], record["minutes"]), ("02", "02", 0))
        self.assertTrue(record["isolated"])
        self.assertEqual((record["eligible"], record["omissions"], record["unused_bench"]), (1, 1, 1))
        self.assertFalse(trace.routes)
        self.assertEqual([f[0] for f in trace.decisions][-2:], ["programme", "guest"])
        trace.record("main_game 08 10 league false".split())
        self.assertFalse(next(trace.reports())[1]["isolated"])

    def test_one_u18_fixture_has_independent_readers_and_no_senior_credit(self):
        trace = self.feed("""
            standout 2026-10-04 8 10 u18_7 paper 19 true
            standout 2026-10-05 8 10 u18_7 staff 2026-10-02 4 ReviewChoice
            standout 2026-10-05 8 10 u18_7 scouting 20 Attack
            standout 2026-10-05 8 10 u18_7 scouting 20 Attack
            snapshot 2026-10-05 8 10 U20 0 0
            enquiry 2026-10-06 8 10 20 Foreign 42 MidfielderRight Attack 2027-06-01 0 asked
            reply 2026-10-07 8 10 20 Unassessed booked
            visit 2026-10-10 8 10 20 52 true
            visit 2026-10-10 8 10 22 58 true
        """)
        (key, result), = trace.standout_reports()
        self.assertEqual(key, ("10", "u18_7"))
        self.assertEqual([r[1] for r in result["reviews"]], ["paper", "scouting", "staff"])
        self.assertEqual(result["public_peak"], 0)
        self.assertEqual(result["subsequent_use"], [])
        self.assertEqual(result["later_visits"], [("20", ("2026-10-10", "52", "true"))])
        self.assertEqual(trace.routes["10", "20"].origins, {"Invitation", "Foreign"})

    def test_two_different_spells_and_a_revised_quote(self):
        trace = self.feed("""
            check 2026-08 8 10 20 Foreign Evaluated 3 4
            reply 01 8 10 20 NoRole role Goalkeeper 32 2
            package 02 8 10 20 776 100 900 Some(100) Some(0) 60 15
            package 03 8 10 20 776 100 900 Some(100) Some(0) 60 15
            package 04 8 10 20 776 0 900 Some(0) Some(0) 60 15
            visit 04 8 10 20 12 true
            talk 05 776 9 05 8 10 20 Foreign
            registration 06 8 10 20 776 Some(9) 1 0
            delivery 06 15 8 10 20 1 played 6 3 3 2 193
            registration 17 8 10 20 776 Some(32) 2 400
            delivery 17 27 8 10 20 2 unused 4 0 0 0 0
        """)
        e = trace.routes["10", "20"]
        self.assertEqual(e.origins, {"Invitation", "Foreign"})
        self.assertEqual(e.checks["Foreign", "Evaluated"], 4)
        self.assertEqual([q[0] for q in e.quotes], ["02", "04"])
        self.assertEqual((len(e.visits), len(e.negotiations)), (1, 1))
        self.assertEqual(e.spells["1"]["minutes"], 193)
        self.assertEqual(e.spells["2"]["status"], "unused")
