/**
 * GPU renderer contract and WebGL2 implementation (with 2D canvas fallback).
 *
 * Supports smooth continuous GPU morphing between two flat `[x, y, z, ...]`
 * comoving coordinate buffers (Model A and Model B), plus orbit rotation and zoom.
 */

const POSITION_STRIDE = 3;
const DEFAULT_CAMERA_DISTANCE_MPC = 12000;
const MIN_CAMERA_DISTANCE_MPC = 500;
const MAX_CAMERA_DISTANCE_MPC = 60000;
const CAMERA_ZOOM_STEP = 1.12;
const ORBIT_SENSITIVITY_RAD_PER_PX = 0.008;
const MAX_PITCH_RAD = Math.PI / 2 - 0.02;
const FOV_Y_RAD = Math.PI / 3;
const NEAR_CLIP_MPC = 10;
const FAR_CLIP_MPC = 200000;
const POINT_SIZE_PX = 2.6;
const MAX_DEVICE_PIXEL_RATIO = 3;

function getDisplayDpr(): number {
  return Math.max(1, Math.min(MAX_DEVICE_PIXEL_RATIO, window.devicePixelRatio || 1));
}

function syncCanvasBackingSize(canvas: HTMLCanvasElement): { width: number; height: number; dpr: number } {
  const dpr = getDisplayDpr();
  const rect = canvas.getBoundingClientRect();
  const targetWidth = Math.max(1, Math.round(rect.width * dpr));
  const targetHeight = Math.max(1, Math.round(rect.height * dpr));
  if (canvas.width !== targetWidth || canvas.height !== targetHeight) {
    canvas.width = targetWidth;
    canvas.height = targetHeight;
  }
  return { width: canvas.width, height: canvas.height, dpr };
}

/** Deep observatory background color (RGBA in [0, 1]). */
const CLEAR_COLOR_RGBA: readonly [number, number, number, number] = [0.03, 0.04, 0.07, 1.0];
/** Model A accent color (cyan-blue). */
const COLOR_MODEL_A: readonly [number, number, number] = [0.35, 0.78, 1.0];
/** Model B accent color (amber). */
const COLOR_MODEL_B: readonly [number, number, number] = [1.0, 0.65, 0.25];
/** Isotropic reference overlay color (translucent emerald). */
const COLOR_ISOTROPIC: readonly [number, number, number] = [0.25, 0.9, 0.55];
const SPLIT_DIVIDER_CLEAR_RGBA: readonly [number, number, number, number] = [0.05, 0.06, 0.1, 1.0];

export type ViewMode = "morph" | "split" | "six";

export interface CosmographyRenderer {
  attach(canvas: HTMLCanvasElement): void;
  setPositionsA(positions: Float32Array): void;
  setPositionsB(positions: Float32Array): void;
  setIsotropicPositions(positions: Float32Array): void;
  setIsotropicVisible(visible: boolean): void;
  setViewMode(mode: ViewMode): void;
  setMorphFactor(alpha: number): void;
  render(): void;
  dispose(): void;
}

const VERTEX_SHADER_SRC = `#version 300 es
precision highp float;

layout(location = 0) in vec3 a_posA;
layout(location = 1) in vec3 a_posB;

uniform mat4 u_mvp;
uniform float u_morph;
uniform float u_pointSize;

void main() {
  vec3 pos = mix(a_posA, a_posB, clamp(u_morph, 0.0, 1.0));
  gl_Position = u_mvp * vec4(pos, 1.0);
  gl_PointSize = u_pointSize;
}
`;

const FRAGMENT_SHADER_SRC = `#version 300 es
precision mediump float;

uniform vec3 u_color;
out vec4 outColor;

void main() {
  vec2 c = gl_PointCoord - vec2(0.5);
  if (dot(c, c) > 0.25) {
    discard;
  }
  outColor = vec4(u_color, 0.85);
}
`;

function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) {
    throw new Error("error.renderer.shader_create");
  }
  gl.shaderSource(shader, src);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const info = gl.getShaderInfoLog(shader) ?? "";
    gl.deleteShader(shader);
    throw new Error(`error.renderer.shader_compile:${info}`);
  }
  return shader;
}

