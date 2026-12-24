#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_4, PI};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use iced::animation::{Animation, Easing};
use iced::time::Instant;
use iced::widget::text::Wrapping;
use iced::widget::{
    Space, button, checkbox, column, container, image, mouse_area, opaque, pick_list, row,
    scrollable, stack, svg, text, text_input, toggler,
};
use iced::{
    Bottom, Center, Color, ContentFit, Element, Fill, Left, Length, Padding, Radians, Right,
    Rotation, Size, Subscription, Task, Theme, Top, window,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

mod appearance;
mod instance_import;
mod mod_browser;
mod modpack_import;
mod secure_store;
mod styles;

const INSTANCE_ICON: &[u8] = include_bytes!("../assets/instance_inverted.png");
const DEFAULT_INSTANCE_ICON: &[u8] = include_bytes!("../assets/pack.png");
const APPEARANCE_ICON: &[u8] = include_bytes!("../assets/appareance.png");
const APP_ICON: &[u8] = include_bytes!("../assets/icon.png");
const MINIMIZE_ICON: &[u8] = include_bytes!("../assets/window/minimize.svg");
const MAXIMIZE_ICON: &[u8] = include_bytes!("../assets/window/maximize.svg");
const CLOSE_ICON: &[u8] = include_bytes!("../assets/window/close.svg");
const FORWARD_ICON: &[u8] = include_bytes!("../assets/window/forward.svg");
const SETTINGS_ICON: &[u8] = include_bytes!("../assets/settings.png");
const EXPLORE_ICON: &[u8] = include_bytes!("../assets/compass.png");
const FABRIC_API_PROJECT_ID: &str = "P7dR8mSH";
const MICROSOFT_CLIENT_ID: &str = "59544aa8-b37a-46ea-81a1-7ecb58edd66c";
const MICROSOFT_SCOPE: &str = "XboxLive.signin offline_access";
const MICROSOFT_TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";



static MINECRAFT_EXITED: AtomicBool = AtomicBool::new(false);

const TEXTURE: &[u8] = include_bytes!("../assets/texture.png");
const TEXTURE_OPACITY: f32 = 0.0;

const TABS: [&str; 4] = ["Play", "Appearance", "Explore mods", "Configuration"];
const SIDEBAR_COLLAPSED: f32 = 58.0;
const SIDEBAR_EXPANDED: f32 = 231.0;
const NAV_BUTTON_HEIGHT: f32 = 44.0;
const NAV_SPACING: f32 = 15.0;
const WINDOW_RADIUS: f32 = 14.0;
const TITLEBAR_HEIGHT: f32 = 52.0;
const THEME_PALETTES: [&str; 6] = ["Katto", "Ocean", "Forest", "Rose", "Sunset", "Amethyst"];

struct Presence<T> {
    shown: Option<T>,
    anim: Animation<bool>,
}

impl<T: Clone + PartialEq> Presence<T> {
    fn new() -> Self {
        Self {
            shown: None,
            anim: transition(220),
        }
    }

    fn sync(&mut self, target: Option<T>, now: Instant) {
        match target {
            Some(value) => {
                if !self.anim.value() || self.shown.as_ref() != Some(&value) {
                    self.anim = transition(220);
                    self.anim.go_mut(true, now);
                    self.shown = Some(value);
                }
            }
            None => {
                if self.anim.value() {
                    self.anim.go_mut(false, now);
                }
            }
        }
    }

    fn visible(&self, now: Instant) -> Option<(&T, f32)> {
        if !self.anim.value() && !self.anim.is_animating(now) {
            return None;
        }
        let progress = self.anim.interpolate(0.0, 1.0, now);
        self.shown.as_ref().map(|value| (value, progress))
    }
}


struct CardAnim {
    hover: Animation<bool>,
    presence: Animation<bool>,
}

impl CardAnim {
    fn settled() -> Self {
        Self {
            hover: transition(160),
            presence: Animation::new(true)
                .duration(Duration::from_millis(280))
                .easing(Easing::EaseOutCubic),
        }
    }
}

fn transition(millis: u64) -> Animation<bool> {
    Animation::new(false)
        .duration(Duration::from_millis(millis))
        .easing(Easing::EaseOutCubic)
}

struct App {
    name: String,
    settings: LauncherSettings,
    ram_input: String,
    settings_error: String,
    import_status: String,
    importing: bool,
    sidebar_expanded: bool,
    is_maximized: bool,
    instance_icon: image::Handle,
    play_icon: image::Handle,
    appearance_icon: image::Handle,
    explore_icon: image::Handle,
    app_icon: image::Handle,
    texture: image::Handle,
    minimize_icon: svg::Handle,
    maximize_icon: svg::Handle,
    close_icon: svg::Handle,
    forward_icon: svg::Handle,
    instance_menu_icon: svg::Handle,
    settings_icon: image::Handle,
    accounts: Vec<Account>,
    active_account: Option<usize>,
    account_menu: bool,
    account_name: String,
    instances: Vec<Instance>,
    instance_icons: HashMap<String, image::Handle>,
    recent_instances: Vec<String>,
    open_instance_menu: Option<(usize, bool)>,
    rename_target: Option<usize>,
    rename_draft: String,
    rename_error: String,
    delete_confirmation: Option<usize>,
    create_modal: bool,
    create_error: String,
    draft_instance_name: String,
    draft_instance_version: Option<String>,
    draft_loader: String,
    draft_loader_version: Option<String>,
    available_loader_versions: Vec<String>,
    loader_versions_for: Option<(String, String)>,
    loader_versions_loading: bool,
    loader_versions_error: Option<String>,
    versions: Vec<String>,
    status: String,
    mod_search_query: String,
    mod_target_instance: Option<String>,
    mod_search_results: Vec<mod_browser::Project>,
    mod_icon_cache: HashMap<String, image::Handle>,
    mod_search_loading: bool,
    mod_search_error: String,
    mod_installing: Option<String>,
    mod_install_status: String,
    mod_dependency_suggestions: Vec<mod_browser::Project>,
    fabric_api_installed: bool,
    launch_started: Option<Instant>,
    main_window: Option<window::Id>,
    launch_popup: Option<window::Id>,
    #[cfg(windows)]
    tray_icon: Option<tray_icon::TrayIcon>,
    #[cfg(windows)]
    tray_show_id: Option<tray_icon::menu::MenuId>,
    #[cfg(windows)]
    tray_console_id: Option<tray_icon::menu::MenuId>,
    #[cfg(windows)]
    tray_exit_id: Option<tray_icon::menu::MenuId>,
    device_prompt: Option<String>,
    player_head: Option<image::Handle>,

    
    appearance: appearance::AppearanceData,
    active_skin_texture: appearance::SkinTexture,
    skin_preview_big: image::Handle,
    skin_previews: HashMap<String, image::Handle>,
    skin_yaw: f32,
    skin_pitch: f32,
    skin_dragging: bool,
    skin_drag_last: Option<iced::Point>,
    skin_uploading: bool,
    appearance_status: String,
    appearance_error: String,
    name_draft: String,
    name_changing: bool,
    name_change_allowed: bool,
    name_change_unlock_text: Option<String>,

    
    window_size: Size,

    
    now: Instant,
    sidebar_anim: Animation<bool>,
    content_anim: Animation<bool>,
    indicator_anim: Animation<f32>,
    gear_anim: Animation<bool>,
    account_presence: Presence<()>,
    menu_presence: Presence<(usize, bool)>,
    create_presence: Presence<()>,
    rename_presence: Presence<()>,
    delete_presence: Presence<String>,
    cards: HashMap<String, CardAnim>,
    avatar_anim: Animation<bool>,
    results_anim: Animation<bool>,
    search_started: Instant,
}

#[derive(Clone, Serialize, Deserialize)]
struct Account {
    name: String,
    kind: String,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    uuid: Option<String>,
    #[serde(default)]
    refresh_token: Option<String>,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Account")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("uuid", &self.uuid)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .field("refresh_token", &self.refresh_token.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

#[derive(Clone)]
struct DeviceCode {
    code: String,
    user_code: String,
    uri: String,
    interval: u64,
    expires: u64,
}

impl std::fmt::Debug for DeviceCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceCode")
            .field("user_code", &self.user_code)
            .field("uri", &self.uri)
            .field("interval", &self.interval)
            .field("expires", &self.expires)
            .finish_non_exhaustive()
    }
}

impl Drop for DeviceCode {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.code.zeroize();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Instance {
    name: String,
    version: String,
    #[serde(default = "default_loader")]
    loader: String,
    #[serde(default = "default_loader_version")]
    loader_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct LauncherSettings {
    hide_to_tray_on_launch: bool,
    theme: String,
    allocated_ram_mb: u32,
    install_java_if_missing: bool,
    open_console_on_launch: bool,
    synchronize_servers: bool,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            hide_to_tray_on_launch: true,
            theme: "Katto".into(),
            allocated_ram_mb: 4096,
            install_java_if_missing: true,
            open_console_on_launch: true,
            synchronize_servers: true,
        }
    }
}

fn settings_path() -> PathBuf {
    launcher_dir().join("catstrolith.conf")
}

fn save_settings(settings: &LauncherSettings) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(settings) {
        let tmp = path.with_extension("conf.tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = secure_store::restrict_file_acl(&tmp);
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

fn load_settings() -> LauncherSettings {
    let conf_path = settings_path();
    if let Ok(bytes) = std::fs::read(&conf_path) {
        return serde_json::from_slice(&bytes).unwrap_or_default();
    }
    let legacy = data_dir().join("settings.json");
    let Ok(bytes) = std::fs::read(&legacy) else {
        return LauncherSettings::default();
    };
    let settings: LauncherSettings = serde_json::from_slice(&bytes).unwrap_or_default();
    save_settings(&settings);
    let _ = std::fs::remove_file(&legacy);
    settings
}

fn accounts_path() -> PathBuf {
    launcher_dir().join("accounts.enc")
}

fn legacy_accounts_path() -> PathBuf {
    data_dir().join("accounts.json")
}

fn save_accounts_strict(accounts: &[Account]) -> Result<(), String> {
    let bytes = serde_json::to_vec(accounts).map_err(|error| error.to_string())?;
    secure_store::write_secret(&accounts_path(), &bytes)
}



fn load_accounts() -> Result<Vec<Account>, String> {
    load_accounts_from(&accounts_path(), &legacy_accounts_path())
}

fn load_accounts_from(encrypted: &Path, legacy: &Path) -> Result<Vec<Account>, String> {
    if encrypted.is_file() {
        let bytes = secure_store::read_secret(encrypted)?;
        return serde_json::from_slice(&bytes)
            .map_err(|error| format!("Saved account data is invalid: {error}"));
    }
    if legacy.is_file() {
        let bytes = std::fs::read(legacy).map_err(|error| error.to_string())?;
        let accounts: Vec<Account> = serde_json::from_slice(&bytes)
            .map_err(|error| format!("Saved account data is invalid: {error}"))?;
        let bytes = serde_json::to_vec(&accounts).map_err(|error| error.to_string())?;
        secure_store::write_secret(encrypted, &bytes)?;
        secure_store::secure_delete(legacy);
        return Ok(accounts);
    }
    Ok(Vec::new())
}

fn default_loader() -> String {
    "Vanilla".into()
}
fn default_loader_version() -> String {
    "latest".into()
}

fn valid_instance_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 32
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '_' || c == '-')
}

fn data_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("catstrolith-data")))
        .unwrap_or_else(|| PathBuf::from("catstrolith-data"))
}

fn launcher_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(data_dir)
        .join(".catstrolith")
}

fn launcher_temp_dir() -> PathBuf {
    launcher_dir().join("temp")
}

fn launcher_binaries_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(launcher_dir)
        .join("Programs")
        .join("Catstrolith")
}

fn installed_executable_path() -> PathBuf {
    launcher_binaries_dir().join("Catstrolith.exe")
}

fn build_date() -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(env!("CATSTROLITH_BUILD_DATE"), "%d.%m.%Y").ok()
}

fn instances_dir() -> PathBuf {
    let destination = launcher_dir().join("instances");
    if destination.exists() {
        return destination;
    }

    let source = data_dir().join("instances");
    if !source.is_dir() {
        return destination;
    }

    let staging = destination.with_file_name("instances.migrating");
    let migration = (|| -> std::io::Result<()> {
        if staging.exists() {
            std::fs::remove_dir_all(&staging)?;
        }
        copy_instance_tree(&source, &staging)?;
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(&staging, &destination)
    })();

    match migration {
        Ok(()) => destination,
        Err(error) => {
            append_console_log(&format!(
                "Could not move existing instances to {}: {error}",
                destination.display()
            ));
            source
        }
    }
}

fn copy_instance_tree(source: &Path, destination: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_instance_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn app_instance_dir(name: &str) -> PathBuf {
    instances_dir().join(name)
}

fn console_log_path() -> PathBuf {
    let date = chrono::Local::now().format("%d%m%Y");
    launcher_dir().join("logs").join(format!("cl{date}.log"))
}

fn append_log_line(path: &Path, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{line}");
    }
}

fn append_console_log(line: &str) {
    append_log_line(&console_log_path(), line);
}


fn hidden_command<S: AsRef<std::ffi::OsStr>>(program: S) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

const UPDATE_BASE_URL: &str = "https://cdn.kattosaur.us/catstrolith/binaries/";
const PRE_RELEASE_MESSAGE: &str = "Detected pre-release mode! If you're an user and you see this, it's bad!! Please report this as a bug at https://kattosaur.us/discord";

#[derive(Clone)]
struct DatedRelease {
    date: chrono::NaiveDate,
    file_name: String,
}

fn parse_release_file_name(file_name: &str) -> Option<DatedRelease> {
    let date_text = file_name
        .strip_prefix("Catstrolith-")?
        .strip_suffix(".exe")?;
    let date = chrono::NaiveDate::parse_from_str(date_text, "%d.%m.%Y").ok()?;
    Some(DatedRelease {
        date,
        file_name: file_name.to_owned(),
    })
}

fn releases_in_listing(listing: &str) -> Vec<DatedRelease> {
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

fn local_release() -> Option<DatedRelease> {
    let exe_path = installed_executable_path();
    if !exe_path.is_file() {
        return None;
    }
    let current_exe = std::env::current_exe().ok();
    let is_current = current_exe
        .as_ref()
        .and_then(|path| path.canonicalize().ok())
        == exe_path.canonicalize().ok();
    let date = if is_current {
        build_date()?
    } else {
        
        let modified = std::fs::metadata(&exe_path).ok()?.modified().ok()?;
        let dt: chrono::DateTime<chrono::Utc> = modified.into();
        dt.date_naive()
    };
    Some(DatedRelease {
        date,
        file_name: "Catstrolith.exe".into(),
    })
}

async fn find_latest_release(client: &reqwest::Client) -> Result<Option<DatedRelease>, String> {
    if let Ok(response) = client
        .get(format!("{UPDATE_BASE_URL}latest.txt"))
        .send()
        .await
    {
        if response.status().is_success() {
            let text = response.text().await.unwrap_or_default();
            let name = text
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty());
            if let Some(release) = name.and_then(parse_release_file_name) {
                return Ok(Some(release));
            }
        }
    }

    let listing_response = client
        .get(UPDATE_BASE_URL)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if listing_response.status().is_success() {
        let listing = listing_response
            .text()
            .await
            .map_err(|error| error.to_string())?;
        if let Some(release) = releases_in_listing(&listing)
            .into_iter()
            .max_by_key(|release| release.date)
        {
            return Ok(Some(release));
        }
    }

    let today = chrono::Local::now().date_naive();
    let file_name = format!("Catstrolith-{}.exe", today.format("%d.%m.%Y"));
    let response = client
        .get(format!("{UPDATE_BASE_URL}{file_name}"))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if response.status().is_success() {
        Ok(parse_release_file_name(&file_name))
    } else if response.status().as_u16() == 404 {
        Ok(None)
    } else {
        Err(format!("Update server returned {}", response.status()))
    }
}

async fn check_for_launcher_update() -> Result<bool, String> {
    
    let old_exe = launcher_binaries_dir().join("Catstrolith.exe.old");
    if old_exe.exists() {
        let _ = std::fs::remove_file(&old_exe);
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|error| error.to_string())?;
    let target = installed_executable_path();
    let current_exe = std::env::current_exe().ok();
    let same_executable = current_exe
        .as_ref()
        .and_then(|path| path.canonicalize().ok())
        == target.canonicalize().ok();

    let Some(remote) = find_latest_release(&client).await? else {
        if target.is_file() && !same_executable {
            hidden_command(&target)
                .args(std::env::args_os().skip(1))
                .spawn()
                .map_err(|error| format!("Could not start cached launcher: {error}"))?;
            return Ok(true);
        }
        append_console_log(PRE_RELEASE_MESSAGE);
        return Ok(false);
    };

    let current_date = build_date().or_else(|| local_release().map(|r| r.date));
    let needs_download = !target.is_file()
        || current_date.is_none_or(|local_date| remote.date > local_date);
    if needs_download {
        let _ = std::fs::create_dir_all(launcher_binaries_dir());
        let _ = std::fs::create_dir_all(launcher_temp_dir());
        let download_url = format!("{UPDATE_BASE_URL}{}", remote.file_name);
        let response = client
            .get(download_url)
            .send()
            .await
            .map_err(|error| error.to_string())?;
        if !response.status().is_success() {
            return Err(format!("Update download returned {}", response.status()));
        }
        let bytes = response.bytes().await.map_err(|error| error.to_string())?;
        if !bytes.starts_with(b"MZ") {
            return Err("Update download is not a Windows executable.".into());
        }
        let staging = launcher_binaries_dir().join("Catstrolith.exe.download");
        std::fs::write(&staging, bytes).map_err(|error| error.to_string())?;
        if target.exists() {
            let backup = launcher_binaries_dir().join("Catstrolith.exe.old");
            let _ = std::fs::remove_file(&backup);
            std::fs::rename(&target, &backup).map_err(|error| error.to_string())?;
        }
        std::fs::rename(&staging, &target).map_err(|error| error.to_string())?;
        append_console_log(&format!(
            "Downloaded launcher update {} to {}.",
            remote.file_name,
            target.display()
        ));
    }

    if target.is_file() && (needs_download || !same_executable) {
        hidden_command(&target)
            .args(std::env::args_os().skip(1))
            .spawn()
            .map_err(|error| format!("Could not start updated launcher: {error}"))?;
        return Ok(true);
    }
    Ok(false)
}

#[cfg(windows)]
struct InstallerOutputRedirect {
    _file: std::fs::File,
    old_stdout: windows_sys::Win32::Foundation::HANDLE,
    old_stderr: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl InstallerOutputRedirect {
    fn new(path: &Path) -> std::io::Result<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
        use windows_sys::Win32::System::Console::{
            GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
        };

        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        let handle = file.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
        unsafe {
            if SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        let old_stdout = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        let old_stderr = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
        unsafe {
            if SetStdHandle(STD_OUTPUT_HANDLE, handle) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            if SetStdHandle(STD_ERROR_HANDLE, handle) == 0 {
                let error = std::io::Error::last_os_error();
                SetStdHandle(STD_OUTPUT_HANDLE, old_stdout);
                return Err(error);
            }
        }
        Ok(Self {
            _file: file,
            old_stdout,
            old_stderr,
        })
    }
}

#[cfg(windows)]
impl Drop for InstallerOutputRedirect {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Console::{
            STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
        };
        unsafe {
            SetStdHandle(STD_OUTPUT_HANDLE, self.old_stdout);
            SetStdHandle(STD_ERROR_HANDLE, self.old_stderr);
        }
    }
}

#[cfg(windows)]
fn redirect_installer_output() -> Option<InstallerOutputRedirect> {
    InstallerOutputRedirect::new(&console_log_path()).ok()
}

#[cfg(not(windows))]
fn redirect_installer_output() -> Option<()> {
    None
}

fn has_fabric_api(instance_name: &str) -> bool {
    let mods_dir = app_instance_dir(instance_name).join("mods");
    std::fs::read_dir(mods_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .any(|name| {
            let name = name.to_ascii_lowercase();
            name.starts_with("fabric-api") && name.ends_with(".jar")
        })
}

fn fabric_api_project() -> mod_browser::Project {
    mod_browser::Project {
        source: mod_browser::Source::Modrinth,
        id: FABRIC_API_PROJECT_ID.into(),
        title: "Fabric API".into(),
        author: "FabricMC".into(),
        description: "Core library required by many Fabric mods.".into(),
        downloads: 0,
        page_url: format!("https://modrinth.com/mod/{FABRIC_API_PROJECT_ID}"),
        icon_url: None,
        icon_bytes: None,
    }
}

fn open_mod_page(url: &str) -> Result<(), String> {
    let parsed = reqwest::Url::parse(url).map_err(|error| error.to_string())?;
    let host = parsed.host_str().unwrap_or_default();
    let allowed_host = host == "modrinth.com"
        || host.ends_with(".modrinth.com")
        || host == "curseforge.com"
        || host.ends_with(".curseforge.com");
    if parsed.scheme() != "https" || !allowed_host {
        return Err("The mod page URL is not from Modrinth or CurseForge.".into());
    }

    #[cfg(target_os = "windows")]
    let result = hidden_command("rundll32.exe")
        .arg("url.dll,FileProtocolHandler")
        .arg(parsed.as_str())
        .spawn();
    #[cfg(target_os = "macos")]
    let result = hidden_command("open")
        .arg(parsed.as_str())
        .spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = hidden_command("xdg-open")
        .arg(parsed.as_str())
        .spawn();

    result
        .map(|_| ())
        .map_err(|error| format!("Could not open the mod page: {error}"))
}

fn load_json<T: Serialize + for<'a> Deserialize<'a>>(name: &str) -> Vec<T> {
    load_json_value(name, Vec::new())
}



fn load_json_value<T: Serialize + for<'a> Deserialize<'a>>(name: &str, default: T) -> T {
    let private = launcher_dir().join(name);
    if private.is_file() {
        return std::fs::read(&private)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(default);
    }
    let legacy = data_dir().join(name);
    let Ok(bytes) = std::fs::read(&legacy) else {
        return default;
    };
    let Ok(value) = serde_json::from_slice::<T>(&bytes) else {
        return default;
    };
    save_json(name, &value);
    let _ = std::fs::remove_file(&legacy);
    value
}



fn save_json<T: Serialize>(name: &str, value: &T) {
    let dir = launcher_dir();
    let _ = std::fs::create_dir_all(&dir);
    let tmp = dir.join(format!("{name}.tmp"));
    if let Ok(bytes) = serde_json::to_vec_pretty(value) {
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = secure_store::restrict_file_acl(&tmp);
            let path = dir.join(name);
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

async fn begin_microsoft_login() -> Result<DeviceCode, String> {
    let response = reqwest::Client::new()
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
        .form(&[
            ("client_id", MICROSOFT_CLIENT_ID),
            ("scope", MICROSOFT_SCOPE),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let body: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
    if let Some(error) = body["error"].as_str() {
        return Err(body["error_description"]
            .as_str()
            .unwrap_or(error)
            .to_owned());
    }
    Ok(DeviceCode {
        code: body["device_code"]
            .as_str()
            .ok_or("Microsoft did not return a device code")?
            .to_owned(),
        user_code: body["user_code"]
            .as_str()
            .ok_or("Microsoft did not return a user code")?
            .to_owned(),
        uri: body["verification_uri"]
            .as_str()
            .unwrap_or("https://microsoft.com/devicelogin")
            .to_owned(),
        interval: body["interval"].as_u64().unwrap_or(5),
        expires: body["expires_in"].as_u64().unwrap_or(900),
    })
}



async fn post_json(
    client: &reqwest::Client,
    url: &str,
    body: &serde_json::Value,
) -> Result<(reqwest::StatusCode, serde_json::Value), String> {
    let response = client
        .post(url)
        .header("Accept", "application/json")
        .json(body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    let value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
    Ok((status, value))
}

fn xbox_error_message(code: u64) -> String {
    match code {
        2148916233 => "This Microsoft account has no Xbox profile. Sign in once at xbox.com to create one, then try again.".into(),
        2148916235 => "Xbox Live is not available in this account's country or region.".into(),
        2148916236 | 2148916237 => "This account needs adult verification on Xbox before it can sign in.".into(),
        2148916238 => "This is a child account. An adult has to add it to a Microsoft family first.".into(),
        other => format!("Xbox Live refused the sign-in (error {other})."),
    }
}

fn minecraft_error(status: reqwest::StatusCode, body: &serde_json::Value) -> String {
    let message = body["errorMessage"].as_str().unwrap_or("");
    if message.to_lowercase().contains("app registration") {
        return "Microsoft sign-in worked, but Mojang has not approved this launcher's client ID yet (403 \"Invalid app registration\"). Submit it at https://aka.ms/AppRegInfo and wait for approval. Failed to be authorized on the OAuth page. Report this to https://kattosaur.us/discord".into();
    }
    if message.is_empty() {
        format!("Minecraft login failed (HTTP {status}).")
    } else {
        format!("Minecraft login failed (HTTP {status}): {message}")
    }
}



async fn minecraft_login(
    client: &reqwest::Client,
    ms_token: &str,
) -> Result<(String, String, String), String> {
    let (status, xbl) = post_json(
        client,
        "https://user.auth.xboxlive.com/user/authenticate",
        &serde_json::json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={ms_token}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }),
    )
    .await?;
    let xbl_token = xbl["Token"]
        .as_str()
        .ok_or_else(|| match xbl["XErr"].as_u64() {
            Some(code) => xbox_error_message(code),
            None => format!("Xbox Live authentication failed (HTTP {status})."),
        })?;
    let uhs = xbl["DisplayClaims"]["xui"][0]["uhs"]
        .as_str()
        .ok_or("Xbox Live response did not include a user hash")?;

    let (status, xsts) = post_json(
        client,
        "https://xsts.auth.xboxlive.com/xsts/authorize",
        &serde_json::json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl_token] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }),
    )
    .await?;
    let xsts_token = xsts["Token"]
        .as_str()
        .ok_or_else(|| match xsts["XErr"].as_u64() {
            Some(code) => xbox_error_message(code),
            None => format!("Xbox security token request failed (HTTP {status})."),
        })?;

    let (status, mc) = post_json(
        client,
        "https://api.minecraftservices.com/authentication/login_with_xbox",
        &serde_json::json!({ "identityToken": format!("XBL3.0 x={uhs};{xsts_token}") }),
    )
    .await?;
    let mc_token = match mc["access_token"].as_str() {
        Some(token) => token.to_owned(),
        None => return Err(minecraft_error(status, &mc)),
    };

    let response = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&mc_token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let profile: serde_json::Value = response.json().await.unwrap_or(serde_json::Value::Null);
    let name = profile["name"]
        .as_str()
        .ok_or("No Java Edition profile was found. Does this account own Minecraft: Java Edition?")?
        .to_owned();
    let uuid = profile["id"]
        .as_str()
        .ok_or("Minecraft profile did not include an account ID")?
        .to_owned();
    Ok((name, uuid, mc_token))
}

async fn finish_microsoft_login(device: DeviceCode) -> Result<Account, String> {
    let client = reqwest::Client::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(device.expires);
    let (ms_token, refresh_token) = loop {
        if std::time::Instant::now() >= deadline {
            return Err("Device code expired. Try again.".into());
        }
        tokio_delay(device.interval).await;
        let result: serde_json::Value = client
            .post(MICROSOFT_TOKEN_URL)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", MICROSOFT_CLIENT_ID),
                ("device_code", device.code.as_str()),
            ])
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        if let Some(token) = result["access_token"].as_str() {
            break (
                token.to_owned(),
                result["refresh_token"].as_str().map(str::to_owned),
            );
        }
        match result["error"].as_str().unwrap_or("") {
            "authorization_pending" => continue,
            "slow_down" => {
                tokio_delay(5).await;
                continue;
            }
            "authorization_declined" => return Err("Sign-in was declined.".into()),
            "expired_token" => return Err("Device code expired. Try again.".into()),
            other => {
                return Err(result["error_description"]
                    .as_str()
                    .unwrap_or(other)
                    .to_owned());
            }
        }
    };
    let (name, uuid, mc_token) = minecraft_login(&client, &ms_token).await?;
    Ok(Account {
        name,
        kind: "Microsoft".into(),
        token: Some(mc_token),
        uuid: Some(uuid),
        refresh_token,
    })
}



