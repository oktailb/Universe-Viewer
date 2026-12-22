/**
 * URL-safe serialization and validation of shareable cosmography scene state (`#scene=...`).
 */

import { isLocaleCode, type LocaleCode } from "./i18n.js";
import { sanitizeRenderAppearance, type RenderAppearance } from "./renderer/colormap.js";
import {
  sanitizeDisplayPalette,
  type DisplayPalette,
  type Projection3DMode,
  type ViewMode,
} from "./renderer/index.js";
import type { IsotropicConeParams, ObserverFrameDeg } from "./ui/index.js";

const HASH_PREFIX = "#scene=";
const SCENE_SCHEMA_VERSION = 1;

export interface SceneShareState {
  v: 1;
  loc?: LocaleCode;
  ab?: boolean;
  mA?: string;
  pA?: Record<string, number>;
  mB?: string;
  pB?: Record<string, number>;
  view?: ViewMode;
  proj?: Projection3DMode;
  morph?: number;
  frame?: ObserverFrameDeg;
  iso?: IsotropicConeParams;
  pal?: DisplayPalette;
  app?: RenderAppearance;
}

const VALID_VIEWS: ReadonlySet<string> = new Set(["morph", "split", "six"]);
const VALID_PROJECTIONS: ReadonlySet<string> = new Set([
  "orthogonal",
  "stereographic",
  "gnomonic",
]);

function bytesToBase64Url(bytes: Uint8Array): string {
  let bin = "";
  for (let i = 0; i < bytes.length; i += 1) {
    bin += String.fromCharCode(bytes[i]);
  }
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

function base64UrlToBytes(token: string): Uint8Array {
  const padded = token.replace(/-/g, "+").replace(/_/g, "/") + "=".repeat((4 - (token.length % 4)) % 4);
  const bin = atob(padded);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

function sanitizeParamMap(raw: unknown): Record<string, number> | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return undefined;
  }
  const out: Record<string, number> = {};
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (typeof v === "number" && Number.isFinite(v)) {
      out[k] = v;
    }
  }
  return Object.keys(out).length > 0 ? out : undefined;
}

function sanitizeFrame(raw: unknown): ObserverFrameDeg | undefined {
  if (!raw || typeof raw !== "object") {
    return undefined;
  }
  const obj = raw as Record<string, unknown>;
  if (
    typeof obj.raDeg !== "number" ||
    typeof obj.decDeg !== "number" ||
    typeof obj.betaDeg !== "number" ||
    !Number.isFinite(obj.raDeg) ||
    !Number.isFinite(obj.decDeg) ||
    !Number.isFinite(obj.betaDeg)
  ) {
    return undefined;
  }
  return {
    raDeg: obj.raDeg,
    decDeg: Math.max(-90, Math.min(90, obj.decDeg)),
    betaDeg: obj.betaDeg,
  };
}

function sanitizeIso(raw: unknown): IsotropicConeParams | undefined {
  if (!raw || typeof raw !== "object") {
    return undefined;
  }
  const obj = raw as Record<string, unknown>;
  const nums = ["count", "zMin", "zMax", "centerRaDeg", "centerDecDeg", "halfAngleDeg", "seed"] as const;
  for (const key of nums) {
    if (typeof obj[key] !== "number" || !Number.isFinite(obj[key] as number)) {
      return undefined;
    }
  }
  const zMin = Math.max(0, Math.min(20, obj.zMin as number));
  const zMax = Math.max(zMin + 0.01, Math.min(25, obj.zMax as number));
  const sigmaVKmS =
    typeof obj.sigmaVKmS === "number" && Number.isFinite(obj.sigmaVKmS)
      ? Math.max(0, Math.min(5000, Math.round(obj.sigmaVKmS)))
      : 0;
  return {
    enabled: Boolean(obj.enabled),
    count: Math.max(10, Math.min(20000, Math.round(obj.count as number))),
    zMin,
    zMax,
    centerRaDeg: obj.centerRaDeg as number,
    centerDecDeg: Math.max(-90, Math.min(90, obj.centerDecDeg as number)),
    halfAngleDeg: Math.max(1, Math.min(180, obj.halfAngleDeg as number)),
    seed: Math.max(0, Math.min(999999, Math.round(obj.seed as number))),
    sigmaVKmS,
  };
}

/** Encodes a `SceneShareState` object into a `#scene=<base64url>` hash string. */
export function encodeSceneHash(state: SceneShareState): string {
  const payload = JSON.stringify({ ...state, v: SCENE_SCHEMA_VERSION });
  return `${HASH_PREFIX}${bytesToBase64Url(new TextEncoder().encode(payload))}`;
}

/** Decodes and validates a `#scene=<base64url>` URL hash, returning `null` if invalid or absent. */
export function decodeSceneHash(hash: string): SceneShareState | null {
  const trimmed = hash.trim();
  const body = trimmed.startsWith("#") ? trimmed : `#${trimmed}`;
  if (!body.startsWith(HASH_PREFIX)) {
    return null;
  }
  const encoded = body.slice(HASH_PREFIX.length);
  if (!encoded) {
    return null;
  }
  try {
    const json = new TextDecoder().decode(base64UrlToBytes(encoded));
    const parsed = JSON.parse(json) as Record<string, unknown>;
    if (!parsed || parsed.v !== SCENE_SCHEMA_VERSION) {
      return null;
    }
    const out: SceneShareState = { v: 1 };
    if (typeof parsed.loc === "string" && isLocaleCode(parsed.loc)) {
      out.loc = parsed.loc;
    }
    if (typeof parsed.ab === "boolean") {
      out.ab = parsed.ab;
    }
    if (typeof parsed.mA === "string" && parsed.mA.length > 0) {
      out.mA = parsed.mA;
    }
    out.pA = sanitizeParamMap(parsed.pA);
    if (typeof parsed.mB === "string" && parsed.mB.length > 0) {
      out.mB = parsed.mB;
    }
    out.pB = sanitizeParamMap(parsed.pB);
    if (typeof parsed.view === "string" && VALID_VIEWS.has(parsed.view)) {
      out.view = parsed.view as ViewMode;
    }
    if (typeof parsed.proj === "string" && VALID_PROJECTIONS.has(parsed.proj)) {
      out.proj = parsed.proj as Projection3DMode;
    }
    if (typeof parsed.morph === "number" && Number.isFinite(parsed.morph)) {
      out.morph = Math.max(0, Math.min(1, parsed.morph));
    }
    out.frame = sanitizeFrame(parsed.frame);
    out.iso = sanitizeIso(parsed.iso);
    if (parsed.pal) {
      out.pal = sanitizeDisplayPalette(parsed.pal);
    }
    if (parsed.app) {
      out.app = sanitizeRenderAppearance(parsed.app);
    }
    return out;
  } catch {
    return null;
  }
}
