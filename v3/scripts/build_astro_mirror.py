#!/usr/bin/env python3
"""Standalone static astronomical catalog mirror builder for Universe Viewer V3.

Drop this script into the target web root (for example `/var/www/oktail.org/astro/`)
and run it directly with Python 3 (standard library only, no `pip install` needed).

Default run (`--profile light`):
  - Writes Apache `.htaccess` with CORS `*`, `Accept-Ranges: bytes`, and MIME types
  - Downloads & builds `object_names.json` (IAU Catalog of Star Names + Messier subset)
  - Downloads & builds `hipparcos/hipparcos_full.csv.gz` (full I/239/hip_main, 6 cols)
  - Writes `manifest.json` and a minimal `index.html` with scientific credits

Gaia DR3 streaming profiles (resumable, zero raw 649 GB storage needed):
  - `--profile gaia-bright` : G <= 12.0, plx > 0, plx/err >= 5  (64 gzipped shards)
  - `--profile gaia-mw`     : G <= 15.0, plx > 0, plx/err >= 5  (128 gzipped shards)
  - `--profile gaia-deep`   : G <= 17.5, plx > 0, plx/err >= 5  (256 gzipped shards)
  - `--profile gaia-ultra`  : G <= 19.0, plx > 0, plx/err >= 3  (512 gzipped shards)
  - `--profile gaia-full`   : G <= 21.0, plx > 0, plx/err >= 2  (512 gzipped shards)
  - `--profile gaia-all`    : all G,     plx > 0, no SNR cut    (1024 gzipped shards)

Examples:
  python3 build_astro_mirror.py
  python3 build_astro_mirror.py --dry-run
  python3 build_astro_mirror.py --profile gaia-bright --gaia-max-partitions 5
  python3 build_astro_mirror.py --profile gaia-bright --gaia-max-gb 120
"""

from __future__ import annotations

import argparse
import csv
import datetime as dt
import gzip
import html
import io
import json
import math
import os
import pathlib
import re
import struct
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from typing import Any

DEFAULT_BASE_URL = "https://oktail.org/astro"
USER_AGENT = "UniverseViewerMirrorBuilder/1.0 (+https://oktail.org/astro)"
SPEED_OF_LIGHT_KM_S = 299792.458
SDSS_SQL_URL = "https://skyserver.sdss.org/dr17/SkyServerWS/SearchTools/SqlSearch"
DATALAB_TAP_URL = "https://datalab.noirlab.edu/tap/sync"
DESI_BULK_MIRRORS = (
    "https://data.desi.lbl.gov/public/dr1/spectro/redux/iron/zcatalog/v1/",
    "https://webdav-hdfs.pic.es/data/public/DESI/DR1/spectro/redux/iron/zcatalog/v1/",
)
DESI_MAIN_FITS_FILES = (
    "zpix-main-bright.fits",
    "zpix-main-dark.fits",
)
GAIA_TAP_MIRRORS = (
    "https://gea.esac.esa.int/tap-server/tap/sync",
    "https://gaia.ari.uni-heidelberg.de/tap/sync",
    "https://gaia.aip.de/tap/sync",
)
OPENNGC_URLS = (
    "https://raw.githubusercontent.com/mattiaverga/OpenNGC/master/database_files/NGC.csv",
    "https://raw.githubusercontent.com/mattiaverga/OpenNGC/master/database_files/addendum.csv",
)
CONSTELLATION_LINES_URL = (
    "https://raw.githubusercontent.com/ofrohn/d3-celestial/master/data/constellations.lines.json"
)
CONSTELLATION_META_URL = (
    "https://raw.githubusercontent.com/ofrohn/d3-celestial/master/data/constellations.json"
)
EXTRA_STATE_FILE = ".mirror_state_extra.json"
DEFAULT_SLICE_LIMIT = 50_000

IAU_CSN_URLS = (
    "https://raw.githubusercontent.com/mirandadam/iau-starnames/master/catalog_data/IAU-CSN.json",
    "https://raw.githubusercontent.com/mirandadam/iau-starnames/master/catalog_data/IAU-CSN.csv",
    "https://raw.githubusercontent.com/cyschneck/iau-star-names/main/iau_data.csv",
    "https://raw.githubusercontent.com/cyschneck/iau-star-names/main/data/iau_data.csv",
    "https://raw.githubusercontent.com/cyschneck/iau-star-names/main/stars_with_data.csv",
)
IAU_CSN_GH_API = "https://api.github.com/repos/cyschneck/iau-star-names/git/trees/HEAD?recursive=1"

HIP_RAW_URLS = (
    "https://cdsarc.cds.unistra.fr/ftp/I/239/hip_main.dat",
    "http://cdsarc.cds.unistra.fr/ftp/I/239/hip_main.dat",
)

VIZIER_ASU_MIRRORS = (
    "https://vizier.idia.ac.za/viz-bin/asu-tsv",
    "https://vizier.iucaa.in/viz-bin/asu-tsv",
    "http://vizier.china-vo.org/viz-bin/asu-tsv",
    "http://vizier.nao.ac.jp/viz-bin/asu-tsv",
    "https://vizier.cfa.harvard.edu/viz-bin/asu-tsv",
)

GAIA_DR3_BASE_URL = "https://cdn.gea.esac.esa.int/Gaia/gdr3/gaia_source/"
GAIA_PARTITION_RE = re.compile(r"GaiaSource_\d+-\d+\.csv\.gz")

MESSIER_SEED: dict[str, str] = {
    "M1": "Crab Nebula",
    "M13": "Hercules Globular Cluster",
    "M31": "Andromeda Galaxy",
    "M33": "Triangulum Galaxy",
    "M42": "Orion Nebula",
    "M45": "Pleiades",
    "M51": "Whirlpool Galaxy",
    "M57": "Ring Nebula",
    "M64": "Black Eye Galaxy",
    "M81": "Bode's Galaxy",
    "M82": "Cigar Galaxy",
    "M87": "Virgo A",
    "M101": "Pinwheel Galaxy",
    "M104": "Sombrero Galaxy",
}

PROFILES: dict[str, dict[str, Any]] = {
    "light": {"with_gaia": False, "gaia_mag_max": 12.0, "gaia_plx_snr": 5.0, "gaia_buckets": 64},
    "gaia-bright": {"with_gaia": True, "gaia_mag_max": 12.0, "gaia_plx_snr": 5.0, "gaia_buckets": 64},
    "gaia-mw": {"with_gaia": True, "gaia_mag_max": 15.0, "gaia_plx_snr": 5.0, "gaia_buckets": 128},
    "gaia-deep": {"with_gaia": True, "gaia_mag_max": 17.5, "gaia_plx_snr": 5.0, "gaia_buckets": 256},
    "gaia-ultra": {"with_gaia": True, "gaia_mag_max": 19.0, "gaia_plx_snr": 3.0, "gaia_buckets": 512},
    "gaia-full": {"with_gaia": True, "gaia_mag_max": 21.0, "gaia_plx_snr": 2.0, "gaia_buckets": 512},
    "gaia-all": {"with_gaia": True, "gaia_mag_max": 99.0, "gaia_plx_snr": 0.0, "gaia_buckets": 1024},
}

HTACCESS_CONTENT = """# Universe Viewer V3 static catalog mirror configuration
<IfModule mod_headers.c>
  Header always set Access-Control-Allow-Origin "*"
  Header always set Access-Control-Allow-Methods "GET, HEAD, OPTIONS"
  Header always set Access-Control-Allow-Headers "Range, Content-Type, Accept"
  Header always set Access-Control-Expose-Headers "Content-Range, Content-Length, Accept-Ranges"
  Header set Cache-Control "public, max-age=86400"
</IfModule>

<IfModule mod_mime.c>
  AddType application/json .json
  AddType text/csv .csv
  AddType application/gzip .gz
</IfModule>

# Protect internal state and builder script from public download
<FilesMatch "^(\\.mirror_state.*\\.json|build_astro_mirror\\.py)$">
  <IfModule mod_authz_core.c>
    Require all denied
  </IfModule>
  <IfModule !mod_authz_core.c>
    Order allow,deny
    Deny from all
  </IfModule>
</FilesMatch>
"""


def _http_open(url: str, timeout: int = 30):
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    return urllib.request.urlopen(req, timeout=timeout)  # noqa: S310


