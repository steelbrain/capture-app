use std::fs::File;
use std::io::Write;
use std::sync::Mutex;
use std::time::Duration;

use tempfile::NamedTempFile;
use tokio::sync::oneshot;
use uuid::Uuid;
use zbus::{Connection, Proxy};

use crate::error::AppError;
use crate::model::{CaptureResult, WindowInfo};
use crate::{backend::CaptureBackend, capture, cli::CaptureArgs};

const KWIN_SERVICE: &str = "org.kde.KWin";
const SCRIPTING_PATH: &str = "/Scripting";
const SCRIPTING_INTERFACE: &str = "org.kde.kwin.Scripting";
const COLLECTOR_PATH: &str = "/ai/aneesiqbal/CaptureApp/Collector";
const COLLECTOR_INTERFACE: &str = "ai.aneesiqbal.CaptureApp.Collector1";

pub struct KwinBackend<'a> {
    connection: &'a Connection,
}

impl<'a> KwinBackend<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }
}

impl CaptureBackend for KwinBackend<'_> {
    async fn list_windows(&self) -> Result<Vec<WindowInfo>, AppError> {
        list_windows(self.connection).await
    }

    async fn active_window_id(&self) -> Result<String, AppError> {
        active_window_id(self.connection).await
    }

    async fn resolve_window_id(&self, target: &str) -> Result<String, AppError> {
        resolve_window_id(self.connection, target).await
    }

    async fn capture_window(
        &self,
        id: &str,
        args: &CaptureArgs,
    ) -> Result<CaptureResult, AppError> {
        capture::capture_window(self.connection, id, args).await
    }
}

struct Collector {
    sender: Mutex<Option<oneshot::Sender<String>>>,
}

#[zbus::interface(name = "ai.aneesiqbal.CaptureApp.Collector1")]
impl Collector {
    async fn submit(&self, json: &str) -> bool {
        self.sender
            .lock()
            .expect("collector mutex poisoned")
            .take()
            .is_some_and(|sender| sender.send(json.to_owned()).is_ok())
    }
}

pub async fn list_windows(connection: &Connection) -> Result<Vec<WindowInfo>, AppError> {
    let (sender, receiver) = oneshot::channel();
    connection
        .object_server()
        .at(
            COLLECTOR_PATH,
            Collector {
                sender: Mutex::new(Some(sender)),
            },
        )
        .await?;

    let result = list_windows_inner(connection, receiver).await;
    let _ = connection
        .object_server()
        .remove::<Collector, _>(COLLECTOR_PATH)
        .await;
    result
}

async fn list_windows_inner(
    connection: &Connection,
    receiver: oneshot::Receiver<String>,
) -> Result<Vec<WindowInfo>, AppError> {
    let unique_name = connection
        .unique_name()
        .ok_or_else(|| AppError::UnsupportedKwin("D-Bus connection has no unique name".into()))?;
    let plugin_name = format!("capture-app-{}", Uuid::new_v4().simple());
    let mut script_file = NamedTempFile::new()?;
    write_enumerator_script(script_file.as_file_mut(), unique_name.as_str())?;
    script_file.flush()?;

    let scripting = Proxy::new(
        connection,
        KWIN_SERVICE,
        SCRIPTING_PATH,
        SCRIPTING_INTERFACE,
    )
    .await
    .map_err(|error| AppError::UnsupportedKwin(error.to_string()))?;

    let script_id: i32 = scripting
        .call(
            "loadScript",
            &(
                script_file.path().to_string_lossy().as_ref(),
                plugin_name.as_str(),
            ),
        )
        .await?;
    if script_id < 0 {
        return Err(AppError::UnsupportedKwin(
            "KWin refused to load the transient enumerator".into(),
        ));
    }

    let script_path = format!("/Scripting/Script{script_id}");
    let run_result = async {
        let script = Proxy::new(
            connection,
            KWIN_SERVICE,
            script_path.as_str(),
            "org.kde.kwin.Script",
        )
        .await?;
        let _: () = script.call("run", &()).await?;
        Ok::<_, zbus::Error>(())
    }
    .await;

    if let Err(error) = run_result {
        let _: Result<bool, _> = scripting
            .call("unloadScript", &(plugin_name.as_str(),))
            .await;
        return Err(error.into());
    }

    let payload = tokio::time::timeout(Duration::from_secs(5), receiver).await;

    let _: Result<bool, _> = scripting
        .call("unloadScript", &(plugin_name.as_str(),))
        .await;

    let payload = payload
        .map_err(|_| AppError::EnumerationTimeout)?
        .map_err(|_| AppError::EnumerationTimeout)?;

    serde_json::from_str(&payload).map_err(|error| AppError::InvalidWindowData(error.to_string()))
}

pub async fn active_window_id(connection: &Connection) -> Result<String, AppError> {
    let windows = list_windows(connection).await?;
    windows
        .into_iter()
        .find(|window| window.active)
        .map(|window| window.id)
        .ok_or(AppError::NoActiveWindow)
}

