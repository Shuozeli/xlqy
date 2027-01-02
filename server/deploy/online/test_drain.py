import tempfile
import unittest as u
from pathlib import Path
from unittest.mock import patch

import drain as d


class TestGuard(u.TestCase):
    normal = "server stopping: saving every session before the restart\nserver stopping: every session saved"

    def test_log(self):
        d.saved(self.normal)
        for v in (
            "",
            self.normal.splitlines()[0],
            self.normal + " after forcing",
            self.normal + "\nERROR disk",
            self.normal + "\npanicked",
            self.normal + "\nstill unsaved",
        ):
            with self.subTest(v=v), self.assertRaises(SystemExit):
                d.saved(v)

    def test_short_sleep(self):
        clock = [1]

        def sleep(sec):
            clock[0] += min(1, sec)

        self.assertEqual(d.observe(lambda: 2, lambda: clock[0], sleep), (2, 1, 121))

    def test_restart_or_reconnect(self):
        for seq in ([1, 2], [1] * 39 + [3]):
            with self.assertRaises(SystemExit):
                d.observe(lambda seq=seq: seq.pop(0), wait=lambda _: None)

    def test_no_premature_stop(self):
        with patch("drain.time.time", return_value=500), patch("drain.ready") as m:
            for at in [0, 501, 410, None]:
                with self.assertRaises(SystemExit):
                    d.drain("v", 100, at)
            m.assert_not_called()

    def test_release_only_after_two_save_checks(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(d, "STAMP", Path(tmp) / "stamp"),
            patch("drain.ready", return_value={"MainPID": "10"}),
            patch("drain.time.time", return_value=500),
            patch("drain.time.monotonic", return_value=200),
            patch("drain.output") as command,
            patch("drain.journal") as journal,
            patch("drain.quiet", return_value=("b", "3")),
            patch("drain.observe", return_value=(("b", "3"), 2, 122)) as observe,
        ):
            with self.assertRaises(SystemExit):
                d.verify("old", 7003)
            journal.side_effect = [SystemExit("failed save")]
            with self.assertRaises(SystemExit):
                d.drain("old", 7003, 500)
            observe.assert_not_called()
            self.assertFalse(d.STAMP.exists())
            journal.side_effect = [None, SystemExit("late write error")]
            with self.assertRaises(SystemExit):
                d.drain("old", 7003, 500)
            self.assertFalse(d.STAMP.exists())
            journal.side_effect = [None, None]
            d.drain("old", 7003, 500)
            command.assert_called_with("systemctl", "stop", d.UNIT)
            d.verify("old", 7003)

    def test_receipt(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(d, "STAMP", Path(tmp) / "stamp"),
            patch("drain.quiet", return_value=("b", "3")),
            patch("drain.time.monotonic", return_value=200),
        ):
            d.STAMP.write_text("b 3 2 122 old 7003")
            d.verify("old", 7003)
            for bad in [
                "b 3 2 121.99 old 7003",
                "b 3 2 201 old 7003",
                "b 3 2 122 other 7003",
                "b 4 2 122 old 7003",
                "x 3 2 122 old 7003",
                "b 3 2 122 old 123",
            ]:
                d.STAMP.write_text(bad)
                with self.assertRaises(SystemExit):
                    d.verify("old", 7003)

    def test_quiet(self):
        base = {
            "ActiveState": "inactive",
            "Result": "success",
            "MainPID": "0",
            "ExecMainStatus": "0",
            "InactiveEnterTimestampMonotonic": "500",
        }
        with (
            patch("drain.expected"),
            patch("drain.state") as st,
            patch("drain.sockets") as sock,
        ):
            for k, v in [
                ("ActiveState", "active"),
                ("MainPID", "43"),
                ("ExecMainStatus", "1"),
                ("Result", "timeout"),
                ("InactiveEnterTimestampMonotonic", "0"),
            ]:
                st.return_value = {**base, k: v}
                sock.return_value = []
                with self.assertRaises(SystemExit):
                    d.quiet("old", 7003)
            st.return_value = base
            for results in [([1], []), ([], [1])]:
                sock.side_effect = results
                with self.assertRaises(SystemExit):
                    d.quiet("old", 7003)


if __name__ == "__main__":
    u.main()
