import errno
import os
import subprocess
import sys
import unittest
from unittest import mock

import session

ALLOCATE_THEN_FREE = """
import mmap, time
block = mmap.mmap(-1, 200 * 1024 * 1024)
for _ in range(200):
    block.write(b"x" * 1024 * 1024)
block.close()
print("freed", flush=True)
time.sleep(60)
"""


class ReadOutput(unittest.TestCase):
    def test_read_output_reads_nothing_from_a_pseudo_terminal_closed_on_linux(self):
        with mock.patch.object(os, "read", side_effect=OSError(errno.EIO, "Input/output error")):
            self.assertEqual(session.read_output(0), b"")

    def test_read_output_raises_any_other_read_error(self):
        read_end, write_end = os.pipe()
        self.addCleanup(os.close, read_end)
        self.addCleanup(os.close, write_end)

        with self.assertRaises(OSError):
            session.read_output(write_end)


class Play(unittest.TestCase):
    def test_play_stops_at_the_first_key_that_got_no_frame(self):
        keys = [("j", b"j"), ("n", b"n"), ("k", b"k")]

        with mock.patch.object(session, "key_latency", side_effect=[0.001, None, 0.001]) as key_latency:
            timings = session.play(0, keys, 1)

        self.assertEqual(timings, [("j", 1.0), ("n", None)])
        self.assertEqual(key_latency.call_args_list, [mock.call(0, b"j", 1), mock.call(0, b"n", 1)])

    def test_play_pauses_after_each_key(self):
        keys = [("j", b"j"), ("k", b"k")]

        with (
            mock.patch.object(session, "key_latency", return_value=0.001),
            mock.patch.object(session.time, "sleep") as sleep,
        ):
            session.play(0, keys, 1, 0.005)

        self.assertEqual(sleep.call_args_list, [mock.call(0.005), mock.call(0.005)])


class Memory(unittest.TestCase):
    def test_memory_is_the_peak_of_the_process_not_its_current_size(self):
        process = subprocess.Popen([sys.executable, "-c", ALLOCATE_THEN_FREE], stdout=subprocess.PIPE, text=True)
        self.addCleanup(process.wait)
        self.addCleanup(process.kill)
        self.assertEqual(process.stdout.readline(), "freed\n")
        process.stdout.close()

        self.assertGreaterEqual(session.memory(process), 200)


if __name__ == "__main__":
    unittest.main()
