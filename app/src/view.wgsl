struct Look { vp: mat4x4f, eye: vec4f, screen: vec2f, exposure: f32, answer: f32, miss: f32, line: f32, ink: f32, plain: f32, lux: f32, contours: f32, range: f32, rays: f32, people: vec4f, white: mat4x4f, ratio: vec4f }
struct Rect { corner: vec4f, u: vec4f, v: vec4f, n: vec4f, start: u32, nu: u32, nv: u32, kind: u32 }
struct Edge { a: vec4f, b: vec4f, r1: u32, r2: u32, outline: u32, whole: u32 }
@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var<storage, read> rects: array<Rect>;
@group(0) @binding(2) var<storage, read> edges: array<Edge>;
// painted lux and how decided as two small floats, then the answer's lux in red, green, blue
@group(0) @binding(3) var<storage, read> light: array<vec4u>;
const LUM = vec3f(0.2126, 0.7152, 0.0722);

struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f, @location(1) world: vec3f, @location(2) @interpolate(flat) id: u32 }

// kinds: 0 matt, 1 the glossy panel, 2 glass, 3 ball, 4 metal, 5 ball of metal, 7 a box around a person or a part of one (v.x: how many entries inside it follow; v.y: the whole person; v.z: stands for its triangles in blurred reflections)
// v.w: 1 for a triangle of a figure, 2 for one of a model, whose three corners have their own light from entry nv on, otherwise minus the gloss (0 matt to 1 mirror)
fn round_(k: u32) -> bool { return k == 3u || k == 5u; }
fn seen(r: Rect) -> bool { return r.kind == 2u || round_(r.kind) || dot(look.eye.xyz - r.corner.xyz, r.n.xyz) > 0.0; }

