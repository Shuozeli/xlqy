import sys
import tempfile
import unittest
from datetime import date
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from player_dashboard import activity, collect
from player_dashboard.__main__ import main
from player_dashboard.activity import Event, build_sessions, parse_line, ts_ms
from player_dashboard.render import render_page
from player_dashboard.store import Character, Store


def log(ts: str, message: str, target: str = "xlqy3_server::ws") -> str:
    return f"{ts}Z  INFO {target}: {message}"


def ev(ts: str, kind: str, character: str = "", account: str = "", detail: str = "") -> Event:
    return Event(ts_ms(ts), kind, character, account, detail)


class ParseLineTests(unittest.TestCase):
    def test_enter_line_with_colour_codes_and_journal_prefix(self):
        # Arrange
        line = ("2026-12-07T04:39:06+00:00 host server[1]: \x1b[2m2026-12-07T04:39:06.908218Z\x1b[0m "
                "\x1b[32m INFO\x1b[0m \x1b[2mxlqy3_server::ws\x1b[0m\x1b[2m:\x1b[0m [ws] '甲侠客' in '杭州城'")
        # Act
        event = parse_line(line)
        # Assert
        self.assertEqual(event, Event(ts_ms("2026-12-07T04:39:06.908218"), "enter", "甲侠客", "", "杭州城"))

    def test_wrong_password_refusal_keeps_reason_and_account(self):
        # Arrange
        line = log("2026-12-07T04:43:58.040472", "login refused: wrong password account=acct-a", "xlqy3_server::session")
        # Act
        event = parse_line(line)
        # Assert
        self.assertEqual((event.kind, event.detail, event.account), ("refused", "login refused: wrong password", "acct-a"))

    def test_outdated_client_refusal_drops_the_version_field(self):
        # Arrange
        line = log("2026-12-07T04:43:58", "login refused: outdated client version=0.8.1", "xlqy3_server::session")
        # Act
        event = parse_line(line)
        # Assert
        self.assertEqual((event.kind, event.detail, event.account), ("refused", "login refused: outdated client", ""))

    def test_unrelated_lines_are_ignored(self):
        # Arrange
        lines = [log("2026-12-07T04:43:58", "[ws] new connection"),
                 log("2026-12-07T04:43:58", 'owner held its state too long owner=world what="tick" held_ms=61', "engine_host"),
                 "-- cursor: s=abc"]
        # Act
        events = [parse_line(line) for line in lines]
        # Assert
        self.assertEqual(events, [None, None, None])


class SessionTests(unittest.TestCase):
    def test_session_runs_from_enter_to_save_and_keeps_map_changes(self):
        # Arrange
        events = [ev("2026-12-07T10:00:00", "enter", "甲", detail="杭州城"),
                  ev("2026-12-07T10:05:00", "enter", "甲", detail="天台山"),
                  ev("2026-12-07T10:20:00", "save", "甲")]
        # Act
        sessions = build_sessions(events, {"甲": "acct-a"})
        # Assert
        self.assertEqual(len(sessions), 1)
        self.assertEqual(sessions[0].maps, ["杭州城", "天台山"])
        self.assertEqual(sessions[0].end_ms - sessions[0].start_ms, 20 * 60_000)
        self.assertEqual((sessions[0].account, sessions[0].end_reason), ("acct-a", "save"))

    def test_server_start_ends_open_sessions_at_the_last_logged_event(self):
        # Arrange
        events = [ev("2026-12-07T10:00:00", "enter", "甲", detail="杭州城"),
                  ev("2026-12-07T10:30:00", "enter", "乙", detail="杭州城"),
                  ev("2026-12-07T12:00:00", "server_start")]
        # Act
        sessions = build_sessions(events, {})
        # Assert
        self.assertEqual([s.end_ms for s in sessions], [ts_ms("2026-12-07T10:30:00")] * 2)
        self.assertEqual({s.end_reason for s in sessions}, {"server"})

    def test_entering_with_another_character_of_the_account_ends_the_first(self):
        # Arrange
        events = [ev("2026-12-07T10:00:00", "enter", "甲", detail="杭州城"),
                  ev("2026-12-07T10:10:00", "enter", "甲二", detail="杭州城")]
        # Act
        sessions = build_sessions(events, {"甲": "acct-a", "甲二": "acct-a"})
        # Assert
        self.assertEqual((sessions[0].end_ms, sessions[0].end_reason), (ts_ms("2026-12-07T10:10:00"), "switch"))
        self.assertIsNone(sessions[1].end_ms)

    def test_session_without_a_closing_line_is_still_online(self):
        # Arrange
        events = [ev("2026-12-07T10:00:00", "enter", "甲", detail="杭州城")]
        now = ts_ms("2026-12-07T10:45:00")
        # Act
        session = build_sessions(events, {})[0]
        # Assert
        self.assertIsNone(session.end_ms)
        self.assertEqual(session.end_or(now) - session.start_ms, 45 * 60_000)

    def test_resume_line_links_the_account_to_the_next_character(self):
        # Arrange
        events = [ev("2026-12-07T10:00:00.100", "resume", account="acct-b"),
                  ev("2026-12-07T10:00:00.300", "enter", "乙", detail="杭州城")]
        # Act
        accounts = activity.infer_accounts(events, {})
        # Assert
        self.assertEqual(accounts, {"乙": "acct-b"})


