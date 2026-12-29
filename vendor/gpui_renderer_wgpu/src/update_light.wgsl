/*
**
**              BoltText: the light of an update
**
**  Drawn over a finished frame (see `update_light.rs`), in four passes: where the letters are, the rays they throw (in half the
**  size), the light itself, and the glow of what is bright in it. The same stands in `shaders.hlsl` of `gpui_renderer_d3d11`
**  and in `update_light.metal` of `gpui_platform_apple`; a change in one of them belongs into all three.
**  The button swells and turns from the flat strip of a marker into white heat, and throws its word upwards as shafts of light.
**  Then the front of the light leaves it. The letters it comes to burn and throw rays of their own, and behind it is the next
**  page. All of it is one shape that grows out of the rectangle of the button. Lengths are in heights of the window, y down.
*/

struct Moment {
    size: vec2<f32>,        // the window, in dots
    time: f32,              // seconds since the press
    charge: f32,            // how hot the button is
    button: vec2<f32>,      // its middle
    half: vec2<f32>,        // half of its width and height
    paper: vec4<f32>,
    mark: vec4<f32>,        // the marker, and the letters on it
    pen: vec4<f32>,
    burst: f32,             // how far the light has come, 0 to 1
    far: f32,               // the corner that is farthest from the button
    full: f32,              // how much the ink of the page differs from its paper
    night: f32,
    stands: f32,            // the window that goes is a picture over this one
    word: f32,              // there is a picture of the button
    dots: f32,              // dots to a point
    glow: f32,
    colours: array<vec4<f32>, 8>,   // of the light from its front to its tail, in the way of the theme
}

@group(0) @binding(0) var<uniform> ul: Moment;
@group(0) @binding(1) var soft_dots: sampler;
@group(0) @binding(2) var page: texture_2d<f32>;    // the frame without the light
@group(0) @binding(3) var before: texture_2d<f32>;  // the window that goes
@group(0) @binding(4) var scene: texture_2d<f32>;
@group(0) @binding(5) var inks: texture_2d<f32>;    // the letters of the window that goes, and of this one
@group(0) @binding(6) var rays: texture_2d<f32>;
@group(0) @binding(7) var<uniform> corner: vec4<f32>;  // where the window begins in all that is drawn: round it is its shadow

@vertex
fn update_light_vertex(@builtin(vertex_index) id: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(select(-1.0, 3.0, id == 1u), select(1.0, -3.0, id == 2u), 0.0, 1.0);
}

// Half as large: four dots become one.
@fragment
fn update_light_smaller_fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(page));
    let into = max(floor(size * 0.5), vec2<f32>(1.0));
    return textureSampleLevel(page, soft_dots, position.xy / into, 0.0);
}

// All that is drawn, as it is.
@fragment
fn update_light_same_fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(page, vec2<i32>(position.xy), 0);
}

fn hash(at: vec2<i32>) -> f32 {
    var h = (bitcast<u32>(at.x) * 0x9e3779b1u) ^ (bitcast<u32>(at.y) * 0x85ebca77u);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    return f32((h ^ (h >> 15u)) >> 8u) / 16777215.0;
}

// Smooth noise, -1 to 1.
fn noise(at: vec2<f32>) -> f32 {
    let whole = floor(at);
    var part = at - whole;
    part = part * part * part * (part * (6.0 * part - 15.0) + 10.0);
    let id = vec2<i32>(whole);
    let above = mix(hash(id), hash(id + vec2<i32>(1, 0)), part.x);
    let below = mix(hash(id + vec2<i32>(0, 1)), hash(id + vec2<i32>(1, 1)), part.x);
    return mix(above, below, part.y) * 2.0 - 1.0;
}

fn bell(at: f32) -> f32 {
    return exp(-at * at);
}

fn soft(x: f32) -> f32 {
    let at = saturate(x);
    return at * at * at * (at * (6.0 * at - 15.0) + 10.0);
}

