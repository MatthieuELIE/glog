import unittest
from unittest import mock

import budget
import report
import run


def measure(latencies_ms=(1.0,), timed_out=False, searches=(), panel=(), loading=()):
    return run.Measure(1.0, 1.0, list(latencies_ms), timed_out, 1.0, list(searches), list(panel), list(loading))


class StopSession(unittest.TestCase):
    def test_an_error_in_a_step_of_measure_still_stops_the_session_once(self):
        with (
            mock.patch.object(run.session, "start", return_value=("process", 0)),
            mock.patch.object(run.session, "wait_frame", side_effect=OSError),
            mock.patch.object(run.session, "stop") as stop,
        ):
            with self.assertRaises(OSError):
                run.measure("repo", False)

        stop.assert_called_once_with("process", 0)


class DeadKeys(unittest.TestCase):
    def test_a_key_that_got_no_frame_fails_whatever_its_key_group_and_a_slow_key_does_not(self):
        slow = measure(latencies_ms=[500.0], searches=[("Enter", 900.0)], panel=[("J", 900.0)])
        self.assertEqual(budget.dead_keys(slow), [])

        failures = budget.dead_keys(measure(timed_out=True, searches=[("n", None)], panel=[("K", None)]))

        self.assertEqual(len(failures), 3)
        self.assertIn("key latency", failures[0])
        self.assertIn("search key n got no frame", failures[1])
        self.assertIn("panel key K got no frame", failures[2])


class FailuresOf(unittest.TestCase):
    def test_without_check_a_dead_key_fails(self):
        failures = budget.failures_of(measure(searches=[("n", None)]), False)

        self.assertEqual(len(failures), 1)
        self.assertIn("search key n got no frame", failures[0])

    def test_without_check_a_slow_key_does_not_fail(self):
        slow = measure(latencies_ms=[500.0], searches=[("Enter", 900.0)], panel=[("J", 900.0)])

        self.assertEqual(budget.failures_of(slow, False), [])

    def test_with_check_a_slow_key_fails_on_budget(self):
        failures = budget.failures_of(measure(latencies_ms=[500.0]), True)

        self.assertEqual(failures, [f"p95 key latency over {budget.LATENCY_BUDGET_MS} ms"])

    def test_with_check_a_dead_key_fails_once(self):
        failures = budget.failures_of(measure(searches=[("n", None)]), True)

        self.assertEqual(len(failures), 1)
        self.assertIn("search key n got no frame", failures[0])

    def test_a_slow_key_while_the_panel_loads_fails_only_with_check(self):
        slow = measure(loading=[("Enter", 15.9), ("j", 44.0)])

        self.assertEqual(budget.failures_of(slow, False), [])
        self.assertEqual(budget.failures_of(slow, True), ["loading key j took 44.0 ms, over 16 ms"])

    def test_a_dead_key_while_the_panel_loads_fails_without_check(self):
        failures = budget.failures_of(measure(loading=[("j", None)]), False)

        self.assertEqual(len(failures), 1)
        self.assertIn("loading key j got no frame", failures[0])


class Report(unittest.TestCase):
    def test_the_keys_pressed_while_the_panel_loads_have_their_own_line(self):
        lines = report.report(measure(panel=[("j", 1.0)], loading=[("Enter", 2.0), ("j", 5.0)]))

        self.assertIn("panel keys    slowest 1.0 ms over 1 keys", lines)
        self.assertIn("loading keys  slowest 5.0 ms over 2 keys", lines)

    def test_a_dead_panel_key_is_named_on_a_line_of_its_group(self):
        lines = report.report(measure(panel=[("J", None)], loading=[("j", None)]))

        self.assertIn("panel keys    > 2000 ms on J", lines)
        self.assertIn("loading keys  > 2000 ms on j", lines)


if __name__ == "__main__":
    unittest.main()
