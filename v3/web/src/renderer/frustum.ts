/**
 * Camera orthonormal basis, MVP matrix, 6-plane frustum culling, and dynamic GPU LOD stride math.
 */

export const FOV_Y_RAD = Math.PI / 3;
export const MIN_OBSERVER_FOV_RAD = (10 * Math.PI) / 180;
export const MAX_OBSERVER_FOV_RAD = (110 * Math.PI) / 180;
export const NEAR_CLIP_MPC = 10;
export const OBSERVER_NEAR_CLIP_MPC = 0.5;
export const FAR_CLIP_MPC = 500000;

/** Computes dynamic near/far clip planes scaled to the camera distance. */
export function computeClipPlanes(distance: number): { near: number; far: number } {
  const safeDist = Math.max(0.1, Number.isFinite(distance) ? distance : 12000);
  const near = Math.max(0.1, Math.min(NEAR_CLIP_MPC, safeDist * 0.01));
  const far = Math.max(FAR_CLIP_MPC, safeDist * 4);
  return { near, far };
}

/** Extracts 6 normalized frustum planes (`[a, b, c, d]`, ax + by + cz + d >= 0 inside) from column-major `mvp`. */
export function extractFrustumPlanes(mvp: Float32Array): Float32Array {
  const planes = new Float32Array(24);
  const setPlane = (idx: number, a: number, b: number, c: number, d: number): void => {
    const len = Math.hypot(a, b, c) || 1;
    const base = idx * 4;
    planes[base] = a / len;
    planes[base + 1] = b / len;
    planes[base + 2] = c / len;
    planes[base + 3] = d / len;
  };
  // Left, Right, Bottom, Top, Near, Far (Gribb & Hartmann 2001).
  setPlane(0, mvp[3] + mvp[0], mvp[7] + mvp[4], mvp[11] + mvp[8], mvp[15] + mvp[12]);
  setPlane(1, mvp[3] - mvp[0], mvp[7] - mvp[4], mvp[11] - mvp[8], mvp[15] - mvp[12]);
  setPlane(2, mvp[3] + mvp[1], mvp[7] + mvp[5], mvp[11] + mvp[9], mvp[15] + mvp[13]);
  setPlane(3, mvp[3] - mvp[1], mvp[7] - mvp[5], mvp[11] - mvp[9], mvp[15] - mvp[13]);
  setPlane(4, mvp[3] + mvp[2], mvp[7] + mvp[6], mvp[11] + mvp[10], mvp[15] + mvp[14]);
  setPlane(5, mvp[3] - mvp[2], mvp[7] - mvp[6], mvp[11] - mvp[10], mvp[15] - mvp[14]);
  return planes;
}

/** Tests whether a bounding sphere intersects or lies inside the 6 normalized frustum planes. */
export function sphereIntersectsFrustum(
  planes: Float32Array,
  cx: number,
  cy: number,
  cz: number,
  radius: number,
): boolean {
  const r = Math.max(0, radius);
  for (let p = 0; p < 6; p += 1) {
    const base = p * 4;
    const dist = planes[base] * cx + planes[base + 1] * cy + planes[base + 2] * cz + planes[base + 3];
    if (dist < -r) {
      return false;
    }
  }
  return true;
}

/** Selects hardware WebGL2 instancing stride (`1, 2, 4, 8, 16`) by camera distance and total GPU budget. */
export function computeTileLodStride(
  pointCount: number,
  camDistToSphere: number,
  sceneCamDist: number,
  totalTilePoints: number,
  maxGpuBudget = 2_500_000,
): number {
  if (pointCount <= 0) return 1;
  let stride = 1;
  if (totalTilePoints > maxGpuBudget) {
    stride = Math.max(stride, Math.ceil(totalTilePoints / maxGpuBudget));
  }
  if (camDistToSphere > sceneCamDist * 2.5) {
    stride = Math.max(stride, 2);
  }
  if (camDistToSphere > sceneCamDist * 5.0) {
    stride = Math.max(stride, 4);
  }
  return Math.min(16, Math.max(1, stride));
}

export interface CameraBasis {
  ex: number;
  ey: number;
  ez: number;
  rx: number;
  ry: number;
  rz: number;
  ux: number;
  uy: number;
  uz: number;
  fx: number;
  fy: number;
  fz: number;
}

export function computeCameraBasis(yaw: number, pitch: number, roll: number, distance: number): CameraBasis {
  const cp = Math.cos(pitch);
  const sp = Math.sin(pitch);
  const cy = Math.cos(yaw);
  const sy = Math.sin(yaw);

  // Camera position on sphere of radius `distance`.
  const ex = distance * cp * cy;
  const ey = distance * cp * sy;
  const ez = distance * sp;

  // Forward (toward origin), right, and up orthonormal basis.
  const fx = -ex / distance;
  const fy = -ey / distance;
  const fz = -ez / distance;

  // World up = (0, 0, 1).
  let rx0 = fy;
  let ry0 = -fx;
  let rz0 = 0;
  const rLen = Math.hypot(rx0, ry0, rz0) || 1;
  rx0 /= rLen;
  ry0 /= rLen;
  rz0 /= rLen;

  const ux0 = ry0 * fz - rz0 * fy;
  const uy0 = rz0 * fx - rx0 * fz;
  const uz0 = rx0 * fy - ry0 * fx;

  const cr = Math.cos(roll);
  const sr = Math.sin(roll);
  return {
    ex,
    ey,
    ez,
    fx,
    fy,
    fz,
    rx: rx0 * cr + ux0 * sr,
    ry: ry0 * cr + uy0 * sr,
    rz: rz0 * cr + uz0 * sr,
    ux: -rx0 * sr + ux0 * cr,
    uy: -ry0 * sr + uy0 * cr,
    uz: -rz0 * sr + uz0 * cr,
  };
}

