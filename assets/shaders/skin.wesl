// Skin: forward-only so it can work on the lit colour.
//  - fake subsurface scattering: warm light bleeding into the terminator
//    and soft shadow areas, so faces don't go grey-plastic at night
//  - cool rim light, so silhouettes read against the dark street
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct SkinParams {
    // x: subsurface 0..1, y: rim 0..1
    params: vec4<f32>,
    // rgb: scatter colour
    scatter: vec4<f32>,
    // rgb: rim colour
    rim_color: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> skin: SkinParams;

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

    var out: FragmentOutput;
    var lit = apply_pbr_lighting(pbr_input);

    let N = pbr_input.N;
    let V = pbr_input.V;
    let n_dot_v = saturate(dot(N, V));
    let albedo = pbr_input.material.base_color.rgb;
    let lum = dot(lit.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));

    // Scatter: blood-red light under the surface, strongest where lighting is
    // dim but non-zero (the terminator) and at grazing angles (ears, nose).
    let terminator = lum * exp(-lum * 4.0) * 4.0;
    let grazing = pow(1.0 - n_dot_v, 2.0);
    let sss = skin.scatter.rgb * albedo * (terminator + grazing * 0.08) * skin.params.x;

    // Rim: a cool edge, scaled by local light so it doesn't glow in darkness.
    let rim = skin.rim_color.rgb * pow(1.0 - n_dot_v, 4.0) * skin.params.y * (0.15 + min(lum, 1.0));

    lit = vec4<f32>(lit.rgb + sss + rim, lit.a);
    out.color = main_pass_post_lighting_processing(pbr_input, lit);
    return out;
}
