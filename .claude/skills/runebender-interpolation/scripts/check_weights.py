"""Read-only checks for one linear 400/600/700 designspace; see references/verification.md."""

import argparse
import math
import plistlib
import sys
import xml.etree.ElementTree as ET
from dataclasses import dataclass
from pathlib import Path

from fontTools.pens.basePen import BasePen
from fontTools.ttLib import TTFont
from shapely.geometry import Polygon


WEIGHTS = range(400, 701, 10)
MASTERS = (400, 600, 700)
INSTANCES = (400, 500, 600, 700)
STEPS = 96


def require(condition, message):
    if not condition:
        raise ValueError(message)


def local_file(root, filename):
    path = (root / filename).resolve()
    require(path.is_relative_to(root.resolve()), "file outside input directory")
    return path


def plist(path):
    return plistlib.loads(path.read_bytes())


def location(record, axis):
    dimensions = record.findall("location/dimension")
    require(len(dimensions) == 1 and dimensions[0].get("name") == axis,
            "expected one explicit weight dimension")
    require(set(dimensions[0].attrib) == {"name", "xvalue"}, "unsupported location")
    return float(dimensions[0].attrib["xvalue"])


def sources(path):
    design = ET.parse(path).getroot()
    axes = design.findall("axes/axis")
    require(len(axes) == 1 and axes[0].get("tag") == "wght", "expected only wght")
    axis = axes[0]
    require(tuple(float(axis.get(k)) for k in ("minimum", "default", "maximum")) ==
            (400, 400, 700), "unexpected wght range or default")
    require(not axis.findall("map") and not design.findall("axes/mappings") and
            not design.findall("rules/rule") and not design.findall("lib/dict/key"),
            "mapping, substitutions or custom designspace data: inspect manually")
    records = design.findall("sources/source")
    weights = [location(record, axis.get("name")) for record in records]
    require(sorted(weights) == list(MASTERS), "need three full sources at 400/600/700")
    instances = [location(item, axis.get("name")) for item in design.findall("instances/instance")]
    require(sorted(instances) == list(INSTANCES), "expected instances at 400/500/600/700")
    result = {}
    for weight, record in zip(weights, records):
        require(not record.get("layer") and not record.findall("mute"), "sparse or muted source")
        root = local_file(path.parent, record.attrib["filename"])
        require(root not in [entry[0].parent for entry in result.values()], "duplicate UFO")
        info = plist(local_file(root, "fontinfo.plist"))
        layers = dict(plist(local_file(root, "layercontents.plist")))
        folder = local_file(root, layers["public.default"])
        contents = plist(local_file(folder, "contents.plist"))
        require(contents and all(local_file(folder, name).is_file() for name in contents.values()),
                f"{weight:g}: missing GLIF files")
        result[weight] = (folder, contents, info["unitsPerEm"])
    folders = [result[w] for w in MASTERS]
    require(all(contents.keys() == folders[0][1].keys() and upm == folders[0][2]
                for _, contents, upm in folders), "different glyph sets or UPM")
    return folders


@dataclass
class Glyph:
    points: list
    types: list
    advance: float
    codes: tuple


def read_glyph(source, name):
    folder, contents, _ = source
    xml = ET.parse(local_file(folder, contents[name])).getroot()
    require(xml.get("name") == name, "contents.plist and GLIF name differ")
    require(not xml.findall("outline/component"), "components need separate checks")
    points, types = [], []
    for contour in xml.findall("outline/contour"):
        points.append([complex(float(p.get("x")), float(p.get("y"))) for p in contour])
        types.append([(p.get("type"), p.get("smooth") == "yes") for p in contour])
    advance = float(xml.find("advance").get("width"))
    codes = tuple(sorted(int(value.get("hex"), 16) for value in xml.findall("unicode")))
    require(points and math.isfinite(advance) and all(math.isfinite(abs(p)) for c in points for p in c),
            "empty outline or invalid number")
    return Glyph(points, types, advance, codes)


def compatible(glyphs):
    reference = glyphs[0]
    for weight, glyph in zip(MASTERS[1:], glyphs[1:]):
        require(glyph.codes == reference.codes, f"{weight}: Unicode differs")
        require(glyph.types == reference.types, f"{weight}: contour, segment or smooth flags differ")
        for number, (original, current) in enumerate(zip(reference.points, glyph.points)):
            def travel(rotation):
                return sum(abs(a - b) ** 2 for a, b in zip(original, rotation))
            for index in range(1, len(current)):
                signature = glyph.types[number]
                if signature[index:] + signature[:index] == signature:
                    require(travel(current[index:] + current[:index]) + 1e-6 >= travel(current),
                            f"{weight}: inspect start of contour {number} (rotation {index})")


