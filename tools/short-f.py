#!/usr/bin/env python3
"""Stops EB Garamond joining "fl" into one shape.

The font has a short-armed f that fits in front of an l, but no feature uses
it. This takes "fl" and "ffl" out of the standard ligatures and puts the short
f in their place. Run it on a fresh copy of the upright font; needs fontTools.

Usage: tools/short-f.py EBGaramond.ttf crates/fdict/fonts/EBGaramond.ttf
"""

import sys

from fontTools.ttLib import TTFont
from fontTools.ttLib.tables import otTables as ot

SHORT = {"f": "f.short", "f_f": "f_f.short"}


def lookup(kind, table):
    new = ot.Lookup()
    new.LookupType, new.LookupFlag, new.SubTable = kind, 0, [table]
    return new


def coverage(*glyphs):
    new = ot.Coverage()
    new.glyphs = list(glyphs)
    return new


font = TTFont(sys.argv[1], recalcTimestamp=False)
gsub = font["GSUB"].table
lookups = gsub.LookupList.Lookup
if any(getattr(t, "mapping", {}).get("f") == SHORT["f"] for l in lookups for t in l.SubTable):
    sys.exit("this font has been changed already")

liga = [r.Feature for r in gsub.FeatureList.FeatureRecord if r.FeatureTag == "liga"]
for i in {i for feature in liga for i in feature.LookupListIndex}:
    for table in lookups[i].SubTable:
        table = getattr(table, "ExtSubTable", table)
        if "f" in getattr(table, "ligatures", {}):
            table.ligatures["f"] = [x for x in table.ligatures["f"] if x.Component[-1] != "l"]

shorten = ot.SingleSubst()
shorten.mapping = SHORT
lookups.append(lookup(1, shorten))

before_l = ot.ChainContextSubst()
before_l.Format = 3
before_l.BacktrackCoverage = []
before_l.InputCoverage = [coverage(*sorted(SHORT, key=font.getGlyphID))]
before_l.LookAheadCoverage = [coverage("l")]
use = ot.SubstLookupRecord()
use.SequenceIndex, use.LookupListIndex = 0, len(lookups) - 1
before_l.SubstLookupRecord = [use]
lookups.append(lookup(6, before_l))

for feature in {id(f): f for f in liga}.values():
    feature.LookupListIndex.append(len(lookups) - 1)
font.save(sys.argv[2])
