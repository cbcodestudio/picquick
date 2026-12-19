//! Image conversion. No UI code here.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use image::codecs::avif::AvifEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageEncoder, ImageFormat, ImageReader, Rgba, RgbaImage};

use crate::formats::Format;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// 1–100, used by lossy formats.
    pub quality: u8,
}

impl Default for Options {
    fn default() -> Self {
        Self { quality: 90 }
    }
}

/// Basic facts about an input file, read without decoding the pixels.
#[derive(Clone, Debug)]
pub struct Probe {
    pub format: Option<ImageFormat>,
    pub width: u32,
    pub height: u32,
}

pub fn probe(path: &Path) -> Result<Probe> {
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    let format = reader.format();
    let (width, height) = reader.into_dimensions()?;
    Ok(Probe { format, width, height })
}

/// Convert `src` to `target`, saving next to it. Returns the new file's path.
pub fn convert(src: &Path, target: &Format, opts: &Options) -> Result<PathBuf> {
    let mut reader = ImageReader::open(src)
        .with_context(|| format!("cannot open {}", src.display()))?
        .with_guessed_format()?;
    reader.no_limits();
    let img = reader.decode().context("cannot decode image")?;

    let out = output_path(src, target.ext);
    // Temp name keeps the final extension's dot-free stem unique and hidden-ish.
    let tmp = out.with_extension(format!("{}.picquick-tmp", target.ext));
    let result = write_image(&img, &tmp, target, opts);
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    // Re-check in case another process created the target meanwhile.
    let out = if out.exists() { output_path(src, target.ext) } else { out };
    fs::rename(&tmp, &out).with_context(|| format!("cannot write {}", out.display()))?;
    Ok(out)
}

fn write_image(img: &DynamicImage, path: &Path, target: &Format, opts: &Options) -> Result<()> {
    let file = File::create(path).with_context(|| format!("cannot create {}", path.display()))?;
    let mut w = BufWriter::new(file);
    let quality = opts.quality.clamp(1, 100);

    match target.image_format {
        ImageFormat::Jpeg => {
            let rgb = flatten_onto_white(img);
            JpegEncoder::new_with_quality(&mut w, quality).encode_image(&rgb)?;
        }
        ImageFormat::Avif => {
            // Speed 6 is a good trade-off for interactive use (1 = slowest, 10 = fastest).
            AvifEncoder::new_with_speed_quality(&mut w, 6, quality).write_image(
                img.to_rgba8().as_raw(),
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgba8,
            )?;
        }
        ImageFormat::Ico => {
            let img = if img.width() > 256 || img.height() > 256 {
                img.resize(256, 256, image::imageops::FilterType::Lanczos3)
            } else {
                img.clone()
            };
            DynamicImage::ImageRgba8(img.to_rgba8()).write_to(&mut w, ImageFormat::Ico)?;
        }
        ImageFormat::Gif | ImageFormat::Tga | ImageFormat::Qoi | ImageFormat::WebP => {
            to_rgb_or_rgba8(img).write_to(&mut w, target.image_format)?;
        }
        ImageFormat::Bmp | ImageFormat::Pnm => {
            // These encoders handle 8-bit RGB/RGBA/Luma best.
            let img = if img.color().has_alpha() && target.image_format == ImageFormat::Pnm {
                DynamicImage::ImageRgb8(flatten_onto_white(img))
            } else {
                to_rgb_or_rgba8(img)
            };
            img.write_to(&mut w, target.image_format)?;
        }
        ImageFormat::Png | ImageFormat::Tiff => {
            // Both support 16-bit; fall back to 8-bit for float images.
            let img = match img {
                DynamicImage::ImageRgb32F(_) | DynamicImage::ImageRgba32F(_) => to_rgb_or_rgba8(img),
                _ => img.clone(),
            };
            img.write_to(&mut w, target.image_format)?;
        }
        other => bail!("writing {other:?} is not supported"),
    }
    use std::io::Write;
    w.flush()?;
    Ok(())
}

fn to_rgb_or_rgba8(img: &DynamicImage) -> DynamicImage {
    if img.color().has_alpha() {
        DynamicImage::ImageRgba8(img.to_rgba8())
    } else {
        DynamicImage::ImageRgb8(img.to_rgb8())
    }
}