async fn refresh_microsoft_account(account: Account) -> Result<Account, String> {
    let Some(refresh) = account.refresh_token.clone() else {
        return Ok(account);
    };
    let client = reqwest::Client::new();
    let result: serde_json::Value = client
        .post(MICROSOFT_TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", MICROSOFT_CLIENT_ID),
            ("refresh_token", refresh.as_str()),
            ("scope", MICROSOFT_SCOPE),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let Some(ms_token) = result["access_token"].as_str() else {
        let reason = result["error_description"]
            .as_str()
            .or(result["error"].as_str())
            .unwrap_or("unknown error");
        return Err(format!(
            "Your Microsoft session expired. Sign in again. ({reason})"
        ));
    };
    let (name, uuid, mc_token) = minecraft_login(&client, ms_token).await?;
    Ok(Account {
        name,
        kind: "Microsoft".into(),
        token: Some(mc_token),
        uuid: Some(uuid),
        refresh_token: result["refresh_token"]
            .as_str()
            .map(str::to_owned)
            .or(Some(refresh)),
    })
}

async fn tokio_delay(seconds: u64) {
    futures_timer::Delay::new(Duration::from_secs(seconds)).await;
}

async fn fetch_player_head(account: Account) -> Result<Vec<u8>, String> {
    let key = account.uuid.unwrap_or(account.name);
    reqwest::get(format!("https://mc-heads.net/avatar/{key}/32"))
        .await
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| e.to_string())
}

fn load_loader_versions(loader: &str) -> Result<Vec<String>, String> {
    use mc_launcher_core::loader::{fabric, forge, neoforge, quilt};
    match loader {
        "Fabric" => fabric::list_loader_versions()
            .map(|versions| versions.into_iter().map(|v| v.version).collect())
            .map_err(|e| e.to_string()),
        "Forge" => forge::list_forge_versions().map_err(|e| e.to_string()),
        "NeoForge" => neoforge::list_neoforge_versions().map_err(|e| e.to_string()),
        "Quilt" => quilt::list_loader_versions()
            .map(|versions| versions.into_iter().map(|v| v.version).collect())
            .map_err(|e| e.to_string()),
        _ => Ok(Vec::new()),
    }
}

async fn load_loader_versions_for(
    loader: String,
    minecraft_version: String,
) -> Result<Vec<String>, String> {
    match loader.as_str() {
        "Fabric" | "Quilt" => {
            let (base, provider) = if loader == "Fabric" {
                ("https://meta.fabricmc.net/v2/versions/loader", "Fabric")
            } else {
                ("https://meta.quiltmc.org/v3/versions/loader", "Quilt")
            };
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .build()
                .map_err(|error| format!("Could not load {provider} versions: {error}"))?;
            let response = client
                .get(format!("{base}/{minecraft_version}"))
                .send()
                .await
                .map_err(|error| format!("Could not load {provider} versions: {error}"))?
                .error_for_status()
                .map_err(|error| format!("Could not load {provider} versions: {error}"))?;
            let versions = response
                .json::<serde_json::Value>()
                .await
                .map_err(|error| format!("Invalid {provider} version data: {error}"))?;
            Ok(versions
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|entry| entry["loader"]["version"].as_str().map(str::to_owned))
                .collect())
        }
        "Forge" | "NeoForge" => {
            let version_loader = loader.clone();
            let versions =
                tokio::task::spawn_blocking(move || load_loader_versions(&version_loader))
                    .await
                    .map_err(|error| error.to_string())??;
            let prefix = if loader == "Forge" {
                format!("{minecraft_version}-")
            } else {
                neoforge_version_prefix(&minecraft_version).unwrap_or_default()
            };
            Ok(versions
                .into_iter()
                .filter(|version| !prefix.is_empty() && version.starts_with(&prefix))
                .collect())
        }
        _ => Ok(Vec::new()),
    }
}

fn neoforge_version_prefix(minecraft_version: &str) -> Option<String> {
    if let Some(legacy) = minecraft_version.strip_prefix("1.") {
        let mut components = legacy.split('.');
        let release = components.next()?;
        let patch = components.next().unwrap_or("0");
        if components.next().is_some()
            || ![release, patch]
                .iter()
                .all(|component| is_numeric_version_component(component))
        {
            return None;
        }
        return Some(format!("{release}.{patch}."));
    }

    let mut components = minecraft_version.split('.');
    let year = components.next()?;
    let release = components.next()?;
    let patch = components.next().unwrap_or("0");
    if components.next().is_some()
        || year.parse::<u32>().ok()? < 26
        || ![year, release, patch]
            .iter()
            .all(|component| is_numeric_version_component(component))
    {
        return None;
    }
    Some(format!("{year}.{release}.{patch}."))
}

fn is_numeric_version_component(component: &str) -> bool {
    !component.is_empty()
        && component
            .chars()
            .all(|character| character.is_ascii_digit())
}

fn convert_instance_icon(source: &PathBuf, destination: &PathBuf) -> Result<PathBuf, String> {
    let image = ::image::ImageReader::open(source)
        .map_err(|error| error.to_string())?
        .with_guessed_format()
        .map_err(|error| error.to_string())?
        .decode()
        .map_err(|error| error.to_string())?;
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    image
        .save_with_format(destination, ::image::ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    Ok(destination.clone())
}

fn sync_instance_file_before_launch(
    game_dir: &PathBuf,
    file_name: &str,
    enabled: bool,
) -> Result<(), String> {
    if !enabled {
        return Ok(());
    }
    let shared = data_dir().join(file_name);
    let local = game_dir.join(file_name);
    if shared.is_file() {
        if shared != local {
            std::fs::copy(shared, local).map_err(|error| error.to_string())?;
        }
    } else if local.is_file() {
        
        std::fs::copy(local, shared).map_err(|error| error.to_string())?;
    } else {
        let instances_dir = instances_dir();
        if instances_dir.is_dir() {
            for entry in std::fs::read_dir(instances_dir).map_err(|error| error.to_string())? {
                let source = entry.map_err(|error| error.to_string())?.path().join(file_name);
                if source.is_file() {
                    std::fs::copy(&source, &shared).map_err(|error| error.to_string())?;
                    std::fs::copy(&shared, &local).map_err(|error| error.to_string())?;
                    break;
                }
            }
        }
    }
    Ok(())
}

fn sync_instance_file_after_exit(
    game_dir: &PathBuf,
    file_name: &str,
    enabled: bool,
) -> Result<(), String> {
    if !enabled {
        return Ok(());
    }
    let local = game_dir.join(file_name);
    if !local.is_file() {
        return Ok(());
    }

    let instances_dir = instances_dir();
    std::fs::create_dir_all(&instances_dir).map_err(|error| error.to_string())?;
    let shared = data_dir().join(file_name);
    std::fs::copy(&local, &shared).map_err(|error| error.to_string())?;
    for entry in std::fs::read_dir(&instances_dir).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let target = entry.path();
        if target.is_dir() && target != game_dir.as_path() {
            std::fs::copy(&shared, target.join(file_name))
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn forge_install_version(minecraft_version: &str, forge_version: &str) -> String {
    let prefix = format!("{minecraft_version}-");
    if forge_version.starts_with(&prefix) {
        forge_version.to_string()
    } else {
        format!("{prefix}{forge_version}")
    }
}



async fn launch_with_refresh(
    instance: Instance,
    account: Account,
    settings: LauncherSettings,
) -> Result<(String, Account, String), String> {
    let instance_name = instance.name.clone();
    let account = if account.kind == "Microsoft" {
        refresh_microsoft_account(account).await?
    } else {
        account
    };
    let message = launch_instance(instance, account.clone(), settings).await?;
    Ok((message, account, instance_name))
}

fn ensure_forge_launcher_profile(minecraft_dir: &Path) -> Result<(), String> {
    let launcher_profiles = minecraft_dir.join("launcher_profiles.json");
    let microsoft_store_profiles = minecraft_dir.join("launcher_profiles_microsoft_store.json");
    if !launcher_profiles.exists() && !microsoft_store_profiles.exists() {
        std::fs::create_dir_all(minecraft_dir).map_err(|error| error.to_string())?;
        
        std::fs::write(&launcher_profiles, r#"{"profiles":{}}"#).map_err(|error| {
            format!("Could not prepare a Minecraft launcher profile for Forge: {error}")
        })?;
    }
    Ok(())
}

fn restore_loader_installers(minecraft_dir: &Path) {
    let source = launcher_temp_dir();
    let destination = minecraft_dir.join("versions").join(".installers");
    let _ = std::fs::create_dir_all(&source);
    let _ = std::fs::create_dir_all(&destination);
    if let Ok(entries) = std::fs::read_dir(source) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().ends_with("-installer.jar"))
            {
                let _ = std::fs::copy(&path, destination.join(entry.file_name()));
            }
        }
    }
}

fn stash_loader_installers(minecraft_dir: &Path) {
    let source = minecraft_dir.join("versions").join(".installers");
    let destination = launcher_temp_dir();
    let _ = std::fs::create_dir_all(&destination);
    if let Ok(entries) = std::fs::read_dir(source) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file()
                || !path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().ends_with("-installer.jar"))
            {
                continue;
            }
            let target = destination.join(entry.file_name());
            let _ = std::fs::remove_file(&target);
            if std::fs::rename(&path, &target).is_err() {
                if std::fs::copy(&path, &target).is_ok() {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }
}

async fn launch_instance(
    instance: Instance,
    account: Account,
    settings: LauncherSettings,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || -> Result<String, String> {
        use mc_launcher_core::prelude::*;
        let minecraft_dir = data_dir().join("minecraft");
        let game_dir = app_instance_dir(&instance.name);
        std::fs::create_dir_all(&game_dir).map_err(|e| e.to_string())?;
        sync_instance_file_before_launch(&game_dir, "servers.dat", settings.synchronize_servers)?;
        sync_instance_file_before_launch(&game_dir, "options.txt", settings.synchronize_servers)?;
        if instance.loader == "Forge" || instance.loader == "NeoForge" {
            ensure_forge_launcher_profile(&minecraft_dir)?;
            restore_loader_installers(&minecraft_dir);
        }
        let launcher = Launcher::new(&minecraft_dir);
        
        
        
        let install_result = (|| -> std::result::Result<_, String> {
        let mut attempts = 0;
        loop {
            let java_policy = if settings.install_java_if_missing {
                JavaInstallPolicy::Auto
            } else {
                JavaInstallPolicy::Never
            };
            let request = if instance.loader == "Vanilla" {
                let mut req = InstallRequest::vanilla(&instance.version);
                req.java = java_policy;
                req
            } else {
                let loader_version = if instance.loader_version == "latest" {
                    LoaderVersion::Latest
                } else if instance.loader == "Forge" {
                    LoaderVersion::Exact(forge_install_version(
                        &instance.version,
                        &instance.loader_version,
                    ))
                } else {
                    LoaderVersion::Exact(instance.loader_version.clone())
                };
                InstallRequest {
                    minecraft_version: instance.version.clone(),
                    loader: Some(match instance.loader.as_str() {
                        "Forge" => LoaderSpec::Forge { version: loader_version },
                        "Fabric" => LoaderSpec::Fabric { version: loader_version },
                        "NeoForge" => LoaderSpec::NeoForge { version: loader_version },
                        "Quilt" => LoaderSpec::Quilt { version: loader_version },
                        _ => break Err(format!("Unsupported loader: {}", instance.loader)),
                    }),
                    java: java_policy,
                }
            };
            let install_result = {
                let _output_redirect = redirect_installer_output();
                launcher.install(request.clone())
            };
            match install_result {
                Ok(installed) => break Ok(installed),
                Err(mc_launcher_core::LauncherError::ChecksumMismatch { path, .. }) => {
                    let _ = std::fs::remove_file(&path);
                    attempts += 1;
                    if attempts >= 4 {
                        break Err(format!(
                            "A downloaded file keeps failing its checksum ({}). Something on this connection may be altering downloads. Try turning off your VPN, proxy or antivirus web protection, then launch again.",
                            path.display()
                        ));
                    }
                }
                Err(error) => break Err(error.to_string()),
            }
        }
        })();
        if instance.loader == "Forge" || instance.loader == "NeoForge" {
            stash_loader_installers(&minecraft_dir);
        }
        let installed = install_result?;
        let version = launcher.load_version(&installed.version_id).map_err(|e| e.to_string())?;
        let (java, required_java, java_source) =
            select_java_for_version(&version, &minecraft_dir, settings.install_java_if_missing)?;
        let account_name = account.name.clone();
        let launch_account = match (account.token, account.uuid) {
            (Some(token), Some(uuid)) => mc_launcher_core::account::Account::Microsoft { username: account.name, uuid, access_token: token },
            (None, Some(uuid)) => mc_launcher_core::account::Account::Offline { username: account.name, uuid },
            _ => mc_launcher_core::account::Account::offline(account.name),
        };
        let command = launcher.build_launch_command_from_version(&version, LaunchOptions {
            account: launch_account,
            java_executable: Some(java.clone()),
            game_directory: Some(game_dir.clone()),
            launcher_name: "Catstrolith".into(),
            launcher_version: env!("CARGO_PKG_VERSION").into(),
            ..Default::default()
        }).map_err(|e| e.to_string())?;
        let mut command = command;
        command
            .args
            .insert(0, format!("-Xmx{}M", settings.allocated_ram_mb));
        let log_path = console_log_path();
        let launch_log = format!(
            "Starting Minecraft {} with {}\nRequired Java: {} ({})\nJava: {}",
            instance.version,
            account_name,
            required_java,
            java_source,
            java.display()
        );
        append_log_line(&log_path, &launch_log);
        let mut process = hidden_command(&command.executable);
        process.args(&command.args).current_dir(&command.working_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        for (key, value) in command.env { process.env(key, value); }
        let mut child = process.spawn().map_err(|e| format!("Could not start Java {required_java}: {e}"))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        if let Some(stdout) = stdout { pipe_console_output(stdout, log_path.clone()); }
        if let Some(stderr) = stderr { pipe_console_output(stderr, log_path.clone()); }
        let sync_game_dir = game_dir.clone();
        std::thread::spawn(move || {
            let status = child.wait().ok();
            let servers_sync_result = sync_instance_file_after_exit(
                &sync_game_dir,
                "servers.dat",
                settings.synchronize_servers,
            );
            let options_sync_result = sync_instance_file_after_exit(
                &sync_game_dir,
                "options.txt",
                settings.synchronize_servers,
            );
            let exit_line = format!("\nMinecraft exited: {status:?}");
            append_log_line(&log_path, &exit_line);
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log_path) {
                use std::io::Write;
                if let Err(error) = servers_sync_result {
                    let _ = writeln!(file, "Could not sync servers.dat: {error}");
                }
                if let Err(error) = options_sync_result {
                    let _ = writeln!(file, "Could not sync options.txt: {error}");
                }
            }
            MINECRAFT_EXITED.store(true, Ordering::SeqCst);
        });
        Ok(format!("Launching {} with {}.", instance.name, account_name))
    }).await.map_err(|e| e.to_string())?
}

fn pipe_console_output<R: std::io::Read + Send + 'static>(stream: R, log_path: PathBuf) {
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            append_log_line(&log_path, line.trim_end());
            line.clear();
        }
    });
}

#[derive(Debug, Clone)]
struct JavaCandidate {
    executable: PathBuf,
    major: u32,
    patch: Vec<u32>,
    component: Option<String>,
}

fn parse_java_version(text: &str) -> Option<(u32, Vec<u32>)> {
    let version = text.split('"').nth(1).unwrap_or("");
    let numbers: Vec<u32> = version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse::<u32>().ok())
        .collect();
    let (major, patch) = match numbers.as_slice() {
        [1, major, rest @ ..] => (*major, rest.to_vec()),
        [major, rest @ ..] => (*major, rest.to_vec()),
        [] => return None,
    };
    (major > 0).then_some((major, patch))
}

fn java_version_of(executable: &Path) -> Option<(u32, Vec<u32>)> {
    let mut cmd = hidden_command(executable);
    cmd.arg("-version");
    let output = cmd.output().ok()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let text = if stderr.trim().is_empty() { &stdout } else { &stderr };
    parse_java_version(text)
}

fn discover_java_candidates(minecraft_dir: &Path) -> Vec<JavaCandidate> {
    let exe_name = if cfg!(windows) { "java.exe" } else { "java" };
    let mut paths: Vec<(PathBuf, Option<String>)> = Vec::new();


    if let Ok(entries) = std::fs::read_dir(minecraft_dir.join("runtime")) {
        for entry in entries.flatten() {
            let component = entry.file_name().to_string_lossy().into_owned();
            if let Some(path) =
                mc_launcher_core::runtime::get_executable_path(&component, minecraft_dir)
            {
                paths.push((path, Some(component)));
            }
        }
    }
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        paths.push((PathBuf::from(home).join("bin").join(exe_name), None));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            paths.push((dir.join(exe_name), None));
        }
    }
    let mut roots = Vec::new();
    if cfg!(windows) {
        for root in [
            r"C:\Program Files\Java",
            r"C:\Program Files (x86)\Java",
            r"C:\Program Files\Eclipse Adoptium",
            r"C:\Program Files\Microsoft",
            r"C:\Program Files\Amazon Corretto",
            r"C:\Program Files\BellSoft",
        ] {
            roots.push(PathBuf::from(root));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let programs = PathBuf::from(local).join("Programs");
            roots.push(programs.join("Java"));
            roots.push(programs.join("Eclipse Adoptium"));
        }
    } else {
        roots.push(PathBuf::from("/usr/lib/jvm"));
        roots.push(PathBuf::from("/usr/lib/sdk"));
        roots.push(PathBuf::from("/opt/java"));
    }
    for root in roots {
        if let Ok(entries) = std::fs::read_dir(root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    paths.push((path.join("bin").join(exe_name), None));
                }
            }
        }
    }

    let mut seen = std::collections::HashSet::new();
    let mut candidates = Vec::new();
    for (path, component) in paths {
        if !path.is_file() {
            continue;
        }
        let key = path.canonicalize().unwrap_or_else(|_| path.clone());
        if !seen.insert(key) {
            continue;
        }
        if let Some((major, patch)) = java_version_of(&path) {
            candidates.push(JavaCandidate {
                executable: path,
                major,
                patch,
                component,
            });
        }
    }
    candidates
}

fn best_candidate<'a>(candidates: &'a [JavaCandidate], mut predicate: impl FnMut(&JavaCandidate) -> bool) -> Option<&'a JavaCandidate> {
    candidates
        .iter()
        .filter(|c| predicate(c))
        .max_by(|a, b| (a.major, &a.patch).cmp(&(b.major, &b.patch)))
}



fn minecraft_runtime_platform() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "aarch64") => Ok("windows-arm64"),
        ("windows", _) => Ok("windows-x64"),
        ("linux", "x86") => Ok("linux-i386"),
        ("linux", _) => Ok("linux"),
        ("macos", "aarch64") => Ok("mac-os-arm64"),
        ("macos", _) => Ok("mac-os"),
        (os, arch) => Err(format!("Automatic Java installation is not supported on {os}-{arch}.")),
    }
}

