// The edit pipeline. P_* and D_* constants are generated from the parameter table in lib.rs.
@group(0) @binding(0) var<storage, read> U: array<f32>;
@group(0) @binding(1) var photo: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;
@group(0) @binding(3) var brush: texture_2d_array<f32>;
struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@vertex fn vs(@builtin(vertex_index) i: u32) -> V { let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u)); return V(vec4f(p.x * 2. - 1., 1. - p.y * 2., 0., 1.), p); }

const L = vec3f(.2126, .7152, .0722);
fn lum(c: vec3f) -> f32 { return dot(c, L); }
fn u2(i: u32) -> vec2f { return vec2f(U[i], U[i + 1u]); }
fn u3(i: u32) -> vec3f { return vec3f(U[i], U[i + 1u], U[i + 2u]); }
fn encode(c: vec3f) -> vec3f { let v = max(c, vec3f(0.)); return select(1.055 * pow(v, vec3f(1. / 2.4)) - .055, v * 12.92, v <= vec3f(.0031308)); }
fn table(at: u32, x: f32) -> f32 { let f = clamp(x, 0., 1.) * 255.; let i = u32(f); return mix(U[at + i], U[at + min(i + 1u, 255u)], fract(f)); }
fn base(c: vec3f) -> vec3f { if (U[D_HASBASE] < .5) { return c; } let q = sqrt(clamp(c, vec3f(0.), vec3f(1.))); return vec3f(table(D_BASE, q.r), table(D_BASE, q.g), table(D_BASE, q.b)); }
fn rgb2hsl(c: vec3f) -> vec3f {
  let a = max(c.r, max(c.g, c.b)); let b = min(c.r, min(c.g, c.b)); let d = a - b; let l = (a + b) * .5; if (d < 1e-5) { return vec3f(0., 0., l); }
  var h = (c.r - c.g) / d + 4.; if (a == c.r) { h = (c.g - c.b) / d; } else if (a == c.g) { h = (c.b - c.r) / d + 2.; }
  return vec3f((h - 6. * floor(h / 6.)) * 60., d / (1. - abs(2. * l - 1.) + 1e-5), l);
}
fn hsl2rgb(c: vec3f) -> vec3f { let q = c.x / 60. + vec3f(0., 4., 2.); let k = clamp(abs(q - 6. * floor(q / 6.) - 3.) - 1., vec3f(0.), vec3f(1.)); return c.z + c.y * (k - .5) * (1. - abs(2. * c.z - 1.)); }
fn hue_gap(a: f32, b: f32) -> f32 { let d = abs(a - b); return min(d, 360. - d); }