class FigureTests(unittest.TestCase):
    def test_session_across_local_midnight_counts_on_both_days(self):
        # Arrange: 23:50 → 00:20 Beijing time
        sessions = build_sessions([ev("2026-12-07T15:50:00", "enter", "甲", detail="杭州城"),
                                   ev("2026-12-07T16:20:00", "save", "甲")], {"甲": "acct-a"})
        days = [date(2026, 12, 7), date(2026, 12, 8)]
        # Act
        figures = activity.daily(sessions, days, 8, ts_ms("2026-12-08T00:00:00"))
        # Assert
        self.assertEqual([d.accounts for d in figures], [{"acct-a"}, {"acct-a"}])
        self.assertEqual([d.play_ms for d in figures], [10 * 60_000, 20 * 60_000])
        self.assertEqual([d.new_characters for d in figures], [["甲"], []])

    def test_peak_counts_overlapping_sessions(self):
        # Arrange
        sessions = build_sessions([ev("2026-12-07T10:00:00", "enter", "甲", detail="m"),
                                   ev("2026-12-07T10:05:00", "enter", "乙", detail="m"),
                                   ev("2026-12-07T10:10:00", "save", "甲"),
                                   ev("2026-12-07T10:10:00", "enter", "丙", detail="m"),
                                   ev("2026-12-07T10:30:00", "save", "乙"),
                                   ev("2026-12-07T10:30:00", "save", "丙")], {})
        # Act
        best, at = activity.peak(sessions, ts_ms("2026-12-07T09:00:00"), ts_ms("2026-12-07T11:00:00"), 0)
        # Assert
        self.assertEqual((best, at), (2, ts_ms("2026-12-07T10:05:00")))


class RenderTests(unittest.TestCase):
    def test_player_supplied_names_are_escaped(self):
        # Arrange
        hostile = "<img src=x onerror=alert(1)>"
        events = [ev("2026-12-07T10:00:00", "enter", hostile, detail="<b>城</b>")]
        characters = [Character("acct\"<x>", hostile, False, 10, "Taoist", "Mortal", 60, None, "杭州城")]
        # Act
        page = render_page(events, characters, {}, ts_ms("2026-12-07T10:30:00"))
        # Assert
        self.assertNotIn(hostile, page)
        self.assertNotIn("<b>城</b>", page)
        self.assertIn("&lt;img src=x onerror=alert(1)&gt;", page)
        self.assertIn("Lv10 道士 未转", page)

    def test_render_command_writes_the_page_from_the_store(self):
        with tempfile.TemporaryDirectory() as directory:
            # Arrange
            root = Path(directory)
            store = Store(root / "history.sqlite3")
            store.add_events("live", [ev("2026-12-07T10:00:00", "enter", "甲", detail="杭州城")])
            store.close()
            # Act
            code = main(["render", "--db", str(root / "history.sqlite3"), "--out", str(root / "site")])
            # Assert
            self.assertEqual(code, 0)
            self.assertIn("玩家活跃", (root / "site" / "index.html").read_text(encoding="utf-8"))


class CollectTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.store = Store(Path(self.directory.name) / "history.sqlite3")

    def tearDown(self):
        self.store.close()
        self.directory.cleanup()

    def test_ingest_stores_each_event_once_and_resumes_from_the_cursor(self):
        # Arrange
        output = "\n".join([log("2026-12-07T10:00:00", "[ws] '甲' in '杭州城'"),
                            log("2026-12-07T10:20:00", "[ws] '甲' saved"), "-- cursor: s=1;i=2"])
        commands = []
        def run(remote):
            commands.append(" ".join(remote))
            return output
        collect.ingest(self.store, run, "live", "xlqy-server", 1, since="2026-12-07 00:00:00")
        # Act
        added = collect.ingest(self.store, run, "live", "xlqy-server", 2)
        # Assert
        self.assertEqual(added, 0)
        self.assertEqual(len(self.store.events()), 2)
        self.assertIn("'--after-cursor=s=1;i=2'", commands[1])
        self.assertEqual(self.store.cursor("live"), "s=1;i=2")

    def test_bounded_backfill_keeps_the_live_cursor(self):
        # Arrange
        self.store.set_cursor("live", "s=live", 1)
        def run(remote):
            return log("2026-12-01T10:00:00", "[ws] '甲' in '杭州城'") + "\n-- cursor: s=old\n"
        # Act
        collect.ingest(self.store, run, "live", "xlqy-server", 2, since="2026-12-01", until="2026-12-02")
        # Assert
        self.assertEqual(self.store.cursor("live"), "s=live")
        self.assertEqual(len(self.store.events()), 1)

    def test_first_live_run_needs_a_start_time(self):
        # Act / Assert
        with self.assertRaises(ValueError):
            collect.ingest(self.store, lambda remote: "", "live", "xlqy-server", 1)

    def test_snapshot_reads_characters_without_password_columns(self):
        # Arrange
        sent = []
        def run(remote):
            sent.append(" ".join(remote))
            if "count(*)" in sent[-1]:
                return '[{"accounts": 3}]'
            return ('[{"account": "acct-a", "name": "甲", "deleted": 0, "level": 120, "profession": "Buddhist",'
                    ' "asc_class": "Fourth", "online_secs": 3600, "saved_at_ms": 1765100000000, "map": "杭州城"}]')
        # Act
        count = collect.snapshot(self.store, run, "/srv/save.sqlite3", 5)
        # Assert
        self.assertEqual(count, 1)
        self.assertTrue(all("password" not in command for command in sent))
        self.assertTrue(all("-readonly" in command for command in sent))
        self.assertEqual(self.store.characters()[0].level, 120)
        self.assertEqual(self.store.meta("accounts_total"), "3")


if __name__ == "__main__":
    unittest.main()
