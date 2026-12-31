#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use iced::futures::{SinkExt, Stream, channel::mpsc::Sender};
use iced::widget::{Space, button, column, container, progress_bar, row, scrollable, text};
use iced::{Center, Color, Element, Fill, Font, Padding, Right, Size, Subscription, Task, Theme, window};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[path = "../styles.rs"]
#[allow(dead_code)]
mod styles;

const APP_ICON: &[u8] = include_bytes!("../../assets/icon.png");
const UPDATE_BASE_URL: &str = "https://cdn.kattosaur.us/catstrolith/binaries/";
const PRE_RELEASE_MESSAGE: &str = "Detected pre-release mode! If you're an user and you see this, it's bad!! Please report this as a bug at https://kattosaur.us/discord";

#[cfg(windows)]
const LAUNCHER_EXE_NAME: &str = "Catstrolith.exe";
#[cfg(not(windows))]
const LAUNCHER_EXE_NAME: &str = "catstrolith";

const REPLACE_RETRY_ATTEMPTS: usize = 12;
const REPLACE_RETRY_DELAY: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ReleaseId {
    Date(chrono::NaiveDate),
    Version(u32, u32, u32),
}

impl std::fmt::Display for ReleaseId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Date(date) => write!(formatter, "{}", date.format("%d.%m.%Y")),
            Self::Version(year, version, patch) => write!(formatter, "{year}.{version}.{patch}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct VersionedRelease {
    id: ReleaseId,
    file_name: String,
}

fn parse_release_id(value: &str) -> Option<ReleaseId> {
    if let Ok(date) = chrono::NaiveDate::parse_from_str(value, "%d.%m.%Y") {
        return Some(ReleaseId::Date(date));
    }
    let parts = value
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    (parts.len() == 3).then(|| ReleaseId::Version(parts[0], parts[1], parts[2]))
}

fn parse_release_file_name(file_name: &str) -> Option<VersionedRelease> {
    let version_text = file_name
        .strip_prefix("Catstrolith-")?
        .strip_suffix(".exe")?;
    let id = parse_release_id(version_text)?;
    Some(VersionedRelease {
        id,
        file_name: file_name.to_owned(),
    })
}

fn releases_in_listing(listing: &str) -> Vec<VersionedRelease> {
    let mut releases = Vec::new();
    let mut remaining = listing;
    while let Some(start) = remaining.find("Catstrolith-") {
        remaining = &remaining[start..];
        let Some(end) = remaining.find(".exe") else {
            break;
        };
        let file_name = &remaining[..end + 4];
        if let Some(release) = parse_release_file_name(file_name) {
            releases.push(release);
        }
        remaining = &remaining[end + 4..];
    }
    releases
}

fn is_newer_release(remote: &ReleaseId, local: &ReleaseId) -> bool {
    match (remote, local) {
        (ReleaseId::Date(remote), ReleaseId::Date(local)) => remote > local,
        (
            ReleaseId::Version(remote_y, remote_v, remote_p),
            ReleaseId::Version(local_y, local_v, local_p),
        ) => (remote_y, remote_v, remote_p) > (local_y, local_v, local_p),
        _ => true,
    }
}

#[derive(Clone, Debug)]
struct UpdaterConfig {
    launcher_pid: Option<u32>,
    launcher_path: PathBuf,
    current_version: Option<ReleaseId>,
    forward_args: Vec<OsString>,
}

fn launcher_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".catstrolith")
}

fn default_launcher_path() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(launcher_dir)
        .join("Programs")
        .join("Catstrolith")
        .join(LAUNCHER_EXE_NAME)
}

fn append_log(message: &str) {
    let logs_dir = launcher_dir().join("logs");
    let _ = std::fs::create_dir_all(&logs_dir);
    let path = logs_dir.join("updater.log");
    let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "[{timestamp}] {message}");
    }
}

fn read_theme_name() -> String {
    let conf_path = launcher_dir().join("catstrolith.conf");
    std::fs::read_to_string(conf_path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("theme").and_then(|t| t.as_str()).map(String::from))
        .unwrap_or_else(|| "Katto".to_owned())
}

