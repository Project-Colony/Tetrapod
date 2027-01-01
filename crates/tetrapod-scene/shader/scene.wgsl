// The ship scene of Tetrapod: one draw per layer of `src/draw.rs`.
// Colours are display colours, as the pictures are; the pictures come with their
// colours already multiplied by their transparency.

struct Globals {
  size: vec4<f32>,    // width, height in pixels, time in seconds
  ground: vec4<f32>,  // the ground colour of the palette
  tint: vec4<f32>,    // colour of the tint, how far it goes
  more: vec4<f32>,    // brightness of the tint colour
}

struct Layer {
  q01: vec4<f32>,     // corners: upper left, upper right
  q23: vec4<f32>,     // lower right, lower left
  u0: vec4<f32>,      // from the window to the picture, three rows
  u1: vec4<f32>,
  u2: vec4<f32>,
  colour: vec4<f32>,  // multiplies the picture; fourth: opacity
  params: vec4<f32>,
  more: vec4<f32>,
  kind: vec4<f32>,    // effect, tinted, repeats, blend (0 over, 1 screen, 2 multiply)
  fade: vec4<f32>,    // top and height of the picture it fades with
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var pic: sampler;
@group(0) @binding(2) var tile: sampler;
@group(0) @binding(3) var noise_map: texture_2d<f32>;
@group(0) @binding(4) var<uniform> l: Layer;
@group(1) @binding(0) var map: texture_2d<f32>;

struct Out {
  @builtin(position) position: vec4<f32>,
  @location(0) px: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
  var order = array<u32, 6>(0u, 1u, 2u, 0u, 2u, 3u);
  var corners = array<vec2<f32>, 4>(l.q01.xy, l.q01.zw, l.q23.xy, l.q23.zw);
  let px = corners[order[i]];
  let ndc = vec2<f32>(px.x / g.size.x * 2.0 - 1.0, 1.0 - px.y / g.size.y * 2.0);
  return Out(vec4<f32>(ndc, 0.0, 1.0), px);
}

fn noise(p: vec2<f32>) -> vec4<f32> {
  return textureSampleLevel(noise_map, tile, p, 0.0);
}

fn screen(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
  return 1.0 - (1.0 - a) * (1.0 - clamp(b, vec3<f32>(0.0), vec3<f32>(1.0)));
}

fn luma(c: vec3<f32>) -> f32 {
  return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// Toward the colour of the palette, keeping the brightness: the same as Tint::apply.
fn tinted(c: vec3<f32>) -> vec3<f32> {
  if (l.kind.y < 0.5 || g.tint.w <= 0.0) {
    return c;
  }
  let y = luma(c);
  let own = g.more.x;
  var toward = vec3<f32>(y);
  if (own > 1e-3) {
    toward = min(g.tint.rgb * y / own, vec3<f32>(1.0));
  }
  return c + (toward - c) * g.tint.w;
}

// How much of the ground colour covers the picture here: the same as fade().
fn faded(y: f32) -> f32 {
  if (l.fade.y <= 0.0) {
    return 0.0;
  }
  let t = clamp(((y - l.fade.x) / l.fade.y - 0.78) / 0.22, 0.0, 1.0);
  return t * t * (3.0 - 2.0 * t);
}

fn read(uv: vec2<f32>) -> vec4<f32> {
  if (l.kind.z > 0.5) {
    return textureSample(map, tile, uv);
  }
  return textureSample(map, pic, uv);
}

fn straight(c: vec4<f32>) -> vec3<f32> {
  return c.rgb / max(c.a, 1e-4);
}

// A colour of the picture, tinted and faded, drawn over what lies under it.
fn over(rgb: vec3<f32>, a: f32, y: f32) -> vec4<f32> {
  let c = mix(tinted(rgb), g.ground.rgb, faded(y));
  let alpha = a * l.colour.a;
  return vec4<f32>(c * alpha, alpha);
}

@fragment
fn fs(v: Out) -> @location(0) vec4<f32> {
  let c = shade(v);
  // A target that takes linear colours.
  if (g.size.w > 0.5) {
    return vec4<f32>(pow(max(c.rgb, vec3<f32>(0.0)), vec3<f32>(2.2)), c.a);
  }
  return c;
}

fn shade(v: Out) -> vec4<f32> {
  let h = vec3<f32>(v.px, 1.0);
  let q = vec3<f32>(dot(l.u0.xyz, h), dot(l.u1.xyz, h), dot(l.u2.xyz, h));
  let uv = q.xy / q.z;
  let effect = i32(l.kind.x + 0.5);
  let t = g.size.z;
  let y = v.px.y;
  switch effect {
    // Vapour pulled along a flow, twice, each pull hiding the restart of the other.
    case 1: {
      let drift = l.params.x;
      let time = l.params.y;
      let n = noise(uv * vec2<f32>(1.3, 2.8) + vec2<f32>(time * 0.004, 0.0));
      let flow = ((n.xy - 0.5) * vec2<f32>(0.10, 0.035) + vec2<f32>(0.020, -0.006)) * drift;
      let shift = noise(uv * 1.7).z;
      let p0 = fract(time / 9.0 + shift);
      let p1 = fract(p0 + 0.5);
      let w = abs(1.0 - 2.0 * p0);
      let s0 = read(uv - flow * (p0 - 0.5));
      let s1 = read(uv - flow * (p1 - 0.5));
      let s = (s0 * (1.0 - w) + s1 * w) * l.params.z;
      let a = min(s.a, 1.0);
      return over(straight(s), a, y);
    }
    // A jet: light on black, that shakes a little and flickers.
    case 2: {
      let time = l.params.y;
      let pull = (noise(vec2<f32>(uv.x * 7.0 + l.params.z, uv.y * 4.0 - time * 3.1)).x - 0.5) * 0.05 * uv.y;
      let c = read(uv + vec2<f32>(pull, 0.0)).rgb;
      let flicker = 0.92 + 0.16 * noise(vec2<f32>(time * 0.9, l.params.z)).w;
      let light = c * l.params.x * flicker * l.colour.a * (1.0 - faded(y));
      return vec4<f32>(light, 0.0);
    }
    // Dust: grey and coverage, coloured between a dark and a light colour.
    case 3: {
      let s = read(uv);
      let grey = straight(s).r;
      let c = mix(l.more.rgb, l.colour.rgb, grey);
      let alpha = s.a * l.colour.a;
      return vec4<f32>(tinted(c) * alpha, alpha);
    }
    // A round glow.
    case 4: {
      let d = length(uv - vec2<f32>(0.5)) * 2.0 * l.params.x;
      let light = l.colour.rgb * exp(-d * d) * l.colour.a;
      return vec4<f32>(light, 0.0);
    }
    // A photo in its white card.
    case 5: {
      let e = l.params.x;
      var inner = (uv - vec2<f32>(e)) / (1.0 - 2.0 * e);
      let aspect = l.params.y;
      let card = l.params.z;
      if (aspect > card) {
        inner.x = 0.5 + (inner.x - 0.5) * card / aspect;
      } else {
        inner.y = 0.5 + (inner.y - 0.5) * aspect / card;
      }
      let photo = read(clamp(inner, vec2<f32>(0.0), vec2<f32>(1.0)));
      let inside = all(uv >= vec2<f32>(e)) && all(uv <= vec2<f32>(1.0 - e));
      let paper = vec3<f32>(0.957, 0.925, 0.894);
      let c = select(paper, straight(photo), inside);
      let alpha = l.colour.a;
      let faded_c = mix(c, g.ground.rgb, faded(y));
      return vec4<f32>(faded_c * alpha, alpha);
    }
    // A shadow of one channel, multiplied.
    case 6: {
      let s = read(uv).r;
      let k = l.colour.a * (1.0 - faded(y));
      return vec4<f32>(vec3<f32>(mix(1.0, s, k)), 1.0);
    }
    // One colour.
    case 7: {
      let alpha = l.colour.a;
      return vec4<f32>(tinted(l.colour.rgb) * alpha, alpha);
    }
    // The ground from above, brought to the colours and the haze of the still.
    case 8: {
      let s = read(uv);
      let share = clamp((y - l.fade.x) / max(l.fade.y, 1.0), 0.0, 1.0);
      let haze = mix(l.params.rgb, l.more.rgb, share);
      let c = clamp(straight(s) * l.colour.rgb + haze, vec3<f32>(0.0), vec3<f32>(1.0));
      return over(c, s.a, y);
    }
    default: {
      let s = read(uv);
      return over(straight(s) * l.colour.rgb, s.a, y);
    }
  }
}
