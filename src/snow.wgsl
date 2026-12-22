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
// Each flake: (x_px, y_px, radius_px, alpha_and_seed)
// alpha = fract(w) or clamp(w, 0..1)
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
    let st = t * t * (3.0 - 2.0 * t);
    let h0 = snow_heights[u32(c0)];
    let h1 = snow_heights[u32(c1)];
    return mix(h0, h1, st) * u.scale;
}

fn over_premul(src: vec4<f32>, dst: vec4<f32>) -> vec4<f32> {
    return src + dst * (1.0 - src.a);
}

/// Evaluates a 6-pointed crystalline snowflake shape with dendrite side-barbs.
/// `p` is in flake-local space normalized by flake radius (flake extends to ~1.0).
fn snowflake_crystal(p: vec2<f32>, angle: f32, pixel_aa: f32) -> f32 {
    let r = length(p);
    if (r > 1.25) {
        return 0.0;
    }

    // Rotate crystal slowly
    let c = cos(angle);
    let s = sin(angle);
    let rp = vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c);

    // Fold into 60-degree wedge (6-fold symmetry)
    let sector = 1.04719755; // PI / 3
    let a = atan2(rp.y, rp.x);
    let folded_a = abs(a - sector * round(a / sector));
    let q = vec2<f32>(cos(folded_a), sin(folded_a)) * r;

    // 1. Main crystal arm along +X axis (from 0 to 1.0)
    let arm_dist = max(abs(q.y) - 0.095, q.x - 1.0);

    // 2. Outer dendrite V-barb branching at 60 degrees from x = 0.56
    let b1 = q - vec2<f32>(0.56, 0.0);
    // Rotate by -60 deg to align barb along +X
    let b1_rot = vec2<f32>(b1.x * 0.5 + b1.y * 0.8660254, -b1.x * 0.8660254 + b1.y * 0.5);
    let barb1 = max(max(abs(b1_rot.y) - 0.075, -b1_rot.x), b1_rot.x - 0.36);

    // 3. Inner dendrite V-barb branching at 60 degrees from x = 0.28
    let b2 = q - vec2<f32>(0.28, 0.0);
    let b2_rot = vec2<f32>(b2.x * 0.5 + b2.y * 0.8660254, -b2.x * 0.8660254 + b2.y * 0.5);
    let barb2 = max(max(abs(b2_rot.y) - 0.065, -b2_rot.x), b2_rot.x - 0.24);

    // 4. Tiny hexagonal core crystal
    let hex_core = max(q.x * 0.8660254 + q.y * 0.5, q.y) - 0.20;

    let d = min(min(arm_dist, hex_core), min(barb1, barb2));
    let crystal = 1.0 - smoothstep(0.0, pixel_aa, d);
    let soft_halo = (1.0 - smoothstep(0.0, 0.45, max(d, 0.0))) * 0.18;
    return clamp(crystal + soft_halo, 0.0, 1.0);
}

