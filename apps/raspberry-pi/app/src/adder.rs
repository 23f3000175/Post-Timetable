//! Brings a photo or video into a post.

use core_engine::files::{facts, fingerprint};
use core_engine::*;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// X stops at 5 MB.
const PHOTO_LIMIT: u64 = 4_800_000;
pub const ENDINGS: [&str; 13] = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "mp4", "m4v", "mov", "webm", "jfif"];

pub async fn add(store: &Store, path: PathBuf) -> Res<MediaItem> {
    let copies = store.db().settings.keep_copies;
    let folder = store.folder.join("media");
    let m = unblock(move || make(&path, &folder, copies)).await?;
    store.add(m.clone());
    store.save();
    Ok(m)
}

fn make(path: &Path, folder: &Path, copies: bool) -> Res<MediaItem> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let no = |e: std::io::Error| Problem::new(format!("{name} can't be opened: {e}"));
    fs::File::open(path).map_err(no)?;
    let f = facts(path).ok_or_else(|| Problem::new(format!("{name} is empty or not a file.")))?;
    let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let video = match ending.as_str() {
        "mp4" | "m4v" => Some("video/mp4"),
        "mov" => Some("video/quicktime"),
        "webm" => Some("video/webm"),
        _ => None,
    };

    let mut m;
    let mut converted = None;
    let mut preview = None;
    if let Some(mime) = video {
        m = Store::item(&name, mime)?;
        (m.w, m.h, m.duration) = measure(path);
    } else {
        let (img, gif, jpeg) = open(path).ok_or_else(|| Problem::new(format!("{name} can't be read. Save it as JPG or PNG and add it again.")))?;
        // Instagram only takes JPEG and X stops at 5 MB, so other photos get a converted version.
        if gif || (jpeg && f.size <= PHOTO_LIMIT) {
            m = Store::item(&name, if gif { "image/gif" } else { "image/jpeg" })?;
            (m.w, m.h) = (Some(img.width()), Some(img.height()));
        } else {
            m = Store::item(&name, "image/jpeg")?;
            let (data, w, h) = convert(&img)?;
            (m.w, m.h, converted) = (Some(w), Some(h), Some(data));
        }
        preview = jpeg_of(&img.resize(320, 320, FilterType::Triangle), 80).ok();
    }

    let copy = folder.join(&m.file);
    if let Some(data) = converted {
        m.size = data.len() as u64;
        fs::write(&copy, data).map_err(|e| Problem::new(format!("The converted photo couldn't be saved: {e}")))?;
    } else if copies {
        m.size = fs::copy(path, &copy).map_err(|e| {
            let _ = fs::remove_file(&copy);
            Problem::new(format!("The file couldn't be copied: {e}"))
        })?;
    } else {
        let whole = fs::canonicalize(path).map_err(no)?;
        (m.size, m.mtime, m.sig, m.path) = (f.size, f.mtime, fingerprint(path, f.size), Some(whole.to_string_lossy().into_owned()));
    }
    let thumb = folder.join(format!("{}.thumb.jpg", m.id));
    m.thumb = match preview {
        Some(d) => fs::write(&thumb, d).is_ok(),
        None => frame(path, &thumb, m.duration),
    };
    Ok(m)
}

/// The photo the right way up, and whether it is a GIF or a JPEG.
fn open(path: &Path) -> Option<(DynamicImage, bool, bool)> {
    let r = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let format = r.format()?;
    let mut d = r.into_decoder().ok()?;
    // Phones store photos sideways with a note saying which way is up.
    let turn = d.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(d).ok()?;
    img.apply_orientation(turn);
    Some((img, format == image::ImageFormat::Gif, format == image::ImageFormat::Jpeg))
}

fn convert(img: &DynamicImage) -> Res<(Vec<u8>, u32, u32)> {
    let mut last = None;
    for (max, quality) in [(4096, 92), (3000, 88), (2048, 85)] {
        let fits = img.width().max(img.height()) <= max;
        let small = if fits { img.clone() } else { img.resize(max, max, FilterType::CatmullRom) };
        let data = jpeg_of(&small, quality).map_err(|e| Problem::new(format!("The photo couldn't be converted: {e}")))?;
        let done = data.len() < PHOTO_LIMIT as usize;
        last = Some((data, small.width(), small.height()));
        if done {
            break;
        }
    }
    last.ok_or_else(|| Problem::new("The photo couldn't be converted."))
}

/// JPEG has no see-through parts, so those become white.
fn jpeg_of(img: &DynamicImage, quality: u8) -> image::ImageResult<Vec<u8>> {
    let flat = if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
            let [r, g, b, a] = rgba.get_pixel(x, y).0;
            let over = |c: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8;
            Rgb([over(r), over(g), over(b)])
        })
    } else {
        img.to_rgb8()
    };
    let mut out = vec![];
    JpegEncoder::new_with_quality(&mut out, quality).encode_image(&flat)?;
    Ok(out)
}

// ---------- videos ----------

/// Width, height and seconds. Without ffmpeg installed, a video simply has no preview or length.
fn measure(path: &Path) -> (Option<u32>, Option<u32>, Option<f64>) {
    let out = Command::new("ffprobe").args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height:stream_side_data=rotation:format=duration", "-of", "json"]).arg(path).output();
    let v: serde_json::Value = out.ok().and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or_default();
    let s = &v["streams"][0];
    let (w, h) = (s["width"].as_u64().map(|n| n as u32), s["height"].as_u64().map(|n| n as u32));
    let sideways = s["side_data_list"].as_array().into_iter().flatten().any(|d| d["rotation"].as_i64().is_some_and(|r| r % 180 != 0));
    let seconds = v["format"]["duration"].as_str().and_then(|d| d.parse().ok());
    if sideways { (h, w, seconds) } else { (w, h, seconds) }
}

fn frame(path: &Path, to: &Path, seconds: Option<f64>) -> bool {
    let from = (seconds.unwrap_or(0.0) / 4.0).min(1.0).to_string();
    let r = Command::new("ffmpeg").args(["-v", "error", "-y", "-nostdin", "-ss", &from, "-i"]).arg(path).args(["-frames:v", "1", "-vf", "scale=320:320:force_original_aspect_ratio=decrease"]).arg(to).status();
    r.is_ok_and(|s| s.success()) && to.exists()
}
