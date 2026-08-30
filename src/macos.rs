use std::sync::{Arc, Mutex};

use block2::RcBlock;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSWorkspace};
use objc2_core_foundation::CGRect;
use objc2_core_graphics::{CGDataProvider, CGDisplayCopyDisplayMode, CGDisplayMode, CGImage};
use objc2_foundation::{NSError, NSOperatingSystemVersion, NSProcessInfo};
use objc2_screen_capture_kit::{
    SCCaptureResolutionType, SCContentFilter, SCScreenshotManager, SCShareableContent,
    SCStreamConfiguration, SCWindow,
};

use crate::backend::CaptureBackend;
use crate::capture;
use crate::cli::CaptureArgs;
use crate::error::AppError;
use crate::model::{CaptureResult, Geometry, WindowInfo};

pub struct MacOsBackend;

impl CaptureBackend for MacOsBackend {
    async fn list_windows(&self) -> Result<Vec<WindowInfo>, AppError> {
        list_windows().await
    }

    async fn active_window_id(&self) -> Result<String, AppError> {
        active_window_id().await
    }

    async fn resolve_window_id(&self, target: &str) -> Result<String, AppError> {
        resolve_window_id(target).await
    }

    async fn capture_window(
        &self,
        id: &str,
        args: &CaptureArgs,
    ) -> Result<CaptureResult, AppError> {
        capture_window(id, args).await
    }
}

async fn list_windows() -> Result<Vec<WindowInfo>, AppError> {
    initialize_window_server()?;
    require_macos_14()?;
    let active_pid = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|application| application.processIdentifier());
    fetch_window_info(active_pid, std::process::id() as i32).await
}

fn window_info(
    content: &SCShareableContent,
    active_pid: Option<i32>,
    own_pid: i32,
) -> Vec<WindowInfo> {
    let windows = unsafe { content.windows() };
    let displays = unsafe { content.displays() };
    let mut active_assigned = false;

    windows
        .iter()
        .map(|window| unsafe {
            let frame = window.frame();
            let application = window.owningApplication();
            let pid = application
                .as_ref()
                .map(|application| application.processID())
                .unwrap_or(0);
            let title = window
                .title()
                .map(|title| title.to_string())
                .unwrap_or_default();
            let app_id = application
                .as_ref()
                .map(|application| application.bundleIdentifier().to_string())
                .filter(|identifier| !identifier.is_empty());
            let application_name = application
                .as_ref()
                .map(|application| application.applicationName().to_string())
                .unwrap_or_default();
            let geometry = Geometry {
                x: frame.origin.x.round() as i32,
                y: frame.origin.y.round() as i32,
                width: frame.size.width.max(0.0).round() as u32,
                height: frame.size.height.max(0.0).round() as u32,
            };
            let (output, scale, fullscreen) = displays
                .iter()
                .max_by(|first, second| {
                    intersection_area(first.frame(), frame)
                        .total_cmp(&intersection_area(second.frame(), frame))
                })
                .map(|display| {
                    let display_frame = display.frame();
                    let scale = display_scale(display.displayID(), display.width());
                    (
                        Some(display.displayID().to_string()),
                        scale,
                        rect_approximately_equal(frame, display_frame),
                    )
                })
                .unwrap_or((None, 1.0, false));
            let candidate = is_capture_candidate(CandidateAttributes {
                layer: window.windowLayer(),
                has_application: application.is_some(),
                pid,
                own_pid,
                title: &title,
                width: geometry.width,
                height: geometry.height,
                surface_active: window.isActive(),
            });
            let active =
                !active_assigned && candidate && window.isOnScreen() && active_pid == Some(pid);
            active_assigned |= active;

            WindowInfo {
                id: window.windowID().to_string(),
                title,
                app_id,
                resource_name: application_name.clone(),
                resource_class: application_name,
                pid,
                window_type: if window.windowLayer() == 0 {
                    "normal".into()
                } else {
                    "special".into()
                },
                frame_geometry: geometry.clone(),
                client_geometry: geometry.clone(),
                buffer_geometry: geometry,
                output,
                scale,
                desktops: Vec::new(),
                activities: Vec::new(),
                active,
                minimized: false,
                fullscreen,
                on_all_desktops: false,
                keep_above: false,
                keep_below: false,
                hidden: !window.isOnScreen(),
                managed: application.is_some(),
                capture_protected: false,
                capture_candidate: candidate,
            }
        })
        .collect()
}

async fn active_window_id() -> Result<String, AppError> {
    list_windows()
        .await?
        .into_iter()
        .find(|window| window.active && window.capture_candidate)
        .map(|window| window.id)
        .ok_or(AppError::NoActiveWindow)
}

