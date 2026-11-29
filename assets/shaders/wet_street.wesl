// Wet street surface: darker, glossier albedo when wet, procedural puddle
// masks, and animated rain ripples bent into the normal. Runs in both the
// deferred G-buffer pass (so screen-space reflections pick up the puddles)
// and the forward pass (--forward quality mode).
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct WetParams {
    // x: wetness 0..1, y: puddle coverage 0..1, z: rain intensity 0..1, w: ripple scale (m)
    params: vec4<f32>,
    // x: seconds (fed from Rust each frame; the prepass has no view globals)
    clock: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> wet: WetParams;

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let n = hash21(p);
    return vec2<f32>(n, hash21(p + n + 17.0));
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var q = p;
    for (var i = 0; i < 4; i++) {
        sum += amp * value_noise(q);
        q = q * 2.03 + vec2<f32>(1.7, 9.2);
        amp *= 0.5;
    }
    return sum;
}

// Expanding rings, one drop per grid cell per cycle. Returns the xz slope.
fn ripples(p: vec2<f32>, t: f32) -> vec2<f32> {
    let cell_size = wet.params.w;
    let cell = floor(p / cell_size);
    var slope = vec2<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = cell + vec2<f32>(f32(x), f32(y));
            let rnd = hash22(c);
            let centre = (c + rnd) * cell_size;
            let phase = fract(t * (0.7 + rnd.x * 0.6) + rnd.y);
            let d = p - centre;
            let r = length(d);
            let radius = phase * cell_size * 0.9;
            let ring = (r - radius) / 0.025;
            let wave = exp(-ring * ring) * (1.0 - phase) * sin(ring * 3.0);
            slope += normalize(d + vec2<f32>(1e-4)) * wave;
        }
    }
    return slope;
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let wetness = wet.params.x;
    let puddle_amount = wet.params.y;
    let rain = wet.params.z;
    let p = in.world_position.xz;

    // Puddles collect in low-frequency dips; coverage slides the threshold.
    let n = fbm(p * 0.22);
    let threshold = mix(0.95, 0.38, puddle_amount);
    let puddle = smoothstep(threshold, threshold + 0.06, n);

    // Wet darkening (porous materials absorb), deeper in standing water.
    let darken = mix(1.0, 0.5, wetness) * mix(1.0, 0.75, puddle);
    pbr_input.material.base_color = vec4<f32>(pbr_input.material.base_color.rgb * darken,
                                              pbr_input.material.base_color.a);
    let rough = pbr_input.material.perceptual_roughness;
    pbr_input.material.perceptual_roughness = mix(mix(rough, rough * 0.4, wetness), 0.03, puddle);
    pbr_input.material.metallic = mix(pbr_input.material.metallic, 0.0, puddle);

    // Puddles are flat water: flatten the texture normal, then add ripples.
    let up = vec3<f32>(0.0, 1.0, 0.0);
    var N = normalize(mix(pbr_input.N, up, puddle * 0.9));
    let slope = ripples(p, wet.clock.x) * rain * (0.25 + 0.75 * puddle);
    N = normalize(N + vec3<f32>(slope.x, 0.0, slope.y) * 0.35);
    pbr_input.N = N;

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    var out: FragmentOutput;
@if(PREPASS_PIPELINE) {
    out = deferred_output(in, pbr_input);
} @else {
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
}
    return out;
}
