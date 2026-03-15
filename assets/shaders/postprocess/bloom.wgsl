// Bloom post-processing shader
//
// Three entry points:
//   1. bloom_extract   – bright-pass filter (extract pixels above threshold)
//   2. bloom_downsample – dual-Kawase downsample (progressive blur)
//   3. bloom_upsample   – upsample + additive blend

// ── Shared uniforms ──────────────────────────────────────────────────────

struct BloomParams {
    threshold: f32,
    intensity: f32,
    texel_size: vec2<f32>,  // 1.0 / current mip resolution
};

@group(0) @binding(0) var<uniform> params: BloomParams;
@group(0) @binding(1) var src_texture: texture_2d<f32>;
@group(0) @binding(2) var src_sampler: sampler;
@group(0) @binding(3) var dst_texture: texture_storage_2d<rgba16float, write>;

// ── Luminance helper ─────────────────────────────────────────────────────

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// ── 1. Bright-pass extraction ────────────────────────────────────────────

@compute @workgroup_size(8, 8, 1)
fn bloom_extract(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(src_texture);
    let pixel = vec2<i32>(i32(gid.x), i32(gid.y));
    if (pixel.x >= i32(dims.x) || pixel.y >= i32(dims.y)) {
        return;
    }

    let uv = (vec2<f32>(pixel) + 0.5) / vec2<f32>(dims);
    let color = textureSampleLevel(src_texture, src_sampler, uv, 0.0).rgb;

    // Soft knee: smoothly ramp contribution around the threshold.
    let brightness = luminance(color);
    let knee = params.threshold * 0.5;
    let soft = clamp(brightness - params.threshold + knee, 0.0, 2.0 * knee);
    let contribution = max(soft * soft / (4.0 * knee + 0.00001), 0.0);
    let weight = max(contribution, brightness - params.threshold) / max(brightness, 0.00001);

    let result = color * clamp(weight, 0.0, 1.0);
    textureStore(dst_texture, pixel, vec4<f32>(result, 1.0));
}

// ── 2. Dual-Kawase Downsample ────────────────────────────────────────────
//
// Samples the source at 5 locations in a cross pattern to produce a 2x
// smaller mip with a smooth blur kernel.

@compute @workgroup_size(8, 8, 1)
fn bloom_downsample(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(src_texture);
    let pixel = vec2<i32>(i32(gid.x), i32(gid.y));
    if (pixel.x >= i32(dims.x / 2u) || pixel.y >= i32(dims.y / 2u)) {
        return;
    }

    let uv = (vec2<f32>(pixel) * 2.0 + 1.0) / vec2<f32>(dims);
    let ht = params.texel_size * 0.5;

    // 5-tap Kawase filter
    var sum = textureSampleLevel(src_texture, src_sampler, uv, 0.0).rgb * 4.0;
    sum += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>(-ht.x, -ht.y), 0.0).rgb;
    sum += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>( ht.x, -ht.y), 0.0).rgb;
    sum += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>(-ht.x,  ht.y), 0.0).rgb;
    sum += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>( ht.x,  ht.y), 0.0).rgb;
    sum /= 8.0;

    textureStore(dst_texture, pixel, vec4<f32>(sum, 1.0));
}

// ── 3. Upsample + composite ─────────────────────────────────────────────
//
// 9-tap tent filter upsampled from the smaller mip, then blended with the
// next-larger mip at `intensity` strength.

// For the upsample pass we also need the destination (larger mip) to blend.
@group(0) @binding(4) var blend_texture: texture_2d<f32>;

@compute @workgroup_size(8, 8, 1)
fn bloom_upsample(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(blend_texture);
    let pixel = vec2<i32>(i32(gid.x), i32(gid.y));
    if (pixel.x >= i32(dims.x) || pixel.y >= i32(dims.y)) {
        return;
    }

    let uv = (vec2<f32>(pixel) + 0.5) / vec2<f32>(dims);
    let t = params.texel_size;

    // 9-tap tent filter on the smaller (source) mip.
    var bloom = vec3<f32>(0.0);
    bloom += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>(-t.x, -t.y), 0.0).rgb * 1.0;
    bloom += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>( 0.0, -t.y), 0.0).rgb * 2.0;
    bloom += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>( t.x, -t.y), 0.0).rgb * 1.0;
    bloom += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>(-t.x,  0.0), 0.0).rgb * 2.0;
    bloom += textureSampleLevel(src_texture, src_sampler, uv,                          0.0).rgb * 4.0;
    bloom += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>( t.x,  0.0), 0.0).rgb * 2.0;
    bloom += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>(-t.x,  t.y), 0.0).rgb * 1.0;
    bloom += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>( 0.0,  t.y), 0.0).rgb * 2.0;
    bloom += textureSampleLevel(src_texture, src_sampler, uv + vec2<f32>( t.x,  t.y), 0.0).rgb * 1.0;
    bloom /= 16.0;

    // Blend with the larger mip.
    let existing = textureSampleLevel(blend_texture, src_sampler, uv, 0.0).rgb;
    let result = existing + bloom * params.intensity;

    textureStore(dst_texture, pixel, vec4<f32>(result, 1.0));
}