// Polished surfaces are drawn on their own: the rays they need would slow down all the others.
fn polished(r: Rect) -> bool { return r.kind == 0u && r.v.w < 0.0 && look.answer * (1.0 - look.miss) * (1.0 - look.lux) * (1.0 - look.plain) > 0.0; }
@vertex fn surface(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> V { var o = place(i, id); if polished(rects[id]) { o.pos = vec4f(0, 0, 2, 1); } return o; }
@vertex fn shiny(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> V { var o = place(i, id); if !polished(rects[id]) { o.pos = vec4f(0, 0, 2, 1); } return o; }
fn place(i: u32, id: u32) -> V {
    let r = rects[id]; var uv = array(vec2f(0, 0), vec2f(1, 0), vec2f(1, 1), vec2f(0, 0), vec2f(1, 1), vec2f(0, 1))[i];
    if r.v.w > 0.5 { uv = array(vec2f(0, 0), vec2f(1, 0), vec2f(0, 1))[i % 3u] * select(1.0, 0.0, i > 2u); }      // a triangle of the figure
    var o: V;
    o.world = r.corner.xyz + r.u.xyz * uv.x + r.v.xyz * uv.y; o.uv = uv; o.id = id;
    o.pos = look.vp * vec4f(o.world, 1);
    if !seen(r) || round_(r.kind) || r.kind == 7u { o.pos = vec4f(0, 0, 2, 1); }
    return o;
}

// Smooth cubic filter: no patch edges and no creases, however close you look.
fn weights(f: f32) -> vec4f {
    let g = 1.0 - f;
    return vec4f(g * g * g, 3.0 * f * f * f - 6.0 * f * f + 4.0, 3.0 * g * g * g - 6.0 * g * g + 4.0, f * f * f) / 6.0;
}
// wish: painted lux, how decided. real: the answer in red, green, blue.
struct Lit { wish: vec2f, real: vec3f }
// Columns of patches: around the sphere there is no edge, everywhere else the last one is repeated.
fn columns(kind: u32, nu: u32, x: vec4i) -> vec4u {
    let w = i32(nu); if round_(kind) { return vec4u(select(select(x, x + w, x < vec4i(0)), x - w, x >= vec4i(w))); }
    return vec4u(clamp(x, vec4i(0), vec4i(w - 1)));
}
fn corners(r: Rect, uv: vec2f) -> Lit {
    let k = vec3f(1.0 - uv.x - uv.y, uv); var sum = Lit(vec2f(0), vec3f(0));
    for (var i = 0u; i < 3u; i++) { let c = &light[r.nv + i]; sum.wish += unpack2x16float((*c).x) * k[i]; sum.real += bitcast<vec3f>((*c).yzw) * k[i]; }
    return sum;
}
fn lit(r: Rect, uv: vec2f) -> Lit {
    if r.v.w > 1.5 { return corners(r, uv); }
    let p = uv * vec2f(f32(r.nu), f32(r.nv)) - 0.5; let base = vec2i(floor(p)); let f = p - floor(p); let step = vec4i(-1, 0, 1, 2);
    let wx = weights(f.x); let wy = weights(f.y); let xs = columns(r.kind, r.nu, base.x + step); let ys = r.start + vec4u(clamp(base.y + step, vec4i(0), vec4i(i32(r.nv) - 1))) * r.nu;
    var sum = Lit(vec2f(0), vec3f(0));
    if look.answer + look.miss > 0.0 {
        for (var j = 0; j < 4; j++) { for (var i = 0; i < 4; i++) { let c = light[ys[j] + xs[i]]; let k = wx[i] * wy[j]; sum.wish += unpack2x16float(c.x) * k; sum.real += bitcast<vec3f>(c.yzw) * k; } }
    } else {                                                    // while painting the answer isn't shown, so it isn't read
        for (var j = 0; j < 4; j++) { for (var i = 0; i < 4; i++) { sum.wish += unpack2x16float(light[ys[j] + xs[i]].x) * wx[i] * wy[j]; } }
    }
    return sum;
}

// Plain blend of the four nearest patches: enough inside a blurred reflection.
fn lit_quick(r: Rect, uv: vec2f) -> Lit {
    if r.v.w > 1.5 { return corners(r, uv); }
    let p = uv * vec2f(f32(r.nu), f32(r.nv)) - 0.5; let f = p - floor(p); let q = vec2i(floor(p)); let xs = columns(r.kind, r.nu, vec4i(q.x, q.x + 1, q.x, q.x + 1));
    let ys = r.start + vec4u(clamp(vec4i(q.y, q.y, q.y + 1, q.y + 1), vec4i(0), vec4i(i32(r.nv) - 1))) * r.nu; let k = vec4f(1.0 - f.x, f.x, 1.0 - f.x, f.x) * vec4f(1.0 - f.y, 1.0 - f.y, f.y, f.y);
    var sum = Lit(vec2f(0), vec3f(0)); let full = look.answer + look.miss > 0.0;
    for (var i = 0; i < 4; i++) { let c = &light[ys[i] + xs[i]]; sum.wish += unpack2x16float((*c).x) * k[i]; if full { sum.real += bitcast<vec3f>((*c).yzw) * k[i]; } }
    return sum;
}

// In the drawing every surface is the same neutral grey, so the same paint looks the same everywhere.
fn colour(r: Rect) -> vec3f { return mix(vec3f(r.corner.w, r.u.w, r.n.w), vec3f(0.74), look.plain * (1.0 - look.answer)); }
const UNLIT = 0.0018;                                            // where light is measured, surfaces without any are nearly black
var<private> thing: f32 = 0.0;                                   // 1 on what stands in the room, 0 on its walls
// Without light, Render is shaded softly in the colours of the materials, so that the room and what stands in it read at once.
// Always far below what one paints: from #181818 on the floor to #2d2d2d on the ceiling, things up to #454545 on top.
fn flat_(n: vec3f) -> f32 {
    let wall = select(select(0.0068, 0.0112, abs(n.y) > 0.5), select(0.0044, 0.0155, n.z < 0.0), abs(n.z) > 0.5); let s = 0.5 + 0.5 * dot(n, vec3f(-0.42, -0.50, 0.757));
    return mix(wall, mix(0.008, 0.042, s * s), thing);
}
// What one sees where no light falls. bright: the light that is there, on the screen's scale.
// The drawing is a hidden-line picture: one grey for the whole room, one for what stands in it, no shading at all, so it is never taken for Render (Axel), and dark, only just above what is around the room (Axel, 31 December 2026); on the
// Build page (people.w) in the colours of the materials. In Render a trace of the shading stays once there are lights, or the first stroke would turn the room black;
// it gives way where real light falls, but always by less than that light adds: before, the two cancelled out and faint bounced light never showed. Never part of the lux.
fn unlit(r: Rect, n: vec3f, bright: f32) -> vec3f {
    let own = vec3f(r.corner.w, r.u.w, r.n.w) / 0.74; let c = own * pow(max(dot(own, LUM), 0.02), -0.45); // dark colours a little lighter than they are, or red would look black
    let draw = mix(0.0040, 0.0064, thing) * mix(vec3f(1), c, look.people.w);
    let soft = flat_(n) * 0.85; return mix(draw, mix(c * soft * soft * soft / (soft * soft + bright * bright), vec3f(UNLIT), max(look.miss, look.lux)), look.answer);
}
// Light leaving a matt patch, before exposure: rgb.
fn shade(r: Rect, l: Lit) -> vec3f {
    let wish = l.wish.x * colour(r); let seen_ = l.real * colour(r); let bright = dot(seen_, LUM);
    let d = (bright - dot(wish, LUM)) * l.wish.y * look.exposure;
    let gap = vec3f(1.0, 0.42, 0.12) * max(d, 0.0) + vec3f(0.12, 0.42, 1.0) * max(-d, 0.0);
    let light = mix(wish, seen_, look.answer); let white = max((look.white * vec4f(light, 0)).rgb, vec3f(0));      // white balance: only how it looks, never the lux
    return mix(white, (gap + 0.05 * bright * look.exposure) / look.exposure, look.miss);
}
// A colour that shall appear on screen exactly like this, before the display curve in `copy`.
fn exact(c: vec3f) -> vec3f { return -log(1.0 - pow(min(c, vec3f(0.995)), vec3f(2.2))) / 1.25; }
// False colours: the same lux values and colours as SCALE in main.rs.
const STOPS = array(vec4f(1, 0.078, 0.082, 0.110), vec4f(10, 0.170, 0.190, 0.500), vec4f(50, 0.130, 0.480, 0.740), vec4f(100, 0.140, 0.670, 0.540), vec4f(200, 0.530, 0.790, 0.270),
    vec4f(300, 0.950, 0.830, 0.240), vec4f(500, 0.940, 0.540, 0.180), vec4f(1000, 0.840, 0.200, 0.180), vec4f(3000, 0.980, 0.860, 0.880));
fn falsely(e: f32) -> vec3f {
    let x = log2(max(e, 1.0)); var c = STOPS[0].yzw;
    for (var i = 1; i < 9; i++) { let a = log2(STOPS[i - 1].x); c = mix(c, STOPS[i].yzw, clamp((x - a) / (log2(STOPS[i].x) - a), 0.0, 1.0)); }
    return exact(c);
}
// Ratio: how many times brighter than the ring, see ratio.rs. look.ratio.x: how far Analysis shows it instead of lux; y: one over pi times the brightness of the ring; z: where its scale stands, as look.range for lux.
const TIMES = array(vec4f(0.1, 0.001, 0.000, 0.014), vec4f(0.3, 0.159, 0.068, 0.353), vec4f(1, 0.445, 0.123, 0.507), vec4f(2, 0.607, 0.180, 0.499), vec4f(5, 0.817, 0.256, 0.436), vec4f(10, 0.944, 0.378, 0.365), vec4f(30, 0.997, 0.676, 0.461), vec4f(100, 0.987, 0.991, 0.750));
fn compared(t: f32) -> vec3f {
    let x = log2(max(t, 0.1)); var c = TIMES[0].yzw;
    for (var i = 1; i < 8; i++) { let a = log2(TIMES[i - 1].x); c = mix(c, TIMES[i].yzw, clamp((x - a) / (log2(TIMES[i].x) - a), 0.0, 1.0)); }
    return exact(c);
}
fn times(r: Rect, l: Lit) -> f32 { return dot(mix(vec3f(l.wish.x), l.real, look.answer) * vec3f(r.corner.w, r.u.w, r.n.w), LUM) * look.ratio.y; }
const STEPS = array(5.0, 10.0, 30.0, 100.0, 300.0);      // not 2: so near to the surroundings the line only scribbles, as below 10 lux
const LEVELS = array(1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 300.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 20000.0);
// The lux one sees: the real light, or the painting while it fades to the plain drawing.
fn shown(l: Lit) -> f32 { return mix(l.wish.x, dot(l.real, LUM), look.answer); }
// How much of a contour line lies on this pixel. dx, dy: one pixel to the side and down on the surface's own map.
fn contour(r: Rect, uv: vec2f, dx: vec2f, dy: vec2f, e: f32) -> f32 {
    var a = 0.0;
    if look.ratio.x > 0.5 {
        let g = length(vec2f(times(r, lit(r, uv + dx)), times(r, lit(r, uv + dy))) - e);
        for (var i = 0; i < 5; i++) { let l = STEPS[i]; a = max(a, clamp(look.line * 0.55 + 0.5 - abs(e - l) / max(g, 1e-6), 0.0, 1.0) * smoothstep(0.0, 0.0003, g / l)); }
        return a;
    }
    let g = length(vec2f(shown(lit(r, uv + dx)), shown(lit(r, uv + dy))) - e);
    for (var i = 0; i < 15; i++) { let l = LEVELS[i]; let there = smoothstep(7.5, 9.9, l / look.range) * (1.0 - smoothstep(2010.0, 2600.0, l / look.range)); if there <= 0.0 { continue; } a = max(a, clamp(look.line * 0.55 + 0.5 - abs(e - l) / max(g, 1e-6), 0.0, 1.0) * smoothstep(0.0, 0.0003, g / l) * there); }
    return a;
}
// Render has a little more contrast than the sums alone (Axel, 29 December 2026): darks deeper, lights stronger, the middle as it was. Only the picture, never the lux.
fn punch(c: vec3f) -> vec3f { let on = look.answer * (1.0 - look.lux) * (1.0 - look.miss) * (1.0 - look.plain); let v = c * pow(max(dot(c, LUM), 1e-5) / 0.10, look.eye.w * on); return mix(v, film(v), on * look.white[3].x); }
// The curve of radianceWeb (ACES, the short fit by Krzysztof Narkowicz), written so that `copy` turns it into exactly that. 0.8335: a middle grey stays as bright as with the softer curve.
fn film(c: vec3f) -> vec3f {
    let v = max(c, vec3f(0)) * 0.8335; let a = clamp((v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14), vec3f(0), vec3f(1)); let s = select(1.055 * pow(a, vec3f(1.0 / 2.4)) - 0.055, 12.92 * a, a <= vec3f(0.0031308));
    return -log(1.0 - min(pow(s, vec3f(2.2)), vec3f(0.9985))) / 1.25;
}
fn matt(r: Rect, uv: vec2f, n: vec3f, dx: vec2f, dy: vec2f) -> vec4f {
    let l = lit(r, uv); let e = dot(l.real, LUM);
    let lit_ = punch(shade(r, l) * look.exposure); var c = lit_ + unlit(r, n, dot(lit_, LUM)) * (1.0 - clamp(l.wish.y, 0.0, 1.0) * (1.0 - look.answer) * (1.0 - look.miss));
    if look.lux > 0.0 { let dark = 1.0 - smoothstep(1.0, 8.0, e / look.range); var f = falsely(e / look.range) * mix(1.0, clamp(flat_(n) / 0.0080, 0.5, 2.2), dark);
        if look.ratio.x > 0.0 { let t = times(r, l) / look.ratio.z; f = mix(f, compared(t) * mix(clamp(flat_(n) / 0.0080, 0.5, 2.2), 1.0, smoothstep(0.5, 4.0, t)), look.ratio.x); }
        c = mix(c, f, look.lux); }      // where hardly any light falls a trace of shading, or the room would vanish without outlines
    if look.contours > 0.0 { c = mix(c, select(vec3f(0.9), vec3f(0.003), dot(c, LUM) > 0.3), contour(r, uv, dx, dy, select(shown(l), times(r, l), look.ratio.x > 0.5)) * look.contours); }      // on top of whatever is there, dark where that is bright
    return vec4f(c, 1);
}

// A faint line every metre: on walls, floor and ceiling counted from the room's corner, so the lines meet at the edges, on things from their own. `values` in main.rs
// writes its numbers into the same cells: change both.
fn cells(r: Rect, uv: vec2f, c: vec4f, dx: vec2f, dy: vec2f) -> vec4f {
    if look.people.z <= 0.0 || r.v.w > 0.5 || r.nu * r.nv <= 1u { return c; }
    let size = vec2f(length(r.u.xyz), length(r.v.xyz)); let u = r.u.xyz / size.x; let v = r.v.xyz / size.y; let here = uv * size;
    let at = mix(vec2f(dot(r.corner.xyz + u * here.x, abs(u)), dot(r.corner.xyz + v * here.y, abs(v))), here, thing);
    let wide = max((abs(dx) + abs(dy)) * size, vec2f(1e-6)); let away = abs(fract(at - 0.5) - 0.5); let rim = min(here, size - here);
    let on = clamp(vec2f(look.line * 0.5 + 0.5) - away / wide, vec2f(0), vec2f(1)) * step(vec2f(0.02), rim) * (1.0 - smoothstep(vec2f(0.12), vec2f(0.3), wide));
    return vec4f(c.rgb + (c.rgb * 0.3 + 0.003) * max(on.x, on.y) * look.people.z, c.a);      // a bare hint (Axel), equally faint in dark and light
}

// The sphere: where a ray meets it (below 0: not at all), and the place on its map of patches.
fn sphere(r: Rect, o: vec3f, d: vec3f) -> f32 {
    let q = o - r.corner.xyz; let near = -dot(q, d); let m = q + d * near; let root = dot(r.u.xyz, r.u.xyz) - dot(m, m); if root <= 0.0 { return -1.0; } return near - sqrt(root);
}
fn on_sphere(n: vec3f) -> vec2f { return vec2f(fract(atan2(n.y, n.x) / 6.2831853), asin(clamp(n.z, -1.0, 1.0)) / 3.1415927 + 0.5); }
@vertex fn round(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> V {
    let r = rects[id]; var o: V; o.id = id; o.pos = vec4f(0, 0, 2, 1); if !round_(r.kind) { return o; }
    let k = array(vec2f(-1, -1), vec2f(1, -1), vec2f(1, 1), vec2f(-1, -1), vec2f(1, 1), vec2f(-1, 1))[i];
    let to = normalize(look.eye.xyz - r.corner.xyz); let a = normalize(cross(to, select(vec3f(0, 0, 1), vec3f(1, 0, 0), abs(to.z) > 0.9))); let b = cross(a, to);
    let far = distance(look.eye.xyz, r.corner.xyz); let rad = length(r.u.xyz); let wide = 1.06 * rad * far / sqrt(max(far * far - rad * rad, 1e-4));
    o.world = r.corner.xyz + (a * k.x + b * k.y) * wide; o.pos = look.vp * vec4f(o.world, 1); return o;
}
struct Ball { @location(0) color: vec4f, @builtin(frag_depth) depth: f32, @builtin(sample_mask) part: u32 }
@fragment fn ball(v: V) -> Ball {
    thing = 1.0;
    let r = rects[v.id]; let d = normalize(v.world - look.eye.xyz); let rad = length(r.u.xyz); let o = v.world - d * 2.0 * rad;      // from close by: the eye may be very far
    let q = o - r.corner.xyz; let near = -dot(q, d); let m = q + d * near; let gap = rad - length(m); let part = (1u << u32(4.0 * clamp(gap / max(fwidth(gap), 1e-6) + 0.5, 0.0, 1.0) + 0.5)) - 1u; if part == 0u { discard; }      // how much of the pixel it covers, for a smooth edge
    let t = near - sqrt(max(rad * rad - dot(m, m), 0.0));
    let p = o + d * t; let n = normalize(p - r.corner.xyz); let c = look.vp * vec4f(p, 1); let uv = on_sphere(n); var dx = on_sphere(normalize(n + dpdx(n))) - uv; var dy = on_sphere(normalize(n + dpdy(n))) - uv; dx.x -= floor(dx.x + 0.5); dy.x -= floor(dy.x + 0.5); var l = matt(r, uv, n, dx, dy); if r.kind == 5u { l = metal(r, l, p + n * 1e-3, d, n); } else { l = coat(r, l, p + n * 1e-3, d, n, v.pos.xy, NOBODY); } return Ball(l, c.z / c.w, part);
}

// The fan of rays for a blurred reflection: how wide it opens, how many rays, and how softly edges have to melt so that single rays don't show.
var<private> open: f32 = 0.42; var<private> many: f32 = 48.0; var<private> melting: f32 = 6.19;
fn melt() -> f32 { return melting * open / sqrt(many); }
const PARTS = 16u;      // as in view.rs
fn aim(gloss: f32) { open = 0.84 * (1.0 - gloss); many = max(look.rays * clamp(open / 0.42, 0.33, 1.0), 24.0); }
struct Met { t: f32, id: u32, at: vec2f }
// soft: people are left out, `bodies` adds them.
fn meet(o: vec3f, d: vec3f, from_: f32, soft: bool) -> Met {
    var m = Met(1e9, 0u, vec2f(0));
    // The six walls come first (floor, ceiling, north, west, east, south) and close the room, so the one a ray leaves
    // through follows directly from its direction. Everything standing in the room is tested one by one.
    let size = vec3f(rects[4].corner.x, rects[2].corner.y, rects[1].corner.z); let out = (select(vec3f(0), size, d > vec3f(0)) - o) / d; let wall = min(out.x, min(out.y, out.z));
    if wall >= from_ && wall < 1e8 {
        let id = select(select(select(0u, 1u, d.z > 0.0), select(5u, 2u, d.y > 0.0), wall == out.y), select(3u, 4u, d.x > 0.0), wall == out.x);
        let q = o + d * wall - rects[id].corner.xyz; let u = rects[id].u.xyz; let v = rects[id].v.xyz; m = Met(wall, id, vec2f(dot(q, u) / dot(u, u), dot(q, v) / dot(v, v)));
    }
    for (var i = 6u; i < arrayLength(&rects); i++) {
        let kind = rects[i].kind;
        if kind == 7u && soft && rects[i].v.y > 0.5 { i += u32(rects[i].v.x + 0.5); continue; }
        if kind == 7u {                                          // nobody there: on past the triangles of this person
            let a = (rects[i].corner.xyz - o) / d; let b = (rects[i].u.xyz - o) / d; let near = min(a, b); let far = max(a, b);
            if max(max(near.x, near.y), max(near.z, 0.0)) > min(min(far.x, m.t), min(far.y, far.z)) { i += u32(rects[i].v.x + 0.5); } continue;
        }
        if round_(kind) { let r = rects[i]; let t = sphere(r, o, d); if t >= from_ && t < m.t { m = Met(t, i, on_sphere(normalize(o + d * t - r.corner.xyz))); } continue; }
        let n = rects[i].n.xyz; let f = dot(d, n); if f >= 0.0 || (kind != 0u && kind != 4u) { continue; }
        let corner = rects[i].corner.xyz; let t = dot(corner - o, n) / f; if t < from_ || t >= m.t { continue; }
        let u = rects[i].u.xyz; let v = rects[i].v; let q = o + d * t - corner; var uv = vec2f(dot(q, u) / dot(u, u), dot(q, v.xyz) / dot(v.xyz, v.xyz));
        if v.w > 0.5 { let a = dot(u, u); let b = dot(u, v.xyz); let c = dot(v.xyz, v.xyz); uv = vec2f(uv.x - uv.y * b / a, uv.y - uv.x * b / c) / (1.0 - b * b / (a * c)); }      // the sides of a triangle aren't square to each other
        if all(uv >= vec2f(0)) && all(uv <= vec2f(1)) && (v.w < 0.5 || uv.x + uv.y <= 1.0) { m = Met(t, i, uv); }
    }
    return m;
}
// What a mirror ray meets. In a blurred reflection (sharp = false) edges melt into whatever lies behind them,
// otherwise every ray of the fan would leave its own faint copy of the edge.
fn bodies(o: vec3f, d: vec3f, behind: vec3f, t: f32) -> vec3f {
    var c = behind; let blur = melt();
    let way = 1.0 / d; let last = u32(look.people.y);            // people stand together in the list, from people.x on
    for (var i = u32(look.people.x); i < last; i++) {
        if rects[i].kind != 7u { continue; }
        let part = rects[i].v.xyz; let inside = u32(part.x + 0.5); let whole = part.y > 0.5; if !whole && part.z < 0.5 { continue; } let lo = rects[i].corner.xyz; let hi = rects[i].u.xyz;
        if whole {
            let a = (lo - 0.2 - o) * way; let b = (hi + 0.2 - o) * way; let near = min(a, b); let far = max(a, b);
            if max(max(near.x, near.y), max(near.z, 0.0)) > min(min(far.x, t), min(far.y, far.z)) { i += inside; } continue;
        }
        let e = max((hi - lo) * 0.5, vec3f(0.03)); let q = (o - (lo + hi) * 0.5) / e; let w = d / e; let at = -dot(q, w) / dot(w, w); i += inside;
        if at <= 0.0 || at >= t + 0.05 { continue; }
        let s = blur * at / min(e.x, min(e.y, e.z)); let away = length(q + w * at); if away >= 1.0 + s { continue; } let k = (1.0 - smoothstep(max(1.0 - s, 0.0), 1.0 + s, away)) * smoothstep(0.0, 0.06, at) * smoothstep(-0.05, 0.05, t - at); if k <= 0.0 { continue; }
        let r = rects[i];
        // its light on the three sides that face the ray
        var l = Lit(vec2f(0), vec3f(0)); for (var a = 0u; a < 3u; a++) { let g = &light[r.start + 2u * a + select(0u, 1u, d[a] > 0.0)]; let f = d[a] * d[a]; l.wish += unpack2x16float((*g).x) * f; l.real += bitcast<vec3f>((*g).yzw) * f; }
        c = mix(c, shade(r, l), k);
    }
    return c;
}
fn trace(o: vec3f, d: vec3f, sharp: bool) -> vec3f {
    let m = meet(o, d, 1e-3, !sharp);
    if m.t > 1e8 { return vec3f(0); }
    if sharp { let r = rects[m.id]; return shade(r, lit(r, m.at)); }
    return bodies(o, d, room(o, d, m), m.t);
}
fn room(o: vec3f, d: vec3f, m: Met) -> vec3f {
    let r = rects[m.id];
    let c = shade(r, lit_quick(r, m.at)); var inside = min(m.at, 1.0 - m.at) * vec2f(length(r.u.xyz), length(r.v.xyz));
    if round_(r.kind) { let rad = length(r.u.xyz); let q = o + d * m.t - r.corner.xyz; let h = dot(q, d); inside = vec2f(rad - sqrt(max(rad * rad - h * h, 0.0))); }      // how far from the rim
    let k = smoothstep(0.0, melt() * m.t, min(inside.x, inside.y));
    if k >= 1.0 || r.v.w > 0.5 { return c; }
    let n = meet(o, d, m.t + 1e-3, true); if n.t > 1e8 { return c; }
    let q = rects[n.id]; return mix(shade(q, lit_quick(q, n.at)), c, k);
}

// Reflections would only confuse where light is measured or shapes are built.
fn mirrored() -> f32 { return (1.0 - look.lux) * (1.0 - look.plain); }
// Brushed metal: a fixed fan of mirror rays, the same for every pixel, so it stays free of grain. Fewer while something moves.
fn fan(at: vec3f, d: vec3f, n: vec3f) -> vec3f {
    let m = reflect(d, n); let a = normalize(cross(m, select(vec3f(0, 0, 1), vec3f(1, 0, 0), abs(m.z) > 0.9))); let b = cross(m, a); var sum = vec3f(0); var w = 0.0;
    if open < 0.03 { return trace(at, m, true); } let all = u32(many);
    var i = 0u; var step = 1u; if look.ratio.w > 0.0 { i = u32(look.ratio.w) - 1u; step = PARTS; }      // at rest only every so many-th ray, the others in the next pictures, see `refine` in view.rs
    for (; i < all; i += step) {
        let q = sqrt((f32(i) + 0.5) / many); let t = f32(i) * 2.39996; let k = exp(-2.0 * q * q);
        let e = normalize(m + (a * cos(t) + b * sin(t)) * q * open);
        if dot(e, n) > 0.0 { sum += k * trace(at, e, false); w += k; }
    }
    return sum / max(w, 1e-4);
}
// A thing of metal: what it would look like matt, and over that what it reflects. No reflections while measuring, painting or building.
fn metal(r: Rect, plain_: vec4f, at: vec3f, d: vec3f, n: vec3f) -> vec4f {
    let plain = plain_;
    let k = mirrored() * look.answer * (1.0 - look.miss); if k <= 0.0 { return plain; }
    aim(-r.v.w); let f = fan(at, d, n) * vec3f(r.corner.w, r.u.w, r.n.w) * look.exposure; return mix(plain, vec4f(f + unlit(r, n, dot(f, LUM)), 1), k);
}

// While something moves, the blurred reflections of polished surfaces come from a smaller picture (`COARSE` in view.rs): first with one sharp mirror ray for each of its points, then blurred twice,
// the more the farther away what is mirrored. A fraction of the rays, and smooth (Axel, 31 December 2026: turning the view stuttered). Alpha: which surface, and behind the point how far the ray went.
@group(1) @binding(0) var coarse: texture_2d<f32>;
const NOBODY = 0xffffffffu;      // spheres aren't in the small picture
fn mark(id: u32) -> f32 { if id == NOBODY { return -1.0; } return f32(id % 1021u) + 1.0; }
fn keep(id: u32, t: f32) -> f32 { return mark(id) + clamp(t / 100.0, 0.0, 0.999); }
@fragment fn glimmer(v: V) -> @location(0) vec4f {
    thing = select(0.0, 1.0, v.id > 5u); let r = rects[v.id]; aim(-r.v.w); if open < 0.03 { return vec4f(0); }
    let m = meet(v.world, reflect(normalize(v.world - look.eye.xyz), r.n.xyz), 1e-3, false); if m.t > 1e8 { return vec4f(0, 0, 0, keep(v.id, 0.0)); }
    let q = rects[m.id]; return vec4f(shade(q, lit(q, m.at)), keep(v.id, m.t));
}
fn soften(v: V, wide: f32) -> vec4f {
    let r = rects[v.id]; aim(-r.v.w); let here = textureLoad(coarse, vec2i(v.pos.xy), 0); if open < 0.03 || here.a == 0.0 { return here; }
    let n = r.n.xyz; let m = reflect(normalize(v.world - look.eye.xyz), n); let a = normalize(cross(m, select(vec3f(0, 0, 1), vec3f(1, 0, 0), abs(m.z) > 0.9))); let b = cross(m, a); let size = vec2f(textureDimensions(coarse));
    // the widest blur is that of the wall behind everything; what is nearer counts only as far as its own blur reaches, so things stay clear where they touch
    let end = vec3f(rects[4].corner.x, rects[2].corner.y, rects[1].corner.z); let out = (select(vec3f(0), end, m > vec3f(0)) - v.world) / m; let far = clamp(min(out.x, min(out.y, out.z)), 0.01, 99.0);
    let t0 = max(fract(here.a) * 100.0, 0.01); let f0 = clamp(far / t0, 1.0, 8.0); var w = f0 * f0; var sum = vec4f(here.rgb, t0) * w;
    for (var i = 0u; i < 24u; i++) {
        let q = sqrt((f32(i) + 0.5) / 24.0); let t = f32(i) * 2.39996; let e = normalize(m + (a * cos(t) + b * sin(t)) * q * open * wide); if dot(e, n) <= 0.0 { continue; }
        let p = v.world + e * far; let c = look.vp * vec4f(p - 2.0 * dot(p - r.corner.xyz, n) * n, 1); if c.w <= 0.0 { continue; }      // where on the screen the mirror shows that place
        let at = (c.xy / c.w * vec2f(0.5, -0.5) + 0.5) * size; if any(at < vec2f(0)) || any(at >= size) { continue; } let s = textureLoad(coarse, vec2i(at), 0); if floor(s.a) != mark(v.id) { continue; }
        let ts = max(fract(s.a) * 100.0, 0.01); let f = clamp(far / ts, 1.0, 8.0); let x = q * far / ts; let k = exp(-2.0 * min(x * x, 1.0)) * (1.0 - smoothstep(0.8, 1.3, x)) * f * f; sum += vec4f(s.rgb, ts) * k; w += k;
    }
    sum /= w; return vec4f(sum.rgb, keep(v.id, sum.a));
}
@fragment fn soften_far(v: V) -> @location(0) vec4f { return soften(v, 1.0); }
@fragment fn soften_near(v: V) -> @location(0) vec4f { return soften(v, 0.3); }
fn glimpse(p: vec2f, id: u32) -> vec4f {
    let size = vec2f(textureDimensions(coarse)); let q = p / look.screen * size - 0.5; let f = fract(q); let at = vec2i(floor(q)); var sum = vec4f(0);
    for (var k = 0; k < 4; k++) { let o = vec2i(k & 1, k >> 1); let s = textureLoad(coarse, clamp(at + o, vec2i(0), vec2i(size) - 1), 0); let w = mix(1.0 - f, f, vec2f(o)); if floor(s.a) == mark(id) { sum += vec4f(s.rgb, 1) * (w.x * w.y + 1e-3); } }
    return sum;
}

// Varnish, polish, wax: a clear skin over the colour. It reflects little from the front and much at a flat angle.
fn coat(r: Rect, c: vec4f, at: vec3f, d: vec3f, n: vec3f, p: vec2f, id: u32) -> vec4f {
    let g = -r.v.w; let k = mirrored() * look.answer * (1.0 - look.miss) * smoothstep(0.0, 0.2, g); if k <= 0.0 { return c; }
    let e = 1.0 - abs(dot(d, n)); let f = (0.04 + max(g - 0.04, 0.0) * e * e * e * e * e) * k; aim(g); many = select(max(many / 6.0, 8.0), ceil(max(many / 2.5, 32.0) / 16.0) * 16.0, look.rays > 100.0); melting = 12.0;      // faint, and often a whole floor: fewer rays, softer edges
    var back = vec4f(0); if look.ratio.w < 0.0 && open >= 0.03 { back = glimpse(p, id); } if back.a > 0.0 { back = back / back.a; } else { back = vec4f(fan(at, d, n), 1); }
    return vec4f(c.rgb * (1.0 - f) + punch(back.rgb * look.exposure) * f, 1);
}

@fragment fn polish(v: V) -> @location(0) vec4f { thing = select(0.0, 1.0, v.id > 5u); let r = rects[v.id]; let dx = dpdx(v.uv); let dy = dpdy(v.uv); return coat(r, cells(r, v.uv, matt(r, v.uv, r.n.xyz, dx, dy), dx, dy), v.world, normalize(v.world - look.eye.xyz), r.n.xyz, v.pos.xy, v.id); }
@fragment fn paint(v: V) -> @location(0) vec4f {
    thing = select(0.0, 1.0, v.id > 5u);
    let dx = dpdx(v.uv); let dy = dpdy(v.uv); let r = rects[v.id];
    if r.kind == 0u { return cells(r, v.uv, matt(r, v.uv, r.n.xyz, dx, dy), dx, dy); }
    let d = normalize(v.world - look.eye.xyz); if r.kind == 4u { return metal(r, matt(r, v.uv, r.n.xyz, dx, dy), v.world, d, r.n.xyz); }
    let plain = mirrored(); var n = r.n.xyz; if dot(d, n) > 0.0 { n = -n; }
    if r.kind == 2u {
        let c = 1.0 - abs(dot(d, n)); let f = 0.04 + 0.96 * c * c * c * c * c;
        return vec4f(trace(v.world, reflect(d, n), true) * look.exposure * plain * 2.0 * f / (1.0 + f), 0);
    }
    return vec4f(punch(fan(v.world, d, n) * r.corner.w * look.exposure) * plain + UNLIT, 1);
}

fn ring(r: Rect, turn: f32) -> vec4f {                                 // the outline of the sphere as the eye sees it
    let to = look.eye.xyz - r.corner.xyz; let far = length(to); let n = to / far; let rad = length(r.u.xyz); let s = min(rad / far, 0.999);
    let a = normalize(cross(n, select(vec3f(0, 0, 1), vec3f(1, 0, 0), abs(n.z) > 0.9))); let b = cross(a, n); let t = turn * 6.2831853;
    return vec4f(r.corner.xyz + n * rad * s + (a * cos(t) + b * sin(t)) * rad * sqrt(1.0 - s * s), 0);
}
// Does the eye see this person at p? For the line around people: where the body goes on at both sides of an edge, the edge lies inside.
fn body(p: vec3f, whole: u32) -> bool {
    let o = look.eye.xyz; let d = p - o; let last = whole + u32(rects[whole].v.x + 0.5);
    for (var i = whole; i <= last; i++) {
        let r = rects[i]; if r.kind == 7u { let a = (r.corner.xyz - o) / d; let b = (r.u.xyz - o) / d; let near = min(a, b); let far = max(a, b); if max(max(near.x, near.y), max(near.z, 0.0)) > min(far.x, min(far.y, far.z)) { i += u32(r.v.x + 0.5); } continue; }
        let f = dot(d, r.n.xyz); if f >= 0.0 { continue; } let u = r.u.xyz; let v = r.v.xyz; let q = o + d * (dot(r.corner.xyz - o, r.n.xyz) / f) - r.corner.xyz;
        let a = dot(u, u); let b = dot(u, v); let c = dot(v, v); let uv = vec2f(c * dot(q, u) - b * dot(q, v), a * dot(q, v) - b * dot(q, u)) / (a * c - b * b); if all(uv >= vec2f(-0.01)) && uv.x + uv.y <= 1.01 { return true; }
    }
    return false;
}
// Outlines: a tad thicker than grid and curves, and a very light grey (Axel, 31 December 2026).
const OUTLINE = 1.5;
struct L { @builtin(position) pos: vec4f, @location(0) side: f32, @location(1) glow: f32, @location(2) on: vec3f, @location(3) @interpolate(flat) off: vec3f, @location(4) @interpolate(flat) whole: u32 }
@vertex fn wire(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> L {
    var e = edges[id]; if e.outline == 2u { let r = rects[e.r1]; e.a = ring(r, e.a.x); e.b = ring(r, e.b.x); }
    let k = array(vec2f(0, -1), vec2f(1, -1), vec2f(1, 1), vec2f(0, -1), vec2f(1, 1), vec2f(0, 1))[i]; var o: L; let lift = select(0.03, 0.03 + 0.3 * length(rects[e.r1].u.xyz), e.outline == 2u);      // the sphere bulges towards the eye
    // drawn a hair closer to the eye than the surface it lies on
    let a = look.vp * vec4f(e.a.xyz + normalize(look.eye.xyz - e.a.xyz) * lift, 1); let b = look.vp * vec4f(e.b.xyz + normalize(look.eye.xyz - e.b.xyz) * lift, 1);
    let s1 = seen(rects[e.r1]); let s2 = seen(rects[e.r2]); if select(!(s1 || s2), s1 == s2, e.outline == 1u) || a.w < 0.02 || b.w < 0.02 { o.pos = vec4f(0, 0, 2, 1); return o; }
    o.whole = e.whole; o.on = select(e.a.xyz, e.b.xyz, k.x > 0.5); if e.whole > 0u { o.off = normalize(cross(e.b.xyz - e.a.xyz, e.a.xyz - look.eye.xyz)) * 0.004; }
    let dir = normalize((b.xy / b.w - a.xy / a.w) * look.screen); let c = select(a, b, k.x > 0.5);
    let wide = look.line * OUTLINE + 1.0;
    o.pos = c + vec4f(vec2f(-dir.y, dir.x) * k.y * wide / look.screen * c.w, 0, 0); o.side = k.y * wide; o.glow = select(0.75, 0.30, rects[e.r1].kind == 1u || rects[e.r1].kind == 2u);
    return o;
}
@fragment fn ink(l: L) -> @location(0) vec4f {
    if l.whole > 0u && body(l.on + l.off, l.whole) && body(l.on - l.off, l.whole) { discard; }
    let a = clamp(look.line * OUTLINE * 0.5 + 0.5 - abs(l.side) * 0.5, 0.0, 1.0) * l.glow * look.ink; return vec4f(vec3f(0.89) * a, a);
}

// Contact shadows: a little darker where a thing meets something else, so that it stands and doesn't float (Axel, 31 December 2026). Only for the picture, the lux values know nothing of it.
// First a small picture of what is where (place in the room, and which surface), then how much stands close around each point (after Alchemy ambient obscurance: McGuire and others 2011), then smoothed over the 4 x 4 pattern, so there is no grain.
const REACH = 0.4; const LOOKS = 12;      // how far it reaches in metres, in how many directions; how dark it gets is set in Settings
fn touching() -> f32 { return look.white[3].y * look.answer * (1.0 - look.miss) * (1.0 - look.lux) * (1.0 - look.plain); }
@vertex fn bare(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> V { return place(i, id); }
@fragment fn where_flat(v: V) -> @location(0) vec4f { return vec4f(v.world, f32(v.id) + 1.0); }
struct At { @location(0) at: vec4f, @builtin(frag_depth) depth: f32 }
@fragment fn where_ball(v: V) -> At {
    let r = rects[v.id]; let d = normalize(v.world - look.eye.xyz); let rad = length(r.u.xyz); let o = v.world - d * 2.0 * rad; let q = o - r.corner.xyz; let near = -dot(q, d); let m = q + d * near; if dot(m, m) > rad * rad { discard; }
    let p = o + d * (near - sqrt(rad * rad - dot(m, m))); let c = look.vp * vec4f(p, 1); return At(vec4f(p, f32(v.id) + 1.0), c.z / c.w);
}
fn facing(p: vec4f) -> vec3f { let r = rects[u32(p.w) - 1u]; if round_(r.kind) { return normalize(p.xyz - r.corner.xyz); } return r.n.xyz; }
fn pixel(p: vec3f, size: vec2f) -> vec2f { let c = look.vp * vec4f(p, 1); return (c.xy / c.w * vec2f(0.5, -0.5) + 0.5) * size; }
@fragment fn nook(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let here = textureLoad(coarse, vec2i(p.xy), 0); if here.w < 0.5 { return vec4f(1, 0, 0, 0); }
    let n = facing(here); let size = vec2f(textureDimensions(coarse)); let to = look.eye.xyz - here.xyz; let far = length(to); let side = normalize(cross(to, select(vec3f(0, 0, 1), vec3f(1, 0, 0), abs(to.z) > 0.9 * far)));
    let wide = min(distance(pixel(here.xyz + side * REACH, size), p.xy), 0.25 * size.y); if wide < 1.5 { return vec4f(1, here.w, far, 0); }
    let cell = vec2u(p.xy) % 4u; let turn = (f32((cell.x * 4u + cell.y * 9u + (cell.x ^ cell.y) * 2u) % 16u) + 0.5) / 16.0; var sum = 0.0; let wall = here.w < 6.5;
    for (var i = 0; i < LOOKS; i++) {
        let t = (f32(i) + turn) / f32(LOOKS); let a = 6.2831853 * (f32(i) * 0.618034 + turn); let there = textureLoad(coarse, clamp(vec2i(p.xy + vec2f(cos(a), sin(a)) * t * wide), vec2i(0), vec2i(size) - 1), 0);
        if there.w < 0.5 || (wall && there.w < 6.5) { continue; }      // the corners of the room itself have their light already
        let v = there.xyz - here.xyz; let d2 = dot(v, v); let fade = max(1.0 - d2 / (REACH * REACH), 0.0); sum += fade * fade * max(dot(v, n) - 0.004, 0.0) / sqrt(d2 + 1e-5);
    }
    return vec4f(1.0 - min(4.0 * sum / f32(LOOKS), 1.0), here.w, far, 0);
}
@fragment fn calm(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let last = vec2i(textureDimensions(coarse)) - 1; let here = textureLoad(coarse, vec2i(p.xy), 0); if here.y < 0.5 { return here; } let r = rects[u32(here.y) - 1u]; var sum = 0.0; var all = 0.0;
    for (var y = -2; y < 2; y++) { for (var x = -2; x < 2; x++) {
        let q = textureLoad(coarse, clamp(vec2i(p.xy) + vec2i(x, y), vec2i(0), last), 0); if q.y < 0.5 || abs(q.z - here.z) > 0.04 * here.z + 0.02 { continue; }
        var w = 1.0; if q.y != here.y { let o = rects[u32(q.y) - 1u]; if round_(r.kind) || round_(o.kind) { continue; } w = max(dot(r.n.xyz, o.n.xyz), 0.0); w *= w; } sum += w * q.x; all += w;
    } }
    return vec4f(select(here.x, sum / all, all > 0.0), here.yzw);
}
@fragment fn settle(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(coarse)); let at = p.xy / look.screen * size - 0.5; let a = floor(at); let f = at - a; let last = vec2i(size) - 1; var k = 0.0;
    for (var i = 0; i < 4; i++) { let o = vec2i(i & 1, i >> 1); k += textureLoad(coarse, clamp(vec2i(a) + o, vec2i(0), last), 0).x * mix(1.0 - f.x, f.x, f32(o.x)) * mix(1.0 - f.y, f.y, f32(o.y)); }
    return vec4f(vec3f(max(1.0 - (1.0 - k) * touching(), 0.08)), 1);
}

@group(0) @binding(0) var image: texture_2d<f32>;
fn whole_(i: u32) -> vec4f { return vec4f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0, 1); }
@vertex fn full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return whole_(i); }
// Everything before this is real, added-up light; only here it becomes screen brightness.
fn softly(x: vec3f) -> vec3f { return 1.0 - exp(-max(x, vec3f(0)) * 1.25); }      // bright light rolls off softly instead of clipping
@fragment fn copy(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let soft = softly(textureLoad(image, vec2i(p.xy), 0).rgb);
    let grain = fract(52.9829189 * fract(dot(floor(p.xy), vec2f(0.06711056, 0.00583715)))) - 0.5;   // hides the steps in dark gradients
    return vec4f(pow(soft, vec3f(1.0 / 2.2)) + grain / 255.0, 1);
}

@fragment fn add(@builtin(position) p: vec4f) -> @location(0) vec4f { return textureLoad(image, vec2i(p.xy), 0); }

// ---- frosted glass: the bars and panels show the room behind them, very blurred, and nothing else that lies there (lamps, numbers) ----
// A small picture of the room, one pixel for 16, then blurred once more; both only when the room is drawn again.
@fragment fn shrink(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let at = vec2i(p.xy) * 16; let last = vec2i(textureDimensions(image)) - 1; var sum = vec3f(0);
    for (var y = 1; y < 16; y += 2) { for (var x = 1; x < 16; x += 2) { sum += softly(textureLoad(image, min(at + vec2i(x, y), last), 0).rgb); } }
    return vec4f(sum / 64.0, 1);
}
@fragment fn haze(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let last = vec2i(textureDimensions(image)) - 1; var sum = vec4f(0);
    for (var y = -3; y < 4; y++) { for (var x = -3; x < 4; x++) { let k = exp(-f32(x * x + y * y) / 6.0); sum += vec4f(textureLoad(image, clamp(vec2i(p.xy) + vec2i(x, y), vec2i(0), last), 0).rgb, 1) * k; } }
    return sum / sum.w;
}
// box: left, top, right, bottom in pixels. how: corner radius, how much lighter, how clearly the room shows, how visible it all is.
struct Pane { box: vec4f, how: vec4f }
@group(0) @binding(1) var<storage, read> panes: array<Pane>;
struct G { @builtin(position) pos: vec4f, @location(0) @interpolate(flat) id: u32 }
@vertex fn sheet(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> G { return G(whole_(i), id); }
@fragment fn frost(g: G) -> @location(0) vec4f {
    let b = panes[g.id]; let half_ = (b.box.zw - b.box.xy) * 0.5; let rad = min(b.how.x, min(half_.x, half_.y)); let q = abs(g.pos.xy - (b.box.xy + b.box.zw) * 0.5) - half_ + rad;
    let part = clamp(0.5 - (length(max(q, vec2f(0))) + min(max(q.x, q.y), 0.0) - rad), 0.0, 1.0) * b.how.w; if part <= 0.0 { discard; }
    let p = g.pos.xy / 16.0 - 0.5; let base = vec2i(floor(p)); let f = p - floor(p); let wx = weights(f.x); let wy = weights(f.y); let last = vec2i(textureDimensions(image)) - 1; var c = vec3f(0);
    for (var j = 0; j < 4; j++) { for (var i = 0; i < 4; i++) { c += textureLoad(image, clamp(base + vec2i(i, j) - 1, vec2i(0), last), 0).rgb * wx[i] * wy[j]; } }
    return vec4f(0.132 + b.how.y + pow(c, vec3f(1.0 / 2.2)) * b.how.z, 1) * part;
}