fn version_file_path(target_exe: &Path) -> PathBuf {
    target_exe
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("Catstrolith.version")
}

fn parse_args() -> UpdaterConfig {
    let mut args = std::env::args_os().skip(1);
    let mut launcher_pid = None;
    let mut launcher_path = None;
    let mut current_version = None;
    let mut forward_args = Vec::new();

    while let Some(arg) = args.next() {
        if arg == "--" {
            forward_args.extend(args);
            break;
        } else if arg == "--pid" {
            if let Some(value) = args.next() {
                launcher_pid = value.to_string_lossy().parse::<u32>().ok();
            }
        } else if arg == "--launcher" {
            if let Some(value) = args.next() {
                launcher_path = Some(PathBuf::from(value));
            }
        } else if arg == "--version" {
            if let Some(value) = args.next() {
                current_version = parse_release_id(value.to_string_lossy().trim());
            }
        }
    }

    let launcher_path = launcher_path.unwrap_or_else(default_launcher_path);
    if current_version.is_none() {
        current_version = std::fs::read_to_string(version_file_path(&launcher_path))
            .ok()
            .and_then(|text| parse_release_id(text.trim()));
    }

    UpdaterConfig {
        launcher_pid,
        launcher_path,
        current_version,
        forward_args,
    }
}

fn is_retryable_fs_error(error: &std::io::Error) -> bool {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        return true;
    }
    matches!(error.raw_os_error(), Some(5) | Some(32) | Some(33))
}

fn format_fs_error(action: &str, path: &Path, error: &std::io::Error) -> String {
    if let Some(code) = error.raw_os_error() {
        format!("{action} '{}': {error} (OS error {code})", path.display())
    } else {
        format!("{action} '{}': {error}", path.display())
    }
}

fn retry_fs_op<F>(
    action: &str,
    path: &Path,
    attempts: usize,
    delay: Duration,
    mut op: F,
) -> Result<(), String>
where
    F: FnMut() -> std::io::Result<()>,
{
    let mut last_error = None;
    for attempt in 0..attempts.max(1) {
        match op() {
            Ok(()) => return Ok(()),
            Err(error) => {
                let retryable = is_retryable_fs_error(&error);
                last_error = Some(error);
                if !retryable || attempt + 1 >= attempts.max(1) {
                    break;
                }
                std::thread::sleep(delay);
            }
        }
    }
    let error = last_error.expect("at least one attempt runs");
    Err(format_fs_error(action, path, &error))
}

fn spawn_launcher(exe_path: &Path, args: &[OsString]) -> Result<(), String> {
    let mut command = std::process::Command::new(exe_path);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format_fs_error("Could not start launcher", exe_path, &error))
}

#[cfg(windows)]
fn close_and_wait_for_process(pid: u32) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, WAIT_OBJECT_0};
    use windows_sys::core::BOOL;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
    };

    unsafe extern "system" fn send_close_to_pid(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let target_pid = lparam as u32;
        let mut window_pid = 0_u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut window_pid);
            if window_pid == target_pid {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
        1
    }

    if pid == std::process::id() {
        return Ok(());
    }

    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid);
        if handle.is_null() {
            // Process is already gone.
            return Ok(());
        }

        // First ask windows owned by the launcher to close cleanly.
        EnumWindows(Some(send_close_to_pid), pid as LPARAM);

        let waited = WaitForSingleObject(handle, 3000);
        if waited != WAIT_OBJECT_0 {
            // If it stayed alive (e.g. hidden to tray or busy), force-terminate it.
            let _ = TerminateProcess(handle, 0);
            let forced_wait = WaitForSingleObject(handle, 5000);
            if forced_wait != WAIT_OBJECT_0 {
                CloseHandle(handle);
                return Err(format!(
                    "Timed out waiting for launcher process (PID {pid}) to exit."
                ));
            }
        }

        CloseHandle(handle);
    }

    Ok(())
}

