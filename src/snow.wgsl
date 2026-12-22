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

/// Tiny, delicate pixel-friendly snowflake dot (1.0 to 2.2 px radius).
fn tiny_snow_layer(px: vec2<f32>, cell_size: f32, speed: f32, seed: f32, max_r_px: f32, brightness: f32) -> f32 {
    let wind = sin(u.time * 0.9 + px.y * 0.02 + seed) * (cell_size * 0.22);
    let p = vec2<f32>(px.x + wind, px.y - u.time * speed);
    let cell = floor(p / cell_size);
    let local_px = (fract(p / cell_size) - 0.5) * cell_size;

    let h = hash21(cell + seed);
    let density = clamp(0.18 * u.snow_intensity, 0.06, 0.44);
    if (h > density) {
        return 0.0;
    }
    let offset = vec2<f32>(
        (hash21(cell + seed + 13.7) - 0.5) * cell_size * 0.65,
        (hash21(cell + seed + 29.3) - 0.5) * cell_size * 0.65
    );
    let d = length(local_px - offset);
    let r = mix(0.85, max_r_px, hash21(cell + seed + 7.1));
    let core = 1.0 - smoothstep(r * 0.4, r, d);
    let twinkle = 0.78 + 0.22 * sin(u.time * 4.0 + h * 40.0);
    return core * twinkle * brightness;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let px = in.uv * u.resolution;
    var color = vec4<f32>(0.0, 0.0, 0.0, 0.0);

    let inside_window_x = px.x >= u.win_bounds.x && px.x <= u.win_bounds.y;
    let snow_h = sample_snow_height_px(px.x);
    let snow_top_y = u.surface_y - snow_h;

    // 1. Delicate tiny snowflakes with long, soft top/edge fade-in (no rectangular popping box!)
    if (inside_window_x && px.y < snow_top_y) {
        let tf = smoothstep(0.0, 28.0, px.y);
        let top_fade = tf * tf;
        let edge_fade = smoothstep(0.0, 22.0, px.x - u.win_bounds.x)
            * smoothstep(0.0, 22.0, u.win_bounds.y - px.x);
        let far_snow = tiny_snow_layer(px, 22.0, 20.0, 1.3, 1.25, 0.55);
        let near_snow = tiny_snow_layer(px, 32.0, 34.0, 9.7, 1.95, 0.90);
        let a = clamp((far_snow + near_snow) * top_fade * edge_fade, 0.0, 0.95);
        if (a > 0.005) {
            let flake_col = vec3<f32>(0.95, 0.98, 1.0);
            color = over_premul(vec4<f32>(flake_col * a, a), color);
        }
    }

    // 2. Frosted snowbank with scalloped overhang draping over the window top edge & subtle sparkles
    if (inside_window_x && snow_h > 0.4) {
        let wave = 0.5 + 0.5 * sin(px.x * 0.19 + sin(px.x * 0.065) * 2.2);
        let drip = 0.5 + 0.5 * sin(px.x * 0.48 + 1.3);
        let overhang = clamp(snow_h / 9.0, 0.0, 1.0) * (1.8 + wave * 3.0 + pow(drip, 3.0) * 2.8);
        let snow_bottom_y = u.surface_y + overhang;

        if (px.y <= snow_bottom_y + 1.5 && px.y >= snow_top_y - 2.0) {
            let dist_below_top = px.y - snow_top_y;
            let edge_taper = smoothstep(0.0, 4.0, px.x - u.win_bounds.x)
                * smoothstep(0.0, 4.0, u.win_bounds.y - px.x);

            if (dist_below_top < 0.0) {
                let halo = smoothstep(-2.0, 0.0, dist_below_top) * 0.16 * edge_taper;
                let halo_col = vec3<f32>(0.84, 0.94, 1.0);
                color = over_premul(vec4<f32>(halo_col * halo, halo), color);
            } else if (px.y <= snow_bottom_y + 1.2) {
                let total_h = max(snow_h + overhang, 1.0);
                let depth_ratio = clamp(dist_below_top / total_h, 0.0, 1.0);
                let top_crust = vec3<f32>(0.99, 0.996, 1.0);
                let mid_ice = vec3<f32>(0.89, 0.95, 0.995);
                let overhang_ice = vec3<f32>(0.74, 0.85, 0.96);

                var snow_rgb = mix(top_crust, mid_ice, smoothstep(0.05, 0.52, depth_ratio));
                snow_rgb = mix(snow_rgb, overhang_ice, smoothstep(0.52, 1.0, depth_ratio));

                // Soft lip shading where snow drapes over the window edge
                if (px.y > u.surface_y) {
                    let drop_t = clamp((px.y - u.surface_y) / max(overhang, 0.5), 0.0, 1.0);
                    snow_rgb = mix(snow_rgb, vec3<f32>(0.78, 0.89, 0.98), drop_t * 0.45);
                }

                let rim = 1.0 - smoothstep(0.0, 1.8, dist_below_top);
                snow_rgb += vec3<f32>(0.07, 0.08, 0.09) * rim;

                let sparkle_cell = floor(px / max(u.scale * 2.0, 2.0));
                let sh = hash21(sparkle_cell + 51.2);
                if (sh > 0.94 && px.y <= u.surface_y + 1.0) {
                    let tw = pow(max(0.0, sin(u.time * 5.0 + sh * 80.0)), 6.0);
                    snow_rgb += vec3<f32>(0.35, 0.45, 0.55) * tw;
                }

                // Softly anti-aliased bottom edge of the overhanging snow drape
                let bottom_aa = 1.0 - smoothstep(snow_bottom_y - 0.8, snow_bottom_y + 0.6, px.y);
                let top_aa = smoothstep(0.0, 1.0, dist_below_top + 0.7);
                let alpha = top_aa * bottom_aa * 0.96 * edge_taper;
                if (alpha > 0.005) {
                    color = over_premul(vec4<f32>(snow_rgb * alpha, alpha), color);
                } else if (px.y > snow_bottom_y && px.y <= snow_bottom_y + 1.2) {
                    // Subtle soft drop shadow right beneath the overhanging snow lip
                    let sh_a = (1.0 - smoothstep(snow_bottom_y, snow_bottom_y + 1.2, px.y)) * 0.22 * edge_taper;
                    color = over_premul(vec4<f32>(0.18 * sh_a, 0.26 * sh_a, 0.38 * sh_a, sh_a), color);
                }
            }
        }
    }

    // 3. Tiny physics snowflakes & pushed/displaced snow particles
    let count = min(u.num_flakes, 256u);
    for (var i = 0u; i < count; i = i + 1u) {
        let f = flakes[i];
        let r = clamp(f.z * 0.95, 1.0, 2.3);
        let d = length(px - f.xy);
        if (d < r * 1.4) {
            let core = 1.0 - smoothstep(r * 0.45, r * 1.25, d);
            let a = clamp(core * f.w, 0.0, 1.0);
            if (a > 0.01) {
                let c = vec3<f32>(0.96, 0.99, 1.0);
                color = over_premul(vec4<f32>(c * a, a), color);
            }
        }
    }

    // 4. Crisp nearest-neighbor pixel-art cat, Santa hat, particles & context menu
    let sprite_sample = textureSampleLevel(sprite_tex, sprite_sampler, in.uv, 0.0);
    color = over_premul(sprite_sample, color);

    return color;
}
