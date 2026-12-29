#include <metal_stdlib>
using namespace metal;
/*
**
**              BoltText: the light of an update
**
**  Drawn over a finished frame (see `update_light.rs`), in four passes: where the letters are, the rays they throw (in half the
**  size), the light itself, and the glow of what is bright in it. The same stands in `shaders.hlsl` of `gpui_renderer_d3d11` and
**  in `update_light.wgsl` of `gpui_renderer_wgpu`.
**  The button swells and turns from the flat strip of a marker into white heat, and throws its word upwards as shafts of light.
**  Then the front of the light leaves it. The letters it comes to burn and throw rays of their own, and behind it is the next
**  page. All of it is one shape that grows out of the rectangle of the button. Lengths are in heights of the window, y down.
*/

struct UpdateLight {
    float2 ul_size;         // the window, in dots
    float ul_time;          // seconds since the press
    float ul_charge;        // how hot the button is
    float2 ul_button;       // its middle
    float2 ul_half;         // half of its width and height
    float4 ul_paper;
    float4 ul_mark;         // the marker, and the letters on it
    float4 ul_pen;
    float ul_burst;         // how far the light has come, 0 to 1
    float ul_far;           // the corner that is farthest from the button
    float ul_full;          // how much the ink of the page differs from its paper
    float ul_night;
    float ul_stands;        // the window that goes is a picture over this one
    float ul_word;          // there is a picture of the button
    float ul_dot;           // dots to a point
    float ul_glow;
    float4 ul_colours[8];   // of the light from its front to its tail, in the way of the theme
};

struct UpdateLightVertex {
    float4 position [[position]];
};

constexpr sampler ul_soft_dots(coord::normalized, address::clamp_to_edge, filter::linear, mip_filter::linear);

// The light at one moment.
struct UpdateLightFront {
    float lift;     // how far the body of the button has grown
    float at;       // how far the front has come from the button: it begins where the body ends
    float big;
    float ends;
    float born;
};

#define ul_size (moment.ul_size)
#define ul_time (moment.ul_time)
#define ul_charge (moment.ul_charge)
#define ul_button (moment.ul_button)
#define ul_half (moment.ul_half)
#define ul_paper (moment.ul_paper)
#define ul_mark (moment.ul_mark)
#define ul_pen (moment.ul_pen)
#define ul_burst (moment.ul_burst)
#define ul_far (moment.ul_far)
#define ul_full (moment.ul_full)
#define ul_night (moment.ul_night)
#define ul_stands (moment.ul_stands)
#define ul_word (moment.ul_word)
#define ul_dot (moment.ul_dot)
#define ul_glow (moment.ul_glow)
#define ul_colours (moment.ul_colours)

// What a pass reads. Metal has no names for that outside of a function.
struct UpdateLightPass {
    constant UpdateLight &moment;
    texture2d<float> ul_window;
    texture2d<float> ul_before;
    texture2d<float> ul_scene;
    texture2d<float> ul_inks;
    texture2d<float> ul_rays;

    float ul_hash(int2 at) {
        uint h = (uint(at.x) * 0x9e3779b1u) ^ (uint(at.y) * 0x85ebca77u);
        h = (h ^ (h >> 15)) * 0x2c1b3c6du;
        h = (h ^ (h >> 12)) * 0x297a2d39u;
        return float((h ^ (h >> 15)) >> 8) / 16777215.0;
    }

    // Smooth noise, -1 to 1.
    float ul_noise(float2 at) {
        float2 whole = floor(at);
        float2 part = at - whole;
        part = part * part * part * (part * (6.0 * part - 15.0) + 10.0);
        int2 id = int2(whole);
        float above = mix(ul_hash(id), ul_hash(id + int2(1, 0)), part.x);
        float below = mix(ul_hash(id + int2(0, 1)), ul_hash(id + int2(1, 1)), part.x);
        return mix(above, below, part.y) * 2.0 - 1.0;
    }

    float ul_bell(float at) {
        return exp(-at * at);
    }

    float ul_soft(float at) {
        at = saturate(at);
        return at * at * at * (at * (6.0 * at - 15.0) + 10.0);
    }

