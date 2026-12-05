struct Uniforms {
    mvp: mat4x4<f32>,
    cylinder_theta: f32,
    progress_reveal: f32,
    grayscale_base: f32,
    has_tex: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var card_tex: texture_2d<f32>;
@group(0) @binding(2) var card_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var quad = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0)
    );
    let p = quad[vid];
    let z_bend = -abs(p.x) * abs(u.cylinder_theta) * 0.18;
    var out: VsOut;
    out.pos = u.mvp * vec4<f32>(p.x, p.y, z_bend, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    var rgb = vec3<f32>(0.08, 0.08, 0.09);
    if u.has_tex > 0.5 {
        rgb = textureSample(card_tex, card_samp, in.uv).rgb;
    }

    if u.grayscale_base > 0.5 && in.uv.x > u.progress_reveal {
        let luma = dot(rgb, vec3<f32>(0.299, 0.587, 0.114));
        rgb = vec3<f32>(luma * 0.65);
    }

    // Cylindrical edge Fresnel sheen
    let edge_fresnel = abs(u.cylinder_theta) * pow(abs(in.uv.x - 0.5) * 2.0, 2.0) * 0.25;
    rgb += vec3<f32>(edge_fresnel);

    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
