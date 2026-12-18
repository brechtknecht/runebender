"""Local sections for a specific contour order at 300 UPM, not a general stroke detector."""

from shapely.geometry import LineString, Polygon


# Each probe crosses just one stroke, away from junctions.
PROBES = {
    "refresh": ([56], [
        ((150, 150), (150, 220)), ((215, 110), (280, 110)), ((24, 64), (56, 96))]),
    "refresh2": ([40, 40], [
        ((135, 155), (135, 224)), ((40, 118), (100, 118)), ((20, 43), (51, 74))]),
    "return": ([41], [
        ((140, 40), (140, 110)), ((202, 134.5), (280, 134.5)), ((70, 123), (103, 90))]),
    "pound": ([66], [
        ((70, 140), (165, 140)), ((167, 78), (167, 133)), ((170, -12), (170, 42))]),
    "moon": ([30, 30], [
        ((5, 104.5), (85, 104.5)), ((149.5, -29), (149.5, 50)), ((105, 145.05), (170, 145.05))]),
    "users": ([12] * 4 + [26, 13, 13], [((99, 162), (99, 215))]),
    "user-group": ([12] * 6 + [26, 26, 13, 13], [((150.5, 151), (150.5, 200))]),
}


def check_locks(name, glyphs):
    if name not in PROBES or list(map(len, glyphs[0].points)) != PROBES[name][0]:
        raise ValueError(f"{name}: unsupported symbol or contour order")
    for index in {"moon": [0], "users": [0, 2, 5], "user-group": [0, 2, 4, 8]}.get(name, []):
        if glyphs[0].points[index] != glyphs[1].points[index]:
            raise ValueError(f"{name}: outer contour {index} moved before or at 600")
        if glyphs[1].points[index + 1] != glyphs[2].points[index + 1]:
            raise ValueError(f"{name}: inner contour {index + 1} moved after 600")


def measure(name, region, paths):
    def arc(contour, first=0, stop=None):
        # Half-open interval of the stored segment start indices, local to this contour.
        return LineString([point for index, segment in paths[contour].items()
                           if index >= first and (stop is None or index < stop) for point in segment])

    result = {}
    for index, probe in enumerate(PROBES[name][1], 1):
        section = region.intersection(LineString(probe))
        if section.geom_type != "LineString" or any(region.covers(point) for point in LineString(probe).boundary.geoms):
            raise ValueError(f"{name}: check section {index} against changed geometry")
        result[f"stroke{index}"] = section.length
    if name == "refresh":
        result["mask1"] = arc(0, 6, 26).distance(arc(0, 39, 48))
    elif name == "refresh2":
        for i in (0, 1):
            result[f"mask{i+1}"] = arc(i, 3, 12).distance(arc(1-i, 18, 38))
    elif name == "return":
        result["opening"] = arc(0, 8, 14).distance(arc(0, 23, 30))
        result["bend"] = arc(0, 14, 17).distance(arc(0, 20, 21))
    elif name == "pound":
        result["above"] = arc(0, 46, 54).distance(arc(0, 58, 66))
        result["below"] = arc(0, 40, 41).distance(arc(0, 46, 54))
    elif name == "moon":
        result["tips"] = arc(0, 9, 15).distance(arc(0, 24, 29))
        result["concavity"] = arc(0, 18, 21).distance(arc(0, 3, 6))
        result["white_area"] = Polygon(arc(1)).area
    elif name in ("users", "user-group"):
        rear = 4 if name == "users" else 6
        front = arc(len(paths) - 2)
        result["mask_top"] = arc(rear, 14, 17).distance(front)
        result["mask_bottom"] = arc(rear, 1, 4).distance(front)
        if name == "user-group":
            result["mask_top_right"] = arc(7, 0, 3).distance(front)
            result["mask_bottom_right"] = arc(7, 13, 16).distance(front)
    return result
