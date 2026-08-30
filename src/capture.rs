use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use image::{ColorType, ImageEncoder, codecs::png::PngEncoder};
use uuid::Uuid;
use zbus::zvariant::{Fd, OwnedValue, Value};
use zbus::{Connection, Proxy};

use crate::cli::CaptureArgs;
use crate::error::AppError;
use crate::model::CaptureResult;

const SCREENSHOT_SERVICE: &str = "org.kde.KWin.ScreenShot2";
const SCREENSHOT_PATH: &str = "/org/kde/KWin/ScreenShot2";
const SCREENSHOT_INTERFACE: &str = "org.kde.KWin.ScreenShot2";

pub async fn capture_window(
    connection: &Connection,
    id: &str,
    args: &CaptureArgs,
) -> Result<CaptureResult, AppError> {
    let id = Uuid::parse_str(id).map_err(|_| AppError::InvalidWindowId(id.to_owned()))?;
    let id = id.hyphenated().to_string();
    let proxy = Proxy::new(
        connection,
        SCREENSHOT_SERVICE,
        SCREENSHOT_PATH,
        SCREENSHOT_INTERFACE,
    )
    .await
    .map_err(|error| AppError::UnsupportedKwin(error.to_string()))?;

    let version: u32 = proxy
        .get_property("Version")
        .await
        .map_err(|error| AppError::UnsupportedKwin(error.to_string()))?;
    if version < 4 {
        return Err(AppError::UnsupportedKwin(format!(
            "ScreenShot2 version {version} does not support the required contract"
        )));
    }

    let (mut reader, writer) = UnixStream::pair()?;
    let read_task = tokio::task::spawn_blocking(move || {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Ok::<_, std::io::Error>(bytes)
    });

    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("include-decoration", Value::from(args.decoration));
    options.insert("include-shadow", Value::from(false));
    options.insert("native-resolution", Value::from(args.native_resolution));

    let fd = Fd::from(writer.as_fd());
    let metadata: HashMap<String, OwnedValue> = proxy
        .call("CaptureWindow", &(id.as_str(), options, fd))
        .await
        .map_err(map_capture_error)?;
    drop(writer);

    let raw = read_task
        .await
        .map_err(|error| AppError::Capture(error.to_string()))??;
    let width = metadata_u32(&metadata, "width")?;
    let height = metadata_u32(&metadata, "height")?;
    let stride = metadata_u32(&metadata, "stride")? as usize;
    let format = metadata_u32(&metadata, "format")?;
    let scale = metadata_f64(&metadata, "scale")?;

    let rgba = normalize_rgba(raw, width, height, stride, format)?;
    let png = encode_png(&rgba, width, height)?;
    let output = write_output(&png, args)?;

    Ok(CaptureResult {
        window_id: id,
        width,
        height,
        scale,
        output,
    })
}

fn map_capture_error(error: zbus::Error) -> AppError {
    if error.to_string().contains("NoAuthorized") {
        AppError::NotAuthorized
    } else {
        AppError::Capture(error.to_string())
    }
}

fn metadata_u32(values: &HashMap<String, OwnedValue>, key: &str) -> Result<u32, AppError> {
    values
        .get(key)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| AppError::InvalidImageData(format!("missing or invalid {key}")))
}

fn metadata_f64(values: &HashMap<String, OwnedValue>, key: &str) -> Result<f64, AppError> {
    values
        .get(key)
        .and_then(|value| f64::try_from(value).ok())
        .ok_or_else(|| AppError::InvalidImageData(format!("missing or invalid {key}")))
}