async fn resolve_window_id(target: &str) -> Result<String, AppError> {
    if let Ok(id) = target.parse::<u32>() {
        return Ok(id.to_string());
    }

    let matches: Vec<String> = list_windows()
        .await?
        .into_iter()
        .filter(|window| window.capture_candidate && window.application_identifier() == target)
        .map(|window| window.id)
        .collect();

    match matches.as_slice() {
        [] => Err(AppError::AppNotFound(target.to_owned())),
        [id] => Ok(id.clone()),
        _ => Err(AppError::AmbiguousApp {
            app: target.to_owned(),
            count: matches.len(),
        }),
    }
}

async fn capture_window(id: &str, args: &CaptureArgs) -> Result<CaptureResult, AppError> {
    initialize_window_server()?;
    let requested_id = id
        .parse::<u32>()
        .map_err(|_| AppError::InvalidWindowId(id.to_owned()))?;
    require_macos_14()?;
    let (raw, width, height, stride, point_width) =
        request_capture(requested_id, args.native_resolution).await?;
    let rgba = capture::normalize_rgba(raw, width, height, stride, 6)?;
    let png = capture::encode_png(&rgba, width, height)?;
    let output = capture::write_output(&png, args)?;

    Ok(CaptureResult {
        window_id: requested_id.to_string(),
        width,
        height,
        scale: width as f64 / point_width.max(1.0),
        output,
    })
}

async fn fetch_window_info(
    active_pid: Option<i32>,
    own_pid: i32,
) -> Result<Vec<WindowInfo>, AppError> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let sender = Arc::new(Mutex::new(Some(sender)));
    let block = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            let result = unsafe { content.as_ref() }
                .map(|content| window_info(content, active_pid, own_pid))
                .ok_or_else(|| AppError::MacOsCapture(error_message(error)));
            if let Some(sender) = sender
                .lock()
                .expect("content callback mutex poisoned")
                .take()
            {
                let _ = sender.send(result);
            }
        },
    );
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            false,
            false,
            &block,
        );
    }
    receiver
        .await
        .map_err(|_| AppError::MacOsCapture("window-list callback was cancelled".into()))?
}

async fn request_capture(
    requested_id: u32,
    native_resolution: bool,
) -> Result<(Vec<u8>, u32, u32, usize, f64), AppError> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let sender = Arc::new(Mutex::new(Some(sender)));
    let content_sender = Arc::clone(&sender);
    let content_block = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            let start_result = (|| -> Result<(), AppError> {
                let content = unsafe { content.as_ref() }
                    .ok_or_else(|| AppError::MacOsCapture(error_message(error)))?;
                let windows = unsafe { content.windows() };
                let window = windows
                    .iter()
                    .find(|window| unsafe { window.windowID() == requested_id })
                    .ok_or_else(|| {
                        AppError::MacOsCapture(format!("window not found: {requested_id}"))
                    })?;
                let frame = unsafe { window.frame() };
                let scale = if native_resolution {
                    window_scale(content, &window)
                } else {
                    1.0
                };
                let filter = unsafe {
                    SCContentFilter::initWithDesktopIndependentWindow(
                        SCContentFilter::alloc(),
                        &window,
                    )
                };
                let configuration = unsafe { SCStreamConfiguration::new() };
                unsafe {
                    configuration.setWidth((frame.size.width * scale).ceil().max(1.0) as usize);
                    configuration.setHeight((frame.size.height * scale).ceil().max(1.0) as usize);
                    configuration.setShowsCursor(false);
                    configuration.setIgnoreShadowsSingleWindow(true);
                    configuration.setCaptureResolution(SCCaptureResolutionType::Best);
                }

                let image_sender = Arc::clone(&content_sender);
                let point_width = frame.size.width;
                let image_block = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
                    let result = if let Some(image) = unsafe { image.as_ref() } {
                        image_bytes(image).map(|(raw, width, height, stride)| {
                            (raw, width, height, stride, point_width)
                        })
                    } else {
                        Err(AppError::MacOsCapture(error_message(error)))
                    };
                    if let Some(sender) = image_sender
                        .lock()
                        .expect("capture callback mutex poisoned")
                        .take()
                    {
                        let _ = sender.send(result);
                    }
                });
                unsafe {
                    SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
                        &filter,
                        &configuration,
                        Some(&image_block),
                    );
                }
                Ok(())
            })();

            if let Err(error) = start_result
                && let Some(sender) = content_sender
                    .lock()
                    .expect("capture callback mutex poisoned")
                    .take()
            {
                let _ = sender.send(Err(error));
            }
        },
    );
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            false,
            false,
            &content_block,
        );
    }
    receiver
        .await
        .map_err(|_| AppError::MacOsCapture("capture callback was cancelled".into()))?
}

