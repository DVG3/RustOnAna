// Soft studio PBR-lite anatomy shading:
// Fixed world-space studio rig (warm key, cool fill, hemisphere/environment
// ambient) with wrapped diffuse + broad roughness-clamped GGX specular, a
// subtle analytic studio environment reflection, and ACES filmic tone mapping.
// Designed to stay matte and readable instead of glossy/plastic.

struct Globals {
  view_proj: mat4x4<f32>,
  camera_pos: vec4<f32>,
  light_dir: vec4<f32>, // fixed world direction toward the warm key light
  fill_dir: vec4<f32>, // fixed world direction toward the cool fill light
  params: vec4<f32>, // near, far, -, -
  render_params: vec4<f32>, // contours, cavity, contrast, -
};

struct DrawData {
  base_color: vec4<f32>,
  params: vec4<f32>, // roughness, metallic, -, -
  sidinfo: vec4<u32>, // structure_id, -, -, -
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> draw: DrawData;
@group(2) @binding(0) var<storage, read> states: array<vec4<f32>>;

const PI: f32 = 3.14159265;

struct VsIn {
  @location(0) pos: vec3<f32>,
  @location(1) normal: vec3<f32>,
};

struct VsOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) world_pos: vec3<f32>,
  @location(1) normal: vec3<f32>,
};

struct FsOut {
  @location(0) color: vec4<f32>,
  @location(1) normal: vec4<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
  var out: VsOut;
  out.clip = globals.view_proj * vec4<f32>(in.pos, 1.0);
  out.world_pos = in.pos;
  out.normal = in.normal;
  return out;
}

// Narkowicz ACES filmic approximation (matches a standard PBR tone curve).
fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
  let a = 2.51;
  let b = 0.03;
  let c = 2.43;
  let d = 0.59;
  let e = 0.14;
  return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Cook-Torrance GGX direct specular for a dielectric-leaning material.
fn ggx_spec(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rough: f32) -> vec3<f32> {
  let ndl = max(dot(n, l), 0.0);
  if (ndl <= 0.0) {
    return vec3<f32>(0.0);
  }
  let ndv = max(dot(n, v), 1e-3);
  let h = normalize(v + l);
  let ndh = max(dot(n, h), 0.0);
  let vdh = max(dot(v, h), 0.0);
  let a = rough * rough;
  let a2 = a * a;
  let denom = ndh * ndh * (a2 - 1.0) + 1.0;
  let d = a2 / (PI * denom * denom + 1e-5);
  let k = (rough + 1.0) * (rough + 1.0) / 8.0;
  let g = (ndl / (ndl * (1.0 - k) + k)) * (ndv / (ndv * (1.0 - k) + k));
  let f = vec3<f32>(0.04) + (vec3<f32>(1.0) - vec3<f32>(0.04)) * pow(1.0 - vdh, 5.0);
  return f * (d * g / (4.0 * ndl * ndv + 1e-4)) * ndl;
}

// Analytic studio environment: soft sky/ground gradient + warm key and cool
// fill softboxes, blurred by roughness. Cheap alternative to an IBL cubemap.
fn studio_env(dir: vec3<f32>, rough: f32, key_dir: vec3<f32>, fill_dir: vec3<f32>) -> vec3<f32> {
  let up = clamp(dir.z * 0.5 + 0.5, 0.0, 1.0);
  let ground = vec3<f32>(0.24, 0.23, 0.21);
  let sky = vec3<f32>(0.58, 0.63, 0.70);
  var c = mix(ground, sky, smoothstep(0.0, 1.0, up));
  let soft = mix(0.55, 0.25, rough);
  let hard = mix(0.92, 0.60, rough);
  let key_lobe = smoothstep(soft, hard, dot(dir, key_dir));
  c += vec3<f32>(1.0, 0.92, 0.82) * key_lobe * mix(1.15, 0.45, rough);
  let fill_lobe = smoothstep(soft, hard, dot(dir, fill_dir));
  c += vec3<f32>(0.76, 0.85, 1.0) * fill_lobe * mix(0.45, 0.18, rough);
  return c;
}

