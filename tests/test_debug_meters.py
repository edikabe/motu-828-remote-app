import unittest

from scripts.debug_meters import compare, frames


class MeterTest(unittest.TestCase):
    def test_only_complete_meter_frames_count(self):
        frame = b"\x17\x70" + bytes(130)
        lines = [
            "RÉCEPTION BINAIRE (132 bytes): ".encode() + data.hex(" ").encode() + b"\n"
            for data in (frame[:-1], bytes(132), frame, frame + b"\x00")
        ]
        self.assertEqual(list(frames(lines)), [frame])

    def test_last_pair_distinguishes_a_constant_shift_from_a_transient(self):
        a = [bytes(132)]
        b = [bytes(130) + bytes([20, value]) for value in (0, 0, 90)]
        rows = list(compare(a, b))
        self.assertEqual([int(row.split()[0]) for row in rows], [80, 81, 90, 91, 92, 93, 130, 131])
        self.assertEqual(rows[-2].split()[-2:], ["+20", "?"])
        self.assertEqual(rows[-1].split()[-2:], ["90", "+0"])
        self.assertEqual(len(list(compare(a, b, show_all=True))), 132)
