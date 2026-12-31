import fs from "node:fs";
import path from "node:path";
import { gzipSync } from "node:zlib";
import { expect, test } from "@playwright/test";

const BURBRIDGE_PATH = path.resolve(process.cwd(), "../data/Burbridge-p.txt");
const BURBRIDGE_XML_PATH = path.resolve(process.cwd(), "../data/Burbridge.xml");
const CATALOG_HTML_PATH = path.resolve(process.cwd(), "../data/1000.html");

test.describe("Universe Viewer V3 — tests fonctionnels", () => {
  test("l'application démarre sans erreur console et monte le viewport", async ({ page }) => {
    const pageErrors: string[] = [];
    const consoleErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));
    page.on("console", (msg) => {
      if (msg.type() === "error") {
        consoleErrors.push(msg.text());
      }
    });

    await page.goto("/");

    await expect(page.getByRole("heading", { name: "Universe Viewer V3" })).toBeVisible();
    await expect(page.getByTestId("uv-viewport")).toBeVisible();

    const status = page.getByTestId("wasm-status");
    await expect(status).toHaveAttribute("data-state", "ready");

    // Barre du haut compacte sur une ligne en desktop (sélecteur de langue non étiré).
    const headerBox = await page.locator("header").boundingBox();
    const localeBox = await page.getByTestId("locale-select").boundingBox();
    expect(headerBox).not.toBeNull();
    expect(localeBox).not.toBeNull();
    expect(headerBox!.height).toBeLessThan(60);
    expect(localeBox!.width).toBeLessThan(100);

    // Chargement en 1 clic du catalogue d'exemple intégré (7 236 quasars).
    await page.getByTestId("catalog-sample-btn").click();
    await expect(page.getByTestId("catalog-status")).toContainText("7236");

    // Changement de langue immédiat (FR -> EN -> ES -> FR) sans perte de l'état chargé.
    const modelSelectA = page.getByTestId("model-select-A");
    await expect(modelSelectA).toHaveValue("flrw_lcdm");
    await expect(modelSelectA.locator("option[value='flrw_lcdm']")).toHaveText("FLRW ΛCDM (courbe)");
    const localeSelect = page.getByTestId("locale-select");
    await expect(localeSelect).toHaveValue("fr");
    await localeSelect.selectOption("en");
    await expect(page.getByTestId("diagnostics-toggle")).toHaveText("Graphs");
    await expect(page.getByTestId("catalog-status")).toContainText("7236 objects loaded");
    await expect(modelSelectA.locator("option[value='flrw_lcdm']")).toHaveText("FLRW ΛCDM (curved)");
    await localeSelect.selectOption("es");
    await expect(page.getByTestId("diagnostics-toggle")).toHaveText("Gráficos");
    await localeSelect.selectOption("fr");
    await expect(page.getByTestId("diagnostics-toggle")).toHaveText("Graphes");
    await expect(modelSelectA.locator("option[value='flrw_lcdm']")).toHaveText("FLRW ΛCDM (courbe)");

    // Partage par URL (#scene=...) : génère le hash et restaure l'état au démarrage à froid.
    await page.getByTestId("ab-toggle").check();
    await page.getByTestId("param-input-A-H0").fill("71.5");
    await page.getByTestId("param-input-A-H0").dispatchEvent("change");
    await page.getByTestId("share-link-btn").click();
    await expect(page).toHaveURL(/#scene=/);
    const sharedUrl = page.url();
    await page.goto("about:blank");
    await page.goto(sharedUrl);
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    await expect(page.getByTestId("ab-toggle")).toBeChecked();
    await expect(page.getByTestId("param-input-A-H0")).toHaveValue("71.5");

    expect(pageErrors).toEqual([]);
    expect(consoleErrors).toEqual([]);
  });

  test("affiche la fenêtre À propos avec la version active, la licence MIT et les crédits scientifiques", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    const aboutBtn = page.getByTestId("about-toggle");
    const aboutWin = page.getByTestId("about-window");
    await expect(aboutWin).toBeHidden();

    const cargoToml = fs.readFileSync(path.resolve(process.cwd(), "../Cargo.toml"), "utf8");
    const expectedVersion = cargoToml.match(/^version\s*=\s*"([^"]+)"/m)?.[1] ?? "";
    expect(expectedVersion).not.toBe("");

    await aboutBtn.click();
    await expect(aboutWin).toBeVisible();
    await expect(page.getByTestId("about-version")).toContainText(expectedVersion);
    await expect(page.getByTestId("about-license")).toContainText("MIT");
    await expect(page.getByTestId("about-license")).toContainText("LECOQ Vincent");
    await expect(aboutWin).toContainText("Rémi Lafaye");
    await expect(aboutWin).toContainText("Lionel Spinelli");
    await expect(aboutWin).toContainText("Roland Triay");
    await expect(aboutWin).toContainText("Xavier Laugier");
    await expect(aboutWin).toContainText("Pascal Bonnet");
    await expect(aboutWin).toContainText("Christophe Crotta");

    await page.getByTestId("locale-select").selectOption("en");
    await expect(aboutBtn).toHaveText("About");
    await expect(aboutWin).toContainText("Scientific origin & credits");

    await aboutWin.locator(".floating-close").click();
    await expect(aboutWin).toBeHidden();
    expect(pageErrors).toEqual([]);
  });

  test("charge Burbridge-p.txt, compare A/B, projette en 3D/6 vues et sélectionne par hypercube", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    await page.getByTestId("catalog-file-input").setInputFiles(BURBRIDGE_PATH);
    await expect(page.getByTestId("catalog-status")).toContainText("7236");

    // Onglet Modèles : active A/B puis courbe Ω_k de A.
    await page.getByTestId("ab-toggle").check();
    await expect(page.getByTestId("model-select-B")).toBeVisible();
    await expect(page.getByTestId("ab-mean-diff")).toContainText("%");
    await expect(page.getByTestId("ab-max-diff")).toContainText("%");

    // Onglet Vue & Repère : projection 3D désactivée sur espace plat, puis activée si Ω_k != 0.
    await page.getByTestId("tab-view").click();
    const proj3dSelect = page.getByTestId("projection-3d-select");
    await expect(proj3dSelect).toBeDisabled();
    await expect(page.getByTestId("projection-3d-flat-hint")).toBeVisible();

    await page.getByTestId("tab-models").click();
    await page.getByTestId("param-input-A-Ok0").fill("-0.4");
    await page.getByTestId("param-input-A-Ok0").dispatchEvent("change");

    await page.getByTestId("tab-view").click();
    await expect(proj3dSelect).toBeEnabled();
    await proj3dSelect.selectOption("stereographic");

    // Cône isotrope & bascule vers les 6 projections.
    await page.getByTestId("isotropic-toggle").check();
    await expect(page.getByTestId("iso-params")).toBeVisible();

    await page.getByTestId("view-mode-select").selectOption("six");
    await expect(page.getByTestId("six-views")).toBeVisible();
    const firstCanvas = page.getByTestId("six-views").locator("canvas").first();
    await expect(firstCanvas).toBeVisible();

    // Onglet Sélection : hypercube 4D + mode isoler.
    await page.getByTestId("tab-analysis").click();
    const isolateToggle = page.getByTestId("selection-isolate-toggle");
    await expect(isolateToggle).toBeDisabled();

    await page.getByTestId("selection-mode-toggle").check();
    const box = await firstCanvas.boundingBox();
    expect(box).not.toBeNull();
    if (box) {
      await page.mouse.move(box.x + box.width * 0.25, box.y + box.height * 0.25);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width * 0.75, box.y + box.height * 0.75);
      await page.mouse.up();
    }
    await expect(page.getByTestId("selection-count")).toContainText("/ 7236");
    await expect(isolateToggle).toBeEnabled();
    await isolateToggle.check();
    await expect(isolateToggle).toBeChecked();

    const selJsonBtn = page.getByTestId("selection-export-json-btn");
    await expect(selJsonBtn).toBeEnabled();
    const [dlSelJson] = await Promise.all([
      page.waitForEvent("download"),
      selJsonBtn.click(),
    ]);
    expect(dlSelJson.suggestedFilename()).toMatch(/^universe_catalog_selection_\d+\.json$/);

    await page.getByTestId("selection-clear-btn").click();
    await expect(isolateToggle).not.toBeChecked();
    await expect(isolateToggle).toBeDisabled();
    await expect(page.getByTestId("selection-clear-btn")).toBeDisabled();

    // Règle géodésique (2 clics) : mesure entre deux points sur six-view-0.
    const rulerToggle = page.getByTestId("ruler-mode-toggle");
    await rulerToggle.check();
    await expect(page.getByTestId("selection-mode-toggle")).not.toBeChecked();

    const clickPaintedObject = async (preferRightHalf: boolean): Promise<void> => {
      const target = await firstCanvas.evaluate((canvas, rightHalf) => {
        const c = canvas as HTMLCanvasElement;
        const ctx = c.getContext("2d");
        if (!ctx) return null;
        const { width, height } = c;
        const data = ctx.getImageData(0, 0, width, height).data;
        const rect = c.getBoundingClientRect();
        const xStart = rightHalf ? Math.floor(width * 0.55) : Math.floor(width * 0.15);
        const xEnd = rightHalf ? Math.floor(width * 0.85) : Math.floor(width * 0.45);
        for (let y = Math.floor(height * 0.2); y < Math.floor(height * 0.8); y += 2) {
          for (let x = xStart; x < xEnd; x += 2) {
            const idx = (y * width + x) * 4;
            // Detect bright blue/amber catalog dots against dark background.
            if (data[idx + 2] > 140 || data[idx] > 140) {
              return {
                cx: rect.left + (x / width) * rect.width,
                cy: rect.top + (y / height) * rect.height,
              };
            }
          }
        }
        return null;
      }, preferRightHalf);
      expect(target).not.toBeNull();
      if (target) {
        await page.mouse.click(target.cx, target.cy);
      }
    };

    await clickPaintedObject(false);
    await expect(page.getByTestId("ruler-readout")).toContainText("RA=");
    await clickPaintedObject(true);
    await expect(page.getByTestId("ruler-readout")).toContainText("Mpc");
    await page.getByTestId("ruler-clear-btn").click();
    await expect(page.getByTestId("ruler-clear-btn")).toBeDisabled();

    // Histogramme N(z) vs prédiction isotrope et corrélation de paires ξ(r) dans Graphes sur Burbridge-p.txt.
    await page.getByTestId("diagnostics-toggle").click();
    await page.getByTestId("diagnostics-kind-select").selectOption("redshift_hist");
    await expect(page.getByTestId("diagnostics-status")).toContainText("7236");
    await page.getByTestId("diagnostics-kind-select").selectOption("correlation_xi");
    await expect(page.getByTestId("diagnostics-status")).toContainText("7236");
    await expect(page.getByTestId("diagnostics-status")).toContainText("σ");

    // Export PNG et vectoriel SVG (vues, diagnostics) + impression PDF + catalogue VOTable (.vot).
    const [dlView] = await Promise.all([
      page.waitForEvent("download"),
      page.getByTestId("export-png-btn").click(),
    ]);
    expect(dlView.suggestedFilename()).toBe("universe_six_views.png");

    const [dlViewSvg] = await Promise.all([
      page.waitForEvent("download"),
      page.getByTestId("export-svg-btn").click(),
    ]);
    expect(dlViewSvg.suggestedFilename()).toBe("universe_six_views.svg");

    const [dlDiag] = await Promise.all([
      page.waitForEvent("download"),
      page.getByTestId("diagnostics-export-png-btn").click(),
    ]);
    expect(dlDiag.suggestedFilename()).toBe("universe_diagnostic_correlation_xi.png");

    const [dlDiagSvg] = await Promise.all([
      page.waitForEvent("download"),
      page.getByTestId("diagnostics-export-svg-btn").click(),
    ]);
    expect(dlDiagSvg.suggestedFilename()).toBe("universe_diagnostic_correlation_xi.svg");

    const [dlVot] = await Promise.all([
      page.waitForEvent("download"),
      page.getByTestId("catalog-export-votable-btn").click(),
    ]);
    expect(dlVot.suggestedFilename()).toBe("universe_catalog_7236.vot");

    await page.evaluate(() => {
      (window as unknown as { __uvPrintCount?: number }).__uvPrintCount = 0;
      window.print = () => {
        (window as unknown as { __uvPrintCount?: number }).__uvPrintCount =
          ((window as unknown as { __uvPrintCount?: number }).__uvPrintCount ?? 0) + 1;
      };
    });
    await page.getByTestId("export-pdf-btn").click();
    await expect
      .poll(() =>
        page.evaluate(() => (window as unknown as { __uvPrintCount?: number }).__uvPrintCount ?? 0),
      )
      .toBe(1);
    await expect(page.locator("#print-export-sheet [data-testid='complete-report-doc']")).toHaveCount(1);
    await expect(page.locator("#print-export-sheet figure > svg")).toHaveCount(3);
    await expect(page.locator("#print-export-sheet")).toContainText("299792.458");
    await expect(page.locator("#print-export-sheet")).toContainText("7236");
    await expect(page.locator("#print-export-sheet")).toContainText("V/V_max");
    await expect(page.locator("#print-export-sheet .eq-block")).toHaveCount(2);

    // Sélectionne un modèle cosmologique ajouté (Janus) dans le sélecteur principal et vérifie ses équations dans le PDF.
    await page.getByTestId("tab-models").click();
    await expect(page.locator("[data-testid='model-select-A'] option[value='janus']")).toHaveCount(1);
    await expect(page.locator("[data-testid='model-select-A'] option[value='dgp']")).toHaveCount(1);
    await page.getByTestId("model-select-A").selectOption("janus");
    await expect(page.getByTestId("model-params-A")).toContainText("q₀");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    await page.getByTestId("export-pdf-btn").click();
    await expect
      .poll(() =>
        page.evaluate(() => (window as unknown as { __uvPrintCount?: number }).__uvPrintCount ?? 0),
      )
      .toBe(2);
    await expect(page.locator("#print-export-sheet")).toContainText("D'Agostini");
    await expect(page.locator("#print-export-sheet .eq-block .math-sqrt")).toHaveCount(1);

    expect(pageErrors).toEqual([]);
  });

  test("affiche toutes les courbes de diagnostic et applique le Sandbox au slot B sans écraser A", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    // Fenêtre Diagnostics : distance, temps de regard, a(t) et 1/sqrt(P(a)).
    await page.getByTestId("diagnostics-toggle").click();
    await expect(page.getByTestId("diagnostics-window")).toBeVisible();
    const diagCanvas = page.getByTestId("diagnostics-canvas");
    // Resizing the diagnostics window must immediately redraw cached plots without blanking.
    await page.getByTestId("diagnostics-window").evaluate((el) => {
      el.style.width = "600px";
      el.style.height = "500px";
    });
    await expect
      .poll(async () =>
        diagCanvas.evaluate((c) => {
          const canvas = c as HTMLCanvasElement;
          const ctx = canvas.getContext("2d");
          if (!ctx || canvas.width < 480) return 0;
          const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
          let bright = 0;
          for (let i = 0; i < data.length; i += 4) {
            if (data[i] > 30 || data[i + 1] > 30 || data[i + 2] > 30) bright += 1;
          }
          return bright;
        }),
      )
      .toBeGreaterThan(50);
    const kindSelect = page.getByTestId("diagnostics-kind-select");
    for (const kind of ["distance", "lookback", "scale_factor", "integrand", "volume_distortion"]) {
      await kindSelect.selectOption(kind);
      await expect(page.getByTestId("diagnostics-status")).toHaveText("");
    }
    await kindSelect.selectOption("radial_homogeneity");
    await expect(page.getByTestId("diagnostics-bins")).toBeVisible();
    await expect(page.getByTestId("diagnostics-selection-only")).toBeVisible();
    await kindSelect.selectOption("distance");
    await expect(page.getByTestId("diagnostics-rmax")).toBeHidden();
    await expect(page.getByTestId("diagnostics-bins")).toBeHidden();
    await expect(page.getByTestId("diagnostics-selection-only")).toBeHidden();
    const selBox = await kindSelect.boundingBox();
    expect(selBox?.width ?? 0).toBeGreaterThan(150);

    // Carte thermique 2D ξ(r_⊥, r_∥) avec contrôle du nombre de classes et r_max.
    await kindSelect.selectOption("correlation_xi_2d");
    await expect(page.getByTestId("diagnostics-rmax")).toBeVisible();
    await expect(page.getByTestId("diagnostics-bins")).toBeVisible();
    await expect(page.getByTestId("diagnostics-selection-only")).toBeVisible();
    await expect(page.getByTestId("diagnostics-status")).not.toHaveText("");
    await kindSelect.selectOption("distance");

    // Mode multi-courbes simultanées : grille 2×2 + export SVG multi-panneaux.
    await page.getByTestId("diagnostics-multi-toggle").check();
    await expect(page.getByTestId("diagnostics-multi-chips")).toBeVisible();
    await expect(kindSelect).toBeHidden();
    const [dlMultiSvg] = await Promise.all([
      page.waitForEvent("download"),
      page.getByTestId("diagnostics-export-svg-btn").click(),
    ]);
    expect(dlMultiSvg.suggestedFilename()).toBe("universe_diagnostic_multi.svg");
    await page.getByTestId("diagnostics-multi-toggle").uncheck();
    await expect(kindSelect).toBeVisible();

    // Fenêtre Sandbox : ouverte par-dessus Diagnostics, aperçu WYSIWYG en direct, insertion de symboles et application sur B sans écraser A.
    await page.getByTestId("sandbox-toggle").click();
    await expect(page.getByTestId("sandbox-window")).toBeVisible();
    const wysiwyg = page.getByTestId("sandbox-wysiwyg");
    await expect(wysiwyg).toBeVisible();
    await expect(wysiwyg).toContainText("E(z)");
    await expect(wysiwyg.locator(".math-integral")).toHaveCount(1);

    await page.getByTestId("sandbox-expr").fill("sqrt(1 + z) / 2");
    await expect(wysiwyg.locator(".math-sqrt")).toHaveCount(1);
    await expect(wysiwyg.locator(".math-frac")).toHaveCount(3);

    await page.getByTestId("sandbox-expr").fill("(1 + z)^1.5");
    await page.getByTestId("sandbox-chip-pi").click();
    await expect(page.getByTestId("sandbox-expr")).toHaveValue("(1 + z)^1.5pi");
    await page.getByTestId("sandbox-expr").fill("(1 + z)^1.5");

    await page.getByTestId("sandbox-target-slot").selectOption("B");
    await page.getByTestId("sandbox-apply").click();

    await expect(page.getByTestId("ab-toggle")).toBeChecked();
    await expect(page.getByTestId("model-select-A")).toHaveValue("flrw_lcdm");
    await expect(page.getByTestId("model-select-B")).toHaveValue("sandbox_custom_b");
    await expect(page.getByTestId("model-params-B")).toContainText("H₀");

    // Cloner un modèle de la liste principale (DGP) dans le Sandbox comme template et exporter en JSON.
    await page.getByTestId("sandbox-template-select").selectOption("dgp");
    await page.getByTestId("sandbox-template-load").click();
    await expect(wysiwyg).toContainText("E(z)");
    await expect(page.getByTestId("sandbox-expr")).toHaveValue(/orc/);
    const [dlTemplateJson] = await Promise.all([
      page.waitForEvent("download"),
      page.getByTestId("sandbox-export-btn").click(),
    ]);
    expect(dlTemplateJson.suggestedFilename()).toBe("sandbox_model.json");
    await expect(page.getByTestId("sandbox-json")).toHaveValue(/"Om0"/);

    expect(pageErrors).toEqual([]);
  });

  test("importe des catalogues TSV compressés (.tsv.gz) et JSON par glisser-déposer", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    const tsv = "targetid\tra\tdec\tzspec\tmag\nDESI-1\t10.5\t-5.2\t1.15\t19.4\nDESI-2\t22.0\t12.4\t2.05\t20.1\n";
    await page.getByTestId("catalog-file-input").setInputFiles({
      name: "desi_sample.tsv.gz",
      mimeType: "application/gzip",
      buffer: gzipSync(Buffer.from(tsv, "utf-8")),
    });
    await expect(page.getByTestId("catalog-status")).toContainText("2");

    const jsonCatalog = JSON.stringify([
      { source_id: "J1", ra: 15.0, dec: 1.0, zbest: 0.4, rmag: 18.2 },
      { source_id: "J2", ra: 30.0, dec: -2.0, zbest: 0.9, rmag: 19.0 },
      { source_id: "J3", ra: 45.0, dec: 3.0, zbest: 1.7, rmag: 19.8 },
    ]);
    const dataTransfer = await page.evaluateHandle((payload: string) => {
      const dt = new DataTransfer();
      dt.items.add(new File([payload], "milliquas.json", { type: "application/json" }));
      return dt;
    }, jsonCatalog);
    await page.getByTestId("uv-app").dispatchEvent("drop", { dataTransfer });
    await expect(page.getByTestId("catalog-status")).toContainText("3");

    // Table binaire FITS compressée (.fits.gz).
    const padFitsHeader = (cards: string[]): Buffer => {
      const blocks = Math.ceil((cards.length + 1) / 36) * 2880;
      const out = Buffer.alloc(blocks, 0x20);
      cards.forEach((c, i) => out.write(c.slice(0, 80), i * 80, "ascii"));
      out.write("END", cards.length * 80, "ascii");
      return out;
    };
    const rowData = Buffer.alloc(2880, 0);
    rowData.writeDoubleBE(120.0, 0);
    rowData.writeFloatBE(-15.0, 8);
    rowData.writeFloatBE(1.42, 12);
    const fitsBuffer = Buffer.concat([
      padFitsHeader(["SIMPLE  =                    T", "BITPIX  =                    8", "NAXIS   =                    0"]),
      padFitsHeader([
        "XTENSION= 'BINTABLE'",
        "BITPIX  =                    8",
        "NAXIS   =                    2",
        "NAXIS1  =                   16",
        "NAXIS2  =                    1",
        "PCOUNT  =                    0",
        "GCOUNT  =                    1",
        "TFIELDS =                    3",
        "TTYPE1  = 'RA      '",
        "TFORM1  = '1D      '",
        "TTYPE2  = 'DEC     '",
        "TFORM2  = '1E      '",
        "TTYPE3  = 'Z       '",
        "TFORM3  = '1E      '",
      ]),
      rowData,
    ]);
    await page.getByTestId("catalog-file-input").setInputFiles({
      name: "survey_sample.fits.gz",
      mimeType: "application/gzip",
      buffer: gzipSync(fitsBuffer),
    });
    await expect(page.getByTestId("catalog-status")).toContainText("1");

    expect(pageErrors).toEqual([]);
  });

  test("importe un catalogue SDSS DR17 en ligne sans compte (réponse HTTP simulée)", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    let sliceHits = 0;
    await page.route("https://skyserver.sdss.org/**", async (route) => {
      sliceHits += 1;
      // Simulate a transient 503 on slice 2's first attempt before succeeding.
      if (sliceHits === 2) {
        await route.fulfill({ status: 503, body: "Service Unavailable" });
        return;
      }
      await route.fulfill({
        status: 200,
        contentType: "text/csv; charset=utf-8",
        body: `#Table1\nobjid,ra,dec,z\n12376${sliceHits}1,180.1,0.2,1.12\n12376${sliceHits}2,180.3,-0.4,1.87\n`,
      });
    });

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    await page.getByTestId("online-catalog-toggle").click();
    await expect(page.getByTestId("online-catalog-window")).toBeVisible();
    const hasHorizOverflow = await page.getByTestId("online-catalog-window").evaluate((win) => {
      const body = win.querySelector(".floating-body") as HTMLElement | null;
      return win.scrollWidth > win.clientWidth + 1 || (body ? body.scrollWidth > body.clientWidth + 1 : false);
    });
    expect(hasHorizOverflow).toBe(false);
    await expect(page.getByTestId("online-limit-input")).not.toHaveAttribute("max");
    const onlineSources = await page
      .getByTestId("online-source-select")
      .locator("option")
      .evaluateAll((opts) => opts.map((o) => (o as HTMLOptionElement).value));
    expect(onlineSources).toEqual(
      expect.arrayContaining([
        "sdss_qso",
        "sdss_galaxy",
        "milliquas_qso",
        "glade_plus",
        "twomrs_galaxy",
        "sixdfgs_galaxy",
        "twodfgrs_galaxy",
        "desi_dr1_galaxy",
        "desi_dr1_qso",
        "simbad_extragal",
        "gaia_qso",
      ]),
    );
    await page.getByTestId("online-limit-input").fill("100");
    await page.getByTestId("online-settings").locator("summary").click();
    await page.getByTestId("online-slice-size-input").fill("50");
    await page.getByTestId("online-delay-input").fill("20");
    await page.getByTestId("online-fetch-btn").click();

    await expect(page.getByTestId("online-progress")).toBeVisible();
    await expect(page.getByTestId("online-status")).toContainText("2 tranche");
    await expect(page.getByTestId("catalog-status")).toContainText("4");
    expect(sliceHits).toBe(3);

    // Export local .csv.gz and verify IndexedDB cache persistence across full page reload.
    const downloadPromise = page.waitForEvent("download");
    await page.getByTestId("catalog-export-btn").click();
    const download = await downloadPromise;
    expect(download.suggestedFilename()).toMatch(/\.csv(\.gz)?$/);

    await page.reload();
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    const cacheRestoreBtn = page.getByTestId("catalog-cache-restore-btn");
    await expect(cacheRestoreBtn).toBeVisible();
    await expect(cacheRestoreBtn).toContainText("4");
    await cacheRestoreBtn.click();
    await expect(page.getByTestId("catalog-status")).toContainText("4");

    // Simulation d'une session interrompue (tranche 1/2 en cache), reprise sans doublons à la tranche 2/2.
    await page.evaluate(async () => {
      const dbReq = indexedDB.open("uv_v3_catalog_cache", 1);
      const db = await new Promise<IDBDatabase>((resolve, reject) => {
        dbReq.onsuccess = () => resolve(dbReq.result);
        dbReq.onerror = () => reject(dbReq.error);
      });
      const csv = new TextEncoder().encode("id,ra_deg,dec_deg,z,mag\n1237611,180.1,0.2,1.12,\n");
      const tx = db.transaction("catalogs", "readwrite");
      tx.objectStore("catalogs").put({
        key: "latest",
        filename: "partial.csv",
        format: "csv",
        bytes: csv,
        objectCount: 1,
        savedAtIso: new Date().toISOString(),
        syncState: {
          version: 1,
          params: {
            source: "sdss_qso",
            raDeg: 180,
            decDeg: 0,
            radiusDeg: 30,
            zMin: 0.1,
            zMax: 3.5,
            limit: 100,
            sliceSize: 50,
            delayMs: 10,
            timeoutSec: 25,
            sliceMode: "auto",
          },
          completedSlices: 1,
          totalSlices: 2,
          loadedObjects: 1,
          savedAtIso: new Date().toISOString(),
        },
      });
      await new Promise<void>((resolve) => {
        tx.oncomplete = () => {
          db.close();
          resolve();
        };
      });
    });

    await page.reload();
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    await page.getByTestId("catalog-cache-restore-btn").click();
    await expect(page.getByTestId("catalog-status")).toContainText("1");
    await page.getByTestId("online-catalog-toggle").click();
    const resumeBtn = page.getByTestId("online-resume-btn");
    await expect(resumeBtn).toBeVisible();
    await expect(resumeBtn).toContainText("2/2");

    sliceHits = 0;
    await page.unroute("https://skyserver.sdss.org/**");
    await page.route("https://skyserver.sdss.org/**", async (route) => {
      sliceHits += 1;
      await route.fulfill({
        status: 200,
        contentType: "text/csv; charset=utf-8",
        // Contains 1 duplicate ID (1237611) + 1 new ID (999999) to verify deduplication on resume.
        body: "#Table1\nobjid,ra,dec,z\n1237611,180.1,0.2,1.12\n999999,181.0,1.0,1.50\n",
      });
    });
    await resumeBtn.click();
    await expect(page.getByTestId("catalog-status")).toContainText("2");
    expect(sliceHits).toBe(1);

    // Reset sync & IndexedDB cache clears restore button and resume relics across page reload.
    await page.getByTestId("online-reset-btn").click();
    await expect(resumeBtn).toBeHidden();
    await expect(cacheRestoreBtn).toBeHidden();
    await page.reload();
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    await expect(page.getByTestId("catalog-cache-restore-btn")).toBeHidden();

    expect(pageErrors).toEqual([]);
  });

  test("streame des tuiles caméra HEALPix avec garde-fou diagnostics et échantillon stratifié 4π", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.route("https://skyserver.sdss.org/**", async (route) => {
      const url = new URL(route.request().url());
      const sql = url.searchParams.get("cmd") ?? "";
      if (sql.includes("COUNT(*)")) {
        await route.fulfill({
          status: 200,
          contentType: "text/csv; charset=utf-8",
          body: "n\n500000\n",
        });
        return;
      }
      const coneMatch = /fDistanceArcMinEq\(([-0-9.]+),\s*([-0-9.]+),\s*ra,\s*dec\)/.exec(sql);
      const zMatch = /z\s*>=\s*([0-9.]+)\s+AND\s+z\s*<\s*([0-9.]+)/.exec(sql);
      const ra = coneMatch ? Number(coneMatch[1]) : 180;
      const dec = coneMatch ? Number(coneMatch[2]) : 0;
      const zMid = zMatch ? 0.5 * (Number(zMatch[1]) + Number(zMatch[2])) : 0.35;
      await route.fulfill({
        status: 200,
        contentType: "text/csv; charset=utf-8",
        body: `objid,ra,dec,z\nT_${ra.toFixed(1)}_${zMid.toFixed(2)},${ra},${dec},${zMid}\n`,
      });
    });

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    await page.getByTestId("online-catalog-toggle").click();
    await page.getByTestId("online-source-select").selectOption("sdss_galaxy");
    await page.getByTestId("online-zmin-input").fill("0.1");
    await page.getByTestId("online-zmax-input").fill("0.5");
    await page.getByTestId("online-settings").locator("summary").click();
    await page.getByTestId("online-delay-input").fill("0");

    await page.getByTestId("online-stream-btn").click();
    await expect(page.getByTestId("online-tile-stats")).toBeVisible({ timeout: 10000 });
    await expect(page.getByTestId("online-tile-stats")).toContainText("tuile(s)");
    await page.getByTestId("online-catalog-toggle").click();

    // Enable scalar colormap in 3D tiled mode, then switch to 6 views: colors and hypercube selection must keep working.
    await page.getByTestId("colors-toggle").click();
    await page.getByTestId("color-by-select").selectOption("redshift");
    await expect(page.getByTestId("color-legend")).toBeVisible();

    await page.getByTestId("tab-view").click();
    await page.getByTestId("view-mode-select").selectOption("six");
    await expect(page.getByTestId("six-views")).toBeVisible();
    await expect(page.getByTestId("color-legend")).toBeVisible();
    await expect(page.getByTestId("color-legend")).toContainText("z");

    await page.getByTestId("colors-toggle").click();

    await page.getByTestId("tab-analysis").click();
    await page.getByTestId("selection-mode-toggle").check();
    const sixCanvas = page.getByTestId("six-views").locator("canvas").first();
    const box = await sixCanvas.boundingBox();
    expect(box).not.toBeNull();
    if (box) {
      await page.mouse.move(box.x + box.width * 0.05, box.y + box.height * 0.05);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width * 0.95, box.y + box.height * 0.95);
      await page.mouse.up();
    }
    await expect(page.getByTestId("selection-count")).toContainText("/");
    await expect(page.getByTestId("selection-isolate-toggle")).toBeEnabled();
    await page.getByTestId("selection-clear-btn").click();
    await page.getByTestId("selection-mode-toggle").uncheck();
    await page.getByTestId("tab-view").click();
    await page.getByTestId("view-mode-select").selectOption("morph");

    // Open diagnostics on N(z): global statistics must be guarded until a stratified sample is loaded.
    await page.getByTestId("diagnostics-toggle").click();
    await page.getByTestId("diagnostics-kind-select").selectOption("redshift_hist");
    const guardBanner = page.getByTestId("diagnostics-tiled-guard");
    await expect(guardBanner).toBeVisible();
    await expect(guardBanner).toContainText("biaisées");
    await expect(page.getByTestId("diagnostics-status")).toContainText("Chargez un catalogue");

    await page.getByTestId("diagnostics-stratified-btn").click();
    await expect(guardBanner).toContainText("indépendant du rendu caméra", { timeout: 10000 });
    await expect(page.getByTestId("diagnostics-status")).not.toContainText("Chargez un catalogue");

    await page.getByTestId("diagnostics-toggle").click();
    await page.getByTestId("online-catalog-toggle").click();
    await page.getByTestId("online-reset-btn").click();
    await expect(page.getByTestId("online-tile-stats")).toBeHidden();
    expect(pageErrors).toEqual([]);
  });

  test("charge Burbridge.xml réel et affiche les détails d'erreur i18n sur fichier invalide", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    await page.getByTestId("catalog-file-input").setInputFiles(BURBRIDGE_XML_PATH);
    await expect(page.getByTestId("catalog-status")).toContainText("7237");

    await page.getByTestId("catalog-file-input").setInputFiles(CATALOG_HTML_PATH);
    await expect(page.getByTestId("catalog-status")).toContainText("1000");

    await page.getByTestId("catalog-file-input").setInputFiles({
      name: "broken.xml",
      mimeType: "application/xml",
      buffer: Buffer.from("<NOT_A_VOTABLE/>", "utf-8"),
    });
    const status = page.getByTestId("wasm-status");
    await expect(status).toHaveAttribute("data-state", "error");
    await expect(status).toContainText("votable_xml");
    await expect(status).not.toContainText("{detail}");

    // Fenêtre Couleurs : coloration par redshift, échelle log, taille/opacité, additif et légende en 3D + 6 vues.
    await page.getByTestId("catalog-file-input").setInputFiles(CATALOG_HTML_PATH);
    await expect(page.getByTestId("catalog-status")).toContainText("1000");

    await page.getByTestId("colors-toggle").click();
    await expect(page.getByTestId("colors-window")).toBeVisible();
    await page.getByTestId("color-by-select").selectOption("redshift");
    const legend = page.getByTestId("color-legend");
    await expect(legend).toBeVisible();
    await expect(legend).toContainText("z");

    await page.getByTestId("colormap-select").selectOption("viridis");
    await page.getByTestId("color-scale-select").selectOption("log");
    await page.getByTestId("point-size-input").fill("3.6");
    await page.getByTestId("point-size-input").dispatchEvent("input");
    await page.getByTestId("point-opacity-input").fill("0.35");
    await page.getByTestId("point-opacity-input").dispatchEvent("input");
    await page.getByTestId("additive-blend-toggle").check();

    await page.getByTestId("tab-view").click();
    await page.getByTestId("view-mode-select").selectOption("six");
    await expect(page.getByTestId("six-views")).toBeVisible();

    // Persistance des réglages Couleurs après rechargement, puis réinitialisation.
    await page.reload();
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    await page.getByTestId("colors-toggle").click();
    await expect(page.getByTestId("color-by-select")).toHaveValue("redshift");
    await expect(page.getByTestId("colormap-select")).toHaveValue("viridis");
    await expect(page.getByTestId("additive-blend-toggle")).toBeChecked();

    await page.getByTestId("color-reset-btn").click();
    await expect(page.getByTestId("color-by-select")).toHaveValue("solid");
    await expect(legend).toBeHidden();
    await expect(page.getByTestId("additive-blend-toggle")).not.toBeChecked();

    expect(pageErrors).toEqual([]);
  });

  test("zoome, déplace (pan) et réinitialise par double-clic en vue 3D et mode 6 vues", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    await page.getByTestId("catalog-file-input").setInputFiles(CATALOG_HTML_PATH);
    await expect(page.getByTestId("catalog-status")).toContainText("1000");

    // 1) Vue 3D : zoom molette, déplacement (Ctrl + glisser / bouton droit), puis double-clic reset.
    const viewport = page.getByTestId("uv-viewport");
    const vpBox = await viewport.boundingBox();
    expect(vpBox).not.toBeNull();
    if (vpBox) {
      const vpBefore = await viewport.screenshot();
      const cx = vpBox.x + vpBox.width / 2;
      const cy = vpBox.y + vpBox.height / 2;
      await page.mouse.move(cx, cy);
      await page.mouse.wheel(0, -360);
      await page.keyboard.down("Control");
      await page.mouse.down();
      await page.mouse.move(cx + 80, cy - 40, { steps: 6 });
      await page.mouse.up();
      await page.keyboard.up("Control");
      const vpMoved = await viewport.screenshot();
      expect(Buffer.compare(vpMoved, vpBefore)).not.toBe(0);
      await page.mouse.dblclick(cx, cy);
      const vpReset = await viewport.screenshot();
      expect(Buffer.compare(vpReset, vpBefore)).toBe(0);
    }

    // 2) Mode 6 vues : zoom molette + pan sur Edge 1 (x, t) synchronise les vues partageant x ou t
    // (ex. Edge 2 (y, t) et Front 1 (x, z)), laisse Front 3 (y, z) intacte, et double-clic réinitialise tout.
    await page.getByTestId("tab-view").click();
    await page.getByTestId("view-mode-select").selectOption("six");
    await expect(page.getByTestId("six-views")).toBeVisible();
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    const tile0 = page.getByTestId("six-view-0");
    const tile1 = page.getByTestId("six-view-1");
    const tile3 = page.getByTestId("six-view-3");
    const tile5 = page.getByTestId("six-view-5");
    await expect(tile0).toBeVisible();
    const initial0 = await tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
    const initial1 = await tile1.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
    const initial3 = await tile3.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
    const initial5 = await tile5.evaluate((el) => (el as HTMLCanvasElement).toDataURL());

    const tileBox = await tile0.boundingBox();
    expect(tileBox).not.toBeNull();
    if (tileBox) {
      const tx = tileBox.x + tileBox.width * 0.6;
      const ty = tileBox.y + tileBox.height * 0.4;
      await page.mouse.move(tx, ty);
      await page.mouse.wheel(0, -480);
      const zoomed0 = await tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      const zoomed1 = await tile1.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      const zoomed3 = await tile3.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      const zoomed5 = await tile5.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      expect(zoomed0).not.toBe(initial0);
      expect(zoomed1).not.toBe(initial1);
      expect(zoomed3).not.toBe(initial3);
      expect(zoomed5).toBe(initial5);

      await page.keyboard.down("Control");
      await page.mouse.down();
      await page.mouse.move(tx + 60, ty + 35, { steps: 6 });
      await page.mouse.up();
      await page.keyboard.up("Control");
      const panned0 = await tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      const panned1 = await tile1.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      const panned3 = await tile3.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      const panned5 = await tile5.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      expect(panned0).not.toBe(zoomed0);
      expect(panned1).not.toBe(zoomed1);
      expect(panned3).not.toBe(zoomed3);
      expect(panned5).toBe(initial5);

      await page.mouse.dblclick(tx, ty);
      const reset0 = await tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      const reset1 = await tile1.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      const reset3 = await tile3.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      expect(reset0).toBe(initial0);
      expect(reset1).toBe(initial1);
      expect(reset3).toBe(initial3);
    }

    expect(pageErrors).toEqual([]);
  });

  test("affiche et met à jour les cellules causales et la bande iso-âge sur le plan (Ω_m, Ω_Λ)", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    await page.getByTestId("omega-plane-toggle").click();
    await expect(page.getByTestId("omega-plane-window")).toBeVisible();
    const readout = page.getByTestId("omega-causal-readout");
    await expect(readout).toContainText("1100");

    await page.getByTestId("omega-age-target").fill("14.2");
    await page.getByTestId("omega-age-target").dispatchEvent("change");
    await page.getByTestId("omega-age-delta").fill("1.5");
    await page.getByTestId("omega-age-delta").dispatchEvent("change");
    await page.getByTestId("omega-z-dec").fill("1090");
    await page.getByTestId("omega-z-dec").dispatchEvent("change");
    await page.getByTestId("omega-causal-target").fill("500");
    await page.getByTestId("omega-causal-target").dispatchEvent("change");
    await expect(readout).toContainText("1090");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    // Zoom molette, pan Ctrl+glisser et réinitialisation double-clic sur le plan (Ω_m, Ω_Λ).
    const omegaCanvas = page.getByTestId("omega-plane-canvas");
    const initialOmegaImg = await omegaCanvas.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
    const oBox = await omegaCanvas.boundingBox();
    expect(oBox).not.toBeNull();
    if (oBox) {
      const ox = oBox.x + oBox.width * 0.4;
      const oy = oBox.y + oBox.height * 0.5;
      await page.mouse.move(ox, oy);
      await page.mouse.wheel(0, -480);
      const zoomedOmegaImg = await omegaCanvas.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      expect(zoomedOmegaImg).not.toBe(initialOmegaImg);
      await page.keyboard.down("Control");
      await page.mouse.down();
      await page.mouse.move(ox + 35, oy + 20, { steps: 4 });
      await page.mouse.up();
      await page.keyboard.up("Control");
      await page.mouse.dblclick(ox, oy);
      const resetOmegaImg = await omegaCanvas.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
      expect(resetOmegaImg).toBe(initialOmegaImg);
    }

    expect(pageErrors).toEqual([]);
  });

  test("affiche le marqueur Terre, Localize Zoom et les raccourcis de centrage", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    await page.getByTestId("catalog-sample-btn").click();
    await expect(page.getByTestId("catalog-status")).toContainText("7236");

    await page.getByTestId("tab-view").click();
    await page.getByTestId("view-mode-select").selectOption("six");
    await expect(page.getByTestId("six-views")).toBeVisible();
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    const tile0 = page.getByTestId("six-view-0");
    const tile1 = page.getByTestId("six-view-1");
    const beforeEarth = await tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
    await page.getByTestId("earth-marker-toggle").check();
    await expect
      .poll(() => tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL()))
      .not.toBe(beforeEarth);

    const beforeLocalize = await tile1.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
    await page.getByTestId("localize-zoom-toggle").check();
    const tileBox = await tile0.boundingBox();
    expect(tileBox).not.toBeNull();
    if (tileBox) {
      await page.mouse.move(tileBox.x + tileBox.width * 0.55, tileBox.y + tileBox.height * 0.5);
      await page.mouse.wheel(0, -600);
    }
    const withLocalize = await tile1.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
    expect(withLocalize).not.toBe(beforeLocalize);

    await page.getByTestId("center-earth-btn").click();
    await page.getByTestId("center-origin-btn").click();
    const centerSelBtn = page.getByTestId("center-selection-btn");
    await expect(centerSelBtn).toBeDisabled();

    // Une sélection hypercube active le recentrage sur le centroïde.
    await page.getByTestId("tab-analysis").click();
    await page.getByTestId("selection-mode-toggle").check();
    if (tileBox) {
      await page.mouse.move(tileBox.x + tileBox.width * 0.15, tileBox.y + tileBox.height * 0.15);
      await page.mouse.down();
      await page.mouse.move(tileBox.x + tileBox.width * 0.85, tileBox.y + tileBox.height * 0.85, {
        steps: 6,
      });
      await page.mouse.up();
    }
    await page.getByTestId("tab-view").click();
    await expect(centerSelBtn).toBeEnabled();
    await centerSelBtn.click();

    // Préférences 5.4 : bascule deg/rad, pas cosmo/angles/zoom et plafond d'affichage.
    await page.getByTestId("tab-models").click();
    const omSlider = page.locator("[data-testid='model-params-A'] input[type='range']").nth(1);
    const initialOmStep = Number(await omSlider.getAttribute("step"));

    await page.getByTestId("tab-view").click();
    await page.getByTestId("prefs-angle-unit").selectOption("rad");
    await expect(page.getByTestId("frame-controls")).toContainText("(rad)");
    await page.getByTestId("prefs-angle-step").fill("2");
    await page.getByTestId("prefs-angle-step").dispatchEvent("change");
    await page.getByTestId("prefs-zoom-step").fill("1.35");
    await page.getByTestId("prefs-zoom-step").dispatchEvent("change");
    await page.getByTestId("prefs-cosmo-step").selectOption("10");

    await page.getByTestId("tab-models").click();
    const omSliderStep = await omSlider.getAttribute("step");
    expect(Number(omSliderStep)).toBeCloseTo(initialOmStep * 10, 6);

    await page.getByTestId("tab-analysis").click();
    await page.getByTestId("selection-clear-btn").click();
    await page.getByTestId("tab-view").click();
    const beforeCap = await tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
    await page.getByTestId("prefs-display-cap").selectOption("5000");
    const afterCap = await tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
    expect(afterCap).not.toBe(beforeCap);

    expect(pageErrors).toEqual([]);
  });

  test("signale visuellement les objets hors domaine sur la sphère horizon sans bloquer le catalogue", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    const fileInput = page.getByTestId("catalog-file-input");
    await fileInput.setInputFiles({
      name: "mixed_janus_domain.csv",
      mimeType: "text/csv",
      buffer: Buffer.from(
        "id,ra,dec,z,mag\nLOW1,10.0,5.0,1.2,18.1\nMID1,45.0,15.0,3.1,19.4\nHIGH_OOB,120.0,-20.0,7.25,20.8\n",
      ),
    });
    await expect(page.getByTestId("catalog-status")).toContainText("3 objets");

    const banner = page.getByTestId("domain-warning-banner");
    await expect(banner).toBeHidden();

    // Bascule sur Janus (q0 = -0.087 => z_max ~ 5.747) : 1 / 3 objets hors domaine.
    await page.getByTestId("model-select-A").selectOption("janus");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    await expect(banner).toBeVisible();
    await expect(banner).toContainText("1 / 3");
    await expect(banner).toContainText("7.25");

    // Passage en mode 6 vues puis retour sur FLRW : aucune erreur, bannière masquée quand tout redevient valide.
    await page.getByTestId("tab-view").click();
    await page.getByTestId("view-mode-select").selectOption("six");
    await expect(page.getByTestId("six-views")).toBeVisible();
    await expect(banner).toBeVisible();

    await page.getByTestId("tab-models").click();
    await page.getByTestId("model-select-A").selectOption("flrw_lcdm");
    await expect(banner).toBeHidden();

    expect(pageErrors).toEqual([]);
  });

  test("bascule d_C / d_A, filtre d'époque t_L non destructif, age/kpc et cône de lumière t_L(d_C)", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    await page.getByTestId("catalog-sample-btn").click();
    await expect(page.getByTestId("catalog-status")).toContainText("7236");

    // Bascule distance radiale Comobile d_C <-> Angulaire d_A en mode 6 vues.
    await page.getByTestId("tab-view").click();
    await page.getByTestId("view-mode-select").selectOption("six");
    await expect(page.getByTestId("six-views")).toBeVisible();
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    const tile0 = page.getByTestId("six-view-0");
    const imgComoving = await tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
    await page.getByTestId("radial-mode-select").selectOption("angular_diameter");
    await expect
      .poll(() => tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL()))
      .not.toBe(imgComoving);

    // Filtre d'époque t_L non destructif (conserve le catalogue complet, met à jour le compteur).
    await page.getByTestId("tab-analysis").click();
    await page.getByTestId("epoch-slice-toggle").check();
    const epochStatus = page.getByTestId("epoch-status");
    await expect(epochStatus).toContainText("/ 7236");
    await page.getByTestId("epoch-max-input").fill("6");
    await page.getByTestId("epoch-max-input").dispatchEvent("input");
    await expect(epochStatus).toContainText("6.00] Gyr");
    await expect(page.getByTestId("catalog-status")).toContainText("7236");
    await page.getByTestId("epoch-isolate-toggle").check();
    await page.getByTestId("epoch-slice-toggle").uncheck();

    // Cône de lumière (d_C, t_L) dans la fenêtre Graphes.
    await page.getByTestId("diagnostics-toggle").click();
    await expect(page.getByTestId("diagnostics-window")).toBeVisible();
    await page.getByTestId("diagnostics-kind-select").selectOption("spacetime");
    await expect(page.getByTestId("diagnostics-kind-select")).toHaveValue("spacetime");
    await expect(page.getByTestId("diagnostics-status")).toHaveText("");

    expect(pageErrors).toEqual([]);
  });

  test("active le tore plat T^3 et le dodécaèdre de Poincaré S^3 avec répliques en 3D et 6 vues", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    await page.getByTestId("catalog-sample-btn").click();
    await expect(page.getByTestId("catalog-status")).toContainText("7236");

    await page.getByTestId("tab-view").click();
    await page.getByTestId("view-mode-select").selectOption("six");
    await expect(page.getByTestId("topology-poincare-hint")).toBeVisible();
    const tile0 = page.getByTestId("six-view-0");
    const beforeTopo = await tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL());

    await page.getByTestId("topology-mode-select").selectOption("flat_torus");
    await expect(page.getByTestId("topology-status")).toContainText("26");
    await page.getByTestId("topology-lx-input").fill("2000");
    await page.getByTestId("topology-lx-input").dispatchEvent("change");
    await expect(page.getByTestId("topology-status")).toContainText("8.00 Gpc");
    const withTorus = await tile0.evaluate((el) => (el as HTMLCanvasElement).toDataURL());
    expect(withTorus).not.toBe(beforeTopo);

    // Basculer sur une cosmologie fermée (S^3) pour déverrouiller Poincaré S^3/I*.
    await page.getByTestId("tab-models").click();
    await page.locator("[data-testid='model-params-A'] input[type='number']").nth(1).fill("0.45");
    await page.locator("[data-testid='model-params-A'] input[type='number']").nth(1).dispatchEvent("change");
    await page.locator("[data-testid='model-params-A'] input[type='number']").nth(2).fill("0.80");
    await page.locator("[data-testid='model-params-A'] input[type='number']").nth(2).dispatchEvent("change");

    await page.getByTestId("tab-view").click();
    await expect(page.getByTestId("topology-poincare-hint")).toBeHidden();
    await page.getByTestId("topology-mode-select").selectOption("poincare_s3");
    await expect(page.getByTestId("topology-status")).toContainText("12");

    expect(pageErrors).toEqual([]);
  });

  test("exécute uv-wasm dans un Web Worker dédié et charge un catalogue volumineux sans blocage", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    const wasmStatus = page.getByTestId("wasm-status");
    await expect(wasmStatus).toHaveAttribute("data-state", "ready");
    await expect(wasmStatus).toHaveAttribute("data-worker", "1");

    // 100 000 objets synthétiques transférés vers le Web Worker puis projetés + sélectionnés.
    const rows = ["ra_deg,dec_deg,z,mag"];
    for (let i = 0; i < 100_000; i += 1) {
      const ra = (i % 360) + 0.15;
      const dec = ((i % 100) - 50) + 0.25;
      const z = (0.05 + (i % 400) * 0.005).toFixed(3);
      rows.push(`${ra.toFixed(2)},${dec.toFixed(2)},${z},19.2`);
    }
    await page.getByTestId("catalog-file-input").setInputFiles({
      name: "large_100k.csv",
      mimeType: "text/csv",
      buffer: Buffer.from(`${rows.join("\n")}\n`, "utf-8"),
    });

    await expect(page.getByTestId("catalog-status")).toContainText("100000");
    await expect(wasmStatus).toHaveAttribute("data-state", "ready");

    await page.getByTestId("tab-view").click();
    await expect(page.getByTestId("prefs-display-cap")).toContainText("1 000 000");
    await page.getByTestId("view-mode-select").selectOption("six");
    await expect(page.getByTestId("six-views")).toBeVisible();
    await expect(page.getByTestId("catalog-status")).toContainText("100000");

    expect(pageErrors).toEqual([]);
  });

  test("gère l'asservissement V2, Univers plat, palette Doppler, HUD zoom, caméra observateur et infobulle", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");
    await page.getByTestId("catalog-sample-btn").click();
    await expect(page.getByTestId("catalog-status")).toContainText("7236");

    // 1. Asservissement V2 (radio) + verrou Univers plat (Ω_k = 0).
    const flatToggle = page.getByTestId("flat-universe-toggle-A");
    const omRadio = page.getByTestId("closure-radio-A-Om0");
    const okRadio = page.getByTestId("closure-radio-A-Ok0");
    const okInput = page.getByTestId("param-input-A-Ok0");
    await expect(okRadio).toBeChecked();
    await okInput.fill("-0.2");
    await okInput.dispatchEvent("change");
    await expect(okInput).toHaveValue("-0.2");

    await flatToggle.check();
    await expect(okInput).toBeDisabled();
    await expect(okRadio).toBeDisabled();
    await expect(okInput).toHaveValue("0");
    await expect(omRadio).toBeEnabled();
    await omRadio.check();
    await expect(omRadio).toBeChecked();

    await flatToggle.uncheck();
    await expect(okInput).toBeEnabled();
    await expect(okRadio).toBeEnabled();

    // 2. Palette Doppler & formule ab_diff explicite dans la fenêtre Couleurs.
    await page.getByTestId("colors-toggle").click();
    await expect(page.getByTestId("colors-window")).toBeVisible();
    await page.getByTestId("color-by-select").selectOption("ab_diff");
    await expect(page.getByTestId("color-legend")).toContainText("|d_B − d_A|");
    await page.getByTestId("color-by-select").selectOption("redshift");
    await page.getByTestId("colormap-select").selectOption("doppler");
    await expect(page.getByTestId("color-legend")).toContainText("z = 0");
    await page.getByTestId("colors-window").locator(".floating-close").click();

    // 3. HUD zoom dynamique + positionnement caméra observateur à (0,0,0).
    const hud = page.getByTestId("camera-hud");
    await expect(hud).toBeVisible();
    await expect(hud).toContainText("Mpc");
    const vpBox = await page.getByTestId("uv-viewport").boundingBox();
    expect(vpBox).not.toBeNull();
    if (vpBox) {
      await page.mouse.move(vpBox.x + vpBox.width / 2, vpBox.y + vpBox.height / 2);
      const beforeZoom = await hud.textContent();
      for (let i = 0; i < 6; i += 1) {
        await page.mouse.wheel(0, -120);
      }
      await expect.poll(async () => hud.textContent()).not.toBe(beforeZoom);
    }

    await page.getByTestId("tab-view").click();
    await page.getByTestId("place-origin-btn").click();
    await expect(hud).toContainText("Observateur");
    await expect(hud).toContainText("FOV");

    // 4. Toggle d'infobulle au survol + sous-toggle SIMBAD.
    const hoverToggle = page.getByTestId("hover-info-toggle");
    const simbadToggle = page.getByTestId("simbad-lookup-toggle");
    await expect(hoverToggle).not.toBeChecked();
    await expect(simbadToggle).toBeDisabled();
    await hoverToggle.check();
    await expect(hoverToggle).toBeChecked();
    await expect(simbadToggle).toBeEnabled();
    await expect(simbadToggle).toBeChecked();
    if (vpBox) {
      await page.mouse.move(vpBox.x + vpBox.width / 2, vpBox.y + vpBox.height / 2);
    }
    await hoverToggle.uncheck();
    await expect(simbadToggle).toBeDisabled();
    await expect(page.getByTestId("object-hover-tooltip")).toBeHidden();

    expect(pageErrors).toEqual([]);
  });

  test("bascule en mode Voie lactée (pc/kpc, OBAFGKM) sur catalogue Gaia DR3 et expose Hipparcos/Gaia en ligne", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    // 1. Sources stellaires direct-CORS dans la fenêtre Catalogues en ligne.
    await page.getByTestId("online-catalog-toggle").click();
    const onlineWin = page.getByTestId("online-catalog-window");
    await expect(onlineWin).toBeVisible();
    await page.getByTestId("online-source-select").selectOption("hipparcos_stars");
    await expect(onlineWin).toContainText("Distance min (pc)");
    await expect(onlineWin).toContainText("Distance max (pc)");
    const mirrorSelect = page.getByTestId("online-mirror-select");
    await expect(mirrorSelect).toBeVisible();
    await expect(mirrorSelect).toContainText("CfA Harvard");
    await expect(mirrorSelect).toContainText("NAOJ");
    await expect(page.getByTestId("online-stream-btn")).toBeDisabled();
    await page.getByTestId("online-source-select").selectOption("gaia_dr3_stars");
    await expect(mirrorSelect).toContainText("ARI Heidelberg");
    await expect(page.getByTestId("online-static-gaia-note")).toBeHidden();
    await page.getByTestId("online-zmax-input").fill("100000");
    await page.getByTestId("online-source-select").selectOption("hipparcos_stars");
    await expect(page.getByTestId("online-zmax-input")).toHaveValue("100000");
    await onlineWin.locator(".floating-close").click();

    // 2. Import d'un mini-catalogue Gaia DR3 par parallaxe -> auto-bascule mode galactique pc/kpc.
    const gaiaCsv = [
      "Source,RA_ICRS,DE_ICRS,Plx,Gmag,BP-RP",
      "sgr_ref,266.4051,-28.93617,0.12228,14.2,1.35",
      "sirius,101.287,-16.716,379.21,-1.44,0.01",
      "vega,279.2347,38.7837,130.23,0.03,0.0",
      "betelgeuse,88.7929,7.4071,5.95,0.50,1.85",
      "neg_skip,10.0,10.0,-0.4,15.0,0.5",
    ].join("\n");
    await page.getByTestId("catalog-file-input").setInputFiles({
      name: "gaia_stars_sample.csv",
      mimeType: "text/csv",
      buffer: Buffer.from(gaiaCsv, "utf-8"),
    });

    await expect(page.getByTestId("catalog-status")).toContainText("4");
    const hud = page.getByTestId("camera-hud");
    await expect(hud).toContainText("Voie lactée");
    await expect(hud).toContainText("kpc");

    // 3. Auto-coloration OBAFGKM par indice BP-RP / B-V dans la fenêtre Couleurs.
    await page.getByTestId("colors-toggle").click();
    await expect(page.getByTestId("color-by-select")).toHaveValue("color_index");
    await expect(page.getByTestId("colormap-select")).toHaveValue("stellar_bv");
    await expect(page.getByTestId("size-by-mag-toggle")).toBeChecked();
    await expect(page.getByTestId("color-legend")).toContainText("O/B");
    await expect(page.getByTestId("color-legend")).toContainText("K/M");

    // Regression: changing point size or opacity must not reset scalar bounds to [0, 1].
    const readCanvasColorSpread = async (): Promise<{ blue: number; warm: number }> => {
      const buf = await page.getByTestId("uv-viewport").screenshot();
      const dataUrl = `data:image/png;base64,${buf.toString("base64")}`;
      return page.evaluate(async (url) => {
        const img = new Image();
        await new Promise<void>((res, rej) => {
          img.onload = () => res();
          img.onerror = () => rej(new Error("png load failed"));
          img.src = url;
        });
        const off = document.createElement("canvas");
        off.width = img.width;
        off.height = img.height;
        const ctx = off.getContext("2d")!;
        ctx.drawImage(img, 0, 0);
        const data = ctx.getImageData(0, 0, off.width, off.height).data;
        let blue = 0;
        let warm = 0;
        for (let i = 0; i < data.length; i += 4) {
          const r = data[i];
          const g = data[i + 1];
          const b = data[i + 2];
          if (r + g + b < 80) continue;
          if (b > r + 15) blue += 1;
          if (r > b + 15) warm += 1;
        }
        return { blue, warm };
      }, dataUrl);
    };
    await page.getByTestId("color-by-select").selectOption("magnitude");
    await page.getByTestId("colormap-select").selectOption("spectrum");
    await page.getByTestId("point-size-input").fill("6");
    await page.getByTestId("point-size-input").dispatchEvent("input");
    await page.getByTestId("point-opacity-input").fill("0.9");
    await page.getByTestId("point-opacity-input").dispatchEvent("input");
    // Close the colors floating window so it does not cover the starfield screenshot.
    await page.getByTestId("colors-window").locator(".floating-close").click();
    await expect
      .poll(async () => readCanvasColorSpread())
      .toEqual(expect.objectContaining({ blue: expect.any(Number), warm: expect.any(Number) }));
    const spread = await readCanvasColorSpread();
    expect(spread.blue).toBeGreaterThan(0);
    expect(spread.warm).toBeGreaterThan(0);

    // 4. Diagramme Hertzsprung–Russell (M vs BP-RP) dans la fenêtre Graphes.
    await page.getByTestId("diagnostics-toggle").click();
    await page.getByTestId("diagnostics-kind-select").selectOption("hr_diagram");
    await expect(page.getByTestId("diagnostics-status")).toContainText("4 / 4");

    // 5. Fenêtre Filtres multi-critères + preset Œil nu (m <= 6.5).
    await page.getByTestId("filters-toggle").click();
    await expect(page.getByTestId("filters-window")).toBeVisible();
    await expect(page.getByTestId("filter-status")).toContainText("4 / 4");
    await page.getByTestId("filter-preset-naked-eye").click();
    await expect(page.getByTestId("filter-status")).toContainText("3 / 4");
    await expect(page.getByTestId("color-by-select")).toHaveValue("color_index");
    await expect(page.getByTestId("colormap-select")).toHaveValue("stellar_bv");
    await expect(page.getByTestId("size-by-mag-toggle")).toBeChecked();
    await expect(page.getByTestId("additive-blend-toggle")).toBeChecked();
    await page.getByTestId("filter-reset-btn").click();
    await expect(page.getByTestId("filter-status")).toContainText("4 / 4");

    // 6. Guide Voie lactée, preset Bras spiraux (O/B/A, M <= -1) et repère Sgr A* (+8,18 kpc).
    await expect(page.getByTestId("filter-mw-tip")).toBeVisible();
    await page.getByTestId("filter-preset-spiral-arms").click();
    await expect(page.getByTestId("filter-abs-mag-max")).toHaveValue("-1");
    await expect(page.getByTestId("size-by-mag-toggle")).not.toBeChecked();
    await page.getByTestId("tab-view").click();
    await expect(page.getByTestId("galactic-center-toggle")).toBeChecked();
    await expect(page.getByTestId("center-sgr-a-btn")).toBeVisible();

    expect(pageErrors).toEqual([]);
  });

  test("recherche un objet avec autocomplétion, épingle son infobulle et bascule en vue depuis cet objet", async ({
    page,
  }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page.getByTestId("wasm-status")).toHaveAttribute("data-state", "ready");

    const starsCsv = [
      "id,ra,dec,plx,mag,bp_rp",
      "30438,95.9879,-52.6957,10.55,-0.74,0.15",
      "32349,101.2872,-16.7161,379.21,-1.46,0.00",
    ].join("\n");
    await page.getByTestId("catalog-file-input").setInputFiles({
      name: "stars_search.csv",
      mimeType: "text/csv",
      buffer: Buffer.from(starsCsv, "utf8"),
    });
    await expect(page.getByTestId("catalog-status")).toContainText("2");

    const searchInput = page.getByTestId("object-search-input");
    await searchInput.fill("canop");
    const firstSuggestion = page.getByTestId("object-search-item").first();
    await expect(firstSuggestion).toBeVisible();
    await expect(firstSuggestion).toContainText("Canopus");
    await firstSuggestion.dispatchEvent("pointerdown");

    const tooltip = page.getByTestId("object-hover-tooltip");
    await expect(tooltip).toBeVisible();
    await expect(tooltip).toHaveClass(/is-pinned/);
    await expect(tooltip).toContainText("Canopus");
    await expect(page.getByTestId("object-tooltip-close")).toBeVisible();

    await page.getByTestId("object-view-from-btn").click();
    await expect(tooltip).toBeHidden();
    await expect(page.getByTestId("camera-hud")).toContainText("Observateur");

    await searchInput.fill("32349");
    await searchInput.press("Enter");
    await expect(tooltip).toBeVisible();
    await expect(tooltip).toContainText("Sirius");
    await page.getByTestId("object-tooltip-close").click();
    await expect(tooltip).toBeHidden();

    expect(pageErrors).toEqual([]);
  });
});
