#!/usr/bin/env python3
"""Fetch CC0 PBR texture sets from Poly Haven into assets/textures/.

Each set gets three 1k maps, named <id>_diff.jpg, <id>_nor_gl.jpg and
<id>_arm.jpg (AO / roughness / metallic packed, which matches glTF's ORM
layout). Re-running skips files that already exist.

Usage: python3 tools/fetch_textures.py [--res 1k|2k]
"""
import argparse
import json
import pathlib
import sys
import urllib.request

SETS = {
    "asphalt_02": "road",
    "concrete_pavement": "sidewalk",
    "red_brick_03": "brick facade",
    "plastered_wall_02": "plaster facade",
}
MAPS = {"Diffuse": "diff", "nor_gl": "nor_gl", "arm": "arm"}
UA = {"User-Agent": "wollstonecraft-asset-fetch/0.1"}

def get(url):
    req = urllib.request.Request(url, headers=UA)
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.read()

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--res", default="1k")
    args = ap.parse_args()
    out = pathlib.Path(__file__).resolve().parent.parent / "assets" / "textures"
    out.mkdir(parents=True, exist_ok=True)
    for asset_id, use in SETS.items():
        files = json.loads(get(f"https://api.polyhaven.com/files/{asset_id}"))
        for key, suffix in MAPS.items():
            dest = out / f"{asset_id}_{suffix}.jpg"
            if dest.exists():
                continue
            url = files[key][args.res]["jpg"]["url"]
            print(f"  {asset_id:<20} {suffix:<7} ({use})")
            dest.write_bytes(get(url))
    (out / "CREDITS.txt").write_text(
        "Textures from Poly Haven (https://polyhaven.com), CC0 1.0.\n"
        + "".join(f"- {k}: https://polyhaven.com/a/{k}\n" for k in SETS)
    )
    print(f"textures ready in {out}")

if __name__ == "__main__":
    sys.exit(main())
