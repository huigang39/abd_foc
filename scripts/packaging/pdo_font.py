"""Recreate the small, self-contained seven-segment display used by the PDO tiles."""
from pathlib import Path
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

# Drawing coordinates in a 1000-unit em. A..G follow the usual segment order.
PATTERNS = dict(zip("0123456789", (
    "abcdef", "bc", "abdeg", "abcdg", "bcfg", "acdfg", "acdefg", "abc", "abcdefg", "abcdfg")))
PATTERNS.update({"-":"g", "A":"abcefg", "B":"cdefg", "C":"adef", "D":"bcdeg",
                 "E":"adefg", "F":"aefg", "x":"", ".":"", " ":""})
fb = FontBuilder(1000, isTTF=True)
glyphs, metrics, cmap = {}, {}, {}

def polygon(pen, points):
    pen.moveTo(points[0])
    for point in points[1:]:
        pen.lineTo(point)
    pen.closePath()

def segment(pen, x, y, horizontal):
    points = [(-140,0),(-111,30),(111,30),(140,0),(111,-30),(-111,-30)]
    polygon(pen, [(x+a,y+b) if horizontal else (x-b,y+a) for a,b in points])

for char, pattern in [("", ""), *PATTERNS.items()]:
    pen = TTGlyphPen(None)
    name = f"uni{ord(char):04X}" if char else ".notdef"
    if char:
        cmap[ord(char)] = name
    for key, x, y, flat in (("a",238,650,1), ("b",394,494,0), ("c",394,182,0),
                            ("d",238,26,1), ("e",82,182,0), ("f",82,494,0), ("g",238,338,1)):
        if key in pattern:
            segment(pen, x, y, flat)
    if char == ".":
        polygon(pen, [(51,0),(51,74),(125,74),(125,0)])
    if char == "x":
        polygon(pen, [(65,0),(145,0),(238,132),(331,0),(411,0),(278,185),
                      (411,370),(331,370),(238,238),(145,370),(65,370),(198,185)])
    glyph = pen.glyph()
    glyphs[name] = glyph
    metrics[name] = (176 if char == "." else 476, min((x for x,y in getattr(glyph,"coordinates",())),default=0))

fb.setupGlyphOrder(list(glyphs))
fb.setupCharacterMap(cmap)
fb.setupGlyf(glyphs)
fb.setupHorizontalMetrics(metrics)
fb.setupHorizontalHeader(ascent=838,descent=-162)
fb.setupNameTable(dict(familyName="ABD LCD",styleName="Regular",fullName="ABD LCD Regular",
                       uniqueFontIdentifier="ABD-LCD-Regular-1",psName="ABDLCD-Regular"))
fb.setupOS2(sTypoAscender=838,sTypoDescender=-162,usWinAscent=838,usWinDescent=162)
fb.setupPost()
fb.font["head"].created = fb.font["head"].modified = 3800000000
fb.font.recalcTimestamp = False
fb.save(Path(__file__).resolve().parents[2] / "assets/fonts/ABD-LCD.ttf")
