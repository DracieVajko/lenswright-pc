//! Changing a part of a picture: what is outside the mask stays as it was.

use std::io::Cursor;

use image::imageops::{overlay, resize, FilterType};
use image::{ImageFormat, ImageReader, Rgba, RgbaImage};

use crate::ApiError;

/// The same limits as on Android.
const MAX_SIDE: u32 = 2048;
const MAX_PIXELS: u64 = 4_000_000;

pub fn open(bytes: &[u8], label: &str) -> Result<RgbaImage, ApiError> {
    // The reader refuses pictures that would need more than 512 MB.
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| ApiError::BadRequest(format!("The {label} cannot be read: {e}")))?
        .decode()
        .map(|picture| picture.to_rgba8())
        .map_err(|e| ApiError::BadRequest(format!("The {label} cannot be read: {e}")))
}

pub fn png(picture: &RgbaImage) -> Result<Vec<u8>, ApiError> {
    let mut bytes = Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, ImageFormat::Png)
        .map_err(|e| ApiError::Internal(format!("The picture cannot be saved: {e}")))?;
    Ok(bytes.into_inner())
}

pub fn scaled(picture: &RgbaImage, (width, height): (u32, u32)) -> RgbaImage {
    if picture.dimensions() == (width, height) {
        return picture.clone();
    }
    resize(picture, width, height, FilterType::Triangle)
}

/// How much of a pixel changes: white all of it, black or clear nothing.
fn weight(mask: &Rgba<u8>) -> f32 {
    let [r, g, b, a] = mask.0.map(f32::from);
    (a / 255.0) * (r * 0.299 + g * 0.587 + b * 0.114) / 255.0
}

fn blend(base: &Rgba<u8>, over: [u8; 3], weight: f32) -> Rgba<u8> {
    let mix = |at: usize| {
        (f32::from(base.0[at]) * (1.0 - weight) + f32::from(over[at]) * weight).round() as u8
    };
    Rgba([mix(0), mix(1), mix(2), base.0[3]])
}

/// Put the painted part into the original.
pub fn paste(original: &RgbaImage, painted: &RgbaImage, mask: &RgbaImage) -> RgbaImage {
    let size = original.dimensions();
    let (painted, mask) = (scaled(painted, size), scaled(mask, size));
    RgbaImage::from_fn(size.0, size.1, |x, y| {
        let [r, g, b, _] = painted.get_pixel(x, y).0;
        blend(
            original.get_pixel(x, y),
            [r, g, b],
            weight(mask.get_pixel(x, y)),
        )
    })
}

/// "#0066FF" or "0066FF".
pub fn colour(text: &str) -> Result<[u8; 3], ApiError> {
    let digits = text.trim().trim_start_matches('#');
    u32::from_str_radix(digits, 16)
        .ok()
        .filter(|_| digits.len() == 6 && !digits.starts_with('+'))
        .map(|value| [(value >> 16) as u8, (value >> 8) as u8, value as u8])
        .ok_or_else(|| {
            ApiError::BadRequest(format!("bad color '{text}', expected for example #0066FF"))
        })
}

fn to_hsv([r, g, b]: [u8; 3]) -> (f32, f32, f32) {
    let [r, g, b] = [r, g, b].map(|part| f32::from(part) / 255.0);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let range = high - low;
    let hue = if range == 0.0 {
        0.0
    } else if high == r {
        ((g - b) / range).rem_euclid(6.0)
    } else if high == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    let saturation = if high == 0.0 { 0.0 } else { range / high };
    (hue * 60.0, saturation, high)
}

fn from_hsv(hue: f32, saturation: f32, value: f32) -> [u8; 3] {
    let part = |n: f32| {
        let k = (n + hue / 60.0) % 6.0;
        let part = value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0);
        (part * 255.0).round() as u8
    };
    [part(5.0), part(3.0), part(1.0)]
}

/// Another colour with the light and shadow kept; needs no model.
pub fn recolour(original: &RgbaImage, mask: &RgbaImage, target: [u8; 3]) -> RgbaImage {
    let (hue, saturation, _) = to_hsv(target);
    let saturation = saturation.clamp(0.35, 1.0);
    let mask = scaled(mask, original.dimensions());
    RgbaImage::from_fn(original.width(), original.height(), |x, y| {
        let pixel = original.get_pixel(x, y);
        let [r, g, b, _] = pixel.0;
        let (_, _, value) = to_hsv([r, g, b]);
        blend(
            pixel,
            from_hsv(hue, saturation, value),
            weight(mask.get_pixel(x, y)),
        )
    })
}

/// Pixels added on each side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}

impl Edges {
    /// A side without its own size gets `margin`, a share of the shorter side.
    pub fn with_margin(mut self, margin: f64, (width, height): (u32, u32)) -> Self {
        let size = (f64::from(width.min(height)) * margin.clamp(0.0, 4.0)) as u32;
        for side in [
            &mut self.left,
            &mut self.right,
            &mut self.top,
            &mut self.bottom,
        ] {
            if *side == 0 {
                *side = size;
            }
        }
        self
    }
}