def _atomic_write_text(path: pathlib.Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(content, encoding="utf-8")
    os.replace(tmp, path)


def _norm_key(key: str) -> str:
    return re.sub(r"\s+", " ", key.strip().lower())


def parse_iau_csn_rows(raw_text: str) -> dict[str, str]:
    """Extracts `{hip_id: label}` from IAU CSN CSV/JSON exports (handles common header typos)."""
    name_keys = ("proper names", "proper name", "name", "iau_name", "name/ascii", "ascii", "name/diacritics")
    hip_keys = ("hip", "hipparcos", "hip_id", "hip id")
    desig_keys = ("bayer id", "designation", "desgination", "bayer", "desig")
    stripped = raw_text.lstrip()
    if stripped.startswith("[") or stripped.startswith("{"):
        parsed = json.loads(stripped)
        if isinstance(parsed, dict):
            rows = next((v for v in parsed.values() if isinstance(v, list)), [])
        else:
            rows = parsed if isinstance(parsed, list) else []
    else:
        rows = list(csv.DictReader(io.StringIO(raw_text)))
    hip_map: dict[str, str] = {}
    for row in rows:
        if not isinstance(row, dict):
            continue
        lowered = {_norm_key(k): ("" if v is None else str(v).strip()) for k, v in row.items() if k}
        name = next((lowered[k] for k in name_keys if lowered.get(k)), "")
        hip_raw = next((lowered[k] for k in hip_keys if lowered.get(k)), "")
        desig = next((lowered[k] for k in desig_keys if lowered.get(k)), "")
        if not name or not hip_raw or hip_raw in {"-", "—", "N/A"}:
            continue
        m = re.search(r"(\d{1,6})", hip_raw)
        if not m:
            continue
        hip = m.group(1)
        if desig and desig not in {"-", "—"} and desig not in name:
            hip_map[hip] = f"{name} ({desig})"
        else:
            hip_map[hip] = name
    return dict(sorted(hip_map.items(), key=lambda kv: int(kv[0])))


def _discover_cyschneck_csv_urls() -> list[str]:
    try:
        with _http_open(IAU_CSN_GH_API, timeout=15) as resp:
            tree = json.loads(resp.read().decode("utf-8", errors="replace"))
        paths = [
            item["path"]
            for item in tree.get("tree", [])
            if isinstance(item, dict)
            and isinstance(item.get("path"), str)
            and item["path"].lower().endswith(("iau_data.csv", "stars_with_data.csv", "iau-csn.csv"))
        ]
        return [f"https://raw.githubusercontent.com/cyschneck/iau-star-names/HEAD/{p}" for p in paths]
    except Exception:
        return []


def build_object_names(out_dir: pathlib.Path) -> dict[str, Any]:
    target = out_dir / "object_names.json"
    hip_map: dict[str, str] = {}
    used_source = ""
    candidates = list(IAU_CSN_URLS)
    tried: set[str] = set()
    discovered = False

    while candidates:
        url = candidates.pop(0)
        if url in tried:
            continue
        tried.add(url)
        try:
            print(f"[iau-csn] Trying {url} ...")
            with _http_open(url, timeout=30) as resp:
                raw = resp.read().decode("utf-8", errors="replace")
            parsed_map = parse_iau_csn_rows(raw)
            if parsed_map:
                hip_map = parsed_map
                used_source = url
                break
            print(f"[iau-csn] Parsed 0 HIP entries from {url}, trying next ...")
        except Exception as exc:
            print(f"[iau-csn] Failed {url} ({exc}), trying next ...")
        if not candidates and not discovered:
            discovered = True
            candidates.extend(_discover_cyschneck_csv_urls())

    existing_messier = dict(MESSIER_SEED)
    if target.exists():
        try:
            old = json.loads(target.read_text(encoding="utf-8"))
            if isinstance(old.get("messier"), dict):
                existing_messier.update(old["messier"])
            if not hip_map and isinstance(old.get("hip"), dict):
                hip_map = old["hip"]
                used_source = old.get("source", "existing local object_names.json")
        except Exception:
            pass
    if not hip_map:
        print("[iau-csn] WARNING: all remote IAU CSN URLs failed; writing Messier seed only and continuing.")
        used_source = "Messier seed (IAU CSN unreachable)"

    payload = {
        "version": 1,
        "source": used_source,
        "updatedAt": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "hip": hip_map,
        "messier": existing_messier,
    }
    _atomic_write_text(target, json.dumps(payload, ensure_ascii=False, indent=2) + "\n")
    size = target.stat().st_size
    print(f"[iau-csn] OK: {len(hip_map)} HIP + {len(existing_messier)} Messier ({size:,} bytes)")
    return {"path": "object_names.json", "source": used_source, "rows": len(hip_map) + len(existing_messier), "bytes": size}


def parse_hip_main_pipe(lines) -> tuple[list[str], int]:
    """Parses CDS I/239 `hip_main.dat` pipe-delimited rows into 6-column CSV lines."""
    out: list[str] = []
    for raw_line in lines:
        line = raw_line.decode("ascii", errors="ignore") if isinstance(raw_line, bytes) else raw_line
        parts = line.split("|")
        if len(parts) < 38:
            continue
        hip = parts[1].strip()
        vmag = parts[5].strip()
        ra = parts[8].strip()
        dec = parts[9].strip()
        plx = parts[11].strip()
        bv = parts[37].strip()
        if not hip or not ra or not dec or not plx:
            continue
        try:
            if float(plx) <= 0.0:
                continue
            float(ra)
            float(dec)
        except ValueError:
            continue
        out.append(f"{hip},{ra},{dec},{plx},{vmag},{bv}\n")
    return out, len(out)


def parse_asu_tsv_rows(raw_text: str) -> list[str]:
    """Parses VizieR `asu-tsv` response into 6-column CSV lines; raises on `QUERY_STATUS=ERROR`."""
    if re.search(r"#INFO\s+QUERY_STATUS=ERROR\b", raw_text, re.IGNORECASE):
        raise RuntimeError("VizieR mirror returned QUERY_STATUS=ERROR")
    lines = [ln.strip() for ln in raw_text.splitlines() if ln.strip() and not ln.lstrip().startswith("#")]
    if len(lines) < 2:
        raise RuntimeError("VizieR asu-tsv returned no tabular data")
    header = [h.strip().lower() for h in lines[0].split("\t")]
    if not any(c in header for c in ("raicrs", "ra_icrs", "ra")):
        raise RuntimeError(f"VizieR asu-tsv missing RA header: {lines[0][:120]}")
    idx = {name: i for i, name in enumerate(header)}
    id_i = idx.get("hip", idx.get("source", 0))
    ra_i = idx.get("raicrs", idx.get("ra_icrs", idx.get("ra")))
    dec_i = idx.get("deicrs", idx.get("de_icrs", idx.get("dec")))
    plx_i = idx.get("plx")
    mag_i = idx.get("vmag", idx.get("gmag"))
    ci_i = idx.get("b-v", idx.get("bp-rp"))
    if ra_i is None or dec_i is None or plx_i is None:
        raise RuntimeError("VizieR asu-tsv missing required coordinate/parallax columns")

    out: list[str] = []
    skipped_units = False
    for row_line in lines[1:]:
        if re.fullmatch(r"[-\s\t]+", row_line):
            skipped_units = True
            continue
        if not skipped_units:
            skipped_units = True
            continue
        cols = [c.strip() for c in row_line.split("\t")]
        if len(cols) <= max(ra_i, dec_i, plx_i):
            continue
        plx_s = cols[plx_i]
        try:
            if float(plx_s) <= 0.0:
                continue
            float(cols[ra_i])
            float(cols[dec_i])
        except ValueError:
            continue
        mag_s = cols[mag_i] if mag_i is not None and mag_i < len(cols) else ""
        ci_s = cols[ci_i] if ci_i is not None and ci_i < len(cols) else ""
        id_s = cols[id_i] if id_i < len(cols) else ""
        out.append(f"{id_s},{cols[ra_i]},{cols[dec_i]},{plx_s},{mag_s},{ci_s}\n")
    return out


def build_hipparcos(out_dir: pathlib.Path, timeout: int = 45) -> dict[str, Any]:
    hip_dir = out_dir / "hipparcos"
    hip_dir.mkdir(parents=True, exist_ok=True)
    target = hip_dir / "hipparcos_full.csv.gz"
    rows: list[str] = []
    used_source = ""

    query = (
        "?-source=I/239/hip_main&-out=HIP&-out=RAICRS&-out=DEICRS"
        "&-out=Plx&-out=Vmag&-out=B-V&-out.max=unlimited&Plx=>0"
    )
    for base in VIZIER_ASU_MIRRORS:
        url = base + query
        try:
            print(f"[hipparcos] Trying VizieR mirror {base} ...")
            with _http_open(url, timeout=max(timeout, 90)) as resp:
                text = resp.read().decode("utf-8", errors="replace")
            candidate = parse_asu_tsv_rows(text)
            if len(candidate) > 50_000:
                rows = candidate
                used_source = base
                break
            print(f"[hipparcos] Mirror returned only {len(candidate)} rows, trying next ...")
        except Exception as exc:
            print(f"[hipparcos] Mirror {base} failed ({exc}), trying next ...")

    if not rows:
        for url in HIP_RAW_URLS:
            try:
                print(f"[hipparcos] Trying CDS raw archive {url} ...")
                with _http_open(url, timeout=timeout) as resp:
                    rows, count = parse_hip_main_pipe(resp)
                if count > 50_000:
                    used_source = url
                    break
            except Exception as exc:
                print(f"[hipparcos] CDS failed ({exc}), trying next ...")

    if not rows:
        raise RuntimeError("All Hipparcos sources failed or returned incomplete data")

    tmp = target.with_suffix(".gz.tmp")
    with gzip.open(tmp, "wt", encoding="utf-8", compresslevel=9) as gz:
        gz.write("id,ra,dec,plx,mag,color_index\n")
        gz.writelines(rows)
    os.replace(tmp, target)
    size = target.stat().st_size
    print(f"[hipparcos] OK: {len(rows):,} stars from {used_source} ({size / 1_048_576:.2f} MB)")
    return {
        "path": "hipparcos/hipparcos_full.csv.gz",
        "source": used_source,
        "rows": len(rows),
        "bytes": size,
        "format": "csv.gz",
        "columns": ["id", "ra", "dec", "plx", "mag", "color_index"],
    }


def list_gaia_partitions() -> list[str]:
    candidates = (GAIA_DR3_BASE_URL + "_MD5SUM.txt", GAIA_DR3_BASE_URL)
    last_snippet = ""
    for url in candidates:
        print(f"[gaia-dr3] Listing {url} ...")
        try:
            with _http_open(url, timeout=60) as resp:
                body = resp.read().decode("utf-8", errors="replace")
            names = sorted(set(GAIA_PARTITION_RE.findall(body)))
            if names:
                return names
            last_snippet = body.strip()[:300]
            print(f"[gaia-dr3] No GaiaSource entries in {url} (head: {last_snippet!r})")
        except Exception as exc:
            print(f"[gaia-dr3] Failed listing {url} ({exc})")
    raise RuntimeError(f"No GaiaSource_*.csv.gz entries found at ESA CDN (head: {last_snippet!r})")


def stream_filter_gaia_partition(
    raw_stream,
    mag_max: float,
    plx_snr_min: float,
    buckets: int,
) -> tuple[dict[int, list[bytes]], int, int]:
    """Filters one Gaia DR3 CSV stream by column name into RA-bucketed CSV byte lines."""
    bucket_rows: dict[int, list[bytes]] = {}
    seen = 0
    kept = 0
    idx_id = idx_ra = idx_dec = idx_plx = idx_snr = idx_mag = idx_ci = None

    with gzip.GzipFile(fileobj=raw_stream) as gz:
        text_stream = io.TextIOWrapper(gz, encoding="utf-8", errors="replace", newline="")
        reader = csv.reader(text_stream)
        for row in reader:
            if not row:
                continue
            if row[0].startswith("#"):
                continue
            if idx_id is None:
                hdr = {col.strip().lower(): i for i, col in enumerate(row)}
                idx_id = hdr["source_id"]
                idx_ra = hdr["ra"]
                idx_dec = hdr["dec"]
                idx_plx = hdr["parallax"]
                idx_snr = hdr.get("parallax_over_error")
                idx_mag = hdr["phot_g_mean_mag"]
                idx_ci = hdr.get("bp_rp")
                continue
            seen += 1
            plx_s = row[idx_plx]
            mag_s = row[idx_mag]
            if not plx_s or not mag_s:
                continue
            try:
                plx = float(plx_s)
                if plx <= 0.0:
                    continue
                mag = float(mag_s)
                if mag > mag_max:
                    continue
                if plx_snr_min > 0.0 and idx_snr is not None:
                    snr_s = row[idx_snr]
                    if not snr_s or float(snr_s) < plx_snr_min:
                        continue
                ra = float(row[idx_ra])
                dec = float(row[idx_dec])
            except ValueError:
                continue
            ci_s = row[idx_ci] if idx_ci is not None else ""
            if ci_s in ("null", "NaN", "nan"):
                ci_s = ""
            b = min(buckets - 1, max(0, int(((ra % 360.0) / 360.0) * buckets)))
            line = f"{row[idx_id]},{ra:.7f},{dec:.7f},{plx:.5f},{mag:.3f},{ci_s}\n".encode("ascii")
            bucket_rows.setdefault(b, []).append(line)
            kept += 1
    return bucket_rows, seen, kept


def _load_state(state_path: pathlib.Path) -> dict[str, Any]:
    if state_path.exists():
        try:
            return json.loads(state_path.read_text(encoding="utf-8"))
        except Exception:
            pass
    return {"gaia_done": [], "gaia_rows": 0, "gaia_profile": None}


def _save_state(state_path: pathlib.Path, state: dict[str, Any]) -> None:
    _atomic_write_text(state_path, json.dumps(state, indent=2) + "\n")


def _dir_bytes_and_files(root: pathlib.Path) -> tuple[int, int]:
    total_bytes = 0
    total_files = 0
    for p in root.rglob("*"):
        if p.is_file():
            total_bytes += p.stat().st_size
            total_files += 1
    return total_bytes, total_files


def build_gaia_dr3(
    out_dir: pathlib.Path,
    profile_name: str,
    mag_max: float,
    plx_snr_min: float,
    buckets: int,
    max_partitions: int | None,
    max_gb: float,
) -> dict[str, Any]:
    gaia_dir = out_dir / "gaia_dr3"
    gaia_dir.mkdir(parents=True, exist_ok=True)
    state_path = out_dir / ".mirror_state.json"
    state = _load_state(state_path)
    filter_sig = f"{profile_name}|mag<={mag_max}|snr>={plx_snr_min}|buckets={buckets}"
    if state.get("gaia_profile") and state["gaia_profile"] != filter_sig:
        raise RuntimeError(
            f"Existing Gaia state uses {state['gaia_profile']}; delete gaia_dr3/ and .mirror_state.json to switch."
        )
    state["gaia_profile"] = filter_sig
    done = set(state.get("gaia_done", []))
    total_rows = int(state.get("gaia_rows", 0))

    partitions = list_gaia_partitions()
    pending = [name for name in partitions if name not in done]
    if max_partitions is not None:
        pending = pending[: max(0, max_partitions)]
    print(
        f"[gaia-dr3] {len(done)}/{len(partitions)} done, processing {len(pending)} "
        f"(G<={mag_max}, plx/err>={plx_snr_min}, {buckets} buckets, cap={max_gb} GB)"
    )

    max_bytes = int(max_gb * 1_073_741_824)
    for i, name in enumerate(pending, start=1):
        used_bytes, _ = _dir_bytes_and_files(out_dir)
        if used_bytes >= max_bytes:
            print(f"[gaia-dr3] Safety cap reached ({used_bytes / 1_073_741_824:.2f} GB >= {max_gb} GB). Stopping.")
            break
        url = GAIA_DR3_BASE_URL + name
        for attempt in range(1, 4):
            try:
                t0 = time.monotonic()
                with _http_open(url, timeout=180) as resp:
                    bucket_rows, seen, kept = stream_filter_gaia_partition(
                        resp, mag_max, plx_snr_min, buckets
                    )
                for b_idx, lines in bucket_rows.items():
                    shard = gaia_dir / f"gaia_ra_{b_idx:03d}.csv.gz"
                    need_header = not shard.exists()
                    with gzip.open(shard, "ab", compresslevel=6) as gz:
                        if need_header:
                            gz.write(b"id,ra,dec,plx,mag,color_index\n")
                        gz.writelines(lines)
                done.add(name)
                total_rows += kept
                state["gaia_done"] = sorted(done)
                state["gaia_rows"] = total_rows
                _save_state(state_path, state)
                dt_s = time.monotonic() - t0
                print(
                    f"[gaia-dr3] ({i}/{len(pending)}) {name}: kept {kept:,}/{seen:,} "
                    f"({dt_s:.1f}s) · total={total_rows:,}"
                )
                break
            except Exception as exc:
                if attempt >= 3:
                    raise RuntimeError(f"Failed {name} after 3 attempts: {exc}") from exc
                wait = attempt * 5
                print(f"[gaia-dr3] Retry {attempt}/3 for {name} in {wait}s ({exc})")
                time.sleep(wait)

    if len(done) >= len(partitions):
        repack_gaia_shards(gaia_dir)

    gaia_bytes = sum(p.stat().st_size for p in gaia_dir.glob("*.csv.gz"))
    shard_count = len(list(gaia_dir.glob("*.csv.gz")))
    return {
        "path": "gaia_dr3/",
        "source": GAIA_DR3_BASE_URL,
        "profile": filter_sig,
        "partitionsDone": len(done),
        "partitionsTotal": len(partitions),
        "shards": shard_count,
        "rows": total_rows,
        "bytes": gaia_bytes,
        "format": "csv.gz",
        "columns": ["id", "ra", "dec", "plx", "mag", "color_index"],
    }


def repack_gzip_shards(shard_dir: pathlib.Path, pattern: str, label: str) -> None:
    """Rewrites concatenated multi-member `.csv.gz` shards into single-member gzip files."""
    shards = sorted(shard_dir.glob(pattern))
    if not shards:
        return
    print(f"[{label}] Repacking {len(shards)} shards into single-member gzip files ...")
    for shard in shards:
        tmp = shard.with_suffix(".gz.repack.tmp")
        with gzip.open(shard, "rb") as src, gzip.open(tmp, "wb", compresslevel=6) as dst:
            while True:
                chunk = src.read(1_048_576)
                if not chunk:
                    break
                dst.write(chunk)
        os.replace(tmp, shard)
    print(f"[{label}] Repack complete.")


def repack_gaia_shards(gaia_dir: pathlib.Path) -> None:
    """Rewrites concatenated multi-member Gaia `.csv.gz` shards into single-member gzip files."""
    repack_gzip_shards(gaia_dir, "gaia_ra_*.csv.gz", "gaia-dr3")


def _parse_sexagesimal_deg(raw: str, is_ra: bool) -> float | None:
    s = raw.strip()
    if not s:
        return None
    try:
        val = float(s)
        return val
    except ValueError:
        pass
    sign = -1.0 if s.startswith("-") else 1.0
    parts = re.split(r"[:\s]+", s.lstrip("+-"))
    if len(parts) < 2:
        return None
    try:
        h_or_d = float(parts[0])
        m = float(parts[1])
        sec = float(parts[2]) if len(parts) >= 3 else 0.0
    except ValueError:
        return None
    deg = h_or_d + m / 60.0 + sec / 3600.0
    return (deg * 15.0) if is_ra else (sign * deg)


def _csv_escape(value: str) -> str:
    clean = value.strip()
    if any(ch in clean for ch in (",", '"', "\r", "\n")):
        return '"' + clean.replace('"', '""') + '"'
    return clean


def _parse_asu_tsv_table(raw_text: str) -> tuple[list[str], list[list[str]]]:
    if re.search(r"#INFO\s+QUERY_STATUS=ERROR\b", raw_text, re.IGNORECASE):
        raise RuntimeError("VizieR mirror returned QUERY_STATUS=ERROR")
    lines = [ln.strip() for ln in raw_text.splitlines() if ln.strip() and not ln.lstrip().startswith("#")]
    if len(lines) < 2:
        raise RuntimeError("VizieR asu-tsv returned no tabular data")
    header = [h.strip().lower() for h in lines[0].split("\t")]
    if not any("ra" in c for c in header):
        raise RuntimeError(f"VizieR asu-tsv missing RA header: {lines[0][:120]}")
    rows: list[list[str]] = []
    skipped_units = False
    for ln in lines[1:]:
        if re.fullmatch(r"[-\s\t]+", ln):
            skipped_units = True
            continue
        if not skipped_units:
            skipped_units = True
            continue
        rows.append([c.strip() for c in ln.split("\t")])
    return header, rows


def _fetch_vizier_asu_table(query: str, timeout: int, label: str) -> tuple[list[str], list[list[str]], str]:
    last_exc: Exception | None = None
    for base in VIZIER_ASU_MIRRORS:
        url = base + query
        try:
            with _http_open(url, timeout=timeout) as resp:
                text = resp.read().decode("utf-8", errors="replace")
            header, rows = _parse_asu_tsv_table(text)
            return header, rows, base
        except Exception as exc:
            last_exc = exc
            print(f"[{label}] Mirror {base} failed ({exc}), trying next ...")
    raise RuntimeError(f"[{label}] All VizieR mirrors failed: {last_exc}")


def _fetch_tap_csv_table(
    urls: tuple[str, ...],
    query_param_builder,
    timeout: int,
    label: str,
) -> tuple[list[str], list[list[str]], str]:
    last_exc: Exception | None = None
    for base in urls:
        url = query_param_builder(base)
        try:
            with _http_open(url, timeout=timeout) as resp:
                text = resp.read().decode("utf-8", errors="replace")
            stripped = text.lstrip()
            if stripped.startswith("<") or re.search(r"QUERY_STATUS=ERROR\b", stripped, re.IGNORECASE):
                raise RuntimeError(f"TAP error response: {stripped[:160]}")
            lines = [ln for ln in text.splitlines() if ln.strip() and not ln.lstrip().startswith("#")]
            if not lines:
                raise RuntimeError("Empty TAP CSV response")
            reader = csv.reader(lines)
            header = [c.strip().lower() for c in next(reader)]
            if "ra" not in header and not any(c.endswith("_ra") for c in header):
                raise RuntimeError(f"Missing RA column in header: {header}")
            return header, list(reader), base
        except Exception as exc:
            last_exc = exc
            print(f"[{label}] Endpoint {base} failed ({exc}), trying next ...")
    raise RuntimeError(f"[{label}] All TAP endpoints failed: {last_exc}")


def _extract_extragal_csv_lines(
    header: list[str],
    rows: list[list[str]],
    id_cols: tuple[str, ...],
    ra_cols: tuple[str, ...],
    dec_cols: tuple[str, ...],
    z_cols: tuple[str, ...],
    mag_cols: tuple[str, ...] = (),
    cz_to_z: bool = False,
    ra_bounds: tuple[float, float] | None = None,
    min_q: tuple[str, int] | None = None,
) -> list[bytes]:
    idx = {name: i for i, name in enumerate(header)}
    id_i = next((idx[c] for c in id_cols if c in idx), None)
    ra_i = next((idx[c] for c in ra_cols if c in idx), None)
    dec_i = next((idx[c] for c in dec_cols if c in idx), None)
    z_i = next((idx[c] for c in z_cols if c in idx), None)
    mag_i = next((idx[c] for c in mag_cols if c in idx), None)
    q_i = idx.get(min_q[0]) if min_q else None
    if ra_i is None or dec_i is None or z_i is None:
        raise RuntimeError(f"Missing required extragalactic columns in {header}")
    out: list[bytes] = []
    skipped = {"short": 0, "bad_q": 0, "bad_ra_dec": 0, "bad_z": 0, "ra_bounds": 0, "z_range": 0}
    for cols in rows:
        if len(cols) <= max(ra_i, dec_i, z_i):
            skipped["short"] += 1
            continue
        if q_i is not None and min_q is not None:
            if q_i >= len(cols) or not cols[q_i].strip():
                skipped["bad_q"] += 1
                continue
            try:
                if int(float(cols[q_i])) < min_q[1]:
                    skipped["bad_q"] += 1
                    continue
            except ValueError:
                skipped["bad_q"] += 1
                continue
        ra = _parse_sexagesimal_deg(cols[ra_i], is_ra=True)
        dec = _parse_sexagesimal_deg(cols[dec_i], is_ra=False)
        if ra is None or dec is None:
            skipped["bad_ra_dec"] += 1
            continue
        try:
            z_raw = float(cols[z_i])
        except ValueError:
            skipped["bad_z"] += 1
            continue
        if not (0.0 <= ra <= 360.0 and -90.0 <= dec <= 90.0):
            skipped["bad_ra_dec"] += 1
            continue
        ra_norm = ra % 360.0
        if ra_bounds is not None and not (ra_bounds[0] <= ra_norm < ra_bounds[1]):
            skipped["ra_bounds"] += 1
            continue
        z_val = (z_raw / SPEED_OF_LIGHT_KM_S) if cz_to_z else z_raw
        if not (-0.01 <= z_val <= 20.0):
            skipped["z_range"] += 1
            continue
        mag_s = cols[mag_i].strip() if mag_i is not None and mag_i < len(cols) else ""
        if mag_s in ("null", "NaN", "nan"):
            mag_s = ""
        id_s = _csv_escape(cols[id_i]) if id_i is not None and id_i < len(cols) else ""
        out.append(f"{id_s},{ra_norm:.6f},{dec:.6f},{z_val:.6f},{mag_s}\n".encode("utf-8"))
    if rows and not out:
        print(
            f"[diag] 0/{len(rows)} rows kept; header={header}; skipped={skipped}; sample={rows[:2]}",
            file=sys.stderr,
        )
    return out


def _write_single_csv_gz(target: pathlib.Path, header_line: bytes, lines: list[bytes]) -> int:
    target.parent.mkdir(parents=True, exist_ok=True)
    tmp = target.with_suffix(".gz.tmp")
    with gzip.open(tmp, "wb", compresslevel=9) as gz:
        gz.write(header_line)
        gz.writelines(lines)
    os.replace(tmp, target)
    return target.stat().st_size


def _load_extra_state(out_dir: pathlib.Path) -> dict[str, Any]:
    path = out_dir / EXTRA_STATE_FILE
    if path.exists():
        try:
            return json.loads(path.read_text(encoding="utf-8"))
        except Exception:
            pass
    return {}


def _save_extra_state(out_dir: pathlib.Path, state: dict[str, Any]) -> None:
    _atomic_write_text(out_dir / EXTRA_STATE_FILE, json.dumps(state, indent=2) + "\n")


def _build_single_vizier_extragal(
    out_dir: pathlib.Path,
    label: str,
    rel_path: str,
    query: str,
    id_cols: tuple[str, ...],
    ra_cols: tuple[str, ...],
    dec_cols: tuple[str, ...],
    z_cols: tuple[str, ...],
    mag_cols: tuple[str, ...] = (),
    cz_to_z: bool = False,
    min_q: tuple[str, int] | None = None,
    timeout: int = 90,
) -> dict[str, Any]:
    print(f"[{label}] Downloading full catalog via VizieR asu-tsv ...")
    header, rows, source = _fetch_vizier_asu_table(query, max(timeout, 90), label)
    lines = _extract_extragal_csv_lines(
        header,
        rows,
        id_cols=id_cols,
        ra_cols=ra_cols,
        dec_cols=dec_cols,
        z_cols=z_cols,
        mag_cols=mag_cols,
        cz_to_z=cz_to_z,
        min_q=min_q,
    )
    target = out_dir / rel_path
    size = _write_single_csv_gz(target, b"id,ra,dec,z,mag\n", lines)
    print(f"[{label}] OK: {len(lines):,} objects from {source} ({size / 1_048_576:.2f} MB)")
    return {
        "path": rel_path,
        "source": source,
        "rows": len(lines),
        "bytes": size,
        "format": "csv.gz",
        "columns": ["id", "ra", "dec", "z", "mag"],
        "complete": True,
    }


def _build_ra_sharded_extragal(
    out_dir: pathlib.Path,
    dataset_key: str,
    subdir: str,
    prefix: str,
    buckets: int,
    coarse_step_deg: float,
    min_width_deg: float,
    fetch_slice,
    timeout: int,
    delay_ms: int,
    max_slices: int | None,
) -> dict[str, Any]:
    shard_dir = out_dir / subdir
    shard_dir.mkdir(parents=True, exist_ok=True)
    extra_state = _load_extra_state(out_dir)
    ds_state = extra_state.setdefault(
        dataset_key,
        {"buckets": buckets, "done_ranges": [], "rows": 0, "source": ""},
    )
    if int(ds_state.get("buckets", buckets)) != buckets:
        raise RuntimeError(
            f"Existing {dataset_key} state uses buckets={ds_state['buckets']}; "
            f"delete {subdir}/ and remove {dataset_key} from {EXTRA_STATE_FILE} to change."
        )
    done_set = {tuple(r) for r in ds_state.get("done_ranges", [])}
    total_rows = int(ds_state.get("rows", 0))
    used_source = str(ds_state.get("source", ""))

    coarse_ranges: list[tuple[float, float]] = []
    cur = 0.0
    while cur < 360.0 - 1e-9:
        nxt = min(360.0, cur + coarse_step_deg)
        coarse_ranges.append((round(cur, 4), round(nxt, 4)))
        cur = nxt

    pending = [r for r in coarse_ranges if r not in done_set]
    if max_slices is not None:
        pending = pending[: max(0, max_slices)]
    print(
        f"[{dataset_key}] {len(done_set)}/{len(coarse_ranges)} coarse RA strips done, "
        f"processing {len(pending)} ({buckets} buckets, step={coarse_step_deg}°)"
    )

    processed = 0
    for ra_lo, ra_hi in pending:
        stack: list[tuple[float, float]] = [(ra_lo, ra_hi)]
        strip_kept = 0
        while stack:
            lo, hi = stack.pop()
            for attempt in range(1, 4):
                try:
                    raw_rows_count, lines, src = fetch_slice(lo, hi, timeout)
                    used_source = src
                    break
                except Exception as exc:
                    if attempt >= 3:
                        raise RuntimeError(f"[{dataset_key}] Failed RA [{lo}, {hi}) after 3 attempts: {exc}") from exc
                    wait = attempt * 4
                    print(f"[{dataset_key}] Retry {attempt}/3 RA [{lo},{hi}) in {wait}s ({exc})")
                    time.sleep(wait)

            if raw_rows_count >= DEFAULT_SLICE_LIMIT and (hi - lo) > min_width_deg:
                mid = round(0.5 * (lo + hi), 5)
                if lo < mid < hi:
                    stack.append((mid, hi))
                    stack.append((lo, mid))
                    if delay_ms > 0:
                        time.sleep(delay_ms / 1000.0)
                    continue

            by_bucket: dict[int, list[bytes]] = {}
            for line in lines:
                ra_tok = line.rsplit(b",", 4)[1]
                try:
                    ra_val = float(ra_tok)
                except ValueError:
                    continue
                b_idx = min(buckets - 1, max(0, int(((ra_val % 360.0) / 360.0) * buckets)))
                by_bucket.setdefault(b_idx, []).append(line)

            for b_idx, b_lines in by_bucket.items():
                shard = shard_dir / f"{prefix}{b_idx:03d}.csv.gz"
                need_hdr = not shard.exists()
                with gzip.open(shard, "ab", compresslevel=6) as gz:
                    if need_hdr:
                        gz.write(b"id,ra,dec,z,mag\n")
                    gz.writelines(b_lines)
            strip_kept += len(lines)
            if delay_ms > 0:
                time.sleep(delay_ms / 1000.0)

        done_set.add((ra_lo, ra_hi))
        total_rows += strip_kept
        processed += 1
        ds_state["done_ranges"] = [list(r) for r in sorted(done_set)]
        ds_state["rows"] = total_rows
        ds_state["source"] = used_source
        _save_extra_state(out_dir, extra_state)
        print(
            f"[{dataset_key}] ({processed}/{len(pending)}) RA [{ra_lo:g},{ra_hi:g}): "
            f"+{strip_kept:,} · total={total_rows:,}"
        )

    complete = len(done_set) >= len(coarse_ranges)
    if complete:
        repack_gzip_shards(shard_dir, f"{prefix}*.csv.gz", dataset_key)

    total_bytes = sum(p.stat().st_size for p in shard_dir.glob(f"{prefix}*.csv.gz"))
    shard_count = len(list(shard_dir.glob(f"{prefix}*.csv.gz")))
    return {
        "path": f"{subdir}/",
        "prefix": prefix,
        "source": used_source,
        "buckets": buckets,
        "shards": shard_count,
        "stripsDone": len(done_set),
        "stripsTotal": len(coarse_ranges),
        "complete": complete,
        "rows": total_rows,
        "bytes": total_bytes,
        "format": "csv.gz",
        "columns": ["id", "ra", "dec", "z", "mag"],
    }


def build_twomrs(out_dir: pathlib.Path, timeout: int) -> dict[str, Any]:
    return _build_single_vizier_extragal(
        out_dir=out_dir,
        label="2mrs",
        rel_path="twomrs/twomrs_full.csv.gz",
            query="?-source=J/ApJS/199/26/table3&-oc.form=dec&-out=ID&-out=RAJ2000&-out=DEJ2000&-out=cz&-out=Ktmag&-out.max=unlimited",
        id_cols=("id",),
        ra_cols=("raj2000", "ra"),
        dec_cols=("dej2000", "dec"),
        z_cols=("cz",),
        mag_cols=("ktmag", "mag"),
        cz_to_z=True,
        timeout=timeout,
    )


def build_sixdfgs(out_dir: pathlib.Path, timeout: int) -> dict[str, Any]:
    return _build_single_vizier_extragal(
        out_dir=out_dir,
        label="6dfgs",
        rel_path="sixdfgs/sixdfgs_full.csv.gz",
        query="?-source=VII/259/6dfgs&-oc.form=dec&-out=6dFGS&-out=_RAJ2000&-out=_DEJ2000&-out=RAJ2000&-out=DEJ2000&-out=cz&-out=q_cz&-out=bjmag&-out.max=unlimited",
        id_cols=("6dfgs", "target", "targetname", "id"),
        ra_cols=("_raj2000", "raj2000", "ra"),
        dec_cols=("_dej2000", "dej2000", "dec"),
        z_cols=("cz",),
        mag_cols=("bjmag", "mag"),
        cz_to_z=True,
        min_q=("q_cz", 3),
        timeout=timeout,
    )


def build_twodfgrs(out_dir: pathlib.Path, timeout: int) -> dict[str, Any]:
    return _build_single_vizier_extragal(
        out_dir=out_dir,
        label="2dfgrs",
        rel_path="twodfgrs/twodfgrs_full.csv.gz",
        query="?-source=VII/250/2dfgrs&-oc.form=dec&-out=SeqNum&-out=_RAJ2000&-out=_DEJ2000&-out=RAJ2000&-out=DEJ2000&-out=z&-out=q_z&-out=Bjmag&-out.max=unlimited",
        id_cols=("seqnum", "name", "id"),
        ra_cols=("_raj2000", "raj2000", "ra"),
        dec_cols=("_dej2000", "dej2000", "dec"),
        z_cols=("z",),
        mag_cols=("bjmag", "bj", "mag"),
        min_q=("q_z", 3),
        timeout=timeout,
    )


def build_milliquas(out_dir: pathlib.Path, timeout: int, delay_ms: int, max_slices: int | None) -> dict[str, Any]:
    def fetch_slice(lo: float, hi: float, req_timeout: int):
        query = (
            "?-source=VII/294/catalog&-oc.form=dec&-out=Name&-out=RAJ2000&-out=DEJ2000&-out=z&-out=Rmag"
            f"&-out.max={DEFAULT_SLICE_LIMIT}&RAJ2000={lo:.5f}..{hi:.5f}"
        )
        hdr, rows, src = _fetch_vizier_asu_table(query, req_timeout, "milliquas")
        lines = _extract_extragal_csv_lines(
            hdr,
            rows,
            id_cols=("name", "id"),
            ra_cols=("raj2000", "ra"),
            dec_cols=("dej2000", "dec"),
            z_cols=("z",),
            mag_cols=("rmag", "mag"),
            ra_bounds=(lo, hi),
        )
        return len(rows), lines, src

    return _build_ra_sharded_extragal(
        out_dir, "milliquas", "milliquas", "milliquas_ra_", 16, 15.0, 0.05, fetch_slice, timeout, delay_ms, max_slices
    )


def build_glade_plus(out_dir: pathlib.Path, timeout: int, delay_ms: int, max_slices: int | None) -> dict[str, Any]:
    def fetch_slice(lo: float, hi: float, req_timeout: int):
        query = (
            "?-source=VII/291/gladep&-oc.form=dec&-out=recno&-out=RAJ2000&-out=DEJ2000&-out=zcmb&-out=Bmag"
            f"&-out.max={DEFAULT_SLICE_LIMIT}&RAJ2000={lo:.5f}..{hi:.5f}"
        )
        hdr, rows, src = _fetch_vizier_asu_table(query, req_timeout, "glade_plus")
        lines = _extract_extragal_csv_lines(
            hdr,
            rows,
            id_cols=("recno", "id"),
            ra_cols=("raj2000", "ra"),
            dec_cols=("dej2000", "dec"),
            z_cols=("zcmb", "z"),
            mag_cols=("bmag", "mag"),
            ra_bounds=(lo, hi),
        )
        return len(rows), lines, src

    return _build_ra_sharded_extragal(
        out_dir, "glade_plus", "glade_plus", "glade_ra_", 64, 5.0, 0.05, fetch_slice, timeout, delay_ms, max_slices
    )


def build_sdss_specobj(
    out_dir: pathlib.Path,
    dataset_key: str,
    subdir: str,
    prefix: str,
    sdss_class: str,
    buckets: int,
    coarse_step_deg: float,
    timeout: int,
    delay_ms: int,
    max_slices: int | None,
) -> dict[str, Any]:
    def fetch_slice(lo: float, hi: float, req_timeout: int):
        sql_photo = (
            f"SELECT TOP {DEFAULT_SLICE_LIMIT} specObjID AS id, ra, dec, z, modelMag_r AS mag "
            f"FROM SpecPhoto WHERE class = '{sdss_class}' AND zWarning = 0 "
            f"AND ra >= {lo:.5f} AND ra < {hi:.5f}"
        )
        sql_fallback = (
            f"SELECT TOP {DEFAULT_SLICE_LIMIT} specObjID AS id, ra, dec, z "
            f"FROM SpecObj WHERE class = '{sdss_class}' AND zWarning = 0 "
            f"AND ra >= {lo:.5f} AND ra < {hi:.5f}"
        )
        try:
            hdr, rows, src = _fetch_tap_csv_table(
                (SDSS_SQL_URL,),
                lambda b: f"{b}?format=csv&cmd={urllib.parse.quote(sql_photo, safe='')}",
                req_timeout,
                dataset_key,
            )
        except Exception:
            hdr, rows, src = _fetch_tap_csv_table(
                (SDSS_SQL_URL,),
                lambda b: f"{b}?format=csv&cmd={urllib.parse.quote(sql_fallback, safe='')}",
                req_timeout,
                dataset_key,
            )
        lines = _extract_extragal_csv_lines(
            hdr, rows, id_cols=("id",), ra_cols=("ra",), dec_cols=("dec",), z_cols=("z",), mag_cols=("mag",), ra_bounds=(lo, hi)
        )
        return len(rows), lines, src

    return _build_ra_sharded_extragal(
        out_dir, dataset_key, subdir, prefix, buckets, coarse_step_deg, 0.02, fetch_slice, timeout, delay_ms, max_slices
    )


def build_gaia_qso(out_dir: pathlib.Path, timeout: int, delay_ms: int, max_slices: int | None) -> dict[str, Any]:
    def fetch_slice(lo: float, hi: float, req_timeout: int):
        # Prefer VizieR I/356/qsocand mirror (reliable when ESA/ARI/AIP TAP endpoints return 503).
        viz_query = (
            "?-source=I/356/qsocand&-oc.form=dec&-out=Source&-out=RA_ICRS&-out=DE_ICRS"
            f"&-out=z&-out=Gmag&-out.max={DEFAULT_SLICE_LIMIT}&RA_ICRS={lo:.5f}..{hi:.5f}"
        )
        try:
            hdr, rows, src = _fetch_vizier_asu_table(viz_query, req_timeout, "gaia_qso")
            lines = _extract_extragal_csv_lines(
                hdr,
                rows,
                id_cols=("source", "source_id", "id"),
                ra_cols=("ra_icrs", "raj2000", "ra"),
                dec_cols=("de_icrs", "dej2000", "dec"),
                z_cols=("z", "zqsoc", "redshift_qsoc"),
                mag_cols=("gmag", "mag"),
                ra_bounds=(lo, hi),
            )
            return len(rows), lines, src
        except Exception as exc:
            print(f"[gaia_qso] VizieR I/356/qsocand failed ({exc}), trying Gaia TAP mirrors ...")

        sql = (
            f"SELECT TOP {DEFAULT_SLICE_LIMIT} q.source_id AS id, g.ra, g.dec, "
            "q.redshift_qsoc AS z, g.phot_g_mean_mag AS mag "
            "FROM gaiadr3.qso_candidates AS q JOIN gaiadr3.gaia_source AS g ON q.source_id = g.source_id "
            f"WHERE q.redshift_qsoc IS NOT NULL AND g.ra >= {lo:.5f} AND g.ra < {hi:.5f}"
        )
        hdr, rows, src = _fetch_tap_csv_table(
            GAIA_TAP_MIRRORS,
            lambda b: f"{b}?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY={urllib.parse.quote(sql, safe='')}",
            min(req_timeout, 30),
            "gaia_qso",
        )
        lines = _extract_extragal_csv_lines(
            hdr, rows, id_cols=("id",), ra_cols=("ra",), dec_cols=("dec",), z_cols=("z",), mag_cols=("mag",), ra_bounds=(lo, hi)
        )
        return len(rows), lines, src

    return _build_ra_sharded_extragal(
        out_dir, "gaia_qso", "gaia_qso", "gaia_qso_ra_", 32, 10.0, 0.05, fetch_slice, timeout, delay_ms, max_slices
    )


_FITS_TFORM_RE = re.compile(r"^(\d*)([LBXBIJKEDACMPQ])(?:\(.*\))?$")
_FITS_TYPE_BYTES = {
    "L": 1,
    "B": 1,
    "I": 2,
    "J": 4,
    "K": 8,
    "E": 4,
    "D": 8,
    "A": 1,
    "C": 8,
    "M": 16,
    "P": 8,
    "Q": 16,
}
_FITS_STRUCT_FMT = {
    "B": "B",
    "I": "h",
    "J": "i",
    "K": "q",
    "E": "f",
    "D": "d",
}


def _read_fits_header(fp) -> dict[str, str]:
    cards: dict[str, str] = {}
    while True:
        block = fp.read(2880)
        if len(block) < 2880:
            if not block:
                return {}
            raise RuntimeError("Truncated FITS header block")
        for i in range(0, 2880, 80):
            card = block[i : i + 80].decode("ascii", errors="replace")
            key = card[:8].strip()
            if key == "END":
                return cards
            if len(card) >= 10 and card[8:10] == "= ":
                raw = card[10:].strip()
                if raw.startswith("'"):
                    end_q = raw.find("'", 1)
                    val = raw[1:end_q].strip() if end_q > 0 else raw[1:].strip()
                else:
                    val = raw.split("/", 1)[0].strip()
                cards[key] = val


def _fits_field_size(tform: str) -> tuple[int, str, int]:
    m = _FITS_TFORM_RE.match(tform.strip().upper())
    if not m:
        raise RuntimeError(f"Unsupported FITS TFORM: {tform!r}")
    repeat = int(m.group(1)) if m.group(1) else 1
    code = m.group(2)
    if code == "X":
        return (repeat + 7) // 8, code, repeat
    if code in ("P", "Q"):
        return _FITS_TYPE_BYTES[code], code, 1
    return repeat * _FITS_TYPE_BYTES[code], code, repeat


def _iter_fits_bintable_rows(
    fits_path: pathlib.Path,
    wanted_cols: tuple[str, ...],
    chunk_rows: int = 16_384,
):
    """Pure-stdlib streaming reader for FITS BINTABLE extensions (first matching table)."""
    with fits_path.open("rb") as fp:
        while True:
            hdr = _read_fits_header(fp)
            if not hdr:
                raise RuntimeError(f"No BINTABLE extension found in {fits_path.name}")
            xtension = hdr.get("XTENSION", "").upper()
            naxis = int(hdr.get("NAXIS", "0"))
            pcount = int(hdr.get("PCOUNT", "0"))
            gcount = int(hdr.get("GCOUNT", "1"))
            if naxis > 0:
                data_bytes = 1
                for ax in range(1, naxis + 1):
                    data_bytes *= int(hdr.get(f"NAXIS{ax}", "0"))
                if xtension == "":
                    bitpix = abs(int(hdr.get("BITPIX", "8"))) // 8
                    data_bytes *= bitpix
                else:
                    data_bytes = gcount * (pcount + data_bytes)
            else:
                data_bytes = 0
            padded = ((data_bytes + 2879) // 2880) * 2880
            if xtension != "BINTABLE":
                fp.seek(padded, os.SEEK_CUR)
                continue

            row_size = int(hdr.get("NAXIS1", "0"))
            nrows = int(hdr.get("NAXIS2", "0"))
            tfields = int(hdr.get("TFIELDS", "0"))
            offsets: dict[str, tuple[int, str, int]] = {}
            cur_off = 0
            for idx in range(1, tfields + 1):
                name = hdr.get(f"TTYPE{idx}", "").strip().upper()
                tform = hdr.get(f"TFORM{idx}", "").strip()
                fsize, code, repeat = _fits_field_size(tform)
                if name in wanted_cols:
                    offsets[name] = (cur_off, code, repeat)
                cur_off += fsize

            unpackers: dict[str, tuple[int, str, int, struct.Struct | None]] = {}
            for name, (off, code, repeat) in offsets.items():
                if code in _FITS_STRUCT_FMT:
                    unpackers[name] = (off, code, repeat, struct.Struct(">" + _FITS_STRUCT_FMT[code]))
                else:
                    unpackers[name] = (off, code, repeat, None)

            def read_val(buf: memoryview, col: str):
                info = unpackers.get(col)
                if info is None:
                    return None
                off, code, repeat, st = info
                if st is not None:
                    return st.unpack_from(buf, off)[0]
                if code == "L":
                    return buf[off] == ord("T")
                if code == "A":
                    return bytes(buf[off : off + repeat]).decode("ascii", errors="replace").strip()
                return None

            yield nrows, set(offsets.keys()), read_val
            remaining = nrows
            while remaining > 0:
                take = min(chunk_rows, remaining)
                raw = fp.read(take * row_size)
                if len(raw) < take * row_size:
                    raise RuntimeError(f"Truncated BINTABLE payload in {fits_path.name}")
                mv = memoryview(raw)
                yield take, row_size, mv
                remaining -= take
            return


def _download_file_resumable(urls: tuple[str, ...], dest: pathlib.Path, timeout: int, label: str) -> str:
    dest.parent.mkdir(parents=True, exist_ok=True)
    last_exc: Exception | None = None
    for url in urls:
        existing = dest.stat().st_size if dest.exists() else 0
        headers = {"User-Agent": USER_AGENT}
        if existing > 0:
            headers["Range"] = f"bytes={existing}-"
        req = urllib.request.Request(url, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=max(timeout, 90)) as resp:  # noqa: S310
                status = getattr(resp, "status", 200)
                mode = "ab" if (existing > 0 and status == 206) else "wb"
                written = existing if mode == "ab" else 0
                total_hdr = resp.headers.get("Content-Length")
                total_est = (written + int(total_hdr)) if (total_hdr and total_hdr.isdigit()) else 0
                last_log = written
                with dest.open(mode) as out_f:
                    while True:
                        chunk = resp.read(2 * 1024 * 1024)
                        if not chunk:
                            break
                        out_f.write(chunk)
                        written += len(chunk)
                        if written - last_log >= 256 * 1024 * 1024:
                            if total_est > 0:
                                pct = (written * 100.0) / total_est
                                print(f"[{label}] Downloaded {written / 1_048_576:.0f}/{total_est / 1_048_576:.0f} MB ({pct:.1f}%)")
                            else:
                                print(f"[{label}] Downloaded {written / 1_048_576:.0f} MB")
                            last_log = written
                print(f"[{label}] Download complete: {dest.name} ({written / 1_048_576:.1f} MB) from {url}")
                return url
        except Exception as exc:
            last_exc = exc
            print(f"[{label}] Bulk mirror {url} failed ({exc}), trying next ...")
    raise RuntimeError(f"[{label}] All DESI bulk mirrors failed: {last_exc}")


def build_desi_dr1_bulk(
    out_dir: pathlib.Path,
    timeout: int,
    gal_buckets: int = 64,
    qso_buckets: int = 16,
    keep_raw_fits: bool = False,
) -> list[tuple[str, dict[str, Any]]]:
    """Downloads DESI DR1 main-survey zpix FITS monoliths and shards GALAXY/QSO in pure stdlib."""
    desi_dir = out_dir / "desi_dr1"
    tmp_dir = desi_dir / ".tmp"
    desi_dir.mkdir(parents=True, exist_ok=True)
    tmp_dir.mkdir(parents=True, exist_ok=True)

    wanted = ("TARGETID", "TARGET_RA", "TARGET_DEC", "Z", "ZWARN", "SPECTYPE", "ZCAT_PRIMARY", "MAIN_PRIMARY", "FLUX_R")
    gal_rows = 0
    qso_rows = 0
    sources: list[str] = []

    # Clean partial shard output before fresh bulk extraction so re-runs do not duplicate rows.
    for old in list(desi_dir.glob("desi_galaxy_ra_*.csv.gz")) + list(desi_dir.glob("desi_qso_ra_*.csv.gz")):
        old.unlink()

    gal_handles = {i: gzip.open(desi_dir / f"desi_galaxy_ra_{i:03d}.csv.gz", "wb", compresslevel=6) for i in range(gal_buckets)}
    qso_handles = {i: gzip.open(desi_dir / f"desi_qso_ra_{i:03d}.csv.gz", "wb", compresslevel=6) for i in range(qso_buckets)}
    for gz in list(gal_handles.values()) + list(qso_handles.values()):
        gz.write(b"id,ra,dec,z,mag\n")

    try:
        for fname in DESI_MAIN_FITS_FILES:
            fits_path = tmp_dir / fname
            urls = tuple(base + fname for base in DESI_BULK_MIRRORS)
            print(f"[desi_dr1] Fetching {fname} ...")
            src_url = _download_file_resumable(urls, fits_path, timeout, f"desi_dr1:{fname}")
            sources.append(src_url)

            gen = _iter_fits_bintable_rows(fits_path, wanted)
            nrows, present, read_val = next(gen)
            primary_col = "ZCAT_PRIMARY" if "ZCAT_PRIMARY" in present else ("MAIN_PRIMARY" if "MAIN_PRIMARY" in present else None)
            has_flux_r = "FLUX_R" in present
            print(f"[desi_dr1] Parsing {fname}: {nrows:,} rows (primary={primary_col}, flux_r={has_flux_r}) ...")
            file_gal = 0
            file_qso = 0
            for take, row_size, mv in gen:
                gal_buf: dict[int, list[bytes]] = {}
                qso_buf: dict[int, list[bytes]] = {}
                for r in range(take):
                    row_mv = mv[r * row_size : (r + 1) * row_size]
                    if primary_col is not None and not read_val(row_mv, primary_col):
                        continue
                    zwarn = read_val(row_mv, "ZWARN")
                    if zwarn is None or zwarn != 0:
                        continue
                    spectype = read_val(row_mv, "SPECTYPE")
                    if spectype not in ("GALAXY", "QSO"):
                        continue
                    ra = read_val(row_mv, "TARGET_RA")
                    dec = read_val(row_mv, "TARGET_DEC")
                    z_val = read_val(row_mv, "Z")
                    if ra is None or dec is None or z_val is None:
                        continue
                    if not (math.isfinite(ra) and math.isfinite(dec) and math.isfinite(z_val)):
                        continue
                    if not (0.0 <= ra <= 360.0 and -90.0 <= dec <= 90.0 and -0.01 <= z_val <= 20.0):
                        continue
                    ra_norm = ra % 360.0
                    mag_s = ""
                    if has_flux_r:
                        fr = read_val(row_mv, "FLUX_R")
                        if fr is not None and math.isfinite(fr) and fr > 0.0:
                            mag_s = f"{22.5 - 2.5 * math.log10(fr):.3f}"
                    tid = read_val(row_mv, "TARGETID")
                    line = f"{'' if tid is None else tid},{ra_norm:.6f},{dec:.6f},{z_val:.6f},{mag_s}\n".encode("utf-8")
                    if spectype == "GALAXY":
                        b_idx = min(gal_buckets - 1, max(0, int((ra_norm / 360.0) * gal_buckets)))
                        gal_buf.setdefault(b_idx, []).append(line)
                        file_gal += 1
                    else:
                        b_idx = min(qso_buckets - 1, max(0, int((ra_norm / 360.0) * qso_buckets)))
                        qso_buf.setdefault(b_idx, []).append(line)
                        file_qso += 1
                for b_idx, lines in gal_buf.items():
                    gal_handles[b_idx].writelines(lines)
                for b_idx, lines in qso_buf.items():
                    qso_handles[b_idx].writelines(lines)
            gal_rows += file_gal
            qso_rows += file_qso
            print(f"[desi_dr1] Parsed {fname}: +{file_gal:,} galaxies, +{file_qso:,} QSOs")
            if not keep_raw_fits and fits_path.exists():
                fits_path.unlink()
    finally:
        for gz in list(gal_handles.values()) + list(qso_handles.values()):
            gz.close()
        if not keep_raw_fits and tmp_dir.exists():
            try:
                tmp_dir.rmdir()
            except OSError:
                pass

    gal_bytes = sum(p.stat().st_size for p in desi_dir.glob("desi_galaxy_ra_*.csv.gz"))
    qso_bytes = sum(p.stat().st_size for p in desi_dir.glob("desi_qso_ra_*.csv.gz"))
    src_joined = ", ".join(sources)
    return [
        (
            "desi_dr1_galaxy",
            {
                "path": "desi_dr1/",
                "prefix": "desi_galaxy_ra_",
                "source": src_joined,
                "buckets": gal_buckets,
                "shards": gal_buckets,
                "complete": True,
                "rows": gal_rows,
                "bytes": gal_bytes,
                "format": "csv.gz",
                "columns": ["id", "ra", "dec", "z", "mag"],
            },
        ),
        (
            "desi_dr1_qso",
            {
                "path": "desi_dr1/",
                "prefix": "desi_qso_ra_",
                "source": src_joined,
                "buckets": qso_buckets,
                "shards": qso_buckets,
                "complete": True,
                "rows": qso_rows,
                "bytes": qso_bytes,
                "format": "csv.gz",
                "columns": ["id", "ra", "dec", "z", "mag"],
            },
        ),
    ]


def build_desi_dr1_subset(
    out_dir: pathlib.Path,
    dataset_key: str,
    subdir: str,
    prefix: str,
    spectype: str,
    buckets: int,
    coarse_step_deg: float,
    timeout: int,
    delay_ms: int,
    max_slices: int | None,
) -> dict[str, Any]:
    def fetch_slice(lo: float, hi: float, req_timeout: int):
        sql = (
            f"SELECT TOP {DEFAULT_SLICE_LIMIT} targetid AS id, mean_fiber_ra AS ra, "
            f"mean_fiber_dec AS dec, z FROM desi_dr1.zpix "
            f"WHERE survey = 'main' AND main_primary = TRUE AND zwarn = 0 "
            f"AND spectype = '{spectype}' AND mean_fiber_ra >= {lo:.5f} AND mean_fiber_ra < {hi:.5f}"
        )
        hdr, rows, src = _fetch_tap_csv_table(
            (DATALAB_TAP_URL,),
            lambda b: f"{b}?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY={urllib.parse.quote(sql, safe='')}",
            req_timeout,
            dataset_key,
        )
        lines = _extract_extragal_csv_lines(
            hdr, rows, id_cols=("id",), ra_cols=("ra",), dec_cols=("dec",), z_cols=("z",), ra_bounds=(lo, hi)
        )
        return len(rows), lines, src

    return _build_ra_sharded_extragal(
        out_dir, dataset_key, subdir, prefix, buckets, coarse_step_deg, 0.02, fetch_slice, timeout, delay_ms, max_slices
    )


def build_openngc(out_dir: pathlib.Path, timeout: int) -> dict[str, Any]:
    ref_dir = out_dir / "reference"
    ref_dir.mkdir(parents=True, exist_ok=True)
    objects: list[dict[str, Any]] = []
    messier: dict[str, str] = {}
    used_sources: list[str] = []
    for url in OPENNGC_URLS:
        try:
            print(f"[openngc] Downloading {url} ...")
            with _http_open(url, timeout=timeout) as resp:
                raw = resp.read().decode("utf-8", errors="replace")
            reader = csv.DictReader(io.StringIO(raw), delimiter=";")
            for row in reader:
                name = (row.get("Name") or "").strip()
                if not name:
                    continue
                ra = _parse_sexagesimal_deg(row.get("RA") or "", is_ra=True)
                dec = _parse_sexagesimal_deg(row.get("Dec") or "", is_ra=False)
                if ra is None or dec is None:
                    continue
                common = (row.get("Common names") or "").strip()
                m_num = (row.get("M") or "").strip()
                otype = (row.get("Type") or "").strip()
                mag_s = (row.get("V-Mag") or row.get("B-Mag") or "").strip()
                mag_val: float | None = None
                if mag_s:
                    try:
                        mag_val = float(mag_s)
                    except ValueError:
                        mag_val = None
                if m_num.isdigit():
                    m_key = f"M{int(m_num)}"
                    messier[m_key] = common.split(",")[0].strip() if common else name
                objects.append(
                    {
                        "id": name,
                        "type": otype,
                        "ra": round(ra, 5),
                        "dec": round(dec, 5),
                        **({"mag": round(mag_val, 2)} if mag_val is not None else {}),
                        **({"m": f"M{int(m_num)}"} if m_num.isdigit() else {}),
                        **({"name": common} if common else {}),
                    }
                )
            used_sources.append(url)
        except Exception as exc:
            print(f"[openngc] Failed {url} ({exc})")
    if not objects:
        raise RuntimeError("[openngc] Failed to download OpenNGC tables")
    target = ref_dir / "openngc.json"
    payload = {
        "version": 1,
        "sources": used_sources,
        "updatedAt": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "messier": dict(sorted(messier.items(), key=lambda kv: int(kv[0][1:]))),
        "objects": objects,
    }
    _atomic_write_text(target, json.dumps(payload, ensure_ascii=False, separators=(",", ":")) + "\n")
    size = target.stat().st_size
    print(f"[openngc] OK: {len(objects):,} objects, {len(messier)} Messier ({size / 1_048_576:.2f} MB)")
    return {"path": "reference/openngc.json", "source": ", ".join(used_sources), "rows": len(objects), "bytes": size, "format": "json"}


def build_constellations(out_dir: pathlib.Path, timeout: int) -> dict[str, Any]:
    ref_dir = out_dir / "reference"
    ref_dir.mkdir(parents=True, exist_ok=True)
    print(f"[constellations] Downloading {CONSTELLATION_LINES_URL} ...")
    with _http_open(CONSTELLATION_LINES_URL, timeout=timeout) as resp:
        lines_json = json.loads(resp.read().decode("utf-8", errors="replace"))
    meta_json = None
    try:
        print(f"[constellations] Downloading {CONSTELLATION_META_URL} ...")
        with _http_open(CONSTELLATION_META_URL, timeout=timeout) as resp:
            meta_json = json.loads(resp.read().decode("utf-8", errors="replace"))
    except Exception as exc:
        print(f"[constellations] Metadata skipped ({exc})")
    target = ref_dir / "constellations.json"
    payload = {
        "version": 1,
        "source": CONSTELLATION_LINES_URL,
        "lines": lines_json,
        "meta": meta_json,
    }
    _atomic_write_text(target, json.dumps(payload, ensure_ascii=False, separators=(",", ":")) + "\n")
    size = target.stat().st_size
    count = len(lines_json.get("features", [])) if isinstance(lines_json, dict) else 0
    print(f"[constellations] OK: {count} constellations ({size / 1024:.1f} KB)")
    return {"path": "reference/constellations.json", "source": CONSTELLATION_LINES_URL, "rows": count, "bytes": size, "format": "json"}


def build_globular_clusters(out_dir: pathlib.Path, timeout: int) -> dict[str, Any]:
    ref_dir = out_dir / "reference"
    ref_dir.mkdir(parents=True, exist_ok=True)
    query = (
        "?-source=VII/202/catalog&-oc.form=dec&-out=ID&-out=Name&-out=RAJ2000&-out=DEJ2000"
        "&-out=Rsun&-out=Vt&-out=B-V&-out.max=unlimited"
    )
    print("[globulars] Downloading Harris globular cluster catalog (VII/202/catalog) ...")
    header, rows, source = _fetch_vizier_asu_table(query, max(timeout, 60), "globulars")
    idx = {name: i for i, name in enumerate(header)}
    id_i = idx.get("id", 0)
    ra_i = idx.get("raj2000", idx.get("ra"))
    dec_i = idx.get("dej2000", idx.get("dec"))
    rsun_i = idx.get("rsun")
    mag_i = idx.get("vt", idx.get("vmag"))
    ci_i = idx.get("b-v")
    if ra_i is None or dec_i is None or rsun_i is None:
        raise RuntimeError(f"[globulars] Missing required columns in {header}")
    out_lines: list[bytes] = []
    for cols in rows:
        if len(cols) <= max(ra_i, dec_i, rsun_i):
            continue
        ra = _parse_sexagesimal_deg(cols[ra_i], is_ra=True)
        dec = _parse_sexagesimal_deg(cols[dec_i], is_ra=False)
        try:
            rsun_kpc = float(cols[rsun_i])
        except ValueError:
            continue
        if ra is None or dec is None or rsun_kpc <= 0.0:
            continue
        plx_mas = 1.0 / rsun_kpc
        mag_s = cols[mag_i] if mag_i is not None and mag_i < len(cols) else ""
        ci_s = cols[ci_i] if ci_i is not None and ci_i < len(cols) else ""
        id_s = _csv_escape(cols[id_i]) if id_i < len(cols) else ""
        out_lines.append(f"{id_s},{ra:.6f},{dec:.6f},{plx_mas:.6f},{mag_s},{ci_s}\n".encode("utf-8"))
    target = ref_dir / "globular_clusters.csv.gz"
    size = _write_single_csv_gz(target, b"id,ra,dec,plx,mag,color_index\n", out_lines)
    print(f"[globulars] OK: {len(out_lines)} clusters from {source} ({size / 1024:.1f} KB)")
    return {
        "path": "reference/globular_clusters.csv.gz",
        "source": source,
        "rows": len(out_lines),
        "bytes": size,
        "format": "csv.gz",
        "columns": ["id", "ra", "dec", "plx", "mag", "color_index"],
        "complete": True,
    }


def write_index_html(out_dir: pathlib.Path, manifest: dict[str, Any]) -> None:
    rows_html = []
    for key, info in manifest.get("datasets", {}).items():
        mb = info.get("bytes", 0) / 1_048_576
        rows_html.append(
            f"<tr><td>{html.escape(key)}</td><td><code>{html.escape(str(info.get('path', '')))}</code></td>"
            f"<td>{info.get('rows', 0):,}</td><td>{mb:.2f} Mo</td></tr>"
        )
    doc = f"""<!doctype html>
<html lang="fr">
<head>
  <meta charset="utf-8" />
  <title>Universe Viewer V3 — Miroir astronomique statique</title>
  <style>
    body {{ font-family: system-ui, sans-serif; max-width: 820px; margin: 2rem auto; padding: 0 1rem; color: #e2e8f0; background: #0b1020; }}
    a {{ color: #38bdf8; }}
    table {{ width: 100%; border-collapse: collapse; margin: 1rem 0; }}
    th, td {{ border-bottom: 1px solid #1e293b; padding: 0.5rem; text-align: left; }}
    .meta {{ color: #94a3b8; font-size: 0.9rem; }}
  </style>
</head>
<body>
  <h1>Miroir astronomique statique</h1>
  <p class="meta">Base URL : <code>{html.escape(manifest['baseUrl'])}</code> · Généré le {html.escape(manifest['generatedAt'])} · <a href="manifest.json">manifest.json</a></p>
  <table>
    <thead><tr><th>Catalogue</th><th>Chemin</th><th>Entrées</th><th>Taille</th></tr></thead>
    <tbody>{''.join(rows_html)}</tbody>
  </table>
  <h2>Crédits scientifiques</h2>
  <ul class="meta">
    <li><strong>ESA / Gaia / DPAC</strong> : Gaia Data Release 3 (<em>A&amp;A</em> 674, A1) &amp; QSO candidates.</li>
    <li><strong>ESA Hipparcos</strong> : The Hipparcos and Tycho Catalogues (I/239, ESA SP-1200).</li>
    <li><strong>SDSS DR17</strong> : Sloan Digital Sky Survey SkyServer (SpecPhoto / SpecObj).</li>
    <li><strong>DESI DR1</strong> : Dark Energy Spectroscopic Instrument via NOIRLab Astro Data Lab.</li>
    <li><strong>GLADE+ / Milliquas / 2MRS / 6dFGS / 2dFGRS</strong> : VizieR (CDS Strasbourg) &amp; mirrors.</li>
    <li><strong>OpenNGC / d3-celestial / Harris VII/202</strong> : deep-sky names, 88 IAU constellations, globular clusters.</li>
    <li><strong>IAU WGSN</strong> : IAU Catalog of Star Names.</li>
  </ul>
</body>
</html>
"""
    _atomic_write_text(out_dir / "index.html", doc)


ONLY_CHOICES = (
    "names",
    "hipparcos",
    "gaia",
    "2mrs",
    "6dfgs",
    "2dfgrs",
    "milliquas",
    "sdss-qso",
    "sdss-galaxy",
    "gaia-qso",
    "glade",
    "desi",
    "openngc",
    "constellations",
    "globulars",
)

ONLY_GROUPS: dict[str, tuple[str, ...]] = {
    "reference": ("names", "openngc", "constellations", "globulars"),
    "extragal": (
        "2mrs",
        "6dfgs",
        "2dfgrs",
        "milliquas",
        "sdss-qso",
        "sdss-galaxy",
        "gaia-qso",
        "glade",
        "desi",
    ),
}
ONLY_GROUPS["everything-no-gaia"] = ONLY_GROUPS["reference"] + ("hipparcos",) + ONLY_GROUPS["extragal"]
ONLY_GROUPS["everything"] = ONLY_GROUPS["everything-no-gaia"] + ("gaia",)


def resolve_selected_tasks(only_arg: str, with_gaia: bool) -> list[str]:
    tokens = [tok.strip().lower() for tok in only_arg.split(",") if tok.strip()]
    if not tokens:
        tokens = ["all"]
    tasks: list[str] = []
    for tok in tokens:
        if tok == "all":
            expanded = ["names", "hipparcos"] + (["gaia"] if with_gaia else [])
        elif tok in ONLY_GROUPS:
            expanded = list(ONLY_GROUPS[tok])
        elif tok in ONLY_CHOICES:
            expanded = [tok]
        else:
            valid = ", ".join(sorted(set(ONLY_CHOICES) | set(ONLY_GROUPS.keys()) | {"all"}))
            raise ValueError(f"Unknown --only value '{tok}'. Valid values: {valid}")
        for t in expanded:
            if t not in tasks:
                tasks.append(t)
    return tasks


def main() -> int:
    parser = argparse.ArgumentParser(description="Build a static Universe Viewer V3 astronomical mirror.")
    parser.add_argument("--out", type=pathlib.Path, default=pathlib.Path("."), help="Target output directory (default: current directory)")
    parser.add_argument("--base-url", default=DEFAULT_BASE_URL, help=f"Public base URL (default: {DEFAULT_BASE_URL})")
    parser.add_argument("--profile", choices=sorted(PROFILES.keys()), default="light", help="Mirror profile (default: light)")
    parser.add_argument(
        "--only",
        default="all",
        help="Comma-separated datasets or group (all, reference, extragal, everything-no-gaia, everything, or names,hipparcos,gaia,2mrs,6dfgs,2dfgrs,milliquas,sdss-qso,sdss-galaxy,gaia-qso,glade,desi,openngc,constellations,globulars)",
    )
    parser.add_argument("--gaia-mag-max", type=float, default=None, help="Override Gaia DR3 max G magnitude")
    parser.add_argument("--gaia-plx-snr", type=float, default=None, help="Override Gaia DR3 min parallax_over_error")
    parser.add_argument("--gaia-buckets", type=int, default=None, help="Override number of RA gzipped shards (inode-friendly)")
    parser.add_argument("--gaia-max-partitions", type=int, default=None, help="Stop after N GaiaSource partitions (for testing)")
    parser.add_argument("--gaia-max-gb", type=float, default=120.0, help="Safety disk cap in GB (default: 120)")
    parser.add_argument("--timeout", type=int, default=60, help="HTTP timeout per request in seconds (default: 60)")
    parser.add_argument("--delay-ms", type=int, default=350, help="Delay between TAP/VizieR RA slices in ms (default: 350)")
    parser.add_argument("--max-slices", type=int, default=None, help="Stop after N coarse RA strips per sharded dataset (for testing)")
    parser.add_argument("--continue-on-error", action="store_true", help="Continue building remaining datasets if one remote source fails")
    parser.add_argument("--keep-raw-fits", action="store_true", help="Keep downloaded raw DESI DR1 FITS files after sharding")
    parser.add_argument("--force-htaccess", action="store_true", help="Overwrite existing .htaccess")
    parser.add_argument("--no-htaccess", action="store_true", help="Do not write .htaccess")
    parser.add_argument("--dry-run", action="store_true", help="Print plan without downloading")
    args = parser.parse_args()

    prof = PROFILES[args.profile]
    mag_max = args.gaia_mag_max if args.gaia_mag_max is not None else prof["gaia_mag_max"]
    plx_snr = args.gaia_plx_snr if args.gaia_plx_snr is not None else prof["gaia_plx_snr"]
    buckets = max(1, min(1024, args.gaia_buckets if args.gaia_buckets is not None else prof["gaia_buckets"]))
    out_dir = args.out.resolve()
    tasks = resolve_selected_tasks(args.only, bool(prof["with_gaia"]))

    if args.dry_run:
        print(f"Target dir : {out_dir}")
        print(f"Base URL   : {args.base_url.rstrip('/')}")
        print(f"Profile    : {args.profile}")
        print(f"Tasks      : {', '.join(tasks)}")
        print(f"Options    : htaccess={not args.no_htaccess}, timeout={args.timeout}s, delay={args.delay_ms}ms, max_slices={args.max_slices}")
        if "gaia" in tasks:
            print(f"Gaia filter: G <= {mag_max}, parallax_over_error >= {plx_snr}, shards={buckets}, cap={args.gaia_max_gb} GB")
        return 0

    out_dir.mkdir(parents=True, exist_ok=True)
    if not args.no_htaccess:
        ht = out_dir / ".htaccess"
        if args.force_htaccess or not ht.exists():
            _atomic_write_text(ht, HTACCESS_CONTENT)
            print("[htaccess] Wrote CORS + Accept-Ranges + MIME config")
        else:
            print("[htaccess] Exists already (pass --force-htaccess to overwrite)")

    manifest_path = out_dir / "manifest.json"
    manifest: dict[str, Any] = {
        "version": 1,
        "baseUrl": args.base_url.rstrip("/"),
        "generatedAt": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "datasets": {},
    }
    if manifest_path.exists():
        try:
            old_m = json.loads(manifest_path.read_text(encoding="utf-8"))
            if isinstance(old_m.get("datasets"), dict):
                manifest["datasets"].update(old_m["datasets"])
        except Exception:
            pass

    def flush_manifest() -> None:
        total_bytes, total_files = _dir_bytes_and_files(out_dir)
        manifest["generatedAt"] = dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds")
        manifest["totals"] = {"bytes": total_bytes, "files": total_files}
        _atomic_write_text(manifest_path, json.dumps(manifest, ensure_ascii=False, indent=2) + "\n")
        write_index_html(out_dir, manifest)

    failures: list[tuple[str, str]] = []
    runners: dict[str, Any] = {
        "names": lambda: [("object_names", build_object_names(out_dir))],
        "openngc": lambda: [("openngc", build_openngc(out_dir, args.timeout))],
        "constellations": lambda: [("constellations", build_constellations(out_dir, args.timeout))],
        "globulars": lambda: [("globular_clusters", build_globular_clusters(out_dir, args.timeout))],
        "hipparcos": lambda: [("hipparcos", build_hipparcos(out_dir, args.timeout))],
        "2mrs": lambda: [("twomrs", build_twomrs(out_dir, args.timeout))],
        "6dfgs": lambda: [("sixdfgs", build_sixdfgs(out_dir, args.timeout))],
        "2dfgrs": lambda: [("twodfgrs", build_twodfgrs(out_dir, args.timeout))],
        "milliquas": lambda: [("milliquas", build_milliquas(out_dir, args.timeout, args.delay_ms, args.max_slices))],
        "sdss-qso": lambda: [
            (
                "sdss_qso",
                build_sdss_specobj(out_dir, "sdss_qso", "sdss_qso", "sdss_qso_ra_", "QSO", 16, 15.0, args.timeout, args.delay_ms, args.max_slices),
            )
        ],
        "sdss-galaxy": lambda: [
            (
                "sdss_galaxy",
                build_sdss_specobj(out_dir, "sdss_galaxy", "sdss_galaxy", "sdss_galaxy_ra_", "GALAXY", 32, 5.0, args.timeout, args.delay_ms, args.max_slices),
            )
        ],
        "gaia-qso": lambda: [("gaia_qso", build_gaia_qso(out_dir, args.timeout, args.delay_ms, args.max_slices))],
        "glade": lambda: [("glade_plus", build_glade_plus(out_dir, args.timeout, args.delay_ms, args.max_slices))],
        "desi": lambda: build_desi_dr1_bulk(out_dir, args.timeout, keep_raw_fits=args.keep_raw_fits),
        "gaia": lambda: [
            (
                "gaia_dr3",
                build_gaia_dr3(
                    out_dir=out_dir,
                    profile_name=args.profile,
                    mag_max=mag_max,
                    plx_snr_min=plx_snr,
                    buckets=buckets,
                    max_partitions=args.gaia_max_partitions,
                    max_gb=args.gaia_max_gb,
                ),
            )
        ],
    }

    for task in tasks:
        try:
            for key, info in runners[task]():
                manifest["datasets"][key] = info
                flush_manifest()
        except Exception as exc:
            msg = str(exc)
            failures.append((task, msg))
            print(f"[{task}] ERROR: {msg}", file=sys.stderr)
            if not args.continue_on_error:
                flush_manifest()
                return 1

    flush_manifest()
    total_bytes, total_files = _dir_bytes_and_files(out_dir)
    print(f"[done] {total_files} files, {total_bytes / 1_048_576:.2f} MB in {out_dir}")
    if failures:
        print(f"[warn] {len(failures)} task(s) failed: {', '.join(k for k, _ in failures)}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