fn flatten_onto_white(img: &DynamicImage) -> image::RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    let rgba: RgbaImage = img.to_rgba8();
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let Rgba([r, g, b, a]) = *rgba.get_pixel(x, y);
        let a = a as u32;
        let blend = |c: u8| ((c as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
        image::Rgb([blend(r), blend(g), blend(b)])
    })
}

/// `dir/name.ext`, or `dir/name (1).ext`, `dir/name (2).ext`… if taken.
pub fn output_path(src: &Path, ext: &str) -> PathBuf {
    let dir = src.parent().unwrap_or(Path::new("."));
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "image".into());
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .expect("infinite iterator")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::{self, FORMATS};

    fn sample(dir: &Path, w: u32, h: u32) -> PathBuf {
        let img = RgbaImage::from_fn(w, h, |x, y| {
            Rgba([(x * 8) as u8, (y * 8) as u8, 128, if x < w / 2 { 255 } else { 0 }])
        });
        let p = dir.join("sample.png");
        img.save(&p).unwrap();
        p
    }

    #[test]
    fn every_read_write_pair_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let png = sample(dir.path(), 32, 20);
        let opts = Options::default();

        // Make one source file in every readable format.
        let mut sources = vec![];
        for f in formats::readable() {
            let out = convert(&png, f, &opts).unwrap_or_else(|e| panic!("PNG -> {}: {e:#}", f.name));
            sources.push((f, out));
        }
        for (src_fmt, src) in &sources {
            for target in formats::writable() {
                let out = convert(src, target, &opts)
                    .unwrap_or_else(|e| panic!("{} -> {}: {e:#}", src_fmt.name, target.name));
                assert_eq!(out.extension().unwrap(), target.ext);
                if target.can_read {
                    let p = probe(&out).unwrap();
                    assert_eq!(p.format, Some(target.image_format), "{}", out.display());
                    assert_eq!((p.width, p.height), (32, 20), "{}", out.display());
                } else {
                    assert!(fs::metadata(&out).unwrap().len() > 0);
                }
                fs::remove_file(&out).unwrap();
            }
        }
        // No temp files left behind.
        for e in fs::read_dir(dir.path()).unwrap() {
            assert!(!e.unwrap().file_name().to_string_lossy().contains("picquick-tmp"));
        }
    }

    #[test]
    fn jpeg_flattens_alpha_onto_white() {
        let dir = tempfile::tempdir().unwrap();
        let png = sample(dir.path(), 16, 16);
        let jpg = convert(&png, formats::from_extension("jpg").unwrap(), &Options { quality: 100 }).unwrap();
        let img = image::open(jpg).unwrap().to_rgb8();
        let px = img.get_pixel(14, 8); // transparent half
        assert!(px.0.iter().all(|&c| c > 240), "expected white, got {px:?}");
    }

    #[test]
    fn ico_is_scaled_to_fit() {
        let dir = tempfile::tempdir().unwrap();
        let png = sample(dir.path(), 600, 300);
        let ico = convert(&png, formats::from_extension("ico").unwrap(), &Options::default()).unwrap();
        let p = probe(&ico).unwrap();
        assert_eq!((p.width, p.height), (256, 128));
    }

    #[test]
    fn never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let png = sample(dir.path(), 8, 8);
        let qoi = FORMATS.iter().find(|f| f.ext == "qoi").unwrap();
        let a = convert(&png, qoi, &Options::default()).unwrap();
        let b = convert(&png, qoi, &Options::default()).unwrap();
        let c = convert(&png, qoi, &Options::default()).unwrap();
        assert_eq!(a.file_name().unwrap(), "sample.qoi");
        assert_eq!(b.file_name().unwrap(), "sample (1).qoi");
        assert_eq!(c.file_name().unwrap(), "sample (2).qoi");
    }

    #[test]
    fn detects_format_by_content_not_extension() {
        let dir = tempfile::tempdir().unwrap();
        let png = sample(dir.path(), 8, 8);
        let lying = dir.path().join("actually_png.jpg");
        fs::copy(&png, &lying).unwrap();
        assert_eq!(probe(&lying).unwrap().format, Some(ImageFormat::Png));
        convert(&lying, formats::from_extension("bmp").unwrap(), &Options::default()).unwrap();
    }
}
