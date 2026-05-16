// Renders the world visible through a portal (stencil-tested).
// Identical to voxel.wgsl in terms of vertex/fragment logic;
// the stencil Equal test is configured in the pipeline.

struct CameraUniform {
    view_proj: mat4x4<f32>,
    cam_pos: vec3<f32>,
    _pad: f32,
    sun_dir: vec3<f32>,
    ambient: f32,
}

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var t_atlas: texture_2d<f32>;
@group(1) @binding(1) var s_atlas: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) color: vec4<f32>,
}

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) world_pos: vec3<f32>,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip_pos = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.uv = in.uv;
    out.normal = in.normal;
    out.color = in.color;
    out.world_pos = in.position;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let tex_color = textureSample(t_atlas, s_atlas, in.uv);
    let sun_dir = normalize(camera.sun_dir);
    let ambient = camera.ambient;
    let diffuse = max(dot(normalize(in.normal), sun_dir), 0.0) * (1.0 - ambient);
    let light = ambient + diffuse;
    let lit = tex_color.rgb * light * in.color.rgb;

    let dist = length(in.world_pos.xz - camera.cam_pos.xz);
    let fog_t = smoothstep(55.0, 70.0, dist);
    let day_t = clamp((ambient - 0.08) / 0.92, 0.0, 1.0);
    let fog_color = mix(vec3<f32>(0.008, 0.008, 0.038), vec3<f32>(0.52, 0.76, 0.96), day_t);
    return vec4<f32>(mix(lit, fog_color, fog_t), tex_color.a);
}
