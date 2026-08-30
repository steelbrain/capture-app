use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DesktopInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WindowInfo {
    pub id: String,
    pub title: String,
    pub app_id: Option<String>,
    pub resource_name: String,
    pub resource_class: String,
    pub pid: i32,
    pub window_type: String,
    pub frame_geometry: Geometry,
    pub client_geometry: Geometry,
    pub buffer_geometry: Geometry,
    pub output: Option<String>,
    pub scale: f64,
    pub desktops: Vec<DesktopInfo>,
    pub activities: Vec<String>,
    pub active: bool,
    pub minimized: bool,
    pub fullscreen: bool,
    pub on_all_desktops: bool,
    pub keep_above: bool,
    pub keep_below: bool,
    pub hidden: bool,
    pub managed: bool,
    pub capture_protected: bool,
    pub capture_candidate: bool,
}

impl WindowInfo {
    pub fn application_identifier(&self) -> &str {
        self.app_id
            .as_deref()
            .filter(|value| !value.is_empty())
            .unwrap_or(&self.resource_class)
    }
}

#[derive(Debug, Serialize)]
pub struct CaptureResult {
    pub window_id: String,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub output: Option<PathBuf>,
}