fn initialize_window_server() -> Result<(), AppError> {
    let marker = MainThreadMarker::new().ok_or_else(|| {
        AppError::MacOsCapture("macOS capture must be initialized on the main thread".into())
    })?;
    let application = NSApplication::sharedApplication(marker);
    application.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    Ok(())
}

fn require_macos_14() -> Result<(), AppError> {
    let supported =
        NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(NSOperatingSystemVersion {
            majorVersion: 14,
            minorVersion: 0,
            patchVersion: 0,
        });
    if supported {
        Ok(())
    } else {
        Err(AppError::MacOsCapture(
            "window capture requires macOS 14 or later".into(),
        ))
    }
}

fn window_scale(content: &SCShareableContent, window: &SCWindow) -> f64 {
    let frame = unsafe { window.frame() };
    unsafe { content.displays() }
        .iter()
        .max_by(|first, second| unsafe {
            intersection_area(first.frame(), frame)
                .total_cmp(&intersection_area(second.frame(), frame))
        })
        .map(|display| unsafe { display_scale(display.displayID(), display.width()) })
        .unwrap_or(1.0)
}

fn display_scale(display_id: u32, logical_width: isize) -> f64 {
    if logical_width <= 0 {
        return 1.0;
    }
    CGDisplayCopyDisplayMode(display_id)
        .map(|mode| CGDisplayMode::pixel_width(Some(&mode)) as f64 / logical_width as f64)
        .unwrap_or(1.0)
}

fn image_bytes(image: &CGImage) -> Result<(Vec<u8>, u32, u32, usize), AppError> {
    let width = CGImage::width(Some(image));
    let height = CGImage::height(Some(image));
    let stride = CGImage::bytes_per_row(Some(image));
    if CGImage::bits_per_pixel(Some(image)) != 32 || CGImage::bits_per_component(Some(image)) != 8 {
        return Err(AppError::InvalidImageData(
            "ScreenCaptureKit returned a non-BGRA image".into(),
        ));
    }
    let provider = CGImage::data_provider(Some(image))
        .ok_or_else(|| AppError::InvalidImageData("image has no data provider".into()))?;
    let data = CGDataProvider::data(Some(&provider))
        .ok_or_else(|| AppError::InvalidImageData("image provider has no data".into()))?;
    Ok((data.to_vec(), width as u32, height as u32, stride))
}

fn error_message(error: *mut NSError) -> String {
    unsafe { error.as_ref() }
        .map(|error| error.localizedDescription().to_string())
        .unwrap_or_else(|| "ScreenCaptureKit returned no result".into())
}

fn intersection_area(first: CGRect, second: CGRect) -> f64 {
    let width = ((first.origin.x + first.size.width).min(second.origin.x + second.size.width)
        - first.origin.x.max(second.origin.x))
    .max(0.0);
    let height = ((first.origin.y + first.size.height).min(second.origin.y + second.size.height)
        - first.origin.y.max(second.origin.y))
    .max(0.0);
    width * height
}

fn rect_approximately_equal(first: CGRect, second: CGRect) -> bool {
    (first.origin.x - second.origin.x).abs() < 1.0
        && (first.origin.y - second.origin.y).abs() < 1.0
        && (first.size.width - second.size.width).abs() < 1.0
        && (first.size.height - second.size.height).abs() < 1.0
}

struct CandidateAttributes<'a> {
    layer: isize,
    has_application: bool,
    pid: i32,
    own_pid: i32,
    title: &'a str,
    width: u32,
    height: u32,
    surface_active: bool,
}

fn is_capture_candidate(attributes: CandidateAttributes<'_>) -> bool {
    attributes.layer == 0
        && attributes.has_application
        && attributes.pid != attributes.own_pid
        && !attributes.title.is_empty()
        && attributes.width > 0
        && attributes.height > 0
        && attributes.surface_active
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactive_retained_surfaces_are_not_capture_candidates() {
        assert!(!is_capture_candidate(CandidateAttributes {
            layer: 0,
            has_application: true,
            pid: 42,
            own_pid: 7,
            title: "Old terminal",
            width: 1200,
            height: 800,
            surface_active: false,
        }));
    }

    #[test]
    fn active_normal_windows_are_capture_candidates() {
        assert!(is_capture_candidate(CandidateAttributes {
            layer: 0,
            has_application: true,
            pid: 42,
            own_pid: 7,
            title: "Terminal",
            width: 1200,
            height: 800,
            surface_active: true,
        }));
    }
}
