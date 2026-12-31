/**
 * WebGL2 GLSL ES 3.00 shaders for standard point clouds and instanced LOD tile rendering.
 */

export const VERTEX_SHADER_SRC = `#version 300 es
precision highp float;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in float a_scalar;
layout(location = 2) in float a_mag;

uniform mat4 u_mvp;
uniform float u_pointSize;
uniform highp int u_sizeByMag;
uniform float u_magMin;
uniform float u_magMax;
out float v_scalar;
out float v_magBright;

void main() {
  gl_Position = u_mvp * vec4(a_pos, 1.0);
  if (u_sizeByMag == 1) {
    if (!isnan(a_mag) && !isinf(a_mag)) {
      float span = max(u_magMax - u_magMin, 0.5);
      float b = clamp((u_magMax - a_mag) / span, 0.0, 1.0);
      float bSqrt = sqrt(max(b, 0.0));
      float sizeCurve = b * b * bSqrt;
      float brightCurve = b * bSqrt;
      gl_PointSize = max(1.5, u_pointSize * (0.55 + 4.4 * sizeCurve));
      v_magBright = 0.20 + 0.80 * brightCurve;
    } else {
      gl_PointSize = u_pointSize;
      v_magBright = 0.45;
    }
  } else {
    gl_PointSize = u_pointSize;
    v_magBright = 1.0;
  }
  v_scalar = a_scalar;
}
`;

export const FRAGMENT_SHADER_SRC = `#version 300 es
precision mediump float;

uniform vec4 u_color;
uniform int u_useScalarMap;
uniform highp int u_sizeByMag;
uniform highp int u_isLine;
uniform sampler2D u_lut;
uniform float u_minVal;
uniform float u_maxVal;
uniform int u_useLog;
uniform int u_invertScale;
uniform float u_alpha;
uniform vec3 u_missingColor;

in float v_scalar;
in float v_magBright;
out vec4 outColor;

void main() {
  if (u_isLine != 0) {
    outColor = u_color;
    return;
  }

  vec2 c = gl_PointCoord - vec2(0.5);
  float r2Norm = dot(c, c) * 4.0;
  if (r2Norm > 1.0) {
    discard;
  }

  vec3 baseRgb = u_color.rgb;
  float baseAlpha = u_color.a;
  if (u_useScalarMap != 0) {
    if (isnan(v_scalar) || isinf(v_scalar)) {
      baseRgb = u_missingColor;
      baseAlpha = u_alpha * 0.45;
    } else {
      float t;
      if (u_useLog == 1 && u_minVal > 0.0) {
        if (v_scalar <= 0.0) {
          t = 0.0;
        } else {
          float lmin = log(u_minVal);
          float lmax = log(u_maxVal);
          t = clamp((log(v_scalar) - lmin) / max(lmax - lmin, 1e-6), 0.0, 1.0);
        }
      } else {
        float denom = max(u_maxVal - u_minVal, 1e-6);
        t = clamp((v_scalar - u_minVal) / denom, 0.0, 1.0);
      }
      if (u_invertScale == 1) {
        t = 1.0 - t;
      }
      baseRgb = texture(u_lut, vec2(t, 0.5)).rgb;
      baseAlpha = u_alpha;
    }
  }

  if (u_sizeByMag == 1) {
    float core = exp(-r2Norm * 14.0);
    float halo = exp(-r2Norm * 4.0) * (1.0 - r2Norm);
    float glow = clamp(core * 0.96 + halo * (0.25 + 0.45 * v_magBright), 0.0, 1.0);
    float starAlpha = baseAlpha * v_magBright * glow;
    if (starAlpha < 0.008) {
      discard;
    }
    vec3 starRgb = mix(baseRgb, vec3(1.0), clamp(core * (0.60 + 0.28 * v_magBright), 0.0, 0.92));
    outColor = vec4(starRgb, starAlpha);
    return;
  }

  outColor = vec4(baseRgb, baseAlpha);
}
`;

export const INSTANCED_VERTEX_SHADER_SRC = `#version 300 es
precision highp float;

layout(location = 0) in vec2 a_quad;
layout(location = 1) in vec3 a_pos;
layout(location = 2) in float a_scalar;

uniform mat4 u_mvp;
uniform float u_pointSize;
uniform vec2 u_viewportSize;
out vec2 v_quad;
out float v_scalar;

void main() {
  vec4 clip = u_mvp * vec4(a_pos, 1.0);
  vec2 offsetNdc = (a_quad * u_pointSize * 2.0) / max(u_viewportSize, vec2(1.0));
  gl_Position = vec4(clip.xy + offsetNdc * clip.w, clip.z, clip.w);
  v_quad = a_quad;
  v_scalar = a_scalar;
}
`;

export const INSTANCED_FRAGMENT_SHADER_SRC = `#version 300 es
precision mediump float;

uniform vec4 u_color;
uniform int u_useScalarMap;
uniform sampler2D u_lut;
uniform float u_minVal;
uniform float u_maxVal;
uniform int u_useLog;
uniform int u_invertScale;
uniform float u_alpha;
uniform vec3 u_missingColor;

in vec2 v_quad;
in float v_scalar;
out vec4 outColor;

void main() {
  float r = length(v_quad);
  if (r > 0.5) {
    discard;
  }
  float edgeAlpha = 1.0 - smoothstep(0.28, 0.5, r);
  if (u_useScalarMap == 0) {
    outColor = vec4(u_color.rgb, u_color.a * edgeAlpha);
    return;
  }
  if (isnan(v_scalar) || isinf(v_scalar)) {
    outColor = vec4(u_missingColor, u_alpha * 0.45 * edgeAlpha);
    return;
  }
  float t;
  if (u_useLog == 1 && u_minVal > 0.0) {
    if (v_scalar <= 0.0) {
      t = 0.0;
    } else {
      float lmin = log(u_minVal);
      float lmax = log(u_maxVal);
      t = clamp((log(v_scalar) - lmin) / max(lmax - lmin, 1e-6), 0.0, 1.0);
    }
  } else {
    float denom = max(u_maxVal - u_minVal, 1e-6);
    t = clamp((v_scalar - u_minVal) / denom, 0.0, 1.0);
  }
  if (u_invertScale == 1) {
    t = 1.0 - t;
  }
  vec3 rgb = texture(u_lut, vec2(t, 0.5)).rgb;
  outColor = vec4(rgb, u_alpha * edgeAlpha);
}
`;

export const QUAD_STRIP_VERTICES = new Float32Array([-0.5, -0.5, 0.5, -0.5, -0.5, 0.5, 0.5, 0.5]);

export function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) {
    throw new Error("error.renderer.shader_create");
  }
  gl.shaderSource(shader, src);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const info = gl.getShaderInfoLog(shader) ?? "";
    gl.deleteShader(shader);
    throw Object.assign(new Error("error.renderer.shader_compile"), {
      key: "error.renderer.shader_compile",
      params: { detail: info },
    });
  }
  return shader;
}