fn install_mojang_runtime_raw(component: &str, minecraft_dir: &Path) -> Result<PathBuf, String> {
    const JVM_MANIFEST_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

    let platform = minecraft_runtime_platform()?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|error| error.to_string())?;
    let runtime_list: serde_json::Value = client
        .get(JVM_MANIFEST_URL)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|error| format!("Could not fetch Mojang's Java runtime list: {error}"))?
        .json()
        .map_err(|error| format!("Mojang returned invalid Java runtime data: {error}"))?;
    let runtime_manifest_url = runtime_list[platform][component][0]["manifest"]["url"]
        .as_str()
        .ok_or_else(|| format!("Mojang does not list {component} for {platform}."))?;
    let runtime_manifest: serde_json::Value = client
        .get(runtime_manifest_url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|error| format!("Could not fetch the {component} file list: {error}"))?
        .json()
        .map_err(|error| format!("Mojang returned an invalid {component} file list: {error}"))?;
    let files = runtime_manifest["files"]
        .as_object()
        .ok_or_else(|| format!("The {component} file list is missing its files."))?;
    let runtime_dir = minecraft_dir
        .join("runtime")
        .join(component)
        .join(platform)
        .join(component);
    let mut installed_files = 0usize;

    for (relative, metadata) in files {
        let relative_path = Path::new(relative);
        if relative_path.is_absolute()
            || relative_path
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err(format!("Mojang listed an unsafe runtime path: {relative}"));
        }
        let destination = runtime_dir.join(relative_path);
        match metadata["type"].as_str().unwrap_or("") {
            "directory" => {
                std::fs::create_dir_all(&destination).map_err(|error| error.to_string())?;
            }
            "file" => {
                let raw = &metadata["downloads"]["raw"];
                let url = raw["url"]
                    .as_str()
                    .ok_or_else(|| format!("Mojang did not provide a raw download for {relative}."))?;
                let expected_sha1 = raw["sha1"]
                    .as_str()
                    .ok_or_else(|| format!("Mojang did not provide a checksum for {relative}."))?;
                if destination.is_file()
                    && std::fs::read(&destination)
                        .ok()
                        .is_some_and(|bytes| sha1_matches(&bytes, expected_sha1))
                {
                    continue;
                }

                let bytes = client
                    .get(url)
                    .send()
                    .and_then(reqwest::blocking::Response::error_for_status)
                    .map_err(|error| format!("Could not download Java runtime file {relative}: {error}"))?
                    .bytes()
                    .map_err(|error| format!("Could not read Java runtime file {relative}: {error}"))?;
                if !sha1_matches(&bytes, expected_sha1) {
                    return Err(format!("Checksum verification failed for Java runtime file {relative}."));
                }
                let parent = destination
                    .parent()
                    .ok_or_else(|| format!("Invalid Java runtime path: {relative}"))?;
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                let temporary = destination.with_file_name(format!(
                    ".{}.catstrolith-download",
                    destination.file_name().unwrap_or_default().to_string_lossy()
                ));
                std::fs::write(&temporary, &bytes).map_err(|error| error.to_string())?;
                if destination.exists() {
                    std::fs::remove_file(&destination).map_err(|error| error.to_string())?;
                }
                std::fs::rename(&temporary, &destination).map_err(|error| error.to_string())?;
                installed_files += 1;
                if installed_files % 50 == 0 {
                    append_console_log(&format!(
                        "Downloaded {installed_files} files for Java runtime {component}."
                    ));
                }

                #[cfg(unix)]
                if metadata["executable"].as_bool() == Some(true) {
                    use std::os::unix::fs::PermissionsExt;
                    let mut permissions = std::fs::metadata(&destination)
                        .map_err(|error| error.to_string())?
                        .permissions();
                    permissions.set_mode(0o755);
                    std::fs::set_permissions(&destination, permissions)
                        .map_err(|error| error.to_string())?;
                }
            }
            "link" => {
                #[cfg(unix)]
                {
                    let target = metadata["target"].as_str().ok_or_else(|| {
                        format!("Mojang did not provide a target for Java runtime link {relative}.")
                    })?;
                    let parent = destination
                        .parent()
                        .ok_or_else(|| format!("Invalid Java runtime path: {relative}"))?;
                    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                    let _ = std::fs::remove_file(&destination);
                    std::os::unix::fs::symlink(target, &destination)
                        .map_err(|error| error.to_string())?;
                }
                #[cfg(not(unix))]
                return Err(format!("Java runtime links are not supported on this platform: {relative}"));
            }
            kind => return Err(format!("Unknown Java runtime file type {kind:?} for {relative}.")),
        }
    }

    mc_launcher_core::runtime::get_executable_path(component, minecraft_dir)
        .ok_or_else(|| format!("Mojang's {component} download did not contain java.exe."))
}

fn sha1_matches(bytes: &[u8], expected: &str) -> bool {
    let digest = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, bytes);
    let actual = digest
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    actual.eq_ignore_ascii_case(expected)
}

fn select_java_for_version(
    version: &mc_launcher_core::core::version::VersionJson,
    minecraft_dir: &Path,
    allow_install: bool,
) -> Result<(PathBuf, u32, String), String> {
    let requirement = version.java_version.as_ref();
    let required = requirement.map(|java| java.major_version.max(0) as u32).unwrap_or(8);
    let component = requirement
        .map(|java| java.component.as_str())
        .unwrap_or("jre-legacy");
    let candidates = discover_java_candidates(minecraft_dir);


    if let Some(candidate) = best_candidate(&candidates, |c| {
        c.component.as_deref() == Some(component) && c.major == required
    }) {
        return Ok((
            candidate.executable.clone(),
            required,
            format!("Minecraft runtime {component}"),
        ));
    }


    if let Some(candidate) = best_candidate(&candidates, |c| c.major == required) {
        return Ok((
            candidate.executable.clone(),
            required,
            format!("system Java {}", candidate.major),
        ));
    }


    if allow_install {
        append_console_log(&format!(
            "Java {required} ({component}) is missing; downloading the official Minecraft runtime..."
        ));
        match install_mojang_runtime_raw(component, minecraft_dir) {
            Ok(path) => {
                if let Some((major, _)) = java_version_of(&path) {
                    append_console_log(&format!(
                        "Installed Minecraft runtime {component} (Java {major})."
                    ));
                    return Ok((path, major, format!("Minecraft runtime {component}")));
                }
                append_console_log(&format!("The downloaded {component} runtime could not be verified."));
            }
            Err(error) => {
                append_console_log(&format!("Could not download Minecraft runtime {component}: {error}"));
            }
        }
    }



    if required >= 9 {
        let nearest_major = candidates
            .iter()
            .filter(|c| c.major > required && c.major <= required + 2)
            .map(|c| c.major)
            .min();
        if let Some(candidate) =
            nearest_major.and_then(|major| best_candidate(&candidates, |c| c.major == major))
        {
            append_console_log(&format!(
                "Warning: Java {required} was not found; falling back to Java {} ({}).",
                candidate.major,
                candidate.executable.display()
            ));
            return Ok((
                candidate.executable.clone(),
                candidate.major,
                format!("fallback Java {}", candidate.major),
            ));
        }
    }

    Err(format!(
        "This Minecraft version requires Java {required} ({component}), but no compatible Java was found. Install Java {required} or enable 'Install Java if needed' in settings, then launch again."
    ))
}

fn fade_in(now: Instant) -> Animation<bool> {
    Animation::new(false)
        .duration(Duration::from_millis(420))
        .easing(Easing::EaseOutCubic)
        .go(true, now)
}

impl Default for App {
    fn default() -> Self {
        let now = Instant::now();
        let settings = load_settings();
        let (accounts, accounts_error) = match load_accounts() {
            Ok(accounts) => (accounts, None),
            Err(error) => {
                let message = format!(
                    "Could not decrypt saved accounts: {error}. Your existing account data was left untouched."
                );
                append_console_log(&message);
                (Vec::new(), Some(message))
            }
        };
        let instances: Vec<Instance> = load_json("instances.json");
        let instance_icons = instances
            .iter()
            .filter_map(|instance| {
                let path = app_instance_dir(&instance.name).join("instance.png");
                path.exists()
                    .then(|| (instance.name.to_lowercase(), image::Handle::from_path(path)))
            })
            .collect();
        let mod_target_instance = instances.first().map(|instance| instance.name.clone());
        let fabric_api_installed = mod_target_instance.as_deref().is_some_and(has_fabric_api);
        let appearance_data = appearance::load_appearance();
        let mut skin_previews = HashMap::new();
        let mut active_skin_texture = appearance::SkinTexture::default_steve();
        for skin in &appearance_data.skins {
            if let Some(bytes) = appearance::load_skin_bytes(skin) {
                let slim_override = if skin.variant == "slim" {
                    Some(true)
                } else if skin.variant == "classic" {
                    Some(false)
                } else {
                    None
                };
                if let Some(tex) = appearance::SkinTexture::from_png_bytes(&bytes, slim_override) {
                    let preview = appearance::render_skin_3d(
                        &tex,
                        108,
                        132,
                        appearance::DEFAULT_YAW,
                        appearance::DEFAULT_PITCH,
                    );
                    skin_previews.insert(skin.id.clone(), preview);
                    if appearance_data.active_skin_id.as_deref() == Some(skin.id.as_str()) {
                        active_skin_texture = tex;
                    }
                }
            }
        }
        let skin_preview_big = appearance::render_skin_3d(
            &active_skin_texture,
            340,
            420,
            appearance::DEFAULT_YAW,
            appearance::DEFAULT_PITCH,
        );
        let (name_change_allowed, name_change_unlock_text) = accounts
            .first()
            .and_then(|acc| {
                let key = appearance::account_key(acc);
                appearance_data
                    .last_name_change
                    .get(&key)
                    .and_then(|iso| {
                        appearance::name_change_days_remaining(iso).map(|_| {
                            (false, appearance::format_unlock_date(iso))
                        })
                    })
            })
            .unwrap_or((true, None));
        let initial_name_draft = accounts
            .first()
            .map(|a| a.name.clone())
            .unwrap_or_default();
        Self {
            name: "Play".to_string(),
            ram_input: settings.allocated_ram_mb.to_string(),
            settings_error: String::new(),
            import_status: String::new(),
            importing: false,
            settings,
            sidebar_expanded: false,
            is_maximized: false,
            instance_icon: image::Handle::from_bytes(DEFAULT_INSTANCE_ICON),
            play_icon: image::Handle::from_bytes(INSTANCE_ICON),
            appearance_icon: image::Handle::from_bytes(APPEARANCE_ICON),
            explore_icon: image::Handle::from_bytes(EXPLORE_ICON),
            app_icon: image::Handle::from_bytes(APP_ICON),
            texture: image::Handle::from_bytes(TEXTURE),
            minimize_icon: svg::Handle::from_memory(MINIMIZE_ICON),
            maximize_icon: svg::Handle::from_memory(MAXIMIZE_ICON),
            close_icon: svg::Handle::from_memory(CLOSE_ICON),
            forward_icon: svg::Handle::from_memory(FORWARD_ICON),
            instance_menu_icon: svg::Handle::from_memory(include_bytes!(
                "../assets/window/settings.svg"
            )),
            settings_icon: image::Handle::from_bytes(SETTINGS_ICON),
            active_account: if accounts.is_empty() { None } else { Some(0) },
            accounts,
            account_menu: false,
            account_name: String::new(),
            instances,
            instance_icons,
            recent_instances: load_json("recent_instances.json"),
            open_instance_menu: None,
            rename_target: None,
            rename_draft: String::new(),
            rename_error: String::new(),
            delete_confirmation: None,
            create_modal: false,
            create_error: String::new(),
            draft_instance_name: String::new(),
            draft_instance_version: Some("latest".into()),
            draft_loader: "Vanilla".into(),
            draft_loader_version: None,
            available_loader_versions: Vec::new(),
            loader_versions_for: None,
            loader_versions_loading: false,
            loader_versions_error: None,
            versions: Vec::new(),
            status: accounts_error.unwrap_or_default(),
            mod_search_query: String::new(),
            mod_target_instance,
            mod_search_results: Vec::new(),
            mod_icon_cache: HashMap::new(),
            mod_search_loading: false,
            mod_search_error: String::new(),
            mod_installing: None,
            mod_install_status: String::new(),
            mod_dependency_suggestions: Vec::new(),
            fabric_api_installed,
            launch_started: None,
            main_window: None,
            launch_popup: None,
            #[cfg(windows)]
            tray_icon: None,
            #[cfg(windows)]
            tray_show_id: None,
            #[cfg(windows)]
            tray_console_id: None,
            #[cfg(windows)]
            tray_exit_id: None,
            device_prompt: None,
            player_head: None,

            appearance: appearance_data,
            active_skin_texture,
            skin_preview_big,
            skin_previews,
            skin_yaw: appearance::DEFAULT_YAW,
            skin_pitch: appearance::DEFAULT_PITCH,
            skin_dragging: false,
            skin_drag_last: None,
            skin_uploading: false,
            appearance_status: String::new(),
            appearance_error: String::new(),
            name_draft: initial_name_draft,
            name_changing: false,
            name_change_allowed,
            name_change_unlock_text,

            window_size: Size::new(900.0, 600.0),
            now,
            sidebar_anim: Animation::new(false)
                .duration(Duration::from_millis(280))
                .easing(Easing::EaseInOutCubic),
            content_anim: fade_in(now),
            indicator_anim: Animation::new(0.0_f32)
                .duration(Duration::from_millis(320))
                .easing(Easing::EaseOutCubic),
            gear_anim: Animation::new(false)
                .duration(Duration::from_millis(450))
                .easing(Easing::EaseOutCubic),
            account_presence: Presence::new(),
            menu_presence: Presence::new(),
            create_presence: Presence::new(),
            rename_presence: Presence::new(),
            delete_presence: Presence::new(),
            cards: HashMap::new(),
            avatar_anim: transition(350),
            results_anim: fade_in(now),
            search_started: now,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum WindowAction {
    Drag,
    Minimize,
    ToggleMaximize,
    Close,
}

#[derive(Debug, Clone)]
enum Message {
    DismissPopups,
    Tick(Instant),
    Resized(window::Id, Size),
    ToggleSidebar,
    ConfigHover(bool),
    HideToTrayChanged(bool),
    ThemeChanged(String),
    RamChanged(String),
    InstallJavaChanged(bool),
    OpenConsoleChanged(bool),
    SynchronizeServersChanged(bool),
    ChooseImportFolder,
    ImportFolderChosen(Option<PathBuf>),
    ImportFinished(Result<instance_import::ImportReport, String>),
    ChooseImportPack,
    ImportPackChosen(Option<PathBuf>),
    ImportPackFinished(Result<modpack_import::ImportedModpack, String>),
    CardHover(String, bool),
    ChangeTab(String),
    WindowAction(WindowAction),
    PerformWindowAction(Option<window::Id>, WindowAction),
    WindowOpened,
    WindowCloseRequested(window::Id),
    TrayShow,
    TrayOpenConsole,
    MinecraftExited,
    #[cfg(windows)]
    TrayMenuEvent(tray_icon::menu::MenuId),
    MaximizedChanged(bool),
    ToggleAccounts,
    AccountNameChanged(String),
    AddOfflineAccount,
    SelectAccount(usize),
    CreateInstance,
    OpenCreateInstance,
    CancelCreateInstance,
    DraftInstanceNameChanged(String),
    DraftVersionChanged(String),
    DraftLoaderChanged(String),
    DraftLoaderVersionChanged(String),
    LoaderVersionsLoaded(String, String, Result<Vec<String>, String>),
    LaunchInstance(usize),
    ToggleInstanceMenu(usize, bool),
    OpenInstanceFolder(usize),
    ChangeInstanceName(usize),
    RenameInstanceDraftChanged(String),
    SaveInstanceName,
    CancelRenameInstance,
    AskDeleteInstance(usize),
    CancelDeleteInstance,
    ConfirmDeleteInstance,
    DeleteInstanceFinished(String, Result<(), String>),
    ChooseInstanceIcon(usize),
    InstanceIconChosen(usize, Option<PathBuf>),
    InstanceIconSaved(usize, Result<PathBuf, String>),
    VersionsLoaded(Result<Vec<String>, String>),
    ModSearchQueryChanged(String),
    ModTargetInstanceChanged(String),
    SearchMods,
    ModSearchLoaded(Vec<mod_browser::Project>, String),
    InstallMod(mod_browser::Project),
    ModInstallFinished(String, String, Result<mod_browser::InstallOutcome, String>),
    OpenModPage(String),
    MicrosoftSignIn,
    DeviceCodeReady(Result<DeviceCode, String>),
    MicrosoftAccountReady(Result<Account, String>),
    RefreshVersions,
    LaunchFinished(Result<(String, Account, String), String>),
    LoadActiveAvatar,
    AvatarLoaded(usize, Result<Vec<u8>, String>),
    UploadSkin,
    SkinFileChosen(Option<PathBuf>),
    SkinSaved(Result<(appearance::SavedSkin, Vec<u8>), String>),
    SelectSkin(String),
    SkinUploaded(Result<(Option<appearance::SavedSkin>, String), String>),
    ProfileSkinLoaded(usize, Result<appearance::ProfileSkinInfo, String>),
    NameChangeStatusLoaded(usize, Result<appearance::NameChangeStatus, String>),
    NameDraftChanged(String),
    SubmitNameChange,
    UseOldName(String),
    NameChangeFinished(String, Result<(), String>),
    SkinDragStart,
    SkinDragMove(iced::Point),
    SkinDragEnd,
}

fn semibold() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Semibold,
        ..iced::Font::DEFAULT
    }
}

fn quicksand() -> iced::Font {
    iced::Font::with_name("Quicksand")
}


fn faded(alpha: f32) -> impl Fn(&Theme) -> text::Style {
    move |theme: &Theme| text::Style {
        color: Some(theme.palette().text.scale_alpha(alpha.clamp(0.0, 1.0))),
    }
}


fn launch_progress(elapsed: f32) -> f32 {
    (0.95 * (1.0 - (-elapsed / 24.0).exp())).clamp(0.02, 0.95)
}

fn tab_index(name: &str) -> usize {
    TABS.iter().position(|t| *t == name).unwrap_or(0)
}

impl App {
    #[cfg(windows)]
    fn create_tray_icon(&mut self) {
        if self.tray_icon.is_some() {
            return;
        }
        let icon = match ::image::load_from_memory(APP_ICON) {
            Ok(decoded) => {
                let rgba = decoded.to_rgba8();
                let (width, height) = rgba.dimensions();
                tray_icon::Icon::from_rgba(rgba.into_raw(), width, height)
            }
            Err(error) => {
                append_console_log(&format!("Could not load the tray icon: {error}"));
                return;
            }
        };
        let icon = match icon {
            Ok(icon) => icon,
            Err(error) => {
                append_console_log(&format!("Could not create the tray icon: {error}"));
                return;
            }
        };

        use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
        let menu = Menu::new();
        let show = MenuItem::new("Show Catstrolith", true, None);
        let console = MenuItem::new("Open Console", true, None);
        let exit = MenuItem::new("Exit", true, None);
        let separator = PredefinedMenuItem::separator();
        if menu.append(&show).is_err()
            || menu.append(&console).is_err()
            || menu.append(&separator).is_err()
            || menu.append(&exit).is_err()
        {
            append_console_log("Could not create the Catstrolith tray menu.");
            return;
        }
        match tray_icon::TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip("Catstrolith")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
        {
            Ok(tray) => {
                self.tray_show_id = Some(show.id().clone());
                self.tray_console_id = Some(console.id().clone());
                self.tray_exit_id = Some(exit.id().clone());
                self.tray_icon = Some(tray);
                append_console_log("System tray icon is ready.");
            }
            Err(error) => append_console_log(&format!("Could not create the tray icon: {error}")),
        }
    }

    fn persist_accounts(&mut self) {
        if let Err(error) = save_accounts_strict(&self.accounts) {
            let message = format!("Could not securely save accounts: {error}");
            append_console_log(&message);
            self.status = message;
        }
    }

    fn show_main_window(&self) -> Task<Message> {
        self.main_window
            .map(|id| {
                window::set_mode::<()>(id, window::Mode::Windowed)
                    .then(move |_| window::gain_focus::<Message>(id))
            })
            .unwrap_or_else(Task::none)
    }

    fn boot() -> (Self, Task<Message>) {
        let mut app = Self::default();
        let (main_window, open_main) = window::open(window::Settings {
            size: Size::new(900.0, 600.0),
            min_size: Some(Size::new(400.0, 300.0)),
            position: window::Position::Centered,
            decorations: false,
            transparent: true,
            blur: true,
            exit_on_close_request: false,
            icon: app_icon(),
            ..window::Settings::default()
        });
        app.main_window = Some(main_window);
        (app, open_main.map(|_| Message::WindowOpened))
    }

    fn is_animating(&self) -> bool {
        let now = self.now;
        self.launch_started.is_some()
            || self.mod_search_loading
            || self.results_anim.is_animating(now)
            || self.sidebar_anim.is_animating(now)
            || self.content_anim.is_animating(now)
            || self.indicator_anim.is_animating(now)
            || self.gear_anim.is_animating(now)
            || self.account_presence.anim.is_animating(now)
            || self.menu_presence.anim.is_animating(now)
            || self.create_presence.anim.is_animating(now)
            || self.rename_presence.anim.is_animating(now)
            || self.delete_presence.anim.is_animating(now)
            || self.avatar_anim.is_animating(now)
            || self
                .cards
                .values()
                .any(|card| card.hover.is_animating(now) || card.presence.is_animating(now))
    }