// Output position to source position. Must match geometry::to_source.
fn geo(uv: vec2f) -> vec2f {
  let A = U[D_FRAME]; let r = u2(D_RECT) + uv * u2(D_RECT + 2u); var p = vec2f((r.x - .5) * A, .5 - r.y);
  let t = radians(U[P_ang] + U[P_trot]); let c = cos(t); let s = sin(t); p = vec2f(c * p.x + s * p.y, -s * p.x + c * p.y);
  if (U[D_FILL] > .5) { p /= 1. + (abs(U[P_tv]) + abs(U[P_th])) * .42; }
  p = p / U[P_tsc] - vec2f(U[P_tx] * A, U[P_ty]) * .5; p.x *= 1. - U[P_tasp] * .3;
  p /= 1. + U[P_tv] * .6 * p.y + U[P_th] * .6 * p.x; p *= 1. + U[P_ldist] * .2 * (dot(p, p) / (.25 * (A * A + 1.)) - 1.);
  if (U[D_LENSON] > .5) { let r = length(p) / (.5 * sqrt(A * A + 1.)); p *= U[D_LENS] + r * (U[D_LENS + 1u] + r * (U[D_LENS + 2u] + r * (U[D_LENS + 3u] + r * U[D_LENS + 4u]))); }
  var f = vec2f(p.x / A + .5, .5 - p.y); if (U[D_FLIP] > .5) { f.x = 1. - f.x; } if (U[D_FLIP + 1u] > .5) { f.y = 1. - f.y; }
  let k = u32(U[D_TURNS]); if (k == 1u) { return vec2f(f.y, 1. - f.x); } if (k == 2u) { return 1. - f; } if (k == 3u) { return vec2f(1. - f.y, f.x); } return f;
}
fn channel_scale(o: u32, r: f32) -> f32 { return U[o] + r * (U[o + 1u] + r * U[o + 2u]); }
// Distance from the centre of the photo. 1 is a corner.
fn radius(u: vec2f) -> f32 { let k = vec2f(U[D_SRC], 1.); return length((u - .5) * k) / (length(k) * .5); }
// The photo without colour fringes: red and blue are read a little further in or out than green.
fn tex(u: vec2f, lod: f32) -> vec3f {
  let c = textureSampleLevel(photo, smp, u, lod).rgb; if (U[D_FRINGE] < .5) { return c; }
  let r = radius(u); let d = u - .5; return vec3f(textureSampleLevel(photo, smp, .5 + d * channel_scale(D_LENS + 5u, r), lod).r, c.g, textureSampleLevel(photo, smp, .5 + d * channel_scale(D_LENS + 8u, r), lod).b);
}
// Healed places. The dabs of one stroke share one copy of their source. The copy gets the light of the place
// that it covers: at each point around the stroke, both are compared, and the nearest points count most. So the
// copy joins the photo at its whole edge. The fit is a factor, because a difference makes black holes beside a
// bright sky.
const DARK = .004;
fn src(u: vec2f, lod: f32) -> vec3f {
  var c = tex(u, lod); var stroke = -1.; var way = vec2f(0.); var part = vec2f(0.); var most = 0.;
  for (var i = 0u; i < u32(U[D_NSPOT]); i++) {
    let o = D_SPOT + i * 11u; let at = u2(o); let r = U[o + 4u]; let k = vec2f(U[D_SRC], 1.); var l = length((u - at) * k);
    // From dab to dab the stroke is one band, so that its soft edge is a straight line and not a row of discs.
    if (i > 0u && U[o - 3u] == U[o + 8u] && U[o + 7u] < 1.5) {
      let b = (u2(o - 11u) - at) * k; let q = (u - at) * k; let n = dot(b, b); if (n > 0. && n < 9. * r * r) { l = min(l, distance(q, b * clamp(dot(q, b) / n, 0., 1.))); }
    }
    if (l >= r) { continue; }
    let w = (1. - smoothstep(r * (1. - max(U[o + 5u], .03)), r, l)) * U[o + 6u];
    if (U[o + 7u] > 1.5) { let e = (c.r - max(c.g, c.b)) / (c.r + .02); c.r = mix(c.r, min(c.g, c.b), w * smoothstep(.15, .5, e)); continue; }
    if (U[o + 8u] != stroke) { c = healed(c, u, lod, way, part, most); stroke = U[o + 8u]; way = u2(o + 2u) - at; part = u2(o + 9u); most = 0.; }
    most = max(most, w);
  }
  return max(healed(c, u, lod, way, part, most), vec3f(0.));
}
fn healed(c: vec3f, u: vec2f, lod: f32, way: vec2f, part: vec2f, most: f32) -> vec3f {
  if (most <= 0.) { return c; } var sum = vec4f(0.);
  for (var k = 0u; k < u32(part.y); k++) {
    let p = u2(D_EDGE + (u32(part.x) + k) * 2u); let d = (u - p) * vec2f(U[D_SRC], 1.); let q = 1. / (dot(d, d) + 1e-6);
    sum += vec4f(clamp(log((tex(p, 2. - U[D_SKIP]) + DARK) / (tex(p + way, 2. - U[D_SKIP]) + DARK)), vec3f(-2.3), vec3f(2.3)), 1.) * q;
  }
  let fit = exp(sum.rgb / max(sum.w, 1e-9)); return mix(c, max((tex(u + way, lod) + DARK) * fit - DARK, vec3f(0.)), most);
}
// Blur by sampling the smaller copies of the photo. r is a fraction of the long edge.
fn blur(u: vec2f, r: f32) -> vec3f {
  let size = vec2f(textureDimensions(photo)); let px = max(r * max(size.x, size.y), exp2(U[D_LOD])); let lod = max(log2(px * .55), U[D_LOD]); var s = src(u, lod);
  for (var i = 0; i < 10; i++) { let a = f32(i) * 2.39996; let d = sqrt((f32(i) + .5) / 10.); s += src(u + vec2f(cos(a), sin(a)) * d * px / size, lod); } return s / 11.;
}
fn denoise(u: vec2f, r: f32, tight: f32) -> vec3f {
  let size = vec2f(textureDimensions(photo)); let px = max(r * max(size.x, size.y), .75); let c = src(u, 0.); let l = sqrt(lum(c)); var s = c; var t = 1.;
  for (var i = 0; i < 16; i++) { let a = f32(i) * 2.39996; let d = sqrt((f32(i) + .5) / 16.); let q = src(u + vec2f(cos(a), sin(a)) * d * px / size, 0.); let e = (sqrt(lum(q)) - l) / tight; let w = exp(-e * e); s += q * w; t += w; } return s / t;
}
fn noise(p: vec2f) -> f32 { let q = vec2u(vec2i(floor(p)) + 40000); var h = q.x * 1597334677u ^ q.y * 3812015801u; h = (h ^ (h >> 15u)) * 2246822519u; h ^= h >> 13u; return f32(h & 0xffffffu) / 16777215. - .5; }
fn range(v: f32, a: vec2f, f: f32) -> f32 { return smoothstep(a.x - f * .3 - .001, a.x, v) * (1. - smoothstep(a.y, a.y + f * .3 + .001, v)); }
// Strength of one shape at a point.
fn part_weight(o: u32, u: vec2f, shown: vec3f) -> f32 {
  let kind = u32(U[o + 4u]); let f = max(U[o + 5u], .02); let a = u2(o); let b = u2(o + 2u); var w = 1.; let k = vec2f(U[D_SRC], 1.); let d = (b - a) * k; let t = dot((u - a) * k, d) / max(dot(d, d), 1e-5);
  // Position inside a turned shape, in units of its radius.
  let turn = radians(select(0., U[o + 8u], kind == 1u || kind == 6u)); let v = (u - a) * k; let own = vec2f(cos(turn) * v.x + sin(turn) * v.y, cos(turn) * v.y - sin(turn) * v.x) / k / max(b, vec2f(.005));
  switch kind {
    case 0u: { w = 1. - smoothstep(0., 1., t); }
    case 1u: { w = 1. - smoothstep(1. - f, 1., length(own)); }
    case 2u: { w = range(lum(shown), a, f); }
    case 3u: { let c = u3(o + 8u); let r = U[o + 11u]; w = 1. - smoothstep(r * .45, r * 1.1, distance(shown / (lum(shown) + .08), c / (lum(c) + .08))); }
    case 4u: {
      let i = u32(U[o + 8u]); w = textureSampleLevel(brush, smp, u, i, 0.).r;
      // Close up, one mask pixel covers a few photo pixels. Neighbours of the same colour decide the value.
      if (U[o + 9u] > 0. && U[D_LOD] + U[D_SKIP] < 1.) { var t = 1.; let c = shown; for (var k = 0; k < 12; k++) { let a = f32(k) * 2.39996; let d = sqrt((f32(k) + .5) / 12.) * 2.2 / 2048.; let q = u + vec2f(cos(a), sin(a)) * d; let e = encode(base(src(q, 0.))) - c; let v = exp(-dot(e, e) * 90.); w += v * textureSampleLevel(brush, smp, q, i, 0.).r; t += v; } w /= t; }
    }
    case 5u: { w = 1. - smoothstep(1. - f, 1., abs(t)); }
    case 6u: { let q = abs(own); w = 1. - smoothstep(1. - f, 1., max(q.x, q.y)); }
    case 7u: { w = range(max(shown.r, max(shown.g, shown.b)) - min(shown.r, min(shown.g, shown.b)), a, f); }
    case 8u: { let m = blur(u, 3. / 1500.); let e = abs(lum(encode(base(m))) - lum(encode(base(blur(u, 14. / 1500.))))); w = range(clamp(e * 9., 0., 1.), a, f); }
    default: {}
  }
  return select(w, 1. - w, U[o + 6u] > .5);
}
// Joins the parts of a mask in order.
fn mask_weight(o: u32, u: vec2f, shown: vec3f) -> f32 {
  if (U[o + 3u] == 0. && U[D_SHOW] < .5) { return 0.; }
  let first = u32(U[o]); var w = 0.;
  for (var i = 0u; i < u32(U[o + 1u]); i++) { let p = D_PART + (first + i) * 12u; let v = part_weight(p, u, shown); let how = select(u32(U[p + 7u]), 0u, i == 0u); if (how == 0u) { w = max(w, v); } else if (how == 1u) { w *= 1. - v; } else { w *= v; } }
  return select(w, 1. - w, U[o + 2u] > .5);
}

