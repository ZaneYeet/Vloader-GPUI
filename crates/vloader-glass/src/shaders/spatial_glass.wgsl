struct Uniforms {
    resolution: vec2<f32>,
    pointer_uv: vec2<f32>,
    time: f32,
    energy: f32,
    collapse: f32,
    dispersion: f32,
    has_ambient: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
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

fn rot_y(a: f32) -> mat3x3<f32> {
    let c = cos(a);
    let s = sin(a);
    return mat3x3<f32>(vec3<f32>(c, 0.0, s), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(-s, 0.0, c));
}

fn rot_x(a: f32) -> mat3x3<f32> {
    let c = cos(a);
    let s = sin(a);
    return mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, c, -s), vec3<f32>(0.0, s, c));
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

fn sd_torus(p: vec3<f32>, t: vec2<f32>) -> f32 {
    let q = vec2<f32>(length(p.xz) - t.x, p.y);
    return length(q) - t.y;
}

fn map_scene(pos: vec3<f32>) -> f32 {
    let tilt_x = (u.pointer_uv.y - 0.5) * 0.65 + sin(u.time * 0.55) * 0.18;
    let tilt_y = (u.pointer_uv.x - 0.5) * 0.85 + u.time * (0.35 + u.energy * 1.4);
    let p = rot_x(tilt_x) * (rot_y(tilt_y) * pos);

    let scale = mix(1.0, 0.03, clamp(u.collapse, 0.0, 1.0));
    let ps = p / max(scale, 0.02);

    let ripple = sin(ps.x * 5.0 + u.time * 3.0) * sin(ps.y * 5.0 - u.time * 2.4) * (0.018 + u.energy * 0.03);
    let torus = sd_torus(ps, vec2<f32>(0.78, 0.24)) + ripple;
    let core_orb = length(ps) - 0.42 + ripple * 0.8;
    let sat1 = length(ps - vec3<f32>(cos(u.time * 1.1) * 0.72, sin(u.time * 0.9) * 0.32, sin(u.time * 1.1) * 0.45)) - 0.19;

    let d = smin(torus, core_orb, 0.34);
    return smin(d, sat1, 0.25) * scale;
}

fn calc_normal(p: vec3<f32>) -> vec3<f32> {
    let e = vec2<f32>(0.002, 0.0);
    return normalize(vec3<f32>(
        map_scene(p + e.xyy) - map_scene(p - e.xyy),
        map_scene(p + e.yxy) - map_scene(p - e.yxy),
        map_scene(p + e.yyx) - map_scene(p - e.yyx)
    ));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let ndc = vec2<f32>((in.uv.x - 0.5) * 2.0 * aspect, (0.5 - in.uv.y) * 2.0);
    let ro = vec3<f32>(0.0, 0.0, 3.0);
    let rd = normalize(vec3<f32>(ndc, -1.85));

    // Collapse spark glow at center
    let spark_dist = length(ndc);
    let spark = exp(-spark_dist * 16.0) * u.collapse * 1.5;

    var t = 0.0;
    var hit = false;
    for (var i = 0; i < 48; i = i + 1) {
        let p = ro + rd * t;
        let d = map_scene(p);
        if d < 0.0025 {
            hit = true;
            break;
        }
        t += d * 0.9;
        if t > 6.5 {
            break;
        }
    }

    if !hit {
        let s = clamp(spark, 0.0, 1.0);
        return vec4<f32>(vec3<f32>(s), s);
    }

    let p = ro + rd * t;
    let n = calc_normal(p);
    let v = -rd;

    // Schlick Fresnel
    let fresnel = 0.06 + 0.94 * pow(1.0 - max(dot(n, v), 0.0), 4.0);

    // Dual monochrome softbox studio highlights
    let l1 = normalize(vec3<f32>(-0.65, 0.85, 0.65));
    let l2 = normalize(vec3<f32>(0.75, -0.55, 0.50));
    let h1 = normalize(l1 + v);
    let h2 = normalize(l2 + v);
    let spec1 = pow(max(dot(n, h1), 0.0), 48.0) * 0.95;
    let spec2 = pow(max(dot(n, h2), 0.0), 28.0) * 0.45;

    // Dual-pass internal Snell refraction
    let r_dir = refract(rd, n, 1.0 / 1.50);
    let refr_uv = clamp(in.uv + r_dir.xy * 0.16, vec2<f32>(0.01), vec2<f32>(0.99));
    var env_col = vec3<f32>(0.06, 0.06, 0.07);
    if u.has_ambient > 0.5 {
        let disp = u.dispersion * 0.018 * fresnel;
        let rr = textureSampleLevel(ambient_tex, ambient_samp, clamp(refr_uv - vec2<f32>(disp, 0.0), vec2<f32>(0.01), vec2<f32>(0.99)), 0.0).r;
        let gg = textureSampleLevel(ambient_tex, ambient_samp, refr_uv, 0.0).g;
        let bb = textureSampleLevel(ambient_tex, ambient_samp, clamp(refr_uv + vec2<f32>(disp, 0.0), vec2<f32>(0.01), vec2<f32>(0.99)), 0.0).b;
        env_col = vec3<f32>(rr, gg, bb) * 0.42 + vec3<f32>(0.05);
    }

    let rim_prism = vec3<f32>(1.0 + u.dispersion * 0.35 * fresnel, 1.0, 1.0 + u.dispersion * 0.55 * fresnel);
    let col = env_col * (1.0 - fresnel * 0.5)
        + vec3<f32>(fresnel * 0.62) * rim_prism
        + vec3<f32>(spec1 + spec2 + spark);

    let alpha = clamp(0.88 + fresnel * 0.12 + spark, 0.0, 1.0);
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)) * alpha, alpha);
}
