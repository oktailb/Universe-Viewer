#!/usr/bin/env python3
"""Update `v3/config/object_names.json` from an official IAU Catalog of Star Names file.

Supports either a local CSV/TSV/JSON export downloaded from https://exopla.net (or mirrors such
as cyschneck/iau-star-names or mirandadam/iau-starnames), or fetching directly via `--url`.

Examples:
  python3 v3/scripts/update_iau_csn.py --input ~/Downloads/IAU-CSN.csv
  python3 v3/scripts/update_iau_csn.py --url https://raw.githubusercontent.com/cyschneck/iau-star-names/main/iau_data.csv
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import pathlib
import re
import sys
import urllib.request
from typing import Any

DEFAULT_OUTPUT = pathlib.Path(__file__).resolve().parents[1] / "config" / "object_names.json"

NAME_KEYS = ("name", "proper name", "iau_name", "name/ascii", "ascii", "star name")
HIP_KEYS = ("hip", "hipparcos", "hip_id", "hip id")
DESIG_KEYS = ("designation", "bayer", "desig", "id")


def _norm_key(key: str) -> str:
    return re.sub(r"\s+", " ", key.strip().lower())


def _pick_field(row: dict[str, Any], candidates: tuple[str, ...]) -> str:
    lowered = {_norm_key(k): ("" if v is None else str(v).strip()) for k, v in row.items()}
    for cand in candidates:
        val = lowered.get(cand)
        if val:
            return val
    return ""


def _extract_hip(raw: str) -> str | None:
    if not raw or raw in {"-", "—", "N/A"}:
        return None
    m = re.search(r"(\d{1,6})", raw)
    return m.group(1) if m else None


def _parse_rows(text: str, ext: str) -> list[dict[str, Any]]:
    stripped = text.lstrip()
    if ext == ".json" or stripped.startswith("[") or stripped.startswith("{"):
        data = json.loads(text)
        if isinstance(data, dict):
            for key in ("stars", "data", "entries", "rows"):
                if isinstance(data.get(key), list):
                    return [r for r in data[key] if isinstance(r, dict)]
            raise ValueError("JSON root must be a list of objects or contain a stars/data list")
        if isinstance(data, list):
            return [r for r in data if isinstance(r, dict)]
        raise ValueError("Unsupported JSON structure")

    dialect_delim = "\t" if ext == ".tsv" or ("\t" in stripped.splitlines()[0] and "," not in stripped.splitlines()[0]) else ","
    reader = csv.DictReader(io.StringIO(text), delimiter=dialect_delim)
    return [dict(row) for row in reader]


def build_hip_map(rows: list[dict[str, Any]]) -> dict[str, str]:
    hip_map: dict[str, str] = {}
    for row in rows:
        name = _pick_field(row, NAME_KEYS)
        hip = _extract_hip(_pick_field(row, HIP_KEYS))
        if not name or not hip:
            continue
        desig = _pick_field(row, DESIG_KEYS)
        label = f"{name} ({desig})" if desig and desig not in {"-", "—"} and desig not in name else name
        hip_map[hip] = label
    return dict(sorted(hip_map.items(), key=lambda kv: int(kv[0])))


def main() -> int:
    parser = argparse.ArgumentParser(description="Update v3/config/object_names.json from IAU CSN")
    src = parser.add_mutually_exclusive_group(required=True)
    src.add_argument("--input", type=pathlib.Path, help="Local IAU CSN CSV/TSV/JSON file")
    src.add_argument("--url", help="HTTPS URL to an IAU CSN CSV/TSV/JSON export")
    parser.add_argument("--output", type=pathlib.Path, default=DEFAULT_OUTPUT, help="Target JSON path")
    parser.add_argument("--source-label", default="IAU Catalog of Star Names (WGSN)", help="Metadata source note")
    args = parser.parse_args()

    if args.input:
        text = args.input.read_text(encoding="utf-8")
        ext = args.input.suffix.lower()
    else:
        if not args.url.startswith("https://"):
            print("error: only https:// URLs are allowed", file=sys.stderr)
            return 2
        with urllib.request.urlopen(args.url, timeout=20) as resp:  # noqa: S310
            text = resp.read().decode("utf-8")
        ext = pathlib.Path(args.url.split("?", 1)[0]).suffix.lower()

    rows = _parse_rows(text, ext)
    hip_map = build_hip_map(rows)
    if not hip_map:
        print("error: no HIP + Name entries extracted from input", file=sys.stderr)
        return 1

    existing: dict[str, Any] = {}
    if args.output.exists():
        existing = json.loads(args.output.read_text(encoding="utf-8"))

    merged = {
        "version": 1,
        "source": args.source_label,
        "hip": hip_map,
        "messier": existing.get("messier", {}),
    }
    args.output.write_text(json.dumps(merged, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"Wrote {len(hip_map)} HIP entries and {len(merged['messier'])} Messier entries to {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
