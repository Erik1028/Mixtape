//! A picture file of this computer, as it is to be seen on an iPod: upright, small, and with the time it was taken.
#![allow(unsafe_code)]

use crate::days;
use crate::ipod;
use crate::words::t;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage, RgbaImage, imageops};
use mixtape_core::artwork::Picture;
use mixtape_core::pictures::{Size, fitted};
use mixtape_player::guard::guarded;
use std::path::Path;

/// What is offered when photos are chosen. Those that we don't know ourselves are read by Windows, if it can.
pub const ENDINGS: [&str; 14] = ["jpg", "jpeg", "jpe", "jfif", "png", "webp", "bmp", "gif", "tif", "tiff", "heic", "heif", "avif", "jxr"];

/// No iPod shows more; twice as much as its largest size, so that nothing of it is lost when it is made to fit.
const MOST: u32 = 1280;

pub struct Photo {
    pub image: RgbImage,
    /// When it was taken; else how old its file is.
    pub taken: i64,
    /// How many bytes its file has.
    pub bytes: u64,
}

pub fn is_photo(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ENDINGS.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

pub fn read(path: &Path) -> Result<Photo, String> {
    let bytes = std::fs::metadata(path).map_err(|_| t("the file is not there"))?.len();
    // A damaged file can make a decoder fail in many ways.
    let ours = guarded(|| decoded(path)).flatten();
    let (image, taken) = ours.or_else(|| by_windows(path)).ok_or_else(|| {
        let newer = path.extension().is_some_and(|e| ["heic", "heif", "avif"].iter().any(|k| e.eq_ignore_ascii_case(k)));
        t(if newer && cfg!(not(windows)) { "This kind of picture can't be read here yet" } else if newer { "Windows can't read this kind of picture yet: its “HEIF Image Extensions” are free in the Store" } else { "it isn't a picture, or it is damaged" })
    })?;
    Ok(Photo { image: plain(image), taken: taken.or(ipod::age(path)).unwrap_or(0), bytes })
}

/// When it was taken, without looking at its pixels; None if that can't be told so easily.
pub fn when(path: &Path) -> Option<i64> {
    let open = || ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?.exif_metadata().ok();
    guarded(open).flatten()?.and_then(|e| taken(&e)).or_else(|| ipod::age(path))
}

fn decoded(path: &Path) -> Option<(DynamicImage, Option<i64>)> {
    let mut decoder = ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let taken = decoder.exif_metadata().ok().flatten().and_then(|e| taken(&e));
    let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = smaller(DynamicImage::from_decoder(decoder).ok()?);
    image.apply_orientation(turn);
    Some((image, taken))
}

fn smaller(image: DynamicImage) -> DynamicImage {
    if image.width().max(image.height()) > MOST { image.thumbnail(MOST, MOST) } else { image }
}

/// What can be seen through is black, as all around it on an iPod.
fn plain(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    on_black(&image.to_rgba8())
}

pub fn on_black(image: &RgbaImage) -> RgbImage {
    let mut on_black = RgbImage::new(image.width(), image.height());
    for (to, from) in on_black.pixels_mut().zip(image.pixels()) {
        let [r, g, b, a] = from.0.map(|v| v as u32);
        to.0 = [r, g, b].map(|v| ((v * a + 127) / 255) as u8);
    }
    on_black
}

/// The whole picture, as large as it can be in this size.
pub fn fit(image: &RgbImage, size: &Size) -> Picture {
    let (width, height) = fitted(*size, image.width(), image.height());
    let rgb = if (width, height) == image.dimensions() { image.clone() } else { imageops::resize(image, width, height, imageops::FilterType::CatmullRom) };
    Picture { width, height, rgb: rgb.into_raw() }
}

/// When it was taken, as a camera notes it: "2024:07:19 18:30:05", by its own clock, which is taken for ours.
fn taken(exif: &[u8]) -> Option<i64> {
    let exif = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif);
    let little = match exif.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let two = |at: usize| exif.get(at..at + 2).map(|b| [b[0], b[1]]).map(|b| if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) } as usize);
    let four = |at: usize| exif.get(at..at + 4).map(|b| [b[0], b[1], b[2], b[3]]).map(|b| if little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as usize);
    // Of a list: where what belongs to this number is said.
    let find = |list: usize, tag: usize| (0..two(list)?).map(|i| list + 2 + i * 12).take_while(|at| at + 12 <= exif.len()).find(|at| two(*at) == Some(tag));
    let time = |list: usize, tag: usize| {
        let at = four(find(list, tag)? + 8)?;
        said(std::str::from_utf8(exif.get(at..at + 19)?).ok()?)
    };
    let first = four(4)?;
    let more = find(first, 0x8769).and_then(|at| four(at + 8));
    more.and_then(|m| time(m, 0x9003).or_else(|| time(m, 0x9004))).or_else(|| time(first, 0x0132))
}