// The colours of the light, mixed as light is.
fn ramp(x: f32) -> vec3<f32> {
    let at = saturate(x) * 7.0;
    let one = i32(min(floor(at), 6.0));
    var colours = ul.colours;
    let a = pow(abs(colours[one].rgb), vec3<f32>(2.2));
    let b = pow(abs(colours[one + 1].rgb), vec3<f32>(2.2));
    return pow(max(mix(a, b, at - f32(one)), vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

fn uv(at: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(at.x * ul.size.y / ul.size.x, at.y);
}

// The distance from the rectangle of the button, less than nothing inside.
fn away_of(at: vec2<f32>) -> f32 {
    let out = abs(at - ul.button) - ul.half;
    return length(max(out, vec2<f32>(0.0))) + min(max(out.x, out.y), 0.0);
}

// Where the button and its handles were. The next window has nothing there, and neither has this one while the light lasts.
fn gone_of(at: vec2<f32>) -> f32 {
    return 1.0 - smoothstep(7.2, 12.0, away_of(at) * ul.size.y / ul.dots);
}

fn new_page(at: vec2<f32>, blur: f32) -> vec3<f32> {
    return textureSampleLevel(page, soft_dots, uv(at), blur).rgb;
}

fn old_page(at: vec2<f32>, blur: f32) -> vec3<f32> {
    let gone = select(1.0, gone_of(at), ul.stands > 0.5);
    return mix(textureSampleLevel(before, soft_dots, uv(at), blur).rgb, new_page(at, blur), gone);
}

// How much smaller a picture is that is as soft on every screen.
fn softer(level: f32) -> f32 {
    return max(level + log2(ul.dots / 1.25), 0.0);
}

// How much of a letter there is. A picture, or the ground of a code, is as dark as what is round it and does not count.
fn letter(of_: texture_2d<f32>, at: vec2<f32>) -> f32 {
    let here = textureSampleLevel(of_, soft_dots, at, 0.0).rgb;
    let off = vec2<f32>(9.0 * ul.dots) / ul.size;
    let wide = softer(4.6);
    let round_ = (textureSampleLevel(of_, soft_dots, at + off, wide).rgb + textureSampleLevel(of_, soft_dots, at - off, wide).rgb
        + textureSampleLevel(of_, soft_dots, at + vec2<f32>(off.x, -off.y), wide).rgb
        + textureSampleLevel(of_, soft_dots, at + vec2<f32>(-off.x, off.y), wide).rgb) * 0.25;
    let ink = abs(here - ul.paper.rgb);
    let apart = abs(here - round_);
    let much = max(ink.r, max(ink.g, ink.b));
    return saturate(much / ul.full) * smoothstep(0.22, 0.50, max(apart.r, max(apart.g, apart.b)) / max(much, 0.02));
}

@fragment
fn update_light_ink_fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy / ul.size;
    return vec4<f32>(letter(before, at), letter(page, at), 0.0, 1.0);
}

// The letters of the old window, without the button, and of the new one.
fn ink_of(at: vec2<f32>, blur: f32) -> vec2<f32> {
    let ink = textureSampleLevel(inks, soft_dots, uv(at), select(0.0, softer(blur), blur > 0.0)).xy;
    return vec2<f32>(mix(ink.x, ink.y, select(1.0, gone_of(at), ul.stands > 0.5)), ink.y);
}

// The letters on the button.
fn letters(at: vec2<f32>, blur: f32) -> f32 {
    let out = abs(at - ul.button) - ul.half + 3.3 * ul.dots / ul.size.y;
    let seen = distance(textureSampleLevel(before, soft_dots, uv(at), blur).rgb, ul.mark.rgb);
    return select(saturate(seen / distance(ul.pen.rgb, ul.mark.rgb)) * ul.word, 0.0, max(out.x, out.y) > 0.0);
}

// The light at one moment.
struct Front {
    lift: f32,      // how far the body of the button has grown
    at: f32,        // how far the front has come from the button: it begins where the body ends
    big: f32,
    ends: f32,
    born: f32,
}

fn front() -> Front {
    var f: Front;
    let t = ul.burst * ul.burst * 1.08 / (ul.burst + 0.08);
    let come = 0.40 * t + 0.60 * (1.0 - pow(max(1.0 - t, 0.0), 2.1)) * mix(0.62, 1.0, t);
    let pressed = sin(3.14159265 * saturate(ul.time / 0.15)) * 0.07;
    f.lift = ul.half.y * 2.0 * (0.34 * ul.charge - pressed);
    f.at = f.lift + (ul.far + 0.98) * come;
    f.big = smoothstep(0.0, 0.62, f.at - f.lift);
    f.ends = 1.0 - smoothstep(0.93, 1.0, ul.burst);
    f.born = smoothstep(0.0, 0.10, ul.burst);
    return f;
}

// The front is no circle.
fn odd_of(way: vec2<f32>, big: f32) -> f32 {
    return (noise(way * 1.4 + vec2<f32>(5.0, ul.time * 0.7)) * 0.13 + noise(way * 3.6 + vec2<f32>(-ul.time * 0.8, 9.0)) * 0.045) * big;
}

// Every letter that burns throws a ray away from the button. All of a ray lies on one line through its middle.
@fragment
fn update_light_rays_fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy * 2.0 / ul.size.y;
    let from_ = at - ul.button;
    let far = length(from_);
    let f = front();
    let odd = odd_of(from_ / max(far, 0.001), f.big);
    let past = f.at + odd * smoothstep(0.02, 0.42, far) - away_of(at);
    let span = 0.36 / (0.35 + far);
    var sum = vec3<f32>(0.0);
    if (f.born > 0.0 && past < 0.70 && past > -0.12 - span * far) {
        let dither = position.xy + floor(ul.time * 60.0) * vec2<f32>(5.588, 3.31);
        let begin = fract(52.9829189 * fract(dot(dither, vec2<f32>(0.06711056, 0.00583715))));
        var all = 0.0;
        for (var n = 0; n < 48; n++) {
            let u = (f32(n) + begin) / 48.0;
            let there = at - from_ * u * span;
            let gone = f.at + odd * smoothstep(0.02, 0.42, far * abs(1.0 - u * span)) - away_of(there);
            let weight = exp(-u * 2.3) * (1.0 - u * u);
            all += weight;
            let burns = smoothstep(-0.10, 0.06, gone) * (1.0 - smoothstep(0.16, 0.62, gone));
            if (burns > 0.002) {
                let ink = ink_of(there, 1.6);
                sum += ramp(0.34 + gone * 0.62) * select(ink.y, ink.x, gone < 0.10) * burns * weight;
            }
        }
        sum *= f.born * f.ends / all;
    }
    return vec4<f32>(sum, 1.0);
}

@fragment
fn update_light_fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy / ul.size.y;
    let from_ = at - ul.button;
    let high = ul.half.y * 2.0;
    let away = away_of(at);
    let far = length(from_);
    let way = from_ / max(far, 0.001);
    let night = ul.night > 0.5;

    let f = front();
    let ahead = mix(0.10, 0.32, f.big);
    let behind = mix(0.16, 0.84, f.big);
    let past = f.at + odd_of(way, f.big) * smoothstep(0.02, 0.42, far) - away;

    // The soft light: its colour, and how much of it there is.
    let part = select(past / behind, -past / ahead, past < 0.0);
    let much = (1.0 - soft((part - 0.06) / 0.94)) * f.ends * f.born;
    let hue = 0.40 + past * mix(0.56, select(0.62, 0.92, night), smoothstep(0.0, 0.3, past))
        + noise(at * 1.2 + vec2<f32>(4.0, -ul.time * 0.8)) * 0.15 + (ul.burst - 0.5) * 0.08;
    let light = mix(ramp(hue), vec3<f32>(1.0, 1.0, 0.86), bell(past / 0.10) * 0.32);

    let ray = textureSampleLevel(rays, soft_dots, uv(at), 0.0).rgb;

    // The page: the old one before the light, the next one behind it, and pushed a little where the front is.
    let burning = smoothstep(-0.12, 0.03, past) * (1.0 - smoothstep(0.12, 0.66, past)) * f.ends * f.born;
    let next = smoothstep(0.04, 0.16, past) * f.born;
    let bent = at - way * bell(past / (0.09 + 0.12 * f.big)) * f.big * f.ends * 0.020;
    var plain = mix(old_page(bent, 0.0), new_page(bent, 0.0), next);
    let both = ink_of(bent, 0.0);
    let ink = mix(both.x, both.y, next);
    let gone_here = gone_of(at) * ul.word;
    let was = textureSampleLevel(before, soft_dots, uv(at), 0.0).rgb;
    plain = mix(plain, was, gone_here * (1.0 - smoothstep(0.05, 0.45, ul.charge)));
    var halo = 0.0;
    if (burning > 0.0) {
        let wide = ink_of(bent, 3.0) + 0.7 * ink_of(bent, 4.6);
        halo = mix(wide.x, wide.y, next);
    }

    var seen: vec3<f32>;
    if (night) {
        seen = mix(plain, ul.paper.rgb * 0.5, burning * 0.55) + light * much * 0.13;
        seen += ray * 4.1 + ramp(0.34 + past * 0.62) * halo * burning * 0.50;
        seen = mix(seen, vec3<f32>(1.0, 1.0, 0.93) * 1.35, ink * burning);
    } else {
        let lit = much * 0.96;
        seen = mix(plain, light * mix(1.0, 0.90, burning), lit);
        seen += vec3<f32>(1.0, 1.0, 0.9) * (length(ray) * 1.55 + halo * 0.42) * burning * lit;
        seen = mix(seen, vec3<f32>(1.25), ink * smoothstep(0.25, 0.75, lit) * burning);
    }

    // The word of the button in the light that it throws upwards from a lamp below it.
    let leaves = 1.0 - smoothstep(0.02, 0.27, ul.burst);
    if (leaves > 0.0) {
        let off = max(away - f.lift, 0.0);
        let lamp = ul.button + vec2<f32>(0.0, high * (2.4 + 1.2 * ul.charge));
        let up = max(lamp.y - at.y, 0.0001);
        var shade = 0.0;
        for (var n = 0; n < 9; n++) {
            let y = ul.button.y + ul.half.y * (f32(n) / 4.0 - 1.0) * 0.62;
            shade += letters(vec2<f32>(lamp.x + (at.x - lamp.x) * (lamp.y - y) / up, y), clamp(off / high * 0.5, 0.0, 2.5));
        }
        let across = abs((at.x - lamp.x) * (lamp.y - ul.button.y) / up);
        let wide = 0.10 + 0.55 * saturate(off / (high * 5.0)) * ul.charge;
        var fan = 1.0 - smoothstep(ul.half.x * (0.94 - wide), ul.half.x * (1.04 + wide), across);
        fan *= step(at.y, ul.button.y + ul.half.y);
        let reach = high * (0.4 + 4.2 * ul.charge * ul.charge) + 0.55 * smoothstep(0.0, 0.30, ul.burst);
        let shaft = fan * exp(-off / reach) * (1.0 - 0.86 * saturate(shade / 9.0 * 2.3));
        let round_ = 0.62 * exp(-off / (high * (0.35 + 1.3 * ul.charge))) + 0.34 * exp(-off / (high * (1.0 + 5.0 * ul.charge)));
        let glow = saturate((shaft * 0.72 + round_) * ul.charge * (1.0 + 0.05 * sin(ul.time * 7.0) * ul.charge)) * leaves;
        var warm = ramp(0.46 - 0.20 * smoothstep(0.0, high * 7.0, off) + 0.03 * sin(ul.time * 5.0));
        warm = mix(warm, light, smoothstep(0.0, 0.14, ul.burst) * 0.9);
        seen = select(mix(seen, warm, glow * 0.86), seen + warm * glow * (glow * 0.55 + 0.42), night);

        // Its body: from the flat strip of the marker to white heat, and out into the front of the light.
        let hot = smoothstep(0.12, 1.0, ul.charge);
        let goes = smoothstep(0.0, 0.20, ul.burst);
        let edge = 0.55 / ul.size.y + high * (0.46 * hot * hot + 6.0 * goes);
        let rounder = mix(away, length(from_ * vec2<f32>(0.55, 1.0)) - high * 0.5, max(goes, 0.55 * hot * hot));
        var body = (1.0 - smoothstep(-edge, edge, rounder - f.lift - high * 2.2 * goes)) * (1.0 - smoothstep(0.0, 0.21, ul.burst));
        body *= max(ul.word, smoothstep(0.0, 0.3, ul.charge));
        let heat = mix(ramp(0.5), vec3<f32>(1.0, 1.0, 0.90), 0.35 + 0.60 * smoothstep(-0.1 * high, 0.9 * high, f.lift - away));
        var strip = mix(ul.mark.rgb, heat * select(1.06, 1.25, night), hot);
        let word = letters(ul.button + from_ / (1.0 + 0.10 * ul.charge), hot * 1.4);
        strip = mix(strip, ul.pen.rgb, word * (1.0 - smoothstep(0.30, 0.92, ul.charge)));
        seen = mix(seen, strip, body);
    }
    // It begins as the button is.
    seen = mix(seen, was, gone_here * (1.0 - smoothstep(0.0, 0.08, ul.time)));
    // Beside it, how bright the page is without the light: that does not glow.
    return vec4<f32>(seen, max(plain.r, max(plain.g, plain.b)));
}

// What the light has made brighter spreads over what is beside it. And less than a shade of grain: a gradient this wide
// would show its steps. The window has round corners here: what the frame does not cover is not covered now either.
@fragment
fn update_light_glow_fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let here = position.xy - corner.xy;
    let at = here / ul.size;
    var seen = textureSampleLevel(scene, soft_dots, at, 0.0).rgb;
    if (ul.glow > 0.0) {
        let wide = textureSampleLevel(scene, soft_dots, at, softer(2.5)) * 0.30
            + textureSampleLevel(scene, soft_dots, at, softer(4.0)) * 0.32 + textureSampleLevel(scene, soft_dots, at, softer(5.5)) * 0.38;
        seen += max(wide.rgb - wide.a - 0.12, vec3<f32>(0.0)) * ul.glow;
    }
    let most = max(ul.charge, ul.burst);
    let grain = select(0.0, 1.3 / 255.0, most > 0.0 && ul.burst < 1.0);
    seen += (hash(vec2<i32>(here)) - 0.5) * grain * smoothstep(0.0, 0.2, most);
    let cover = textureSampleLevel(page, soft_dots, at, 0.0).a;
    return vec4<f32>(saturate(seen) * cover, cover);
}
