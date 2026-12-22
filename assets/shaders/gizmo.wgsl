// World-space debug lines (WP1.18, docs/rules/debug_gizmos.md). One instance per segment,
// line-list topology: the index buffer supplies 0 and 1, selecting the instance's `a` or `b` as this
// vertex's world position (the `in.vertex` pattern of haze_island.wgsl's `in.ground[in.vertex]`).
// Straight alpha into the HDR target (colour target 0); the haze mask (target 1) is left untouched
// (sf_render::haze_mask::untouched_target(), no fragment output at location 1). Depth tested
// (LessEqual) against the scene's depth, never written: a gizmo under the ground is hidden, one on
// top draws over whatever is there. WebGPU allows no pipeline depth bias on line topologies, so
// instead the clip depth is pulled toward the camera by DEPTH_PULL (a fraction of clip.w), the
// override constant sf_render::gizmo::build_pipeline sets from debug_look.ron's `depth_pull`.

override DEPTH_PULL: f32;

// A copy of the scene's `Globals` (scene.wgsl): only `view_proj`, the first member, is read.
struct Globals {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    ambient: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;

struct VertexIn {
    @builtin(vertex_index) vertex: u32,
    @location(0) a: vec4<f32>,
    @location(1) b: vec4<f32>,
    @location(2) colour: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) colour: vec4<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let world = select(in.b, in.a, in.vertex == 0u);
    var out: VertexOut;
    out.clip = globals.view_proj * vec4<f32>(world.xyz, 1.0);
    out.clip.z = out.clip.z - DEPTH_PULL * out.clip.w;
    out.colour = in.colour;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return in.colour;
}
