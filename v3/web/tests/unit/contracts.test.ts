import { describe, expect, it } from "vitest";
import type { ModelSlot, ParameterSpecDto } from "../../src/ui/index.js";

describe("Frontend contracts", () => {
  it("supports A/B model slots and declarative parameter specs", () => {
    const slots: ModelSlot[] = ["A", "B"];
    const spec: ParameterSpecDto = {
      id: "Om0",
      label: "Densité de matière",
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
});