#[cfg(not(windows))]
fn close_and_wait_for_process(pid: u32) -> Result<(), String> {
    if pid == std::process::id() {
        return Ok(());
    }
    let _ = std::process::Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status();
    for _ in 0..30 {
        let alive = std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .is_ok_and(|s| s.success());
        if !alive {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = std::process::Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status();
    for _ in 0..50 {
        let alive = std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .is_ok_and(|s| s.success());
        if !alive {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!(
        "Timed out waiting for launcher process (PID {pid}) to exit."
    ))
}

fn cleanup_old_backups(target_dir: &Path) {
    let base_name = format!("{LAUNCHER_EXE_NAME}.old");
    if let Ok(entries) = std::fs::read_dir(target_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == base_name || name.starts_with(&format!("{base_name}.")) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

fn choose_backup_path(target_dir: &Path) -> PathBuf {
    let default_backup = target_dir.join(format!("{LAUNCHER_EXE_NAME}.old"));
    if default_backup.exists() {
        if std::fs::remove_file(&default_backup).is_ok() {
            return default_backup;
        }
        let stamp = chrono::Local::now().format("%Y%m%d%H%M%S%3f");
        return target_dir.join(format!("{LAUNCHER_EXE_NAME}.old.{stamp}"));
    }
    default_backup
}

fn replace_executable_with_rollback(target: &Path, staging: &Path) -> Result<(), String> {
    let target_dir = target.parent().unwrap_or_else(|| Path::new("."));
    cleanup_old_backups(target_dir);

    let had_target = target.exists();
    let backup = choose_backup_path(target_dir);

    if had_target {
        if let Err(err) = retry_fs_op(
            "Access denied moving existing launcher to backup",
            target,
            REPLACE_RETRY_ATTEMPTS,
            REPLACE_RETRY_DELAY,
            || std::fs::rename(target, &backup),
        ) {
            let _ = std::fs::remove_file(staging);
            return Err(err);
        }
    }

    if let Err(err) = retry_fs_op(
        "Access denied installing updated launcher to",
        target,
        REPLACE_RETRY_ATTEMPTS,
        REPLACE_RETRY_DELAY,
        || std::fs::rename(staging, target),
    ) {
        if had_target && backup.exists() {
            let rollback = retry_fs_op(
                "Could not restore previous launcher at",
                target,
                REPLACE_RETRY_ATTEMPTS,
                REPLACE_RETRY_DELAY,
                || std::fs::rename(&backup, target),
            );
            if let Err(rollback_err) = rollback {
                let _ = std::fs::remove_file(staging);
                return Err(format!("{err}\nRollback also failed: {rollback_err}"));
            }
        }
        let _ = std::fs::remove_file(staging);
        return Err(err);
    }

    // Best-effort cleanup of the backup after the new binary is safely in place.
    let _ = std::fs::remove_file(&backup);
    Ok(())
}

async fn find_latest_release(
    client: &reqwest::Client,
    current_version: Option<&ReleaseId>,
) -> Result<Option<VersionedRelease>, String> {
    if let Ok(response) = client
        .get(format!("{UPDATE_BASE_URL}latest.txt"))
        .send()
        .await
    {
        if response.status().is_success() {
            let text = response.text().await.unwrap_or_default();
            let name = text.lines().map(str::trim).find(|line| !line.is_empty());
            if let Some(release) = name.and_then(parse_release_file_name) {
                return Ok(Some(release));
            }
        }
    }

    let listing_response = client
        .get(UPDATE_BASE_URL)
        .send()
        .await
        .map_err(|error| format!("Could not reach update server: {error}"))?;
    if listing_response.status().is_success() {
        let listing = listing_response
            .text()
            .await
            .map_err(|error| format!("Could not read update listing: {error}"))?;
        if let Some(release) = releases_in_listing(&listing)
            .into_iter()
            .max_by_key(|release| release.id.clone())
        {
            return Ok(Some(release));
        }
    }

    if let Some(ver) = current_version {
        let file_name = format!("Catstrolith-{ver}.exe");
        let response = client
            .get(format!("{UPDATE_BASE_URL}{file_name}"))
            .send()
            .await
            .map_err(|error| format!("Could not check current release on server: {error}"))?;
        if response.status().is_success() {
            return Ok(parse_release_file_name(&file_name));
        } else if response.status().as_u16() == 404 {
            return Ok(None);
        } else {
            return Err(format!("Update server returned {}", response.status()));
        }
    }

    Err("Could not determine the latest Catstrolith release.".to_owned())
}

#[derive(Debug, Clone)]
enum UpdateOutcome {
    UpToDate,
    Updated,
}

#[derive(Debug, Clone)]
enum Message {
    Progress {
        title: String,
        label: String,
        value: f32,
    },
    Tick,
    Finished(Result<UpdateOutcome, String>),
    Close,
}

async fn send_progress(
    out: &mut Sender<Message>,
    title: impl Into<String>,
    label: impl Into<String>,
    value: f32,
) {
    let _ = out
        .send(Message::Progress {
            title: title.into(),
            label: label.into(),
            value: value.clamp(0.0, 1.0),
        })
        .await;
}

fn run_update_stream(config: UpdaterConfig) -> impl Stream<Item = Message> {
    iced::stream::channel(64, async move |mut out: Sender<Message>| {
        let result = run_update(&config, &mut out).await;
        let _ = out.send(Message::Finished(result)).await;
    })
}

async fn run_update(
    config: &UpdaterConfig,
    out: &mut Sender<Message>,
) -> Result<UpdateOutcome, String> {
    send_progress(
        out,
        "Checking For Updates",
        "Connecting to update server...",
        0.05,
    )
    .await;

    let target = config.launcher_path.clone();
    let target_dir = target
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    // Best-effort cleanup of stale .old files before checking; never fail here.
    cleanup_old_backups(&target_dir);

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|error| format!("Could not initialize HTTP client: {error}"))?;

    let Some(remote) = find_latest_release(&client, config.current_version.as_ref()).await? else {
        append_log(PRE_RELEASE_MESSAGE);
        send_progress(out, "Up to date", "No updates found.", 1.0).await;
        return Ok(UpdateOutcome::UpToDate);
    };

    let needs_download = !target.is_file()
        || config
            .current_version
            .as_ref()
            .is_none_or(|local| is_newer_release(&remote.id, local));

    if !needs_download {
        append_log(&format!(
            "Launcher is already up to date ({}).",
            remote.id
        ));
        send_progress(out, "Up to date", "Catstrolith is up to date.", 1.0).await;
        tokio::time::sleep(Duration::from_millis(250)).await;
        return Ok(UpdateOutcome::UpToDate);
    }

    append_log(&format!(
        "Update available: {} (current: {:?}). Target: {}",
        remote.file_name,
        config.current_version,
        target.display()
    ));

    send_progress(
        out,
        "Downloading Update",
        format!("Downloading {}...", remote.file_name),
        0.12,
    )
    .await;

    std::fs::create_dir_all(&target_dir)
        .map_err(|error| format_fs_error("Could not create folder", &target_dir, &error))?;

    let download_url = format!("{UPDATE_BASE_URL}{}", remote.file_name);
    let mut response = client
        .get(&download_url)
        .send()
        .await
        .map_err(|error| format!("Update download failed: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("Update download returned {}", response.status()));
    }

    let total_bytes = response.content_length();
    let mut bytes = Vec::with_capacity(total_bytes.unwrap_or(0) as usize);
    let mut last_percent = 0_u64;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("Update download interrupted: {error}"))?
    {
        bytes.extend_from_slice(&chunk);
        if let Some(total) = total_bytes.filter(|&t| t > 0) {
            let pct = ((bytes.len() as u64 * 100) / total).min(100);
            if pct > last_percent {
                last_percent = pct;
                let progress = 0.12 + 0.72 * (pct as f32 / 100.0);
                send_progress(
                    out,
                    "Downloading Update",
                    format!("Downloading {} ({pct}%)...", remote.file_name),
                    progress,
                )
                .await;
            }
        }
    }

    #[cfg(windows)]
    if !bytes.starts_with(b"MZ") {
        return Err("Update download is not a valid Windows executable.".to_owned());
    }

    send_progress(out, "Preparing Update", "Saving downloaded update...", 0.86).await;

    let staging = target_dir.join(format!("{LAUNCHER_EXE_NAME}.download"));
    {
        let mut file = std::fs::File::create(&staging)
            .map_err(|error| format_fs_error("Could not create staging file", &staging, &error))?;
        file.write_all(&bytes)
            .map_err(|error| format_fs_error("Could not write staging file", &staging, &error))?;
        file.sync_all()
            .map_err(|error| format_fs_error("Could not flush staging file", &staging, &error))?;
        // File handle is dropped here so the updater holds zero locks on staging.
    }

    // Only close the launcher AFTER the update has been downloaded and verified.
    let mut closed_launcher = false;
    if let Some(pid) = config.launcher_pid {
        send_progress(out, "Installing Update", "Closing Catstrolith...", 0.90).await;
        append_log(&format!("Closing launcher process PID {pid}..."));
        if let Err(err) = close_and_wait_for_process(pid) {
            let _ = std::fs::remove_file(&staging);
            return Err(err);
        }
        closed_launcher = true;
    }

    send_progress(
        out,
        "Installing Update",
        "Replacing launcher executable...",
        0.94,
    )
    .await;

    if let Err(err) = replace_executable_with_rollback(&target, &staging) {
        append_log(&format!("Update install failed: {err}"));
        if closed_launcher && target.is_file() {
            append_log("Reopening existing launcher after failed install.");
            let _ = spawn_launcher(&target, &config.forward_args);
        }
        return Err(err);
    }

    // Best-effort version marker write after successful swap.
    let version_path = version_file_path(&target);
    let _ = retry_fs_op(
        "Could not write version file",
        &version_path,
        4,
        Duration::from_millis(150),
        || std::fs::write(&version_path, remote.id.to_string()),
    );

    send_progress(out, "Installing Update", "Restarting Catstrolith...", 0.99).await;
    append_log(&format!(
        "Installed update {} to {}. Restarting launcher...",
        remote.file_name,
        target.display()
    ));

    spawn_launcher(&target, &config.forward_args)?;

    send_progress(out, "Update Complete", "Starting Catstrolith...", 1.0).await;
    Ok(UpdateOutcome::Updated)
}

struct UpdaterApp {
    title: String,
    label: String,
    progress: f32,
    started: Instant,
    now: Instant,
    error: Option<String>,
    theme_name: String,
}

impl UpdaterApp {
    fn boot() -> (Self, Task<Message>) {
        let config = parse_args();
        append_log(&format!(
            "Updater started (pid={}, launcher={}, version={:?}).",
            config
                .launcher_pid
                .map(|p| p.to_string())
                .unwrap_or_else(|| "none".to_owned()),
            config.launcher_path.display(),
            config.current_version
        ));
        let now = Instant::now();
        let app = Self {
            title: "Checking For Updates".to_owned(),
            label: "Connecting to update server...".to_owned(),
            progress: 0.05,
            started: now,
            now,
            error: None,
            theme_name: read_theme_name(),
        };
        let task = Task::run(run_update_stream(config), |msg| msg);
        (app, task)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Progress {
                title,
                label,
                value,
            } => {
                self.title = title;
                self.label = label;
                self.progress = value;
            }
            Message::Tick => {
                self.now = Instant::now();
            }
            Message::Finished(Ok(_)) => {
                return iced::exit();
            }
            Message::Finished(Err(error)) => {
                append_log(&format!("Update error shown to user: {error}"));
                self.title = "Update Failed".to_owned();
                self.label = error.clone();
                self.error = Some(error);
                return window::latest()
                    .and_then(|id| window::resize(id, Size::new(460.0, 220.0)));
            }
            Message::Close => {
                return iced::exit();
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        if self.error.is_some() {
            Subscription::none()
        } else {
            iced::time::every(Duration::from_millis(40)).map(|_| Message::Tick)
        }
    }

    fn theme(&self) -> Theme {
        let mut palette = iced::theme::Palette::DARK;
        palette.primary = match self.theme_name.as_str() {
            "Ocean" => iced::color!(0x4e9bd1),
            "Forest" => iced::color!(0x5eaa78),
            "Rose" => iced::color!(0xd45f83),
            "Sunset" => iced::color!(0xe07b55),
            "Katto" => iced::color!(0x8b70d6),
            "Amethyst" => iced::color!(0x9c68b3),
            _ => iced::color!(0x8b70d6),
        };
        Theme::custom(self.theme_name.clone(), palette)
    }

    fn view(&self) -> Element<'_, Message> {
        if let Some(error) = &self.error {
            return container(
                column![
                    text(&self.title).size(16).font(semibold()),
                    scrollable(
                        text(error)
                            .size(12)
                            .style(|_| text::Style {
                                color: Some(Color::from_rgba8(240, 240, 245, 0.88)),
                            })
                            .width(Fill),
                    )
                    .height(Fill)
                    .style(styles::scrollable_style),
                    text("The current version of Catstrolith remains usable.")
                        .size(11)
                        .style(|_| text::Style {
                            color: Some(Color::from_rgba8(200, 200, 210, 0.65)),
                        }),
                    container(
                        button(text("Close").font(Font::with_name("Quicksand")))
                            .padding([7, 16])
                            .on_press(Message::Close)
                            .style(styles::primary_button),
                    )
                    .width(Fill)
                    .align_x(Right),
                ]
                .spacing(10)
                .width(Fill)
                .height(Fill),
            )
            .width(Fill)
            .height(Fill)
            .padding(Padding::from([16, 18]))
            .style(|_| container::Style {
                background: Some(Color::from_rgba8(27, 29, 34, 1.0).into()),
                ..container::Style::default()
            })
            .into();
        }

        let clamped = self.progress.clamp(0.0, 1.0);
        let pulse = 0.5 + 0.5 * (self.now.duration_since(self.started).as_secs_f32() * 4.0).sin();
        let filled_portions = (clamped * 1000.0).round() as u16;
        let empty_portions = 1000_u16.saturating_sub(filled_portions);
        let bar: Element<'_, Message> = if filled_portions == 0 {
            progress_bar(0.0..=1.0, clamped).girth(7).into()
        } else {
            container(
                row![
                    container(Space::new())
                        .width(iced::Length::FillPortion(filled_portions.max(1)))
                        .height(Fill)
                        .style(styles::progress_fill(pulse)),
                    container(Space::new())
                        .width(iced::Length::FillPortion(empty_portions.max(1)))
                        .height(Fill),
                ]
                .width(Fill)
                .height(Fill),
            )
            .width(Fill)
            .height(7)
            .clip(true)
            .style(|_| container::Style {
                background: Some(Color::from_rgba8(255, 255, 255, 0.18).into()),
                border: iced::border::rounded(4),
                ..container::Style::default()
            })
            .into()
        };

        container(
            column![
                text(&self.title).size(16).font(semibold()),
                text(&self.label)
                    .size(12)
                    .style(|_| text::Style {
                        color: Some(Color::from_rgba8(255, 255, 255, 0.78)),
                    })
                    .width(Fill),
                Space::new().height(Fill),
                row![
                    bar,
                    text(format!("{}%", (clamped * 100.0).round() as u32))
                        .size(12)
                        .width(42)
                        .align_x(Right),
                ]
                .spacing(12)
                .align_y(Center),
            ]
            .spacing(6)
            .width(Fill)
            .height(Fill),
        )
        .width(Fill)
        .height(Fill)
        .padding(Padding::from([14, 16]))
        .style(|_| container::Style {
            background: Some(Color::from_rgba8(27, 29, 34, 1.0).into()),
            ..container::Style::default()
        })
        .into()
    }
}

fn semibold() -> Font {
    Font {
        weight: iced::font::Weight::Semibold,
        ..Font::with_name("Montserrat")
    }
}

fn main() -> iced::Result {
    let icon = image::load_from_memory(APP_ICON).ok().and_then(|i| {
        let i = i.to_rgba8();
        let (w, h) = i.dimensions();
        window::icon::from_rgba(i.into_raw(), w, h).ok()
    });
    let settings = window::Settings {
        size: Size::new(410.0, 136.0),
        min_size: Some(Size::new(390.0, 132.0)),
        resizable: false,
        decorations: true,
        transparent: false,
        position: window::Position::Centered,
        level: window::Level::AlwaysOnTop,
        exit_on_close_request: true,
        icon,
        ..Default::default()
    };
    iced::application(UpdaterApp::boot, UpdaterApp::update, UpdaterApp::view)
        .title("Catstrolith Updater")
        .theme(UpdaterApp::theme)
        .subscription(UpdaterApp::subscription)
        .window(settings)
        .font(include_bytes!("../../assets/fonts/Montserrat-VariableFont_wght.ttf").as_slice())
        .font(include_bytes!("../../assets/fonts/Quicksand-VariableFont_wght.ttf").as_slice())
        .default_font(Font::with_name("Montserrat"))
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versioned_releases_from_latest_txt_and_listings() {
        let parsed = parse_release_file_name("Catstrolith-26.15.1.exe").unwrap();
        assert_eq!(parsed.id, ReleaseId::Version(26, 15, 1));
        assert_eq!(parsed.file_name, "Catstrolith-26.15.1.exe");
        assert_eq!(
            parse_release_file_name("Catstrolith-23.12.2026.exe")
                .unwrap()
                .id,
            ReleaseId::Date(chrono::NaiveDate::from_ymd_opt(2026, 12, 23).unwrap())
        );
        assert!(parse_release_file_name("Catstrolith-Installer.exe").is_none());
        assert!(parse_release_file_name("Catstrolith.exe").is_none());
        assert!(parse_release_file_name("Catstrolith-26.15.exe").is_none());
        let listing =
            "<a href=\"Catstrolith-26.15.0.exe\">x</a> <a href=\"Catstrolith-26.15.1.exe\">y</a>";
        let newest = releases_in_listing(listing)
            .into_iter()
            .max_by_key(|release| release.id.clone())
            .unwrap();
        assert_eq!(newest.file_name, "Catstrolith-26.15.1.exe");
    }

    #[test]
    fn compares_release_versions() {
        let v1 = ReleaseId::Version(26, 15, 1);
        let v2 = ReleaseId::Version(26, 15, 2);
        assert!(is_newer_release(&v2, &v1));
        assert!(!is_newer_release(&v1, &v2));
        assert!(!is_newer_release(&v1, &v1));
    }

    #[test]
    fn retry_reports_denied_file_path() {
        let path = Path::new("C:\\Apps\\Catstrolith\\Catstrolith.exe");
        let mut attempts = 0;
        let err = retry_fs_op(
            "Access denied installing updated launcher to",
            path,
            3,
            Duration::from_millis(1),
            || {
                attempts += 1;
                Err(std::io::Error::from_raw_os_error(5))
            },
        )
        .unwrap_err();
        assert_eq!(attempts, 3);
        assert!(err.contains(&path.display().to_string()));
        assert!(err.contains("OS error 5"));
    }

    #[test]
    fn replaces_executable_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join(LAUNCHER_EXE_NAME);
        let staging = dir.path().join(format!("{LAUNCHER_EXE_NAME}.download"));
        std::fs::write(&target, b"old-binary").unwrap();
        std::fs::write(&staging, b"new-binary").unwrap();

        replace_executable_with_rollback(&target, &staging).unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"new-binary");
        assert!(!staging.exists());
    }
}
