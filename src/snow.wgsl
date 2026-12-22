struct Uniforms {
    resolution: vec2<f32>,
    win_bounds: vec2<f32>, // x = win_left_px, y = win_right_px
    surface_y: f32,
    scale: f32,
    time: f32,
    snow_intensity: f32,
    num_columns: u32,
    num_flakes: u32,
    _pad0: u32,
    _pad1: u32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read> snow_heights: array<f32>;
// Each flake: (x_px, y_px, radius_px, alpha)
@group(0) @binding(2) var<storage, read> flakes: array<vec4<f32>>;
@group(0) @binding(3) var sprite_tex: texture_2d<f32>;
@group(0) @binding(4) var sprite_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = positions[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    // Top-left origin UV
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn sample_snow_height_px(x_px: f32) -> f32 {
    if (u.num_columns == 0u || x_px < u.win_bounds.x || x_px > u.win_bounds.y) {
        return 0.0;
    }
    let col_f = (x_px - u.win_bounds.x) / max(u.scale, 1.0);
    let max_idx = f32(u.num_columns - 1u);
    let c0 = clamp(floor(col_f), 0.0, max_idx);
    let c1 = clamp(c0 + 1.0, 0.0, max_idx);
    let t = clamp(col_f - c0, 0.0, 1.0);
    // Smooth hermite interpolation for organic rounded snowdrifts
    let st = t * t * (3.0 - 2.0 * t);
    let h0 = snow_heights[u32(c0)];
    let h1 = snow_heights[u32(c1)];
    return mix(h0, h1, st) * u.scale;
}

// Blend premultiplied src over premultiplied dst
fn over_premul(src: vec4<f32>, dst: vec4<f32>) -> vec4<f32> {
    return src + dst * (1.0 - src.a);
}

fn procedural_snow_layer(px: vec2<f32>, cell_size: f32, speed: f32, seed: f32, brightness: f32) -> f32 {
    let wind = sin(u.time * 0.9 + px.y * 0.015 + seed) * (cell_size * 0.25);
    let p = vec2<f32>(px.x + wind, px.y - u.time * speed);
    let cell = floor(p / cell_size);
    let local = fract(p / cell_size) - 0.5;

    let h = hash21(cell + seed);
    // Density threshold controlled by snow_intensity
    let density = clamp(0.18 * u.snow_intensity, 0.06, 0.45);
    if (h > density) {
        return 0.0;
    }
    let offset = vec2<f32>(
        (hash21(cell + seed + 13.7) - 0.5) * 0.6,
        (hash21(cell + seed + 29.3) - 0.5) * 0.6
    );
    let d = length(local - offset);
    let radius = mix(0.08, 0.17, hash21(cell + seed + 7.1));
    let core = smoothstep(radius, radius * 0.2, d);
    let glow = smoothstep(radius * 2.4, 0.0, d) * 0.35;
    let twinkle = 0.72 + 0.28 * sin(u.time * 4.5 + h * 40.0);
    return (core + glow) * twinkle * brightness;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let px = in.uv * u.resolution;
    var color = vec4<f32>(0.0, 0.0, 0.0, 0.0); // premultiplied RGBA

    let inside_window_x = px.x >= u.win_bounds.x && px.x <= u.win_bounds.y;
    let snow_h = sample_snow_height_px(px.x);
    let snow_top_y = u.surface_y - snow_h;

    // 1. Multi-layer atmospheric procedural snowfall strictly within the window width & above snowbank
    if (inside_window_x && px.y < snow_top_y) {
        let top_fade = smoothstep(0.0, 18.0, px.y);
        let edge_fade = smoothstep(0.0, 8.0, px.x - u.win_bounds.x)
            * smoothstep(0.0, 8.0, u.win_bounds.y - px.x);
        let far_snow = procedural_snow_layer(px, 26.0, 24.0, 1.3, 0.55);
        let near_snow = procedural_snow_layer(px, 38.0, 42.0, 9.7, 0.85);
        let a = clamp((far_snow + near_snow) * top_fade * edge_fade, 0.0, 0.95);
        if (a > 0.005) {
            let flake_col = vec3<f32>(0.93, 0.97, 1.0);
            color = over_premul(vec4<f32>(flake_col * a, a), color);
        }
    }

    // 2. Shader-rendered frosted snowbank with subsurface ice-blue shading & twinkling sparkles
    if (inside_window_x && snow_h > 0.4 && px.y <= u.surface_y + 1.0 && px.y >= snow_top_y - 3.0) {
        let dist_below_top = px.y - snow_top_y;
        let edge_taper = smoothstep(0.0, 4.0, px.x - u.win_bounds.x)
            * smoothstep(0.0, 4.0, u.win_bounds.y - px.x);

        // Soft icy halo just above the snow crest
        if (dist_below_top < 0.0) {
            let halo = smoothstep(-3.0, 0.0, dist_below_top) * 0.22 * edge_taper;
            let halo_col = vec3<f32>(0.82, 0.93, 1.0);
            color = over_premul(vec4<f32>(halo_col * halo, halo), color);
        } else if (px.y <= u.surface_y) {
            let depth_ratio = clamp(dist_below_top / max(snow_h, 1.0), 0.0, 1.0);
            let top_crust = vec3<f32>(0.99, 0.995, 1.0);
            let mid_ice = vec3<f32>(0.87, 0.94, 0.99);
            let deep_shadow = vec3<f32>(0.70, 0.82, 0.94);

            var snow_rgb = mix(top_crust, mid_ice, smoothstep(0.05, 0.45, depth_ratio));
            snow_rgb = mix(snow_rgb, deep_shadow, smoothstep(0.45, 1.0, depth_ratio));

            // Rim highlight right along the top edge
            let rim = 1.0 - smoothstep(0.0, 2.2, dist_below_top);
            snow_rgb += vec3<f32>(0.08, 0.09, 0.10) * rim;

            // Glistening crystalline sparkles on the snowbank
            let sparkle_cell = floor(px / max(u.scale * 1.5, 2.0));
            let sh = hash21(sparkle_cell + 51.2);
            if (sh > 0.93) {
                let tw = pow(max(0.0, sin(u.time * 5.0 + sh * 80.0)), 6.0);
                snow_rgb += vec3<f32>(0.45, 0.55, 0.65) * tw;
            }

            let alpha = smoothstep(0.0, 1.0, dist_below_top + 0.7) * 0.96 * edge_taper;
            color = over_premul(vec4<f32>(snow_rgb * alpha, alpha), color);
        }
    }

    // 3. Physics snowflakes & pushed tumbling snow chunks (with soft luminous glow)
    let count = min(u.num_flakes, 256u);
    for (var i = 0u; i < count; i = i + 1u) {
        let f = flakes[i];
        let d = length(px - f.xy);
        let r = max(f.z, 1.0);
        if (d < r * 2.2) {
            let core = smoothstep(r, r * 0.25, d);
            let glow = smoothstep(r * 2.2, 0.0, d) * 0.38;
            let a = clamp((core + glow) * f.w, 0.0, 1.0);
            let c = mix(vec3<f32>(0.84, 0.94, 1.0), vec3<f32>(1.0, 1.0, 1.0), core);
            color = over_premul(vec4<f32>(c * a, a), color);
        }
    }

    // 4. Crisp nearest-neighbor pixel-art cat, Santa hat, particles & context menu on top
    let sprite_sample = textureSampleLevel(sprite_tex, sprite_sampler, in.uv, 0.0);
    // sprite_tex is uploaded as premultiplied RGBA
    color = over_premul(sprite_sample, color);

    return color;
}