fn procedural_snow_layer(px: vec2<f32>, cell_size: f32, speed: f32, seed: f32, brightness: f32) -> f32 {
    let wind = sin(u.time * 0.85 + px.y * 0.018 + seed) * (cell_size * 0.22);
    let p = vec2<f32>(px.x + wind, px.y - u.time * speed);
    let cell = floor(p / cell_size);
    let local = fract(p / cell_size) - 0.5;

    let h = hash21(cell + seed);
    let density = clamp(0.20 * u.snow_intensity, 0.07, 0.48);
    if (h > density) {
        return 0.0;
    }
    let offset = vec2<f32>(
        (hash21(cell + seed + 13.7) - 0.5) * 0.46,
        (hash21(cell + seed + 29.3) - 0.5) * 0.46
    );
    let radius_norm = mix(0.18, 0.29, hash21(cell + seed + 7.1));
    let local_scaled = (local - offset) / radius_norm;
    let rot_dir = select(-1.0, 1.0, hash21(cell + seed + 3.1) > 0.5);
    let angle = u.time * rot_dir * mix(0.6, 1.6, h) + h * 6.2831;
    let pixel_aa = 1.35 / max(cell_size * radius_norm, 2.0);

    let shape = snowflake_crystal(local_scaled, angle, pixel_aa);
    let twinkle = 0.78 + 0.22 * sin(u.time * 4.0 + h * 40.0);
    return shape * twinkle * brightness;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let px = in.uv * u.resolution;
    var color = vec4<f32>(0.0, 0.0, 0.0, 0.0);

    let inside_window_x = px.x >= u.win_bounds.x && px.x <= u.win_bounds.y;
    let snow_h = sample_snow_height_px(px.x);
    let snow_top_y = u.surface_y - snow_h;

    // 1. Multi-layer 6-pointed crystalline snowfall strictly inside window width & above snowbank
    if (inside_window_x && px.y < snow_top_y) {
        let top_fade = smoothstep(0.0, 16.0, px.y);
        let edge_fade = smoothstep(0.0, 8.0, px.x - u.win_bounds.x)
            * smoothstep(0.0, 8.0, u.win_bounds.y - px.x);
        let far_snow = procedural_snow_layer(px, 28.0, 22.0, 1.3, 0.62);
        let near_snow = procedural_snow_layer(px, 42.0, 38.0, 9.7, 0.95);
        let a = clamp((far_snow + near_snow) * top_fade * edge_fade, 0.0, 0.96);
        if (a > 0.005) {
            let flake_col = vec3<f32>(0.94, 0.98, 1.0);
            color = over_premul(vec4<f32>(flake_col * a, a), color);
        }
    }

    // 2. Frosted snowbank with subsurface ice-blue shading & crystalline sparkles
    if (inside_window_x && snow_h > 0.4 && px.y <= u.surface_y + 1.0 && px.y >= snow_top_y - 2.5) {
        let dist_below_top = px.y - snow_top_y;
        let edge_taper = smoothstep(0.0, 4.0, px.x - u.win_bounds.x)
            * smoothstep(0.0, 4.0, u.win_bounds.y - px.x);

        if (dist_below_top < 0.0) {
            let halo = smoothstep(-2.5, 0.0, dist_below_top) * 0.20 * edge_taper;
            let halo_col = vec3<f32>(0.82, 0.93, 1.0);
            color = over_premul(vec4<f32>(halo_col * halo, halo), color);
        } else if (px.y <= u.surface_y) {
            let depth_ratio = clamp(dist_below_top / max(snow_h, 1.0), 0.0, 1.0);
            let top_crust = vec3<f32>(0.99, 0.996, 1.0);
            let mid_ice = vec3<f32>(0.87, 0.94, 0.99);
            let deep_shadow = vec3<f32>(0.70, 0.82, 0.94);

            var snow_rgb = mix(top_crust, mid_ice, smoothstep(0.05, 0.45, depth_ratio));
            snow_rgb = mix(snow_rgb, deep_shadow, smoothstep(0.45, 1.0, depth_ratio));

            let rim = 1.0 - smoothstep(0.0, 2.0, dist_below_top);
            snow_rgb += vec3<f32>(0.08, 0.09, 0.10) * rim;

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

    // 3. Physics snowflakes & pushed/displaced crystalline snow particles
    let count = min(u.num_flakes, 256u);
    for (var i = 0u; i < count; i = i + 1u) {
        let f = flakes[i];
        let r = max(f.z * 2.2, 3.0);
        let diff = px - f.xy;
        if (abs(diff.x) < r * 1.3 && abs(diff.y) < r * 1.3) {
            let angle = u.time * 1.8 + f32(i) * 1.13;
            let shape = snowflake_crystal(diff / r, angle, 1.35 / r);
            let a = clamp(shape * f.w, 0.0, 1.0);
            if (a > 0.01) {
                let c = vec3<f32>(0.94, 0.98, 1.0);
                color = over_premul(vec4<f32>(c * a, a), color);
            }
        }
    }

    // 4. Crisp nearest-neighbor pixel-art cat, Santa hat, particles & context menu
    let sprite_sample = textureSampleLevel(sprite_tex, sprite_sampler, in.uv, 0.0);
    color = over_premul(sprite_sample, color);

    return color;
}
