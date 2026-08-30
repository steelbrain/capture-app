use crate::cli::CaptureArgs;
use crate::error::AppError;
use crate::model::{CaptureResult, WindowInfo};

pub trait CaptureBackend {
    async fn list_windows(&self) -> Result<Vec<WindowInfo>, AppError>;
    async fn active_window_id(&self) -> Result<String, AppError>;
    async fn resolve_window_id(&self, target: &str) -> Result<String, AppError>;
    async fn capture_window(&self, id: &str, args: &CaptureArgs)
    -> Result<CaptureResult, AppError>;
}
