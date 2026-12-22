// The remote picture, from brightness and colour to red, green and blue, and
// the overlay above it.

struct Look {
    // Left, top, width and height of the picture, from -1 to 1.
    at: vec4<f32>,
    // Picture pixels for each window pixel, as a part of the picture.
    step: vec2<f32>,
    // 1 when colour comes in two planes.
    split: f32,
    unused: f32,
}

@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var smooth_: sampler;
@group(0) @binding(2) var luma: texture_2d<f32>;
@group(0) @binding(3) var chroma: texture_2d<f32>;
@group(0) @binding(4) var chroma_v: texture_2d<f32>;

struct Corner {
    @builtin(position) place: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn picture_corner(@builtin(vertex_index) n: u32) -> Corner {
    let uv = vec2<f32>(f32(n & 1u), f32(n >> 1u));
    var out: Corner;
    out.uv = uv;
    out.place = vec4<f32>(look.at.x + uv.x * look.at.z, look.at.y - uv.y * look.at.w, 0.0, 1.0);
    return out;
}

// Four samples inside one window pixel keep small text readable when a large
// screen is shown in a small window.
fn brightness(uv: vec2<f32>) -> f32 {
    let d = look.step * 0.25;
    return (textureSampleLevel(luma, smooth_, uv + vec2<f32>(-d.x, -d.y), 0.0).r
        + textureSampleLevel(luma, smooth_, uv + vec2<f32>(d.x, -d.y), 0.0).r
        + textureSampleLevel(luma, smooth_, uv + vec2<f32>(-d.x, d.y), 0.0).r
        + textureSampleLevel(luma, smooth_, uv + vec2<f32>(d.x, d.y), 0.0).r) * 0.25;
}

// BT.709, limited range.
@fragment
fn picture(in: Corner) -> @location(0) vec4<f32> {
    let y = (brightness(in.uv) - 16.0 / 255.0) * (255.0 / 219.0);
    var c = textureSampleLevel(chroma, smooth_, in.uv, 0.0).rg;
    if look.split > 0.5 {
        c.y = textureSampleLevel(chroma_v, smooth_, in.uv, 0.0).r;
    }
    c = (c - 128.0 / 255.0) * (255.0 / 224.0);
    return vec4<f32>(
        y + 1.5748 * c.y,
        y - 0.1873 * c.x - 0.4681 * c.y,
        y + 1.8556 * c.x,
        1.0,
    );
}

@group(0) @binding(0) var layer: texture_2d<f32>;

@vertex
fn layer_corner(@builtin(vertex_index) n: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(n & 1u) * 2.0 - 1.0, 1.0 - f32(n >> 1u) * 2.0, 0.0, 1.0);
}

// The overlay is exactly as large as the window.
@fragment
fn overlay(@builtin(position) place: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(layer, vec2<i32>(place.xy), 0);
}
