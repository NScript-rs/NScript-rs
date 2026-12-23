// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (AnimationInfo.cpp, ONScripter_image.cpp, ONScripter_effect.cpp),
// Copyright (c) 2001-2023 Ogapee. All rights reserved.

// Every entry point gives the same pixels as its counterpart in `nscript-render`, which
// explains the formulas.

struct Op {
    // The part of the canvas to change: x, y, width, height.
    area: vec4<i32>,
    // Where the source starts for the first pixel of the area.
    source_start: vec2<i32>,
    // Pixels from one row to the next, in the canvas and in the source.
    stride: i32,
    source_stride: i32,
    // The meaning of these depends on the entry point.
    color: u32,
    mode: u32,
    weight: u32,
    cell_start: i32,
    inverse: vec4<i32>,
    center: vec2<i32>,
    cell: vec2<i32>,
}

@group(0) @binding(0) var<uniform> op: Op;
@group(0) @binding(1) var<storage, read_write> canvas: array<u32>;
@group(0) @binding(2) var<storage, read> source: array<u32>;
@group(0) @binding(3) var<storage, read> second: array<u32>;
@group(0) @binding(4) var<storage, read> mask: array<u32>;
@group(0) @binding(5) var<storage, read> rows: array<vec2<i32>>;

const RB = 0x00ff00ffu;
const G = 0x0000ff00u;
const OPAQUE = 0xff000000u;

const NORMAL = 0u;
const ADD = 1u;
const SUBTRACT = 2u;
const PREMULTIPLIED = 3u;

const INVERT = 0u;
const MONOCHROME = 1u;

const EVEN = 0u;
const MASK_SHARP = 2u;

fn outside(id: vec3<u32>) -> bool {
    return i32(id.x) >= op.area.z || i32(id.y) >= op.area.w;
}

// Index of a pixel of the area in the canvas.
fn at(id: vec3<u32>) -> i32 {
    return (op.area.y + i32(id.y)) * op.stride + op.area.x + i32(id.x);
}

fn source_at(id: vec3<u32>) -> i32 {
    let p = op.source_start + vec2<i32>(id.xy);
    return p.y * op.source_stride + p.x;
}

fn mix_part(d: u32, s: u32, weight: u32, channels: u32) -> u32 {
    let base = d & channels;
    return (base + ((((s & channels) - base) * weight) >> 8u)) & channels;
}

fn mix_pixels(d: u32, s: u32, weight: u32) -> u32 {
    return mix_part(d, s, weight, RB) | mix_part(d, s, weight, G) | OPAQUE;
}

fn saturate_pixel(red_blue: u32, green: u32) -> u32 {
    var rb = red_blue;
    var g = green;
    if (rb & 0xff000000u) != 0u { rb |= 0x00ff0000u; }
    if (rb & 0x0000ff00u) != 0u { rb |= 0x000000ffu; }
    if (g & 0x00ff0000u) != 0u { g = G; }
    return (rb & RB) | (g & G) | OPAQUE;
}

fn blend(d: u32, s: u32) -> u32 {
    let alpha = s >> 24u;
    if op.mode == PREMULTIPLIED {
        let keep = (alpha ^ 0xffu) + 1u;
        let rb = ((((d & RB) * keep) >> 8u) & RB) + (s & RB);
        let g = ((((d & G) * keep) >> 8u) & G) + (s & G);
        return saturate_pixel(rb, g);
    }
    let weight = ((alpha * op.weight) >> 8u) + 1u;
    let source_rb = (((s & RB) * weight) >> 8u) & RB;
    let source_g = ((s & G) * weight) >> 8u;
    switch op.mode {
        case ADD: {
            return saturate_pixel((d & RB) + source_rb, (d & G) + source_g);
        }
        case SUBTRACT: {
            var rb = (d & RB) - source_rb;
            var g = (d & G) - source_g;
            if (rb & 0xff000000u) != 0u { rb &= ~0x00ff0000u; }
            if (rb & 0x0000ff00u) != 0u { rb &= ~0x000000ffu; }
            if (g & 0x00ff0000u) != 0u { g = 0u; }
            return (rb & RB) | (g & G) | OPAQUE;
        }
        default: {
            if alpha == 255u && op.weight == 256u { return s; }
            if alpha == 0u { return d; }
            return mix_pixels(d, s, weight);
        }
    }
}

