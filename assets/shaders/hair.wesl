// Hair cards: forward-only. Kajiya-Kay style anisotropic highlights along the
// strand direction (two shifted lobes), with the card's alpha resolved by
// alpha-to-coverage (MSAA, --forward) or alpha-mask (deferred default).
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct HairParams {
    // x: primary shift, y: highlight strength, z: exponent, w: unused
    params: vec4<f32>,
    // xyz: key light direction (towards the light), w: unused
    key_dir: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> hair: HairParams;

fn strand_spec(T: vec3<f32>, H: vec3<f32>, exponent: f32) -> f32 {
    let t_dot_h = dot(T, H);
    let sin_th = sqrt(max(0.0, 1.0 - t_dot_h * t_dot_h));
    return smoothstep(-1.0, 0.0, t_dot_h) * pow(sin_th, exponent);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    // Strand tangent = world-space direction of increasing v (root -> tip),
    // reconstructed from screen-space derivatives (cards have no tangents).
    let p = in.world_position.xyz;
    let dp1 = dpdx(p);
    let dp2 = dpdy(p);
    let duv1 = dpdx(in.uv);
    let duv2 = dpdy(in.uv);
    let det = duv1.x * duv2.y - duv2.x * duv1.y;
    var T = (dp2 * duv1.x - dp1 * duv2.x) / select(det, 1e-6, abs(det) < 1e-9);
    let N = pbr_input.N;
    T = normalize(T - N * dot(T, N) + vec3<f32>(0.0, -1e-5, 0.0));

    let V = pbr_input.V;
    let L = normalize(hair.key_dir.xyz);
    let H = normalize(L + V);
    let shift = hair.params.x;
    let t1 = normalize(T + N * shift);
    let t2 = normalize(T + N * (shift - 0.25));
    let albedo = pbr_input.material.base_color.rgb;
    let lobe1 = strand_spec(t1, H, hair.params.z) * 0.25;
    let lobe2 = strand_spec(t2, H, hair.params.z * 0.4) * albedo * 1.2;

    var out: FragmentOutput;
    var lit = apply_pbr_lighting(pbr_input);
    let lum = dot(lit.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let spec = (vec3<f32>(lobe1) + lobe2) * hair.params.y * min(lum * 2.0, 1.0);
    lit = vec4<f32>(lit.rgb + spec, lit.a);
    out.color = main_pass_post_lighting_processing(pbr_input, lit);
    return out;
}
