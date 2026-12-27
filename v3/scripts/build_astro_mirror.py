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
import os
import pathlib
import re
import sys
import time
import urllib.error
import urllib.request
from typing import Any

DEFAULT_BASE_URL = "https://oktail.org/astro"
USER_AGENT = "UniverseViewerMirrorBuilder/1.0 (+https://oktail.org/astro)"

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
    "https://vizier.cfa.harvard.edu/viz-bin/asu-tsv",
    "http://vizier.china-vo.org/viz-bin/asu-tsv",
    "http://vizier.nao.ac.jp/viz-bin/asu-tsv",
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
<FilesMatch "^(\\.mirror_state\\.json|build_astro_mirror\\.py)$">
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


def repack_gaia_shards(gaia_dir: pathlib.Path) -> None:
    """Rewrites concatenated multi-member `.csv.gz` shards into single-member gzip files."""
    shards = sorted(gaia_dir.glob("gaia_ra_*.csv.gz"))
    print(f"[gaia-dr3] Repacking {len(shards)} shards into single-member gzip files ...")
    for shard in shards:
        tmp = shard.with_suffix(".gz.repack.tmp")
        with gzip.open(shard, "rb") as src, gzip.open(tmp, "wb", compresslevel=6) as dst:
            while True:
                chunk = src.read(1_048_576)
                if not chunk:
                    break
                dst.write(chunk)
        os.replace(tmp, shard)
    print("[gaia-dr3] Repack complete.")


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
    <li><strong>ESA / Gaia / DPAC</strong> : Gaia Data Release 3 (<em>A&amp;A</em> 674, A1).</li>
    <li><strong>ESA Hipparcos</strong> : The Hipparcos and Tycho Catalogues (I/239, ESA SP-1200).</li>
    <li><strong>IAU WGSN</strong> : IAU Catalog of Star Names.</li>
    <li><strong>CDS Strasbourg</strong> : VizieR catalogue service.</li>
  </ul>
</body>
</html>
"""
    _atomic_write_text(out_dir / "index.html", doc)


def main() -> int:
    parser = argparse.ArgumentParser(description="Build a static Universe Viewer V3 astronomical mirror.")
    parser.add_argument("--out", type=pathlib.Path, default=pathlib.Path("."), help="Target output directory (default: current directory)")
    parser.add_argument("--base-url", default=DEFAULT_BASE_URL, help=f"Public base URL (default: {DEFAULT_BASE_URL})")
    parser.add_argument("--profile", choices=sorted(PROFILES.keys()), default="light", help="Mirror profile (default: light)")
    parser.add_argument("--only", choices=("all", "names", "hipparcos", "gaia"), default="all", help="Build only one dataset (default: all)")
    parser.add_argument("--gaia-mag-max", type=float, default=None, help="Override Gaia DR3 max G magnitude")
    parser.add_argument("--gaia-plx-snr", type=float, default=None, help="Override Gaia DR3 min parallax_over_error")
    parser.add_argument("--gaia-buckets", type=int, default=None, help="Override number of RA gzipped shards (inode-friendly)")
    parser.add_argument("--gaia-max-partitions", type=int, default=None, help="Stop after N GaiaSource partitions (for testing)")
    parser.add_argument("--gaia-max-gb", type=float, default=120.0, help="Safety disk cap in GB (default: 120)")
    parser.add_argument("--force-htaccess", action="store_true", help="Overwrite existing .htaccess")
    parser.add_argument("--no-htaccess", action="store_true", help="Do not write .htaccess")
    parser.add_argument("--dry-run", action="store_true", help="Print plan without downloading")
    args = parser.parse_args()

    prof = PROFILES[args.profile]
    mag_max = args.gaia_mag_max if args.gaia_mag_max is not None else prof["gaia_mag_max"]
    plx_snr = args.gaia_plx_snr if args.gaia_plx_snr is not None else prof["gaia_plx_snr"]
    buckets = max(1, min(1024, args.gaia_buckets if args.gaia_buckets is not None else prof["gaia_buckets"]))
    out_dir = args.out.resolve()

    if args.dry_run:
        print(f"Target dir : {out_dir}")
        print(f"Base URL   : {args.base_url.rstrip('/')}")
        print(f"Profile    : {args.profile}")
        print(f"Steps      : htaccess={not args.no_htaccess}, iau_csn=True, hipparcos=True, gaia_dr3={prof['with_gaia']}")
        if prof["with_gaia"]:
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

    if args.only in ("all", "names"):
        manifest["datasets"]["object_names"] = build_object_names(out_dir)
    if args.only in ("all", "hipparcos"):
        manifest["datasets"]["hipparcos"] = build_hipparcos(out_dir)

    if args.only == "gaia" or (args.only == "all" and prof["with_gaia"]):
        manifest["datasets"]["gaia_dr3"] = build_gaia_dr3(
            out_dir=out_dir,
            profile_name=args.profile,
            mag_max=mag_max,
            plx_snr_min=plx_snr,
            buckets=buckets,
            max_partitions=args.gaia_max_partitions,
            max_gb=args.gaia_max_gb,
        )

    total_bytes, total_files = _dir_bytes_and_files(out_dir)
    manifest["generatedAt"] = dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds")
    manifest["totals"] = {"bytes": total_bytes, "files": total_files}
    _atomic_write_text(manifest_path, json.dumps(manifest, ensure_ascii=False, indent=2) + "\n")
    write_index_html(out_dir, manifest)

    print(f"[done] {total_files} files, {total_bytes / 1_048_576:.2f} MB in {out_dir}")
    if not prof["with_gaia"]:
        print("Next step (optional): run `python3 build_astro_mirror.py --profile gaia-bright --gaia-max-partitions 5` to test Gaia DR3 streaming.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