    fn subscription(&self) -> Subscription<Message> {
        
        let animation = if self.is_animating() {
            Subscription::run(animation_ticks)
        } else {
            Subscription::none()
        };
        let resizes = window::resize_events().map(|(id, size)| Message::Resized(id, size));
        let close_requests = window::close_requests().map(Message::WindowCloseRequested);
        #[cfg(windows)]
        let tray = Subscription::run(tray_events);
        #[cfg(not(windows))]
        let tray = Subscription::none();
        let drag_events = if self.skin_dragging {
            iced::event::listen_with(|event, _status, _id| match event {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    Some(Message::SkinDragMove(position))
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Left,
                )) => Some(Message::SkinDragEnd),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        Subscription::batch([
            animation,
            resizes,
            close_requests,
            tray,
            drag_events,
            Subscription::run(minecraft_exit_events),
            Subscription::run(startup_versions),
        ])
    }

    fn sync_animations(&mut self) {
        let now = self.now;
        self.account_presence
            .sync(self.account_menu.then_some(()), now);
        self.menu_presence.sync(self.open_instance_menu, now);
        self.create_presence
            .sync(self.create_modal.then_some(()), now);
        self.rename_presence
            .sync(self.rename_target.map(|_| ()), now);
        let deleting = self
            .delete_confirmation
            .and_then(|index| self.instances.get(index))
            .map(|instance| instance.name.clone());
        self.delete_presence.sync(deleting, now);
    }

    fn card_anim(&mut self, name: &str) -> &mut CardAnim {
        self.cards
            .entry(name.to_lowercase())
            .or_insert_with(CardAnim::settled)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        self.now = Instant::now();
        let activity = self.console_activity(&message);
        let old_status = self.status.clone();
        let old_mod_status = self.mod_install_status.clone();
        let task = self.handle(message);
        if let Some(activity) = activity {
            append_console_log(&activity);
        }
        if self.status != old_status && !self.status.starts_with("On another device, visit ") {
            append_console_log(&format!("Status: {}", self.status));
        }
        if self.mod_install_status != old_mod_status && !self.mod_install_status.is_empty() {
            append_console_log(&format!("Mod installation: {}", self.mod_install_status));
        }
        self.sync_animations();
        task
    }

    fn console_activity(&self, message: &Message) -> Option<String> {
        match message {
            Message::ChangeTab(tab) => Some(format!("Opened the {tab} tab.")),
            Message::ToggleSidebar => Some(if self.sidebar_expanded {
                "Collapsed the navigation sidebar.".into()
            } else {
                "Expanded the navigation sidebar.".into()
            }),
            Message::ToggleAccounts => Some(if self.account_menu {
                "Closed the account menu.".into()
            } else {
                "Opened the account menu.".into()
            }),
            Message::SelectAccount(index) => self
                .accounts
                .get(*index)
                .map(|account| format!("Selected the {} account.", account.name)),
            Message::AddOfflineAccount => Some("Adding an offline account.".into()),
            Message::OpenCreateInstance => Some("Opened the create instance form.".into()),
            Message::CreateInstance => Some("Creating a Minecraft instance.".into()),
            Message::DraftVersionChanged(version) => {
                Some(format!("Selected Minecraft version {version}."))
            }
            Message::DraftLoaderChanged(loader) => Some(format!("Selected the {loader} loader.")),
            Message::DraftLoaderVersionChanged(version) => {
                Some(format!("Selected loader version {version}."))
            }
            Message::LoaderVersionsLoaded(loader, minecraft_version, result) => match result {
                Ok(versions) => Some(format!(
                    "Loaded {} {loader} versions for Minecraft {minecraft_version}.",
                    versions.len()
                )),
                Err(error) => Some(format!("Could not load {loader} versions: {error}")),
            },
            Message::LaunchInstance(index) => self
                .instances
                .get(*index)
                .map(|instance| format!("Preparing to launch {}.", instance.name)),
            Message::ChooseInstanceIcon(index) => self
                .instances
                .get(*index)
                .map(|instance| format!("Choosing an icon for {}.", instance.name)),
            Message::OpenInstanceFolder(index) => self
                .instances
                .get(*index)
                .map(|instance| format!("Opening the folder for {}.", instance.name)),
            Message::ChooseImportFolder => Some("Choosing a folder to import instances from.".into()),
            Message::ChooseImportPack => Some("Choosing a modpack file to import.".into()),
            Message::ImportPackChosen(Some(path)) => {
                Some(format!("Importing modpack {}…", path.display()))
            }
            Message::ImportPackFinished(Ok(imported)) => Some(format!(
                "Imported the {} modpack ({} instance).",
                imported.instance.name, imported.instance.version
            )),
            Message::ImportFolderChosen(Some(path)) => {
                Some(format!("Scanning {} for instances.", path.display()))
            }
            Message::ImportFinished(Ok(report)) => Some(format!(
                "Imported {} instance(s) from {}.",
                report.imported.len(),
                report.launcher
            )),
            Message::TrayOpenConsole => Some("Reopening the Catstrolith console.".into()),
            Message::MinecraftExited => Some("Minecraft exited; restoring the launcher window.".into()),
            Message::ChangeInstanceName(index) => self
                .instances
                .get(*index)
                .map(|instance| format!("Renaming {}.", instance.name)),
            Message::SaveInstanceName => Some("Saving the instance name.".into()),
            Message::AskDeleteInstance(index) => self
                .instances
                .get(*index)
                .map(|instance| format!("Preparing to delete {}.", instance.name)),
            Message::ConfirmDeleteInstance => Some("Deleting the selected instance.".into()),
            Message::RefreshVersions => Some("Checking for Minecraft versions.".into()),
            Message::ModTargetInstanceChanged(name) => {
                Some(format!("Selected {name} for mod management."))
            }
            Message::SearchMods => Some("Searching for mods.".into()),
            Message::InstallMod(project) => Some(format!("Installing the {} mod.", project.title)),
            Message::OpenModPage(_) => Some("Opening a mod page in the browser.".into()),
            Message::MicrosoftSignIn => Some("Starting Microsoft sign-in.".into()),
            Message::DeviceCodeReady(Ok(_)) => {
                Some("Microsoft sign-in code received; waiting for authorization.".into())
            }
            Message::MicrosoftAccountReady(Ok(_)) => Some("Microsoft sign-in completed.".into()),
            Message::VersionsLoaded(Ok(versions)) => {
                Some(format!("Loaded {} Minecraft versions.", versions.len()))
            }
            Message::ModSearchLoaded(results, error) => {
                if error.is_empty() {
                    Some(format!("Found {} mods.", results.len()))
                } else {
                    Some(format!("Mod search failed: {error}"))
                }
            }
            Message::DeleteInstanceFinished(name, Ok(())) => {
                Some(format!("Deleted instance {name}."))
            }
            Message::DeleteInstanceFinished(name, Err(error)) => {
                Some(format!("Could not delete {name}: {error}"))
            }
            _ => None,
        }
    }

    fn start_mod_search(&mut self) -> Task<Message> {
        let Some(instance) = self
            .mod_target_instance
            .as_deref()
            .and_then(|name| self.instances.iter().find(|instance| instance.name == name))
            .cloned()
        else {
            self.mod_search_results.clear();
            self.mod_icon_cache.clear();
            self.mod_search_error = "Create an instance to browse compatible mods.".into();
            self.mod_search_loading = false;
            return Task::none();
        };
        self.mod_search_loading = true;
        self.search_started = self.now;
        self.mod_search_error.clear();
        Task::perform(
            mod_browser::search(
                self.mod_search_query.clone(),
                instance.version,
                instance.loader,
            ),
            |(results, error)| Message::ModSearchLoaded(results, error),
        )
    }

    fn selected_draft_minecraft_version(&self) -> Option<String> {
        match self.draft_instance_version.as_deref()? {
            "latest" => self.versions.first().cloned(),
            version => Some(version.to_owned()),
        }
    }

    fn load_draft_loader_versions(&mut self) -> Task<Message> {
        let Some(minecraft_version) = self.selected_draft_minecraft_version() else {
            self.loader_versions_loading = false;
            self.loader_versions_for = None;
            return Task::none();
        };
        let loader = self.draft_loader.clone();
        self.available_loader_versions.clear();
        self.draft_loader_version = None;
        self.loader_versions_for = Some((loader.clone(), minecraft_version.clone()));
        self.loader_versions_loading = true;
        self.loader_versions_error = None;
        Task::perform(
            load_loader_versions_for(loader.clone(), minecraft_version.clone()),
            move |result| Message::LoaderVersionsLoaded(loader, minecraft_version, result),
        )
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        let now = self.now;

        match &message {
            Message::DismissPopups => {
                self.account_menu = false;
                self.open_instance_menu = None;
            }
            Message::ToggleAccounts => self.open_instance_menu = None,
            Message::ToggleInstanceMenu(_, _) => self.account_menu = false,
            Message::AccountNameChanged(_)
            | Message::SelectAccount(_)
            | Message::AddOfflineAccount
            | Message::MicrosoftSignIn
            | Message::ChooseInstanceIcon(_)
            | Message::OpenInstanceFolder(_)
            | Message::ChangeInstanceName(_)
            | Message::AskDeleteInstance(_)
            | Message::TrayOpenConsole
            | Message::MinecraftExited => {}
            Message::Tick(_)
            | Message::Resized(_, _)
            | Message::ConfigHover(_)
            | Message::CardHover(_, _)
            | Message::PerformWindowAction(_, _)
            | Message::MaximizedChanged(_)
            | Message::DeviceCodeReady(_)
            | Message::MicrosoftAccountReady(_)
            | Message::RefreshVersions
            | Message::LaunchFinished(_)
            | Message::LoadActiveAvatar
            | Message::AvatarLoaded(_, _)
            | Message::UploadSkin
            | Message::SkinFileChosen(_)
            | Message::SkinSaved(_)
            | Message::SelectSkin(_)
            | Message::SkinUploaded(_)
            | Message::ProfileSkinLoaded(_, _)
            | Message::NameChangeStatusLoaded(_, _)
            | Message::NameDraftChanged(_)
            | Message::SubmitNameChange
            | Message::UseOldName(_)
            | Message::NameChangeFinished(_, _)
            | Message::SkinDragStart
            | Message::SkinDragMove(_)
            | Message::SkinDragEnd
            | Message::LoaderVersionsLoaded(_, _, _)
            | Message::VersionsLoaded(_)
            | Message::ModSearchLoaded(_, _)
            | Message::ModInstallFinished(_, _, _)
            | Message::DeleteInstanceFinished(_, _)
            | Message::InstanceIconChosen(_, _)
            | Message::InstanceIconSaved(_, _) => {}
            _ => {
                self.account_menu = false;
                self.open_instance_menu = None;
            }
        }

        match message {
            Message::DismissPopups => Task::none(),
            Message::Tick(instant) => {
                self.now = instant;
                Task::none()
            }
            Message::Resized(id, size) => {
                if self.main_window == Some(id) {
                    self.window_size = size;
                }
                Task::none()
            }
            Message::ToggleSidebar => {
                self.sidebar_expanded = !self.sidebar_expanded;
                self.sidebar_anim.go_mut(self.sidebar_expanded, now);
                Task::none()
            }
            Message::ConfigHover(hovered) => {
                self.gear_anim.go_mut(hovered, now);
                Task::none()
            }
            Message::HideToTrayChanged(enabled) => {
                self.settings.hide_to_tray_on_launch = enabled;
                save_settings(&self.settings);
                Task::none()
            }
            Message::ThemeChanged(theme) => {
                if THEME_PALETTES.contains(&theme.as_str()) {
                    self.settings.theme = theme;
                    save_settings(&self.settings);
                }
                Task::none()
            }
            Message::RamChanged(value) => {
                if !value.chars().all(|c| c.is_ascii_digit()) {
                    return Task::none();
                }
                self.ram_input = value.clone();
                match value.parse::<u32>() {
                    Ok(ram) if (256..=131072).contains(&ram) => {
                        self.settings.allocated_ram_mb = ram;
                        self.settings_error.clear();
                        save_settings(&self.settings);
                    }
                    _ => {
                        self.settings_error = "Enter RAM in MB (256–131072).".into();
                    }
                }
                Task::none()
            }
            Message::InstallJavaChanged(enabled) => {
                self.settings.install_java_if_missing = enabled;
                save_settings(&self.settings);
                Task::none()
            }
            Message::OpenConsoleChanged(enabled) => {
                self.settings.open_console_on_launch = enabled;
                save_settings(&self.settings);
                Task::none()
            }
            Message::SynchronizeServersChanged(enabled) => {
                self.settings.synchronize_servers = enabled;
                save_settings(&self.settings);
                Task::none()
            }
            Message::ChooseImportFolder => {
                if self.importing {
                    return Task::none();
                }
                self.import_status = "Choose the instances folder from your other launcher…".into();
                Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_folder()
                            .await
                            .map(|folder| folder.path().to_owned())
                    },
                    Message::ImportFolderChosen,
                )
            }
            Message::ImportFolderChosen(Some(path)) => {
                self.importing = true;
                self.import_status = format!("Scanning {}…", path.display());
                let existing_names = self.instances.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
                let known_versions = self.versions.clone();
                let target_dir = instances_dir();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            instance_import::import_from_folder(
                                &path,
                                &existing_names,
                                &known_versions,
                                &target_dir,
                            )
                        })
                        .await
                        .map_err(|error| format!("Import failed: {error}"))
                    },
                    Message::ImportFinished,
                )
            }
            Message::ImportFolderChosen(None) => {
                self.import_status = "Import cancelled.".into();
                Task::none()
            }
            Message::ImportFinished(result) => {
                self.importing = false;
                match result {
                    Ok(report) => {
                        let count = report.imported.len();
                        for instance in report.imported {
                            let mut card = CardAnim::settled();
                            card.presence = transition(420);
                            card.presence.go_mut(true, now);
                            self.cards.insert(instance.name.to_lowercase(), card);
                            self.instances.push(instance);
                        }
                        if count > 0 {
                            if self.mod_target_instance.is_none() {
                                self.mod_target_instance =
                                    self.instances.first().map(|i| i.name.clone());
                                self.fabric_api_installed = self
                                    .mod_target_instance
                                    .as_deref()
                                    .is_some_and(has_fabric_api);
                            }
                            save_json("instances.json", &self.instances);
                        }
                        let mut summary = if count == 0 {
                            format!("No instances imported from {}.", report.launcher)
                        } else {
                            format!("Imported {count} instance(s) from {}.", report.launcher)
                        };
                        for line in report.skipped.iter().chain(report.warnings.iter()) {
                            append_console_log(&format!("Import: {line}"));
                        }
                        if !report.skipped.is_empty() {
                            summary.push_str(&format!(
                                " Skipped {}: {}.",
                                report.skipped.len(),
                                report.skipped.join("; ")
                            ));
                        }
                        if !report.warnings.is_empty() {
                            summary.push_str(&format!(
                                " Warnings: {}.",
                                report.warnings.join("; ")
                            ));
                        }
                        self.import_status = summary;
                        self.status = if count > 0 {
                            format!("Imported {count} instance(s) from {}.", report.launcher)
                        } else {
                            format!("No instances imported from {}.", report.launcher)
                        };
                    }
                    Err(error) => {
                        self.import_status = error.clone();
                        self.status = error;
                    }
                }
                Task::none()
            }
            Message::ChooseImportPack => {
                if self.importing {
                    return Task::none();
                }
                self.import_status = "Choose a .mrpack or CurseForge .zip modpack file…".into();
                Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("Modpacks", &["mrpack", "zip"])
                            .pick_file()
                            .await
                            .map(|file| file.path().to_owned())
                    },
                    Message::ImportPackChosen,
                )
            }
            Message::ImportPackChosen(Some(path)) => {
                self.importing = true;
                self.import_status = format!("Importing modpack {}…", path.display());
                self.status = format!("Importing modpack {}…", path.file_name().unwrap_or_default().to_string_lossy());
                let existing_names = self.instances.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
                let known_versions = self.versions.clone();
                let target_dir = instances_dir();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            modpack_import::import_modpack(
                                &path,
                                &existing_names,
                                &known_versions,
                                &target_dir,
                            )
                        })
                        .await
                        .unwrap_or_else(|error| Err(format!("Import failed: {error}")))
                    },
                    Message::ImportPackFinished,
                )
            }
            Message::ImportPackChosen(None) => {
                self.import_status = "Modpack import cancelled.".into();
                Task::none()
            }
            Message::ImportPackFinished(result) => {
                self.importing = false;
                match result {
                    Ok(imported) => {
                        let mut card = CardAnim::settled();
                        card.presence = transition(420);
                        card.presence.go_mut(true, now);
                        self.cards.insert(imported.instance.name.to_lowercase(), card);
                        let instance_name = imported.instance.name.clone();
                        let version = imported.instance.version.clone();
                        self.instances.push(imported.instance);
                        if self.mod_target_instance.is_none() {
                            self.mod_target_instance = Some(instance_name.clone());
                            self.fabric_api_installed =
                                self.mod_target_instance.as_deref().is_some_and(has_fabric_api);
                        }
                        save_json("instances.json", &self.instances);
                        for warning in &imported.warnings {
                            append_console_log(&format!("Modpack import ({instance_name}): {warning}"));
                        }
                        let mut summary = format!(
                            "Imported {instance_name} (Minecraft {version}), downloaded {} file(s).",
                            imported.downloaded
                        );
                        if !imported.warnings.is_empty() {
                            summary.push_str(&format!(
                                " {} warning(s): {}.",
                                imported.warnings.len(),
                                imported.warnings.join("; ")
                            ));
                        }
                        self.import_status = summary;
                        self.status = format!("Imported modpack {instance_name}.");
                    }
                    Err(error) => {
                        self.import_status = error.clone();
                        self.status = error;
                    }
                }
                Task::none()
            }
            Message::CardHover(name, hovered) => {
                self.card_anim(&name).hover.go_mut(hovered, now);
                Task::none()
            }
            Message::ChangeTab(tab) => {
                if tab != self.name {
                    self.indicator_anim.go_mut(tab_index(&tab) as f32, now);
                    self.content_anim = fade_in(now);
                    self.name = tab;
                }
                if self.name == "Explore mods"
                    && self.mod_search_results.is_empty()
                    && !self.mod_search_loading
                {
                    self.start_mod_search()
                } else if self.name == "Appearance" {
                    self.refresh_appearance_for_active_account()
                } else {
                    Task::none()
                }
            }
            Message::WindowAction(action) => {
                Task::done(Message::PerformWindowAction(self.main_window, action))
            }
            Message::PerformWindowAction(Some(id), action) => match action {
                WindowAction::Drag => window::drag(id),
                WindowAction::Minimize => window::minimize(id, true),
                WindowAction::ToggleMaximize => window::toggle_maximize::<()>(id)
                    .then(move |()| window::is_maximized(id).map(Message::MaximizedChanged)),
                WindowAction::Close => {
                    #[cfg(windows)]
                    if self.tray_icon.is_some() {
                        return window::set_mode(id, window::Mode::Hidden);
                    }
                    window::minimize(id, true)
                }
            },
            Message::PerformWindowAction(None, _) => Task::none(),
            Message::WindowOpened => {
                #[cfg(windows)]
                self.create_tray_icon();
                Task::none()
            }
            Message::WindowCloseRequested(id) if self.launch_popup == Some(id) => {
                self.launch_popup = None;
                window::close(id)
            }
            Message::WindowCloseRequested(id) if self.main_window == Some(id) => {
                #[cfg(windows)]
                if self.tray_icon.is_some() {
                    return window::set_mode(id, window::Mode::Hidden);
                }
                window::minimize(id, true)
            }
            Message::WindowCloseRequested(_) => Task::none(),
            Message::TrayShow => self.show_main_window(),
            Message::TrayOpenConsole => {
                start_console();
                Task::none()
            }
            Message::MinecraftExited => self.show_main_window(),
            #[cfg(windows)]
            Message::TrayMenuEvent(id) => {
                if self.tray_show_id.as_ref() == Some(&id) {
                    Task::done(Message::TrayShow)
                } else if self.tray_console_id.as_ref() == Some(&id) {
                    Task::done(Message::TrayOpenConsole)
                } else if self.tray_exit_id.as_ref() == Some(&id) {
                    stop_console();
                    iced::exit()
                } else {
                    Task::none()
                }
            }
            Message::MaximizedChanged(is_maximized) => {
                self.is_maximized = is_maximized;
                Task::none()
            }
            Message::ToggleAccounts => {
                self.account_menu = !self.account_menu;
                Task::none()
            }
            Message::LoadActiveAvatar => self
                .active_account
                .and_then(|index| {
                    self.accounts.get(index).cloned().map(|account| {
                        Task::perform(fetch_player_head(account), move |result| {
                            Message::AvatarLoaded(index, result)
                        })
                    })
                })
                .unwrap_or_else(Task::none),
            Message::AvatarLoaded(index, result) => {
                if self.active_account == Some(index) {
                    if let Ok(bytes) = result {
                        self.player_head = Some(image::Handle::from_bytes(bytes));
                        self.avatar_anim = transition(350);
                        self.avatar_anim.go_mut(true, now);
                    }
                }
                Task::none()
            }
            Message::AccountNameChanged(name) => {
                self.account_name = name;
                Task::none()
            }
            Message::AddOfflineAccount => {
                if !self.can_add_offline_account() {
                    self.status =
                        "Sign in with a Microsoft account first to add offline accounts.".into();
                    return Task::none();
                }
                let name = self.account_name.trim();
                if name.is_empty() {
                    self.status = "Enter a player name first.".into();
                } else if name.chars().count() > 16
                    || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    self.status = "Use 1–16 letters, numbers, or underscores.".into();
                } else {
                    let identity = mc_launcher_core::account::Account::offline(name);
                    self.accounts.push(Account {
                        name: name.to_string(),
                        kind: "Offline".into(),
                        token: None,
                        uuid: Some(identity.uuid().to_owned()),
                        refresh_token: None,
                    });
                    self.active_account = Some(self.accounts.len() - 1);
                    self.persist_accounts();
                    self.account_name.clear();
                    self.account_menu = false;
                    self.status = "Offline account added.".into();
                    let index = self.accounts.len() - 1;
                    return Task::perform(
                        fetch_player_head(self.accounts[index].clone()),
                        move |result| Message::AvatarLoaded(index, result),
                    );
                }
                Task::none()
            }
            Message::SelectAccount(index) => {
                if index < self.accounts.len() {
                    self.active_account = Some(index);
                    self.account_menu = false;
                    self.name_draft = self.accounts[index].name.clone();
                    self.update_name_cooldown_from_cache();
                    let avatar_task = Task::perform(
                        fetch_player_head(self.accounts[index].clone()),
                        move |result| Message::AvatarLoaded(index, result),
                    );
                    let appearance_task = if self.name == "Appearance" {
                        self.refresh_appearance_for_active_account()
                    } else {
                        Task::none()
                    };
                    return Task::batch([avatar_task, appearance_task]);
                }
                Task::none()
            }
            Message::UploadSkin => {
                self.appearance_error.clear();
                Task::perform(
                    tokio::task::spawn_blocking(appearance::pick_skin_file),
                    |result| Message::SkinFileChosen(result.ok().flatten()),
                )
            }
            Message::SkinFileChosen(None) => Task::none(),
            Message::SkinFileChosen(Some(path)) => {
                let display_name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Skin")
                    .to_string();
                self.appearance_status = "Saving skin…".into();
                self.appearance_error.clear();
                Task::perform(
                    tokio::task::spawn_blocking(move || {
                        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                        appearance::save_skin_bytes(&bytes, display_name, None, None)
                    }),
                    |res| match res {
                        Ok(inner) => Message::SkinSaved(inner),
                        Err(e) => Message::SkinSaved(Err(e.to_string())),
                    },
                )
            }
            Message::SkinSaved(Ok((skin, bytes))) => {
                self.register_saved_skin(skin.clone(), &bytes, true);
                self.upload_skin_if_microsoft(Some(skin), bytes)
            }
            Message::SkinSaved(Err(error)) => {
                self.appearance_status.clear();
                self.appearance_error = error;
                Task::none()
            }
            Message::SelectSkin(id) => {
                let Some(skin) = self.appearance.skins.iter().find(|s| s.id == id).cloned() else {
                    return Task::none();
                };
                let Some(bytes) = appearance::load_skin_bytes(&skin) else {
                    self.appearance_error = "Could not find that skin file on disk.".into();
                    return Task::none();
                };
                self.appearance.active_skin_id = Some(skin.id.clone());
                appearance::save_appearance(&self.appearance);
                let slim_override = Some(skin.variant == "slim");
                if let Some(tex) = appearance::SkinTexture::from_png_bytes(&bytes, slim_override) {
                    self.active_skin_texture = tex;
                    self.rebuild_big_skin_preview();
                }
                self.appearance_error.clear();
                self.upload_skin_if_microsoft(Some(skin), bytes)
            }
            Message::SkinUploaded(Ok((_skin, msg))) => {
                self.skin_uploading = false;
                self.appearance_error.clear();
                self.appearance_status = msg;
                if let Some(index) = self.active_account {
                    if let Some(acc) = self.accounts.get(index).cloned() {
                        return Task::perform(fetch_player_head(acc), move |result| {
                            Message::AvatarLoaded(index, result)
                        });
                    }
                }
                Task::none()
            }
            Message::SkinUploaded(Err(error)) => {
                self.skin_uploading = false;
                self.appearance_status.clear();
                self.appearance_error = error;
                Task::none()
            }
            Message::ProfileSkinLoaded(index, Ok(info)) => {
                if self.active_account != Some(index) {
                    return Task::none();
                }
                if !info.current_name.is_empty() {
                    if let Some(acc) = self.accounts.get_mut(index) {
                        if acc.name != info.current_name {
                            let old = acc.name.clone();
                            let key = appearance::account_key(acc);
                            Self::push_name_history(&mut self.appearance, &key, &old);
                            acc.name = info.current_name.clone();
                            self.name_draft = info.current_name.clone();
                            self.persist_accounts();
                        }
                    }
                }
                if let Some(bytes) = info.png_bytes {
                    let existing_id = info.skin_url.as_deref().and_then(|url| {
                        self.appearance
                            .skins
                            .iter()
                            .find(|s| s.url.as_deref() == Some(url))
                            .map(|s| s.id.clone())
                    });
                    if let Some(id) = existing_id {
                        self.appearance.active_skin_id = Some(id);
                        appearance::save_appearance(&self.appearance);
                        if let Some(tex) = appearance::SkinTexture::from_png_bytes(
                            &bytes,
                            Some(info.variant == "slim"),
                        ) {
                            self.active_skin_texture = tex;
                            self.rebuild_big_skin_preview();
                        }
                    } else if let Ok((saved, saved_bytes)) = appearance::save_skin_bytes(
                        &bytes,
                        "Current skin".into(),
                        Some(&info.variant),
                        info.skin_url,
                    ) {
                        self.register_saved_skin(saved, &saved_bytes, true);
                    }
                }
                Task::none()
            }
            Message::ProfileSkinLoaded(_, Err(_)) => Task::none(),
            Message::NameChangeStatusLoaded(index, Ok(status)) => {
                if self.active_account != Some(index) {
                    return Task::none();
                }
                let key = appearance::account_key(&self.accounts[index]);
                if let Some(changed_at) = status.changed_at {
                    self.appearance
                        .last_name_change
                        .insert(key, changed_at.clone());
                    appearance::save_appearance(&self.appearance);
                    self.name_change_unlock_text = appearance::format_unlock_date(&changed_at);
                } else {
                    self.name_change_unlock_text = None;
                }
                self.name_change_allowed = status.allowed;
                Task::none()
            }
            Message::NameChangeStatusLoaded(_, Err(_)) => Task::none(),
            Message::NameDraftChanged(value) => {
                if self.name_change_allowed {
                    self.name_draft = value;
                }
                Task::none()
            }
            Message::UseOldName(old_name) => {
                if !self.name_change_allowed {
                    return Task::none();
                }
                self.name_draft = old_name;
                Task::none()
            }
            Message::SubmitNameChange => {
                if !self.name_change_allowed || self.name_changing {
                    return Task::none();
                }
                let new_name = self.name_draft.trim().to_string();
                let Some(index) = self.active_account else {
                    self.appearance_error = "Sign in to an account first.".into();
                    return Task::none();
                };
                if new_name.len() < 3 || new_name.len() > 16 {
                    self.appearance_error =
                        "Username must be 3–16 letters, numbers, or underscores.".into();
                    return Task::none();
                }
                let account = self.accounts[index].clone();
                if account.name == new_name {
                    return Task::none();
                }
                self.appearance_error.clear();
                if let Some(token) = account.token {
                    self.name_changing = true;
                    self.appearance_status = format!("Changing username to {new_name}…");
                    let target_name = new_name.clone();
                    Task::perform(
                        appearance::change_minecraft_name(token, target_name),
                        move |res| Message::NameChangeFinished(new_name, res),
                    )
                } else {
                    
                    let key = appearance::account_key(&account);
                    let old_name = account.name.clone();
                    Self::push_name_history(&mut self.appearance, &key, &old_name);
                    if let Some(acc) = self.accounts.get_mut(index) {
                        acc.name = new_name.clone();
                    }
                    self.persist_accounts();
                    appearance::save_appearance(&self.appearance);
                    self.appearance_status = format!("Username updated to {new_name}.");
                    Task::none()
                }
            }
            Message::NameChangeFinished(new_name, Ok(())) => {
                self.name_changing = false;
                if let Some(index) = self.active_account {
                    if let Some(acc) = self.accounts.get_mut(index) {
                        let key = appearance::account_key(acc);
                        let old_name = acc.name.clone();
                        Self::push_name_history(&mut self.appearance, &key, &old_name);
                        let now_iso = chrono::Utc::now().to_rfc3339();
                        self.appearance
                            .last_name_change
                            .insert(key, now_iso.clone());
                        self.name_change_allowed = false;
                        self.name_change_unlock_text = appearance::format_unlock_date(&now_iso);
                        acc.name = new_name.clone();
                        self.name_draft = new_name.clone();
                        self.persist_accounts();
                        appearance::save_appearance(&self.appearance);
                    }
                }
                self.appearance_error.clear();
                self.appearance_status = format!("Username changed to {new_name}!");
                Task::none()
            }
            Message::NameChangeFinished(_, Err(error)) => {
                self.name_changing = false;
                self.appearance_status.clear();
                self.appearance_error = error;
                Task::none()
            }
            Message::SkinDragStart => {
                self.skin_dragging = true;
                self.skin_drag_last = None;
                Task::none()
            }
            Message::SkinDragMove(pos) => {
                if self.skin_dragging {
                    if let Some(last) = self.skin_drag_last {
                        let dx = pos.x - last.x;
                        let dy = pos.y - last.y;
                        self.skin_yaw += dx * 0.014;
                        self.skin_pitch = (self.skin_pitch + dy * 0.012).clamp(-0.9, 0.9);
                        self.rebuild_big_skin_preview();
                    }
                    self.skin_drag_last = Some(pos);
                }
                Task::none()
            }
            Message::SkinDragEnd => {
                self.skin_dragging = false;
                self.skin_drag_last = None;
                Task::none()
            }
            Message::RefreshVersions => {
                self.status = "Loading Minecraft versions…".into();
                Self::load_versions()
            }
            Message::OpenCreateInstance => {
                self.create_modal = true;
                self.create_error.clear();
                self.draft_instance_name.clear();
                self.draft_instance_version = Some("latest".into());
                self.draft_loader = "Vanilla".into();
                self.draft_loader_version = None;
                self.available_loader_versions.clear();
                self.loader_versions_for = None;
                self.loader_versions_loading = false;
                self.loader_versions_error = None;
                Task::none()
            }
            Message::CancelCreateInstance => {
                self.create_modal = false;
                Task::none()
            }
            Message::DraftInstanceNameChanged(name) => {
                self.draft_instance_name = name;
                self.create_error.clear();
                Task::none()
            }
            Message::DraftVersionChanged(version) => {
                self.draft_instance_version = Some(version);
                if self.draft_loader == "Vanilla" {
                    Task::none()
                } else {
                    self.load_draft_loader_versions()
                }
            }
            Message::DraftLoaderChanged(loader) => {
                self.draft_loader = loader;
                self.available_loader_versions.clear();
                self.loader_versions_for = None;
                self.loader_versions_loading = false;
                self.loader_versions_error = None;
                if self.draft_loader == "Vanilla" {
                    self.draft_loader_version = None;
                    Task::none()
                } else {
                    self.load_draft_loader_versions()
                }
            }
            Message::DraftLoaderVersionChanged(version) => {
                self.draft_loader_version = Some(version);
                Task::none()
            }
            Message::LoaderVersionsLoaded(loader, minecraft_version, result) => {
                let still_selected = self.loader_versions_for.as_ref()
                    == Some(&(loader.clone(), minecraft_version.clone()))
                    && self.draft_loader == loader
                    && self.selected_draft_minecraft_version().as_deref()
                        == Some(minecraft_version.as_str());
                if still_selected {
                    self.loader_versions_loading = false;
                    match result {
                        Ok(versions) => {
                            if versions.is_empty() {
                                self.available_loader_versions.clear();
                                self.draft_loader_version = None;
                            } else {
                                self.draft_loader_version = Some("latest".into());
                                self.available_loader_versions =
                                    std::iter::once("latest".into()).chain(versions).collect();
                            }
                            self.loader_versions_error = None;
                        }
                        Err(error) => {
                            self.available_loader_versions.clear();
                            self.draft_loader_version = None;
                            self.loader_versions_error = Some(error);
                        }
                    }
                }
                Task::none()
            }
            Message::CreateInstance => {
                let name = self.draft_instance_name.trim();
                if name.is_empty() {
                    self.create_error = "Enter an instance name.".into();
                } else if name.chars().count() > 32
                    || !name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '_' || c == '-')
                {
                    self.create_error =
                        "Use up to 32 letters, numbers, spaces, hyphens, or underscores.".into();
                } else if self
                    .instances
                    .iter()
                    .any(|i| i.name.eq_ignore_ascii_case(name))
                {
                    self.create_error = "An instance with that name already exists.".into();
                } else if let Some(version) = self.draft_instance_version.clone() {
                    let version = if version == "latest" {
                        match self.versions.first() {
                            Some(version) => version.clone(),
                            None => {
                                self.create_error = "Minecraft versions are still loading.".into();
                                return Task::none();
                            }
                        }
                    } else {
                        version
                    };
                    let instance = Instance {
                        name: name.to_owned(),
                        version,
                        loader: self.draft_loader.clone(),
                        loader_version: self
                            .draft_loader_version
                            .clone()
                            .unwrap_or_else(|| "latest".into()),
                    };
                    let _ = std::fs::create_dir_all(app_instance_dir(&instance.name));
                    let created_loader = instance.loader.clone();
                    let mut card = CardAnim::settled();
                    card.presence = transition(420);
                    card.presence.go_mut(true, now);
                    self.cards.insert(instance.name.to_lowercase(), card);
                    self.instances.push(instance);
                    if self.mod_target_instance.is_none() {
                        self.mod_target_instance =
                            self.instances.last().map(|item| item.name.clone());
                        self.fabric_api_installed = self
                            .mod_target_instance
                            .as_deref()
                            .is_some_and(has_fabric_api);
                    }
                    save_json("instances.json", &self.instances);
                    self.create_modal = false;
                    self.create_error.clear();
                    self.status = format!("{} instance created.", created_loader);
                } else {
                    self.create_error = "Choose a Minecraft version first.".into();
                }
                Task::none()
            }
            Message::LaunchInstance(index) => {
                if self.launch_started.is_some() {
                    return Task::none();
                } else if self.active_account.is_none() {
                    self.status = "Add or select an account before launching.".into();
                } else if let (Some(instance), Some(account)) = (
                    self.instances.get(index).cloned(),
                    self.active_account
                        .and_then(|i| self.accounts.get(i).cloned()),
                ) {
                    self.status = format!(
                        "Preparing {}: verifying sign-in, checking game files, and starting Java.",
                        instance.name
                    );
                    self.launch_started = Some(now);
                    let (popup_id, open_popup) = window::open(window::Settings {
                        size: Size::new(390.0, 132.0),
                        min_size: Some(Size::new(390.0, 132.0)),
                        max_size: Some(Size::new(390.0, 132.0)),
                        position: window::Position::Centered,
                        resizable: false,
                        decorations: true,
                        transparent: false,
                        level: window::Level::AlwaysOnTop,
                        exit_on_close_request: false,
                        icon: app_icon(),
                        ..window::Settings::default()
                    });
                    self.launch_popup = Some(popup_id);
                    let launch = Task::perform(
                        launch_with_refresh(instance, account, self.settings.clone()),
                        Message::LaunchFinished,
                    );
                    return Task::batch([open_popup.map(|_| Message::WindowOpened), launch]);
                }
                Task::none()
            }
            Message::ChooseInstanceIcon(index) => Task::perform(
                async move {
                    rfd::AsyncFileDialog::new()
                        .add_filter(
                            "Image files",
                            &[
                                "png", "jpg", "jpeg", "webp", "bmp", "gif", "ico", "tif", "tiff",
                            ],
                        )
                        .pick_file()
                        .await
                        .map(|file| file.path().to_owned())
                },
                move |path| Message::InstanceIconChosen(index, path),
            ),
            Message::InstanceIconChosen(index, Some(source)) => {
                let Some(instance) = self.instances.get(index).cloned() else {
                    return Task::none();
                };
                let destination = app_instance_dir(&instance.name).join("instance.png");
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            convert_instance_icon(&source, &destination)
                        })
                        .await
                        .map_err(|error| error.to_string())?
                    },
                    move |result| Message::InstanceIconSaved(index, result),
                )
            }
            Message::InstanceIconChosen(_, None) => Task::none(),
            Message::InstanceIconSaved(index, result) => {
                match result {
                    Ok(path) => {
                        if let Some(instance) = self.instances.get(index) {
                            self.instance_icons.insert(
                                instance.name.to_lowercase(),
                                image::Handle::from_path(path),
                            );
                            self.status = format!("Icon saved for {}.", instance.name);
                        }
                    }
                    Err(error) => self.status = format!("Could not save instance icon: {error}"),
                }
                Task::none()
            }
            Message::ToggleInstanceMenu(index, is_quick_play) => {
                let target = (index, is_quick_play);
                self.open_instance_menu = if self.open_instance_menu == Some(target) {
                    None
                } else {
                    Some(target)
                };
                Task::none()
            }
            Message::OpenInstanceFolder(index) => {
                self.open_instance_menu = None;
                if let Some(instance) = self.instances.get(index) {
                    let path = app_instance_dir(&instance.name);
                    if let Err(error) = std::fs::create_dir_all(&path) {
                        self.status = format!("Could not create instance folder: {error}");
                    } else if let Err(error) = open_path(&path) {
                        self.status = format!("Could not open instance folder: {error}");
                    } else {
                        self.status = format!("Opened folder for {}.", instance.name);
                    }
                }
                Task::none()
            }
            Message::ChangeInstanceName(index) => {
                if let Some(instance) = self.instances.get(index) {
                    self.rename_draft = instance.name.clone();
                    self.rename_target = Some(index);
                    self.rename_error.clear();
                }
                self.open_instance_menu = None;
                Task::none()
            }
            Message::RenameInstanceDraftChanged(name) => {
                self.rename_draft = name;
                self.rename_error.clear();
                Task::none()
            }
            Message::CancelRenameInstance => {
                self.rename_target = None;
                Task::none()
            }
            Message::SaveInstanceName => {
                let Some(index) = self.rename_target else {
                    return Task::none();
                };
                let name = self.rename_draft.trim().to_owned();
                if !valid_instance_name(&name) {
                    self.rename_error =
                        "Use up to 32 letters, numbers, spaces, hyphens, or underscores.".into();
                    return Task::none();
                }
                if self
                    .instances
                    .iter()
                    .enumerate()
                    .any(|(other_index, instance)| {
                        other_index != index && instance.name.eq_ignore_ascii_case(&name)
                    })
                {
                    self.rename_error = "An instance with that name already exists.".into();
                    return Task::none();
                }
                let Some(old_name) = self
                    .instances
                    .get(index)
                    .map(|instance| instance.name.clone())
                else {
                    return Task::none();
                };
                if old_name.eq_ignore_ascii_case(&name) {
                    self.rename_target = None;
                    return Task::none();
                }
                let instances_dir = instances_dir();
                let old_dir = instances_dir.join(&old_name);
                let new_dir = instances_dir.join(&name);
                if new_dir.exists() {
                    self.rename_error = "A folder with that name already exists.".into();
                    return Task::none();
                }
                if old_dir.exists() {
                    if let Err(error) = std::fs::rename(&old_dir, &new_dir) {
                        self.rename_error = format!("Could not rename instance folder: {error}");
                        return Task::none();
                    }
                }
                if let Some(instance) = self.instances.get_mut(index) {
                    instance.name = name.clone();
                }
                if self.mod_target_instance.as_deref() == Some(old_name.as_str()) {
                    self.mod_target_instance = Some(name.clone());
                }
                if let Some(icon) = self.instance_icons.remove(&old_name.to_lowercase()) {
                    self.instance_icons.insert(
                        name.to_lowercase(),
                        if new_dir.join("instance.png").is_file() {
                            image::Handle::from_path(new_dir.join("instance.png"))
                        } else {
                            icon
                        },
                    );
                }
                for recent in &mut self.recent_instances {
                    if recent.eq_ignore_ascii_case(&old_name) {
                        *recent = name.clone();
                    }
                }
                save_json("instances.json", &self.instances);
                save_json("recent_instances.json", &self.recent_instances);
                self.status = format!("Renamed instance to {name}.");
                self.rename_target = None;
                self.rename_error.clear();
                Task::none()
            }
            Message::AskDeleteInstance(index) => {
                self.open_instance_menu = None;
                self.delete_confirmation = Some(index);
                Task::none()
            }
            Message::CancelDeleteInstance => {
                self.delete_confirmation = None;
                Task::none()
            }
            Message::ConfirmDeleteInstance => {
                let Some(index) = self.delete_confirmation.take() else {
                    return Task::none();
                };
                let Some(instance) = self.instances.get(index).cloned() else {
                    return Task::none();
                };
                let instance_name = instance.name.clone();
                let path = app_instance_dir(&instance.name);
                self.status = "Deleting instance...".into();
                self.card_anim(&instance_name).presence.go_mut(false, now);
                Task::perform(
                    async move {
                        
                        futures_timer::Delay::new(Duration::from_millis(300)).await;
                        tokio::task::spawn_blocking(move || {
                            if path.exists() {
                                std::fs::remove_dir_all(path).map_err(|error| error.to_string())?;
                            }
                            Ok(())
                        })
                        .await
                        .map_err(|error| error.to_string())?
                    },
                    move |result| Message::DeleteInstanceFinished(instance_name, result),
                )
            }
            Message::DeleteInstanceFinished(instance_name, result) => {
                match result {
                    Ok(())
                        if self
                            .instances
                            .iter()
                            .any(|instance| instance.name == instance_name) =>
                    {
                        let index = self
                            .instances
                            .iter()
                            .position(|instance| instance.name == instance_name)
                            .unwrap();
                        let removed = self.instances.remove(index);
                        if self.mod_target_instance.as_deref() == Some(removed.name.as_str()) {
                            self.mod_target_instance =
                                self.instances.first().map(|instance| instance.name.clone());
                            self.fabric_api_installed = self
                                .mod_target_instance
                                .as_deref()
                                .is_some_and(has_fabric_api);
                            self.mod_search_results.clear();
                            self.mod_icon_cache.clear();
                            self.mod_dependency_suggestions.clear();
                        }
                        self.instance_icons.remove(&removed.name.to_lowercase());
                        self.cards.remove(&removed.name.to_lowercase());
                        self.recent_instances
                            .retain(|name| !name.eq_ignore_ascii_case(&removed.name));
                        self.open_instance_menu = None;
                        save_json("instances.json", &self.instances);
                        save_json("recent_instances.json", &self.recent_instances);
                        self.status = format!("Deleted instance {}.", removed.name);
                    }
                    Ok(()) => {}
                    Err(error) => {
                        self.card_anim(&instance_name).presence.go_mut(true, now);
                        self.status = format!("Could not delete instance: {error}");
                    }
                }
                Task::none()
            }
            Message::LaunchFinished(result) => {
                self.launch_started = None;
                let launched = result.is_ok();
                match result {
                    Ok((message, account, instance_name)) => {
                        
                        if let Some(slot) = self
                            .accounts
                            .iter_mut()
                            .find(|a| a.kind == account.kind && a.name == account.name)
                        {
                            *slot = account;
                            self.persist_accounts();
                        }
                        self.recent_instances
                            .retain(|name| !name.eq_ignore_ascii_case(&instance_name));
                        self.recent_instances.insert(0, instance_name);
                        self.recent_instances.truncate(3);
                        save_json("recent_instances.json", &self.recent_instances);
                        self.status = message;
                    }
                    Err(error) => self.status = format!("Launch failed: {error}"),
                }
                let close_popup = self
                    .launch_popup
                    .take()
                    .map(window::close)
                    .unwrap_or_else(Task::none);
                let hide_main = if launched && self.settings.hide_to_tray_on_launch && {
                    #[cfg(windows)]
                    {
                        self.tray_icon.is_some()
                    }
                    #[cfg(not(windows))]
                    {
                        false
                    }
                } {
                    self.main_window
                        .map(|id| window::set_mode(id, window::Mode::Hidden))
                        .unwrap_or_else(Task::none)
                } else {
                    Task::none()
                };
                Task::batch([close_popup, hide_main])
            }
            Message::VersionsLoaded(result) => {
                match result {
                    Ok(versions) => {
                        self.versions = versions;
                        
                        if self.status == "Loading Minecraft versions…" {
                            self.status.clear();
                        }
                    }
                    Err(error) => self.status = error,
                }
                Task::none()
            }
            Message::ModSearchQueryChanged(query) => {
                self.mod_search_query = query;
                Task::none()
            }
            Message::ModTargetInstanceChanged(instance_name) => {
                self.fabric_api_installed = has_fabric_api(&instance_name);
                self.mod_target_instance = Some(instance_name);
                self.mod_search_results.clear();
                self.mod_icon_cache.clear();
                self.mod_dependency_suggestions.clear();
                if self.name == "Explore mods" {
                    self.start_mod_search()
                } else {
                    Task::none()
                }
            }
            Message::SearchMods => self.start_mod_search(),
            Message::ModSearchLoaded(results, error) => {
                self.mod_icon_cache = results
                    .iter()
                    .filter_map(|project| {
                        project.icon_bytes.as_ref().map(|bytes| {
                            (
                                format!("{:?}:{}", project.source, project.id),
                                image::Handle::from_bytes(bytes.clone()),
                            )
                        })
                    })
                    .collect();
                self.mod_search_results = results;
                self.mod_search_error = error;
                self.mod_search_loading = false;
                self.results_anim = fade_in(now);
                Task::none()
            }
            Message::InstallMod(project) => {
                let Some(instance) = self
                    .mod_target_instance
                    .as_deref()
                    .and_then(|name| self.instances.iter().find(|item| item.name == name))
                    .cloned()
                else {
                    self.mod_install_status = "Create an instance before adding mods.".into();
                    return Task::none();
                };
                let install_key = format!("{:?}:{}", project.source, project.id);
                if self.mod_installing.is_some() {
                    return Task::none();
                }
                self.mod_installing = Some(install_key.clone());
                self.mod_install_status = format!("Adding {}…", project.title);
                let target_name = instance.name.clone();
                Task::perform(
                    mod_browser::install(
                        project,
                        instance.name.clone(),
                        instance.version,
                        instance.loader,
                        app_instance_dir(&instance.name).join("mods"),
                    ),
                    move |result| Message::ModInstallFinished(install_key, target_name, result),
                )
            }
            Message::ModInstallFinished(install_key, installed_instance, result) => {
                if self.mod_installing.as_deref() == Some(&install_key) {
                    self.mod_installing = None;
                    match result {
                        Ok(outcome) => {
                            let target_is_selected = self.mod_target_instance.as_deref()
                                == Some(installed_instance.as_str());
                            if target_is_selected
                                && install_key == format!("Modrinth:{FABRIC_API_PROJECT_ID}")
                            {
                                self.fabric_api_installed = self
                                    .mod_target_instance
                                    .as_deref()
                                    .is_some_and(has_fabric_api);
                            }
                            self.mod_install_status = outcome.message;
                            if target_is_selected {
                                self.mod_dependency_suggestions.retain(|project| {
                                    format!("{:?}:{}", project.source, project.id) != install_key
                                });
                                for dependency in outcome.dependencies {
                                    let key = format!("{:?}:{}", dependency.source, dependency.id);
                                    if key != install_key
                                        && !self.mod_dependency_suggestions.iter().any(|existing| {
                                            format!("{:?}:{}", existing.source, existing.id) == key
                                        })
                                    {
                                        self.mod_dependency_suggestions.push(dependency);
                                    }
                                }
                            }
                        }
                        Err(error) => self.mod_install_status = error,
                    }
                }
                Task::none()
            }
            Message::OpenModPage(url) => {
                if let Err(error) = open_mod_page(&url) {
                    self.mod_install_status = error;
                }
                Task::none()
            }
            Message::MicrosoftSignIn => {
                self.status = "Connecting to Microsoft…".into();
                Task::perform(begin_microsoft_login(), Message::DeviceCodeReady)
            }
            Message::DeviceCodeReady(result) => match result {
                Ok(device) => {
                    self.status = format!(
                        "On another device, visit {} and enter {}",
                        device.uri, device.user_code
                    );
                    self.device_prompt = Some(device.user_code.clone());
                    Task::perform(
                        finish_microsoft_login(device),
                        Message::MicrosoftAccountReady,
                    )
                }
                Err(error) => {
                    self.status = format!("Microsoft sign-in failed: {error}");
                    Task::none()
                }
            },
            Message::MicrosoftAccountReady(result) => {
                match result {
                    Ok(account) => {
                        if let Some(index) = self
                            .accounts
                            .iter()
                            .position(|a| a.name == account.name && a.kind == "Microsoft")
                        {
                            self.accounts[index] = account;
                            self.active_account = Some(index);
                        } else {
                            self.accounts.push(account);
                            self.active_account = Some(self.accounts.len() - 1);
                        }
                        self.persist_accounts();
                        self.account_menu = false;
                        self.device_prompt = None;
                        self.status = "Microsoft account signed in.".into();
                        let index = self.active_account.unwrap_or(0);
                        return Task::perform(
                            fetch_player_head(self.accounts[index].clone()),
                            move |result| Message::AvatarLoaded(index, result),
                        );
                    }
                    Err(error) => {
                        self.status = format!("Microsoft sign-in failed: {error}");
                        self.device_prompt = None;
                    }
                }
                Task::none()
            }
        }
    }

    fn load_versions() -> Task<Message> {
        Task::perform(
            async {
                
                let client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(15))
                    .build()
                    .map_err(|e| format!("Could not load Minecraft versions: {e}"))?;
                let result = client
                    .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
                    .send()
                    .await
                    .map_err(|e| format!("Could not load Minecraft versions: {e}"))?
                    .json::<serde_json::Value>()
                    .await
                    .map_err(|e| format!("Invalid version manifest: {e}"))?;
                let latest = result["latest"]["release"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                let mut versions: Vec<String> = result["versions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|v| v["type"] == "release")
                    .filter_map(|v| v["id"].as_str().map(str::to_owned))
                    .collect();
                if !latest.is_empty() {
                    versions.retain(|v| v != &latest);
                    versions.insert(0, latest);
                }
                Ok(versions)
            },
            Message::VersionsLoaded,
        )
    }

    fn view(&self, id: window::Id) -> Element<'_, Message> {
        if self.launch_popup == Some(id) {
            return self.launch_popup_view();
        }
        self.main_view()
    }

    fn launch_popup_view(&self) -> Element<'_, Message> {
        let progress = self
            .launch_started
            .map(|started| launch_progress(self.now.duration_since(started).as_secs_f32()))
            .unwrap_or(0.0);
        let filled_portions = (progress.clamp(0.0, 1.0) * 1000.0).round() as u16;
        let empty_portions = 1000_u16.saturating_sub(filled_portions);
        let pulse = self.launch_started.map_or(0.0, |t| {
            0.5 + 0.5 * (self.now.duration_since(t).as_secs_f32() * 4.0).sin()
        });
        let progress_bar = container(
            row![
                container(iced::widget::Space::new())
                    .width(iced::Length::FillPortion(filled_portions.max(1)))
                    .height(Fill)
                    .style(styles::progress_fill(pulse)),
                container(iced::widget::Space::new())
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
        });

        container(
            column![
                text("Preparing Minecraft").size(16).font(semibold()),
                text(&self.status).size(12).style(faded(0.78)).width(Fill),
                iced::widget::Space::new().height(Fill),
                row![
                    progress_bar,
                    text(format!("{}%", (progress * 100.0).round() as u32))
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

    fn main_view(&self) -> Element<'_, Message> {
        let now = self.now;
        let accent_color = self.accent_color();

        
        let sidebar_p: f32 = self.sidebar_anim.interpolate(0.0, 1.0, now);
        let content_p: f32 = self.content_anim.interpolate(0.0, 1.0, now);
        let gear_angle: f32 = self.gear_anim.interpolate(0.0, FRAC_PI_4, now);
        let indicator_pos: f32 = self.indicator_anim.interpolate_with(|i| i, now);

        let sidebar_width = SIDEBAR_COLLAPSED + (SIDEBAR_EXPANDED - SIDEBAR_COLLAPSED) * sidebar_p;
        
        let radius = if self.is_maximized {
            0.0
        } else {
            WINDOW_RADIUS
        };
        let win = self.window_size;

        
        let titlebar = row![
            image(self.app_icon.clone()).width(32).height(32),
            text("Catstrolith").size(22).font(semibold()),
            text(self.name.clone())
                .size(16)
                .font(semibold())
                .style(move |_: &Theme| text::Style {
                    color: Some(Color::from_rgba8(0x73, 0x73, 0x73, content_p)),
                }),
            mouse_area(container(text("")).width(Fill).height(Fill))
                .on_press(Message::WindowAction(WindowAction::Drag)),
            button(svg(self.minimize_icon.clone()).width(16).height(16))
                .width(44)
                .height(36)
                .on_press(Message::WindowAction(WindowAction::Minimize))
                .style(styles::titlebar_button),
            button(svg(self.maximize_icon.clone()).width(16).height(16))
                .width(44)
                .height(36)
                .on_press(Message::WindowAction(WindowAction::ToggleMaximize))
                .style(styles::titlebar_button),
            button(svg(self.close_icon.clone()).width(16).height(16))
                .width(44)
                .height(36)
                .on_press(Message::WindowAction(WindowAction::Close))
                .style(styles::close_button),
        ]
        .spacing(8)
        .align_y(Center);

        
        let icon_size = 34.0;
        let play_icon: Element<'_, Message> = image(self.play_icon.clone())
            .width(icon_size)
            .height(icon_size)
            .into();
        let appearance_icon: Element<'_, Message> = image(self.appearance_icon.clone())
            .width(icon_size)
            .height(icon_size)
            .into();
        let explore_icon: Element<'_, Message> = image(self.explore_icon.clone())
            .width(icon_size)
            .height(icon_size)
            .into();
        
        let gear_icon: Element<'_, Message> = container(
            image(self.settings_icon.clone())
                .width(22)
                .height(22)
                .rotation(Rotation::Floating(Radians(gear_angle))),
        )
        .padding(Padding::new(0.0).top(6.0))
        .into();

        let nav = column![
            self.nav_button("Play", play_icon, sidebar_p),
            self.nav_button("Appearance", appearance_icon, sidebar_p),
            self.nav_button("Explore mods", explore_icon, sidebar_p),
            mouse_area(self.nav_button("Configuration", gear_icon, sidebar_p))
                .on_enter(Message::ConfigHover(true))
                .on_exit(Message::ConfigHover(false)),
        ]
        .spacing(NAV_SPACING)
        .width(Fill)
        .align_x(Center);

        
        let chevron = button(
            svg(self.forward_icon.clone())
                .width(16)
                .height(16)
                .rotation(Rotation::Floating(Radians(PI * sidebar_p))),
        )
        .width(Fill)
        .height(36)
        .on_press(Message::ToggleSidebar)
        .style(styles::titlebar_button);

        let account_label = self
            .active_account
            .and_then(|i| self.accounts.get(i))
            .map(|a| a.name.as_str())
            .unwrap_or("Log in");
        let avatar: Element<'_, Message> = if let Some(head) = self.player_head.clone() {
            container(
                image(head)
                    .opacity(self.avatar_anim.interpolate(0.0, 1.0, now))
                    .width(34)
                    .height(34)
                    .content_fit(ContentFit::Contain)
                    .filter_method(image::FilterMethod::Nearest),
            )
            .width(34)
            .height(34)
            .clip(true)
            .into()
        } else {
            let mark = self
                .active_account
                .and_then(|i| self.accounts.get(i))
                .map(|a| a.name.chars().next().unwrap_or('?').to_string())
                .unwrap_or_else(|| "?".to_string());
            container(text(mark).size(17).font(semibold()))
                .width(34)
                .height(34)
                .align_x(Center)
                .align_y(Center)
                .style(|_| container::Style {
                    background: Some(iced::Background::Color(iced::Color::BLACK)),
                    ..Default::default()
                })
                .into()
        };
        let account_content: Element<'_, Message> = if sidebar_p < 0.5 {
            container(avatar)
                .width(Fill)
                .height(42)
                .align_x(Center)
                .align_y(Center)
                .into()
        } else {
            row![
                container(avatar)
                    .width(34)
                    .height(34)
                    .align_x(Center)
                    .align_y(Center),
                text(account_label).size(14)
            ]
            .spacing(10)
            .align_y(Center)
            .into()
        };
        let account_button = button(account_content)
            .width(Fill)
            .height(42)
            .on_press(Message::ToggleAccounts)
            .style(styles::sidebar);
        let sidebar = column![
            nav,
            container(account_button)
                .width(Fill)
                .padding(Padding::new(0.0).top(10.0)),
            container(chevron).width(Fill).height(Fill).align_y(Bottom),
        ];

        let account_popup: Element<'_, Message> =
            if let Some((_, p)) = self.account_presence.visible(now) {
                let mut accounts =
                    column![text("Accounts").size(16).font(semibold()).style(faded(p))].spacing(8);
                for (i, account) in self.accounts.iter().enumerate() {
                    accounts = accounts.push(
                        button(text(format!("{}  ·  {}", account.name, account.kind)))
                            .width(Fill)
                            .on_press(Message::SelectAccount(i))
                            .style(styles::faded_button(styles::sidebar, p)),
                    );
                }
                let allow_offline = self.can_add_offline_account();
                let offline_input = if allow_offline {
                    text_input("Offline player name", &self.account_name)
                        .on_input(Message::AccountNameChanged)
                        .padding(9)
                        .style(styles::input)
                } else {
                    text_input("Offline player name", &self.account_name)
                        .padding(9)
                        .style(styles::input)
                };
                accounts = accounts.push(offline_input);
                accounts = accounts.push(
                    button(text("Add offline account").font(quicksand()))
                        .on_press_maybe(allow_offline.then_some(Message::AddOfflineAccount))
                        .style(styles::faded_button(styles::primary_button, p)),
                );
                if !allow_offline {
                    accounts = accounts.push(
                        text("Sign in with Microsoft first to add offline accounts.")
                            .size(11)
                            .style(faded(p * 0.65)),
                    );
                }
                accounts = accounts.push(
                    button(text("Sign in with Microsoft").font(quicksand()))
                        .on_press(Message::MicrosoftSignIn)
                        .style(styles::faded_button(styles::primary_button, p)),
                );
                if let Some(code) = &self.device_prompt {
                    accounts = accounts.push(text(format!(
                        "Visit microsoft.com/devicelogin and enter {code}"
                    )));
                }
                if !self.status.is_empty() {
                    accounts = accounts.push(text(&self.status).size(13));
                }
                opaque(
                    container(accounts)
                        .width(280)
                        .padding(12)
                        .style(styles::faded_container(styles::popup, p)),
                )
            } else {
                container(text("")).into()
            };

        let stretch = (tab_index(&self.name) as f32 - indicator_pos)
            .abs()
            .min(1.0)
            * 18.0;
        let indicator_y = indicator_pos * (NAV_BUTTON_HEIGHT + NAV_SPACING) + 10.0 - stretch / 2.0;
        let indicator = container(container(text("")).width(3).height(24.0 + stretch).style(
            move |_: &Theme| container::Style {
                background: Some(accent_color.into()),
                border: iced::border::rounded(2),
                ..container::Style::default()
            },
        ))
        .padding(Padding::new(0.0).top(indicator_y))
        .width(6)
        .height(Fill);
        let sidebar_panel = container(row![indicator, container(sidebar).width(Fill)])
            .width(sidebar_width)
            .height(Fill)
            .padding(Padding {
                top: 10.0,
                right: 10.0,
                bottom: 10.0,
                left: 4.0,
            })
            .style(styles::glass_sidebar(radius));

        let (title, hint) = match self.name.as_str() {
            "Appearance" => ("Appearance", "Customize how you look! Change your skin and username from the app"),
            "Explore mods" => (
                "Explore mods",
                "Find compatible Minecraft mods from Modrinth and CurseForge.",
            ),
            "Configuration" => ("Configuration", "Launcher settings will live here."),
            _ => ("Play", "Your instances will show up here."),
        };
        let mut quick_menu_popup: Option<(Element<'_, Message>, f32)> = None;
        let page: Element<'_, Message> = if self.name == "Play" {
            let quick_instances = self
                .recent_instances
                .iter()
                .filter_map(|name| {
                    self.instances
                        .iter()
                        .position(|instance| instance.name.eq_ignore_ascii_case(name))
                })
                .take(3)
                .collect::<Vec<_>>();
            let mut quick_cards = row![].spacing(10).width(Fill);
            for (quick_slot, &index) in quick_instances.iter().enumerate() {
                let instance = &self.instances[index];
                let menu_p = self
                    .menu_presence
                    .visible(now)
                    .filter(|(target, _)| **target == (index, true))
                    .map(|(_, p)| p);
                let quick_menu_open = menu_p.is_some();
                let menu_p = menu_p.unwrap_or(0.0);
                let quick_menu: Element<'_, Message> = if quick_menu_open {
                    container(
                        column![
                            button(text("Change Icon"))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::ChooseInstanceIcon(index))
                                .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                            button(text("Change Name"))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::ChangeInstanceName(index))
                                .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                            button(text("Open Instance Folder").size(14))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::OpenInstanceFolder(index))
                                .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                            button(text("Delete Instance"))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::AskDeleteInstance(index))
                                .style(styles::faded_button(styles::instance_menu_delete, menu_p)),
                        ]
                        .spacing(3),
                    )
                    .width(186)
                    .padding(5)
                    .style(styles::faded_container(styles::popup, menu_p))
                    .into()
                } else {
                    container(text("")).into()
                };
                if quick_menu_open {
                    let content_left = 24.0 + 20.0 * (1.0 - content_p);
                    let content_width = (win.width - sidebar_width - content_left - 24.0).max(0.0);
                    let card_width = (content_width
                        - 10.0 * quick_instances.len().saturating_sub(1) as f32)
                        / quick_instances.len().max(1) as f32;
                    let card_right =
                        content_left + quick_slot as f32 * (card_width + 10.0) + card_width;
                    let right_padding = (win.width - card_right + 47.0).max(0.0);
                    quick_menu_popup = Some((opaque(quick_menu), right_padding));
                }
                let quick_key = format!("quick:{}", instance.name);
                let quick_hover = self
                    .cards
                    .get(&quick_key.to_lowercase())
                    .map_or(0.0, |a| a.hover.interpolate(0.0, 1.0, now));
                let tile = container(
                    container(
                        row![
                            image(self.icon_for(instance)).width(42.5).height(42.5),
                            column![
                                text(&instance.name).size(17.5).font(semibold()),
                                text(format!("{} - {}", instance.loader, instance.version))
                                    .size(13.75),
                            ]
                            .spacing(3),
                            iced::widget::Space::new().width(Fill),
                            button(
                                svg(self.instance_menu_icon.clone())
                                    .width(22.5)
                                    .height(22.5)
                            )
                            .width(38)
                            .height(40)
                            .on_press(Message::ToggleInstanceMenu(index, true))
                            .style(styles::titlebar_button),
                            button(image(self.play_icon.clone()).width(20).height(20))
                                .width(40)
                                .height(40)
                                .on_press(Message::LaunchInstance(index))
                                .style(styles::library_launch_button),
                        ]
                        .spacing(9)
                        .align_y(Center),
                    )
                    .height(70)
                    .align_y(Center),
                )
                .width(Fill)
                .height(76.3)
                .padding(Padding {
                    top: 3.15,
                    right: 12.6,
                    bottom: 3.15,
                    left: 12.6,
                })
                .style(styles::quick_play_tile(quick_hover));
                quick_cards = quick_cards.push(
                    mouse_area(tile)
                        .on_enter(Message::CardHover(quick_key.clone(), true))
                        .on_exit(Message::CardHover(quick_key, false)),
                );
            }
            let quick_section: Element<'_, Message> = if quick_instances.is_empty() {
                text("Launch an instance to see it here.")
                    .size(13)
                    .style(faded(0.65))
                    .into()
            } else {
                quick_cards.into()
            };

            let grid_width = (win.width - sidebar_width - 48.0).max(160.0);
            let columns = ((grid_width + 10.0) / 190.0).floor().max(1.0) as usize;
            let tile_size =
                (grid_width - 10.0 * (columns.saturating_sub(1) as f32)) / columns as f32;
            let mut library_rows = column![].spacing(10);
            let mut card_row = row![].spacing(10).width(Fill);
            let mut row_count = 0;
            for (index, instance) in self.instances.iter().enumerate() {
                let menu = self
                    .menu_presence
                    .visible(now)
                    .filter(|(target, _)| **target == (index, false))
                    .map(|(_, p)| p);
                let menu_p = menu.unwrap_or(0.0);
                let anim = self.cards.get(&instance.name.to_lowercase());
                let hover = anim.map_or(0.0, |a| a.hover.interpolate(0.0, 1.0, now));
                let enter = ((content_p - 0.08 * index.min(5) as f32) / 0.6).clamp(0.0, 1.0);
                let card_p = enter * anim.map_or(1.0, |a| a.presence.interpolate(0.0, 1.0, now));
                let instance_menu: Element<'_, Message> = if menu.is_some() {
                    container(
                        column![
                            button(text("Change Icon"))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::ChooseInstanceIcon(index))
                                .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                            button(text("Change Name"))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::ChangeInstanceName(index))
                                .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                            button(text("Open Instance Folder").size(14))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::OpenInstanceFolder(index))
                                .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                            button(text("Delete Instance"))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::AskDeleteInstance(index))
                                .style(styles::faded_button(styles::instance_menu_delete, menu_p)),
                        ]
                        .spacing(3),
                    )
                    .width(186)
                    .padding(5)
                    .style(styles::faded_container(styles::popup, menu_p))
                    .into()
                } else {
                    container(text("")).into()
                };
                let menu_overlay: Element<'_, Message> = if menu.is_some() {
                    container(opaque(instance_menu))
                        .padding(
                            Padding::new(0.0)
                                .top(tile_size + 2.0 - 10.0 * (1.0 - menu_p))
                                .right(7.0),
                        )
                        .width(Fill)
                        .height(Fill)
                        .align_x(Right)
                        .align_y(Top)
                        .into()
                } else {
                    container(text("")).width(Fill).height(Fill).into()
                };
                let card = container(stack![
                    column![
                        image(self.icon_for(instance))
                            .width(Fill)
                            .height(tile_size)
                            .content_fit(ContentFit::Cover)
                            .opacity(card_p * (0.9 + 0.1 * hover)),
                        container(stack![
                            column![
                                row![
                                    column![
                                        text(&instance.name)
                                            .size(15)
                                            .font(semibold())
                                            .style(faded(card_p)),
                                        text(format!("{} {}", instance.loader, instance.version))
                                            .size(12)
                                            .style(faded(card_p)),
                                    ]
                                    .spacing(3),
                                    iced::widget::Space::new().width(Fill),
                                    button(
                                        svg(self.instance_menu_icon.clone())
                                            .width(18)
                                            .height(18)
                                            .opacity(card_p)
                                    )
                                    .width(30)
                                    .height(30)
                                    .on_press(Message::ToggleInstanceMenu(index, false))
                                    .style(styles::titlebar_button),
                                ]
                                .align_y(Center),
                                iced::widget::Space::new().height(Fill),
                                button(
                                    row![
                                        image(self.play_icon.clone())
                                            .width(18)
                                            .height(18)
                                            .opacity(card_p),
                                        text("Play")
                                            .size(14)
                                            .font(quicksand())
                                            .style(faded(card_p)),
                                    ]
                                    .spacing(8)
                                    .height(Fill)
                                    .align_y(Center),
                                )
                                .width(Fill)
                                .height(36)
                                .padding(Padding::new(0.0).left(10.0).right(10.0))
                                .on_press(Message::LaunchInstance(index))
                                .style(styles::faded_button(styles::library_launch_button, card_p)),
                            ]
                            .spacing(3),
                        ])
                        .padding(10)
                        .width(Fill)
                        .height(Fill),
                    ]
                    .spacing(0),
                    menu_overlay,
                ])
                .width(Fill)
                .height(tile_size + 108.0)
                .clip(true)
                .style(styles::library_card_animated(card_p, hover));
                let name = instance.name.clone();
                let card = mouse_area(
                    container(card).padding(
                        Padding::new(0.0)
                            .top(14.0 * (1.0 - card_p) + 4.0 * (1.0 - hover))
                            .bottom(4.0 * hover),
                    ),
                )
                .on_enter(Message::CardHover(name.clone(), true))
                .on_exit(Message::CardHover(name, false));
                card_row = card_row.push(card);
                row_count += 1;
                if row_count == columns {
                    library_rows = library_rows.push(card_row);
                    card_row = row![].spacing(10).width(Fill);
                    row_count = 0;
                }
            }
            if row_count > 0 {
                for _ in row_count..columns {
                    card_row = card_row.push(iced::widget::Space::new().width(Fill));
                }
                library_rows = library_rows.push(card_row);
            }
            if self.instances.is_empty() {
                library_rows = library_rows.push(
                    container(
                        column![
                            image(self.instance_icon.clone())
                                .width(56)
                                .height(56)
                                .opacity(content_p),
                            text("No instances yet")
                                .size(16)
                                .font(semibold())
                                .style(faded(content_p)),
                            text("Create one to start playing.")
                                .size(13)
                                .style(faded(content_p * 0.65)),
                        ]
                        .spacing(8)
                        .align_x(Center),
                    )
                    .width(Fill)
                    .padding(32)
                    .align_x(Center)
                    .style(styles::library_card_animated(content_p, 0.0)),
                );
            }
            scrollable(
                column![
                    container({
                        let mut library = column![
                            text("Quick play").size(19).font(semibold()),
                            quick_section,
                            row![
                                text("Library").size(19).font(semibold()),
                                iced::widget::Space::new().width(Fill),
                                button(text(if self.importing {
                                    "Importing…"
                                } else {
                                    "Import Instance"
                                }).font(quicksand()))
                                    .on_press_maybe(
                                        (!self.importing).then_some(Message::ChooseImportPack)
                                    )
                                    .padding([9, 16])
                                    .style(styles::secondary_button),
                                button(text("+ Create Instance").font(quicksand()))
                                    .on_press(Message::OpenCreateInstance)
                                    .style(styles::primary_button),
                            ]
                            .align_y(Center)
                            .spacing(8),
                        ];
                        if !self.import_status.is_empty() {
                            library = library
                                .push(text(&self.import_status).size(12).style(faded(0.8)));
                        }
                        library.push(library_rows).spacing(12).width(Fill)
                    })
                    .width(Fill)
                    .padding(24),
                ]
                .spacing(0)
                .width(Fill),
            )
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::hidden(),
            ))
            .height(Fill)
            .into()
        } else if self.name == "Explore mods" {
            let instance_names = self
                .instances
                .iter()
                .map(|instance| instance.name.clone())
                .collect::<Vec<_>>();
            let selected_instance = self
                .mod_target_instance
                .as_deref()
                .and_then(|name| self.instances.iter().find(|instance| instance.name == name));
            let can_install =
                selected_instance.is_some_and(|instance| instance.loader != "Vanilla");
            let dependency_section: Option<Element<'_, Message>> =
                if !self.mod_dependency_suggestions.is_empty() {
                    let mut dependencies =
                        column![text("Required dependencies").size(18).font(semibold()),]
                            .spacing(10);
                    for dependency in &self.mod_dependency_suggestions {
                        let dependency_key = format!("{:?}:{}", dependency.source, dependency.id);
                        let icon = self
                            .mod_icon_cache
                            .get(&dependency_key)
                            .cloned()
                            .unwrap_or_else(|| self.instance_icon.clone());
                        dependencies = dependencies.push(
                            container(
                                row![
                                    image(icon)
                                        .width(40)
                                        .height(40)
                                        .content_fit(ContentFit::Contain),
                                    column![
                                        text(&dependency.title).size(15).font(semibold()),
                                        text(format!(
                                            "{} · required by an installed mod",
                                            dependency.source.label()
                                        ))
                                        .size(12)
                                        .style(faded(0.68)),
                                    ]
                                    .spacing(4)
                                    .width(Fill),
                                    button(text("View mod"))
                                        .on_press(Message::OpenModPage(dependency.page_url.clone()))
                                        .style(styles::secondary_button),
                                    button(text("Add dependency").font(quicksand()))
                                        .on_press_maybe(
                                            (can_install && self.mod_installing.is_none())
                                                .then(|| Message::InstallMod(dependency.clone())),
                                        )
                                        .style(styles::primary_button),
                                ]
                                .spacing(10)
                                .align_y(Center),
                            )
                            .width(Fill)
                            .padding(10)
                            .style(styles::library_card),
                        );
                    }
                    Some(container(dependencies).width(Fill).into())
                } else {
                    None
                };
            let mut results = column![].spacing(10);
            let results_p: f32 = self.results_anim.interpolate(0.0, 1.0, now);
            let shown = self
                .mod_search_results
                .iter()
                .filter(|_| !self.mod_search_loading);
            for (i, project) in shown.enumerate() {
                let p = ((results_p - 0.08 * i.min(5) as f32) / 0.6).clamp(0.0, 1.0);
                let install_key = format!("{:?}:{}", project.source, project.id);
                let icon = self
                    .mod_icon_cache
                    .get(&install_key)
                    .cloned()
                    .unwrap_or_else(|| self.instance_icon.clone());
                let install_label = if self.mod_installing.as_deref() == Some(&install_key) {
                    "Adding…"
                } else {
                    "Add to instance"
                };
                results = results.push(
                    container(
                        row![
                            image(icon)
                                .width(48)
                                .height(48)
                                .content_fit(ContentFit::Contain)
                                .opacity(p),
                            column![
                                row![
                                    text(&project.title)
                                        .size(17)
                                        .font(semibold())
                                        .style(faded(p)),
                                    text(project.source.label()).size(12).style(faded(p * 0.68)),
                                ]
                                .spacing(10)
                                .align_y(Center),
                                text(format!(
                                    "by {} · {} downloads",
                                    project.author, project.downloads
                                ))
                                .size(12)
                                .style(faded(p * 0.65)),
                                text(&project.description).size(13).style(faded(p * 0.8)),
                            ]
                            .spacing(5)
                            .width(Fill),
                            row![
                                button(text("View mod"))
                                    .on_press(Message::OpenModPage(project.page_url.clone()))
                                    .style(styles::faded_button(styles::secondary_button, p)),
                                button(text(install_label).font(quicksand()))
                                    .on_press_maybe(
                                        (can_install && self.mod_installing.is_none())
                                            .then(|| Message::InstallMod(project.clone())),
                                    )
                                    .style(styles::faded_button(styles::primary_button, p)),
                            ]
                            .spacing(8),
                        ]
                        .spacing(12)
                        .align_y(Center),
                    )
                    .width(Fill)
                    .padding(
                        Padding::new(12.0)
                            .top(12.0 + 10.0 * (1.0 - p))
                            .bottom(12.0 - 10.0 * (1.0 - p)),
                    )
                    .style(styles::library_card_animated(p, 0.0)),
                );
            }
            if self.mod_search_loading {
                results = results.push(text("Searching Modrinth and CurseForge…").size(13));
                let t = now.duration_since(self.search_started).as_secs_f32();
                for i in 0..3 {
                    let glow = 0.5 + 0.5 * (t * 4.0 - i as f32 * 0.7).sin();
                    results = results.push(
                        container(iced::widget::Space::new())
                            .width(Fill)
                            .height(80)
                            .style(styles::skeleton(glow)),
                    );
                }
            } else if self.mod_search_results.is_empty() {
                results = results.push(text("No mods found. Try another search.").size(13));
            }
            let mut mod_page = column![
                text(title)
                    .size(28)
                    .font(semibold())
                    .style(faded(content_p)),
                text(hint).size(15).style(faded(content_p * 0.6)),
                row![
                    pick_list(
                        instance_names,
                        self.mod_target_instance.clone(),
                        Message::ModTargetInstanceChanged,
                    )
                    .placeholder("Select instance")
                    .padding(9)
                    .style(styles::picker)
                    .menu_style(styles::menu)
                    .width(200),
                    text_input("Search mods", &self.mod_search_query)
                        .on_input(Message::ModSearchQueryChanged)
                        .padding(9)
                        .style(styles::input)
                        .on_submit(Message::SearchMods)
                        .width(Fill),
                    button(text("Search").font(quicksand()))
                        .on_press(Message::SearchMods)
                        .style(styles::primary_button),
                ]
                .spacing(10)
                .align_y(Center),
            ]
            .spacing(12);
            if selected_instance.is_some_and(|instance| instance.loader == "Fabric")
                && !self.fabric_api_installed
            {
                mod_page = mod_page.push(
                    container(
                        row![
                            column![
                                text("Fabric API is not installed")
                                    .size(15)
                                    .font(semibold()),
                                text("Many Fabric mods need this library to run.")
                                    .size(12)
                                    .style(faded(0.7)),
                            ]
                            .spacing(4)
                            .width(Fill),
                            button(text("View mod"))
                                .on_press(Message::OpenModPage(format!(
                                    "https://modrinth.com/mod/{FABRIC_API_PROJECT_ID}"
                                )))
                                .style(styles::secondary_button),
                            button(text("Add Fabric API").font(quicksand()))
                                .on_press_maybe(
                                    self.mod_installing
                                        .is_none()
                                        .then(|| Message::InstallMod(fabric_api_project())),
                                )
                                .style(styles::primary_button),
                        ]
                        .spacing(10)
                        .align_y(Center),
                    )
                    .width(Fill)
                    .padding(12)
                    .style(styles::library_card),
                );
            }
            if selected_instance.is_some_and(|instance| instance.loader == "Vanilla") {
                mod_page = mod_page.push(
                    text("Choose a Fabric, Forge, NeoForge, or Quilt instance to install mods.")
                        .size(13)
                        .style(faded(0.7)),
                );
            }
            if !self.mod_search_error.is_empty() {
                mod_page = mod_page.push(text(&self.mod_search_error).size(12).style(faded(0.75)));
            }
            if !self.mod_install_status.is_empty() {
                mod_page = mod_page.push(text(&self.mod_install_status).size(13));
            }
            if let Some(dependency_section) = dependency_section {
                mod_page = mod_page.push(dependency_section);
            }
            mod_page.push(scrollable(results).height(Fill)).into()
        } else if self.name == "Configuration" {
            let toggle_label = if self.settings.hide_to_tray_on_launch {
                "Yes"
            } else {
                "No"
            };
            let console_label = if self.settings.open_console_on_launch {
                "Yes"
            } else {
                "No"
            };
            let mut settings_page = column![
                text(title).size(28).font(semibold()).style(faded(content_p)),
                text("Choose how Catstrolith launches and looks.")
                    .size(15)
                    .style(faded(content_p * 0.6)),
                container(
                    row![
                        column![
                            text("Hide to tray when an instance opens").size(15).font(semibold()),
                            text("Keep Catstrolith running in the system tray after Minecraft starts.")
                                .size(12)
                                .style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        toggler(self.settings.hide_to_tray_on_launch)
                            .label(toggle_label)
                            .on_toggle(Message::HideToTrayChanged),
                    ]
                    .spacing(16)
                    .align_y(Center),
                )
                .width(Fill)
                .padding(14)
                .style(styles::library_card),
                container(
                    row![
                        column![
                            text("Theme").size(15).font(semibold()),
                            text("Choose an accent color palette.").size(12).style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        pick_list(
                            THEME_PALETTES.as_slice(),
                            Some(self.settings.theme.as_str()),
                            |theme| Message::ThemeChanged(theme.to_string()),
                        )
                        .padding(9)
                        .style(styles::picker)
                        .menu_style(styles::menu)
                        .width(170),
                    ]
                    .spacing(16)
                    .align_y(Center),
                )
                .width(Fill)
                .padding(14)
                .style(styles::library_card),
                container(
                    row![
                        column![
                            text("Allocated RAM").size(15).font(semibold()),
                            text("Maximum memory available to Minecraft, in MB.")
                                .size(12)
                                .style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        text_input("4096", &self.ram_input)
                            .on_input(Message::RamChanged)
                            .padding(9)
                            .style(styles::input)
                            .width(120),
                    ]
                    .spacing(16)
                    .align_y(Center),
                )
                .width(Fill)
                .padding(14)
                .style(styles::library_card),
                container(
                    row![
                        column![
                            text("Install Java if needed").size(15).font(semibold()),
                            text("Download the required Java runtime when a compatible version is missing.")
                                .size(12)
                                .style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        checkbox(self.settings.install_java_if_missing)
                            .on_toggle(Message::InstallJavaChanged),
                    ]
                    .spacing(16)
                    .align_y(Center),
                )
                .width(Fill)
                .padding(14)
                .style(styles::library_card),
                container(
                    row![
                        column![
                            text("Open console on launch").size(15).font(semibold()),
                            text("Show the launcher log window when Catstrolith starts.")
                                .size(12)
                                .style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        checkbox(self.settings.open_console_on_launch)
                            .label(console_label)
                            .on_toggle(Message::OpenConsoleChanged),
                    ]
                    .spacing(16)
                    .align_y(Center),
                )
                .width(Fill)
                .padding(14)
                .style(styles::library_card),
                container(
                    row![
                        column![
                            text("Synchronize settings across instances").size(15).font(semibold()),
                            text("Share the multiplayer server list and game options between Minecraft instances.")
                                .size(12)
                                .style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        checkbox(self.settings.synchronize_servers)
                            .on_toggle(Message::SynchronizeServersChanged),
                    ]
                    .spacing(16)
                    .align_y(Center),
                )
                .width(Fill)
                .padding(14)
                .style(styles::library_card),
            ]
            .spacing(10);
            settings_page = settings_page.push(
                container(
                    row![
                        column![
                            text("Import instances from another launcher").size(15).font(semibold()),
                            text("Find and convert instances from ATLauncher, Prism Launcher, Modrinth App, CurseForge, the official launcher, or custom folders.")
                                .size(12)
                                .style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        button(text(if self.importing {
                            "Importing…"
                        } else {
                            "Choose folder…"
                        }).font(quicksand()))
                            .on_press_maybe((!self.importing).then_some(Message::ChooseImportFolder))
                            .padding([9, 16])
                            .style(styles::primary_button),
                    ]
                    .spacing(16)
                    .align_y(Center),
                )
                .width(Fill)
                .padding(14)
                .style(styles::library_card),
            );
            if !self.import_status.is_empty() {
                settings_page =
                    settings_page.push(text(&self.import_status).size(12).style(faded(0.8)));
            }
            if !self.settings_error.is_empty() {
                settings_page = settings_page.push(text(&self.settings_error).size(12));
            }
            scrollable(settings_page).height(Fill).into()
        } else if self.name == "Appearance" {
            let header = row![
                text("Customize your skin")
                    .size(26)
                    .font(semibold())
                    .style(faded(content_p))
                    .width(Fill),
                button(
                    text(if self.skin_uploading {
                        "Uploading…"
                    } else {
                        "+ Upload a new skin"
                    })
                    .size(13)
                    .font(semibold()),
                )
                .on_press_maybe((!self.skin_uploading).then_some(Message::UploadSkin))
                .padding([9, 16])
                .style(styles::primary_button),
            ]
            .spacing(12)
            .align_y(Center)
            .width(Fill);

            
            let mut skin_grid = column![].spacing(10).width(Fill);
            if self.appearance.skins.is_empty() {
                skin_grid = skin_grid.push(
                    container(
                        column![
                            text("No saved skins yet")
                                .size(15)
                                .font(semibold())
                                .style(faded(0.85)),
                            text("Upload a 64x64 Minecraft skin PNG to see it in 3D here.")
                                .size(13)
                                .style(faded(0.6)),
                        ]
                        .spacing(6),
                    )
                    .width(Fill)
                    .padding(20)
                    .style(styles::library_card),
                );
            } else {
                let mut current_row = row![].spacing(10).width(Fill);
                let mut count = 0;
                for skin in self.appearance.skins.iter().rev() {
                    let is_selected = self
                        .appearance
                        .active_skin_id
                        .as_deref()
                        == Some(skin.id.as_str());
                    let preview = self
                        .skin_previews
                        .get(&skin.id)
                        .cloned()
                        .unwrap_or_else(|| self.skin_preview_big.clone());
                    let tile = button(
                        column![
                            image(preview)
                                .width(Fill)
                                .height(112)
                                .content_fit(ContentFit::Contain),
                            text(&skin.name)
                                .size(12)
                                .wrapping(Wrapping::None)
                                .style(faded(0.85)),
                        ]
                        .spacing(4)
                        .align_x(Center),
                    )
                    .on_press(Message::SelectSkin(skin.id.clone()))
                    .padding(10)
                    .width(Length::FillPortion(1))
                    .style(styles::skin_card(is_selected));
                    current_row = current_row.push(tile);
                    count += 1;
                    if count == 3 {
                        skin_grid = skin_grid.push(current_row);
                        current_row = row![].spacing(10).width(Fill);
                        count = 0;
                    }
                }
                if count > 0 {
                    for _ in count..3 {
                        current_row = current_row.push(Space::new().width(Length::FillPortion(1)));
                    }
                    skin_grid = skin_grid.push(current_row);
                }
            }

            let big_preview_card = container(
                column![
                    mouse_area(
                        image(self.skin_preview_big.clone())
                            .width(300)
                            .height(375)
                            .content_fit(ContentFit::Contain),
                    )
                    .on_press(Message::SkinDragStart),
                    text("Drag to rotate")
                        .size(11)
                        .style(faded(0.45)),
                ]
                .spacing(4)
                .align_x(Center),
            )
            .padding(14)
            .width(330)
            .center_x(330)
            .style(styles::library_card);

            let skin_section = row![
                container(scrollable(skin_grid).height(395))
                    .width(Fill),
                big_preview_card,
            ]
            .spacing(16)
            .align_y(Top)
            .width(Fill);

            let separator = container(Space::new().width(Fill).height(1))
                .width(Fill)
                .style(styles::separator);

            let name_input_widget = if self.name_change_allowed && !self.name_changing {
                text_input("Enter a new username", &self.name_draft)
                    .on_input(Message::NameDraftChanged)
                    .on_submit(Message::SubmitNameChange)
                    .padding(10)
                    .style(styles::input)
                    .width(Fill)
            } else {
                text_input("Username locked (30-day cooldown)", &self.name_draft)
                    .padding(10)
                    .style(styles::input)
                    .width(Fill)
            };

            let centered_name_row = row![
                Space::new().width(Length::FillPortion(1)),
                container(name_input_widget).width(Length::FillPortion(78)),
                Space::new().width(Length::FillPortion(1)),
            ]
            .width(Fill);

            let cooldown_hint = if !self.name_change_allowed {
                match &self.name_change_unlock_text {
                    Some(date) => format!(
                        "You changed your name recently. You can change it again on {date}."
                    ),
                    None => "You changed your name in the last 30 days.".into(),
                }
            } else if self.active_account.is_some() {
                "Press Enter to apply your new username.".into()
            } else {
                "Sign in to an account to change your username.".into()
            };

            let old_names = self
                .active_account
                .and_then(|i| self.accounts.get(i))
                .map(|acc| {
                    let key = appearance::account_key(acc);
                    self.appearance
                        .name_history
                        .get(&key)
                        .cloned()
                        .unwrap_or_default()
                })
                .unwrap_or_default();

            let mut history_section = column![].spacing(8).width(Fill).align_x(Center);
            if old_names.is_empty() {
                history_section = history_section.push(
                    text("No previous usernames recorded yet.")
                        .size(12)
                        .style(faded(0.5)),
                );
            } else {
                let mut current_row = row![].spacing(8).align_y(Center);
                let mut count = 0;
                for old in old_names.iter().rev() {
                    let btn = button(text(old.clone()).size(13))
                        .on_press_maybe(
                            self.name_change_allowed
                                .then(|| Message::UseOldName(old.clone())),
                        )
                        .padding([7, 14])
                        .style(styles::secondary_button);
                    current_row = current_row.push(btn);
                    count += 1;
                    if count == 4 {
                        history_section = history_section.push(current_row);
                        current_row = row![].spacing(8).align_y(Center);
                        count = 0;
                    }
                }
                if count > 0 {
                    history_section = history_section.push(current_row);
                }
            }

            let mut page_col = column![
                header,
                skin_section,
                Space::new().height(4),
                separator,
                Space::new().height(4),
                text("Change your name")
                    .size(26)
                    .font(semibold())
                    .style(faded(content_p)),
                centered_name_row,
                container(text(cooldown_hint).size(12).style(faded(0.55)))
                    .width(Fill)
                    .center_x(Fill),
                container(
                    text("Or use any of your old ones!")
                        .size(15)
                        .font(semibold())
                        .style(faded(0.85)),
                )
                .width(Fill)
                .center_x(Fill),
                history_section,
            ]
            .spacing(12)
            .width(Fill);

            if !self.appearance_error.is_empty() {
                page_col = page_col.push(
                    container(
                        text(&self.appearance_error)
                            .size(12)
                            .style(|_: &Theme| text::Style {
                                color: Some(Color::from_rgba8(255, 110, 115, 1.0)),
                            }),
                    )
                    .width(Fill)
                    .center_x(Fill),
                );
            } else if !self.appearance_status.is_empty() {
                page_col = page_col.push(
                    container(text(&self.appearance_status).size(12).style(faded(0.75)))
                        .width(Fill)
                        .center_x(Fill),
                );
            }

            scrollable(page_col).height(Fill).into()
        } else {
            column![
                text(title)
                    .size(28)
                    .font(semibold())
                    .style(faded(content_p)),
                text(hint).size(15).style(faded(content_p * 0.6))
            ]
            .spacing(6)
            .into()
        };

        let content_padding = if self.name == "Play" {
            Padding::new(0.0)
        } else {
            Padding::new(24.0).left(24.0 + 20.0 * (1.0 - content_p))
        };
        let content = container(page)
            .width(Fill)
            .height(Fill)
            .padding(content_padding)
            .align_x(Left)
            .align_y(Top);

        let titlebar_panel = container(titlebar)
            .width(Fill)
            .height(TITLEBAR_HEIGHT)
            .padding([0, 12])
            .style(styles::glass_titlebar(radius));

        let root = mouse_area(
            container(column![
                titlebar_panel,
                row![content, sidebar_panel,].height(Fill),
            ])
            .width(Fill)
            .height(Fill)
            .style(|_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba8(17, 19, 24, 1.0))),
                ..container::Style::default()
            }),
        )
        .on_press(Message::DismissPopups);

        
        let outline = container(text(""))
            .width(Fill)
            .height(Fill)
            .style(styles::window_outline(radius));

        
        let texture = image(self.texture.clone())
            .width(Fill)
            .height(Fill)
            .content_fit(ContentFit::Cover)
            .opacity(TEXTURE_OPACITY)
            .border_radius(radius);

        
        
        let account_overlay = container(account_popup)
            .padding({
                let p = self.account_presence.anim.interpolate(0.0, 1.0, now);
                Padding::new(0.0)
                    .right(sidebar_width + 12.0 - 12.0 * (1.0 - p))
                    .top(64.0 - 10.0 * (1.0 - p))
            })
            .width(Fill)
            .height(Fill)
            .align_x(Right)
            .align_y(Top);
        let quick_menu_overlay: Element<'_, Message> =
            if let Some((popup, right_padding)) = quick_menu_popup {
                let top = TITLEBAR_HEIGHT
                    + 24.0
                    + 28.0 * 1.2
                    + 12.0
                    + 15.0 * 1.2
                    + 12.0
                    + 19.0 * 1.2
                    + 12.0
                    + 48.0;
                container(popup)
                    .padding(Padding::new(0.0).top(top).right(right_padding))
                    .width(Fill)
                    .height(Fill)
                    .align_x(Right)
                    .align_y(Top)
                    .into()
            } else {
                container(text("")).width(Fill).height(Fill).into()
            };
        let create_overlay: Element<'_, Message> = if let Some((_, p)) =
            self.create_presence.visible(now)
        {
            let version_options = std::iter::once("latest".to_string())
                .chain(self.versions.iter().cloned())
                .collect::<Vec<_>>();
            let loader_options = ["Vanilla", "Forge", "Fabric", "NeoForge", "Quilt"]
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            let loader_version_options = self.available_loader_versions.clone();
            let minecraft_version_label = self
                .selected_draft_minecraft_version()
                .unwrap_or_else(|| "latest".into());
            let valid = !self.draft_instance_name.trim().is_empty()
                && self.draft_instance_version.is_some()
                && (self.draft_loader == "Vanilla"
                    || (!self.loader_versions_loading
                        && self.loader_versions_error.is_none()
                        && !self.available_loader_versions.is_empty()
                        && self.draft_loader_version.is_some()));
            let loader_version_picker: Element<'_, Message> = if self.draft_loader == "Vanilla" {
                text("Not used").width(Fill).into()
            } else if self.loader_versions_loading {
                text("Loading versions…").width(Fill).into()
            } else if let Some(error) = &self.loader_versions_error {
                text(error).width(Fill).into()
            } else if self.available_loader_versions.is_empty() {
                text(format!(
                    "This loader has no versions for {minecraft_version_label}"
                ))
                .width(Fill)
                .into()
            } else {
                pick_list(
                    loader_version_options,
                    self.draft_loader_version.clone(),
                    Message::DraftLoaderVersionChanged,
                )
                .placeholder("latest")
                .padding(9)
                .style(styles::picker)
                .menu_style(styles::menu)
                .width(Fill)
                .into()
            };
            let modal = container(
                column![
                    text("Create Instance").size(23).font(semibold()),
                    column![
                        text("Instance name").size(13),
                        text_input("Cat shenanigans", &self.draft_instance_name)
                            .on_input(Message::DraftInstanceNameChanged)
                            .padding(9)
                            .style(styles::input)
                            .width(Fill),
                    ]
                    .spacing(6),
                    column![
                        text("Instance version").size(13),
                        pick_list(
                            version_options,
                            self.draft_instance_version.clone(),
                            Message::DraftVersionChanged,
                        )
                        .placeholder("latest")
                        .padding(9)
                        .style(styles::picker)
                        .menu_style(styles::menu)
                        .width(Fill),
                    ]
                    .spacing(6),
                    column![
                        text("Instance loader").size(13),
                        row![
                            pick_list(
                                loader_options,
                                Some(self.draft_loader.clone()),
                                Message::DraftLoaderChanged,
                            )
                            .padding(9)
                            .style(styles::picker)
                            .menu_style(styles::menu)
                            .width(Fill),
                            loader_version_picker,
                        ]
                        .spacing(10),
                    ]
                    .spacing(6),
                    if self.create_error.is_empty() {
                        text("")
                    } else {
                        text(&self.create_error).size(12)
                    },
                    row![
                        iced::widget::Space::new().width(Fill),
                        button(text("Cancel"))
                            .on_press(Message::CancelCreateInstance)
                            .style(styles::faded_button(styles::secondary_button, p)),
                        button(text("Create").font(quicksand()))
                            .on_press_maybe(valid.then_some(Message::CreateInstance))
                            .style(styles::faded_button(styles::primary_button, p)),
                    ]
                    .spacing(10),
                ]
                .spacing(18)
                .width(Fill),
            )
            .width(480)
            .padding(24)
            .style(styles::faded_container(styles::popup, p));
            opaque(
                container(column![modal])
                    .width(Fill)
                    .height(Fill)
                    .padding(Padding::new(0.0).top(48.0 * (1.0 - p)))
                    .align_x(Center)
                    .align_y(Center)
                    .style(styles::backdrop(p)),
            )
        } else {
            container(text("")).into()
        };
        let rename_overlay: Element<'_, Message> =
            if let Some((_, p)) = self.rename_presence.visible(now) {
                let valid = valid_instance_name(self.rename_draft.trim());
                let dialog = container(
                    column![
                        text("Change Name").size(22).font(semibold()),
                        text_input("Instance name", &self.rename_draft)
                            .on_input(Message::RenameInstanceDraftChanged)
                            .padding(9)
                            .style(styles::input)
                            .width(Fill),
                        if self.rename_error.is_empty() {
                            text("")
                        } else {
                            text(&self.rename_error).size(12)
                        },
                        row![
                            iced::widget::Space::new().width(Fill),
                            button(text("Cancel"))
                                .on_press(Message::CancelRenameInstance)
                                .style(styles::faded_button(styles::secondary_button, p)),
                            button(text("Save").font(quicksand()))
                                .on_press_maybe(valid.then_some(Message::SaveInstanceName))
                                .style(styles::faded_button(styles::primary_button, p)),
                        ]
                        .spacing(10),
                    ]
                    .spacing(14)
                    .width(Fill),
                )
                .width(420)
                .padding(22)
                .style(styles::faded_container(styles::popup, p));
                opaque(
                    container(dialog)
                        .width(Fill)
                        .height(Fill)
                        .padding(Padding::new(0.0).top(48.0 * (1.0 - p)))
                        .align_x(Center)
                        .align_y(Center)
                        .style(styles::backdrop(p)),
                )
            } else {
                container(text("")).into()
            };
        let delete_overlay: Element<'_, Message> = if let Some((instance_name, p)) =
            self.delete_presence.visible(now)
        {
            let dialog = container(
                column![
                    text("Delete Instance?").size(22).font(semibold()),
                    text(format!(
                        "Delete {instance_name} and its files, including worlds, mods, and settings?"
                    ))
                    .size(14),
                    row![
                        iced::widget::Space::new().width(Fill),
                        button(text("Cancel"))
                            .on_press(Message::CancelDeleteInstance)
                            .style(styles::faded_button(styles::secondary_button, p)),
                        button(text("Delete Instance"))
                            .on_press(Message::ConfirmDeleteInstance)
                            .style(styles::faded_button(styles::instance_menu_delete, p)),
                    ]
                    .spacing(10),
                ]
                .spacing(16)
                .width(Fill),
            )
            .width(460)
            .padding(22)
            .style(styles::faded_container(styles::popup, p));
            opaque(
                container(dialog)
                    .width(Fill)
                    .height(Fill)
                    .padding(Padding::new(0.0).top(48.0 * (1.0 - p)))
                    .align_x(Center)
                    .align_y(Center)
                    .style(styles::backdrop(p)),
            )
        } else {
            container(text("")).into()
        };
        let disclaimer_overlay: Element<'_, Message> = container(
            text("NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT")
                .font(iced::Font::MONOSPACE)
                .size(9)
                .style(|_: &Theme| text::Style {
                    color: Some(Color::from_rgba(1.0, 1.0, 1.0, 0.55)),
                }),
        )
        .width(Fill)
        .height(Fill)
        .align_x(Left)
        .align_y(Bottom)
        .padding(Padding {
            top: 0.0,
            right: 8.0,
            bottom: 6.0,
            left: 10.0,
        })
        .into();
        stack![
            root,
            texture,
            outline,
            account_overlay,
            quick_menu_overlay,
            create_overlay,
            rename_overlay,
            delete_overlay,
            disclaimer_overlay
        ]
        .width(Fill)
        .height(Fill)
        .into()
    }
}