def interpolate(glyphs, weight):
    index = int(weight > 600)
    a, b = glyphs[index:index + 2]
    fraction = (weight - MASTERS[index]) / (MASTERS[index + 1] - MASTERS[index])
    points = [[x + fraction * (y - x) for x, y in zip(left, right)]
              for left, right in zip(a.points, b.points)]
    return Glyph(points, a.types, a.advance + fraction * (b.advance - a.advance), a.codes)


def xy(p):
    return p.real, p.imag


def curve(start, *rest):
    if len(rest) == 1:
        return [xy(start), xy(rest[0])]
    result = [xy(start)]
    for i in range(1, STEPS + 1):
        t = i / STEPS
        u = 1 - t
        if len(rest) == 2:
            value = u*u*start + 2*u*t*rest[0] + t*t*rest[1]
        else:
            value = u**3*start + 3*u*u*t*rest[0] + 3*u*t*t*rest[1] + t**3*rest[2]
        result.append(xy(value))
    return result


def segments(glyph):
    paths, angles = [], {}
    for number, (points, types) in enumerate(zip(glyph.points, glyph.types)):
        on = [i for i, (kind, _) in enumerate(types) if kind]
        require(len(on) >= 2 and on[0] == 0, "expected closed contour starting on-curve")
        path = {}
        for start, stop in zip(on, on[1:] + [len(points)]):
            kind = types[stop % len(points)][0]
            require((kind, stop - start) in {("line", 1), ("curve", 3)},
                    f"contour {number}, point {start}: expected line or cubic")
            require(kind != "line" or points[start] != points[stop % len(points)],
                    f"contour {number}, point {start}: null line")
            path[start] = curve(*points[start:stop], points[stop % len(points)])
            if types[start][1]:
                before = points[start] - points[start - 1]
                after = points[(start + 1) % len(points)] - points[start]
                require(before and after, "zero tangent")
                ratio = after / before
                angles[number, start] = abs(math.degrees(math.atan2(ratio.imag, ratio.real)))
        paths.append(path)
    return paths, angles


def region(contours):
    polygons = [Polygon(points) for points in contours]
    require(polygons and all(p.is_valid and p.area > 0 for p in polygons),
            "empty, degenerate or self-intersecting contour")
    directions = [p.exterior.is_ccw for p in polygons]
    parents = []
    for i, p in enumerate(polygons):
        containers = []
        for j, q in enumerate(polygons):
            if i == j:
                continue
            require(p.boundary.disjoint(q.boundary), f"contours {i}/{j} touch or intersect")
            if q.contains(p):
                containers.append(j)
        parent = min(containers, key=lambda j: polygons[j].area, default=None)
        require(parent is None or directions[parent] != directions[i], f"counter winding {i}")
        parents.append(parent)
    filled = Polygon()
    for polygon in polygons:
        filled = filled.symmetric_difference(polygon)
    return filled, (directions, parents)


class ExportPen(BasePen):
    def __init__(self, glyph_set):
        super().__init__(glyph_set)
        self.paths = []

    def _moveTo(self, pt):
        self.paths.append([pt])

    def _lineTo(self, pt):
        self.paths[-1].append(pt)

    def _curveToOne(self, *points):
        path = self.paths[-1]
        path.extend(curve(complex(*path[-1]), *(complex(*p) for p in points))[1:])

    _qCurveToOne = _curveToOne

    def _endPath(self):
        raise ValueError("open contour in export")


def check_export(font, upm):
    require(font["head"].unitsPerEm == upm, "export UPM differs")
    axes = font["fvar"].axes
    require([(a.axisTag, a.minValue, a.defaultValue, a.maxValue) for a in axes] ==
            [("wght", 400, 400, 700)], "wrong export axes")
    require(sorted(i.coordinates["wght"] for i in font["fvar"].instances) ==
            list(INSTANCES), "wrong named instance weights")
    require("avar" not in font, "inspect mapped export manually")


def compiled(font, name, weight, source):
    cmap = font.getBestCmap()
    require(source.codes and all(cmap.get(code) == name for code in source.codes),
            "export cmap mismatch or missing named glyph")
    glyph_set = font.getGlyphSet(location={"wght": weight})
    glyph = glyph_set[name]
    require(abs(glyph.width - source.advance) <= 0.51, "export advance differs by >0.51")
    pen = ExportPen(glyph_set)
    glyph.draw(pen)
    return region(pen.paths)