    // The colours of the light, mixed as light is.
    float3 ul_ramp(float at) {
        at = saturate(at) * 7.0;
        int one = int(min(floor(at), 6.0));
        float3 a = ul_colours[one].rgb, b = ul_colours[one + 1].rgb;
        return pow(max(mix(pow(abs(a), 2.2), pow(abs(b), 2.2), at - one), 0.0), 1.0 / 2.2);
    }

    float2 ul_uv(float2 at) {
        return float2(at.x * ul_size.y / ul_size.x, at.y);
    }

    // The distance from the rectangle of the button, less than nothing inside.
    float ul_away(float2 at) {
        float2 out_ = abs(at - ul_button) - ul_half;
        return length(max(out_, 0.0)) + min(max(out_.x, out_.y), 0.0);
    }

    // Where the button and its handles were. The next window has nothing there, and neither has this one while the light lasts.
    float ul_gone(float2 at) {
        return 1.0 - smoothstep(7.2, 12.0, ul_away(at) * ul_size.y / ul_dot);
    }

    float3 ul_new_page(float2 at, float blur) {
        return ul_window.sample(ul_soft_dots, ul_uv(at), level(blur)).rgb;
    }

    float3 ul_old_page(float2 at, float blur) {
        float gone = ul_stands > 0.5 ? ul_gone(at) : 1.0;
        return mix(ul_before.sample(ul_soft_dots, ul_uv(at), level(blur)).rgb, ul_new_page(at, blur), gone);
    }

    // How much smaller a picture is that is as soft on every screen.
    float ul_softer(float level) {
        return max(level + log2(ul_dot / 1.25), 0.0);
    }

    // How much of a letter there is. A picture, or the ground of a code, is as dark as what is round it and does not count.
    float ul_letter(texture2d<float> page, float2 uv) {
        float3 here = page.sample(ul_soft_dots, uv, level(0)).rgb;
        float2 off = 9.0 * ul_dot / ul_size;
        float wide = ul_softer(4.6);
        float3 round_ = (page.sample(ul_soft_dots, uv + off, level(wide)).rgb + page.sample(ul_soft_dots, uv - off, level(wide)).rgb
            + page.sample(ul_soft_dots, uv + float2(off.x, -off.y), level(wide)).rgb
            + page.sample(ul_soft_dots, uv + float2(-off.x, off.y), level(wide)).rgb) * 0.25;
        float3 ink = abs(here - ul_paper.rgb), apart = abs(here - round_);
        float much = max(ink.r, max(ink.g, ink.b));
        return saturate(much / ul_full) * smoothstep(0.22, 0.50, max(apart.r, max(apart.g, apart.b)) / max(much, 0.02));
    }

    float2 ink_pass(UpdateLightVertex input) {
        float2 uv = input.position.xy / ul_size;
        return float2(ul_letter(ul_before, uv), ul_letter(ul_window, uv));
    }

    // The letters of the old window, without the button, and of the new one.
    float2 ul_ink(float2 at, float blur) {
        float2 ink = ul_inks.sample(ul_soft_dots, ul_uv(at), level(blur > 0.0 ? ul_softer(blur) : 0.0)).xy;
        return float2(mix(ink.x, ink.y, ul_stands > 0.5 ? ul_gone(at) : 1.0), ink.y);
    }

    // The letters on the button.
    float ul_letters(float2 at, float blur) {
        float2 out_ = abs(at - ul_button) - ul_half + 3.3 * ul_dot / ul_size.y;
        float seen = distance(ul_before.sample(ul_soft_dots, ul_uv(at), level(blur)).rgb, ul_mark.rgb);
        return max(out_.x, out_.y) > 0.0 ? 0.0 : saturate(seen / distance(ul_pen.rgb, ul_mark.rgb)) * ul_word;
    }

    UpdateLightFront ul_front() {
        UpdateLightFront f;
        float t = ul_burst * ul_burst * 1.08 / (ul_burst + 0.08);
        float come = 0.40 * t + 0.60 * (1.0 - pow(max(1.0 - t, 0.0), 2.1)) * mix(0.62, 1.0, t);
        float pressed = sin(3.14159265 * saturate(ul_time / 0.15)) * 0.07;
        f.lift = ul_half.y * 2.0 * (0.34 * ul_charge - pressed);
        f.at = f.lift + (ul_far + 0.98) * come;
        f.big = smoothstep(0.0, 0.62, f.at - f.lift);
        f.ends = 1.0 - smoothstep(0.93, 1.0, ul_burst);
        f.born = smoothstep(0.0, 0.10, ul_burst);
        return f;
    }

