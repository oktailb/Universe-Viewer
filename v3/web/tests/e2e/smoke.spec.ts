import { expect, test } from "@playwright/test";

test.describe("Universe Viewer V3 — tests fonctionnels", () => {
  test("l'application démarre sans erreur console et monte le viewport", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (err) => errors.push(err.message));

    await page.goto("/");

    await expect(page.getByRole("heading", { name: "Universe Viewer V3" })).toBeVisible();
    await expect(page.getByTestId("uv-viewport")).toBeVisible();

    const status = page.getByTestId("wasm-status");
    await expect(status).toHaveAttribute("data-state", /^(ready|missing-wasm)$/);
    expect(errors).toEqual([]);
  });

  test.skip("charge Burbridge-p.txt et compare ΛCDM vs Lumière fatiguée en mode A/B", async ({
    page,
  }) => {
    // TDD fonctionnel : à activer dès que le chargeur de catalogue et le mode A/B sont câblés.
    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
  });
});