/// The picture on a larger canvas, and the mask of what has to be painted.
pub fn extended(picture: &RgbaImage, edges: Edges) -> Result<(RgbaImage, RgbaImage), ApiError> {
    let side = |a: u32, b: u32, c: u32| u64::from(a) + u64::from(b) + u64::from(c);
    let width = side(picture.width(), edges.left, edges.right);
    let height = side(picture.height(), edges.top, edges.bottom);
    if width.max(height) > u64::from(MAX_SIDE) || width * height > MAX_PIXELS {
        return Err(ApiError::BadRequest(format!(
            "result too large: {width}x{height} (max side {MAX_SIDE}, 4 MP)"
        )));
    }
    let (width, height) = (width as u32, height as u32);
    let at = (i64::from(edges.left), i64::from(edges.top));
    // The edge continues outwards, a better start for the model than grey.
    let mut canvas = RgbaImage::from_fn(width, height, |x, y| {
        let inside = |at: u32, before: u32, size: u32| at.saturating_sub(before).min(size - 1);
        *picture.get_pixel(
            inside(x, edges.left, picture.width()),
            inside(y, edges.top, picture.height()),
        )
    });
    overlay(&mut canvas, picture, at.0, at.1);
    let mut mask = RgbaImage::from_pixel(width, height, Rgba([255; 4]));
    let black = RgbaImage::from_pixel(picture.width(), picture.height(), Rgba([0, 0, 0, 255]));
    overlay(&mut mask, &black, at.0, at.1);
    Ok((canvas, mask))
}

/// The size the model works in: the shape of the picture inside the chosen
/// size, in steps the models know.
pub fn work_size((width, height): (u32, u32), (most_w, most_h): (u32, u32)) -> (u32, u32) {
    let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let scale = (f64::from(most_w) / w).min(f64::from(most_h) / h);
    let step = |size: f64| (((size * scale / 64.0).round() as u32) * 64).clamp(256, 1024);
    (step(w), step(h))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba<u8> = Rgba([200, 20, 20, 255]);

    #[test]
    fn only_the_white_part_of_the_mask_changes() {
        let photo = RgbaImage::from_pixel(40, 20, RED);
        let painted = RgbaImage::from_pixel(64, 64, Rgba([0, 255, 0, 255]));
        let mask = RgbaImage::from_fn(40, 20, |x, _| {
            Rgba(if x < 20 { [255; 4] } else { [0, 0, 0, 255] })
        });
        let done = paste(&photo, &painted, &mask);
        assert_eq!(done.dimensions(), (40, 20));
        assert_eq!(done.get_pixel(5, 5), &Rgba([0, 255, 0, 255]));
        assert_eq!(done.get_pixel(35, 5), &RED);

        let blue = recolour(&photo, &mask, colour("#0066FF").unwrap());
        let [r, g, b, _] = blue.get_pixel(5, 5).0;
        assert!(b == 200 && r < 5 && g < b, "{r} {g} {b}");
        assert_eq!(blue.get_pixel(35, 5), &RED);
    }

    #[test]
    fn colours_survive_the_way_there_and_back() {
        for rgb in [
            [0, 102, 255],
            [255, 255, 255],
            [12, 200, 90],
            [0, 0, 0],
            [250, 3, 77],
        ] {
            let (h, s, v) = to_hsv(rgb);
            assert_eq!(from_hsv(h, s, v), rgb);
        }
        assert!(colour("blue").is_err() && colour("#12").is_err());
        assert!(colour("#+12345").is_err());
    }

    #[test]
    fn a_picture_is_extended_on_the_chosen_sides() {
        let photo = RgbaImage::from_pixel(100, 60, RED);
        let edges = Edges {
            right: 20,
            ..Edges::default()
        };
        let (canvas, mask) = extended(&photo, edges).unwrap();
        assert_eq!(canvas.dimensions(), (120, 60));
        assert_eq!(mask.get_pixel(99, 0), &Rgba([0, 0, 0, 255]));
        assert_eq!(mask.get_pixel(100, 0), &Rgba([255; 4]));
        let all = Edges::default().with_margin(0.25, (100, 60));
        assert_eq!((all.left, all.bottom), (15, 15));
        assert!(extended(&photo, Edges { left: 3000, ..all }).is_err());
        let huge = Edges {
            left: u32::MAX,
            right: u32::MAX,
            ..all
        };
        assert!(extended(&photo, huge).is_err());
    }

    #[test]
    fn the_model_works_in_the_shape_of_the_picture() {
        assert_eq!(work_size((1600, 900), (512, 512)), (512, 320));
        assert_eq!(work_size((100, 100), (512, 512)), (512, 512));
        assert_eq!(work_size((4000, 10), (1024, 1024)), (1024, 256));
    }

    #[test]
    fn a_picture_that_is_not_one_is_refused() {
        assert!(open(b"not a picture", "mask").is_err());
        let photo = RgbaImage::from_pixel(8, 8, RED);
        assert_eq!(open(&png(&photo).unwrap(), "picture").unwrap(), photo);
    }
}