    // The front is no circle.
    float ul_odd(float2 way, float big) {
        return (ul_noise(way * 1.4 + float2(5.0, ul_time * 0.7)) * 0.13 + ul_noise(way * 3.6 + float2(-ul_time * 0.8, 9.0)) * 0.045) * big;
    }

    // Every letter that burns throws a ray away from the button. All of a ray lies on one line through its middle.
    float4 rays_pass(UpdateLightVertex input) {
        float2 at = input.position.xy * 2.0 / ul_size.y;
        float2 from = at - ul_button;
        float far = length(from);
        UpdateLightFront f = ul_front();
        float odd = ul_odd(from / max(far, 0.001), f.big);
        float past = f.at + odd * smoothstep(0.02, 0.42, far) - ul_away(at);
        float span = 0.36 / (0.35 + far);
        float3 rays = float3(0.0);
        if (f.born > 0.0 && past < 0.70 && past > -0.12 - span * far) {
            const int STEPS = 48;
            float2 dither = input.position.xy + floor(ul_time * 60.0) * float2(5.588, 3.31);
            float begin = fract(52.9829189 * fract(dot(dither, float2(0.06711056, 0.00583715))));
            float all = 0.0;
            for (int n = 0; n < STEPS; n++) {
                float u = (n + begin) / STEPS;
                float2 there = at - from * u * span;
                float gone = f.at + odd * smoothstep(0.02, 0.42, far * abs(1.0 - u * span)) - ul_away(there);
                float weight = exp(-u * 2.3) * (1.0 - u * u);
                all += weight;
                float burns = smoothstep(-0.10, 0.06, gone) * (1.0 - smoothstep(0.16, 0.62, gone));
                if (burns > 0.002) {
                    float2 ink = ul_ink(there, 1.6);
                    rays += ul_ramp(0.34 + gone * 0.62) * (gone < 0.10 ? ink.x : ink.y) * burns * weight;
                }
            }
            rays *= f.born * f.ends / all;
        }
        return float4(rays, 1.0);
    }

