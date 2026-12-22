// Brother Pdfly patch: `sample_texture` for a software renderer, which samples textures very slowly.
// The picture of the sampler's filtering, except that mipmaps are not used and the half texel at the edge of a
// repeated texture is not mixed with the opposite edge.
fn sample_texture(in: VertexOutput) -> vec4<f32> {
    let wrap_mode = r_tex_flags[0] >> 1u;
    let repeated = fract(in.tex_coord);
    let mirrored = 1.0 - abs(1.0 - 2.0 * fract(in.tex_coord * 0.5));
    let coord = select(
        select(in.tex_coord, repeated, wrap_mode == WRAP_MODE_REPEAT),
        mirrored,
        wrap_mode == WRAP_MODE_MIRRORED_REPEAT,
    );

    let size = vec2<i32>(textureDimensions(r_tex_color, 0));
    let last = size - vec2<i32>(1, 1);
    let texel = coord * vec2<f32>(size) - 0.5;
    let whole = floor(texel);
    let part = texel - whole;
    // Nearest filtering takes the texel the position is in: one of the four, unmixed.
    let mixing = select(part, step(vec2<f32>(0.5), part), (r_tex_flags[0] & TEX_FLAG_NEAREST) != 0u);

    let low = clamp(vec2<i32>(whole), vec2<i32>(0, 0), last);
    let high = clamp(vec2<i32>(whole) + vec2<i32>(1, 1), vec2<i32>(0, 0), last);
    let top = mix(
        textureLoad(r_tex_color, low, 0),
        textureLoad(r_tex_color, vec2<i32>(high.x, low.y), 0),
        mixing.x,
    );
    let bottom = mix(
        textureLoad(r_tex_color, vec2<i32>(low.x, high.y), 0),
        textureLoad(r_tex_color, high, 0),
        mixing.x,
    );
    return mix(top, bottom, mixing.y);
}

/// Plain colour, for what reads only the font texture's white texel.
@fragment
fn fs_fill_gamma_framebuffer(in: VertexOutput) -> @location(0) vec4<f32> {
    if r_locals.dithering == 1 {
        return vec4<f32>(dither_interleaved(in.color.rgb, 256.0, in.position), in.color.a);
    }
    return in.color;
}
