//! # Graphics device
//!
//! Opens the graphics device, keeps what it says is wrong, and reads finished
//! pictures back from it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/device.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Picture`] | struct | the size and the pixels |
//! | `Card` | struct | the device, its queue and its name; `open`, `check`, `checked`, `is_lost` |
//! | `Sheet` | struct | the picture drawn into last, and where it is read back; `copy`, `read` |
//!
//! ## Design
//!
//! On Windows only Direct3D 12 is used: Vulkan with several graphics cards
//! crashed inside the driver when this was tried.
//!
//! What the graphics library reports as wrong is kept and returned as the
//! reason there is no picture; without that it would end the thread in silence.
//! It is reported on the thread whose call was wrong, and kept for that thread:
//! of the views that share a device, the one that is refused hears of it.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::programs::OUT;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use wgpu::TextureUsages as Usage;

/// Fewest and most points along a picture's side.
const SIDE: (u32, u32) = (16, 4_096);

/// A finished picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Points across and down.
    pub size: [u32; 2],
    /// Red, green, blue and alpha of every point, the top row first.
    pub pixels: Vec<u8>,
}

thread_local! {
    /// The first thing a graphics device said was wrong with what this thread
    /// asked of it, since the last check.
    static TROUBLE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The fastest graphics device of the computer. A clone is the same device.
#[derive(Clone)]
pub(crate) struct Card {
    /// The device.
    pub(crate) device: wgpu::Device,
    /// Where its work is sent.
    pub(crate) queue: wgpu::Queue,
    /// What it is.
    pub(crate) info: wgpu::AdapterInfo,
    /// Whether it is gone for good.
    lost: Arc<AtomicBool>,
}

impl Card {
    /// Opens it.
    pub(crate) fn open() -> Result<Self, String> {
        let backends = if cfg!(windows) {
            wgpu::Backends::DX12
        } else {
            wgpu::Backends::PRIMARY
        };
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|_| "this computer has no graphics device Octant can draw with".to_owned())?;
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|error| format!("{} cannot be used: {error}", info.name))?;
        device.on_uncaptured_error(Arc::new(|error: wgpu::Error| {
            TROUBLE.with_borrow_mut(|said| {
                said.get_or_insert_with(|| error.to_string());
            });
        }));
        let lost = Arc::new(AtomicBool::new(false));
        let gone = Arc::clone(&lost);
        device.set_device_lost_callback(move |_, _| gone.store(true, Ordering::Relaxed));
        Ok(Self {
            device,
            queue,
            info,
            lost,
        })
    }

    /// Whether the device is gone, as when its driver was renewed.
    pub(crate) fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    /// Fails with what the graphics library said was wrong with what this
    /// thread asked for, if it did.
    pub(crate) fn check(&self) -> Result<(), String> {
        TROUBLE.take().map_or(Ok(()), |said| {
            Err(format!("{} cannot draw this: {said}", self.info.name))
        })
    }

    /// Returns what `work` makes on the device, or what was wrong with it.
    pub(crate) fn checked<T>(&self, work: impl FnOnce() -> T) -> Result<T, String> {
        let made = work();
        self.check()?;
        Ok(made)
    }
}

/// The picture drawn into last, and where it is read back.
pub(crate) struct Sheet {
    /// Its size.
    size: wgpu::Extent3d,
    /// The picture.
    out: wgpu::Texture,
    /// Where it is read from.
    read: wgpu::Buffer,
    /// Bytes from one row to the next there.
    stride: u32,
}

impl Sheet {
    /// The size nearest to `size` that a picture may have.
    pub(crate) fn allowed(size: [u32; 2]) -> [u32; 2] {
        size.map(|side| side.clamp(SIDE.0, SIDE.1))
    }

    /// Makes one of an [`Sheet::allowed`] size.
    pub(crate) fn new(device: &wgpu::Device, [width, height]: [u32; 2]) -> Self {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let out = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("finished picture"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OUT,
            usage: Usage::RENDER_ATTACHMENT | Usage::COPY_SRC,
            view_formats: &[],
        });
        let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read back"),
            size: u64::from(stride) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            size,
            out,
            read,
            stride,
        }
    }

    /// Whether it is of this size.
    pub(crate) fn is_of(&self, [width, height]: [u32; 2]) -> bool {
        self.size.width == width && self.size.height == height
    }

    /// The picture, to draw into.
    pub(crate) fn view(&self) -> wgpu::TextureView {
        self.out
            .create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// Asks for the finished picture to be copied where it can be read.
    pub(crate) fn copy(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.copy_texture_to_buffer(
            self.out.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.stride),
                    rows_per_image: None,
                },
            },
            self.size,
        );
    }

    /// Waits for the work `sent` to `card`, and for no other's, and returns
    /// the picture.
    ///
    /// # Errors
    ///
    /// When the device was lost or refused the work.
    pub(crate) fn read(&self, card: &Card, sent: wgpu::SubmissionIndex) -> Result<Picture, String> {
        card.check()?;
        let name = &card.info.name;
        let (done, answer) = std::sync::mpsc::channel();
        self.read
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = done.send(result);
            });
        card.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(sent),
                timeout: None,
            })
            .map_err(|error| format!("{name} stopped answering: {error}"))?;
        // Another view's thread may be the one that hears of it.
        answer
            .recv()
            .map_err(|error| error.to_string())
            .and_then(|result| result.map_err(|error| error.to_string()))
            .map_err(|error| format!("{name} gave no picture: {error}"))?;
        let size = [self.size.width, self.size.height];
        let row = size[0] as usize * 4;
        let mut pixels = Vec::with_capacity(row * size[1] as usize);
        {
            let mapped = self
                .read
                .slice(..)
                .get_mapped_range()
                .map_err(|error| error.to_string())?;
            for line in mapped.chunks(self.stride as usize) {
                pixels.extend_from_slice(&line[..row]);
            }
        }
        self.read.unmap();
        Ok(Picture { size, pixels })
    }
}
