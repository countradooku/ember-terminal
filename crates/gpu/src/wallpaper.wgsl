// A single quad per pane. The wallpaper pass replaces only the base layer,
// writing premultiplied color for a transparent window.
struct Out {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) bg: vec3f,
    @location(2) @interpolate(flat) params: vec3f,
}
@group(0) @binding(0) var<uniform> screen: vec4f;
@group(0) @binding(1) var photo: texture_2d<f32>;
@group(0) @binding(2) var linear_filter: sampler;

@vertex fn vertex(@builtin(vertex_index) n: u32, @location(0) rect: vec4i,
                  @location(1) style: vec4u, @location(2) rgb: u32, @location(3) opacity: u32) -> Out {
    let v = vec2f(f32(n & 1u),f32(n >> 1u));
    let area = vec2f(rect.zw);
    let pos = vec2f(rect.xy) + v * area;
    let tint = vec3f(vec3u(rgb >> 16u, rgb >> 8u, rgb) & vec3u(255u)) / 255.0;
    let natural = vec2f(style.zw);
    let ratio = area / natural;
    var scaled = natural;
    switch (style.x & 3u) {
        case 0u: { scaled *= min(ratio.x,ratio.y); }
        case 1u: { scaled *= max(ratio.x,ratio.y); }
        case 2u: { scaled = area; }
        default: {}
    }
    let idx = (style.x >> 2u) & 15u;
    let anchor = vec2f(f32(idx % 3u),f32(idx / 3u))*0.5;
    let uv = (area*v - (area-scaled)*anchor) / scaled;
    let params = vec3f(f32(style.x >> 6u), f32(style.y)*0.01, f32(opacity)*0.01);
    return Out(vec4f(pos * screen.xy + vec2f(-1,1),0,1),uv,tint,params);
}

@fragment fn fragment(in: Out) -> @location(0) vec4f {
    let tiled = in.params.x > 0.0;
    let covered = tiled || all(in.uv >= vec2f(0)) && all(in.uv < vec2f(1));
    let pixel = textureSampleLevel(photo,linear_filter,select(in.uv,fract(in.uv),tiled),0.0);
    let weight = select(0.0,pixel.a,covered);
    var c = mix(in.bg,pixel.rgb,weight*min(in.params.y,1.0));
    let alpha = mix(in.params.z,clamp(in.params.y*in.params.z,in.params.z,1.0),weight);
    if screen.z > 0.0 {
        c = select(c/12.92,pow((c+0.055)/1.055,vec3f(2.4)),c>vec3f(0.04045));
    }
    return vec4f(c*alpha,alpha);
}