fn said(text: &str) -> Option<i64> {
    let n: Vec<i64> = text.split([':', ' ', '-', '/']).map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let [year, month @ 1..=12, day @ 1..=31, hour @ 0..=23, minute @ 0..=59, second @ 0..=60] = n[..] else { return None };
    (1900..2100).contains(&year).then(|| days::unix(days::number(year, month as u32, day as u32), hour * 3600 + minute * 60 + second))
}

/// Windows knows more kinds of pictures than we do, and more yet if something was installed for it.
#[cfg(windows)]
fn by_windows(path: &Path) -> Option<(DynamicImage, Option<i64>)> {
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    use windows::Win32::System::Variant::{VT_FILETIME, VT_UI2};
    use windows::core::{Interface, PCWSTR, w};
    // SAFETY: all of it is asked on this thread, everything it is given is there until it has answered, and the pixels go
    // into a buffer that is as large as it is said to be.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED); // it may be so already
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let decoder = factory.CreateDecoderFromFilename(&windows::core::HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let ask = |name: PCWSTR, read: &dyn Fn(&PROPVARIANT) -> Option<i64>| {
            let mut value = PROPVARIANT::default();
            let answer = frame.GetMetadataQueryReader().ok()?.GetMetadataByName(name, &mut value).ok().and_then(|()| read(&value));
            let _ = PropVariantClear(&mut value);
            answer
        };
        // Tenths of a microsecond since 1601.
        let taken = ask(w!("System.Photo.DateTaken"), &|v| {
            let time = (v.Anonymous.Anonymous.vt == VT_FILETIME).then(|| v.Anonymous.Anonymous.Anonymous.filetime)?;
            Some((((time.dwHighDateTime as i64) << 32) | time.dwLowDateTime as i64) / 10_000_000 - 11_644_473_600)
        });
        // Those of an iPhone come upright already.
        let is_upright = decoder.GetContainerFormat().is_ok_and(|f| f == GUID_ContainerFormatHeif);
        let turn = ask(w!("System.Photo.Orientation"), &|v| (v.Anonymous.Anonymous.vt == VT_UI2).then(|| v.Anonymous.Anonymous.Anonymous.uiVal as i64)).filter(|_| !is_upright);
        let by = (MOST as f64 / w.max(h) as f64).min(1.0);
        let (w, h) = (((w as f64 * by) as u32).max(1), ((h as f64 * by) as u32).max(1));
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler.Initialize(&frame, w, h, WICBitmapInterpolationModeFant).ok()?;
        let plain = factory.CreateFormatConverter().ok()?;
        plain.Initialize(&scaler, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut pixels = vec![0; w as usize * h as usize * 4];
        plain.cast::<IWICBitmapSource>().ok()?.CopyPixels(std::ptr::null(), w * 4, &mut pixels).ok()?;
        let mut image = DynamicImage::ImageRgba8(image::RgbaImage::from_raw(w, h, pixels)?);
        image.apply_orientation(turn.and_then(|n| Orientation::from_exif(n as u8)).unwrap_or(Orientation::NoTransforms));
        Some((image, taken))
    }
}

#[cfg(not(windows))]
fn by_windows(_: &Path) -> Option<(DynamicImage, Option<i64>)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a camera notes: turned or not, and when.
    fn exif(little: bool, turn: u16, when: &str) -> Vec<u8> {
        let two = |n: u16| if little { n.to_le_bytes() } else { n.to_be_bytes() };
        let four = |n: u32| if little { n.to_le_bytes() } else { n.to_be_bytes() };
        let mut b = if little { b"II*\0".to_vec() } else { b"MM\0*".to_vec() };
        b.extend(four(8));
        b.extend(two(2)); // the first list: the turn, and where the second one is
        b.extend([&two(0x0112)[..], &two(3), &four(1), &two(turn), &two(0)].concat());
        b.extend([&two(0x8769)[..], &two(4), &four(1), &four(38)].concat());
        b.extend(four(0));
        b.extend(two(1));
        b.extend([&two(0x9003)[..], &two(2), &four(20), &four(56)].concat());
        b.extend(four(0));
        b.extend(when.bytes().chain([0]));
        b
    }

    #[test]
    fn knows_when_it_was_taken() {
        let when = days::unix(days::number(2024, 7, 19), 18 * 3600 + 30 * 60 + 5);
        assert_eq!(days::clock(when), "18:30");
        for little in [true, false] {
            assert_eq!(taken(&exif(little, 1, "2024:07:19 18:30:05")), Some(when));
            assert_eq!(taken(&[b"Exif\0\0", &exif(little, 1, "2024:07:19 18:30:05")[..]].concat()), Some(when));
            assert_eq!(taken(&exif(little, 1, "0000:00:00 00:00:00")), None);
        }
        let good = exif(true, 6, "2024:07:19 18:30:05");
        (0..good.len()).for_each(|n| _ = taken(&good[..n]));
        for at in 0..good.len() {
            for value in [0, 1, 0x7F, 0xFF] {
                let mut bad = good.clone();
                bad[at] = value;
                taken(&bad);
            }
        }
    }

    #[test]
    fn all_kinds_come_upright() {
        let folder = std::env::temp_dir().join(format!("mixtape-photo-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // Red at the left, blue at the right; as a camera that lay on its side keeps it.
        let image = RgbImage::from_fn(64, 32, |x, _| image::Rgb(if x < 32 { [250, 0, 0] } else { [0, 0, 250] }));
        let mut jpeg = vec![];
        image.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)).unwrap();
        let note = [&b"Exif\0\0"[..], &exif(false, 6, "2020:01:02 03:04:05")].concat();
        let turned = [&jpeg[..2], &[0xFF, 0xE1], &(note.len() as u16 + 2).to_be_bytes(), &note, &jpeg[2..]].concat();
        let put = |name: &str, bytes: &[u8]| {
            std::fs::write(folder.join(name), bytes).unwrap();
            read(&folder.join(name))
        };
        let photo = put("turned.jpg", &turned).unwrap();
        assert_eq!((photo.image.dimensions(), photo.taken, photo.bytes), ((32, 64), days::unix(days::number(2020, 1, 2), 3 * 3600 + 4 * 60 + 5), turned.len() as u64));
        let near = |p: &image::Rgb<u8>, to: [u8; 3]| p.0.iter().zip(to).all(|(a, b)| a.abs_diff(b) < 30);
        assert!(near(photo.image.get_pixel(16, 5), [250, 0, 0]) && near(photo.image.get_pixel(16, 60), [0, 0, 250]));
        // What we don't know ourselves; and what nobody knows.
        let mut bmp = b"BM".to_vec();
        for n in [54 + 12, 0, 54, 40, 2, 2, 1 | 24 << 16, 0, 12, 0, 0, 0, 0u32] {
            bmp.extend(n.to_le_bytes());
        }
        bmp.extend([0, 0, 255, 0, 255, 0, 0, 0, /**/ 255, 0, 0, 255, 255, 255, 0, 0]);
        if cfg!(windows) {
            let photo = put("small.bmp", &bmp).unwrap();
            assert_eq!((photo.image.dimensions(), photo.image.get_pixel(0, 0).0, photo.image.get_pixel(0, 1).0), ((2, 2), [0, 0, 255], [255, 0, 0]));
        }
        assert!(put("bad.jpg", b"no picture").is_err_and(|e| e.contains("damaged")) && put("cut.jpg", &jpeg[..30]).is_err() && put("iphone.heic", b"no").is_err_and(|e| e.contains(if cfg!(windows) { "Store" } else { "here yet" })));
        // Seen through half.
        image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 100, 0, 128])).save(folder.join("half.png")).unwrap();
        assert_eq!(read(&folder.join("half.png")).unwrap().image.get_pixel(1, 1).0, [100, 50, 0]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn fits_into_each_size() {
        let image = RgbImage::from_pixel(300, 200, image::Rgb([1, 2, 3]));
        let of = |width, height| {
            let p = fit(&image, &Size { kind: 0, width, height });
            assert!(p.rgb.len() == (p.width * p.height * 3) as usize && p.rgb.as_chunks::<3>().0.iter().all(|c| *c == [1, 2, 3]));
            (p.width, p.height)
        };
        assert_eq!([of(320, 240), of(130, 88), of(50, 41), of(300, 200)], [(320, 213), (130, 87), (50, 33), (300, 200)]);
    }
}