pub(crate) fn normalize_rgba(
    raw: Vec<u8>,
    width: u32,
    height: u32,
    stride: usize,
    format: u32,
) -> Result<Vec<u8>, AppError> {
    const RGB32: u32 = 4;
    const ARGB32: u32 = 5;
    const ARGB32_PREMULTIPLIED: u32 = 6;
    const RGBX8888: u32 = 16;
    const RGBA8888: u32 = 17;
    const RGBA8888_PREMULTIPLIED: u32 = 18;
    if !matches!(
        format,
        RGB32 | ARGB32 | ARGB32_PREMULTIPLIED | RGBX8888 | RGBA8888 | RGBA8888_PREMULTIPLIED
    ) {
        return Err(AppError::InvalidImageData(format!(
            "unsupported QImage format {format}"
        )));
    }

    let row_bytes = width as usize * 4;
    let required = stride
        .checked_mul(height as usize)
        .ok_or_else(|| AppError::InvalidImageData("image size overflow".into()))?;
    if stride < row_bytes || raw.len() < required {
        return Err(AppError::InvalidImageData(format!(
            "expected at least {required} bytes, received {}",
            raw.len()
        )));
    }

    let mut rgba = Vec::with_capacity(row_bytes * height as usize);
    for row in raw[..required].chunks_exact(stride) {
        for pixel in row[..row_bytes].as_chunks::<4>().0 {
            match format {
                RGB32 | ARGB32 | ARGB32_PREMULTIPLIED => {
                    #[cfg(target_endian = "little")]
                    rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
                    #[cfg(target_endian = "big")]
                    rgba.extend_from_slice(&[pixel[1], pixel[2], pixel[3], pixel[0]]);
                }
                RGBX8888 => rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]),
                RGBA8888 | RGBA8888_PREMULTIPLIED => rgba.extend_from_slice(pixel),
                _ => unreachable!(),
            }
        }
    }

    if matches!(format, ARGB32_PREMULTIPLIED | RGBA8888_PREMULTIPLIED) {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let alpha = u32::from(pixel[3]);
            if alpha != 0 && alpha != 255 {
                for channel in &mut pixel[..3] {
                    *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
    }
    Ok(rgba)
}

pub(crate) fn encode_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, AppError> {
    let mut png = Vec::new();
    PngEncoder::new(&mut png).write_image(rgba, width, height, ColorType::Rgba8.into())?;
    Ok(png)
}

pub(crate) fn write_output(png: &[u8], args: &CaptureArgs) -> Result<Option<PathBuf>, AppError> {
    if args.stdout {
        std::io::stdout().lock().write_all(png)?;
        return Ok(None);
    }

    let output = if let Some(output) = &args.out_file {
        output.clone()
    } else {
        if let Some(directory) = &args.out_dir {
            std::fs::create_dir_all(directory)?;
        }
        automatic_output_path(args.out_dir.as_deref())
    };
    std::fs::write(&output, png)?;
    Ok(Some(output))
}

fn automatic_output_path(directory: Option<&Path>) -> PathBuf {
    let filename = format!("{}.png", Uuid::new_v4().hyphenated());
    match directory {
        Some(path) => path.join(filename),
        None => PathBuf::from(filename),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_stride_padding() {
        let raw = vec![1, 2, 3, 255, 9, 9, 9, 9];
        assert_eq!(normalize_rgba(raw, 1, 1, 8, 17).unwrap(), [1, 2, 3, 255]);
    }

    #[test]
    fn unpremultiplies_translucent_pixels() {
        let raw = vec![64, 32, 16, 128];
        assert_eq!(
            normalize_rgba(raw, 1, 1, 4, 18).unwrap(),
            [128, 64, 32, 128]
        );
    }

    #[test]
    #[cfg(target_endian = "little")]
    fn converts_qt_argb32_memory_order() {
        let raw = vec![16, 32, 64, 128];
        assert_eq!(normalize_rgba(raw, 1, 1, 4, 6).unwrap(), [128, 64, 32, 128]);
    }

    #[test]
    fn automatic_output_names_use_fresh_uuids() {
        let first = automatic_output_path(Some(Path::new("screenshots")));
        let second = automatic_output_path(Some(Path::new("screenshots")));

        assert_ne!(first, second);
        assert_eq!(first.parent(), Some(Path::new("screenshots")));
        assert_eq!(
            first.extension().and_then(|value| value.to_str()),
            Some("png")
        );
        Uuid::parse_str(first.file_stem().unwrap().to_str().unwrap()).unwrap();
    }

    #[test]
    fn output_directory_is_created_and_receives_the_png() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("nested/screenshots");
        let args = CaptureArgs {
            window_id: Some("unused".into()),
            active: false,
            out_file: None,
            out_dir: Some(directory.clone()),
            stdout: false,
            decoration: false,
            native_resolution: false,
        };

        let output = write_output(b"png", &args).unwrap().unwrap();
        assert_eq!(output.parent(), Some(directory.as_path()));
        assert_eq!(std::fs::read(output).unwrap(), b"png");
    }
}
