"""Integration tests for Universe Viewer V3 Python bindings (`uv-ffi` / `universe_viewer`)."""

from __future__ import annotations

import math
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import universe_viewer as uv


class UniverseViewerPythonTests(unittest.TestCase):
    def test_models_and_eds_analytical_parity(self) -> None:
        models = uv.list_models()
        self.assertIn("flrw_lcdm", models)
        self.assertIn("tired_light", models)

        cosmo = uv.Cosmology("flrw_lcdm")
        (
            cosmo.set_parameter("H0", 70.0)
            .set_parameter("Or0", 0.0)
            .set_parameter("Ode0", 0.0)
            .set_parameter("Om0", 1.0)
        )
        obs = cosmo.observables_at(1.0)
        expected_dc = (2.0 * 299_792.458 / 70.0) * (1.0 - 1.0 / math.sqrt(2.0))
        self.assertAlmostEqual(obs.comoving_distance_mpc, expected_dc, delta=1e-3)
        self.assertAlmostEqual(obs.luminosity_distance_mpc, expected_dc * 2.0, delta=1e-3)

        batch = cosmo.comoving_distance([0.0, 0.5, 1.0])
        self.assertEqual(batch[0], 0.0)
        self.assertAlmostEqual(batch[2], obs.comoving_distance_mpc, delta=1e-9)

        with self.assertRaises(ValueError):
            uv.Cosmology("nonexistent_model")

    def test_healpix_and_binary_columnar_pipeline(self) -> None:
        pix = uv.ang2pix_ring(3, 1.25, -0.4)
        ra_c, dec_c = uv.pix2ang_ring(3, pix)
        self.assertEqual(uv.ang2pix_ring(3, ra_c, dec_c), pix)
        disc = uv.query_disc(2, 0.0, 0.0, 0.4)
        self.assertGreaterEqual(len(disc), 4)

        csv = b"id,ra_deg,dec_deg,z,mag\nA,10.5,-2.5,0.2,18.1\nB,200.0,35.0,1.5,20.2\n"
        uvc_bytes = uv.convert_catalog_columnar(csv, in_format="csv", out_format="uvcol")
        self.assertTrue(uvc_bytes.startswith(b"UVC1"))

        arrow_bytes = uv.convert_catalog_columnar(uvc_bytes, in_format="uvcol", out_format="arrow")
        self.assertTrue(arrow_bytes.startswith(b"ARROW1"))

        summary = uv.parse_catalog_summary(arrow_bytes, fmt="auto")
        self.assertEqual(summary["count"], 2)
        self.assertAlmostEqual(summary["z_min"], 0.2, places=6)
        self.assertAlmostEqual(summary["z_max"], 1.5, places=6)
        self.assertTrue(summary["has_magnitude"])


if __name__ == "__main__":
    unittest.main()
