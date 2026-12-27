//! # Graphics memory
//!
//! Puts buffers and pictures on the graphics card, and makes the noise that fire,
//! clouds and ground are drawn with.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/card.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `store` | fn | a buffer holding bytes |
//! | `sampler` | fn | a way of reading pictures |
//! | `texture` | fn | a picture to draw into |
//! | `picture` | fn | a picture with its smaller copies |
//! | `noise` | fn | noise that repeats without a seam |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use wgpu::{TextureFormat as Format, TextureUsages as Usage};

/// Points along the side of the noise.
const NOISE: u32 = 64;

/// A buffer holding `data`.
pub(crate) fn store(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    data: &[u8],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: data.len() as u64,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, data);
    buffer
}

/// A way of reading pictures; `compare` for shadows.
pub(crate) fn sampler(
    device: &wgpu::Device,
    edge: wgpu::AddressMode,
    sharp: u16,
    compare: bool,
) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        address_mode_u: edge,
        address_mode_v: edge,
        address_mode_w: edge,
        anisotropy_clamp: sharp,
        compare: compare.then_some(wgpu::CompareFunction::LessEqual),
        ..Default::default()
    })
}

/// A picture to draw into.
pub(crate) fn texture(
    device: &wgpu::Device,
    [width, height]: [u32; 2],
    samples: u32,
    format: Format,
    usage: Usage,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: usage | Usage::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// A picture of the model with its smaller copies, so that a distant vehicle
/// neither shimmers nor costs more.
pub(crate) fn picture<P>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    map: &image::ImageBuffer<P, Vec<u8>>,
    format: Format,
) -> wgpu::TextureView
where
    P: image::Pixel<Subpixel = u8> + 'static,
{
    let levels = map.width().min(map.height()).max(1).ilog2() + 1;
    let size = |m: &image::ImageBuffer<P, Vec<u8>>| wgpu::Extent3d {
        width: m.width(),
        height: m.height(),
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: size(map),
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: Usage::TEXTURE_BINDING | Usage::COPY_DST,
        view_formats: &[],
    });
    let mut level = std::borrow::Cow::Borrowed(map);
    for mip_level in 0..levels {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                mip_level,
                ..texture.as_image_copy()
            },
            &level,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(level.width() * u32::from(P::CHANNEL_COUNT)),
                rows_per_image: None,
            },
            size(&level),
        );
        let (width, height) = ((level.width() / 2).max(1), (level.height() / 2).max(1));
        level = std::borrow::Cow::Owned(image::imageops::thumbnail(&*level, width, height));
    }
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Noise that repeats without a seam: soft clumps in red, finer ones in green.
pub(crate) fn noise(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: NOISE,
        height: NOISE,
        depth_or_array_layers: NOISE,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: Format::Rg8Unorm,
        usage: Usage::TEXTURE_BINDING | Usage::COPY_DST,
        view_formats: &[],
    });
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(NOISE * 2),
        rows_per_image: Some(NOISE),
    };
    let mut points = Vec::with_capacity((NOISE * NOISE * NOISE * 2) as usize);
    for i in 0..NOISE * NOISE * NOISE {
        let at = [i % NOISE, i / NOISE % NOISE, i / NOISE / NOISE];
        for first in [4, 7] {
            points.push(clumps(at, first));
        }
    }
    queue.write_texture(texture.as_image_copy(), &points, layout, size);
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// The noise at a point: three sizes of clumps, the largest `first` to a side.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn clumps(at: [u32; 3], first: u32) -> u8 {
    let (mut sum, mut all) = (0.0, 0.0);
    for octave in 0..3 {
        let part = [1.0, 0.55, 0.3025][octave as usize];
        sum += part * lattice(at, first << octave, 7 * first + octave);
        all += part;
    }
    (((sum / all - 0.5) * 1.7 + 0.5).clamp(0.0, 1.0) * 255.0) as u8
}

/// Random values on a lattice of `cells` to a side, smooth between them.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn lattice(at: [u32; 3], cells: u32, seed: u32) -> f32 {
    let random = |x: u32, y: u32, z: u32| {
        let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
        h = (h ^ z.wrapping_mul(0xC2B2_AE3D) ^ seed).wrapping_mul(0x27D4_EB2F);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        ((h ^ (h >> 13)) & 0xFFFF) as f32 / 65_535.0
    };
    let place = at.map(|v| (v * cells) as f32 / NOISE as f32);
    let cell = place.map(|v| v as u32);
    let smooth = place.map(|v| v.fract() * v.fract() * (3.0 - 2.0 * v.fract()));
    (0..8_u32)
        .map(|corner| {
            let step = [corner & 1, corner >> 1 & 1, corner >> 2];
            let weight: f32 = smooth
                .iter()
                .zip(step)
                .map(|(t, s)| if s == 1 { *t } else { 1.0 - t })
                .product();
            let [x, y, z] = std::array::from_fn(|k| (cell[k] + step[k]) % cells);
            weight * random(x, y, z)
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_noise_repeats_without_a_seam_and_fills_its_range() {
        let all: Vec<u8> = (0..NOISE).map(|x| clumps([x, 9, 30], 4)).collect();
        let step = |a: u8, b: u8| i32::from(a).abs_diff(i32::from(b));
        let largest = all.windows(2).map(|p| step(p[0], p[1])).max().unwrap();
        assert!(step(all[63], all[0]) <= largest + 8);
        assert!(all.iter().max() > all.iter().min());
    }
}
