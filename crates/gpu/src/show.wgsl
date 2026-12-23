// SPDX-License-Identifier: GPL-2.0-or-later

struct Place {
    // Where the picture goes in the window, in pixels.
    start: vec2<f32>,
    size: vec2<f32>,
}

@group(0) @binding(0) var<uniform> place: Place;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

// One triangle that covers the window.
@vertex
fn corners(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment
fn show(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let p = position.xy - place.start;
    if any(p < vec2(0.0)) || any(p >= place.size) {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    // When the picture shrinks, one window pixel covers several of its pixels.
    let covered = vec2<f32>(textureDimensions(picture)) / place.size;
    let taps = vec2<i32>(clamp(ceil(covered), vec2(1.0), vec2(8.0)));
    var sum = vec3(0.0);
    for (var y = 0; y < taps.y; y++) {
        for (var x = 0; x < taps.x; x++) {
            let inside = (vec2(f32(x), f32(y)) + 0.5) / vec2<f32>(taps) - 0.5;
            let at = (p + inside) / place.size;
            sum += textureSampleLevel(picture, smooth_sampler, at, 0.0).rgb;
        }
    }
    return vec4(sum / f32(taps.x * taps.y), 1.0);
}