export function buildMvpMatrix(
  yaw: number,
  pitch: number,
  roll: number,
  distance: number,
  aspect: number,
  targetX = 0,
  targetY = 0,
  targetZ = 0,
  nearClip?: number,
  farClip?: number,
): Float32Array {
  const { ex, ey, ez, rx, ry, rz, ux, uy, uz, fx, fy, fz } = computeCameraBasis(
    yaw,
    pitch,
    roll,
    distance,
  );
  const camX = ex + targetX;
  const camY = ey + targetY;
  const camZ = ez + targetZ;

  // View matrix (column-major).
  const tx = -(rx * camX + ry * camY + rz * camZ);
  const ty = -(ux * camX + uy * camY + uz * camZ);
  const tz = fx * camX + fy * camY + fz * camZ;

  const view = new Float32Array([
    rx, ux, -fx, 0,
    ry, uy, -fy, 0,
    rz, uz, -fz, 0,
    tx, ty, tz, 1,
  ]);

  // Perspective projection (column-major).
  const clip = computeClipPlanes(distance);
  const near = nearClip ?? clip.near;
  const far = farClip ?? clip.far;
  const f = 1 / Math.tan(FOV_Y_RAD / 2);
  const nf = 1 / (near - far);
  const proj = new Float32Array([
    f / aspect, 0, 0, 0,
    0, f, 0, 0,
    0, 0, (far + near) * nf, -1,
    0, 0, 2 * far * near * nf, 0,
  ]);

  const mvp = new Float32Array(16);
  for (let col = 0; col < 4; col += 1) {
    for (let row = 0; row < 4; row += 1) {
      let sum = 0;
      for (let k = 0; k < 4; k += 1) {
        sum += proj[k * 4 + row] * view[col * 4 + k];
      }
      mvp[col * 4 + row] = sum;
    }
  }
  return mvp;
}

/** Computes an outward-looking orthonormal camera basis for first-person observer mode. */
export function computeObserverBasis(yaw: number, pitch: number, roll: number): CameraBasis {
  const cp = Math.cos(pitch);
  const sp = Math.sin(pitch);
  const cy = Math.cos(yaw);
  const sy = Math.sin(yaw);

  // Forward points outward from the observer along (yaw, pitch).
  const fx = cp * cy;
  const fy = cp * sy;
  const fz = sp;

  // Right = normalize(forward x worldUp) where worldUp = (0, 0, 1).
  let rx0 = fy;
  let ry0 = -fx;
  const rLen = Math.hypot(rx0, ry0) || 1;
  rx0 /= rLen;
  ry0 /= rLen;
  const rz0 = 0;

  // Up = right x forward.
  const ux0 = ry0 * fz - rz0 * fy;
  const uy0 = rz0 * fx - rx0 * fz;
  const uz0 = rx0 * fy - ry0 * fx;

  const cr = Math.cos(roll);
  const sr = Math.sin(roll);
  return {
    ex: 0,
    ey: 0,
    ez: 0,
    fx,
    fy,
    fz,
    rx: rx0 * cr + ux0 * sr,
    ry: ry0 * cr + uy0 * sr,
    rz: rz0 * cr + uz0 * sr,
    ux: -rx0 * sr + ux0 * cr,
    uy: -ry0 * sr + uy0 * cr,
    uz: -rz0 * sr + uz0 * cr,
  };
}

/** Builds a first-person perspective MVP matrix placed at `(eyeX, eyeY, eyeZ)` looking outward. */
export function buildObserverMvpMatrix(
  yaw: number,
  pitch: number,
  roll: number,
  eyeX: number,
  eyeY: number,
  eyeZ: number,
  aspect: number,
  fovYRad = FOV_Y_RAD,
  nearClip = OBSERVER_NEAR_CLIP_MPC,
  farClip = FAR_CLIP_MPC,
): Float32Array {
  const { rx, ry, rz, ux, uy, uz, fx, fy, fz } = computeObserverBasis(yaw, pitch, roll);
  const tx = -(rx * eyeX + ry * eyeY + rz * eyeZ);
  const ty = -(ux * eyeX + uy * eyeY + uz * eyeZ);
  const tz = fx * eyeX + fy * eyeY + fz * eyeZ;

  const view = new Float32Array([
    rx, ux, -fx, 0,
    ry, uy, -fy, 0,
    rz, uz, -fz, 0,
    tx, ty, tz, 1,
  ]);

  const f = 1 / Math.tan(fovYRad / 2);
  const nf = 1 / (nearClip - farClip);
  const proj = new Float32Array([
    f / aspect, 0, 0, 0,
    0, f, 0, 0,
    0, 0, (farClip + nearClip) * nf, -1,
    0, 0, 2 * farClip * nearClip * nf, 0,
  ]);

  const mvp = new Float32Array(16);
  for (let col = 0; col < 4; col += 1) {
    for (let row = 0; row < 4; row += 1) {
      let sum = 0;
      for (let k = 0; k < 4; k += 1) {
        sum += proj[k * 4 + row] * view[col * 4 + k];
      }
      mvp[col * 4 + row] = sum;
    }
  }
  return mvp;
}
