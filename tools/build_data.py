#!/usr/bin/env python3
"""Build data/geo.bin from Natural Earth 50m admin-0 GeoJSON.

Usage: python3 -I tools/build_data.py data/raw/ne_50m_admin_0_countries.geojson data/countries.tsv data/geo.bin

Every Natural Earth feature is assigned to a quiz country (territories fill
with their owner). Features with no owner in the quiz list are dropped.

geo.bin layout (little endian):
  "GEO1", u16 country count, then per country (same order as countries.tsv):
    3 bytes code, f32 label lon, f32 label lat, u16 polygon count,
    per polygon: u16 ring count, per ring: u32 point count, f32 lon/lat pairs
"""
import json
import struct
import sys

# Sovereign code -> quiz country code.
SOVEREIGN = {
    "US1": "USA", "GB1": "GBR", "FR1": "FRA", "NL1": "NLD", "DN1": "DNK",
    "NZ1": "NZL", "CH1": "CHN", "AU1": "AUS", "FI1": "FIN", "IS1": "ISR",
    "KA1": "KAZ", "CU1": "CUB",
}
# Features that are not in the quiz list and need an explicit owner.
OVERRIDE = {
    "SOL": "SOM",  # Somaliland
    "CYN": "CYP",  # Northern Cyprus
    "SAH": "MAR",  # Western Sahara
    "KAS": "IND",  # Siachen Glacier
}
DROP = {"ATA"}  # Antarctica


def main():
    src, tsv, out = sys.argv[1:4]
    codes = []
    with open(tsv, encoding="utf-8") as f:
        for line in f:
            if line.strip():
                codes.append(line.split("\t")[0])
    assert len(codes) == len(set(codes)), "duplicate codes"
    quiz = set(codes)

    polys = {c: [] for c in codes}
    labels = {}
    with open(src, encoding="utf-8") as f:
        features = json.load(f)["features"]
    for feat in features:
        p = feat["properties"]
        a3 = p["ADM0_A3"]
        if a3 in DROP:
            continue
        if a3 in quiz:
            owner = a3
            labels[a3] = (p["LABEL_X"], p["LABEL_Y"])
        elif a3 in OVERRIDE:
            owner = OVERRIDE[a3]
        elif p["SOV_A3"] in SOVEREIGN:
            owner = SOVEREIGN[p["SOV_A3"]]
        elif p["SOV_A3"] in quiz:
            owner = p["SOV_A3"]
        else:
            print(f"warning: dropping {a3} ({p['NAME']})", file=sys.stderr)
            continue
        g = feat["geometry"]
        if g["type"] == "Polygon":
            polys[owner].append(g["coordinates"])
        elif g["type"] == "MultiPolygon":
            polys[owner].extend(g["coordinates"])
        else:
            raise SystemExit(f"unexpected geometry {g['type']} for {a3}")

    missing = [c for c in codes if not polys[c] or c not in labels]
    if missing:
        raise SystemExit(f"no geometry for: {missing}")

    buf = bytearray(b"GEO1")
    buf += struct.pack("<H", len(codes))
    points = 0
    for c in codes:
        lx, ly = labels[c]
        buf += c.encode("ascii")
        buf += struct.pack("<ffH", lx, ly, len(polys[c]))
        for poly in polys[c]:
            buf += struct.pack("<H", len(poly))
            for ring in poly:
                buf += struct.pack("<I", len(ring))
                for pt in ring:
                    buf += struct.pack("<ff", pt[0], pt[1])
                points += len(ring)
    with open(out, "wb") as f:
        f.write(buf)
    print(f"{len(codes)} countries, {points} points, {len(buf)} bytes -> {out}")


if __name__ == "__main__":
    main()