@fragment
fn fs_main(in: VsOut) -> FsOut {
  let st = states[draw.sidinfo.x];
  if (st.x <= 0.001) {
    discard;
  }
  let n0 = normalize(in.normal);
  let v = normalize(globals.camera_pos.xyz - in.world_pos);
  // Orient the normal toward the viewer so open sheets / two-sided material
  // shade consistently on both faces.
  let n = n0 * select(-1.0, 1.0, dot(n0, v) >= 0.0);

  let key_dir = normalize(globals.light_dir.xyz);
  let fill_dir = normalize(globals.fill_dir.xyz);
  let base = draw.base_color.rgb;

  // Soft three-point studio diffuse: wrapped warm key, cool fill, hemisphere
  // ambient (sky/ground bounce). Energy roughly matches a studio PBR setup.
  let ndl = dot(n, key_dir);
  let key_wrap = clamp((ndl + 0.22) / 1.22, 0.0, 1.0);
  let key_smooth = key_wrap * key_wrap * (3.0 - 2.0 * key_wrap);
  let fill_ndl = max(dot(n, fill_dir), 0.0);
  let hemi = 0.5 + 0.5 * n.z;
  let ambient = mix(vec3<f32>(0.32, 0.34, 0.29), vec3<f32>(0.86, 0.89, 0.94), hemi) * 0.48;
  let key_col = vec3<f32>(1.0, 0.92, 0.82) * (0.56 * key_smooth);
  let fill_col = vec3<f32>(0.76, 0.85, 1.0) * (0.26 * fill_ndl);
  let raw_irr = ambient + key_col + fill_col;
  let contrast = clamp(globals.render_params.z, 0.5, 1.5);
  let irr = max(vec3<f32>(0.06), (raw_irr - vec3<f32>(0.62)) * contrast + vec3<f32>(0.62));

  var color = base * irr;

  // Matte tissue specular: clamp roughness to a soft range and treat every
  // material as dielectric-leaning (~3% metallic), so nothing turns glossy.
  let rough = clamp(draw.params.x, 0.50, 0.75);
  let spec_f0 = mix(vec3<f32>(0.04), base, 0.03);
  let key_spec = ggx_spec(n, v, key_dir, rough) * vec3<f32>(1.0, 0.92, 0.82) * 1.8;
  let fill_spec = ggx_spec(n, v, fill_dir, rough) * vec3<f32>(0.76, 0.85, 1.0) * 0.9;
  color += key_spec + fill_spec;

  // Soft environment reflection (broad studio softboxes) at grazing angles.
  let ndv = clamp(dot(n, v), 0.0, 1.0);
  let r = reflect(-v, n);
  let env = studio_env(r, rough, key_dir, fill_dir);
  let fresnel = spec_f0 + (vec3<f32>(1.0) - spec_f0) * pow(1.0 - ndv, 5.0);
  color += env * fresnel * 0.60;

  // Subtle cool atmosphere at silhouettes (much softer than a plastic rim).
  color += vec3<f32>(0.16, 0.18, 0.22) * (pow(1.0 - ndv, 4.0) * 0.25 * (0.35 + 0.65 * key_smooth));

  // Selection / hover highlights stay vivid and unmistakable against the
  // anatomy palette: bright cool cyan, distinct from pastel fascia teal.
  let sel = st.y;
  let hov = st.z;
  color = mix(color, vec3<f32>(0.14, 0.74, 0.95), sel * 0.62);
  color += vec3<f32>(0.35, 0.85, 1.0) * (pow(1.0 - ndv, 3.0) * sel * 0.25);
  color = mix(color, vec3<f32>(0.82, 0.95, 1.0), hov * 0.26);

  // ACES filmic tone mapping with studio exposure.
  color = aces_filmic(color * 0.95);

  var out: FsOut;
  out.color = vec4<f32>(color, st.x);
  // Store viewer-oriented normal with alpha=1.0 so post-pass can distinguish
  // geometry from background (alpha=0.0) and detect true creases cleanly.
  out.normal = vec4<f32>(n * 0.5 + 0.5, 1.0);
  return out;
}

// Highlight-mode mask pass: rasterise the highlighted structure's silhouette
// with no depth test so it stays visible through occluding structures. The
// post pass reads the mask to draw the pulsing x-ray glow.
@vertex
fn vs_mask(@location(0) pos: vec3<f32>) -> @builtin(position) vec4<f32> {
  return globals.view_proj * vec4<f32>(pos, 1.0);
}

@fragment
fn fs_mask() -> @location(0) vec4<f32> {
  return vec4<f32>(1.0, 0.0, 0.0, 1.0);
}
