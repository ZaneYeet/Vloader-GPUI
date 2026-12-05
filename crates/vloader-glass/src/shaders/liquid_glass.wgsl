struct Uniforms {
    resolution: vec2<f32>,
    pointer_uv: vec2<f32>,
    corner_radius: f32,
    dispersion: f32,
    has_ambient: f32,
    opacity: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var ambient_tex: texture_2d<f32>;
@group(0) @binding(2) var ambient_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(3.0, 1.0)
    );
    var out: VsOut;
    let p = pos[vid];
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

fn ign_dither(px: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
}

fn kawase_sample(uv: vec2<f32>, spread: vec2<f32>) -> vec3<f32> {
    if u.has_ambient < 0.5 {
        return vec3<f32>(0.055, 0.055, 0.058);
    }
    var acc = textureSampleLevel(ambient_tex, ambient_samp, uv, 0.0).rgb * 0.28;
    acc += textureSampleLevel(ambient_tex, ambient_samp, uv + vec2<f32>(spread.x, spread.y), 0.0).rgb * 0.18;
    acc += textureSampleLevel(ambient_tex, ambient_samp, uv + vec2<f32>(-spread.x, spread.y), 0.0).rgb * 0.18;
    acc += textureSampleLevel(ambient_tex, ambient_samp, uv + vec2<f32>(spread.x, -spread.y), 0.0).rgb * 0.18;
    acc += textureSampleLevel(ambient_tex, ambient_samp, uv + vec2<f32>(-spread.x, -spread.y), 0.0).rgb * 0.18;
    return acc;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let half_res = u.resolution * 0.5;
    let p = (in.uv - 0.5) * u.resolution;
    let r = min(u.corner_radius, min(half_res.x, half_res.y));
    let d = sd_rounded_box(p, half_res - vec2<f32>(1.0), r);

    if d > 1.5 {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    // Bevel normal via analytical finite difference
    let eps = 1.5;
    let nx = sd_rounded_box(p + vec2<f32>(eps, 0.0), half_res - vec2<f32>(1.0), r) - d;
    let ny = sd_rounded_box(p + vec2<f32>(0.0, eps), half_res - vec2<f32>(1.0), r) - d;
    let rim_band = smoothstep(-22.0, 0.0, d);
    let n2 = normalize(vec2<f32>(nx, ny) + vec2<f32>(1e-5));
    let nz = sqrt(max(0.05, 1.0 - rim_band * 0.72));
    let normal = normalize(vec3<f32>(n2 * rim_band * 0.85, nz));

    // Convex central lens magnification + Snell rim bending
    let center_uv = in.uv - 0.5;
    let mag_uv = 0.5 + center_uv / mix(1.06, 0.96, rim_band);
    let refr_offset = normal.xy * (0.045 * rim_band);

    // Physical edge chromatic aberration (IOR_R=1.48, IOR_G=1.50, IOR_B=1.53)
    let disp = u.dispersion * rim_band * 0.022;
    let blur_spread = vec2<f32>(0.012, 0.012);
    let col_r = kawase_sample(clamp(mag_uv - refr_offset * 0.96 - n2 * disp, vec2<f32>(0.01), vec2<f32>(0.99)), blur_spread).r;
    let col_g = kawase_sample(clamp(mag_uv - refr_offset * 1.00, vec2<f32>(0.01), vec2<f32>(0.99)), blur_spread).g;
    let col_b = kawase_sample(clamp(mag_uv - refr_offset * 1.04 + n2 * disp, vec2<f32>(0.01), vec2<f32>(0.99)), blur_spread).b;

    var glass = vec3<f32>(col_r, col_g, col_b) * 0.36 + vec3<f32>(0.055);

    // Twin beveled catchlights (155deg top-left & bottom-right)
    let l1 = normalize(vec3<f32>(-0.42, -0.90, 0.45));
    let l2 = normalize(vec3<f32>(0.55, 0.82, 0.35));
    let spec1 = pow(max(dot(normal, l1), 0.0), 18.0) * 0.38;
    let spec2 = pow(max(dot(normal, l2), 0.0), 24.0) * 0.22;

    // Fresnel + pointer-tracked radial catchlight
    let fresnel = pow(1.0 - max(normal.z, 0.0), 3.0) * 0.45;
    let ptr_dist = length(in.uv - u.pointer_uv);
    let ptr_glow = exp(-ptr_dist * 4.5) * (0.09 + 0.14 * rim_band);

    // Subtle prism glint strictly along high-curvature rim
    let prism = vec3<f32>(1.0 + disp * 5.0, 1.0, 1.0 + disp * 6.5);
    glass += (spec1 + spec2 + fresnel) * prism + vec3<f32>(ptr_glow);

    // 1px crisp outer rim highlight + anti-aliased edge alpha
    let rim_line = smoothstep(-2.0, -0.4, d) * (1.0 - smoothstep(-0.4, 0.8, d));
    glass += vec3<f32>(0.28 * rim_line);

    let dither = (ign_dither(in.pos.xy) - 0.5) / 255.0;
    glass = clamp(glass + vec3<f32>(dither), vec3<f32>(0.0), vec3<f32>(1.0));

    let edge_alpha = 1.0 - smoothstep(-0.7, 0.7, d);
    let final_alpha = clamp(u.opacity * edge_alpha, 0.0, 1.0);
    return vec4<f32>(glass * final_alpha, final_alpha);
}
