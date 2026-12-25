// Single fullscreen pass:
// 1. Subtle radial studio backdrop for background pixels (normal.a < 0.5)
// 2. Compact FXAA on the rendered scene color
// 3. Screen-space cavity / micro-AO (8-tap two-ring depth occlusion)
// 4. Crisp illustrative silhouette & crease contours from depth + normals

struct Globals {
  view_proj: mat4x4<f32>,
  camera_pos: vec4<f32>,
  light_dir: vec4<f32>,
  fill_dir: vec4<f32>,
  params: vec4<f32>, // near, far, -, -
  render_params: vec4<f32>, // contours, cavity, contrast, -
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var scene_tex: texture_2d<f32>;
@group(1) @binding(1) var normal_tex: texture_2d<f32>;
@group(1) @binding(2) var depth_tex: texture_depth_2d;
@group(1) @binding(3) var lin_sampler: sampler;
@group(1) @binding(4) var highlight_tex: texture_2d<f32>;

struct VsOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) uv: vec2<f32>,
};

@vertex
fn vs_post(@builtin(vertex_index) vid: u32) -> VsOut {
  var out: VsOut;
  let x = f32((vid << 1u) & 2u);
  let y = f32(vid & 2u);
  out.uv = vec2<f32>(x, y);
  out.clip = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
  return out;
}

