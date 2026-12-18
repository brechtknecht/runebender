"""Independent geometric examples; no installed font, editor connection or disk writes."""

import unittest

from check_weights import Glyph, audit, compatible, interpolate, region, segments


def square(radius):
    return [complex(x * radius, y * radius) for x, y in ((1, 1), (-1, 1), (-1, -1), (1, -1))]


def frame(outer, inner):
    points = [square(outer), square(inner)[::-1]]
    return Glyph(points, [[("line", False)] * 4 for _ in points], 200, (0x41,))


class WeightChecks(unittest.TestCase):
    def setUp(self):
        self.masters = [frame(60, 48), frame(60, 42), frame(63, 42)]

    def test_two_growth_phases(self):
        rows = dict(audit(self.masters, "frame"))
        self.assertEqual(list(rows), list(range(400, 701, 10)))
        self.assertEqual(rows[500]["area"], 120**2 - 90**2)
        self.assertEqual(rows[650]["area"], 123**2 - 84**2)
        self.assertEqual(interpolate(self.masters, 500).points[0], square(60))
        self.assertEqual(interpolate(self.masters, 650).points[1], square(42)[::-1])

    def test_shifted_start_despite_same_count(self):
        points = self.masters[1].points[0]
        points.append(points.pop(0))
        with self.assertRaisesRegex(ValueError, "rotation"):
            compatible(self.masters)

    def test_segment_change(self):
        self.masters[2].types[0][2] = ("curve", True)
        with self.assertRaisesRegex(ValueError, "segment"):
            compatible(self.masters)

    def test_null_closing_line(self):
        glyph = self.masters[0]
        glyph.points[0][-1] = glyph.points[0][0]
        with self.assertRaisesRegex(ValueError, "null line"):
            segments(glyph)

    def test_wrong_winding_and_crossing(self):
        with self.assertRaisesRegex(ValueError, "winding"):
            region([[(0, 0), (8, 0), (8, 8), (0, 8)], [(1, 1), (2, 1), (2, 2), (1, 2)]])
        with self.assertRaisesRegex(ValueError, "self-intersecting"):
            region([[(0, 0), (4, 4), (0, 4), (4, 0)]])

    def test_no_weight_growth(self):
        with self.assertRaisesRegex(ValueError, "410: source: ink area"):
            list(audit([self.masters[0]] * 3, "unchanged"))

    def test_collision_only_at_intermediate_weights(self):
        # The two filled squares exchange positions horizontally between masters.
        masters = []
        for distance, radius in ((-25, 5), (25, 8), (30, 10)):
            points = [[p + offset for p in square(radius)] for offset in (distance, -distance)]
            masters.append(Glyph(points, [[("line", False)] * 4] * 2, 200, (0x42,)))
        with self.assertRaisesRegex(ValueError, "intersect"):
            list(audit(masters, "crossing"))


if __name__ == "__main__":
    unittest.main()