fn minecraft_exit_events() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(1, async |mut output| {
        use iced::futures::SinkExt;
        loop {
            futures_timer::Delay::new(Duration::from_millis(250)).await;
            if MINECRAFT_EXITED.swap(false, Ordering::SeqCst)
                && output.send(Message::MinecraftExited).await.is_err()
            {
                return;
            }
        }
    })
}

fn animation_ticks() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(1, async |mut output| {
        use iced::futures::SinkExt;
        loop {
            futures_timer::Delay::new(Duration::from_millis(16)).await;
            let _ = output.send(Message::Tick(Instant::now())).await;
        }
    })
}

fn startup_versions() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(1, async |mut output| {
        use iced::futures::SinkExt;
        let _ = output.send(Message::RefreshVersions).await;
        let _ = output.send(Message::LoadActiveAvatar).await;
        std::future::pending::<()>().await;
    })
}

#[cfg(windows)]
fn tray_events() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(4, async |mut output| {
        use iced::futures::SinkExt;
        use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

        loop {
            if let Ok(event) = TrayIconEvent::receiver().try_recv() {
                let restore = matches!(
                    event,
                    TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } | TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                );
                if restore && output.send(Message::TrayShow).await.is_err() {
                    return;
                }
            }
            while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                if output.send(Message::TrayMenuEvent(event.id)).await.is_err() {
                    return;
                }
            }
            futures_timer::Delay::new(Duration::from_millis(180)).await;
        }
    })
}