pub async fn resolve_window_id(connection: &Connection, target: &str) -> Result<String, AppError> {
    if let Ok(id) = Uuid::parse_str(target) {
        return Ok(id.hyphenated().to_string());
    }

    let windows = list_windows(connection).await?;
    select_unique_app_id(
        target,
        windows
            .iter()
            .filter(|window| window.capture_candidate)
            .map(|window| (window.id.as_str(), window.application_identifier())),
    )
}

fn select_unique_app_id<'a>(
    app: &str,
    candidates: impl Iterator<Item = (&'a str, &'a str)>,
) -> Result<String, AppError> {
    let matches: Vec<&str> = candidates
        .filter_map(|(id, candidate_app)| (candidate_app == app).then_some(id))
        .collect();

    match matches.as_slice() {
        [] => Err(AppError::AppNotFound(app.to_owned())),
        [id] => Ok((*id).to_owned()),
        _ => Err(AppError::AmbiguousApp {
            app: app.to_owned(),
            count: matches.len(),
        }),
    }
}

fn write_enumerator_script(file: &mut File, destination: &str) -> Result<(), std::io::Error> {
    let destination = serde_json::to_string(destination).expect("D-Bus name is JSON-safe");
    let script = format!(
        r#"
function geometry(rect) {{
    return {{
        x: Math.round(rect.x),
        y: Math.round(rect.y),
        width: Math.round(rect.width),
        height: Math.round(rect.height)
    }};
}}

function typeOf(window) {{
    if (window.desktopWindow) return "desktop";
    if (window.dock) return "dock";
    if (window.toolbar) return "toolbar";
    if (window.menu) return "menu";
    if (window.normalWindow) return "normal";
    if (window.dialog) return "dialog";
    if (window.splash) return "splash";
    if (window.utility) return "utility";
    if (window.dropdownMenu) return "dropdown-menu";
    if (window.popupMenu) return "popup-menu";
    if (window.tooltip) return "tooltip";
    if (window.notification) return "notification";
    if (window.criticalNotification) return "critical-notification";
    if (window.appletPopup) return "applet-popup";
    if (window.onScreenDisplay) return "osd";
    return "unknown";
}}

const windows = workspace.stackingOrder.map(function(window) {{
    const special = window.specialWindow || window.popupWindow || window.desktopWindow || window.dock;
    const captureProtected = window.excludeFromCapture === true;
    return {{
        id: window.internalId.toString().replace(/[{{}}]/g, ""),
        title: window.caption,
        app_id: window.desktopFileName || null,
        resource_name: window.resourceName,
        resource_class: window.resourceClass,
        pid: window.pid,
        window_type: typeOf(window),
        frame_geometry: geometry(window.frameGeometry),
        client_geometry: geometry(window.clientGeometry),
        buffer_geometry: geometry(window.bufferGeometry),
        output: window.output ? window.output.name : null,
        scale: window.output ? window.output.devicePixelRatio : 1.0,
        desktops: window.desktops.map(function(desktop) {{
            return {{ id: desktop.id, name: desktop.name }};
        }}),
        activities: window.activities,
        active: window.active,
        minimized: window.minimized,
        fullscreen: window.fullScreen,
        on_all_desktops: window.onAllDesktops,
        keep_above: window.keepAbove,
        keep_below: window.keepBelow,
        hidden: window.hidden,
        managed: window.managed,
        capture_protected: captureProtected,
        capture_candidate: window.managed && !window.deleted && !special && !captureProtected
    }};
}});

callDBus({destination}, "{COLLECTOR_PATH}", "{COLLECTOR_INTERFACE}", "Submit", JSON.stringify(windows));
"#
    );
    file.write_all(script.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_script_escapes_the_destination() {
        let mut file = tempfile::tempfile().unwrap();
        write_enumerator_script(&mut file, ":1.42").unwrap();
        use std::io::{Read, Seek, SeekFrom};
        file.seek(SeekFrom::Start(0)).unwrap();
        let mut script = String::new();
        file.read_to_string(&mut script).unwrap();
        assert!(script.contains("callDBus(\":1.42\""));
    }

    #[test]
    fn selects_a_unique_application_window() {
        let candidates = [
            ("first", "org.example.First"),
            ("second", "org.example.Second"),
        ];
        assert_eq!(
            select_unique_app_id("org.example.Second", candidates.into_iter()).unwrap(),
            "second"
        );
    }

    #[test]
    fn rejects_an_application_without_a_window() {
        let error = select_unique_app_id("org.example.Missing", std::iter::empty()).unwrap_err();
        assert!(matches!(error, AppError::AppNotFound(_)));
    }

    #[test]
    fn rejects_an_application_with_multiple_windows() {
        let candidates = [("first", "org.example.App"), ("second", "org.example.App")];
        let error = select_unique_app_id("org.example.App", candidates.into_iter()).unwrap_err();
        assert!(matches!(error, AppError::AmbiguousApp { count: 2, .. }));
    }
}