function buildMvpMatrix(
  yaw: number,
  pitch: number,
  distance: number,
  aspect: number,
): Float32Array {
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
  let rx = fy * 1 - fz * 0;
  let ry = fz * 0 - fx * 1;
  let rz = 0;
  const rLen = Math.hypot(rx, ry, rz) || 1;
  rx /= rLen;
  ry /= rLen;
  rz /= rLen;

  const ux = ry * fz - rz * fy;
  const uy = rz * fx - rx * fz;
  const uz = rx * fy - ry * fx;

  // View matrix (column-major).
  const tx = -(rx * ex + ry * ey + rz * ez);
  const ty = -(ux * ex + uy * ey + uz * ez);
  const tz = fx * ex + fy * ey + fz * ez;

  const view = new Float32Array([
    rx, ux, -fx, 0,
    ry, uy, -fy, 0,
    rz, uz, -fz, 0,
    tx, ty, tz, 1,
  ]);

  // Perspective projection (column-major).
  const f = 1 / Math.tan(FOV_Y_RAD / 2);
  const nf = 1 / (NEAR_CLIP_MPC - FAR_CLIP_MPC);
  const proj = new Float32Array([
    f / aspect, 0, 0, 0,
    0, f, 0, 0,
    0, 0, (FAR_CLIP_MPC + NEAR_CLIP_MPC) * nf, -1,
    0, 0, 2 * FAR_CLIP_MPC * NEAR_CLIP_MPC * nf, 0,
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

/**
 * Interactive WebGL2 point-cloud renderer supporting GPU morphing between models A and B.
 * Falls back gracefully to a blank Canvas 2D projection if WebGL2 is unavailable.
 */
export class WebGl2CosmographyRenderer implements CosmographyRenderer {
  private canvas: HTMLCanvasElement | null = null;
  private gl: WebGL2RenderingContext | null = null;
  private ctx2d: CanvasRenderingContext2D | null = null;
  private program: WebGLProgram | null = null;
  private bufA: WebGLBuffer | null = null;
  private bufB: WebGLBuffer | null = null;
  private bufIso: WebGLBuffer | null = null;
  private vao: WebGLVertexArrayObject | null = null;
  private vaoIso: WebGLVertexArrayObject | null = null;
  private uMvp: WebGLUniformLocation | null = null;
  private uMorph: WebGLUniformLocation | null = null;
  private uPointSize: WebGLUniformLocation | null = null;
  private uColor: WebGLUniformLocation | null = null;

  private posA: Float32Array = new Float32Array(0);
  private posB: Float32Array = new Float32Array(0);
  private posIso: Float32Array = new Float32Array(0);
  private isoVisible = false;
  private viewMode: ViewMode = "morph";
  private morph = 0;
  private yaw = 0.6;
  private pitch = 0.35;
  private distance = DEFAULT_CAMERA_DISTANCE_MPC;
  private dragging = false;
  private lastX = 0;
  private lastY = 0;
  private resizeObserver: ResizeObserver | null = null;
  private currentDpr = 1;

  private readonly onPointerDown = (e: PointerEvent): void => {
    this.dragging = true;
    this.lastX = e.clientX;
    this.lastY = e.clientY;
    this.canvas?.setPointerCapture(e.pointerId);
  };

  private readonly onPointerMove = (e: PointerEvent): void => {
    if (!this.dragging) {
      return;
    }
    const dx = e.clientX - this.lastX;
    const dy = e.clientY - this.lastY;
    this.lastX = e.clientX;
    this.lastY = e.clientY;
    this.yaw -= dx * ORBIT_SENSITIVITY_RAD_PER_PX;
    this.pitch = Math.max(
      -MAX_PITCH_RAD,
      Math.min(MAX_PITCH_RAD, this.pitch + dy * ORBIT_SENSITIVITY_RAD_PER_PX),
    );
    this.render();
  };

  private readonly onPointerUp = (): void => {
    this.dragging = false;
  };

  private readonly onWheel = (e: WheelEvent): void => {
    e.preventDefault();
    const factor = e.deltaY > 0 ? CAMERA_ZOOM_STEP : 1 / CAMERA_ZOOM_STEP;
    this.distance = Math.max(
      MIN_CAMERA_DISTANCE_MPC,
      Math.min(MAX_CAMERA_DISTANCE_MPC, this.distance * factor),
    );
    this.render();
  };

  attach(canvas: HTMLCanvasElement): void {
    this.canvas = canvas;
    canvas.addEventListener("pointerdown", this.onPointerDown);
    canvas.addEventListener("pointermove", this.onPointerMove);
    canvas.addEventListener("pointerup", this.onPointerUp);
    canvas.addEventListener("pointercancel", this.onPointerUp);
    canvas.addEventListener("wheel", this.onWheel, { passive: false });

    if (typeof ResizeObserver !== "undefined") {
      this.resizeObserver = new ResizeObserver(() => {
        this.render();
      });
      this.resizeObserver.observe(canvas);
    }

    const gl = canvas.getContext("webgl2", { antialias: true });
    if (!gl) {
      this.ctx2d = canvas.getContext("2d");
      this.render();
      return;
    }

    this.gl = gl;
    const vs = compileShader(gl, gl.VERTEX_SHADER, VERTEX_SHADER_SRC);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, FRAGMENT_SHADER_SRC);
    const program = gl.createProgram();
    if (!program) {
      throw new Error("error.renderer.program_create");
    }
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    this.program = program;

    this.uMvp = gl.getUniformLocation(program, "u_mvp");
    this.uMorph = gl.getUniformLocation(program, "u_morph");
    this.uPointSize = gl.getUniformLocation(program, "u_pointSize");
    this.uColor = gl.getUniformLocation(program, "u_color");

    this.vao = gl.createVertexArray();
    this.bufA = gl.createBuffer();
    this.bufB = gl.createBuffer();
    gl.bindVertexArray(this.vao);

    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufA);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, POSITION_STRIDE, gl.FLOAT, false, 0, 0);

    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufB);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, POSITION_STRIDE, gl.FLOAT, false, 0, 0);

    this.vaoIso = gl.createVertexArray();
    this.bufIso = gl.createBuffer();
    gl.bindVertexArray(this.vaoIso);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufIso);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, POSITION_STRIDE, gl.FLOAT, false, 0, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, POSITION_STRIDE, gl.FLOAT, false, 0, 0);

    gl.bindVertexArray(null);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.enable(gl.DEPTH_TEST);
    this.render();
  }

  setPositionsA(positions: Float32Array): void {
    this.posA = positions;
    if (this.gl && this.bufA) {
      this.gl.bindBuffer(this.gl.ARRAY_BUFFER, this.bufA);
      this.gl.bufferData(this.gl.ARRAY_BUFFER, positions, this.gl.STATIC_DRAW);
    }
    if (this.posB.length === 0) {
      this.setPositionsB(positions);
    }
    this.render();
  }

  setPositionsB(positions: Float32Array): void {
    this.posB = positions;
    if (this.gl && this.bufB) {
      this.gl.bindBuffer(this.gl.ARRAY_BUFFER, this.bufB);
      this.gl.bufferData(this.gl.ARRAY_BUFFER, positions, this.gl.STATIC_DRAW);
    }
    this.render();
  }

  setIsotropicPositions(positions: Float32Array): void {
    this.posIso = positions;
    if (this.gl && this.bufIso) {
      this.gl.bindBuffer(this.gl.ARRAY_BUFFER, this.bufIso);
      this.gl.bufferData(this.gl.ARRAY_BUFFER, positions, this.gl.STATIC_DRAW);
    }
    this.render();
  }

  setIsotropicVisible(visible: boolean): void {
    this.isoVisible = visible;
    this.render();
  }

  setViewMode(mode: ViewMode): void {
    this.viewMode = mode;
    this.render();
  }

  setMorphFactor(alpha: number): void {
    this.morph = Math.max(0, Math.min(1, alpha));
    this.render();
  }

  private drawGlPass(
    gl: WebGL2RenderingContext,
    x: number,
    y: number,
    width: number,
    height: number,
    morphFactor: number,
    color: readonly [number, number, number],
    clearRgba: readonly [number, number, number, number],
  ): void {
    gl.viewport(x, y, width, height);
    gl.scissor(x, y, width, height);
    gl.clearColor(clearRgba[0], clearRgba[1], clearRgba[2], clearRgba[3]);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    const aspect = width / Math.max(1, height);
    const mvp = buildMvpMatrix(this.yaw, this.pitch, this.distance, aspect);
    gl.useProgram(this.program);
    gl.uniformMatrix4fv(this.uMvp, false, mvp);
    gl.uniform1f(this.uPointSize, POINT_SIZE_PX * this.currentDpr);

    if (this.isoVisible && this.posIso.length >= POSITION_STRIDE && this.vaoIso) {
      gl.uniform1f(this.uMorph, 0);
      gl.uniform3f(this.uColor, COLOR_ISOTROPIC[0], COLOR_ISOTROPIC[1], COLOR_ISOTROPIC[2]);
      gl.bindVertexArray(this.vaoIso);
      gl.drawArrays(gl.POINTS, 0, Math.floor(this.posIso.length / POSITION_STRIDE));
    }

    const count = Math.min(this.posA.length, this.posB.length) / POSITION_STRIDE;
    if (count > 0 && this.vao) {
      gl.uniform1f(this.uMorph, morphFactor);
      gl.uniform3f(this.uColor, color[0], color[1], color[2]);
      gl.bindVertexArray(this.vao);
      gl.drawArrays(gl.POINTS, 0, Math.floor(count));
    }
    gl.bindVertexArray(null);
  }

  private drawCanvas2dPass(
    ctx: CanvasRenderingContext2D,
    ox: number,
    width: number,
    height: number,
    morphFactor: number,
    color: readonly [number, number, number],
    bg: string,
  ): void {
    ctx.fillStyle = bg;
    ctx.fillRect(ox, 0, width, height);
    const scale = Math.min(width, height) / (2 * this.distance);
    const cx = ox + width / 2;
    const cy = height / 2;
    const cyaw = Math.cos(this.yaw);
    const syaw = Math.sin(this.yaw);

    if (this.isoVisible && this.posIso.length >= POSITION_STRIDE) {
      ctx.fillStyle = `rgba(${Math.round(COLOR_ISOTROPIC[0] * 255)}, ${Math.round(COLOR_ISOTROPIC[1] * 255)}, ${Math.round(COLOR_ISOTROPIC[2] * 255)}, 0.55)`;
      const isoCount = Math.floor(this.posIso.length / POSITION_STRIDE);
      for (let i = 0; i < isoCount; i += 1) {
        const idx = i * POSITION_STRIDE;
        const rx = this.posIso[idx] * cyaw - this.posIso[idx + 1] * syaw;
        ctx.fillRect(cx + rx * scale, cy - this.posIso[idx + 2] * scale, 2, 2);
      }
    }

    const count = Math.min(this.posA.length, this.posB.length) / POSITION_STRIDE;
    if (count <= 0) {
      return;
    }
    ctx.fillStyle = `rgba(${Math.round(color[0] * 255)}, ${Math.round(color[1] * 255)}, ${Math.round(color[2] * 255)}, 0.8)`;
    for (let i = 0; i < count; i += 1) {
      const idx = i * POSITION_STRIDE;
      const x = this.posA[idx] * (1 - morphFactor) + this.posB[idx] * morphFactor;
      const y = this.posA[idx + 1] * (1 - morphFactor) + this.posB[idx + 1] * morphFactor;
      const z = this.posA[idx + 2] * (1 - morphFactor) + this.posB[idx + 2] * morphFactor;
      const rx = x * cyaw - y * syaw;
      ctx.fillRect(cx + rx * scale, cy - z * scale, 2, 2);
    }
  }

  render(): void {
    const canvas = this.canvas;
    if (!canvas) {
      return;
    }

    const { width, height, dpr } = syncCanvasBackingSize(canvas);
    this.currentDpr = dpr;
    if (width <= 1 && height <= 1) {
      return;
    }

    const morphedColor: readonly [number, number, number] = [
      COLOR_MODEL_A[0] * (1 - this.morph) + COLOR_MODEL_B[0] * this.morph,
      COLOR_MODEL_A[1] * (1 - this.morph) + COLOR_MODEL_B[1] * this.morph,
      COLOR_MODEL_A[2] * (1 - this.morph) + COLOR_MODEL_B[2] * this.morph,
    ];

    if (this.gl && this.program && this.vao) {
      const gl = this.gl;
      gl.enable(gl.SCISSOR_TEST);
      if (this.viewMode === "split") {
        const half = Math.floor(canvas.width / 2);
        this.drawGlPass(gl, 0, 0, half, canvas.height, 0, COLOR_MODEL_A, CLEAR_COLOR_RGBA);
        this.drawGlPass(
          gl,
          half,
          0,
          canvas.width - half,
          canvas.height,
          1,
          COLOR_MODEL_B,
          SPLIT_DIVIDER_CLEAR_RGBA,
        );
      } else {
        this.drawGlPass(
          gl,
          0,
          0,
          canvas.width,
          canvas.height,
          this.morph,
          morphedColor,
          CLEAR_COLOR_RGBA,
        );
      }
      gl.disable(gl.SCISSOR_TEST);
      return;
    }

    if (this.ctx2d) {
      if (this.viewMode === "split") {
        const half = Math.floor(canvas.width / 2);
        this.drawCanvas2dPass(this.ctx2d, 0, half, canvas.height, 0, COLOR_MODEL_A, "#080a12");
        this.drawCanvas2dPass(
          this.ctx2d,
          half,
          canvas.width - half,
          canvas.height,
          1,
          COLOR_MODEL_B,
          "#0d1019",
        );
      } else {
        this.drawCanvas2dPass(
          this.ctx2d,
          0,
          canvas.width,
          canvas.height,
          this.morph,
          morphedColor,
          "#080a12",
        );
      }
    }
  }

  dispose(): void {
    if (this.canvas) {
      this.canvas.removeEventListener("pointerdown", this.onPointerDown);
      this.canvas.removeEventListener("pointermove", this.onPointerMove);
      this.canvas.removeEventListener("pointerup", this.onPointerUp);
      this.canvas.removeEventListener("pointercancel", this.onPointerUp);
      this.canvas.removeEventListener("wheel", this.onWheel);
    }
    this.resizeObserver?.disconnect();
    this.resizeObserver = null;
    if (this.gl) {
      this.gl.deleteBuffer(this.bufA);
      this.gl.deleteBuffer(this.bufB);
      this.gl.deleteBuffer(this.bufIso);
      this.gl.deleteVertexArray(this.vao);
      this.gl.deleteVertexArray(this.vaoIso);
      this.gl.deleteProgram(this.program);
    }
    this.canvas = null;
    this.gl = null;
    this.ctx2d = null;
  }
}