def audit(glyphs, name, font=None, profile=False):
    compatible(glyphs)
    if profile:
        from symbol_sections import check_locks, measure
        check_locks(name, glyphs)
    previous = {}
    for weight in WEIGHTS:
        try:
            source = interpolate(glyphs, weight)
            paths, angles = segments(source)
            if weight == 400:
                baseline = angles
            increase = max((angle - baseline[p] for p, angle in angles.items()), default=0)
            for point, angle in angles.items():
                # Reproduce the pilot's comparison of millidegrees, but report unrounded excess.
                require(round(angle * 1000) <= round(baseline[point] * 1000) + 10,
                        f"inspect smooth join {point}: {angle:.6f}° vs {baseline[point]:.6f}°")
            shape, structure = region([[pt for segment in path.values() for pt in segment[:-1]]
                                       for path in paths])
            layers = {"source": (shape, structure)}
            if font is not None:
                exported, topology = compiled(font, name, weight, source)
                require(len(topology[0]) == len(paths) and
                        topology[1].count(None) == structure[1].count(None), "export topology differs")
                layers["export"] = (exported, topology)
            for kind, (area, signature) in layers.items():
                if kind in previous:
                    last_area, last_signature = previous[kind]
                    require(signature == last_signature, f"{kind}: winding or nesting changed")
                    require(area.area > last_area, f"{kind}: ink area did not grow")
                previous[kind] = area.area, signature
            values = {"advance": source.advance, "area": shape.area,
                      "max_angle": max(angles.values(), default=0), "angle_increase": increase}
            if font is not None:
                values["export_area"] = exported.area
                values["boundary_delta"] = shape.boundary.simplify(0.01).hausdorff_distance(
                    exported.boundary.simplify(0.01))
                if profile and name == "refresh2":
                    require(exported.geoms[0].distance(exported.geoms[1]) > 20, "export arrow gap")
                if profile and name == "moon":
                    require(exported.interiors[0].distance(exported.exterior) > 16, "export crescent")
            if profile:
                measurements = measure(name, shape, paths)
                for key, value in measurements.items():
                    require(value > 0, f"closed gap or empty section: {key}")
                    if weight > 400 and key.startswith("stroke"):
                        require(value > last[key], f"{key} did not grow")
                    if weight > 400 and key.startswith("mask"):
                        require(value >= last[key] - 1e-5, f"{key} narrowed")
                last = measurements
                values.update(measurements)
            yield weight, values
        except ValueError as error:
            raise ValueError(f"{name} {weight}: {error}") from error


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("designspace", type=Path)
    parser.add_argument("glyph", nargs="+")
    parser.add_argument("--variable", type=Path)
    parser.add_argument("--symbols", action="store_true", help="use pilot-specific sections and locks")
    parser.add_argument("--all-weights", action="store_true", help="print all 31 rows per glyph")
    args = parser.parse_args()
    masters = sources(args.designspace.resolve())
    upm = masters[0][2]
    require(not args.symbols or upm == 300, "symbol profile needs 300 UPM")
    font = TTFont(args.variable) if args.variable else None
    try:
        if font is not None:
            check_export(font, upm)
        print(f"3 sources, {len(masters[0][1])} glyph names, {upm} UPM; "
              f"variable={'checked separately' if font else 'NOT checked'}")
        for name in args.glyph:
            glyphs = [read_glyph(master, name) for master in masters]
            rows = list(audit(glyphs, name, font, args.symbols))
            for weight, values in rows:
                if args.all_weights or weight in INSTANCES:
                    print(name, weight, *(f"{k}={v:.3f}" for k, v in values.items()))
            peak_weight, peak = max(rows, key=lambda item: item[1]["angle_increase"])
            if peak["angle_increase"] > 0.01:
                print(f"REVIEW {name} {peak_weight}: unrounded angle increase "
                      f"{peak['angle_increase']:.6f}° exceeds 0.01°")
            if rows[0][1]["max_angle"] > 0.01:
                print(f"REVIEW {name}: existing smooth deviations in Regular")
            if font is not None:
                peak_weight, peak = max(rows, key=lambda item: item[1]["boundary_delta"])
                print(f"{name}: max boundary delta {peak['boundary_delta']:.3f} at {peak_weight}")
            print(name, f"{len(rows)} samples; inspect starts, local gaps, export deltas and raster manually")
    finally:
        if font is not None:
            font.close()


if __name__ == "__main__":
    try:
        main()
    except (OSError, KeyError, ValueError, ET.ParseError, AttributeError, TypeError) as error:
        sys.exit(f"STOP: {error}")