@compute @workgroup_size(8, 8)
fn fill(@builtin(global_invocation_id) id: vec3<u32>) {
    if outside(id) { return; }
    canvas[at(id)] = op.color;
}

@compute @workgroup_size(8, 8)
fn copy(@builtin(global_invocation_id) id: vec3<u32>) {
    if outside(id) { return; }
    canvas[at(id)] = source[source_at(id)];
}

@compute @workgroup_size(8, 8)
fn sprite(@builtin(global_invocation_id) id: vec3<u32>) {
    if outside(id) { return; }
    let i = at(id);
    canvas[i] = blend(canvas[i], source[source_at(id)]);
}

@compute @workgroup_size(8, 8)
fn affine_sprite(@builtin(global_invocation_id) id: vec3<u32>) {
    if outside(id) { return; }
    let p = op.area.xy + vec2<i32>(id.xy);
    let row = rows[id.y];
    if p.x < row.x || p.x >= row.y { return; }
    let d = p - op.center;
    let across = ((op.inverse.xz * d.x) >> vec2(9u)) + ((op.inverse.yw * d.y) >> vec2(9u));
    let spot = (across + op.cell) >> vec2(1u);
    if any(spot < vec2(0)) || any(spot >= op.cell) { return; }
    let i = at(id);
    let s = source[spot.y * op.source_stride + spot.x + op.cell_start];
    canvas[i] = blend(canvas[i], s);
}

@compute @workgroup_size(8, 8)
fn color_filter(@builtin(global_invocation_id) id: vec3<u32>) {
    if outside(id) { return; }
    let i = at(id);
    let p = canvas[i];
    if op.mode == INVERT {
        canvas[i] = p ^ 0x00ffffffu;
        return;
    }
    let shifts = vec3(16u, 8u, 0u);
    let color = (vec3(op.color) >> shifts) & vec3(0xffu);
    var rgb = (vec3(p) >> shifts) & vec3(0xffu);
    if op.mode == MONOCHROME {
        rgb = (color * (dot(rgb, vec3(77u, 151u, 28u)) >> 8u)) >> vec3(8u);
    } else {
        rgb = (rgb * (color + 1u)) >> vec3(8u);
    }
    canvas[i] = OPAQUE | (rgb.x << 16u) | (rgb.y << 8u) | rgb.z;
}

// `source` and `second` are canvases as large as this one. `cell` is the size of the mask.
@compute @workgroup_size(8, 8)
fn mix_pictures(@builtin(global_invocation_id) id: vec3<u32>) {
    if outside(id) { return; }
    let i = at(id);
    var alpha = op.weight;
    if op.mode != EVEN {
        let p = (op.area.xy + vec2<i32>(id.xy)) % op.cell;
        let level = mask[p.y * op.cell.x + p.x] & 0xffu;
        alpha = min(max(op.weight, level) - level, 255u);
        if op.mode == MASK_SHARP && alpha > 0u { alpha = 255u; }
    }
    canvas[i] = mix_pixels(source[i], second[i], alpha + 1u);
}

// `source` is a canvas as large as this one, and `weight` the size of a block.
@compute @workgroup_size(8, 8)
fn mosaic(@builtin(global_invocation_id) id: vec3<u32>) {
    if outside(id) { return; }
    let block = i32(op.weight);
    let x = i32(id.x) / block * block;
    let up = (op.area.w - 1 - i32(id.y)) / block * block;
    canvas[at(id)] = source[(op.area.w - 1 - up) * op.stride + x];
}