impl App {
    fn can_add_offline_account(&self) -> bool {
        cfg!(debug_assertions) || self.accounts.iter().any(|a| a.kind == "Microsoft")
    }

    fn rebuild_big_skin_preview(&mut self) {
        self.skin_preview_big = appearance::render_skin_3d(
            &self.active_skin_texture,
            340,
            420,
            self.skin_yaw,
            self.skin_pitch,
        );
    }

    fn register_saved_skin(
        &mut self,
        skin: appearance::SavedSkin,
        bytes: &[u8],
        make_active: bool,
    ) {
        let slim_override = Some(skin.variant == "slim");
        if let Some(tex) = appearance::SkinTexture::from_png_bytes(bytes, slim_override) {
            let preview = appearance::render_skin_3d(
                &tex,
                108,
                132,
                appearance::DEFAULT_YAW,
                appearance::DEFAULT_PITCH,
            );
            self.skin_previews.insert(skin.id.clone(), preview);
            if make_active {
                self.active_skin_texture = tex;
                self.rebuild_big_skin_preview();
            }
        }
        if make_active {
            self.appearance.active_skin_id = Some(skin.id.clone());
        }
        self.appearance.skins.push(skin);
        appearance::save_appearance(&self.appearance);
    }

    fn upload_skin_if_microsoft(
        &mut self,
        skin: Option<appearance::SavedSkin>,
        bytes: Vec<u8>,
    ) -> Task<Message> {
        let Some(index) = self.active_account else {
            self.appearance_status = "Skin saved locally.".into();
            return Task::none();
        };
        let account = &self.accounts[index];
        let Some(token) = account.token.clone() else {
            self.appearance_status = "Skin applied locally (offline account).".into();
            return Task::none();
        };
        let variant = skin
            .as_ref()
            .map(|s| s.variant.clone())
            .unwrap_or_else(|| "classic".into());
        self.skin_uploading = true;
        self.appearance_status = "Uploading skin to Minecraft…".into();
        Task::perform(
            appearance::upload_skin_to_mojang(token, bytes, variant),
            move |res| {
                Message::SkinUploaded(res.map(|()| (skin, "Skin updated on Minecraft!".into())))
            },
        )
    }

