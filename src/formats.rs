//! The table of image formats Picquick knows about.

use image::ImageFormat;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Format {
    /// Label shown on the button.
    pub name: &'static str,
    /// Extension written for converted files (no dot).
    pub ext: &'static str,
    /// Other extensions that identify this format on input.
    pub alt_exts: &'static [&'static str],
    pub image_format: ImageFormat,
    /// MIME type, used for Linux desktop integration.
    pub mime: &'static str,
    pub can_read: bool,
    pub can_write: bool,
    /// Whether a quality slider applies.
    pub lossy: bool,
    pub note: &'static str,
}

const fn f(
    name: &'static str,
    ext: &'static str,
    alt_exts: &'static [&'static str],
    image_format: ImageFormat,
    mime: &'static str,
    can_read: bool,
    lossy: bool,
    note: &'static str,
) -> Format {
    Format { name, ext, alt_exts, image_format, mime, can_read, can_write: true, lossy, note }
}

pub const FORMATS: &[Format] = &[
    f("PNG", "png", &[], ImageFormat::Png, "image/png", true, false, "Lossless, keeps transparency"),
    f("JPEG", "jpg", &["jpeg", "jpe", "jfif"], ImageFormat::Jpeg, "image/jpeg", true, true, "Lossy; transparency is flattened onto white"),
    f("WebP", "webp", &[], ImageFormat::WebP, "image/webp", true, false, "Lossless WebP, keeps transparency"),
    f("AVIF", "avif", &[], ImageFormat::Avif, "image/avif", false, true, "Small, modern, lossy; slower to encode"),
    f("GIF", "gif", &[], ImageFormat::Gif, "image/gif", true, false, "256 colours; first frame only"),
    f("BMP", "bmp", &["dib"], ImageFormat::Bmp, "image/bmp", true, false, "Uncompressed bitmap"),
    f("TIFF", "tiff", &["tif"], ImageFormat::Tiff, "image/tiff", true, false, "Lossless; first page only"),
    f("ICO", "ico", &[], ImageFormat::Ico, "image/vnd.microsoft.icon", true, false, "Windows icon; scaled to fit 256×256"),
    f("TGA", "tga", &[], ImageFormat::Tga, "image/x-tga", true, false, "Targa"),
    f("QOI", "qoi", &[], ImageFormat::Qoi, "image/qoi", true, false, "Quite OK Image, fast lossless"),
    f("PNM", "ppm", &["pnm", "pbm", "pgm", "pam"], ImageFormat::Pnm, "image/x-portable-anymap", true, false, "Netpbm"),
];

pub fn writable() -> impl Iterator<Item = &'static Format> {
    FORMATS.iter().filter(|f| f.can_write)
}

pub fn readable() -> impl Iterator<Item = &'static Format> {
    FORMATS.iter().filter(|f| f.can_read)
}

/// Every extension Picquick accepts as input (lowercase, no dot).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn readable_extensions() -> Vec<&'static str> {
    readable()
        .flat_map(|f| std::iter::once(f.ext).chain(f.alt_exts.iter().copied()))
        .collect()
}

pub fn from_image_format(fmt: ImageFormat) -> Option<&'static Format> {
    FORMATS.iter().find(|f| f.image_format == fmt)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn from_extension(ext: &str) -> Option<&'static Format> {
    let ext = ext.to_ascii_lowercase();
    FORMATS
        .iter()
        .find(|f| f.ext == ext || f.alt_exts.contains(&ext.as_str()))
}