    float4 light_pass(UpdateLightVertex input) {
        float2 at = input.position.xy / ul_size.y;
        float2 from = at - ul_button;
        float high = ul_half.y * 2.0;
        float away = ul_away(at);
        float far = length(from);
        float2 way = from / max(far, 0.001);

        UpdateLightFront f = ul_front();
        float lift = f.lift, big = f.big, ends = f.ends, born = f.born;
        float ahead = mix(0.10, 0.32, big), behind = mix(0.16, 0.84, big);
        float past = f.at + ul_odd(way, big) * smoothstep(0.02, 0.42, far) - away;

        // The soft light: its colour, and how much of it there is.
        float part = past < 0.0 ? -past / ahead : past / behind;
        float much = (1.0 - ul_soft((part - 0.06) / 0.94)) * ends * born;
        float hue = 0.40 + past * mix(0.56, ul_night > 0.5 ? 0.92 : 0.62, smoothstep(0.0, 0.3, past))
            + ul_noise(at * 1.2 + float2(4.0, -ul_time * 0.8)) * 0.15 + (ul_burst - 0.5) * 0.08;
        float3 light = mix(ul_ramp(hue), float3(1.0, 1.0, 0.86), ul_bell(past / 0.10) * 0.32);

        float3 rays = ul_rays.sample(ul_soft_dots, ul_uv(at), level(0)).rgb;

        // The page: the old one before the light, the next one behind it, and pushed a little where the front is.
        float burning = smoothstep(-0.12, 0.03, past) * (1.0 - smoothstep(0.12, 0.66, past)) * ends * born;
        float next = smoothstep(0.04, 0.16, past) * born;
        float2 bent = at - way * ul_bell(past / (0.09 + 0.12 * big)) * big * ends * 0.020;
        float3 old = ul_old_page(bent, 0.0), now = ul_new_page(bent, 0.0);
        float3 page = mix(old, now, next);
        float2 inks = ul_ink(bent, 0.0);
        float ink = mix(inks.x, inks.y, next);
        float gone_here = ul_gone(at) * ul_word;
        float3 before = ul_before.sample(ul_soft_dots, ul_uv(at), level(0)).rgb;
        page = mix(page, before, gone_here * (1.0 - smoothstep(0.05, 0.45, ul_charge)));
        float halo = 0.0;
        if (burning > 0.0) {
            float2 wide = ul_ink(bent, 3.0) + 0.7 * ul_ink(bent, 4.6);
            halo = mix(wide.x, wide.y, next);
        }

        float3 seen;
        if (ul_night > 0.5) {
            seen = mix(page, ul_paper.rgb * 0.5, burning * 0.55) + light * much * 0.13;
            seen += rays * 4.1 + ul_ramp(0.34 + past * 0.62) * halo * burning * 0.50;
            seen = mix(seen, float3(1.0, 1.0, 0.93) * 1.35, ink * burning);
        } else {
            float lit = much * 0.96;
            seen = mix(page, light * mix(1.0, 0.90, burning), lit);
            seen += float3(1.0, 1.0, 0.9) * (length(rays) * 1.55 + halo * 0.42) * burning * lit;
            seen = mix(seen, float3(1.25), ink * smoothstep(0.25, 0.75, lit) * burning);
        }

        // The word of the button in the light that it throws upwards from a lamp below it.
        float leaves = 1.0 - smoothstep(0.02, 0.27, ul_burst);
        if (leaves > 0.0) {
            float off = max(away - lift, 0.0);
            float2 lamp = ul_button + float2(0.0, high * (2.4 + 1.2 * ul_charge));
            float up = max(lamp.y - at.y, 0.0001);
            float shade = 0.0;
            for (int line_ = 0; line_ < 9; line_++) {
                float y = ul_button.y + ul_half.y * (line_ / 4.0 - 1.0) * 0.62;
                shade += ul_letters(float2(lamp.x + (at.x - lamp.x) * (lamp.y - y) / up, y), clamp(off / high * 0.5, 0.0, 2.5));
            }
            float across = abs((at.x - lamp.x) * (lamp.y - ul_button.y) / up);
            float wide = 0.10 + 0.55 * saturate(off / (high * 5.0)) * ul_charge;
            float fan = 1.0 - smoothstep(ul_half.x * (0.94 - wide), ul_half.x * (1.04 + wide), across);
            fan *= step(at.y, ul_button.y + ul_half.y);
            float reach = high * (0.4 + 4.2 * ul_charge * ul_charge) + 0.55 * smoothstep(0.0, 0.30, ul_burst);
            float shaft = fan * exp(-off / reach) * (1.0 - 0.86 * saturate(shade / 9.0 * 2.3));
            float round_ = 0.62 * exp(-off / (high * (0.35 + 1.3 * ul_charge))) + 0.34 * exp(-off / (high * (1.0 + 5.0 * ul_charge)));
            float glow = saturate((shaft * 0.72 + round_) * ul_charge * (1.0 + 0.05 * sin(ul_time * 7.0) * ul_charge)) * leaves;
            float3 warm = ul_ramp(0.46 - 0.20 * smoothstep(0.0, high * 7.0, off) + 0.03 * sin(ul_time * 5.0));
            warm = mix(warm, light, smoothstep(0.0, 0.14, ul_burst) * 0.9);
            seen = ul_night > 0.5 ? seen + warm * glow * (glow * 0.55 + 0.42) : mix(seen, warm, glow * 0.86);

            // Its body: from the flat strip of the marker to white heat, and out into the front of the light.
            float hot = smoothstep(0.12, 1.0, ul_charge), goes = smoothstep(0.0, 0.20, ul_burst);
            float edge = 0.55 / ul_size.y + high * (0.46 * hot * hot + 6.0 * goes);
            float rounder = mix(away, length(from * float2(0.55, 1.0)) - high * 0.5, max(goes, 0.55 * hot * hot));
            float body = (1.0 - smoothstep(-edge, edge, rounder - lift - high * 2.2 * goes)) * (1.0 - smoothstep(0.0, 0.21, ul_burst));
            body *= max(ul_word, smoothstep(0.0, 0.3, ul_charge));
            float3 heat = mix(ul_ramp(0.5), float3(1.0, 1.0, 0.90), 0.35 + 0.60 * smoothstep(-0.1 * high, 0.9 * high, lift - away));
            float3 strip = mix(ul_mark.rgb, heat * (ul_night > 0.5 ? 1.25 : 1.06), hot);
            float word = ul_letters(ul_button + from / (1.0 + 0.10 * ul_charge), hot * 1.4);
            strip = mix(strip, ul_pen.rgb, word * (1.0 - smoothstep(0.30, 0.92, ul_charge)));
            seen = mix(seen, strip, body);
        }
        // It begins as the button is.
        seen = mix(seen, before, gone_here * (1.0 - smoothstep(0.0, 0.08, ul_time)));
        // Beside it, how bright the page is without the light: that does not glow.
        return float4(seen, max(page.r, max(page.g, page.b)));
    }

