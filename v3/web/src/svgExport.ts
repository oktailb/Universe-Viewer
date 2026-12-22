/**
 * Publication-ready vector SVG serialization helpers, metadata cartouche layout,
 * and non-popup print-to-PDF sheet mounting (`@media print`).
 */

export interface ExportMetadataHeader {
  title: string;
  modelSummary: string;
  paramsSummary: string;
  frameSummary: string;
  objectCountSummary: string;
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
): string {
  const lines: string[] = [
    `<rect x="0" y="0" width="${width}" height="${SVG_HEADER_HEIGHT_PX}" fill="#0b101b"/>`,
    `<line x1="${pad}" y1="${SVG_HEADER_HEIGHT_PX - 2}" x2="${width - pad}" y2="${SVG_HEADER_HEIGHT_PX - 2}" stroke="#334155" stroke-width="1"/>`,
    `<text x="${pad}" y="22" font-family="system-ui,-apple-system,sans-serif" font-size="14" font-weight="700" fill="#f1f5f9">${escapeSvgText(meta.title)}</text>`,
    `<text x="${pad}" y="40" font-family="system-ui,-apple-system,sans-serif" font-size="10.5" fill="#cbd5e1">${escapeSvgText(`${meta.modelSummary}  |  ${meta.paramsSummary}`)}</text>`,
    `<text x="${pad}" y="55" font-family="system-ui,-apple-system,sans-serif" font-size="10.5" fill="#94a3b8">${escapeSvgText(`${meta.frameSummary}  |  ${meta.objectCountSummary}`)}</text>`,
  ];
  return lines.join("\n");
}

/** Mounts a standalone vector SVG into `#print-export-sheet` and opens the browser print/PDF dialog. */
export function printSvgDocument(svg: string): void {
  let sheet = document.getElementById("print-export-sheet");
  if (!sheet) {
    sheet = document.createElement("div");
    sheet.id = "print-export-sheet";
    sheet.setAttribute("aria-hidden", "true");
    document.body.append(sheet);
  }
  const parsed = new DOMParser().parseFromString(svg, "image/svg+xml");
  const svgRoot = parsed.documentElement;
  if (svgRoot && svgRoot.nodeName.toLowerCase() === "svg") {
    sheet.replaceChildren(document.importNode(svgRoot, true));
  }
  window.print();
}
