//! A screen's red, green and blue to NV12, without scaling. FFmpeg's scaler
//! does this too, but takes several times as long, and it is the largest part
//! of the work when a graphics card encodes from main memory.

use farhand_platform::{CpuPixels, Error, PixelFormat, Result};
use ffmpeg_sys_next::AVPixelFormat;

use crate::ff::AvFrame;
use crate::scale::end_of;

/// Starting a thread costs less than converting this many rows.
const LEAST_ROWS: usize = 180;
const MOST_THREADS: usize = 4;

/// BT.709, limited range, in 256ths. White is 219 above black, and the colour
/// rows each add up to nothing, so that grey stays grey.
const Y: [u16; 3] = [47, 157, 16];
const CB: [i16; 3] = [-26, -86, 112];
const CR: [i16; 3] = [112, -102, -10];

/// `to` is an NV12 frame of the same even size that nobody else holds.
pub(crate) fn to_nv12(from: &CpuPixels, width: u32, height: u32, to: &mut AvFrame) -> Result<()> {
    let convert: Pair = match (from.format, fast()) {
        (PixelFormat::Bgrx, false) => two_rows::<2, 0>,
        (PixelFormat::Rgbx, false) => two_rows::<0, 2>,
        #[cfg(target_arch = "x86_64")]
        // SAFETY: `fast` saw that this processor has AVX2.
        (PixelFormat::Bgrx, true) => |a, b, c, d, e| unsafe { avx2::<2, 0>(a, b, c, d, e) },
        #[cfg(target_arch = "x86_64")]
        // SAFETY: as above.
        (PixelFormat::Rgbx, true) => |a, b, c, d, e| unsafe { avx2::<0, 2>(a, b, c, d, e) },
        _ => {
            return Err(Error::Failed(
                "the picture isn't red, green and blue".into(),
            ));
        }
    };
    let raw = to.get_mut();
    let fits = raw.format == AVPixelFormat::AV_PIX_FMT_NV12 as i32
        && (raw.width, raw.height) == (width as i32, height as i32)
        && width.is_multiple_of(2)
        && height.is_multiple_of(2);
    if !fits {
        return Err(Error::Failed("a picture has another size now".into()));
    }
    end_of(from, width, height)?;
    let (width, height) = (width as usize, height as usize);
    let (plane, bytes) = (from.planes[0], (*from.bytes).as_ref());
    let (light_row, colour_row) = (raw.linesize[0] as usize, raw.linesize[1] as usize);
    // SAFETY: a frame from the pool holds `linesize` times its rows in each
    // plane, all initialized. The planes don't overlap, and `to` is the only
    // handle on them.
    let (light, colour) = unsafe {
        (
            std::slice::from_raw_parts_mut(raw.data[0], light_row * height),
            std::slice::from_raw_parts_mut(raw.data[1], colour_row * height / 2),
        )
    };

    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let threads = threads.min(MOST_THREADS).min(height / LEAST_ROWS).max(1);
    let pairs = (height / 2).div_ceil(threads);
    let last = (height / 2).div_ceil(pairs) - 1;
    let strips = light
        .chunks_mut(light_row * 2 * pairs)
        .zip(colour.chunks_mut(colour_row * pairs))
        .enumerate();
    std::thread::scope(|scope| {
        for (strip, (light, colour)) in strips {
            let mut work = move || {
                let rows = light.chunks_exact_mut(light_row * 2);
                for (i, (light, colour)) in
                    rows.zip(colour.chunks_exact_mut(colour_row)).enumerate()
                {
                    let row = |n: usize| {
                        let start = plane.offset + (2 * (strip * pairs + i) + n) * plane.stride;
                        &bytes[start..start + width * 4]
                    };
                    let (first, second) = light.split_at_mut(light_row);
                    convert(
                        row(0),
                        row(1),
                        &mut first[..width],
                        &mut second[..width],
                        &mut colour[..width],
                    );
                }
            };
            // The last strip is this thread's own.
            if strip == last {
                work();
            } else {
                scope.spawn(work);
            }
        }
    });
    Ok(())
}

type Pair = fn(&[u8], &[u8], &mut [u8], &mut [u8], &mut [u8]);

fn fast() -> bool {
    #[cfg(target_arch = "x86_64")]
    return std::arch::is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    false
}

/// The same code; the compiler makes twice as wide steps of it.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn avx2<const R: usize, const B: usize>(
    first: &[u8],
    second: &[u8],
    light_first: &mut [u8],
    light_second: &mut [u8],
    colour: &mut [u8],
) {
    two_rows::<R, B>(first, second, light_first, light_second, colour);
}

/// `R` and `B` say where in a pixel red and blue are.
#[inline(always)]
fn two_rows<const R: usize, const B: usize>(
    first: &[u8],
    second: &[u8],
    light_first: &mut [u8],
    light_second: &mut [u8],
    colour: &mut [u8],
) {
    for (row, light) in [(first, light_first), (second, light_second)] {
        for (out, pixel) in light.iter_mut().zip(row.as_chunks::<4>().0) {
            let [r, g, b] = [pixel[R], pixel[1], pixel[B]].map(u16::from);
            *out = ((Y[0] * r + Y[1] * g + Y[2] * b + 128) >> 8) as u8 + 16;
        }
    }
    let (first, second) = (first.as_chunks::<8>().0, second.as_chunks::<8>().0);
    let colour = colour.as_chunks_mut::<2>().0;
    for ((out, a), b) in colour.iter_mut().zip(first).zip(second) {
        // Four pixels share one colour. Red and blue are added up in one
        // number, a half each, which goes twice as fast as each by itself.
        let pixels = [
            u32::from_le_bytes([a[0], a[1], a[2], a[3]]),
            u32::from_le_bytes([a[4], a[5], a[6], a[7]]),
            u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
        ];
        let outer = pixels.iter().fold(0, |sum, p| sum + (p & 0xFF_00_FF));
        let green = pixels.iter().fold(0, |sum, p| sum + (p >> 8 & 0xFF));
        let mean = |sum: u32| ((sum + 2) >> 2) as i32;
        let (low, high) = (mean(outer & 0xFFFF), mean(outer >> 16));
        let (r, b) = if R == 0 { (low, high) } else { (high, low) };
        let part = |by: [i16; 3]| {
            let [x, y, z] = by.map(i32::from);
            (((x * r + y * mean(green) + z * b + 128) >> 8) + 128) as u8
        };
        *out = [part(CB), part(CR)];
    }
}
