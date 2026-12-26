/**
 * Browser catalog file-format detection and transparent `.gz` decompression helpers.
 */

export const FORMAT_ASCII = "ascii_legacy";
export const FORMAT_CSV = "csv";
export const FORMAT_TSV = "tsv";
export const FORMAT_JSON = "json";
export const FORMAT_VOTABLE = "votable_xml";
export const FORMAT_HTML = "html";
export const FORMAT_FITS = "fits";
export const FORMAT_UVCOL = "uvcol";
export const FORMAT_ARROW = "arrow";
const DIAGNOSTIC_CURVE_SAMPLES = 96;

/** Infers the catalog format token expected by `uv-wasm` from a filename extension. */
export function inferCatalogFormat(filename: string): string {
  const lower = filename.trim().toLowerCase();
  const uncompressed = lower.endsWith(".gz") ? lower.slice(0, -3) : lower;
  if (uncompressed.endsWith(".csv")) {
    return FORMAT_CSV;
  }
  if (uncompressed.endsWith(".tsv") || uncompressed.endsWith(".tab")) {
    return FORMAT_TSV;
  }
  if (uncompressed.endsWith(".json")) {
    return FORMAT_JSON;
  }
  if (
    uncompressed.endsWith(".xml") ||
    uncompressed.endsWith(".vot") ||
    uncompressed.endsWith(".votable")
  ) {
    return FORMAT_VOTABLE;
  }
  if (uncompressed.endsWith(".html") || uncompressed.endsWith(".htm")) {
    return FORMAT_HTML;
  }
  if (uncompressed.endsWith(".fits") || uncompressed.endsWith(".fit")) {
    return FORMAT_FITS;
  }
  if (uncompressed.endsWith(".uvc") || uncompressed.endsWith(".uvcol")) {
    return FORMAT_UVCOL;
  }
  if (uncompressed.endsWith(".arrow") || uncompressed.endsWith(".ipc") || uncompressed.endsWith(".feather")) {
    return FORMAT_ARROW;
  }
  return FORMAT_ASCII;
}

export async function decompressGzipBytes(compressed: Uint8Array): Promise<Uint8Array> {
  if (typeof DecompressionStream !== "function") {
    throw new Error("error.catalog.gzip_unsupported");
  }
  const copy = new Uint8Array(compressed.byteLength);
  copy.set(compressed);
  const stream = new Blob([copy.buffer]).stream().pipeThrough(new DecompressionStream("gzip"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

/** Reads a catalog `File` into raw bytes, transparently decompressing `.gz` files in-browser. */
export async function readCatalogFileBytes(file: File): Promise<Uint8Array> {
  if (!file.name.trim().toLowerCase().endsWith(".gz")) {
    return new Uint8Array(await file.arrayBuffer());
  }
  if (typeof DecompressionStream !== "function") {
    throw new Error("error.catalog.gzip_unsupported");
  }
  const stream = file.stream().pipeThrough(new DecompressionStream("gzip"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}
