/**
 * Publication-ready vector SVG serialization helpers, light/dark themes, metadata cartouche layout,
 * and non-popup print-to-PDF sheet mounting (`@media print`).
 */

export interface ExportMetadataHeader {
  title: string;
  modelSummary: string;
  paramsSummary: string;
  frameSummary: string;
  objectCountSummary: string;
}

export type SvgTheme = "dark" | "light";

export interface SvgThemePalette {
  outerBg: string;
  plotBg: string;
  border: string;
  grid: string;
  axisText: string;
  titleText: string;
  subText: string;
  modelA: string;
  modelB: string;
  iso: string;
  earth: string;
  ruler: string;
  hypercube: string;
  histFill: string;
  histStroke: string;
}

export const SVG_THEME_DARK: SvgThemePalette = {
  outerBg: "#0b101b",
  plotBg: "#080a12",
  border: "#334155",
  grid: "#93a1be",
  axisText: "#94a3b8",
  titleText: "#f1f5f9",
  subText: "#cbd5e1",
  modelA: "#59c7ff",
  modelB: "#ffa640",
  iso: "#4af59b",
  earth: "#4de6a8",
  ruler: "#ffd166",
  hypercube: "#ffd166",
  histFill: "#93c5fd",
  histStroke: "#93c5fd",
};

export const SVG_THEME_LIGHT: SvgThemePalette = {
  outerBg: "#ffffff",
  plotBg: "#ffffff",
  border: "#cbd5e1",
  grid: "#94a3b8",
  axisText: "#475569",
  titleText: "#0f172a",
  subText: "#334155",
  modelA: "#0284c7",
  modelB: "#d97706",
  iso: "#059669",
  earth: "#059669",
  ruler: "#b45309",
  hypercube: "#c2410c",
  histFill: "#60a5fa",
  histStroke: "#1d4ed8",
};

export function resolveSvgTheme(theme: SvgTheme = "dark"): SvgThemePalette {
  return theme === "light" ? SVG_THEME_LIGHT : SVG_THEME_DARK;
}

export const SVG_HEADER_HEIGHT_PX = 66;
export const MAX_VECTOR_POINTS_PER_VIEW = 15_000;

/** Escapes XML character data / attribute strings for valid standalone SVG documents. */
export function escapeSvgText(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&apos;");
}

/** Converts `[0..255]` RGB channels into a lowercase `#rrggbb` string. */
export function rgbBytesToHex(r: number, g: number, b: number): string {
  const hex = (n: number): string =>
    Math.max(0, Math.min(255, Math.round(n)))
      .toString(16)
      .padStart(2, "0");
  return `#${hex(r)}${hex(g)}${hex(b)}`;
}

/** Formats a top scientific metadata cartouche inspired by V1 `write_ps_quasar.c`. */
export function renderMetadataCartoucheSvg(
  meta: ExportMetadataHeader,
  width: number,
  pad = 16,
  theme: SvgTheme = "dark",
): string {
  const pal = resolveSvgTheme(theme);
  const lines: string[] = [
    `<rect x="0" y="0" width="${width}" height="${SVG_HEADER_HEIGHT_PX}" fill="${pal.outerBg}"/>`,
    `<line x1="${pad}" y1="${SVG_HEADER_HEIGHT_PX - 2}" x2="${width - pad}" y2="${SVG_HEADER_HEIGHT_PX - 2}" stroke="${pal.border}" stroke-width="1"/>`,
    `<text x="${pad}" y="22" font-family="system-ui,-apple-system,sans-serif" font-size="14" font-weight="700" fill="${pal.titleText}">${escapeSvgText(meta.title)}</text>`,
    `<text x="${pad}" y="40" font-family="system-ui,-apple-system,sans-serif" font-size="10.5" fill="${pal.subText}">${escapeSvgText(`${meta.modelSummary}  |  ${meta.paramsSummary}`)}</text>`,
    `<text x="${pad}" y="55" font-family="system-ui,-apple-system,sans-serif" font-size="10.5" fill="${pal.axisText}">${escapeSvgText(`${meta.frameSummary}  |  ${meta.objectCountSummary}`)}</text>`,
  ];
  return lines.join("\n");
}

/** Mounts a standalone vector SVG into `#print-export-sheet` and opens the browser print/PDF dialog. */
export function printSvgDocument(svg: string): void {
  const sheet = ensurePrintSheet();
  const parsed = new DOMParser().parseFromString(svg, "image/svg+xml");
  const svgRoot = parsed.documentElement;
  if (svgRoot && svgRoot.nodeName.toLowerCase() === "svg") {
    sheet.replaceChildren(document.importNode(svgRoot, true));
  }
  window.print();
}

/** Ensures `#print-export-sheet` exists cleanly in `document.body` for `@media print`. */
export function ensurePrintSheet(): HTMLElement {
  let sheet = document.getElementById("print-export-sheet");
  if (!sheet) {
    sheet = document.createElement("div");
    sheet.id = "print-export-sheet";
    sheet.setAttribute("aria-hidden", "true");
    document.body.append(sheet);
  }
  return sheet;
}
