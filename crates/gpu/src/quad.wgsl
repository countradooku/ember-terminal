struct Out {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) tint: vec3f,
    @location(2) @interpolate(flat) kind: u32,
}
@group(0) @binding(0) var<uniform> screen: vec4f;
@group(0) @binding(1) var atlas: texture_2d<f32>;

@vertex fn vertex(@builtin(vertex_index) n: u32, @location(0) rect: vec4i,
                  @location(1) src: vec4u, @location(2) rgb: u32, @location(3) kind: u32) -> Out {
    let v = vec2f(f32(n & 1u), f32(n >> 1u));
    var delta = v * vec2f(rect.zw);
    var uv = v * vec2f(src.zw);
    if kind > 3u {
        let left = f32((kind >> 2u) & 32767u);
        let right = f32(kind >> 17u);
        delta.x = select(left, f32(rect.z) - right, v.x > 0.0);
        uv.x = delta.x * f32(src.z) / f32(rect.z);
    }
    let px = vec2f(rect.xy) + delta;
    let tint = vec3f(vec3u(rgb >> 16u, rgb >> 8u, rgb) & vec3u(255u)) / 255.0;
    return Out(vec4f(px * screen.xy + vec2f(-1, 1), 0, 1), vec2f(src.xy) + uv, tint, kind & 3u);
}
@fragment fn fragment(in: Out) -> @location(0) vec4f {
    var c = vec4f(in.tint, 1);
    if in.kind != 0u {
        let sample = textureLoad(atlas, vec2i(in.uv), 0);
        c = select(vec4f(in.tint, sample.a), sample, in.kind == 2u);
        if in.kind == 3u {
            // Small overview text. Integrate four neighboring atlas texels.
            let p = vec2i(floor(in.uv - vec2f(0.5)));
            c.a = (textureLoad(atlas,p,0).a + textureLoad(atlas,p+vec2i(1,0),0).a
                   + textureLoad(atlas,p+vec2i(0,1),0).a + textureLoad(atlas,p+vec2i(1,1),0).a) * 0.25;
        }
    }
    if screen.z > 0.0 {
        c = vec4f(select(c.rgb/12.92, pow((c.rgb+0.055)/1.055,vec3f(2.4)),c.rgb>vec3f(0.04045)), c.a);
    }
    return c;
}