    fn push_name_history(data: &mut appearance::AppearanceData, key: &str, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let list = data.name_history.entry(key.to_string()).or_default();
        if !list.iter().any(|n| n.eq_ignore_ascii_case(trimmed)) {
            list.push(trimmed.to_string());
        }
    }

    fn update_name_cooldown_from_cache(&mut self) {
        let cached = self.active_account.and_then(|i| {
            let acc = self.accounts.get(i)?;
            let key = appearance::account_key(acc);
            let iso = self.appearance.last_name_change.get(&key)?;
            appearance::name_change_days_remaining(iso)
                .map(|_| (false, appearance::format_unlock_date(iso)))
        });
        let (allowed, unlock) = cached.unwrap_or((true, None));
        self.name_change_allowed = allowed;
        self.name_change_unlock_text = unlock;
    }

    fn refresh_appearance_for_active_account(&mut self) -> Task<Message> {
        self.update_name_cooldown_from_cache();
        let Some(index) = self.active_account else {
            return Task::none();
        };
        let Some(account) = self.accounts.get(index) else {
            return Task::none();
        };
        self.name_draft = account.name.clone();
        let Some(token) = account.token.clone() else {
            return Task::none();
        };
        let profile_task = Task::perform(
            appearance::fetch_profile_skin(token.clone()),
            move |res| Message::ProfileSkinLoaded(index, res),
        );
        let name_task = Task::perform(
            appearance::fetch_name_change_status(token),
            move |res| Message::NameChangeStatusLoaded(index, res),
        );
        Task::batch([profile_task, name_task])
    }