fn luma(c: vec3<f32>) -> f32 {
  return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

fn tap(uv: vec2<f32>) -> vec3<f32> {
  return textureSampleLevel(scene_tex, lin_sampler, uv, 0.0).rgb;
}

fn linear_depth(z: f32, near: f32, far: f32) -> f32 {
  return near * far / (far - z * (far - near));
}

fn decode_normal(v: vec3<f32>) -> vec3<f32> {
  let n = v * 2.0 - 1.0;
  let len2 = dot(n, n);
  return n * inverseSqrt(max(len2, 1e-6));
}

fn mask_at(c: vec2<i32>, max_c: vec2<i32>) -> f32 {
  return textureLoad(highlight_tex, clamp(c, vec2<i32>(0), max_c), 0).r;
}

// Average silhouette coverage over two Chebyshev-radius rings (8 taps each),
// giving a soft 2-px outline band starting at `r0`.
fn mask_ring(c0: vec2<i32>, max_c: vec2<i32>, r0: i32) -> f32 {
  var sum = 0.0;
  for (var k = 0; k < 2; k = k + 1) {
    let r = r0 + k;
    sum += mask_at(c0 + vec2<i32>(r, 0), max_c);
    sum += mask_at(c0 + vec2<i32>(-r, 0), max_c);
    sum += mask_at(c0 + vec2<i32>(0, r), max_c);
    sum += mask_at(c0 + vec2<i32>(0, -r), max_c);
    sum += mask_at(c0 + vec2<i32>(r, r), max_c);
    sum += mask_at(c0 + vec2<i32>(-r, r), max_c);
    sum += mask_at(c0 + vec2<i32>(r, -r), max_c);
    sum += mask_at(c0 + vec2<i32>(-r, -r), max_c);
  }
  return sum / 16.0;
}

// Highlight mode: pulsing cyan-white x-ray glow around and over the selected
// structure. The mask is depth-independent, so the glow is visible through any
// occluding structure. Pulse comes from globals.render_params.w (0 = off).
fn highlight_glow(col_in: vec3<f32>, c0: vec2<i32>, max_c: vec2<i32>) -> vec3<f32> {
  let pulse = clamp(globals.render_params.w, 0.0, 1.0);
  if (pulse <= 0.0005) {
    return col_in;
  }
  let m0 = mask_at(c0, max_c);
  let open = 1.0 - m0;
  let inner = clamp(mask_ring(c0, max_c, 1) * 2.4, 0.0, 1.0) * open;
  let outer = clamp(mask_ring(c0, max_c, 3) * 2.8, 0.0, 1.0) * open;
  let cyan = vec3<f32>(0.24, 0.78, 1.0);
  let hot = vec3<f32>(0.94, 0.99, 1.0);
  var col = col_in;
  // Faint see-through fill over the projected silhouette.
  col = mix(col, cyan, m0 * (0.06 + 0.16 * pulse));
  // Soft outer halo.
  col += cyan * outer * (0.10 + 0.32 * pulse);
  // Bright outline core.
  col = mix(col, hot, inner * (0.42 + 0.58 * pulse));
  return col;
}

@fragment
fn fs_post(in: VsOut) -> @location(0) vec4<f32> {
  let dims = vec2<f32>(textureDimensions(scene_tex, 0));
  let texel = 1.0 / dims;
  let uv = in.uv;
  let max_c = vec2<i32>(i32(dims.x) - 1, i32(dims.y) - 1);
  let c0 = clamp(vec2<i32>(in.clip.xy), vec2<i32>(0), max_c);

  let n_raw0 = textureLoad(normal_tex, c0, 0);
  let is_bg = n_raw0.a < 0.5;

  // ---- FXAA (compact luma-based edge blend) ----------------------------
  let rgbM = tap(uv);
  let lM = luma(rgbM);
  let lNW = luma(tap(uv + vec2<f32>(-1.0, -1.0) * texel));
  let lNE = luma(tap(uv + vec2<f32>(1.0, -1.0) * texel));
  let lSW = luma(tap(uv + vec2<f32>(-1.0, 1.0) * texel));
  let lSE = luma(tap(uv + vec2<f32>(1.0, 1.0) * texel));
  let lMin = min(lM, min(min(lNW, lNE), min(lSW, lSE)));
  let lMax = max(lM, max(max(lNW, lNE), max(lSW, lSE)));
  var col = rgbM;
  if (lMax - lMin > max(0.02, lMax * 0.10)) {
    let dir = vec2<f32>(
      -((lNW + lNE) - (lSW + lSE)),
      ((lNW + lSW) - (lNE + lSE)));
    let dirReduce = max((lNW + lNE + lSW + lSE) * 0.25 * 0.25, 0.002);
    let rcpDirMin = 1.0 / (min(abs(dir.x), abs(dir.y)) + dirReduce);
    let d = clamp(dir * rcpDirMin, vec2<f32>(-8.0), vec2<f32>(8.0)) * texel;
    let rgbA = 0.5 * (tap(uv + d * (1.0 / 3.0 - 0.5)) + tap(uv + d * (2.0 / 3.0 - 0.5)));
    let rgbB = rgbA * 0.5 + 0.25 * (tap(uv + d * -0.5) + tap(uv + d * 0.5));
    let lB = luma(rgbB);
    if (lB < lMin || lB > lMax) {
      col = rgbA;
    } else {
      col = rgbB;
    }
  }

  // ---- radial studio backdrop for pure background pixels ---------------
  if (is_bg) {
    let p = (uv - vec2<f32>(0.5, 0.46)) * vec2<f32>(dims.x / dims.y, 1.0);
    let r2 = clamp(dot(p, p), 0.0, 1.6);
    let center_bg = vec3<f32>(0.056, 0.068, 0.094);
    let edge_bg = vec3<f32>(0.018, 0.022, 0.032);
    col = mix(center_bg, edge_bg, smoothstep(0.0, 1.25, r2));
    col = highlight_glow(col, c0, max_c);
    return vec4<f32>(col, 1.0);
  }

  // ---- depth + normal contours on geometry -----------------------------
  let near = globals.params.x;
  let far = globals.params.y;
  let cN = clamp(c0 + vec2<i32>(0, -1), vec2<i32>(0), max_c);
  let cS = clamp(c0 + vec2<i32>(0, 1), vec2<i32>(0), max_c);
  let cE = clamp(c0 + vec2<i32>(1, 0), vec2<i32>(0), max_c);
  let cW = clamp(c0 + vec2<i32>(-1, 0), vec2<i32>(0), max_c);

  let d0 = linear_depth(textureLoad(depth_tex, c0, 0), near, far);
  let dN = linear_depth(textureLoad(depth_tex, cN, 0), near, far);
  let dS = linear_depth(textureLoad(depth_tex, cS, 0), near, far);
  let dE = linear_depth(textureLoad(depth_tex, cE, 0), near, far);
  let dW = linear_depth(textureLoad(depth_tex, cW, 0), near, far);

  // Foreground-biased depth edge: strongly outlines silhouettes against the
  // background and sharper overlapping structure steps.
  let inv_d = 1.0 / max(d0, 1e-4);
  let dz_raw = max(
    max(abs(d0 - dN), abs(d0 - dS)),
    max(abs(d0 - dE), abs(d0 - dW))) * inv_d;
  let depth_edge = smoothstep(0.009, 0.032, dz_raw);

  // Normal creases using signed dot product on viewer-oriented normals.
  // Ignore background neighbors (handled by depth_edge above).
  let n0 = decode_normal(n_raw0.xyz);
  let nrN = textureLoad(normal_tex, cN, 0);
  let nrS = textureLoad(normal_tex, cS, 0);
  let nrE = textureLoad(normal_tex, cE, 0);
  let nrW = textureLoad(normal_tex, cW, 0);
  let gN = select(0.0, 1.0 - dot(n0, decode_normal(nrN.xyz)), nrN.a >= 0.5);
  let gS = select(0.0, 1.0 - dot(n0, decode_normal(nrS.xyz)), nrS.a >= 0.5);
  let gE = select(0.0, 1.0 - dot(n0, decode_normal(nrE.xyz)), nrE.a >= 0.5);
  let gW = select(0.0, 1.0 - dot(n0, decode_normal(nrW.xyz)), nrW.a >= 0.5);
  let nd = max(max(gN, gS), max(gE, gW));
  let normal_edge = smoothstep(0.11, 0.44, nd) * 0.62;

  // ---- screen-space cavity / micro-AO (8-tap two-ring) -----------------
  // Tight ring (2 px) catches fine grooves, sulci, sutures, costal edges;
  // outer ring (5 px) darkens crevices between muscles and deeper organs.
  var offsets = array<vec2<i32>, 8>(
    vec2<i32>( 2,  0), vec2<i32>(-2,  0),
    vec2<i32>( 0,  2), vec2<i32>( 0, -2),
    vec2<i32>( 4,  4), vec2<i32>(-4,  4),
    vec2<i32>( 4, -4), vec2<i32>(-4, -4)
  );
  var occ = 0.0;
  var weight_sum = 0.0;
  for (var i = 0; i < 8; i = i + 1) {
    let sc = clamp(c0 + offsets[i], vec2<i32>(0), max_c);
    let sn = textureLoad(normal_tex, sc, 0);
    if (sn.a < 0.5) {
      continue;
    }
    let sd = linear_depth(textureLoad(depth_tex, sc, 0), near, far);
    // Relative depth difference: positive when neighbor is closer to camera.
    let rel = (d0 - sd) * inv_d;
    // Range-check so far-apart foreground silhouettes don't create dark halos.
    let bias = 0.0025;
    let range_w = 1.0 - smoothstep(0.025, 0.095, abs(rel));
    let depth_occ = smoothstep(bias, 0.022, rel) * range_w;
    // Slight weight boost for closer ring.
    let ring_w = select(0.75, 1.0, i < 4);
    occ += depth_occ * ring_w;
    weight_sum += ring_w;
  }
  let cavity_strength = clamp(globals.render_params.y, 0.0, 1.5);
  let ao = 1.0 - clamp((occ / max(weight_sum, 1.0)) * 0.95 * cavity_strength, 0.0, 0.72);
  col *= ao;

  // ---- apply crisp atlas contours --------------------------------------
  let contour_strength = clamp(globals.render_params.x, 0.0, 1.5);
  let edge = clamp(max(depth_edge * 0.85, normal_edge), 0.0, 1.0);
  let ink = vec3<f32>(0.010, 0.013, 0.020);
  col = mix(col, ink, clamp(edge * 0.62 * contour_strength, 0.0, 0.92));

  col = highlight_glow(col, c0, max_c);
  return vec4<f32>(col, 1.0);
}