@fragment fn fs(v: V) -> @location(0) vec4f {
  let uv = u2(D_VIEW) + v.uv * u2(D_VIEW + 2u); let u = geo(uv); if (any(u < vec2f(0.)) || any(u > vec2f(1.))) { return vec4f(0.); }
  var s = src(u, U[D_LOD]); let y0 = sqrt(lum(s)); let one = 1. / U[D_LONG]; let part = 1. / 1500.;
  let shown = encode(base(s));
  var g = array<f32, 16>(U[P_exp], U[P_con], U[P_hi], U[P_sh], U[P_wh], U[P_bl], U[P_temp], U[P_tint], U[P_sat], U[P_cla], U[P_tex], U[P_deh], U[P_vib], U[P_shp], U[P_nr], U[P_gr]);
  var overlay = 0.; var turn = 0.; var wash = vec4f(0.); var tones = array<vec4f, 3>(vec4f(0.), vec4f(0.), vec4f(0.));
  for (var i = 0u; i < u32(U[D_NMASK]); i++) {
    let o = D_MASK + i * 36u; let v = mask_weight(o, u, shown); let w = v * U[o + 3u]; if (U[D_SHOW] > .5 && i == u32(U[D_SHOW] + .5) - 1u) { overlay = v; } if (w == 0.) { continue; }
    for (var k = 0u; k < 16u; k++) { g[k] += w * U[o + 4u + k]; } turn += w * U[o + 20u]; if (U[o + 22u] > 0.) { let q = hsl2rgb(vec3f(U[o + 21u], 1., .5)); wash += vec4f(q - lum(q), 0.) * w * U[o + 22u]; }
    for (var k = 0u; k < 3u; k++) { let t = o + 24u + k * 3u; if (U[t + 1u] == 0. && U[t + 2u] == 0.) { continue; } let q = hsl2rgb(vec3f(U[t], 1., .5)); tones[k] += w * vec4f((q - lum(q)) * U[t + 1u], U[t + 2u]); }
  }
  g[13] = max(g[13], 0.); g[14] = clamp(g[14], 0., 1.); g[15] = max(g[15], 0.);

  // Noise reduction, on linear light.
  if (g[14] > 0. && U[D_LOD] + U[D_SKIP] < 2.) { let n = denoise(u, 3.5 * one, .02 + g[14] * .10 * (1.3 - U[P_nrd])); s *= mix(1., (lum(n) + 1e-4) / (lum(s) + 1e-4), min(g[14] * 1.4, 1.) * (1. - .4 * U[P_nrc])); }
  // RAW files start with some colour noise reduction and sharpening, as the camera gives its own JPEGs.
  let cn = max(U[P_cn], .55 * U[D_HASBASE]); let sharp = (g[13] + .30 * U[D_HASBASE]) * exp2(-1.5 * (U[D_LOD] + U[D_SKIP]));
  if (cn > 0.) { let n = blur(u, (3. + 9. * U[P_cns]) * one); let q = n * (lum(s) + 1e-4) / (lum(n) + 1e-4); s = mix(s, q, cn * (1. - .4 * U[P_cnd])); }
  // Detail as brightness ratios, so it does not depend on exposure.
  var gain = 1.; let inv = 1. / (y0 + .06);
  if (sharp > 0.) { let h = (y0 - sqrt(lum(blur(u, U[P_shr] * 1.2 * one)))) * inv; let lim = mix(.12, 1., U[P_shd]); let edge = mix(1., smoothstep(.01, .10, abs(y0 - sqrt(lum(blur(u, 4. * one))))), U[P_shm]); gain += clamp(h, -lim, lim) * sharp * 2.6 * edge; }
  if (g[10] != 0.) { gain += (y0 - sqrt(lum(blur(u, 4.5 * part)))) * inv * g[10] * 1.3; }
  if (g[9] != 0.) { gain += clamp((y0 - sqrt(lum(blur(u, 32. * part)))) * inv, -.8, .8) * g[9] * .75; }

  let far = radius(u); if (U[D_LENSON] > .5) { let q = far * far; s /= max(1. + q * (U[D_LENS + 11u] + q * (U[D_LENS + 12u] + q * U[D_LENS + 13u])), .15); }
  s *= 1. + U[P_lvig] * 1.1 * smoothstep(U[P_lvm] * .9, 1.25, far);
  let wb = vec3f(1. + g[6] * .34, 1. - g[7] * .20, 1. - g[6] * .38); s *= wb / mix(1., lum(wb), .8) * exp2(g[0]);
  var c = encode(base(s)) * clamp(gain, 0., 4.);

  var y = lum(c); c += c * g[3] * .75 * (1. - smoothstep(0., .55, y)) + g[3] * .03 * (1. - smoothstep(0., .3, y));
  c += g[2] * .30 * smoothstep(.4, 1., y) * (1. - .8 * smoothstep(.85, 1., y)) * select(vec3f(1.), c, g[2] < 0.);
  c += g[4] * .20 * smoothstep(.5, 1., y) + g[5] * .14 * (1. - smoothstep(0., .45, y));
  let haze = max(g[11], 0.); c = (c - .09 * haze) / (1. - .17 * haze); c = mix(c, vec3f(.75), max(-g[11], 0.) * .4);
  let con = g[1] + U[D_LOOK]; c = clamp((c - .5) * (1. + con * select(.6, .85, con > 0.)) + .5, vec3f(0.), vec3f(1.));
  c = vec3f(table(D_CURVE, c.r), table(D_CURVE + 256u, c.g), table(D_CURVE + 512u, c.b)); c = max(mix(vec3f(lum(c)), c, 1. + U[P_rsat]), vec3f(0.));
  c.g -= U[P_kst] * .10 * (1. - smoothstep(0., .35, lum(c)));

  // Colour: calibration, eight bands, point colours.
  var h = rgb2hsl(clamp(c, vec3f(0.), vec3f(1.)));
  let k = max(vec3f(0.), 1. - vec3f(hue_gap(h.x, 0.), hue_gap(h.x, 120.), hue_gap(h.x, 240.)) / 100.);
  h.x += 30. * dot(k, vec3f(U[P_krh], U[P_kgh], U[P_kbh])); h.y *= max(1. + dot(k, vec3f(U[P_krs], U[P_kgs], U[P_kbs])), 0.); h.x -= 360. * floor(h.x / 360.);
  var hue = array<f32, 9>(0., 30., 58., 120., 180., 222., 275., 320., 360.); var i = 0u; while (i < 7u && h.x >= hue[i + 1u]) { i++; } let t = (h.x - hue[i]) / (hue[i + 1u] - hue[i]); let j = (i + 1u) % 8u;
  var m = mix(vec3f(U[P_h0 + i], U[P_s0 + i], U[P_l0 + i]), vec3f(U[P_h0 + j], U[P_s0 + j], U[P_l0 + j]), t); let grey = mix(U[P_bw0 + i], U[P_bw0 + j], t); let cw = smoothstep(.02, .16, h.y * (1. - abs(2. * h.z - 1.)));
  for (var n = 0u; n < u32(U[D_NPOINT]); n++) { let o = D_POINT + n * 7u; let r = U[o + 3u]; let w = (1. - smoothstep(r * 30., r * 75., hue_gap(h.x, U[o]))) * (1. - smoothstep(r * .4, r * 1.1, abs(h.y - U[o + 1u]))) * (1. - smoothstep(r * .5, r * 1.3, abs(h.z - U[o + 2u]))) * cw; m += w * u3(o + 4u) * vec3f(1.4, 1., 1.); }
  if (U[P_dfp] + U[P_dfg] > 0.) { let e = smoothstep(.04, .2, abs(y0 - sqrt(lum(blur(u, 3. * one))))); h.y *= 1. - e * U[P_dfp] * step(hue_gap(h.x, 290.), 45.); h.y *= 1. - e * U[P_dfg] * step(hue_gap(h.x, 120.), 40.); }
  h.x += m.x * 32. + turn; h.x -= 360. * floor(h.x / 360.);
  h.y = clamp(h.y * max(0., 1. + m.y) * max(0., 1. + g[8] + U[D_LOOK + 1u]) * (1. + g[12] * .9 * (1. - h.y)), 0., 1.); h.z = clamp(h.z + m.z * .28 * cw * (1. - abs(2. * h.z - 1.) * .6), 0., 1.);
  c = hsl2rgb(h); if (U[D_MONO] > .5) { c = vec3f(clamp(lum(c) * (1. + grey * .8 * cw), 0., 1.)); }

  c += wash.rgb * .5 * (1. - abs(2. * lum(c) - 1.) * .6);
  // Colour wash of masks for shadows, midtones and highlights.
  if (any(tones[0] != vec4f(0.)) || any(tones[1] != vec4f(0.)) || any(tones[2] != vec4f(0.))) {
    let t = clamp(lum(c), 0., 1.); let lo = 1. - smoothstep(.05, .55, t); let hi = smoothstep(.45, .95, t); let q = tones[0] * lo + tones[1] * max(0., 1. - lo - hi) + tones[2] * hi;
    c += q.rgb * .5 * (1. - abs(2. * t - 1.) * .5) + q.a * .22;
  }
  // Colour grading.
  y = clamp(lum(c) + U[P_gba] * .3, 0., 1.); let bl = .12 + U[P_gbl] * .4; let ws = 1. - smoothstep(.33 - bl, .33 + bl, y); let wh = smoothstep(.67 - bl, .67 + bl, y); var w4 = array<f32, 4>(ws, max(0., 1. - ws - wh), wh, 1.);
  for (var n = 0u; n < 4u; n++) { let o = P_gsh + n * 3u; if (U[o + 1u] == 0. && U[o + 2u] == 0.) { continue; } let q = hsl2rgb(vec3f(U[o], 1., .5)); c += w4[n] * (U[o + 1u] * .42 * (q - lum(q)) * (1. - abs(2. * lum(c) - 1.) * .55) + U[o + 2u] * .22); }

  if (U[P_vig] != 0.) {
    let R = U[D_OUT]; var p = abs(uv - .5) * 2.; p *= mix(vec2f(1.), select(vec2f(R, 1.), vec2f(1., 1. / R), R > 1.), max(U[P_vrnd], 0.)); let n = mix(2., 9., max(-U[P_vrnd], 0.)); let d = pow(pow(p.x, n) + pow(p.y, n), 1. / n);
    let md = .35 + U[P_vmid] * .95; let fe = .02 + U[P_vfe] * .75; let f = smoothstep(md - fe * .5, md + fe, d); let bright = smoothstep(.55, .95, lum(c)); let style = u32(U[D_VSTYLE]);
    let keep = 1. - bright * select(U[P_vhi], max(U[P_vhi], .5), style == 0u); let a = U[P_vig];
    if (style == 2u) { c = mix(c, vec3f(select(0., 1., a > 0.)), abs(a) * f * .9); } else if (a < 0.) { let q = c * (1. + a * f * keep); c = select(q, mix(vec3f(lum(q)), q, 1. - .15 * f), style == 1u); } else { c += (1. - c) * a * f * .75; }
  }
  if (g[15] > 0.) { let p = uv * vec2f(U[D_OUT], 1.) / max(U[D_OUT], 1.) * 1500. / (.7 + U[P_grs] * 3.2); let z = mix(noise(p), noise(p * .47 + 9.) + noise(p) * .6, U[P_grr]); c += z * g[15] * .24 * (1. - .5 * abs(2. * lum(c) - 1.)); }
  if (U[D_SHOW] > .5) { let k = u32(U[D_OVERLAY]); if (k == 3u) { return vec4f(vec3f(overlay), 1.); } var q = array<vec3f, 3>(vec3f(.95, .08, .08), vec3f(.1, .85, .25), vec3f(.15, .35, 1.)); c = mix(c, q[k], overlay * .55); }
  let clip = u32(U[D_CLIP]); if ((clip & 1u) == 1u && max(c.r, max(c.g, c.b)) > .997) { return vec4f(1., 0., 0., 1.); } if ((clip & 2u) == 2u && min(c.r, min(c.g, c.b)) < .003) { return vec4f(0., .2, 1., 1.); }
  return vec4f(clamp(c, vec3f(0.), vec3f(1.)), 1.);
}
