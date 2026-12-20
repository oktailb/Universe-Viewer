"""Génère les fixtures de référence numériques à partir d'`astropy.cosmology`.

Usage :
    python validate_astropy.py

Produit `../crates/uv-core/tests/fixtures/astropy_reference.json`, consommé
directement par les tests d'intégration Rust (`cargo test -p uv-core --test models_astropy`).
"""

from __future__ import annotations

import json
from pathlib import Path

import astropy
from astropy.cosmology import FlatLambdaCDM, LambdaCDM, w0waCDM

REDSHIFTS = [0.01, 0.1, 0.5, 1.0, 2.0, 4.0, 10.0]

OUT_PATH = (
    Path(__file__).resolve().parent.parent
    / "crates"
    / "uv-core"
    / "tests"
    / "fixtures"
    / "astropy_reference.json"
)


def sample_case(name: str, cosmo: LambdaCDM | w0waCDM) -> dict:
    points = []
    for z in REDSHIFTS:
        points.append(
            {
                "z": z,
                "comoving_distance_mpc": float(cosmo.comoving_distance(z).to_value("Mpc")),
                "luminosity_distance_mpc": float(cosmo.luminosity_distance(z).to_value("Mpc")),
                "angular_diameter_distance_mpc": float(
                    cosmo.angular_diameter_distance(z).to_value("Mpc")
                ),
                "lookback_time_gyr": float(cosmo.lookback_time(z).to_value("Gyr")),
                "comoving_volume_mpc3": float(cosmo.comoving_volume(z).to_value("Mpc3")),
            }
        )

    return {
        "name": name,
        "H0": float(cosmo.H0.to_value("km / (s Mpc)")),
        "Om0": float(cosmo.Om0),
        "Ode0": float(cosmo.Ode0),
        "Ok0": float(cosmo.Ok0),
        "Or0": float(cosmo.Ogamma0 + cosmo.Onu0),
        "w0": float(getattr(cosmo, "w0", -1.0)),
        "wa": float(getattr(cosmo, "wa", 0.0)),
        "age_gyr": float(cosmo.age(0).to_value("Gyr")),
        "points": points,
    }


def main() -> None:
    # Tcmb0=0 pour comparer d'abord sans rayonnement, puis avec rayonnement (Tcmb0=2.7255 K)
    cases = [
        sample_case(
            "flat_lcdm_no_rad",
            FlatLambdaCDM(H0=67.4, Om0=0.315, Tcmb0=0.0),
        ),
        sample_case(
            "flat_lcdm_planck18_like",
            FlatLambdaCDM(H0=67.4, Om0=0.315, Tcmb0=2.7255, Neff=3.046),
        ),
        sample_case(
            "open_lcdm_k_neg",
            LambdaCDM(H0=70.0, Om0=0.25, Ode0=0.50, Tcmb0=0.0),
        ),
        sample_case(
            "closed_lcdm_k_pos",
            LambdaCDM(H0=70.0, Om0=0.40, Ode0=0.90, Tcmb0=0.0),
        ),
        sample_case(
            "curved_w0wa_cdm",
            w0waCDM(H0=68.0, Om0=0.30, Ode0=0.68, w0=-0.83, wa=-0.75, Tcmb0=0.0),
        ),
    ]

    payload = {
        "astropy_version": astropy.__version__,
        "redshifts": REDSHIFTS,
        "cases": cases,
    }

    OUT_PATH.parent.mkdir(parents=True, exist_ok=True)
    OUT_PATH.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    print(f"Fixtures Astropy {astropy.__version__} écrites dans : {OUT_PATH}")


if __name__ == "__main__":
    main()