    fn theme(&self) -> Theme {
        let mut palette = iced::theme::Palette::DARK;
        palette.primary = self.accent_color();
        Theme::custom(self.settings.theme.clone(), palette)
    }

    fn accent_color(&self) -> Color {
        match self.settings.theme.as_str() {
            "Ocean" => iced::color!(0x4e9bd1),
            "Forest" => iced::color!(0x5eaa78),
            "Rose" => iced::color!(0xd45f83),
            "Sunset" => iced::color!(0xe07b55),
            "Amethyst" => iced::color!(0x8b70d6),
            _ => iced::color!(0x9c68b3),
        }
    }

    fn icon_for(&self, instance: &Instance) -> image::Handle {
        self.instance_icons
            .get(&instance.name.to_lowercase())
            .cloned()
            .unwrap_or_else(|| self.instance_icon.clone())
    }

    fn nav_button<'a>(
        &self,
        label: &'static str,
        icon: Element<'a, Message>,
        sidebar_p: f32,
    ) -> iced::widget::Button<'a, Message> {
        let label_alpha = (sidebar_p - 0.45) / 0.55;

        let content = container(
            row![
                container(icon).width(48).align_x(Center),
                container(
                    text(label)
                        .width(Fill)
                        .align_x(Right)
                        .wrapping(Wrapping::None)
                        .style(faded(label_alpha)),
                )
                .width(Fill)
                .padding(Padding::new(0.0).right(7.5)),
            ]
            .spacing(2)
            .align_y(Center),
        )
        .width(Fill)
        .clip(true);

        button(content)
            .width(Fill)
            .height(NAV_BUTTON_HEIGHT)
            .padding([5, 0])
            .on_press(Message::ChangeTab(label.to_string()))
            .style(styles::nav_item(self.name == label))
    }
}

const CONSOLE_LINE_HEIGHT: f32 = 18.0;
const CONSOLE_OVERSCAN_LINES: usize = 4;

#[derive(Debug, Clone)]
enum ConsoleMessage {
    Refresh,
    Scroll(iced::widget::scrollable::Viewport),
    OpenLogsFolder,
    CopyLog,
    Clear,
    Drag(Option<window::Id>),
    Resize(Option<window::Id>, window::Direction),
    Resized(Size),
    Minimize(Option<window::Id>),
    Close(Option<window::Id>),
}

struct ConsoleApp {
    log_path: PathBuf,
    instance: String,
    contents: String,
    lines: Vec<String>,
    scroll_y: f32,
    viewport_height: f32,
    modified: Option<std::time::SystemTime>,
    minimize_icon: svg::Handle,
    close_icon: svg::Handle,
}

impl ConsoleApp {
    fn update(&mut self, message: ConsoleMessage) -> Task<ConsoleMessage> {
        match message {
            ConsoleMessage::Refresh => {
                if let Ok(metadata) = std::fs::metadata(&self.log_path) {
                    let modified = metadata.modified().ok();
                    if modified != self.modified {
                        if let Ok(contents) = std::fs::read_to_string(&self.log_path) {
                            self.lines = contents.lines().map(str::to_owned).collect();
                            self.contents = contents;
                            self.modified = modified;
                        }
                    }
                }
                Task::none()
            }
            ConsoleMessage::Scroll(viewport) => {
                self.scroll_y = viewport.absolute_offset().y;
                self.viewport_height = viewport.bounds().height;
                Task::none()
            }
            ConsoleMessage::OpenLogsFolder => {
                if let Some(folder) = self.log_path.parent() {
                    let _ = open_path(folder);
                }
                Task::none()
            }
            ConsoleMessage::CopyLog => iced::clipboard::write(self.contents.clone()),
            ConsoleMessage::Clear => {
                if std::fs::write(&self.log_path, "").is_ok() {
                    self.contents.clear();
                    self.lines.clear();
                    self.scroll_y = 0.0;
                    self.modified = std::fs::metadata(&self.log_path)
                        .and_then(|m| m.modified())
                        .ok();
                }
                Task::none()
            }
            ConsoleMessage::Close(Some(id)) => window::close(id),
            ConsoleMessage::Close(None) => window::latest().map(ConsoleMessage::Close),
            ConsoleMessage::Drag(Some(id)) => window::drag(id),
            ConsoleMessage::Drag(None) => window::latest().map(ConsoleMessage::Drag),
            ConsoleMessage::Resize(Some(id), dir) => window::drag_resize(id, dir),
            ConsoleMessage::Resize(None, dir) => {
                window::latest().map(move |id| ConsoleMessage::Resize(id, dir))
            }
            ConsoleMessage::Resized(size) => {
                self.viewport_height = (size.height - TITLEBAR_HEIGHT - 88.0).max(80.0);
                Task::none()
            }
            ConsoleMessage::Minimize(Some(id)) => window::minimize(id, true),
            ConsoleMessage::Minimize(None) => window::latest().map(ConsoleMessage::Minimize),
        }
    }

    fn subscription(&self) -> Subscription<ConsoleMessage> {
        let refresh =
            iced::time::every(Duration::from_millis(300)).map(|_| ConsoleMessage::Refresh);
        let resizes = window::resize_events().map(|(_id, size)| ConsoleMessage::Resized(size));
        Subscription::batch([refresh, resizes])
    }

    fn view(&self) -> Element<'_, ConsoleMessage> {
        let titlebar = container(
            row![
                container(
                    mouse_area(
                        row![
                            text(format!("Catstrolith Console - {}", self.instance))
                                .size(14)
                                .font(semibold()),
                            iced::widget::Space::new().width(Fill),
                        ]
                        .align_y(Center)
                        .spacing(10)
                    )
                    .on_press(ConsoleMessage::Drag(None))
                )
                .width(Fill),
                button(svg(self.minimize_icon.clone()).width(16).height(16))
                    .width(44)
                    .height(36)
                    .on_press(ConsoleMessage::Minimize(None))
                    .style(styles::titlebar_button),
                button(svg(self.close_icon.clone()).width(16).height(16))
                    .width(44)
                    .height(36)
                    .on_press(ConsoleMessage::Close(None))
                    .style(styles::close_button),
            ]
            .align_y(Center)
            .spacing(10),
        )
        .height(TITLEBAR_HEIGHT)
        .padding([0, 16])
        .style(styles::console_titlebar(WINDOW_RADIUS));
        let first = ((self.scroll_y / CONSOLE_LINE_HEIGHT).floor() as usize)
            .saturating_sub(CONSOLE_OVERSCAN_LINES);
        let visible_count = (self.viewport_height / CONSOLE_LINE_HEIGHT).ceil() as usize
            + CONSOLE_OVERSCAN_LINES * 2;
        let end = (first + visible_count).min(self.lines.len());
        let visible_lines: Vec<Element<'_, ConsoleMessage>> = self.lines[first.min(end)..end]
            .iter()
            .map(|line| {
                text(line)
                    .size(13)
                    .font(iced::Font::MONOSPACE)
                    .width(Fill)
                    .height(Length::Fixed(CONSOLE_LINE_HEIGHT))
                    .into()
            })
            .collect::<Vec<_>>();
        let log_content = column![
            Space::new().height(Length::Fixed(first as f32 * CONSOLE_LINE_HEIGHT)),
            column(visible_lines).spacing(0),
            Space::new().height(Length::Fixed(
                (self.lines.len().saturating_sub(end)) as f32 * CONSOLE_LINE_HEIGHT
            )),
        ]
        .spacing(0);
        let toolbar = row![
            button(text("Open Logs Folder"))
                .on_press(ConsoleMessage::OpenLogsFolder)
                .style(styles::console_button),
            button(text("Copy Log"))
                .on_press(ConsoleMessage::CopyLog)
                .style(styles::console_button),
            button(text("Clear"))
                .on_press(ConsoleMessage::Clear)
                .style(styles::console_button),
        ]
        .spacing(8);
        let body = container(
            column![
                toolbar,
                scrollable(log_content)
                    .height(Fill)
                    .on_scroll(ConsoleMessage::Scroll)
            ]
            .spacing(10),
        )
        .padding(16)
        .width(Fill)
        .height(Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(Color::from_rgba(0.035, 0.045, 0.06, 0.96).into()),
            ..Default::default()
        });
        let resize_handle = |w: Length,
                             h: Length,
                             dir: window::Direction,
                             cursor: iced::mouse::Interaction|
         -> Element<'_, ConsoleMessage> {
            mouse_area(Space::new().width(w).height(h))
                .interaction(cursor)
                .on_press(ConsoleMessage::Resize(None, dir))
                .into()
        };
        let edge = Length::Fixed(8.0);
        let panel = container(column![titlebar, body].spacing(0))
            .width(Fill)
            .height(Fill)
            .style(|_theme: &Theme| container::Style {
                background: Some(Color::TRANSPARENT.into()),
                ..Default::default()
            });
        let top_bar = row![
            resize_handle(
                edge,
                edge,
                window::Direction::NorthWest,
                iced::mouse::Interaction::ResizingDiagonallyDown,
            ),
            resize_handle(
                Fill,
                edge,
                window::Direction::North,
                iced::mouse::Interaction::ResizingVertically,
            ),
            resize_handle(
                edge,
                edge,
                window::Direction::NorthEast,
                iced::mouse::Interaction::ResizingDiagonallyUp,
            ),
        ];
        let middle = row![
            resize_handle(
                edge,
                Fill,
                window::Direction::West,
                iced::mouse::Interaction::ResizingHorizontally,
            ),
            panel,
            resize_handle(
                edge,
                Fill,
                window::Direction::East,
                iced::mouse::Interaction::ResizingHorizontally,
            ),
        ]
        .height(Fill);
        let bottom_bar = row![
            resize_handle(
                edge,
                edge,
                window::Direction::SouthWest,
                iced::mouse::Interaction::ResizingDiagonallyUp,
            ),
            resize_handle(
                Fill,
                edge,
                window::Direction::South,
                iced::mouse::Interaction::ResizingVertically,
            ),
            resize_handle(
                edge,
                edge,
                window::Direction::SouthEast,
                iced::mouse::Interaction::ResizingDiagonallyDown,
            ),
        ];
        column![top_bar, middle, bottom_bar]
            .width(Fill)
            .height(Fill)
            .into()
    }
}

fn open_path(path: &Path) -> std::io::Result<std::process::Child> {
    #[cfg(target_os = "windows")]
    let command = hidden_command("explorer.exe").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let command = hidden_command("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let command = hidden_command("xdg-open").arg(path).spawn();
    command
}

fn run_console(log_path: PathBuf, instance: String) -> iced::Result {
    iced::application(
        move || ConsoleApp {
            log_path: log_path.clone(),
            instance: instance.clone(),
            contents: String::new(),
            lines: Vec::new(),
            scroll_y: 0.0,
            viewport_height: 280.0,
            modified: None,
            minimize_icon: svg::Handle::from_memory(MINIMIZE_ICON),
            close_icon: svg::Handle::from_memory(CLOSE_ICON),
        },
        ConsoleApp::update,
        ConsoleApp::view,
    )
    .subscription(ConsoleApp::subscription)
    .title(|state: &ConsoleApp| format!("Catstrolith Console — {}", state.instance))
    .theme(|_state: &ConsoleApp| Theme::Dark)
    .style(|_state, _theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .window(window::Settings {
        size: Size::new(540.0, 360.0),
        min_size: Some(Size::new(420.0, 280.0)),
        position: window::Position::SpecificWith(|window_size, monitor_size| {
            let max_x = (monitor_size.width - window_size.width).max(0.0);
            let max_y = (monitor_size.height - window_size.height).max(0.0);
            iced::Point::new(8.0_f32.min(max_x), 8.0_f32.min(max_y))
        }),
        decorations: false,
        transparent: true,
        blur: true,
        icon: app_icon(),
        ..window::Settings::default()
    })
    .run()
}

static CONSOLE_CHILD: std::sync::Mutex<Option<std::process::Child>> =
    std::sync::Mutex::new(None);

fn stop_console() {
    if let Ok(mut guard) = CONSOLE_CHILD.lock() {
        if let Some(mut child) = guard.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn start_console() {
    if let Ok(mut guard) = CONSOLE_CHILD.lock() {
        if let Some(child) = guard.as_mut() {
            match child.try_wait() {
                Ok(None) => return,
                _ => {
                    guard.take();
                }
            }
        }
    }
    let log_path = console_log_path();
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::create_dir_all(launcher_temp_dir());
    append_console_log("Catstrolith started.");

    if let Ok(executable) = std::env::current_exe() {
        if let Ok(child) = hidden_command(executable)
            .arg("--console")
            .arg(log_path)
            .arg("Catstrolith")
            .spawn()
        {
            if let Ok(mut guard) = CONSOLE_CHILD.lock() {
                *guard = Some(child);
            }
        }
    }
}

#[cfg(windows)]
fn hide_process_console() {
    use windows_sys::Win32::System::Console::{AllocConsole, GetConsoleWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow;






    unsafe {
        if GetConsoleWindow().is_null() && AllocConsole() != 0 {
            let hwnd = GetConsoleWindow();
            if !hwnd.is_null() {
                ShowWindow(hwnd, 0);
            }
        }
    }
}

fn main() -> iced::Result {
    #[cfg(windows)]
    hide_process_console();
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--console")) {
        let log = args
            .next()
            .map(PathBuf::from)
            .unwrap_or_else(console_log_path);
        let instance = args
            .next()
            .unwrap_or_else(|| "Minecraft".into())
            .to_string_lossy()
            .into_owned();
        return run_console(log, instance);
    }
    let update_check = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map(|runtime| runtime.block_on(check_for_launcher_update()));
    match update_check {
        Ok(Ok(true)) => return Ok(()),
        Ok(Ok(false)) => {}
        Ok(Err(error)) => append_console_log(&format!("Launcher update check failed: {error}")),
        Err(error) => append_console_log(&format!("Could not start update check: {error}")),
    }
    if load_settings().open_console_on_launch {
        start_console();
    }
    let result = iced::daemon(App::boot, App::update, App::view)
        .subscription(App::subscription)
        .title("Catstrolith")
        .font(include_bytes!("../assets/fonts/Montserrat-VariableFont_wght.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Quicksand-VariableFont_wght.ttf").as_slice())
        .default_font(iced::Font::with_name("Montserrat"))
        .theme(|state: &App, _window| state.theme())
        .style(|_state, _theme| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: Color::WHITE,
        })
        .run();
    stop_console();
    result
}

fn app_icon() -> Option<window::Icon> {
    let decoded = ::image::load_from_memory(APP_ICON).ok()?.to_rgba8();
    let (width, height) = decoded.dimensions();
    window::icon::from_rgba(decoded.into_raw(), width, height).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dated_releases_from_latest_txt_and_listings() {
        let parsed = parse_release_file_name("Catstrolith-23.12.2026.exe").unwrap();
        assert_eq!(parsed.date, chrono::NaiveDate::from_ymd_opt(2026, 12, 23).unwrap());
        assert_eq!(parsed.file_name, "Catstrolith-23.12.2026.exe");
        assert!(parse_release_file_name("Catstrolith-Installer.exe").is_none());
        assert!(parse_release_file_name("Catstrolith.exe").is_none());
        let listing = "<a href=\"Catstrolith-22.12.2026.exe\">x</a> <a href=\"Catstrolith-23.12.2026.exe\">y</a>";
        let newest = releases_in_listing(listing)
            .into_iter()
            .max_by_key(|release| release.date)
            .unwrap();
        assert_eq!(newest.file_name, "Catstrolith-23.12.2026.exe");
    }

    #[test]
    fn parses_java_versions() {
        assert_eq!(
            parse_java_version("openjdk version \"17.0.12\" 2024-07-16"),
            Some((17, vec![0, 12]))
        );
        assert_eq!(
            parse_java_version("java version \"1.8.0_452\""),
            Some((8, vec![0, 452]))
        );
        assert_eq!(
            parse_java_version("openjdk version \"25.0.5\" 2025-10-21"),
            Some((25, vec![0, 5]))
        );
        assert_eq!(parse_java_version("not a java version"), None);
    }

    #[test]
    fn migrates_legacy_plaintext_accounts_and_redacts_debug() {
        let dir = tempfile::tempdir().unwrap();
        let encrypted = dir.path().join("accounts.enc");
        let legacy = dir.path().join("accounts.json");
        let account = Account {
            name: "Steve".into(),
            kind: "Microsoft".into(),
            token: Some("super-secret-access-token".into()),
            uuid: Some("uuid".into()),
            refresh_token: Some("super-secret-refresh-token".into()),
        };
        std::fs::write(&legacy, serde_json::to_vec(&[account]).unwrap()).unwrap();

        let loaded = load_accounts_from(&encrypted, &legacy).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].token.as_deref(), Some("super-secret-access-token"));
        assert!(!legacy.exists());
        assert!(!std::fs::read(&encrypted)
            .unwrap()
            .windows(10)
            .any(|w| w == b"super-secr"));
        let debug = format!("{:?}", loaded[0]);
        assert!(!debug.contains("super-secret"));
        assert!(debug.contains("<redacted>"));


        std::fs::write(&legacy, b"[]").unwrap();
        let loaded_again = load_accounts_from(&encrypted, &legacy).unwrap();
        assert_eq!(loaded_again.len(), 1);
    }

    #[test]
    fn picks_exact_major_with_newest_patch() {
        let candidates = vec![
            JavaCandidate {
                executable: PathBuf::from("java17-old"),
                major: 17,
                patch: vec![0, 5],
                component: None,
            },
            JavaCandidate {
                executable: PathBuf::from("java25"),
                major: 25,
                patch: vec![0, 5],
                component: None,
            },
            JavaCandidate {
                executable: PathBuf::from("java17-new"),
                major: 17,
                patch: vec![0, 12],
                component: None,
            },
        ];
        let chosen = best_candidate(&candidates, |c| c.major == 17).unwrap();
        assert_eq!(chosen.executable, PathBuf::from("java17-new"));
        assert!(best_candidate(&candidates, |c| c.major == 21).is_none());
    }
}
