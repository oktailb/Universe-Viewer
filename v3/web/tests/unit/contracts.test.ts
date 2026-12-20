import { describe, expect, it } from "vitest";
import { activeLocale, t } from "../../src/i18n.js";
import { inferCatalogFormat } from "../../src/main.js";
import {
  computeCrossfadeAlphas,
  hexToRgb01,
  hexToRgbaCss,
} from "../../src/renderer/index.js";
import type { ModelSlot, ParameterSpecDto } from "../../src/ui/index.js";

describe("Frontend contracts", () => {
  it("supports A/B model slots and declarative parameter specs", () => {
    const slots: ModelSlot[] = ["A", "B"];
    const spec: ParameterSpecDto = {
      id: "Om0",
      label: "param.om0.label",
      symbol: "Ω_m",
      default_value: 0.315,
      min: 0.0,
      max: 5.0,
      step: 0.01,
    };

    expect(slots).toEqual(["A", "B"]);
    expect(spec.default_value).toBeGreaterThanOrEqual(spec.min);
    expect(spec.default_value).toBeLessThanOrEqual(spec.max);
  });

  it("resolves i18n keys and interpolates parameters from fr.json", () => {
    expect(activeLocale()).toBe("fr");
    expect(t("ui.wasm.status.ready", { version: "0.1.0" })).toContain("0.1.0");
    expect(t("missing.key.fallback")).toBe("missing.key.fallback");
  });

  it("infers catalog formats from file extensions", () => {
    expect(inferCatalogFormat("Burbridge-p.txt")).toBe("ascii_legacy");
    expect(inferCatalogFormat("sdss.CSV")).toBe("csv");
    expect(inferCatalogFormat("Burbridge.xml")).toBe("votable_xml");
    expect(inferCatalogFormat("gaia.vot")).toBe("votable_xml");
  });

  it("computes conservative A/B opacity crossfade without geometric distortion", () => {
    expect(computeCrossfadeAlphas(0)).toEqual({ alphaA: 1, alphaB: 0 });
    expect(computeCrossfadeAlphas(0.25)).toEqual({ alphaA: 1, alphaB: 0.5 });
    expect(computeCrossfadeAlphas(0.5)).toEqual({ alphaA: 1, alphaB: 1 });
    expect(computeCrossfadeAlphas(0.75)).toEqual({ alphaA: 0.5, alphaB: 1 });
    expect(computeCrossfadeAlphas(1)).toEqual({ alphaA: 0, alphaB: 1 });
  });

  it("converts hex display palette colors accurately", () => {
    expect(hexToRgb01("#ff0080")).toEqual([1, 0, 128 / 255]);
    expect(hexToRgbaCss("#00ff00", 0.5)).toBe("rgba(0, 255, 0, 0.5)");
    expect(hexToRgb01("invalid")).toEqual([1, 1, 1]);
  });
});