    // What the light has made brighter spreads over what is beside it. And less than a shade of grain: a gradient this wide
    // would show its steps.
    float4 glow_pass(UpdateLightVertex input) {
        float2 uv = input.position.xy / ul_size;
        float3 seen = ul_scene.read(uint2(input.position.xy)).rgb;
        if (ul_glow > 0.0) {
            float4 wide = ul_scene.sample(ul_soft_dots, uv, level(ul_softer(2.5))) * 0.30
                + ul_scene.sample(ul_soft_dots, uv, level(ul_softer(4.0))) * 0.32 + ul_scene.sample(ul_soft_dots, uv, level(ul_softer(5.5))) * 0.38;
            seen += max(wide.rgb - wide.a - 0.12, 0.0) * ul_glow;
        }
        float grain = max(ul_charge, ul_burst) > 0.0 && ul_burst < 1.0 ? 1.3 / 255.0 : 0.0;
        seen += (ul_hash(int2(input.position.xy)) - 0.5) * grain * smoothstep(0.0, 0.2, max(ul_charge, ul_burst));
        return float4(saturate(seen), 1.0);
    }
};

#undef ul_size
#undef ul_time
#undef ul_charge
#undef ul_button
#undef ul_half
#undef ul_paper
#undef ul_mark
#undef ul_pen
#undef ul_burst
#undef ul_far
#undef ul_full
#undef ul_night
#undef ul_stands
#undef ul_word
#undef ul_dot
#undef ul_glow
#undef ul_colours

vertex UpdateLightVertex update_light_vertex(uint id [[vertex_id]]) {
    UpdateLightVertex output;
    output.position = float4(id == 1 ? 3.0 : -1.0, id == 2 ? -3.0 : 1.0, 0.0, 1.0);
    return output;
}

fragment float2 update_light_ink_fragment(UpdateLightVertex input [[stage_in]], constant UpdateLight &moment [[buffer(0)]], texture2d<float> window [[texture(0)]], texture2d<float> before [[texture(1)]], texture2d<float> scene [[texture(2)]], texture2d<float> inks [[texture(3)]], texture2d<float> rays [[texture(4)]]) {
    UpdateLightPass pass = {moment, window, before, scene, inks, rays};
    return pass.ink_pass(input);
}

fragment float4 update_light_rays_fragment(UpdateLightVertex input [[stage_in]], constant UpdateLight &moment [[buffer(0)]], texture2d<float> window [[texture(0)]], texture2d<float> before [[texture(1)]], texture2d<float> scene [[texture(2)]], texture2d<float> inks [[texture(3)]], texture2d<float> rays [[texture(4)]]) {
    UpdateLightPass pass = {moment, window, before, scene, inks, rays};
    return pass.rays_pass(input);
}

fragment float4 update_light_fragment(UpdateLightVertex input [[stage_in]], constant UpdateLight &moment [[buffer(0)]], texture2d<float> window [[texture(0)]], texture2d<float> before [[texture(1)]], texture2d<float> scene [[texture(2)]], texture2d<float> inks [[texture(3)]], texture2d<float> rays [[texture(4)]]) {
    UpdateLightPass pass = {moment, window, before, scene, inks, rays};
    return pass.light_pass(input);
}

fragment float4 update_light_glow_fragment(UpdateLightVertex input [[stage_in]], constant UpdateLight &moment [[buffer(0)]], texture2d<float> window [[texture(0)]], texture2d<float> before [[texture(1)]], texture2d<float> scene [[texture(2)]], texture2d<float> inks [[texture(3)]], texture2d<float> rays [[texture(4)]]) {
    UpdateLightPass pass = {moment, window, before, scene, inks, rays};
    return pass.glow_pass(input);
}

