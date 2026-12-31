#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_4, PI};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use iced::animation::{Animation, Easing};
use iced::time::Instant;
use iced::widget::text::Wrapping;
use iced::widget::{
    Space, button, column, container, float, image, mouse_area, opaque, pick_list, row, scrollable,
    stack, svg, text, text_input, toggler, tooltip,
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
mod recommended_mods;
mod secure_store;
mod styles;

static LANGUAGE: OnceLock<HashMap<String, String>> = OnceLock::new();
static CONSOLE_LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn lang(key: &str) -> String {
    let translations = LANGUAGE.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/lang/en_us.json"))
            .expect("assets/lang/en_us.json must contain a JSON object")
    });
    translations
        .get(key)
        .cloned()
        .unwrap_or_else(|| key.to_owned())
}

pub(crate) fn langf(key: &str, values: &[(&str, &str)]) -> String {
    let mut text = lang(key);
    for (name, value) in values {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

fn localize(message: &str) -> String {
    let translations = LANGUAGE.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/lang/en_us.json"))
            .expect("assets/lang/en_us.json must contain a JSON object")
    });
    for (source_key, template) in translations {
        if !source_key.starts_with("source.") {
            continue;
        }
        if template == message {
            return template.clone();
        }
        let mut parts = Vec::new();
        let mut rest = template.as_str();
        while let Some(open) = rest.find('{') {
            let Some(close_rel) = rest[open..].find('}') else {
                break;
            };
            let close = open + close_rel;
            parts.push((rest[..open].to_owned(), rest[open + 1..close].to_owned()));
            rest = &rest[close + 1..];
        }
        if parts.is_empty() || !template.contains('{') {
            continue;
        }
        let mut remaining = message;
        let mut values = Vec::new();
        let mut matched = true;
        let suffix = rest;
        for (prefix, name) in &parts {
            if !remaining.starts_with(prefix) {
                matched = false;
                break;
            }
            remaining = &remaining[prefix.len()..];
            let next_prefix = parts
                .iter()
                .skip(values.len() + 1)
                .map(|part| part.0.as_str())
                .find(|prefix| !prefix.is_empty());
            let value_end = next_prefix
                .and_then(|prefix| remaining.find(prefix))
                .or_else(|| {
                    (!suffix.is_empty())
                        .then(|| remaining.rfind(suffix))
                        .flatten()
                })
                .unwrap_or(remaining.len());
            values.push((name.clone(), remaining[..value_end].to_owned()));
            remaining = &remaining[value_end..];
        }
        if matched && remaining == suffix {
            let values = values
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str()))
                .collect::<Vec<_>>();
            return langf(source_key, &values);
        }
    }
    message.to_owned()
}

const INSTANCE_ICON: &[u8] = include_bytes!("../assets/instance_inverted.png");
const DEFAULT_INSTANCE_ICON: &[u8] = include_bytes!("../assets/pack.png");
const APPEARANCE_ICON: &[u8] = include_bytes!("../assets/appareance.png");
const APP_ICON: &[u8] = include_bytes!("../assets/icon.png");
const MICROSOFT_ICON: &[u8] = include_bytes!("../assets/microsoft.svg");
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

const TABS: [&str; 4] = ["Play", "Appearance", "Discover", "Configuration"];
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
    instances: Vec<Instance>,
    instance_icons: HashMap<String, image::Handle>,
    recent_instances: Vec<String>,
    open_instance_menu: Option<(usize, bool)>,
    rename_target: Option<usize>,
    rename_draft: String,
    rename_error: String,
    delete_confirmation: Option<usize>,
    export_target: Option<usize>,
    exporting: bool,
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
    add_essential_mods: bool,
    add_optional_mods: bool,
    recommended_names: Option<(String, String, Vec<String>, Vec<String>)>,
    versions: Vec<String>,
    status: String,
    mod_search_query: String,
    mod_project_type: mod_browser::ProjectType,
    mod_distributor: mod_browser::Source,
    mod_target_instance: Option<String>,
    discover_installed_view: bool,
    discover_filters_open: bool,
    discover_filters_anim: Animation<bool>,
    quick_play_collapsed: bool,
    smooth_scrolls: HashMap<&'static str, SmoothScroll>,
    scroll_offsets: HashMap<&'static str, f32>,
    native_scroll_input: bool,
    mod_search_results: Vec<mod_browser::Project>,
    mod_update_keys: std::collections::HashSet<String>,
    mod_installed_files: HashMap<String, String>,
    mod_icon_cache: HashMap<String, image::Handle>,
    installed_mod_display_cache: HashMap<String, InstalledModDisplay>,
    mod_search_loading: bool,
    mod_search_error: String,
    mod_installing: Option<String>,
    mod_install_status: String,
    mod_dependency_suggestions: Vec<mod_browser::Project>,
    fabric_api_installed: bool,
    launch_started: Option<Instant>,
    launch_progress: Option<Arc<Mutex<LaunchProgress>>>,
    launch_cancel: Option<Arc<AtomicBool>>,
    main_window: Option<window::Id>,
    launch_popup: Option<window::Id>,
    progress_popups: HashMap<window::Id, ProgressWindow>,
    version_picker_popup: Option<window::Id>,
    version_picker: Option<VersionPickerState>,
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
    account_heads: HashMap<String, image::Handle>,

    appearance: appearance::AppearanceData,
    active_skin_texture: appearance::SkinTexture,
    skin_preview_big: image::Handle,
    skin_previews: HashMap<String, image::Handle>,
    skin_yaw: f32,
    skin_pitch: f32,
    skin_dragging: bool,
    skin_drag_last: Option<iced::Point>,
    skin_uploading: bool,
    skin_rename_target: Option<String>,
    skin_rename_draft: String,
    appearance_status: String,
    appearance_error: String,
    name_draft: String,
    name_changing: bool,
    name_change_allowed: bool,
    name_change_unlock_text: Option<String>,
    laby_history_by_uuid: HashMap<String, LabyHistoryCache>,
    laby_skin_previews: HashMap<String, image::Handle>,
    laby_texture_loading: std::collections::HashSet<String>,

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
    export_presence: Presence<String>,
    cards: HashMap<String, CardAnim>,
    avatar_anim: Animation<bool>,
    results_anim: Animation<bool>,
    search_started: Instant,
}

#[derive(Clone)]
struct InstalledModDisplay {
    name: String,
    icon: Option<image::Handle>,
}

struct SmoothScroll {
    id: iced::widget::Id,
    current: f32,
    target: f32,
    last_tick: Instant,
}

fn installed_mod_display(path: &Path) -> InstalledModDisplay {
    let fallback = path
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Unknown mod".into());
    let mut display = InstalledModDisplay {
        name: fallback.clone(),
        icon: None,
    };
    let Ok(file) = std::fs::File::open(path) else {
        return display;
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return display;
    };
    let mut icon_path = None;
    for metadata_path in ["fabric.mod.json", "quilt.mod.json", "mcmod.info"] {
        let Ok(mut entry) = archive.by_name(metadata_path) else {
            continue;
        };
        if entry.size() > 1024 * 1024 {
            continue;
        }
        let Ok(value) = serde_json::from_reader::<_, serde_json::Value>(&mut entry) else {
            continue;
        };
        let metadata = if metadata_path == "quilt.mod.json" {
            value
                .get("quilt_loader")
                .and_then(|v| v.get("metadata"))
                .unwrap_or(&value)
        } else if metadata_path == "mcmod.info" {
            value
                .as_array()
                .and_then(|items| items.first())
                .unwrap_or(&value)
        } else {
            &value
        };
        if let Some(name) = metadata
            .get("name")
            .and_then(serde_json::Value::as_str)
            .filter(|name| !name.trim().is_empty())
        {
            display.name = name.to_owned();
        }
        icon_path = metadata
            .get("icon")
            .and_then(|icon| {
                icon.as_str()
                    .or_else(|| icon.get("file").and_then(serde_json::Value::as_str))
            })
            .map(str::to_owned)
            .or_else(|| {
                metadata
                    .get("logoFile")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            });
        if icon_path.is_some() || display.name != fallback {
            break;
        }
    }
    if display.name == fallback {
        if let Ok(mut entry) = archive.by_name("META-INF/mods.toml") {
            if entry.size() <= 1024 * 1024 {
                let mut contents = String::new();
                if std::io::Read::read_to_string(&mut entry, &mut contents).is_ok() {
                    for line in contents.lines() {
                        if let Some((key, value)) = line.split_once('=') {
                            let value = value.trim().trim_matches('"').trim();
                            match key.trim() {
                                "displayName" if !value.is_empty() => display.name = value.to_owned(),
                                "logoFile" if !value.is_empty() => icon_path = Some(value.to_owned()),
                                _ => {}
                            }
                            if display.name != fallback && icon_path.is_some() {
                                break;
                                }
                        }
                    }
                }
            }
        }
    }
    if let Some(icon_path) = icon_path {
        if let Ok(mut entry) = archive.by_name(&icon_path) {
            if entry.size() <= 4 * 1024 * 1024 {
                let mut bytes = Vec::with_capacity(entry.size() as usize);
                if std::io::Read::read_to_end(&mut entry, &mut bytes).is_ok()
                    && ::image::load_from_memory(&bytes).is_ok()
                {
                    display.icon = Some(image::Handle::from_bytes(bytes));
                }
            }
        }
    }
    display
}

fn installed_mod_display_cache(instance_name: &str) -> HashMap<String, InstalledModDisplay> {
    std::fs::read_dir(app_instance_dir(instance_name).join("mods"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("jar"))
            {
                return None;
            }
            Some((
                path.file_name()?.to_string_lossy().into_owned(),
                installed_mod_display(&path),
            ))
        })
        .collect()
}

#[derive(Debug, Clone)]
struct LaunchProgress {
    step: usize,
    label: String,
}

#[derive(Debug, Clone)]
struct OperationProgress {
    title: String,
    step: usize,
    total_steps: usize,
    label: String,
    indeterminate: bool,
}

struct ProgressWindow {
    started: Instant,
    state: Arc<Mutex<OperationProgress>>,
}

#[derive(Debug, Clone)]
struct VersionPickerState {
    project: mod_browser::Project,
    instance: Instance,
    project_type: mod_browser::ProjectType,
    replace_file: Option<PathBuf>,
    versions: Vec<mod_browser::ProjectVersion>,
    selected: Option<mod_browser::ProjectVersion>,
    loading: bool,
    error: String,
}

fn set_op_progress(
    progress: &Arc<Mutex<OperationProgress>>,
    step: usize,
    total: usize,
    label: &str,
) {
    if let Ok(mut current) = progress.lock() {
        current.total_steps = total.max(1);
        current.step = step.min(current.total_steps);
        current.label = label.to_owned();
        current.indeterminate = false;
    }
}

fn count_files_recursive(path: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0usize;
    for entry in entries.flatten() {
        if let Ok(ft) = entry.file_type() {
            if ft.is_dir() {
                total += count_files_recursive(&entry.path());
            } else {
                total += 1;
            }
        }
    }
    total
}

fn remove_dir_with_progress(
    path: &Path,
    removed: &mut usize,
    total: usize,
    progress: &Arc<Mutex<OperationProgress>>,
) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    if path.is_file() || path.is_symlink() {
        std::fs::remove_file(path).map_err(|error| error.to_string())?;
        *removed += 1;
        set_op_progress(
            progress,
            *removed,
            total.max(1),
            "Deleting Instance. Please wait...",
        );
        return Ok(());
    }
    for entry in std::fs::read_dir(path).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let entry_path = entry.path();
        if entry
            .file_type()
            .map_err(|error| error.to_string())?
            .is_dir()
        {
            remove_dir_with_progress(&entry_path, removed, total, progress)?;
        } else {
            std::fs::remove_file(&entry_path).map_err(|error| error.to_string())?;
            *removed += 1;
            set_op_progress(
                progress,
                *removed,
                total.max(1),
                "Deleting Instance. Please wait...",
            );
        }
    }
    std::fs::remove_dir(path).map_err(|error| error.to_string())?;
    Ok(())
}

const LAUNCH_STEPS: [&str; 12] = [
    "Preparing For Launch",
    "Checking for Minecraft updates",
    "Downloading Minecraft",
    "Downloading Logging Client",
    "Downloading Libraries",
    "Downloading Java Runtimes",
    "Organising Resources",
    "Downloading Resources",
    "Organising Libraries",
    "Extracting Legacy LWJGL",
    "Creating custom minecraft.jar",
    "Analyzing mods for Fractureiser",
];
const LAUNCH_CANCELLED: &str = "Launch cancelled.";

fn set_launch_progress(progress: &Arc<Mutex<LaunchProgress>>, step: usize) {
    if let Ok(mut current) = progress.lock() {
        if step >= current.step {
            current.step = step.min(LAUNCH_STEPS.len() - 1);
            current.label = LAUNCH_STEPS[current.step].to_owned();
        }
    }
}

#[derive(Debug, Default)]
struct LabyHistoryCache {
    fetched_at: Option<Instant>,
    retry_after: Option<Instant>,
    entries: Vec<appearance::LabySkinEntry>,
    error: Option<String>,
    loading: bool,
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
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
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
    #[serde(default)]
    imported: bool,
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

fn choose_console_log_path() -> PathBuf {
    let date = chrono::Local::now().format("%d-%m-%Y").to_string();
    let logs_dir = launcher_dir().join("logs");
    for index in 1u32.. {
        let path = logs_dir.join(format!("Catstrolith {date}.{index}.log"));
        if !path.exists() {
            return path;
        }
    }
    unreachable!("u32 log sequence exhausted")
}

fn console_log_path() -> PathBuf {
    CONSOLE_LOG_PATH
        .get()
        .cloned()
        .unwrap_or_else(choose_console_log_path)
}

fn compress_old_console_logs(current_log: &Path) {
    let Some(logs_dir) = current_log.parent() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(logs_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path == current_log
            || !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("log"))
            || !path.is_file()
        {
            continue;
        }
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let mut archive_path = path.with_extension("zip");
        let mut suffix = 2u32;
        while archive_path.exists() {
            let stem = path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("log");
            archive_path = logs_dir.join(format!("{stem}.{suffix}.zip"));
            suffix = suffix.saturating_add(1);
        }
        let Ok(archive_file) = std::fs::File::create(&archive_path) else {
            continue;
        };
        let mut archive = zip::ZipWriter::new(archive_file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let archived = (|| -> std::io::Result<()> {
            archive
                .start_file(file_name, options)
                .map_err(std::io::Error::other)?;
            let mut input = std::fs::File::open(&path)?;
            std::io::copy(&mut input, &mut archive)?;
            archive.finish().map_err(std::io::Error::other)?;
            Ok(())
        })();
        if archived.is_ok() {
            let _ = std::fs::remove_file(path);
        } else {
            let _ = std::fs::remove_file(archive_path);
        }
    }
}

fn initialize_console_log() {
    let path = choose_console_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::File::create(&path);
    let _ = CONSOLE_LOG_PATH.set(path.clone());
    compress_old_console_logs(&path);
    append_log_line(&path, "Catstrolith started.");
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

#[derive(Clone)]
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

fn local_release_id() -> Option<ReleaseId> {
    let exe_path = installed_executable_path();
    if !exe_path.is_file() {
        return None;
    }
    let current_exe = std::env::current_exe().ok();
    let is_current = current_exe
        .as_ref()
        .and_then(|path| path.canonicalize().ok())
        == exe_path.canonicalize().ok();
    if is_current {
        return parse_release_id(env!("CATSTROLITH_RELEASE_ID"));
    } else {
        let version_path = launcher_binaries_dir().join("Catstrolith.version");
        let version_text = std::fs::read_to_string(version_path).ok()?;
        parse_release_id(version_text.trim())
    }
}

async fn find_latest_release(client: &reqwest::Client) -> Result<Option<VersionedRelease>, String> {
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
        .map_err(|error| error.to_string())?;
    if listing_response.status().is_success() {
        let listing = listing_response
            .text()
            .await
            .map_err(|error| error.to_string())?;
        if let Some(release) = releases_in_listing(&listing)
            .into_iter()
            .max_by_key(|release| release.id.clone())
        {
            return Ok(Some(release));
        }
    }

    let file_name = format!("Catstrolith-{}.exe", env!("CATSTROLITH_RELEASE_ID"));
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

async fn check_for_launcher_update_with_progress(
    progress: Option<Arc<Mutex<OperationProgress>>>,
) -> Result<bool, String> {
    if let Some(p) = &progress {
        set_op_progress(p, 5, 100, "Checking For Updates");
    }
    let old_exe = launcher_binaries_dir().join("Catstrolith.exe.old");
    if old_exe.exists() {
        let _ = std::fs::remove_file(&old_exe);
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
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

    let current_id = local_release_id();
    let needs_download = !target.is_file()
        || current_id
            .as_ref()
            .is_none_or(|local| match (&remote.id, local) {
                (ReleaseId::Date(remote), ReleaseId::Date(local)) => remote > local,
                (
                    ReleaseId::Version(remote_y, remote_v, remote_p),
                    ReleaseId::Version(local_y, local_v, local_p),
                ) => (remote_y, remote_v, remote_p) > (local_y, local_v, local_p),
                _ => true,
            });
    if needs_download {
        if let Some(p) = &progress {
            set_op_progress(p, 15, 100, "Downloading Launcher Update");
        }
        let _ = std::fs::create_dir_all(launcher_binaries_dir());
        let _ = std::fs::create_dir_all(launcher_temp_dir());
        let download_url = format!("{UPDATE_BASE_URL}{}", remote.file_name);
        let mut response = client
            .get(download_url)
            .send()
            .await
            .map_err(|error| error.to_string())?;
        if !response.status().is_success() {
            return Err(format!("Update download returned {}", response.status()));
        }
        let total_bytes = response.content_length();
        let mut bytes = Vec::with_capacity(total_bytes.unwrap_or(0) as usize);
        while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
            bytes.extend_from_slice(&chunk);
            if let (Some(p), Some(total)) = (&progress, total_bytes.filter(|&t| t > 0)) {
                let pct = 15 + ((bytes.len() as u64 * 80) / total).min(80) as usize;
                set_op_progress(p, pct, 100, "Downloading Launcher Update");
            }
        }
        if !bytes.starts_with(b"MZ") {
            return Err(lang("update.error.not_executable"));
        }
        if let Some(p) = &progress {
            set_op_progress(p, 96, 100, "Downloading Updates");
        }
        let staging = launcher_binaries_dir().join("Catstrolith.exe.download");
        std::fs::write(&staging, bytes).map_err(|error| error.to_string())?;
        if target.exists() {
            let backup = launcher_binaries_dir().join("Catstrolith.exe.old");
            let _ = std::fs::remove_file(&backup);
            std::fs::rename(&target, &backup).map_err(|error| error.to_string())?;
        }
        std::fs::rename(&staging, &target).map_err(|error| error.to_string())?;
        std::fs::write(
            launcher_binaries_dir().join("Catstrolith.version"),
            remote.id.to_string(),
        )
        .map_err(|error| error.to_string())?;
        if let Some(p) = &progress {
            set_op_progress(p, 100, 100, "Downloading Updates");
        }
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

fn installed_mod_file(instance_name: &str, project: &mod_browser::Project) -> Option<PathBuf> {
    let title = project
        .title
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect::<String>();
    if title.len() < 3 {
        return None;
    }
    std::fs::read_dir(app_instance_dir(instance_name).join("mods"))
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let extension = path.extension()?.to_str()?;
            if !extension.eq_ignore_ascii_case("jar") {
                return None;
            }
            let stem = path.file_stem()?.to_string_lossy();
            let normalized = stem
                .chars()
                .filter(|ch| ch.is_ascii_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>();
            (normalized.contains(&title) || title.contains(&normalized)).then_some(path)
        })
        .next()
}

fn fabric_api_project() -> mod_browser::Project {
    mod_browser::Project {
        source: mod_browser::Source::Modrinth,
        id: FABRIC_API_PROJECT_ID.into(),
        title: "Fabric API".into(),
        author: "FabricMC".into(),
        description: lang("mod.fabric_api.hint_core"),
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
        return Err(lang("error.mod.invalid_page_url"));
    }

    #[cfg(target_os = "windows")]
    let result = hidden_command("rundll32.exe")
        .arg("url.dll,FileProtocolHandler")
        .arg(parsed.as_str())
        .spawn();
    #[cfg(target_os = "macos")]
    let result = hidden_command("open").arg(parsed.as_str()).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = hidden_command("xdg-open").arg(parsed.as_str()).spawn();

    result
        .map(|_| ())
        .map_err(|error| format!("Could not open the mod page: {error}"))
}

fn open_microsoft_verification_page(url: &str) -> Result<(), String> {
    let parsed = reqwest::Url::parse(url).map_err(|error| error.to_string())?;
    let host = parsed.host_str().unwrap_or_default();
    if parsed.scheme() != "https"
        || !(host == "microsoft.com"
            || host.ends_with(".microsoft.com")
            || host == "live.com"
            || host.ends_with(".live.com"))
    {
        return Err("Microsoft returned an invalid sign-in URL.".into());
    }

    #[cfg(target_os = "windows")]
    let result = hidden_command("rundll32.exe")
        .arg("url.dll,FileProtocolHandler")
        .arg(parsed.as_str())
        .spawn();
    #[cfg(target_os = "macos")]
    let result = hidden_command("open").arg(parsed.as_str()).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = hidden_command("xdg-open").arg(parsed.as_str()).spawn();

    result
        .map(|_| ())
        .map_err(|error| format!("Could not open Microsoft sign-in: {error}"))
}

fn open_laby_profile(uuid: &str) -> Result<(), String> {
    let url = appearance::laby_profile_url(uuid);
    let parsed = reqwest::Url::parse(&url).map_err(|error| error.to_string())?;
    let host = parsed.host_str().unwrap_or_default();
    if parsed.scheme() != "https" || host != "laby.net" {
        return Err("Invalid laby.net profile URL.".into());
    }

    #[cfg(target_os = "windows")]
    let result = hidden_command("rundll32.exe")
        .arg("url.dll,FileProtocolHandler")
        .arg(parsed.as_str())
        .spawn();
    #[cfg(target_os = "macos")]
    let result = hidden_command("open").arg(parsed.as_str()).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = hidden_command("xdg-open").arg(parsed.as_str()).spawn();

    result
        .map(|_| ())
        .map_err(|error| format!("Could not open laby.net profile: {error}"))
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
        2148916233 => lang("error.auth.no_xbox_profile"),
        2148916235 => lang("error.auth.xbox_unavailable_region"),
        2148916236 | 2148916237 => lang("error.auth.adult_verification"),
        2148916238 => lang("error.auth.child_account"),
        other => format!("Xbox Live refused the sign-in (error {other})."),
    }
}

fn minecraft_error(status: reqwest::StatusCode, body: &serde_json::Value) -> String {
    let message = body["errorMessage"].as_str().unwrap_or("");
    if message.to_lowercase().contains("app registration") {
        return lang("error.auth.client_not_approved");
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
            return Err(lang("error.auth.device_code_expired"));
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
            "authorization_declined" => return Err(lang("error.auth.declined")),
            "expired_token" => return Err(lang("error.auth.device_code_expired")),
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
                let source = entry
                    .map_err(|error| error.to_string())?
                    .path()
                    .join(file_name);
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
            std::fs::copy(&shared, target.join(file_name)).map_err(|error| error.to_string())?;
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

/// Installs the 1.8.9 Forge profile directly because its installer does not
/// support the command line client-install option used by newer Forge builds.
fn install_legacy_forge_189(minecraft_dir: &Path, forge_version: &str) -> Result<String, String> {
    let loader_version = forge_install_version("1.8.9", forge_version);
    mc_launcher_core::launcher::Launcher::new(minecraft_dir)
        .install(mc_launcher_core::install::InstallRequest::vanilla("1.8.9"))
        .map_err(|error| error.to_string())?;

    let installer_url = mc_launcher_core::loader::forge::installer_url(&loader_version);
    let installer_path = minecraft_dir
        .join("versions")
        .join(".installers")
        .join(format!("forge-{loader_version}-installer.jar"));
    if let Some(parent) = installer_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    if !installer_path.is_file() {
        let response = reqwest::blocking::get(&installer_url)
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|error| format!("Could not download Forge installer: {error}"))?;
        let bytes = response
            .bytes()
            .map_err(|error| format!("Could not read Forge installer: {error}"))?;
        std::fs::write(&installer_path, &bytes).map_err(|error| error.to_string())?;
    }

    let mut archive = zip::ZipArchive::new(
        std::fs::File::open(&installer_path).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("Invalid Forge installer archive: {error}"))?;
    let profile: serde_json::Value = {
        let mut entry = archive
            .by_name("install_profile.json")
            .map_err(|error| format!("Forge installer has no install_profile.json: {error}"))?;
        serde_json::from_reader(&mut entry)
            .map_err(|error| format!("Invalid Forge install profile: {error}"))?
    };
    let target = profile["install"]["target"]
        .as_str()
        .ok_or("Forge install profile is missing install.target")?
        .to_string();
    let file_path = profile["install"]["filePath"]
        .as_str()
        .ok_or("Forge install profile is missing install.filePath")?;
    let maven_path = profile["install"]["path"]
        .as_str()
        .ok_or("Forge install profile is missing install.path")?;
    let mut version_info = profile
        .get("versionInfo")
        .and_then(serde_json::Value::as_object)
        .cloned()
        .map(serde_json::Value::Object)
        .ok_or("Forge install profile is missing versionInfo")?;
    version_info["id"] = serde_json::Value::String(target.clone());

    let destination = minecraft_dir
        .join("libraries")
        .join(maven_coordinate_path(maven_path)?);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut entry = archive
        .by_name(file_path)
        .map_err(|error| format!("Forge installer is missing {file_path}: {error}"))?;
    let mut output = std::fs::File::create(destination).map_err(|error| error.to_string())?;
    std::io::copy(&mut entry, &mut output).map_err(|error| error.to_string())?;

    let client = reqwest::blocking::Client::new();
    for library in version_info["libraries"]
        .as_array()
        .ok_or("Forge versionInfo is missing libraries")?
    {
        if library
            .get("clientreq")
            .and_then(serde_json::Value::as_bool)
            == Some(false)
        {
            continue;
        }
        let coordinate = library["name"]
            .as_str()
            .ok_or("Forge library is missing its Maven coordinate")?;
        let relative = maven_coordinate_path(coordinate)?;
        let destination = minecraft_dir.join("libraries").join(&relative);
        if destination.is_file() {
            continue;
        }
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let repository = library["url"]
            .as_str()
            .unwrap_or("https://libraries.minecraft.net/");
        let repository = repository
            .strip_prefix("http://")
            .map(|rest| format!("https://{rest}"))
            .unwrap_or_else(|| repository.to_string());
        let response = client
            .get(format!("{}/{relative}", repository.trim_end_matches('/')))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|error| format!("Could not download Forge library {coordinate}: {error}"))?;
        let bytes = response
            .bytes()
            .map_err(|error| format!("Could not read Forge library {coordinate}: {error}"))?;
        std::fs::write(destination, &bytes).map_err(|error| error.to_string())?;
    }

    let version_dir = minecraft_dir.join("versions").join(&target);
    std::fs::create_dir_all(&version_dir).map_err(|error| error.to_string())?;
    std::fs::write(
        version_dir.join(format!("{target}.json")),
        serde_json::to_vec_pretty(&version_info).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;

    // The manual installer writes the profile and libraries but does not run
    // Forge's installer post-processing. Install the merged version files so
    // LWJGL and the other native archives are extracted for this profile.
    let launcher = mc_launcher_core::launcher::Launcher::new(minecraft_dir);
    let version = launcher
        .load_version(&target)
        .map_err(|error| error.to_string())?;
    let mut reporter = |_event: mc_launcher_core::progress::ProgressEvent| {};
    mc_launcher_core::install::client::install_version_files(
        &version,
        minecraft_dir,
        &mut reporter,
    )
    .map_err(|error| format!("Could not install Forge client files: {error}"))?;
    Ok(target)
}

fn maven_coordinate_path(coordinate: &str) -> Result<String, String> {
    let mut parts = coordinate.split(':');
    let group = parts.next().ok_or("Invalid Maven coordinate")?;
    let artifact = parts.next().ok_or("Invalid Maven coordinate")?;
    let version = parts.next().ok_or("Invalid Maven coordinate")?;
    let classifier = parts.next();
    if parts.next().is_some() || group.is_empty() || artifact.is_empty() || version.is_empty() {
        return Err(format!("Invalid Maven coordinate: {coordinate}"));
    }
    let filename = match classifier {
        Some(classifier) if !classifier.is_empty() => {
            format!("{artifact}-{version}-{classifier}.jar")
        }
        _ => format!("{artifact}-{version}.jar"),
    };
    Ok(format!(
        "{}/{}/{version}/{filename}",
        group.replace('.', "/"),
        artifact
    ))
}

/// Runs supported Forge installers from a writable directory. Newer installers
/// perform their own profile and processor installation through this CLI route.
fn install_forge_with_cli(
    minecraft_dir: &Path,
    minecraft_version: &str,
    forge_version: &str,
) -> Result<String, String> {
    use mc_launcher_core::progress::ProgressEvent;

    let loader_version = forge_install_version(minecraft_version, forge_version);
    let launcher = mc_launcher_core::launcher::Launcher::new(minecraft_dir);
    launcher
        .install(mc_launcher_core::install::InstallRequest::vanilla(
            minecraft_version,
        ))
        .map_err(|error| error.to_string())?;
    let installer_path = minecraft_dir
        .join("versions")
        .join(".installers")
        .join(format!("forge-{loader_version}-installer.jar"));
    if let Some(parent) = installer_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    if !installer_path.is_file() {
        let response = reqwest::blocking::get(mc_launcher_core::loader::forge::installer_url(
            &loader_version,
        ))
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|error| format!("Could not download Forge installer: {error}"))?;
        let bytes = response.bytes().map_err(|error| error.to_string())?;
        std::fs::write(&installer_path, &bytes).map_err(|error| error.to_string())?;
    }
    let output = hidden_command("java")
        .arg("-jar")
        .arg(&installer_path)
        .arg("--installClient")
        .arg(minecraft_dir)
        .current_dir(minecraft_dir)
        .output()
        .map_err(|error| format!("Could not start the Forge installer: {error}"))?;
    if !output.status.success() {
        let installer_output = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let lower_output = installer_output.to_ascii_lowercase();
        let unsupported_install_option = lower_output.contains("not a recognized option")
            || lower_output.contains("unrecognized option")
            || lower_output.contains("unknown option");
        if minecraft_version == "1.8.9" && unsupported_install_option {
            return install_legacy_forge_189(minecraft_dir, forge_version);
        }
        return Err(format!(
            "Forge installer exited with status {}{}",
            output.status,
            if installer_output.trim().is_empty() {
                String::new()
            } else {
                format!("\n{installer_output}")
            }
        ));
    }
    let version_id = mc_launcher_core::loader::forge::forge_installed_version_id(&loader_version)
        .map_err(|error| error.to_string())?;
    let version = launcher
        .load_version(&version_id)
        .map_err(|error| error.to_string())?;
    let mut reporter = |_event: ProgressEvent| {};
    mc_launcher_core::install::client::install_version_files(
        &version,
        minecraft_dir,
        &mut reporter,
    )
    .map_err(|error| error.to_string())?;
    Ok(version_id)
}

async fn launch_with_refresh(
    instance: Instance,
    account: Account,
    settings: LauncherSettings,
    progress: Arc<Mutex<LaunchProgress>>,
    cancel: Arc<AtomicBool>,
) -> Result<(String, Account, String), String> {
    let instance_name = instance.name.clone();
    if cancel.load(Ordering::SeqCst) {
        return Err(LAUNCH_CANCELLED.into());
    }
    set_launch_progress(&progress, 0);
    let account = if account.kind == "Microsoft" {
        set_launch_progress(&progress, 1);
        refresh_microsoft_account(account).await?
    } else {
        set_launch_progress(&progress, 1);
        account
    };
    if cancel.load(Ordering::SeqCst) {
        return Err(LAUNCH_CANCELLED.into());
    }
    let message = launch_instance(instance, account.clone(), settings, progress, cancel).await?;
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

fn scan_fractureiser_mods(mods_dir: &Path) -> Result<Vec<String>, String> {
    const KNOWN_INDICATORS: [&str; 5] =
        [".ref", "client.jar", "lib.dll", "libWebGL64.jar", "run.bat"];
    let entries = match std::fs::read_dir(mods_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Could not scan {}: {error}", mods_dir.display())),
    };
    entries
        .map(|entry| {
            let entry = entry.map_err(|error| error.to_string())?;
            let name = entry.file_name().to_string_lossy().to_string();
            Ok(KNOWN_INDICATORS
                .iter()
                .any(|indicator| name.eq_ignore_ascii_case(indicator))
                .then(|| entry.path().display().to_string()))
        })
        .collect::<Result<Vec<_>, String>>()
        .map(|entries| entries.into_iter().flatten().collect())
}

async fn launch_instance(
    instance: Instance,
    account: Account,
    settings: LauncherSettings,
    progress: Arc<Mutex<LaunchProgress>>,
    cancel: Arc<AtomicBool>,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || -> Result<String, String> {
        use mc_launcher_core::prelude::*;
        if cancel.load(Ordering::SeqCst) {
            return Err(LAUNCH_CANCELLED.into());
        }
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
        set_launch_progress(&progress, 2);
        
        
        
        let install_result = (|| -> std::result::Result<_, String> {
        if instance.loader == "Forge" && instance.version == "1.8.9" {
            let version_id = install_legacy_forge_189(&minecraft_dir, &instance.loader_version)?;
            return Ok(mc_launcher_core::install::InstallResult { version_id });
        }
        if instance.loader == "Forge" {
            let version_id = install_forge_with_cli(
                &minecraft_dir,
                &instance.version,
                &instance.loader_version,
            )?;
            return Ok(mc_launcher_core::install::InstallResult { version_id });
        }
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
                let shared_progress = progress.clone();
                let mut reporter = move |event: mc_launcher_core::progress::ProgressEvent| {
                    use mc_launcher_core::progress::{InstallStage, ProgressEvent};
                    match &event {
                        ProgressEvent::StageStarted { stage } => match stage {
                            InstallStage::ResolveVersion => set_launch_progress(&shared_progress, 2),
                            InstallStage::DownloadLibraries => set_launch_progress(&shared_progress, 4),
                            InstallStage::InstallRuntime => set_launch_progress(&shared_progress, 5),
                            InstallStage::DownloadAssets => set_launch_progress(&shared_progress, 6),
                            InstallStage::ExtractNatives
                            | InstallStage::LoaderInstall
                            | InstallStage::Verify => set_launch_progress(&shared_progress, 8),
                        },
                        ProgressEvent::TaskStarted { label, .. }
                            if label.to_lowercase().contains("logging") =>
                        {
                            set_launch_progress(&shared_progress, 3)
                        }
                        ProgressEvent::TaskStarted { .. } => {
                            let current_step = shared_progress
                                .lock()
                                .map(|progress| progress.step)
                                .unwrap_or(usize::MAX);
                            if current_step == 2 {
                                set_launch_progress(&shared_progress, 3);
                            } else if current_step == 6 {
                                set_launch_progress(&shared_progress, 7);
                            }
                        }
                        _ => {}
                    }
                };
                launcher.install_with_progress(request.clone(), &mut reporter)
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
        if cancel.load(Ordering::SeqCst) {
            return Err(LAUNCH_CANCELLED.into());
        }
        let installed = install_result?;
        set_launch_progress(&progress, 8);
        set_launch_progress(&progress, 9);
        set_launch_progress(&progress, 10);
        set_launch_progress(&progress, 11);
        match scan_fractureiser_mods(&game_dir.join("mods")) {
            Ok(findings) if findings.is_empty() => append_log_line(
                &console_log_path(),
                "Fractureiser analysis: no known malicious filenames found in the instance mods folder.",
            ),
            Ok(findings) => append_log_line(
                &console_log_path(),
                &format!("Fractureiser analysis found known indicators: {}", findings.join(", ")),
            ),
            Err(error) => append_log_line(&console_log_path(), &format!("Fractureiser analysis failed: {error}")),
        }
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
        if cancel.load(Ordering::SeqCst) {
            return Err(LAUNCH_CANCELLED.into());
        }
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
    let text = if stderr.trim().is_empty() {
        &stdout
    } else {
        &stderr
    };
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

fn best_candidate<'a>(
    candidates: &'a [JavaCandidate],
    mut predicate: impl FnMut(&JavaCandidate) -> bool,
) -> Option<&'a JavaCandidate> {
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
        (os, arch) => Err(format!(
            "Automatic Java installation is not supported on {os}-{arch}."
        )),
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
                let url = raw["url"].as_str().ok_or_else(|| {
                    format!("Mojang did not provide a raw download for {relative}.")
                })?;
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
                    .map_err(|error| {
                        format!("Could not download Java runtime file {relative}: {error}")
                    })?
                    .bytes()
                    .map_err(|error| {
                        format!("Could not read Java runtime file {relative}: {error}")
                    })?;
                if !sha1_matches(&bytes, expected_sha1) {
                    return Err(format!(
                        "Checksum verification failed for Java runtime file {relative}."
                    ));
                }
                let parent = destination
                    .parent()
                    .ok_or_else(|| format!("Invalid Java runtime path: {relative}"))?;
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                let temporary = destination.with_file_name(format!(
                    ".{}.catstrolith-download",
                    destination
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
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
                return Err(format!(
                    "Java runtime links are not supported on this platform: {relative}"
                ));
            }
            kind => {
                return Err(format!(
                    "Unknown Java runtime file type {kind:?} for {relative}."
                ));
            }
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
    let required = requirement
        .map(|java| java.major_version.max(0) as u32)
        .unwrap_or(8);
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
                append_console_log(&format!(
                    "The downloaded {component} runtime could not be verified."
                ));
            }
            Err(error) => {
                append_console_log(&format!(
                    "Could not download Minecraft runtime {component}: {error}"
                ));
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
        let (mut accounts, accounts_error) = match load_accounts() {
            Ok(accounts) => (accounts, None),
            Err(error) => {
                let message = format!(
                    "Could not decrypt saved accounts: {error}. Your existing account data was left untouched."
                );
                append_console_log(&message);
                (Vec::new(), Some(message))
            }
        };
        accounts.retain(|account| account.kind == "Microsoft");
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
        let installed_mod_display_cache = mod_target_instance
            .as_deref()
            .map(installed_mod_display_cache)
            .unwrap_or_default();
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
                appearance_data.last_name_change.get(&key).and_then(|iso| {
                    appearance::name_change_days_remaining(iso)
                        .map(|_| (false, appearance::format_unlock_date(iso)))
                })
            })
            .unwrap_or((true, None));
        let initial_name_draft = accounts.first().map(|a| a.name.clone()).unwrap_or_default();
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
            instances,
            instance_icons,
            recent_instances: load_json("recent_instances.json"),
            open_instance_menu: None,
            rename_target: None,
            rename_draft: String::new(),
            rename_error: String::new(),
            delete_confirmation: None,
            export_target: None,
            exporting: false,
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
            add_essential_mods: true,
            add_optional_mods: true,
            recommended_names: None,
            versions: Vec::new(),
            status: accounts_error.unwrap_or_default(),
            mod_search_query: String::new(),
            mod_project_type: mod_browser::ProjectType::Mod,
            mod_distributor: mod_browser::Source::Modrinth,
            mod_target_instance,
            discover_installed_view: false,
            discover_filters_open: false,
            discover_filters_anim: transition(220),
            quick_play_collapsed: false,
            smooth_scrolls: HashMap::new(),
            scroll_offsets: HashMap::new(),
            native_scroll_input: false,
            mod_search_results: Vec::new(),
            mod_update_keys: std::collections::HashSet::new(),
            mod_installed_files: HashMap::new(),
            mod_icon_cache: HashMap::new(),
            installed_mod_display_cache,
            mod_search_loading: false,
            mod_search_error: String::new(),
            mod_installing: None,
            mod_install_status: String::new(),
            mod_dependency_suggestions: Vec::new(),
            fabric_api_installed,
            launch_started: None,
            launch_progress: None,
            launch_cancel: None,
            main_window: None,
            launch_popup: None,
            progress_popups: HashMap::new(),
            version_picker_popup: None,
            version_picker: None,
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
            account_heads: HashMap::new(),

            appearance: appearance_data,
            active_skin_texture,
            skin_preview_big,
            skin_previews,
            skin_yaw: appearance::DEFAULT_YAW,
            skin_pitch: appearance::DEFAULT_PITCH,
            skin_dragging: false,
            skin_drag_last: None,
            skin_uploading: false,
            skin_rename_target: None,
            skin_rename_draft: String::new(),
            appearance_status: String::new(),
            appearance_error: String::new(),
            name_draft: initial_name_draft,
            name_changing: false,
            name_change_allowed,
            name_change_unlock_text,
            laby_history_by_uuid: HashMap::new(),
            laby_skin_previews: HashMap::new(),
            laby_texture_loading: std::collections::HashSet::new(),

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
            export_presence: Presence::new(),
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
    ImportFinished(window::Id, Result<instance_import::ImportReport, String>),
    ChooseImportPack,
    ImportPackChosen(Option<PathBuf>),
    ImportPackFinished(window::Id, Result<modpack_import::ImportedModpack, String>),
    UpdateInstance(usize),
    UpdatePackChosen(usize, Option<PathBuf>),
    UpdatePackFinished(
        window::Id,
        usize,
        Result<modpack_import::ImportedModpack, String>,
    ),
    CardHover(String, bool),
    ToggleQuickPlay,
    ScrollChanged(&'static str, f32, f32),
    NativeScrollInput(bool),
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
    SelectAccount(usize),
    CreateInstance,
    CreateInstanceFinished(window::Id, Instance, Vec<String>),
    OpenCreateInstance,
    CancelCreateInstance,
    DraftInstanceNameChanged(String),
    DraftVersionChanged(String),
    DraftLoaderChanged(String),
    DraftLoaderVersionChanged(String),
    AddEssentialModsChanged(bool),
    AddOptionalModsChanged(bool),
    RecommendedModNamesLoaded(String, String, Vec<String>, Vec<String>),
    LoaderVersionsLoaded(String, String, Result<Vec<String>, String>),
    LaunchInstance(usize),
    ToggleInstanceMenu(usize, bool),
    OpenInstanceFolder(usize),
    ChangeInstanceName(usize),
    RenameInstanceDraftChanged(String),
    SaveInstanceName,
    CancelRenameInstance,
    AskExportInstance(usize),
    CancelExportInstance,
    ChooseExportFormat(modpack_import::ExportFormat),
    ExportPathChosen(usize, modpack_import::ExportFormat, Option<PathBuf>),
    ExportInstanceFinished(
        window::Id,
        String,
        Result<modpack_import::ExportedModpack, String>,
    ),
    AskDeleteInstance(usize),
    CancelDeleteInstance,
    ConfirmDeleteInstance,
    DeleteInstanceFinished(window::Id, String, Result<(), String>),
    LauncherUpdateFinished(window::Id, Result<bool, String>),
    ChooseInstanceIcon(usize),
    InstanceIconChosen(usize, Option<PathBuf>),
    InstanceIconSaved(usize, Result<PathBuf, String>),
    VersionsLoaded(Result<Vec<String>, String>),
    ModSearchQueryChanged(String),
    ModProjectTypeChanged(mod_browser::ProjectType),
    ModDistributorChanged(mod_browser::Source),
    ModTargetInstanceChanged(String),
    DiscoverInstalledViewChanged(bool),
    ToggleDiscoverFilters,
    UninstallDiscoveredMod(String),
    SearchMods,
    ModSearchLoaded(
        Vec<mod_browser::Project>,
        String,
        std::collections::HashSet<String>,
    ),
    InstallMod(mod_browser::Project),
    ProjectVersionsLoaded(String, Result<Vec<mod_browser::ProjectVersion>, String>),
    SelectProjectVersion(mod_browser::ProjectVersion),
    ConfirmInstallSelectedVersion,
    CancelVersionPicker,
    ModInstallFinished(
        window::Id,
        String,
        String,
        Result<
            (
                mod_browser::InstallOutcome,
                Option<modpack_import::ImportedModpack>,
            ),
            String,
        >,
    ),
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
    BeginRenameSkin(String),
    SkinRenameDraftChanged(String),
    CommitRenameSkin,
    CancelRenameSkin,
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
    LabyHistoryLoaded(
        String,
        Result<Vec<appearance::LabySkinEntry>, appearance::LabyFetchError>,
    ),
    LabySkinTextureLoaded(String, bool, Result<Vec<u8>, String>),
    UseLabySkin(appearance::LabySkinEntry),
    OpenLabyProfile(String),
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

fn thin_vertical_scrollbar() -> iced::widget::scrollable::Direction {
    iced::widget::scrollable::Direction::Vertical(
        iced::widget::scrollable::Scrollbar::new()
            .width(2.5)
            .scroller_width(2.5),
    )
}

fn smooth_scroll_position(scroll: &SmoothScroll, now: Instant) -> f32 {
    let dt = now.duration_since(scroll.last_tick).as_secs_f32().min(0.05);
    let amount = 1.0 - (-dt / 0.14).exp();
    scroll.current + (scroll.target - scroll.current) * amount
}

fn scroll_changed(key: &'static str, viewport: iced::widget::scrollable::Viewport) -> Message {
    let bounds = viewport.bounds();
    let content_bounds = viewport.content_bounds();
    Message::ScrollChanged(
        key,
        viewport.absolute_offset().y,
        (content_bounds.height - bounds.height).max(0.0),
    )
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
        let show = MenuItem::new(lang("tray.action.show"), true, None);
        let console = MenuItem::new(lang("tray.action.open_console"), true, None);
        let exit = MenuItem::new(lang("tray.action.exit"), true, None);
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
        let mut tasks = vec![open_main.map(|_| Message::WindowOpened)];
        #[cfg(not(debug_assertions))]
        {
            let (popup_id, progress, open_popup) =
                app.open_progress_popup("Checking For Updates", 100, "Checking For Updates", false);
            tasks.push(open_popup);
            tasks.push(Task::perform(
                check_for_launcher_update_with_progress(Some(progress)),
                move |result| Message::LauncherUpdateFinished(popup_id, result),
            ));
        }
        (app, Task::batch(tasks))
    }

    fn open_progress_popup(
        &mut self,
        title: impl Into<String>,
        total_steps: usize,
        label: impl Into<String>,
        indeterminate: bool,
    ) -> (window::Id, Arc<Mutex<OperationProgress>>, Task<Message>) {
        let state = Arc::new(Mutex::new(OperationProgress {
            title: title.into(),
            step: 0,
            total_steps: total_steps.max(1),
            label: label.into(),
            indeterminate,
        }));
        let (popup_id, open_popup) = window::open(window::Settings {
            size: Size::new(390.0, 132.0),
            min_size: Some(Size::new(390.0, 132.0)),
            max_size: Some(Size::new(390.0, 132.0)),
            position: window::Position::Default,
            resizable: false,
            decorations: true,
            transparent: false,
            level: window::Level::AlwaysOnTop,
            exit_on_close_request: false,
            icon: app_icon(),
            ..window::Settings::default()
        });
        self.progress_popups.insert(
            popup_id,
            ProgressWindow {
                started: self.now,
                state: state.clone(),
            },
        );
        (popup_id, state, open_popup.map(|_| Message::WindowOpened))
    }

    fn close_progress_popup(&mut self, id: window::Id) -> Task<Message> {
        self.progress_popups
            .remove(&id)
            .map(|_| window::close(id))
            .unwrap_or_else(Task::none)
    }

    fn is_animating(&self) -> bool {
        let now = self.now;
        self.launch_started.is_some()
            || !self.progress_popups.is_empty()
            || self.mod_search_loading
            || self.results_anim.is_animating(now)
            || !self.smooth_scrolls.is_empty()
            || self.discover_filters_anim.is_animating(now)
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
            window::frames().map(Message::Tick)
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
        let scroll_input_events = iced::event::listen_with(|event, _status, _id| match event {
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_))
            | iced::Event::Touch(iced::touch::Event::FingerPressed { .. })
            | iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { .. }) => {
                Some(Message::NativeScrollInput(true))
            }
            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_))
            | iced::Event::Touch(
                iced::touch::Event::FingerLifted { .. } | iced::touch::Event::FingerLost { .. },
            )
            | iced::Event::Keyboard(iced::keyboard::Event::KeyReleased { .. }) => {
                Some(Message::NativeScrollInput(false))
            }
            _ => None,
        });
        Subscription::batch([
            animation,
            resizes,
            close_requests,
            tray,
            drag_events,
            scroll_input_events,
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
        let exporting = self
            .export_target
            .and_then(|index| self.instances.get(index))
            .map(|instance| instance.name.clone());
        self.export_presence.sync(exporting, now);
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
        if self.status != old_status && self.device_prompt.is_none() {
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
            Message::ChangeTab(tab) => {
                Some(langf("announce.nav.tab_opened", &[("tab", &localize(tab))]))
            }
            Message::ToggleSidebar => Some(if self.sidebar_expanded {
                lang("announce.nav.sidebar_collapsed")
            } else {
                lang("announce.nav.sidebar_expanded")
            }),
            Message::ToggleAccounts => Some(if self.account_menu {
                lang("announce.account.menu_closed")
            } else {
                lang("announce.account.menu_opened")
            }),
            Message::SelectAccount(index) => self
                .accounts
                .get(*index)
                .map(|account| langf("announce.account.selected", &[("name", &account.name)])),
            Message::OpenCreateInstance => Some(lang("announce.instance.form_opened")),
            Message::CreateInstance => Some(lang("announce.instance.creating")),
            Message::DraftVersionChanged(version) => {
                Some(langf("version.status.selected", &[("version", version)]))
            }
            Message::DraftLoaderChanged(loader) => {
                Some(langf("loader.status.selected", &[("loader", loader)]))
            }
            Message::DraftLoaderVersionChanged(version) => Some(langf(
                "loader.status.version_selected",
                &[("version", version)],
            )),
            Message::LoaderVersionsLoaded(loader, minecraft_version, result) => match result {
                Ok(versions) => Some(langf(
                    "loader.status.versions_loaded",
                    &[
                        ("count", &versions.len().to_string()),
                        ("loader", loader),
                        ("version", minecraft_version),
                    ],
                )),
                Err(error) => Some(langf(
                    "error.loader.versions_load_failed",
                    &[("loader", loader), ("error", error)],
                )),
            },
            Message::LaunchInstance(index) => self.instances.get(*index).map(|instance| {
                langf(
                    "launch.status.preparing_instance",
                    &[("instance", &instance.name)],
                )
            }),
            Message::ChooseInstanceIcon(index) => self.instances.get(*index).map(|instance| {
                langf(
                    "announce.instance.choosing_icon",
                    &[("instance", &instance.name)],
                )
            }),
            Message::OpenInstanceFolder(index) => self.instances.get(*index).map(|instance| {
                langf(
                    "announce.instance.opening_folder",
                    &[("instance", &instance.name)],
                )
            }),
            Message::ChooseImportFolder => Some(lang("announce.import.choosing_folder")),
            Message::ChooseImportPack => Some(lang("announce.import.choosing_modpack")),
            Message::ImportPackChosen(Some(path)) => Some(langf(
                "modpack.status.importing",
                &[("path", &path.display().to_string())],
            )),
            Message::ImportPackFinished(_, Ok(imported)) => Some(langf(
                "modpack.status.imported_instance",
                &[
                    ("name", &imported.instance.name),
                    ("version", &imported.instance.version),
                ],
            )),
            Message::ImportFolderChosen(Some(path)) => Some(langf(
                "import.status.scanning",
                &[("path", &path.display().to_string())],
            )),
            Message::ImportFinished(_, Ok(report)) => Some(langf(
                "import.status.imported",
                &[
                    ("count", &report.imported.len().to_string()),
                    ("launcher", &report.launcher),
                ],
            )),
            Message::TrayOpenConsole => Some(lang("announce.console.reopened")),
            Message::MinecraftExited => Some(lang("announce.launch.restoring_window")),
            Message::ChangeInstanceName(index) => self
                .instances
                .get(*index)
                .map(|instance| langf("instance.status.renaming", &[("instance", &instance.name)])),
            Message::SaveInstanceName => Some(lang("announce.instance.saving_name")),
            Message::AskDeleteInstance(index) => self.instances.get(*index).map(|instance| {
                langf(
                    "instance.status.preparing_delete",
                    &[("instance", &instance.name)],
                )
            }),
            Message::ConfirmDeleteInstance => Some(lang("announce.instance.deleting")),
            Message::RefreshVersions => Some(lang("announce.version.checking")),
            Message::ModTargetInstanceChanged(name) => {
                Some(langf("mod.status.instance_selected", &[("name", name)]))
            }
            Message::SearchMods => Some(lang("announce.mod.searching")),
            Message::InstallMod(project) => Some(langf(
                "mod.status.installing_named",
                &[("project", &project.title)],
            )),
            Message::OpenModPage(_) => Some(lang("announce.mod.opening_page")),
            Message::MicrosoftSignIn => Some(lang("announce.auth.starting")),
            Message::DeviceCodeReady(Ok(_)) => Some(lang("announce.auth.code_received")),
            Message::MicrosoftAccountReady(Ok(_)) => Some(lang("announce.auth.completed")),
            Message::VersionsLoaded(Ok(versions)) => Some(langf(
                "version.status.loaded",
                &[("count", &versions.len().to_string())],
            )),
            Message::ModSearchLoaded(results, error, _) => {
                if error.is_empty() {
                    Some(langf(
                        "mod.status.found",
                        &[("count", &results.len().to_string())],
                    ))
                } else {
                    Some(langf("error.mod.search_failed", &[("error", error)]))
                }
            }
            Message::DeleteInstanceFinished(_, name, Ok(())) => {
                Some(langf("instance.status.deleted", &[("name", name)]))
            }
            Message::DeleteInstanceFinished(_, name, Err(error)) => Some(langf(
                "error.instance.delete_failed",
                &[("name", name), ("error", error)],
            )),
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
            self.mod_search_error = lang("mod.hint.create_instance_first");
            self.mod_search_loading = false;
            return Task::none();
        };
        self.mod_search_loading = true;
        self.mod_update_keys.clear();
        self.search_started = self.now;
        self.mod_search_error.clear();
        let query = self.mod_search_query.clone();
        let project_type = self.mod_project_type;
        let distributor = self.mod_distributor;
        Task::perform(
            async move {
                let (results, error) = mod_browser::search(
                    query,
                    instance.version.clone(),
                    instance.loader.clone(),
                    project_type,
                    distributor,
                )
                .await;
                let installed = if project_type == mod_browser::ProjectType::Mod {
                    results
                        .iter()
                        .filter_map(|project| {
                            installed_mod_file(&instance.name, project)
                                .map(|path| (project.clone(), path))
                        })
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                };
                let checks =
                    iced::futures::future::join_all(installed.iter().map(|(project, path)| {
                        let project = project.clone();
                        let game_version = instance.version.clone();
                        let loader = instance.loader.clone();
                        let installed_file = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned());
                        async move {
                            let versions = mod_browser::fetch_versions(
                                project.clone(),
                                game_version,
                                loader,
                                mod_browser::ProjectType::Mod,
                            )
                            .await
                            .ok()?;
                            let newest = versions.first()?;
                            (installed_file.as_deref() != Some(newest.file_name.as_str()))
                                .then(|| format!("{:?}:{}", project.source, project.id))
                        }
                    }))
                    .await;
                let update_keys = checks.into_iter().flatten().collect();
                (results, error, update_keys)
            },
            |(results, error, update_keys)| Message::ModSearchLoaded(results, error, update_keys),
        )
    }

    fn selected_draft_minecraft_version(&self) -> Option<String> {
        match self.draft_instance_version.as_deref()? {
            "latest" => self.versions.first().cloned(),
            version => Some(version.to_owned()),
        }
    }

    fn load_recommended_names(loader: String, version: String) -> Task<Message> {
        Task::perform(
            async move {
                let Some(list) = recommended_mods::lookup(&loader, &version) else {
                    return (loader, version, Vec::new(), Vec::new());
                };
                let essential = recommended_mods::resolve_titles(list.essential).await;
                let optional = recommended_mods::resolve_titles(list.optional).await;
                (loader, version, essential, optional)
            },
            |(loader, version, essential, optional)| {
                Message::RecommendedModNamesLoaded(loader, version, essential, optional)
            },
        )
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
            Message::SelectAccount(_)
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
            | Message::ToggleQuickPlay
            | Message::ScrollChanged(_, _, _)
            | Message::NativeScrollInput(_)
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
            | Message::BeginRenameSkin(_)
            | Message::SkinRenameDraftChanged(_)
            | Message::CommitRenameSkin
            | Message::CancelRenameSkin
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
            | Message::LabyHistoryLoaded(_, _)
            | Message::LabySkinTextureLoaded(_, _, _)
            | Message::UseLabySkin(_)
            | Message::OpenLabyProfile(_)
            | Message::LoaderVersionsLoaded(_, _, _)
            | Message::VersionsLoaded(_)
            | Message::ModSearchLoaded(_, _, _)
            | Message::ModInstallFinished(_, _, _, _)
            | Message::DeleteInstanceFinished(_, _, _)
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
                if let Some(progress) = &self.launch_progress {
                    if let Ok(progress) = progress.lock() {
                        self.status = progress.label.clone();
                    }
                }
                let mut scroll_tasks = Vec::new();
                let mut completed = Vec::new();
                for (&key, scroll) in &mut self.smooth_scrolls {
                    let offset = smooth_scroll_position(scroll, instant);
                    scroll.current = offset;
                    scroll.last_tick = instant;
                    let done = (scroll.target - offset).abs() < 0.5;
                    if done {
                        scroll.current = scroll.target;
                    }
                    let offset = scroll.current;
                    self.scroll_offsets.insert(key, offset);
                    scroll_tasks.push(iced::widget::operation::scroll_to::<Message>(
                        scroll.id.clone(),
                        iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: offset },
                    ));
                    if done {
                        completed.push(key);
                    }
                }
                for key in completed {
                    self.smooth_scrolls.remove(key);
                }
                Task::batch(scroll_tasks)
            }
            Message::Resized(id, size) => {
                if self.main_window == Some(id) {
                    self.window_size = size;
                    return window::is_maximized(id).map(Message::MaximizedChanged);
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
                        self.settings_error = lang("settings.memory.invalid_range");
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
                self.import_status = lang("import.picker.folder_title");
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
                self.import_status = langf(
                    "import.status.scanning_path",
                    &[("path", &path.display().to_string())],
                );
                let existing_names = self
                    .instances
                    .iter()
                    .map(|i| i.name.clone())
                    .collect::<Vec<_>>();
                let known_versions = self.versions.clone();
                let target_dir = instances_dir();
                let (popup_id, progress, open_popup) =
                    self.open_progress_popup("Import Instance", 100, "Import Instance", false);
                let task = Task::perform(
                    async move {
                        let p = progress.clone();
                        tokio::task::spawn_blocking(move || {
                            set_op_progress(&p, 25, 100, "Import Instance");
                            let report = instance_import::import_from_folder(
                                &path,
                                &existing_names,
                                &known_versions,
                                &target_dir,
                            );
                            set_op_progress(&p, 100, 100, "Import Instance");
                            report
                        })
                        .await
                        .map_err(|error| format!("Import failed: {error}"))
                    },
                    move |result| Message::ImportFinished(popup_id, result),
                );
                Task::batch([open_popup, task])
            }
            Message::ImportFolderChosen(None) => {
                self.import_status = lang("import.status.cancelled");
                Task::none()
            }
            Message::ImportFinished(popup_id, result) => {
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
                            langf(
                                "import.status.none_found",
                                &[("launcher", &report.launcher)],
                            )
                        } else {
                            langf(
                                "import.status.imported",
                                &[
                                    ("count", &count.to_string()),
                                    ("launcher", &report.launcher),
                                ],
                            )
                        };
                        for line in report.skipped.iter().chain(report.warnings.iter()) {
                            append_console_log(&format!("Import: {line}"));
                        }
                        if !report.skipped.is_empty() {
                            summary.push_str(&langf(
                                "import.status.skipped",
                                &[
                                    ("count", &report.skipped.len().to_string()),
                                    ("items", &report.skipped.join("; ")),
                                ],
                            ));
                        }
                        if !report.warnings.is_empty() {
                            summary.push_str(&langf(
                                "import.status.warnings",
                                &[("warnings", &report.warnings.join("; "))],
                            ));
                        }
                        self.import_status = summary;
                        self.status = if count > 0 {
                            langf(
                                "import.status.imported",
                                &[
                                    ("count", &count.to_string()),
                                    ("launcher", &report.launcher),
                                ],
                            )
                        } else {
                            langf(
                                "import.status.none_found",
                                &[("launcher", &report.launcher)],
                            )
                        };
                    }
                    Err(error) => {
                        self.import_status = error.clone();
                        self.status = error;
                    }
                }
                self.close_progress_popup(popup_id)
            }
            Message::ChooseImportPack => {
                if self.importing {
                    return Task::none();
                }
                self.import_status = lang("import.picker.modpack_title");
                Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter(lang("mod.label.modpacks"), &["mrpack", "zip"])
                            .pick_file()
                            .await
                            .map(|file| file.path().to_owned())
                    },
                    Message::ImportPackChosen,
                )
            }
            Message::ImportPackChosen(Some(path)) => {
                self.importing = true;
                self.import_status = langf(
                    "modpack.status.importing",
                    &[("path", &path.display().to_string())],
                );
                self.status = langf(
                    "modpack.status.importing",
                    &[(
                        "path",
                        &path.file_name().unwrap_or_default().to_string_lossy(),
                    )],
                );
                let existing_names = self
                    .instances
                    .iter()
                    .map(|i| i.name.clone())
                    .collect::<Vec<_>>();
                let known_versions = self.versions.clone();
                let target_dir = instances_dir();
                let (popup_id, progress, open_popup) = self.open_progress_popup(
                    "Starting Install Process",
                    100,
                    "Extracting Manifest",
                    false,
                );
                let task = Task::perform(
                    async move {
                        let p = progress.clone();
                        tokio::task::spawn_blocking(move || {
                            let cb = |step: usize, total: usize, label: &str| {
                                set_op_progress(&p, step, total, label);
                            };
                            modpack_import::import_modpack_with_progress(
                                &path,
                                &existing_names,
                                &known_versions,
                                &target_dir,
                                Some(&cb),
                            )
                        })
                        .await
                        .unwrap_or_else(|error| Err(format!("Import failed: {error}")))
                    },
                    move |result| Message::ImportPackFinished(popup_id, result),
                );
                Task::batch([open_popup, task])
            }
            Message::ImportPackChosen(None) => {
                self.import_status = lang("modpack.status.cancelled");
                Task::none()
            }
            Message::ImportPackFinished(popup_id, result) => {
                self.importing = false;
                match result {
                    Ok(imported) => {
                        let mut card = CardAnim::settled();
                        card.presence = transition(420);
                        card.presence.go_mut(true, now);
                        self.cards
                            .insert(imported.instance.name.to_lowercase(), card);
                        let instance_name = imported.instance.name.clone();
                        let version = imported.instance.version.clone();
                        self.instances.push(imported.instance);
                        if self.mod_target_instance.is_none() {
                            self.mod_target_instance = Some(instance_name.clone());
                            self.fabric_api_installed = self
                                .mod_target_instance
                                .as_deref()
                                .is_some_and(has_fabric_api);
                        }
                        save_json("instances.json", &self.instances);
                        for warning in &imported.warnings {
                            append_console_log(&format!(
                                "Modpack import ({instance_name}): {warning}"
                            ));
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
                        self.status = langf("modpack.status.imported", &[("name", &instance_name)]);
                    }
                    Err(error) => {
                        self.import_status = error.clone();
                        self.status = error;
                    }
                }
                self.close_progress_popup(popup_id)
            }
            Message::UpdateInstance(index) => {
                self.open_instance_menu = None;
                if self.importing
                    || !self
                        .instances
                        .get(index)
                        .is_some_and(|instance| instance.imported)
                {
                    return Task::none();
                }
                self.import_status = lang("import.picker.modpack_title");
                Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter(lang("mod.label.modpacks"), &["mrpack", "zip"])
                            .pick_file()
                            .await
                            .map(|file| file.path().to_owned())
                    },
                    move |path| Message::UpdatePackChosen(index, path),
                )
            }
            Message::UpdatePackChosen(index, Some(path)) => {
                let Some(instance) = self.instances.get(index) else {
                    return Task::none();
                };
                self.importing = true;
                self.import_status = langf(
                    "modpack.status.importing",
                    &[("path", &path.display().to_string())],
                );
                self.status = langf(
                    "modpack.status.importing",
                    &[(
                        "path",
                        &path.file_name().unwrap_or_default().to_string_lossy(),
                    )],
                );
                let instance_name = instance.name.clone();
                let known_versions = self.versions.clone();
                let target_dir = instances_dir();
                let (popup_id, progress, open_popup) = self.open_progress_popup(
                    "Starting Update Process",
                    100,
                    "Extracting Manifest",
                    false,
                );
                let task = Task::perform(
                    async move {
                        let p = progress.clone();
                        tokio::task::spawn_blocking(move || {
                            let cb = |step: usize, total: usize, label: &str| {
                                set_op_progress(&p, step, total, label);
                            };
                            modpack_import::update_modpack_with_progress(
                                &path,
                                &instance_name,
                                &known_versions,
                                &target_dir,
                                Some(&cb),
                            )
                        })
                        .await
                        .unwrap_or_else(|error| {
                            Err(langf(
                                "modpack.error.update_failed",
                                &[("error", &error.to_string())],
                            ))
                        })
                    },
                    move |result| Message::UpdatePackFinished(popup_id, index, result),
                );
                Task::batch([open_popup, task])
            }
            Message::UpdatePackChosen(_, None) => {
                self.import_status = lang("modpack.status.cancelled");
                Task::none()
            }
            Message::UpdatePackFinished(popup_id, index, result) => {
                self.importing = false;
                self.open_instance_menu = None;
                match result {
                    Ok(updated) => {
                        if let Some(instance) = self.instances.get_mut(index) {
                            instance.version = updated.instance.version.clone();
                            instance.loader = updated.instance.loader;
                            instance.loader_version = updated.instance.loader_version;
                            instance.imported = true;
                            let name = instance.name.clone();
                            let version = instance.version.clone();
                            save_json("instances.json", &self.instances);
                            if self.mod_target_instance.as_deref() == Some(name.as_str()) {
                                self.fabric_api_installed = has_fabric_api(&name);
                            }
                            self.import_status = langf(
                                "modpack.status.updated",
                                &[
                                    ("name", &name),
                                    ("version", &version),
                                    ("count", &updated.downloaded.to_string()),
                                ],
                            );
                            self.status = self.import_status.clone();
                            for warning in &updated.warnings {
                                append_console_log(&format!("Modpack update ({name}): {warning}"));
                            }
                        }
                    }
                    Err(error) => {
                        self.import_status = error.clone();
                        self.status = error;
                    }
                }
                self.close_progress_popup(popup_id)
            }
            Message::CardHover(name, hovered) => {
                self.card_anim(&name).hover.go_mut(hovered, now);
                Task::none()
            }
            Message::ToggleQuickPlay => {
                self.quick_play_collapsed = !self.quick_play_collapsed;
                Task::none()
            }
            Message::ScrollChanged(key, reported, max_offset) => {
                if self.native_scroll_input {
                    self.smooth_scrolls.remove(key);
                    self.scroll_offsets.insert(key, reported);
                    return Task::none();
                }
                let from = self
                    .smooth_scrolls
                    .get(key)
                    .map(|scroll| scroll.current)
                    .or_else(|| self.scroll_offsets.get(key).copied())
                    .unwrap_or(0.0);
                let delta = reported - from;
                if let Some(scroll) = self.smooth_scrolls.get_mut(key) {
                    scroll.target = (scroll.target + delta).clamp(0.0, max_offset);
                } else if delta.abs() > 0.5 {
                    self.smooth_scrolls.insert(
                        key,
                        SmoothScroll {
                            id: iced::widget::Id::new(key),
                            current: from,
                            target: (from + delta).clamp(0.0, max_offset),
                            last_tick: now,
                        },
                    );
                }
                self.scroll_offsets.insert(key, from);
                iced::widget::operation::scroll_to::<Message>(
                    iced::widget::Id::new(key),
                    iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: from },
                )
            }
            Message::NativeScrollInput(active) => {
                self.native_scroll_input = active;
                if active {
                    self.smooth_scrolls.clear();
                }
                Task::none()
            }
            Message::ChangeTab(tab) => {
                if tab != self.name {
                    self.indicator_anim.go_mut(tab_index(&tab) as f32, now);
                    self.content_anim = fade_in(now);
                    self.name = tab;
                }
                if self.name == "Discover"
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
                self.main_window
                    .map(|id| window::is_maximized(id).map(Message::MaximizedChanged))
                    .unwrap_or_else(Task::none)
            }
            Message::WindowCloseRequested(id) if self.launch_popup == Some(id) => {
                if let Some(cancel) = &self.launch_cancel {
                    cancel.store(true, Ordering::SeqCst);
                }
                self.launch_popup = None;
                window::close(id)
            }
            Message::WindowCloseRequested(id) if self.progress_popups.contains_key(&id) => {
                self.progress_popups.remove(&id);
                window::close(id)
            }
            Message::WindowCloseRequested(id) if self.version_picker_popup == Some(id) => {
                self.version_picker_popup = None;
                self.version_picker = None;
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
                if self.account_menu {
                    Task::batch(
                        self.accounts
                            .iter()
                            .enumerate()
                            .filter_map(|(index, account)| {
                                (!self
                                    .account_heads
                                    .contains_key(&appearance::account_key(account)))
                                .then(|| {
                                    let account = account.clone();
                                    Task::perform(fetch_player_head(account), move |result| {
                                        Message::AvatarLoaded(index, result)
                                    })
                                })
                            }),
                    )
                } else {
                    Task::none()
                }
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
                if let (Some(account), Ok(bytes)) = (self.accounts.get(index), result) {
                    let head = image::Handle::from_bytes(bytes);
                    self.account_heads
                        .insert(appearance::account_key(account), head.clone());
                    if self.active_account == Some(index) {
                        self.player_head = Some(head);
                        self.avatar_anim = transition(350);
                        self.avatar_anim.go_mut(true, now);
                    }
                }
                Task::none()
            }
            Message::SelectAccount(index) => {
                if index < self.accounts.len() {
                    self.active_account = Some(index);
                    self.account_menu = false;
                    self.name_draft = self.accounts[index].name.clone();
                    self.update_name_cooldown_from_cache();
                    if let Some(head) = self
                        .account_heads
                        .get(&appearance::account_key(&self.accounts[index]))
                        .cloned()
                    {
                        self.player_head = Some(head);
                        self.avatar_anim = transition(350);
                        self.avatar_anim.go_mut(true, now);
                    }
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
                self.skin_rename_target = None;
                let Some(skin) = self.appearance.skins.iter().find(|s| s.id == id).cloned() else {
                    return Task::none();
                };
                let Some(bytes) = appearance::load_skin_bytes(&skin) else {
                    self.appearance_error = lang("error.skin.file_not_found");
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
            Message::BeginRenameSkin(id) => {
                if let Some(skin) = self.appearance.skins.iter().find(|s| s.id == id) {
                    self.skin_rename_draft = skin.name.clone();
                    self.skin_rename_target = Some(id);
                }
                Task::none()
            }
            Message::SkinRenameDraftChanged(draft) => {
                self.skin_rename_draft = draft;
                Task::none()
            }
            Message::CommitRenameSkin => {
                if let Some(id) = self.skin_rename_target.take() {
                    let trimmed = self.skin_rename_draft.trim().to_owned();
                    let next_default = {
                        let others: Vec<_> = self
                            .appearance
                            .skins
                            .iter()
                            .filter(|s| s.id != id)
                            .cloned()
                            .collect();
                        appearance::next_default_skin_name(&others)
                    };
                    if let Some(skin) = self.appearance.skins.iter_mut().find(|s| s.id == id) {
                        if trimmed.is_empty() {
                            skin.name = next_default;
                            skin.custom_name = false;
                        } else {
                            skin.name = trimmed;
                            skin.custom_name = !appearance::is_default_skin_name(&skin.name);
                        }
                        appearance::save_appearance(&self.appearance);
                    }
                }
                self.skin_rename_draft.clear();
                Task::none()
            }
            Message::CancelRenameSkin => {
                self.skin_rename_target = None;
                self.skin_rename_draft.clear();
                Task::none()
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
                    self.appearance_error = lang("error.account.sign_in_required");
                    return Task::none();
                };
                if new_name.len() < 3 || new_name.len() > 16 {
                    self.appearance_error = lang("error.username.format");
                    return Task::none();
                }
                let account = self.accounts[index].clone();
                if account.name == new_name {
                    return Task::none();
                }
                self.appearance_error.clear();
                if let Some(token) = account.token {
                    self.name_changing = true;
                    self.appearance_status =
                        langf("username.status.changing", &[("name", &new_name)]);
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
                    self.appearance_status =
                        langf("username.status.updated", &[("name", &new_name)]);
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
                self.appearance_status = langf("username.status.changed", &[("name", &new_name)]);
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
            Message::LabyHistoryLoaded(uuid_key, res) => {
                let cache = self.laby_history_by_uuid.entry(uuid_key).or_default();
                cache.loading = false;
                match res {
                    Ok(entries) => {
                        cache.fetched_at = Some(Instant::now());
                        cache.retry_after = None;
                        cache.error = None;
                        let mut tasks = Vec::new();
                        for entry in &entries {
                            if !self.laby_skin_previews.contains_key(&entry.image_hash)
                                && !self.laby_texture_loading.contains(&entry.image_hash)
                            {
                                let hash = entry.image_hash.clone();
                                let slim = entry.slim_skin;
                                self.laby_texture_loading.insert(hash.clone());
                                tasks.push(Task::perform(
                                    appearance::fetch_laby_skin_texture(hash.clone()),
                                    move |r| Message::LabySkinTextureLoaded(hash, slim, r),
                                ));
                            }
                        }
                        cache.entries = entries;
                        Task::batch(tasks)
                    }
                    Err(err) => {
                        if let appearance::LabyFetchError::RateLimited { retry_after_secs } = err {
                            cache.retry_after =
                                Some(Instant::now() + Duration::from_secs(retry_after_secs));
                        }
                        cache.error = Some(err.display_message());
                        Task::none()
                    }
                }
            }
            Message::LabySkinTextureLoaded(image_hash, slim_skin, res) => {
                self.laby_texture_loading.remove(&image_hash);
                if let Ok(bytes) = res {
                    if let Some(tex) =
                        appearance::SkinTexture::from_png_bytes(&bytes, Some(slim_skin))
                    {
                        let preview = appearance::render_skin_3d(
                            &tex,
                            150,
                            180,
                            appearance::DEFAULT_YAW,
                            appearance::DEFAULT_PITCH,
                        );
                        self.laby_skin_previews.insert(image_hash, preview);
                    }
                }
                Task::none()
            }
            Message::UseLabySkin(entry) => {
                let Some(bytes) = appearance::load_cached_laby_skin_bytes(&entry.image_hash) else {
                    if !self.laby_texture_loading.contains(&entry.image_hash) {
                        let hash = entry.image_hash.clone();
                        let slim = entry.slim_skin;
                        self.laby_texture_loading.insert(hash.clone());
                        return Task::perform(
                            appearance::fetch_laby_skin_texture(hash.clone()),
                            move |r| Message::LabySkinTextureLoaded(hash, slim, r),
                        );
                    }
                    return Task::none();
                };
                let variant_hint = if entry.slim_skin { "slim" } else { "classic" };
                let label = entry
                    .last_seen_at
                    .as_deref()
                    .map(appearance::format_laby_date)
                    .map(|d| format!("Skin ({d})"))
                    .unwrap_or_else(|| appearance::next_default_skin_name(&self.appearance.skins));
                let url = Some(format!("https://laby.net/texture/{}.png", entry.image_hash));
                match appearance::save_skin_bytes(&bytes, label, Some(variant_hint), url) {
                    Ok((skin, png_bytes)) => {
                        self.appearance_error.clear();
                        self.register_saved_skin(skin.clone(), &png_bytes, true);
                        self.upload_skin_if_microsoft(Some(skin), png_bytes)
                    }
                    Err(err) => {
                        self.appearance_error = err;
                        Task::none()
                    }
                }
            }
            Message::OpenLabyProfile(uuid) => {
                if let Err(err) = open_laby_profile(&uuid) {
                    self.appearance_error = err;
                }
                Task::none()
            }
            Message::RefreshVersions => {
                self.status = lang("version.status.loading_minecraft");
                Self::load_versions()
            }
            Message::OpenCreateInstance => {
                self.create_modal = true;
                self.create_error.clear();
                self.draft_instance_name.clear();
                self.draft_instance_version = Some(
                    self.versions
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "latest".into()),
                );
                self.draft_loader = "Vanilla".into();
                self.draft_loader_version = None;
                self.available_loader_versions.clear();
                self.loader_versions_for = None;
                self.loader_versions_loading = false;
                self.loader_versions_error = None;
                self.add_essential_mods = true;
                self.add_optional_mods = true;
                self.recommended_names = None;
                let version = self
                    .selected_draft_minecraft_version()
                    .unwrap_or_else(|| "latest".into());
                Self::load_recommended_names(self.draft_loader.clone(), version)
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
                self.recommended_names = None;
                let selected = self
                    .selected_draft_minecraft_version()
                    .unwrap_or_else(|| "latest".into());
                let names_task = Self::load_recommended_names(self.draft_loader.clone(), selected);
                if self.draft_loader == "Vanilla" {
                    names_task
                } else {
                    Task::batch([names_task, self.load_draft_loader_versions()])
                }
            }
            Message::DraftLoaderChanged(loader) => {
                self.draft_loader = loader;
                self.available_loader_versions.clear();
                self.loader_versions_for = None;
                self.loader_versions_loading = false;
                self.loader_versions_error = None;
                self.recommended_names = None;
                let selected = self
                    .selected_draft_minecraft_version()
                    .unwrap_or_else(|| "latest".into());
                let names_task = Self::load_recommended_names(self.draft_loader.clone(), selected);
                if self.draft_loader == "Vanilla" {
                    self.draft_loader_version = None;
                    names_task
                } else {
                    Task::batch([names_task, self.load_draft_loader_versions()])
                }
            }
            Message::DraftLoaderVersionChanged(version) => {
                self.draft_loader_version = Some(version);
                Task::none()
            }
            Message::AddEssentialModsChanged(enabled) => {
                self.add_essential_mods = enabled;
                Task::none()
            }
            Message::AddOptionalModsChanged(enabled) => {
                self.add_optional_mods = enabled;
                Task::none()
            }
            Message::RecommendedModNamesLoaded(loader, version, essential, optional) => {
                if self.draft_loader == loader
                    && self.selected_draft_minecraft_version().as_deref() == Some(version.as_str())
                {
                    self.recommended_names = Some((loader, version, essential, optional));
                }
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
                    self.create_error = lang("error.instance.name_required");
                } else if name.chars().count() > 32
                    || !name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '_' || c == '-')
                {
                    self.create_error = lang("error.instance.name_format");
                } else if self
                    .instances
                    .iter()
                    .any(|i| i.name.eq_ignore_ascii_case(name))
                {
                    self.create_error = lang("error.instance.name_taken");
                } else if let Some(version) = self.draft_instance_version.clone() {
                    let version = if version == "latest" {
                        match self.versions.first() {
                            Some(version) => version.clone(),
                            None => {
                                self.create_error = lang("error.version.still_loading");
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
                        imported: false,
                    };
                    let mod_list = recommended_mods::lookup(&instance.loader, &instance.version);
                    let mod_urls = mod_list
                        .as_ref()
                        .map(|list| {
                            list.essential
                                .iter()
                                .filter(|_| self.add_essential_mods)
                                .chain(list.optional.iter().filter(|_| self.add_optional_mods))
                                .cloned()
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    self.create_modal = false;
                    self.create_error.clear();
                    let label = if instance.loader == "Vanilla" {
                        "Generating Pack Version From Vanilla Minecraft".to_owned()
                    } else {
                        format!("Generating Pack Version From {}", instance.loader)
                    };
                    let (popup_id, progress, open_popup) =
                        self.open_progress_popup("Starting Install Process", 100, label, false);
                    let dir = app_instance_dir(&instance.name);
                    let task = Task::perform(
                        async move {
                            set_op_progress(&progress, 25, 100, "Creating Config Directories");
                            let dir_clone = dir.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                std::fs::create_dir_all(dir_clone)
                            })
                            .await;
                            set_op_progress(&progress, 70, 100, "Starting Install Process");
                            futures_timer::Delay::new(Duration::from_millis(120)).await;
                            let skipped = if mod_urls.is_empty() {
                                Vec::new()
                            } else {
                                set_op_progress(&progress, 78, 100, "Downloading Recommended Mods");
                                recommended_mods::install_urls(
                                    mod_urls,
                                    instance.version.clone(),
                                    instance.loader.clone(),
                                    dir.join("mods"),
                                )
                                .await
                            };
                            set_op_progress(&progress, 100, 100, "Starting Install Process");
                            (instance, skipped)
                        },
                        move |(instance, skipped)| {
                            Message::CreateInstanceFinished(popup_id, instance, skipped)
                        },
                    );
                    return Task::batch([open_popup, task]);
                } else {
                    self.create_error = lang("error.version.not_selected");
                }
                Task::none()
            }
            Message::CreateInstanceFinished(popup_id, instance, skipped) => {
                let created_loader = instance.loader.clone();
                let mut card = CardAnim::settled();
                card.presence = transition(420);
                card.presence.go_mut(true, now);
                self.cards.insert(instance.name.to_lowercase(), card);
                self.instances.push(instance);
                if self.mod_target_instance.is_none() {
                    self.mod_target_instance = self.instances.last().map(|item| item.name.clone());
                    self.fabric_api_installed = self
                        .mod_target_instance
                        .as_deref()
                        .is_some_and(has_fabric_api);
                }
                save_json("instances.json", &self.instances);
                self.status = langf("instance.status.created", &[("loader", &created_loader)]);
                if !skipped.is_empty() {
                    self.status
                        .push_str(&format!(" Skipped: {}", skipped.join("; ")));
                    for reason in &skipped {
                        append_console_log(&format!("Recommended mod skipped: {reason}"));
                    }
                }
                self.close_progress_popup(popup_id)
            }
            Message::LaunchInstance(index) => {
                if self.launch_started.is_some() {
                    return Task::none();
                } else if self.active_account.is_none() {
                    self.status = lang("error.launch.account_required");
                } else if let (Some(instance), Some(account)) = (
                    self.instances.get(index).cloned(),
                    self.active_account
                        .and_then(|i| self.accounts.get(i).cloned()),
                ) {
                    self.status = langf("launch.status.verifying", &[("instance", &instance.name)]);
                    self.launch_started = Some(now);
                    let launch_progress = Arc::new(Mutex::new(LaunchProgress {
                        step: 0,
                        label: LAUNCH_STEPS[0].to_owned(),
                    }));
                    let launch_cancel = Arc::new(AtomicBool::new(false));
                    self.launch_progress = Some(launch_progress.clone());
                    self.launch_cancel = Some(launch_cancel.clone());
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
                        launch_with_refresh(
                            instance,
                            account,
                            self.settings.clone(),
                            launch_progress,
                            launch_cancel,
                        ),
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
                            lang("skin.filter.image_files"),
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
                            self.status = langf(
                                "instance.status.icon_saved",
                                &[("instance", &instance.name)],
                            );
                        }
                    }
                    Err(error) => {
                        self.status = langf("error.instance.icon_save_failed", &[("error", &error)])
                    }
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
                        self.status = langf(
                            "error.instance.folder_create_failed",
                            &[("error", &error.to_string())],
                        );
                    } else if let Err(error) = open_path(&path) {
                        self.status = langf(
                            "error.instance.folder_open_failed",
                            &[("error", &error.to_string())],
                        );
                    } else {
                        self.status = langf(
                            "instance.status.folder_opened",
                            &[("instance", &instance.name)],
                        );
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
                    self.rename_error = lang("error.instance.name_format");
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
                    self.rename_error = lang("error.instance.name_taken");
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
                    self.rename_error = lang("error.instance.folder_exists");
                    return Task::none();
                }
                if old_dir.exists() {
                    if let Err(error) = std::fs::rename(&old_dir, &new_dir) {
                        self.rename_error = langf(
                            "error.instance.folder_rename_failed",
                            &[("error", &error.to_string())],
                        );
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
                self.status = langf("instance.status.renamed", &[("name", &name)]);
                self.rename_target = None;
                self.rename_error.clear();
                Task::none()
            }
            Message::AskExportInstance(index) => {
                self.open_instance_menu = None;
                if self.exporting || self.instances.get(index).is_none() {
                    return Task::none();
                }
                self.export_target = Some(index);
                Task::none()
            }
            Message::CancelExportInstance => {
                self.export_target = None;
                Task::none()
            }
            Message::ChooseExportFormat(format) => {
                let Some(index) = self.export_target.take() else {
                    return Task::none();
                };
                let Some(instance) = self.instances.get(index) else {
                    return Task::none();
                };
                let ext = format.extension();
                let default_name = format!("{}.{}", instance.name, ext);
                let filter_name = format.label().to_owned();
                Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_file_name(&default_name)
                            .add_filter(&filter_name, &[ext])
                            .save_file()
                            .await
                            .map(|file| file.path().to_owned())
                    },
                    move |path| Message::ExportPathChosen(index, format, path),
                )
            }
            Message::ExportPathChosen(index, format, Some(output_path)) => {
                let Some(instance) = self.instances.get(index).cloned() else {
                    return Task::none();
                };
                self.exporting = true;
                let instance_name = instance.name.clone();
                let instance_dir = app_instance_dir(&instance.name);
                let (popup_id, progress, open_popup) = self.open_progress_popup(
                    "Exporting Instance",
                    100,
                    "Exporting Instance. Please wait...",
                    false,
                );
                let task = Task::perform(
                    async move {
                        let p = progress.clone();
                        tokio::task::spawn_blocking(move || {
                            let cb = |step: usize, total: usize, label: &str| {
                                set_op_progress(&p, step, total, label);
                            };
                            modpack_import::export_modpack_with_progress(
                                &instance,
                                &instance_dir,
                                &output_path,
                                format,
                                Some(&cb),
                            )
                        })
                        .await
                        .unwrap_or_else(|error| Err(format!("Export failed: {error}")))
                    },
                    move |result| Message::ExportInstanceFinished(popup_id, instance_name, result),
                );
                Task::batch([open_popup, task])
            }
            Message::ExportPathChosen(_, _, None) => {
                self.status = lang("export.status.cancelled");
                Task::none()
            }
            Message::ExportInstanceFinished(popup_id, instance_name, result) => {
                self.exporting = false;
                match result {
                    Ok(exported) => {
                        self.status = langf(
                            "export.status.exported",
                            &[
                                ("name", &instance_name),
                                ("count", &exported.file_count.to_string()),
                                ("path", &exported.output_path.display().to_string()),
                            ],
                        );
                    }
                    Err(error) => {
                        self.status = langf(
                            "error.instance.export_failed",
                            &[("name", &instance_name), ("error", &error)],
                        );
                    }
                }
                self.close_progress_popup(popup_id)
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
                self.status = lang("instance.status.deleting");
                self.card_anim(&instance_name).presence.go_mut(false, now);
                let (popup_id, progress, open_popup) = self.open_progress_popup(
                    "Deleting Instance",
                    100,
                    "Deleting Instance. Please wait...",
                    false,
                );
                let task = Task::perform(
                    async move {
                        futures_timer::Delay::new(Duration::from_millis(300)).await;
                        tokio::task::spawn_blocking(move || {
                            if path.exists() {
                                let total = count_files_recursive(&path).max(1);
                                let mut removed = 0usize;
                                remove_dir_with_progress(&path, &mut removed, total, &progress)?;
                                set_op_progress(
                                    &progress,
                                    total,
                                    total,
                                    "Deleting Instance. Please wait...",
                                );
                            } else {
                                set_op_progress(
                                    &progress,
                                    100,
                                    100,
                                    "Deleting Instance. Please wait...",
                                );
                            }
                            Ok(())
                        })
                        .await
                        .map_err(|error| error.to_string())?
                    },
                    move |result| Message::DeleteInstanceFinished(popup_id, instance_name, result),
                );
                Task::batch([open_popup, task])
            }
            Message::LauncherUpdateFinished(popup_id, result) => {
                match result {
                    Ok(true) => return iced::exit(),
                    Ok(false) => {}
                    Err(error) => {
                        append_console_log(&format!("Launcher update check failed: {error}"));
                    }
                }
                self.close_progress_popup(popup_id)
            }
            Message::DeleteInstanceFinished(popup_id, instance_name, result) => {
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
                        self.status = langf("instance.status.deleted", &[("name", &removed.name)]);
                    }
                    Ok(()) => {}
                    Err(error) => {
                        self.card_anim(&instance_name).presence.go_mut(true, now);
                        self.status =
                            langf("error.instance.delete_failed_detail", &[("error", &error)]);
                    }
                }
                self.close_progress_popup(popup_id)
            }
            Message::LaunchFinished(result) => {
                self.launch_started = None;
                self.launch_progress = None;
                self.launch_cancel = None;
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
                    Err(error) if error == LAUNCH_CANCELLED => {
                        self.status = lang("launch.status.cancelled");
                    }
                    Err(error) => self.status = langf("error.launch.failed", &[("error", &error)]),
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

                        if self.status == lang("version.status.loading_minecraft") {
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
            Message::ModProjectTypeChanged(project_type) => {
                self.mod_project_type = project_type;
                self.mod_search_results.clear();
                self.mod_dependency_suggestions.clear();
                self.start_mod_search()
            }
            Message::ModDistributorChanged(distributor) => {
                self.mod_distributor = distributor;
                self.mod_search_results.clear();
                self.mod_update_keys.clear();
                self.start_mod_search()
            }
            Message::ModTargetInstanceChanged(instance_name) => {
                self.fabric_api_installed = has_fabric_api(&instance_name);
                self.installed_mod_display_cache = installed_mod_display_cache(&instance_name);
                self.mod_target_instance = Some(instance_name);
                self.mod_installed_files.clear();
                self.mod_update_keys.clear();
                self.mod_search_results.clear();
                self.mod_icon_cache.clear();
                self.mod_dependency_suggestions.clear();
                if self.name == "Discover" {
                    self.start_mod_search()
                } else {
                    Task::none()
                }
            }
            Message::DiscoverInstalledViewChanged(installed) => {
                self.discover_installed_view = installed;
                self.results_anim = fade_in(now);
                Task::none()
            }
            Message::ToggleDiscoverFilters => {
                self.discover_filters_open = !self.discover_filters_open;
                self.discover_filters_anim.go_mut(self.discover_filters_open, now);
                Task::none()
            }
            Message::UninstallDiscoveredMod(file_name) => {
                if let Some(instance_name) = self.mod_target_instance.as_deref() {
                    let mods_dir = app_instance_dir(instance_name).join("mods");
                    let safe_name = Path::new(&file_name)
                        .file_name()
                        .filter(|name| name.to_string_lossy() == file_name);
                    if let Some(safe_name) = safe_name {
                        match std::fs::remove_file(mods_dir.join(safe_name)) {
                            Ok(()) => {
                                self.mod_install_status =
                                    langf("mod.status.uninstalled_file", &[("file", &file_name)])
                            }
                            Err(error) => self.mod_install_status = error.to_string(),
                        }
                        self.mod_installed_files
                            .retain(|_, installed| installed != &file_name);
                        self.installed_mod_display_cache.remove(&file_name);
                        self.fabric_api_installed = has_fabric_api(instance_name);
                    }
                }
                Task::none()
            }
            Message::SearchMods => self.start_mod_search(),
            Message::ModSearchLoaded(results, error, update_keys) => {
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
                self.mod_update_keys = update_keys;
                self.mod_installed_files.clear();
                if self.mod_project_type == mod_browser::ProjectType::Mod {
                    if let Some(instance_name) = self.mod_target_instance.as_deref() {
                        for project in &self.mod_search_results {
                            if let Some(path) = installed_mod_file(instance_name, project) {
                                if let Some(file_name) = path.file_name() {
                                    self.mod_installed_files.insert(
                                        format!("{:?}:{}", project.source, project.id),
                                        file_name.to_string_lossy().into_owned(),
                                    );
                                }
                            }
                        }
                    }
                }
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
                    self.mod_install_status = lang("error.mod.instance_required");
                    return Task::none();
                };
                if self.mod_installing.is_some() {
                    return Task::none();
                }
                let project_key = format!("{:?}:{}", project.source, project.id);
                let project_type = self.mod_project_type;
                self.version_picker = Some(VersionPickerState {
                    project: project.clone(),
                    instance: instance.clone(),
                    project_type,
                    replace_file: (project_type == mod_browser::ProjectType::Mod)
                        .then(|| installed_mod_file(&instance.name, &project))
                        .flatten(),
                    versions: Vec::new(),
                    selected: None,
                    loading: true,
                    error: String::new(),
                });
                let open_popup = if self.version_picker_popup.is_some() {
                    Task::none()
                } else {
                    let (popup_id, open) = window::open(window::Settings {
                        size: Size::new(420.0, 186.0),
                        min_size: Some(Size::new(420.0, 186.0)),
                        max_size: Some(Size::new(420.0, 186.0)),
                        position: window::Position::Centered,
                        resizable: false,
                        decorations: true,
                        transparent: false,
                        level: window::Level::AlwaysOnTop,
                        exit_on_close_request: false,
                        icon: app_icon(),
                        ..window::Settings::default()
                    });
                    self.version_picker_popup = Some(popup_id);
                    open.map(|_| Message::WindowOpened)
                };
                let fetch_task = Task::perform(
                    mod_browser::fetch_versions(
                        project,
                        instance.version,
                        instance.loader,
                        project_type,
                    ),
                    move |result| Message::ProjectVersionsLoaded(project_key, result),
                );
                Task::batch([open_popup, fetch_task])
            }
            Message::ProjectVersionsLoaded(project_key, result) => {
                if let Some(picker) = self.version_picker.as_mut() {
                    let current_key = format!("{:?}:{}", picker.project.source, picker.project.id);
                    if current_key == project_key {
                        picker.loading = false;
                        match result {
                            Ok(versions) => {
                                picker.selected = versions.first().cloned();
                                picker.versions = versions;
                                picker.error.clear();
                            }
                            Err(error) => {
                                picker.versions.clear();
                                picker.selected = None;
                                picker.error = error;
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::SelectProjectVersion(version) => {
                if let Some(picker) = self.version_picker.as_mut() {
                    picker.selected = Some(version);
                }
                Task::none()
            }
            Message::CancelVersionPicker => {
                self.version_picker = None;
                self.version_picker_popup
                    .take()
                    .map(window::close)
                    .unwrap_or_else(Task::none)
            }
            Message::ConfirmInstallSelectedVersion => {
                let Some(picker) = self.version_picker.take() else {
                    return Task::none();
                };
                let Some(selected) = picker.selected else {
                    self.version_picker = Some(picker);
                    return Task::none();
                };
                let close_picker = self
                    .version_picker_popup
                    .take()
                    .map(window::close)
                    .unwrap_or_else(Task::none);
                let project = picker.project;
                let instance = picker.instance;
                let project_type = picker.project_type;
                let replace_file = picker.replace_file;
                let install_key = format!("{:?}:{}", project.source, project.id);
                self.mod_installing = Some(install_key.clone());
                self.mod_install_status = langf(
                    "mod.status.installing_project",
                    &[("project", &project.title)],
                );
                let target_name = instance.name.clone();
                let existing_names = self
                    .instances
                    .iter()
                    .map(|item| item.name.clone())
                    .collect::<Vec<_>>();
                let known_versions = self.versions.clone();
                let target_dir = instances_dir();
                let install_dir = match project_type {
                    mod_browser::ProjectType::Mod => app_instance_dir(&instance.name).join("mods"),
                    mod_browser::ProjectType::Modpack => {
                        app_instance_dir(&instance.name).join("modpacks")
                    }
                    mod_browser::ProjectType::Resourcepack => {
                        app_instance_dir(&instance.name).join("resourcepacks")
                    }
                    mod_browser::ProjectType::Shaderpack => {
                        app_instance_dir(&instance.name).join("shaderpacks")
                    }
                };
                let (popup_id, progress, open_popup) = self.open_progress_popup(
                    format!("Installing {}", project.title),
                    100,
                    "Getting Mod Information",
                    false,
                );
                let task = Task::perform(
                    async move {
                        let p = progress.clone();
                        let dl_cb = |step: usize, total: usize, label: &str| {
                            set_op_progress(&p, step, total, label);
                        };
                        let outcome = mod_browser::install_selected_version(
                            project,
                            selected,
                            instance.name.clone(),
                            install_dir,
                            Some(&dl_cb),
                        )
                        .await?;
                        if let Some(old_file) = replace_file {
                            if old_file != outcome.downloaded_path {
                                let _ = std::fs::remove_file(old_file);
                            }
                        }
                        let imported = if project_type == mod_browser::ProjectType::Modpack {
                            let archive = outcome.downloaded_path.clone();
                            let p_import = progress.clone();
                            Some(
                                tokio::task::spawn_blocking(move || {
                                    let imp_cb = |step: usize, total: usize, label: &str| {
                                        set_op_progress(&p_import, step, total, label);
                                    };
                                    modpack_import::import_modpack_with_progress(
                                        &archive,
                                        &existing_names,
                                        &known_versions,
                                        &target_dir,
                                        Some(&imp_cb),
                                    )
                                })
                                .await
                                .map_err(|error| format!("Modpack import failed: {error}"))??,
                            )
                        } else {
                            None
                        };
                        Ok((outcome, imported))
                    },
                    move |result| {
                        Message::ModInstallFinished(popup_id, install_key, target_name, result)
                    },
                );
                Task::batch([close_picker, open_popup, task])
            }
            Message::ModInstallFinished(popup_id, install_key, installed_instance, result) => {
                if self.mod_installing.as_deref() == Some(&install_key) {
                    self.mod_installing = None;
                    match result {
                        Ok((outcome, imported)) => {
                            let target_is_selected = self.mod_target_instance.as_deref()
                                == Some(installed_instance.as_str());
                            for dependency in &outcome.dependencies {
                                if let Some(bytes) = &dependency.icon_bytes {
                                    self.mod_icon_cache.insert(
                                        format!("{:?}:{}", dependency.source, dependency.id),
                                        image::Handle::from_bytes(bytes.clone()),
                                    );
                                }
                            }
                            if target_is_selected
                                && outcome.downloaded_path.parent().and_then(Path::file_name)
                                    == Some(std::ffi::OsStr::new("mods"))
                            {
                                if let Some(file_name) = outcome.downloaded_path.file_name() {
                                    self.installed_mod_display_cache.insert(
                                        file_name.to_string_lossy().into_owned(),
                                        installed_mod_display(&outcome.downloaded_path),
                                    );
                                    self.mod_installed_files.insert(
                                        install_key.clone(),
                                        file_name.to_string_lossy().into_owned(),
                                    );
                                    self.mod_update_keys.remove(&install_key);
                                }
                            }
                            if target_is_selected
                                && install_key == format!("Modrinth:{FABRIC_API_PROJECT_ID}")
                            {
                                self.fabric_api_installed = self
                                    .mod_target_instance
                                    .as_deref()
                                    .is_some_and(has_fabric_api);
                            }
                            self.mod_install_status = outcome.message;
                            if let Some(imported) = imported {
                                let instance_name = imported.instance.name.clone();
                                let mut card = CardAnim::settled();
                                card.presence = transition(420);
                                card.presence.go_mut(true, now);
                                self.cards.insert(instance_name.to_lowercase(), card);
                                self.instances.push(imported.instance);
                                save_json("instances.json", &self.instances);
                                for warning in &imported.warnings {
                                    append_console_log(&format!(
                                        "Modpack import ({instance_name}): {warning}"
                                    ));
                                }
                                self.mod_install_status = langf(
                                    "modpack.status.imported_with_files",
                                    &[
                                        ("name", &instance_name),
                                        ("count", &imported.downloaded.to_string()),
                                    ],
                                );
                            }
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
                    return self.close_progress_popup(popup_id);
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
                self.status = lang("auth.status.connecting");
                Task::perform(begin_microsoft_login(), Message::DeviceCodeReady)
            }
            Message::DeviceCodeReady(result) => match result {
                Ok(device) => {
                    self.status = langf("auth.prompt.enter_code", &[("code", &device.user_code)]);
                    if let Err(error) = open_microsoft_verification_page(&device.uri) {
                        append_console_log(&error);
                        self.status = format!(
                            "{error} Visit {} and enter {}.",
                            device.uri, device.user_code
                        );
                    }
                    self.device_prompt = Some(device.user_code.clone());
                    Task::perform(
                        finish_microsoft_login(device),
                        Message::MicrosoftAccountReady,
                    )
                }
                Err(error) => {
                    self.status = langf("error.auth.sign_in_failed", &[("error", &error)]);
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
                        self.status = lang("auth.status.signed_in");
                        let index = self.active_account.unwrap_or(0);
                        return Task::perform(
                            fetch_player_head(self.accounts[index].clone()),
                            move |result| Message::AvatarLoaded(index, result),
                        );
                    }
                    Err(error) => {
                        self.status = langf("error.auth.sign_in_failed", &[("error", &error)]);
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
        if self.progress_popups.contains_key(&id) {
            return self.operation_popup_view(id);
        }
        if self.version_picker_popup == Some(id) {
            return self.version_picker_popup_view();
        }
        self.main_view()
    }

    fn version_picker_popup_view(&self) -> Element<'_, Message> {
        let Some(picker) = &self.version_picker else {
            return container(text("")).into();
        };
        let subtitle = format!(
            "{} ({} {})",
            picker.instance.name, picker.instance.loader, picker.instance.version
        );
        let body: Element<'_, Message> = if picker.loading {
            text(lang("version.status.loading"))
                .size(13)
                .style(faded(0.8))
                .into()
        } else if !picker.error.is_empty() {
            text(localize(&picker.error)).size(12).into()
        } else {
            pick_list(
                picker.versions.clone(),
                picker.selected.clone(),
                Message::SelectProjectVersion,
            )
            .width(Fill)
            .style(styles::picker)
            .menu_style(styles::menu)
            .into()
        };
        let can_download = !picker.loading && picker.error.is_empty() && picker.selected.is_some();

        container(
            column![
                text(&picker.project.title).size(16).font(semibold()),
                text(subtitle).size(12).style(faded(0.75)),
                iced::widget::Space::new().height(4),
                body,
                iced::widget::Space::new().height(Fill),
                row![
                    iced::widget::Space::new().width(Fill),
                    button(text(lang("ui.action.cancel")))
                        .on_press(Message::CancelVersionPicker)
                        .style(styles::secondary_button),
                    button(text(lang("mod.action.download")).font(quicksand()))
                        .on_press_maybe(
                            can_download.then_some(Message::ConfirmInstallSelectedVersion)
                        )
                        .style(styles::primary_button),
                ]
                .spacing(10),
            ]
            .spacing(8)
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

    fn render_progress_popup(
        &self,
        title: String,
        label: String,
        progress: f32,
        pulse: f32,
    ) -> Element<'_, Message> {
        let clamped = progress.clamp(0.0, 1.0);
        let filled_portions = (clamped * 1000.0).round() as u16;
        let empty_portions = 1000_u16.saturating_sub(filled_portions);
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
                text(title).size(16).font(semibold()),
                text(localize(&label))
                    .size(12)
                    .style(faded(0.78))
                    .width(Fill),
                iced::widget::Space::new().height(Fill),
                row![
                    progress_bar,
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

    fn operation_popup_view(&self, id: window::Id) -> Element<'_, Message> {
        let entry = self.progress_popups.get(&id);
        let (title, label, progress) = entry
            .map(|entry| &entry.state)
            .and_then(|state| {
                state.lock().ok().map(|s| {
                    let frac = if s.indeterminate {
                        0.5
                    } else {
                        s.step as f32 / s.total_steps.max(1) as f32
                    };
                    (s.title.clone(), s.label.clone(), frac)
                })
            })
            .unwrap_or_else(|| (String::new(), String::new(), 0.0));
        let pulse = entry.map_or(0.0, |entry| {
            let t = entry.started;
            0.5 + 0.5 * (self.now.duration_since(t).as_secs_f32() * 4.0).sin()
        });
        self.render_progress_popup(title, label, progress, pulse)
    }

    fn launch_popup_view(&self) -> Element<'_, Message> {
        let step = self
            .launch_progress
            .as_ref()
            .and_then(|progress| progress.lock().ok().map(|progress| progress.step))
            .unwrap_or(0);
        let progress = step as f32 / (LAUNCH_STEPS.len() - 1) as f32;
        let pulse = self.launch_started.map_or(0.0, |t| {
            0.5 + 0.5 * (self.now.duration_since(t).as_secs_f32() * 4.0).sin()
        });
        self.render_progress_popup(
            lang("launch.progress.preparing_minecraft"),
            self.status.clone(),
            progress,
            pulse,
        )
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
            text(lang("app.name.catstrolith")).size(22).font(semibold()),
            text(localize(&self.name))
                .size(16)
                .font(semibold())
                .style(move |_: &Theme| text::Style {
                    color: Some(Color::from_rgba8(0x73, 0x73, 0x73, content_p)),
                }),
            mouse_area(
                container(text(lang("ui.placeholder.empty")))
                    .width(Fill)
                    .height(Fill)
            )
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
            self.nav_button("Discover", explore_icon, sidebar_p),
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

        let account_popup: Element<'_, Message> = if let Some((_, p)) =
            self.account_presence.visible(now)
        {
            let mut accounts = column![
                row![
                    text(lang("account.section.accounts"))
                        .size(16)
                        .font(semibold())
                        .style(faded(p))
                        .width(Fill),
                    button(
                        row![
                            svg(svg::Handle::from_memory(MICROSOFT_ICON))
                                .width(16)
                                .height(16),
                            text(lang("account.action.sign_in_short")).font(quicksand()),
                        ]
                        .spacing(6)
                        .align_y(Center),
                    )
                    .padding([6, 9])
                    .on_press(Message::MicrosoftSignIn)
                    .style(styles::faded_button(styles::primary_button, p)),
                ]
                .align_y(Center),
            ]
            .spacing(8);
            for (i, account) in self.accounts.iter().enumerate() {
                let account_avatar: Element<'_, Message> =
                    if let Some(head) = self.account_heads.get(&appearance::account_key(account)) {
                        image(head.clone())
                            .width(28)
                            .height(28)
                            .content_fit(ContentFit::Contain)
                            .filter_method(image::FilterMethod::Nearest)
                            .into()
                    } else {
                        text(account.name.chars().next().unwrap_or('?').to_string())
                            .size(16)
                            .font(semibold())
                            .into()
                    };
                accounts = accounts.push(
                    button(
                        row![account_avatar, text(&account.name).size(14)]
                            .spacing(10)
                            .align_y(Center),
                    )
                    .width(Fill)
                    .padding([6, 8])
                    .on_press(Message::SelectAccount(i))
                    .style(styles::faded_button(styles::sidebar, p)),
                );
            }
            if let Some(code) = &self.device_prompt {
                accounts = accounts.push(text(langf("auth.prompt.enter_code", &[("code", code)])));
            }
            if !self.status.is_empty() {
                accounts = accounts.push(text(localize(&self.status)).size(13));
            }
            opaque(
                container(accounts)
                    .width(280)
                    .padding(12)
                    .style(styles::faded_container(styles::popup, p)),
            )
        } else {
            container(text(lang("ui.placeholder.empty"))).into()
        };

        let stretch = (tab_index(&self.name) as f32 - indicator_pos)
            .abs()
            .min(1.0)
            * 18.0;
        let indicator_y = indicator_pos * (NAV_BUTTON_HEIGHT + NAV_SPACING) + 10.0 - stretch / 2.0;
        let indicator = container(
            container(text(lang("ui.placeholder.empty")))
                .width(3)
                .height(24.0 + stretch)
                .style(move |_: &Theme| container::Style {
                    background: Some(accent_color.into()),
                    border: iced::border::rounded(2),
                    ..container::Style::default()
                }),
        )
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
            "Appearance" => ("page.appearance.title", "page.appearance.hint"),
            "Discover" => ("page.discover.title", "page.discover.hint"),
            "Configuration" => ("page.configuration.title", "page.configuration.hint"),
            _ => ("nav.tab.play", "page.play.hint"),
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
            let mut quick_list = column![].spacing(15).width(Fill);
            for &index in &quick_instances {
                let instance = &self.instances[index];
                let menu_p = self
                    .menu_presence
                    .visible(now)
                    .filter(|(target, _)| **target == (index, true))
                    .map(|(_, p)| p);
                let quick_menu_open = menu_p.is_some();
                let menu_p = menu_p.unwrap_or(0.0);
                let update_instance_button: Element<'_, Message> = if instance.imported {
                    button(text(lang("instance.action.update")))
                        .width(Fill)
                        .height(26)
                        .padding([2, 8])
                        .on_press(Message::UpdateInstance(index))
                        .style(styles::faded_button(styles::instance_menu_button, menu_p))
                        .into()
                } else {
                    Space::new().into()
                };
                let quick_menu: Element<'_, Message> = if quick_menu_open {
                    container(
                        column![
                            button(text(lang("instance.action.change_icon")))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::ChooseInstanceIcon(index))
                                .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                            button(text(lang("instance.action.change_name")))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::ChangeInstanceName(index))
                                .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                            button(text(lang("instance.action.open_folder")).size(14))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::OpenInstanceFolder(index))
                                .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                            button(text(lang("instance.action.export")))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::AskExportInstance(index))
                                .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                            update_instance_button,
                            button(text(lang("instance.action.delete")))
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
                    container(text(lang("ui.placeholder.empty"))).into()
                };
                if quick_menu_open {
                    let right_padding = (sidebar_width + 24.0 + 47.0).max(0.0);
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
                            image(self.icon_for(instance))
                                .width(38)
                                .height(38)
                                .border_radius(10.0),
                            column![
                                text(&instance.name).size(15).font(semibold()),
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
                    .height(54)
                    .align_y(Center),
                )
                .width(Fill)
                .height(60)
                .padding(Padding {
                    top: 3.0,
                    right: 12.6,
                    bottom: 3.0,
                    left: 12.6,
                })
                .style(styles::quick_play_tile(quick_hover));
                quick_list = quick_list.push(
                    mouse_area(tile)
                        .on_enter(Message::CardHover(quick_key.clone(), true))
                        .on_exit(Message::CardHover(quick_key, false)),
                );
            }
            let quick_section: Element<'_, Message> = if quick_instances.is_empty() {
                text(lang("instance.empty.launch_to_see"))
                    .size(13)
                    .style(faded(0.65))
                    .into()
            } else {
                quick_list.into()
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
                    let mut items = column![
                        button(text(lang("instance.action.change_icon")))
                            .width(Fill)
                            .height(26)
                            .padding([2, 8])
                            .on_press(Message::ChooseInstanceIcon(index))
                            .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                        button(text(lang("instance.action.change_name")))
                            .width(Fill)
                            .height(26)
                            .padding([2, 8])
                            .on_press(Message::ChangeInstanceName(index))
                            .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                        button(text(lang("instance.action.open_folder")).size(14))
                            .width(Fill)
                            .height(26)
                            .padding([2, 8])
                            .on_press(Message::OpenInstanceFolder(index))
                            .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                        button(text(lang("instance.action.export")))
                            .width(Fill)
                            .height(26)
                            .padding([2, 8])
                            .on_press(Message::AskExportInstance(index))
                            .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                    ]
                    .spacing(3);
                    if instance.imported {
                        items = items.push(
                            button(text(lang("instance.action.update")))
                                .width(Fill)
                                .height(26)
                                .padding([2, 8])
                                .on_press(Message::UpdateInstance(index))
                                .style(styles::faded_button(styles::instance_menu_button, menu_p)),
                        );
                    }
                    items = items.push(
                        button(text(lang("instance.action.delete")))
                            .width(Fill)
                            .height(26)
                            .padding([2, 8])
                            .on_press(Message::AskDeleteInstance(index))
                            .style(styles::faded_button(styles::instance_menu_delete, menu_p)),
                    );
                    container(items)
                        .width(186)
                        .padding(5)
                        .style(styles::faded_container(styles::popup, menu_p))
                        .into()
                } else {
                    container(text(lang("ui.placeholder.empty"))).into()
                };
                let menu_overlay: Element<'_, Message> = if menu.is_some() {
                    float(
                        container(opaque(instance_menu))
                            .padding(
                                Padding::new(0.0)
                                    .bottom(70.0 + 10.0 * (1.0 - menu_p))
                                    .right(7.0),
                            )
                            .width(Fill)
                            .align_x(Right)
                            .align_y(Bottom),
                    )
                    .scale(1.0001)
                    .into()
                } else {
                    Space::new().into()
                };
                let card = container(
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
                                        text(lang("nav.tab.play"))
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
                )
                .width(Fill)
                .height(tile_size + 108.0)
                .style(styles::library_card_animated(card_p, hover));
                let card = stack![card, menu_overlay]
                    .width(Fill)
                    .height(tile_size + 108.0);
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
                            text(lang("instance.empty.title"))
                                .size(16)
                                .font(semibold())
                                .style(faded(content_p)),
                            text(lang("instance.empty.hint"))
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
                            button(
                                text(lang("instance.section.quick_play"))
                                    .size(25)
                                    .font(semibold()),
                            )
                            .on_press(Message::ToggleQuickPlay)
                            .padding(0)
                            .style(styles::text_tab(!self.quick_play_collapsed)),
                        ]
                        .spacing(12);
                        if !self.quick_play_collapsed {
                            library = library.push(quick_section);
                        }
                        library = library.push(
                            row![
                                text(lang("nav.tab.library")).size(25).font(semibold()),
                                iced::widget::Space::new().width(Fill),
                                button(
                                    text(if self.importing {
                                        lang("import.status.importing")
                                    } else {
                                        lang("import.action.instance")
                                    })
                                    .font(quicksand())
                                )
                                .on_press_maybe(
                                    (!self.importing).then_some(Message::ChooseImportPack)
                                )
                                .padding([9, 16])
                                .style(styles::secondary_button),
                                button(
                                    text(lang("instance.action.create_button")).font(quicksand())
                                )
                                .on_press(Message::OpenCreateInstance)
                                .style(styles::primary_button),
                            ]
                            .align_y(Center)
                            .spacing(8),
                        );
                        if !self.import_status.is_empty() {
                            library = library.push(
                                text(localize(&self.import_status))
                                    .size(12)
                                    .style(faded(0.8)),
                            );
                        }
                        library.push(library_rows).spacing(12).width(Fill)
                    })
                    .width(Fill)
                    .padding(24),
                ]
                .spacing(0)
                .width(Fill),
            )
            .id(iced::widget::Id::new("instance-library"))
            .on_scroll(|viewport| scroll_changed("instance-library", viewport))
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::hidden(),
            ))
            .height(Fill)
            .into()
        } else if self.name == "Discover" {
            let instance_names = self
                .instances
                .iter()
                .map(|instance| instance.name.clone())
                .collect::<Vec<_>>();
            let selected_instance = self
                .mod_target_instance
                .as_deref()
                .and_then(|name| self.instances.iter().find(|instance| instance.name == name));
            let can_install = selected_instance.is_some_and(|instance| {
                self.mod_project_type != mod_browser::ProjectType::Mod
                    || instance.loader != "Vanilla"
            });
            let dependency_section: Option<Element<'_, Message>> = if self.mod_project_type
                == mod_browser::ProjectType::Mod
                && self.mod_dependency_suggestions.iter().any(|dependency| {
                    selected_instance.map_or(true, |instance| {
                        installed_mod_file(&instance.name, dependency).is_none()
                    })
                }) {
                let mut dependencies = column![
                    text(lang("mod.section.required_dependencies"))
                        .size(26)
                        .font(semibold()),
                ]
                .spacing(10);
                for dependency in self.mod_dependency_suggestions.iter().filter(|dependency| {
                    selected_instance.map_or(true, |instance| {
                        installed_mod_file(&instance.name, dependency).is_none()
                    })
                }) {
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
                                    text(langf(
                                        "mod.status.dependency_required",
                                        &[("source", &dependency.source.label())]
                                    ))
                                    .size(12)
                                    .style(faded(0.68)),
                                ]
                                .spacing(4)
                                .width(Fill),
                                button(text(lang("mod.action.view")))
                                    .on_press(Message::OpenModPage(dependency.page_url.clone()))
                                    .style(styles::secondary_button),
                                button(text(lang("mod.action.add_dependency")).font(quicksand()))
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
                let installed_file = (self.mod_project_type == mod_browser::ProjectType::Mod)
                    .then(|| {
                        selected_instance.and_then(|instance| {
                            self.mod_installed_files
                                .get(&install_key)
                                .map(|file_name| {
                                    app_instance_dir(&instance.name)
                                        .join("mods")
                                        .join(file_name)
                                })
                                .or_else(|| installed_mod_file(&instance.name, project))
                        })
                    })
                    .flatten();
                let has_update = self.mod_update_keys.contains(&install_key);
                let icon = self
                    .mod_icon_cache
                    .get(&install_key)
                    .cloned()
                    .unwrap_or_else(|| self.instance_icon.clone());
                let install_label = if self.mod_installing.as_deref() == Some(&install_key) {
                    lang("mod.status.installing")
                } else if installed_file.is_some() && has_update {
                    lang("mod.action.update")
                } else if installed_file.is_some() {
                    lang("mod.action.uninstall")
                } else {
                    match self.mod_project_type {
                        mod_browser::ProjectType::Mod => lang("mod.action.add_to_instance"),
                        mod_browser::ProjectType::Modpack => lang("mod.action.install_modpack"),
                        mod_browser::ProjectType::Resourcepack => {
                            lang("mod.action.install_resourcepack")
                        }
                        mod_browser::ProjectType::Shaderpack => {
                            lang("mod.action.install_shaderpack")
                        }
                    }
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
                                text(langf(
                                    "mod.info.author_downloads",
                                    &[
                                        ("author", &project.author),
                                        ("count", &project.downloads.to_string()),
                                    ]
                                ))
                                .size(12)
                                .style(faded(p * 0.65)),
                                text(&project.description).size(13).style(faded(p * 0.8)),
                            ]
                            .spacing(5)
                            .width(Fill),
                            row![
                                button(text(langf(
                                    "mod.action.view_type",
                                    &[("type", &self.mod_project_type.singular())]
                                )))
                                .on_press(Message::OpenModPage(project.page_url.clone()))
                                .style(styles::faded_button(styles::secondary_button, p)),
                                button(text(install_label).font(quicksand()))
                                    .on_press_maybe(if let Some(path) = &installed_file {
                                        if has_update {
                                            (can_install && self.mod_installing.is_none())
                                                .then(|| Message::InstallMod(project.clone()))
                                        } else {
                                            path.file_name().map(|name| {
                                                Message::UninstallDiscoveredMod(
                                                    name.to_string_lossy().into_owned(),
                                                )
                                            })
                                        }
                                    } else {
                                        (can_install && self.mod_installing.is_none())
                                            .then(|| Message::InstallMod(project.clone()))
                                    })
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
                results = results.push(
                    text(langf(
                        "mod.status.searching_type",
                        &[("type", &self.mod_project_type.label())],
                    ))
                    .size(13),
                );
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
                results = results.push(
                    text(langf(
                        "mod.status.no_type_found",
                        &[("type", &self.mod_project_type.label().to_lowercase())],
                    ))
                    .size(13),
                );
            }
            let search_placeholder = langf(
                "mod.action.search_type",
                &[("type", &self.mod_project_type.label().to_lowercase())],
            );
            let selectors = row![
                column![
                    text("Mod type").size(11).style(faded(0.65)),
                    pick_list(
                        vec![
                            mod_browser::ProjectType::Mod,
                            mod_browser::ProjectType::Modpack,
                            mod_browser::ProjectType::Resourcepack,
                            mod_browser::ProjectType::Shaderpack,
                        ],
                        Some(self.mod_project_type),
                        Message::ModProjectTypeChanged,
                    )
                    .padding(9)
                    .style(styles::picker)
                    .menu_style(styles::menu)
                    .width(170),
                ]
                .spacing(4),
                column![
                    text("Instance").size(11).style(faded(0.65)),
                    pick_list(
                        instance_names,
                        self.mod_target_instance.clone(),
                        Message::ModTargetInstanceChanged,
                    )
                    .placeholder(lang("instance.action.select"))
                    .padding(9)
                    .style(styles::picker)
                    .menu_style(styles::menu)
                    .width(200),
                ]
                .spacing(4),
                column![
                    text("Mod distributor").size(11).style(faded(0.65)),
                    pick_list(
                        vec![mod_browser::Source::Modrinth, mod_browser::Source::CurseForge],
                        Some(self.mod_distributor),
                        Message::ModDistributorChanged,
                    )
                    .padding(9)
                    .style(styles::picker)
                    .menu_style(styles::menu)
                    .width(190),
                ]
                .spacing(4),
            ]
            .spacing(10)
            .align_y(Center);
            let filters = row![
                    text_input(&search_placeholder, &self.mod_search_query)
                        .on_input(Message::ModSearchQueryChanged)
                        .padding(9)
                        .style(styles::input)
                        .on_submit(Message::SearchMods)
                        .width(Fill),
                    button(text(lang("ui.action.search")).font(quicksand()))
                        .on_press(Message::SearchMods)
                        .style(styles::primary_button),
                ]
                .spacing(10)
                .align_y(Center);
            let mut mod_page = column![
                row![
                    button(text(lang("mod.tab.browse")))
                        .on_press(Message::DiscoverInstalledViewChanged(false))
                        .style(styles::text_tab(!self.discover_installed_view)),
                    button(text(lang("mod.tab.installed")))
                        .on_press(Message::DiscoverInstalledViewChanged(true))
                        .style(styles::text_tab(self.discover_installed_view)),
                    button(text("Filters and Instance"))
                        .on_press(Message::ToggleDiscoverFilters)
                        .style(styles::text_tab(self.discover_filters_open)),
                ]
                .spacing(8),
            ]
            .spacing(12);
            if self.discover_filters_open || self.discover_filters_anim.is_animating(now) {
                let filters_p = self
                    .discover_filters_anim
                    .interpolate(0.0, 1.0, now);
                mod_page = mod_page.push(
                    container(selectors)
                        .width(Fill)
                        .padding(
                            Padding::new(10.0)
                                .top(10.0 + 8.0 * (1.0 - filters_p)),
                        )
                        .style(styles::faded_container(
                            styles::library_card,
                            filters_p,
                        )),
                );
            }
            mod_page = mod_page.push(filters);
            if self.mod_project_type == mod_browser::ProjectType::Mod
                && selected_instance.is_some_and(|instance| instance.loader == "Fabric")
                && !self.fabric_api_installed
            {
                mod_page = mod_page.push(
                    container(
                        row![
                            column![
                                text(lang("mod.fabric_api.not_installed"))
                                    .size(15)
                                    .font(semibold()),
                                text(lang("mod.fabric_api.description"))
                                    .size(12)
                                    .style(faded(0.7)),
                            ]
                            .spacing(4)
                            .width(Fill),
                            button(text(lang("mod.action.view")))
                                .on_press(Message::OpenModPage(format!(
                                    "https://modrinth.com/mod/{FABRIC_API_PROJECT_ID}"
                                )))
                                .style(styles::secondary_button),
                            button(text(lang("mod.fabric_api.action_add")).font(quicksand()))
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
                    text(lang("mod.hint.choose_modded_instance"))
                        .size(13)
                        .style(faded(0.7)),
                );
            }
            if self.discover_installed_view {
                let mut installed = column![].spacing(8);
                if let Some(instance) = selected_instance {
                    let files = std::fs::read_dir(app_instance_dir(&instance.name).join("mods"))
                        .ok()
                        .into_iter()
                        .flatten()
                        .flatten()
                        .filter_map(|entry| {
                            let path = entry.path();
                            let is_jar = path
                                .extension()
                                .and_then(|ext| ext.to_str())
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("jar"));
                            if is_jar {
                                Some(path.file_name()?.to_string_lossy().into_owned())
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>();
                    if files.is_empty() {
                        installed =
                            installed.push(text(lang("mod.status.no_installed_mods")).size(13));
                    }
                    for (i, file_name) in files.into_iter().enumerate() {
                        let p = ((results_p - 0.08 * i.min(5) as f32) / 0.6).clamp(0.0, 1.0);
                        let display = self.installed_mod_display_cache.get(&file_name);
                        let name = display
                            .map(|item| item.name.clone())
                            .unwrap_or_else(|| file_name.clone());
                        let mut mod_row = row![].spacing(12).align_y(Center);
                        if let Some(icon) = display.and_then(|item| item.icon.clone()) {
                            mod_row = mod_row.push(
                                image(icon)
                                    .width(40)
                                    .height(40)
                                    .content_fit(ContentFit::Contain)
                                    .opacity(p),
                            );
                        }
                        mod_row = mod_row.push(text(name).size(14).width(Fill).style(faded(p)));
                        installed = installed.push(
                            container(
                                mod_row.push(
                                    button(text(lang("mod.action.uninstall")))
                                        .on_press(Message::UninstallDiscoveredMod(
                                            file_name.clone(),
                                        ))
                                        .style(styles::secondary_button),
                                ),
                            )
                            .width(Fill)
                            .padding(10)
                            .style(styles::library_card_animated(p, 0.0)),
                        );
                    }
                } else {
                    installed =
                        installed.push(text(lang("mod.hint.create_instance_first")).size(13));
                }
                mod_page = mod_page.push(
                    scrollable(installed)
                        .id(iced::widget::Id::new("discover-installed"))
                        .on_scroll(|viewport| scroll_changed("discover-installed", viewport))
                        .direction(thin_vertical_scrollbar())
                        .height(Fill)
                        .style(styles::scrollable_style),
                );
                mod_page.into()
            } else {
                if !self.mod_search_error.is_empty() {
                    mod_page = mod_page.push(
                        text(localize(&self.mod_search_error))
                            .size(12)
                            .style(faded(0.75)),
                    );
                }
                if !self.mod_install_status.is_empty() {
                    mod_page = mod_page.push(text(localize(&self.mod_install_status)).size(13));
                }
                if let Some(dependency_section) = dependency_section {
                    mod_page = mod_page.push(dependency_section);
                }
                mod_page
                    .push(
                        scrollable(results)
                            .id(iced::widget::Id::new("discover-results"))
                            .on_scroll(|viewport| scroll_changed("discover-results", viewport))
                            .direction(thin_vertical_scrollbar())
                            .height(Fill)
                            .style(styles::scrollable_style),
                    )
                    .into()
            }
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
            let java_label = if self.settings.install_java_if_missing {
                "Yes"
            } else {
                "No"
            };
            let sync_label = if self.settings.synchronize_servers {
                "Yes"
            } else {
                "No"
            };
            let mut settings_page = column![
                container(
                    row![
                        column![
                            text(lang("settings.launch.hide_to_tray"))
                                .size(15)
                                .font(semibold()),
                            text(lang("settings.launch.hide_to_tray_hint"))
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
                            text(lang("settings.appearance.theme"))
                                .size(15)
                                .font(semibold()),
                            text(lang("settings.appearance.theme_hint"))
                                .size(12)
                                .style(faded(0.65)),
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
                            text(lang("settings.memory.allocated_ram"))
                                .size(15)
                                .font(semibold()),
                            text(lang("settings.memory.allocated_ram_hint"))
                                .size(12)
                                .style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        text_input(&lang("settings.memory.default_mb"), &self.ram_input)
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
                            text(lang("settings.java.install_if_needed"))
                                .size(15)
                                .font(semibold()),
                            text(lang("settings.java.install_if_needed_hint"))
                                .size(12)
                                .style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        toggler(self.settings.install_java_if_missing)
                            .label(java_label)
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
                            text(lang("settings.launch.open_console"))
                                .size(15)
                                .font(semibold()),
                            text(lang("settings.launch.open_console_hint"))
                                .size(12)
                                .style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        toggler(self.settings.open_console_on_launch)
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
                            text(lang("settings.sync.enabled"))
                                .size(15)
                                .font(semibold()),
                            text(lang("settings.sync.enabled_hint"))
                                .size(12)
                                .style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        toggler(self.settings.synchronize_servers)
                            .label(sync_label)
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
                            text(lang("import.section.title")).size(15).font(semibold()),
                            text(lang("import.section.hint"))
                                .size(12)
                                .style(faded(0.65)),
                        ]
                        .spacing(4)
                        .width(Fill),
                        button(
                            text(if self.importing {
                                lang("import.status.importing")
                            } else {
                                lang("import.action.choose_folder")
                            })
                            .font(quicksand())
                        )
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
                settings_page = settings_page.push(
                    text(localize(&self.import_status))
                        .size(12)
                        .style(faded(0.8)),
                );
            }
            if !self.settings_error.is_empty() {
                settings_page = settings_page.push(text(localize(&self.settings_error)).size(12));
            }
            scrollable(settings_page)
                .id(iced::widget::Id::new("configuration"))
                .on_scroll(|viewport| scroll_changed("configuration", viewport))
                .direction(thin_vertical_scrollbar())
                .height(Fill)
                .style(styles::scrollable_style)
                .into()
        } else if self.name == "Appearance" {
            let active_uuid = self
                .active_account
                .and_then(|i| self.accounts.get(i))
                .and_then(|acc| acc.uuid.as_deref())
                .map(appearance::format_laby_uuid);

            let laby_cache = active_uuid
                .as_deref()
                .and_then(|uuid| self.laby_history_by_uuid.get(uuid));

            let laby_credit: Element<'_, Message> = if let Some(uuid) = active_uuid.clone() {
                button(
                    text("Skin history by laby.net ↗")
                        .size(12)
                        .style(faded(0.65)),
                )
                .on_press(Message::OpenLabyProfile(uuid))
                .padding([4, 8])
                .style(styles::titlebar_button)
                .into()
            } else {
                text("Skin history by laby.net")
                    .size(12)
                    .style(faded(0.5))
                    .into()
            };

            let header = row![
                text(lang("skin.section.customize"))
                    .size(25)
                    .font(semibold())
                    .style(faded(content_p))
                    .width(Fill),
                laby_credit,
                button(
                    text(if self.skin_uploading {
                        lang("skin.status.uploading_short")
                    } else {
                        lang("skin.action.upload_new")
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
            match active_uuid {
                None => {
                    skin_grid = skin_grid.push(
                        container(
                            text("Sign in with a Microsoft account to view your skin history.")
                                .size(13)
                                .style(faded(0.6)),
                        )
                        .width(Fill)
                        .padding(20)
                        .style(styles::library_card),
                    );
                }
                Some(_) => match laby_cache {
                    None => {
                        skin_grid = skin_grid.push(
                            container(
                                text("Loading skin history from laby.net…")
                                    .size(13)
                                    .style(faded(0.6)),
                            )
                            .width(Fill)
                            .padding(20)
                            .style(styles::library_card),
                        );
                    }
                    Some(cache) if cache.loading && cache.entries.is_empty() => {
                        skin_grid = skin_grid.push(
                            container(
                                text("Loading skin history from laby.net…")
                                    .size(13)
                                    .style(faded(0.6)),
                            )
                            .width(Fill)
                            .padding(20)
                            .style(styles::library_card),
                        );
                    }
                    Some(cache) if cache.entries.is_empty() => {
                        if let Some(ref err) = cache.error {
                            skin_grid = skin_grid.push(
                                container(text(err.clone()).size(13).style(|_: &Theme| {
                                    text::Style {
                                        color: Some(Color::from_rgba8(255, 110, 115, 1.0)),
                                    }
                                }))
                                .width(Fill)
                                .padding(20)
                                .style(styles::library_card),
                            );
                        } else {
                            skin_grid = skin_grid.push(
                                container(
                                    text("No skin history found on laby.net for this account.")
                                        .size(13)
                                        .style(faded(0.6)),
                                )
                                .width(Fill)
                                .padding(20)
                                .style(styles::library_card),
                            );
                        }
                    }
                    Some(cache) => {
                        if let Some(ref err) = cache.error {
                            skin_grid =
                                skin_grid.push(text(err.clone()).size(12).style(|_: &Theme| {
                                    text::Style {
                                        color: Some(Color::from_rgba8(255, 110, 115, 1.0)),
                                    }
                                }));
                        }
                        let mut current_row = row![].spacing(10).width(Fill);
                        let mut count = 0;
                        for entry in &cache.entries {
                            let is_active = entry.active;
                            let preview_widget: Element<'_, Message> = if let Some(handle) =
                                self.laby_skin_previews.get(&entry.image_hash)
                            {
                                image(handle.clone())
                                    .width(Fill)
                                    .height(112)
                                    .content_fit(ContentFit::Contain)
                                    .into()
                            } else {
                                container(text("Loading…").size(11).style(faded(0.5)))
                                    .width(Fill)
                                    .height(112)
                                    .center_x(Fill)
                                    .center_y(112)
                                    .into()
                            };
                            let date_label = entry
                                .last_seen_at
                                .as_deref()
                                .map(appearance::format_laby_date)
                                .unwrap_or_else(|| "Unknown date".into());
                            let model_label = if entry.slim_skin { "Slim" } else { "Classic" };
                            let mut meta_row = row![
                                text(date_label).size(11).style(faded(0.8)),
                                text("·").size(11).style(faded(0.4)),
                                text(model_label).size(11).style(faded(0.55)),
                            ]
                            .spacing(4)
                            .align_y(Center);
                            if is_active {
                                meta_row = meta_row.push(
                                    container(text("Active").size(10).font(semibold()).style(
                                        |theme: &Theme| text::Style {
                                            color: Some(theme.palette().primary),
                                        },
                                    ))
                                    .padding([1, 5]),
                                );
                            }
                            let tile = container(
                                button(
                                    column![preview_widget, meta_row].spacing(4).align_x(Center),
                                )
                                .on_press(Message::UseLabySkin(entry.clone()))
                                .padding(0)
                                .width(Fill)
                                .style(styles::titlebar_button),
                            )
                            .padding(10)
                            .width(Length::FillPortion(1))
                            .style(move |theme| {
                                let s = styles::skin_card(is_active)(
                                    theme,
                                    iced::widget::button::Status::Active,
                                );
                                container::Style {
                                    background: s.background,
                                    border: s.border,
                                    text_color: Some(s.text_color),
                                    ..container::Style::default()
                                }
                            });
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
                                current_row =
                                    current_row.push(Space::new().width(Length::FillPortion(1)));
                            }
                            skin_grid = skin_grid.push(current_row);
                        }
                    }
                },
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
                    text(lang("skin.preview.drag_hint"))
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
                container(
                    scrollable(skin_grid)
                        .id(iced::widget::Id::new("skin-grid"))
                        .on_scroll(|viewport| scroll_changed("skin-grid", viewport))
                        .direction(thin_vertical_scrollbar())
                        .height(395)
                        .style(styles::scrollable_style),
                )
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
                text_input(&lang("username.field.placeholder"), &self.name_draft)
                    .on_input(Message::NameDraftChanged)
                    .on_submit(Message::SubmitNameChange)
                    .padding(10)
                    .style(styles::input)
                    .width(Fill)
            } else {
                text_input(&lang("username.status.locked"), &self.name_draft)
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
                    None => lang("username.error.cooldown"),
                }
            } else if self.active_account.is_some() {
                lang("username.hint.press_enter")
            } else {
                lang("username.error.sign_in_required")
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
                    text(lang("username.history.empty"))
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
                text(lang("username.dialog.title"))
                    .size(25)
                    .font(semibold())
                    .style(faded(content_p)),
                centered_name_row,
                container(text(cooldown_hint).size(12).style(faded(0.55)))
                    .width(Fill)
                    .center_x(Fill),
                container(
                    text(lang("username.history.hint"))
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
                    container(text(localize(&self.appearance_error)).size(12).style(
                        |_: &Theme| text::Style {
                            color: Some(Color::from_rgba8(255, 110, 115, 1.0)),
                        },
                    ))
                    .width(Fill)
                    .center_x(Fill),
                );
            } else if !self.appearance_status.is_empty() {
                page_col = page_col.push(
                    container(
                        text(localize(&self.appearance_status))
                            .size(12)
                            .style(faded(0.75)),
                    )
                    .width(Fill)
                    .center_x(Fill),
                );
            }

            scrollable(page_col)
                .id(iced::widget::Id::new("appearance-page"))
                .on_scroll(|viewport| scroll_changed("appearance-page", viewport))
                .direction(thin_vertical_scrollbar())
                .height(Fill)
                .style(styles::scrollable_style)
                .into()
        } else {
            column![
                text(lang(title))
                    .size(22)
                    .font(semibold())
                    .style(faded(content_p)),
                text(lang(hint)).size(30).style(faded(content_p * 0.6))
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
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba8(17, 19, 24, 1.0))),
                border: iced::Border {
                    radius: radius.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            }),
        )
        .on_press(Message::DismissPopups);

        let outline = container(text(lang("ui.placeholder.empty")))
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
                container(text(lang("ui.placeholder.empty")))
                    .width(Fill)
                    .height(Fill)
                    .into()
            };
        let create_overlay: Element<'_, Message> = if let Some((_, p)) =
            self.create_presence.visible(now)
        {
            let version_options = if self.versions.is_empty() {
                vec!["latest".to_string()]
            } else {
                self.versions.clone()
            };
            let loader_options = ["Vanilla", "Forge", "Fabric", "NeoForge", "Quilt"]
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            let loader_version_options = self.available_loader_versions.clone();
            let minecraft_version_label = self
                .selected_draft_minecraft_version()
                .map(|version| {
                    if version == "latest" {
                        self.versions.first().cloned().unwrap_or(version)
                    } else {
                        version
                    }
                })
                .unwrap_or_else(|| "latest".into());
            let recommended =
                recommended_mods::lookup(&self.draft_loader, &minecraft_version_label);
            let no_recommendations = recommended.is_none();
            let optional_available = recommended
                .as_ref()
                .is_some_and(|list| !list.optional.is_empty());
            let resolved_names =
                self.recommended_names
                    .as_ref()
                    .filter(|(loader, version, _, _)| {
                        loader == &self.draft_loader && version == &minecraft_version_label
                    });
            let essential_names = resolved_names
                .map(|(_, _, essential, _)| essential.as_slice())
                .unwrap_or(&[]);
            let optional_names = resolved_names
                .map(|(_, _, _, optional)| optional.as_slice())
                .unwrap_or(&[]);
            let essential_panel: Element<'_, Message> = if essential_names.is_empty() {
                let message = if recommended
                    .as_ref()
                    .is_some_and(|list| !list.essential.is_empty())
                {
                    "Loading mod names…"
                } else {
                    "No essential mods listed."
                };
                container(text(message).size(12))
                    .width(230)
                    .padding(10)
                    .style(styles::popup)
                    .into()
            } else {
                let items = essential_names.iter().fold(column![], |items, name| {
                    items.push(text(format!("• {name}")).size(12))
                });
                container(items.spacing(4))
                    .width(230)
                    .padding(10)
                    .style(styles::popup)
                    .into()
            };
            let optional_panel: Element<'_, Message> = if optional_names.is_empty() {
                let message = if optional_available {
                    "Loading mod names…"
                } else {
                    "No optional mods listed."
                };
                container(text(message).size(12))
                    .width(230)
                    .padding(10)
                    .style(styles::popup)
                    .into()
            } else {
                let items = optional_names.iter().fold(column![], |items, name| {
                    items.push(text(format!("• {name}")).size(12))
                });
                container(items.spacing(4))
                    .width(230)
                    .padding(10)
                    .style(styles::popup)
                    .into()
            };
            let valid = !self.draft_instance_name.trim().is_empty()
                && self.draft_instance_version.is_some()
                && (self.draft_loader == "Vanilla"
                    || (!self.loader_versions_loading
                        && self.loader_versions_error.is_none()
                        && !self.available_loader_versions.is_empty()
                        && self.draft_loader_version.is_some()));
            let loader_version_picker: Element<'_, Message> = if self.draft_loader == "Vanilla" {
                text(lang("username.history.not_used")).width(Fill).into()
            } else if self.loader_versions_loading {
                text(lang("version.status.loading")).width(Fill).into()
            } else if let Some(error) = &self.loader_versions_error {
                text(localize(error)).width(Fill).into()
            } else if self.available_loader_versions.is_empty() {
                text(langf(
                    "error.loader.no_versions",
                    &[("version", &minecraft_version_label)],
                ))
                .width(Fill)
                .into()
            } else {
                pick_list(
                    loader_version_options,
                    self.draft_loader_version.clone(),
                    Message::DraftLoaderVersionChanged,
                )
                .placeholder(lang("version.label.latest"))
                .padding(9)
                .style(styles::picker)
                .menu_style(styles::menu)
                .width(Fill)
                .into()
            };
            let modal = container(
                column![
                    text(lang("instance.dialog.create_title")).size(23).font(semibold()),
                    column![
                        text(lang("instance.field.name")).size(13),
                        text_input(&lang("instance.field.name_placeholder"), &self.draft_instance_name)
                            .on_input(Message::DraftInstanceNameChanged)
                            .padding(9)
                            .style(styles::input)
                            .width(Fill),
                    ]
                    .spacing(6),
                    column![
                        text(lang("instance.field.version")).size(13),
                        pick_list(
                            version_options,
                            self.selected_draft_minecraft_version(),
                            Message::DraftVersionChanged,
                        )
                        .placeholder(lang("version.label.latest"))
                        .padding(9)
                        .style(styles::picker)
                        .menu_style(styles::menu)
                        .width(Fill),
                    ]
                    .spacing(6),
                    column![
                        text(lang("instance.field.loader")).size(13),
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
                    if no_recommendations {
                        text("No mod list is defined for this loader and Minecraft version; both mod options are unavailable.").size(12)
                    } else { text(lang("ui.placeholder.empty")) },
                    row![
                        row![
                            toggler(self.add_essential_mods).label("Add Essential Mods")
                                .on_toggle_maybe((!no_recommendations).then_some(Message::AddEssentialModsChanged as fn(bool) -> Message)),
                            tooltip(text(" (?)").size(12), essential_panel, tooltip::Position::Bottom)
                                .delay(Duration::from_millis(100)).gap(6),
                        ].spacing(3).align_y(Center),
                        row![
                            toggler(self.add_optional_mods).label("Add Optional Mods")
                                .on_toggle_maybe(optional_available.then_some(Message::AddOptionalModsChanged as fn(bool) -> Message)),
                            tooltip(text(" (?)").size(12), optional_panel, tooltip::Position::Bottom)
                                .delay(Duration::from_millis(100)).gap(6),
                        ].spacing(3).align_y(Center),
                    ].spacing(18),
                    if self.create_error.is_empty() {
                        text(lang("ui.placeholder.empty"))
                    } else {
            text(localize(&self.create_error)).size(12)
                    },
                    row![
                        iced::widget::Space::new().width(Fill),
                        button(text(lang("ui.action.cancel")))
                            .on_press(Message::CancelCreateInstance)
                            .style(styles::faded_button(styles::secondary_button, p)),
                        button(text(lang("ui.action.create")).font(quicksand()))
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
            container(text(lang("ui.placeholder.empty"))).into()
        };
        let rename_overlay: Element<'_, Message> =
            if let Some((_, p)) = self.rename_presence.visible(now) {
                let valid = valid_instance_name(self.rename_draft.trim());
                let dialog = container(
                    column![
                        text(lang("instance.action.change_name"))
                            .size(22)
                            .font(semibold()),
                        text_input(&lang("instance.field.name"), &self.rename_draft)
                            .on_input(Message::RenameInstanceDraftChanged)
                            .padding(9)
                            .style(styles::input)
                            .width(Fill),
                        if self.rename_error.is_empty() {
                            text(lang("ui.placeholder.empty"))
                        } else {
                            text(localize(&self.rename_error)).size(12)
                        },
                        row![
                            iced::widget::Space::new().width(Fill),
                            button(text(lang("ui.action.cancel")))
                                .on_press(Message::CancelRenameInstance)
                                .style(styles::faded_button(styles::secondary_button, p)),
                            button(text(lang("ui.action.save")).font(quicksand()))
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
                container(text(lang("ui.placeholder.empty"))).into()
            };
        let delete_overlay: Element<'_, Message> =
            if let Some((instance_name, p)) = self.delete_presence.visible(now) {
                let dialog = container(
                    column![
                        text(lang("instance.dialog.delete_title"))
                            .size(22)
                            .font(semibold()),
                        text(langf(
                            "instance.dialog.delete_confirm",
                            &[("instance", &instance_name)]
                        ))
                        .size(14),
                        row![
                            iced::widget::Space::new().width(Fill),
                            button(text(lang("ui.action.cancel")))
                                .on_press(Message::CancelDeleteInstance)
                                .style(styles::faded_button(styles::secondary_button, p)),
                            button(text(lang("instance.action.delete")))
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
                container(text(lang("ui.placeholder.empty"))).into()
            };
        let export_overlay: Element<'_, Message> =
            if let Some((instance_name, p)) = self.export_presence.visible(now) {
                let dialog = container(
                    column![
                        text(lang("instance.dialog.export_title"))
                            .size(22)
                            .font(semibold()),
                        text(langf(
                            "instance.dialog.export_hint",
                            &[("instance", &instance_name)]
                        ))
                        .size(14),
                        row![
                            button(text(lang("export.format.mrpack")).font(quicksand()))
                                .width(Fill)
                                .on_press(Message::ChooseExportFormat(
                                    modpack_import::ExportFormat::Mrpack
                                ))
                                .style(styles::faded_button(styles::primary_button, p)),
                            button(text(lang("export.format.curseforge")).font(quicksand()))
                                .width(Fill)
                                .on_press(Message::ChooseExportFormat(
                                    modpack_import::ExportFormat::CurseForge
                                ))
                                .style(styles::faded_button(styles::secondary_button, p)),
                        ]
                        .spacing(10),
                        row![
                            iced::widget::Space::new().width(Fill),
                            button(text(lang("ui.action.cancel")))
                                .on_press(Message::CancelExportInstance)
                                .style(styles::faded_button(styles::secondary_button, p)),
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
                container(text(lang("ui.placeholder.empty"))).into()
            };
        let disclaimer_overlay: Element<'_, Message> = container(
            text(lang("app.disclaimer.unofficial"))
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
            export_overlay,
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
        mut skin: appearance::SavedSkin,
        bytes: &[u8],
        make_active: bool,
    ) {
        if skin.hash.is_none() {
            skin.hash = appearance::skin_bytes_hash(bytes);
        }

        let existing_idx = skin.hash.as_deref().and_then(|hash| {
            self.appearance
                .skins
                .iter()
                .position(|existing| existing.hash.as_deref() == Some(hash))
        });

        let active_id = if let Some(idx) = existing_idx {
            let existing = &mut self.appearance.skins[idx];
            if existing.url.is_none() && skin.url.is_some() {
                existing.url = skin.url.clone();
            }
            if !existing.custom_name && skin.custom_name {
                existing.name = skin.name.clone();
                existing.custom_name = true;
            }
            if skin.file != existing.file {
                let _ = std::fs::remove_file(appearance::skins_dir().join(&skin.file));
            }
            existing.id.clone()
        } else {
            if !skin.custom_name {
                skin.name = appearance::next_default_skin_name(&self.appearance.skins);
            }
            let id = skin.id.clone();
            self.appearance.skins.push(skin.clone());
            id
        };

        let slim_override = Some(skin.variant == "slim");
        if let Some(tex) = appearance::SkinTexture::from_png_bytes(bytes, slim_override) {
            let preview = appearance::render_skin_3d(
                &tex,
                108,
                132,
                appearance::DEFAULT_YAW,
                appearance::DEFAULT_PITCH,
            );
            self.skin_previews.insert(active_id.clone(), preview);
            if make_active {
                self.active_skin_texture = tex;
                self.rebuild_big_skin_preview();
            }
        }
        if make_active {
            self.appearance.active_skin_id = Some(active_id);
        }
        appearance::save_appearance(&self.appearance);
    }

    fn upload_skin_if_microsoft(
        &mut self,
        skin: Option<appearance::SavedSkin>,
        bytes: Vec<u8>,
    ) -> Task<Message> {
        let Some(index) = self.active_account else {
            self.appearance_status = lang("skin.status.saved_locally");
            return Task::none();
        };
        let account = &self.accounts[index];
        let Some(token) = account.token.clone() else {
            self.appearance_status = lang("skin.status.applied_locally");
            return Task::none();
        };
        let variant = skin
            .as_ref()
            .map(|s| s.variant.clone())
            .unwrap_or_else(|| "classic".into());
        self.skin_uploading = true;
        self.appearance_status = lang("skin.status.uploading");
        Task::perform(
            appearance::upload_skin_to_mojang(token, bytes, variant),
            move |res| Message::SkinUploaded(res.map(|()| (skin, lang("skin.status.uploaded")))),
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
        let uuid = account.uuid.clone();
        let profile_task =
            Task::perform(appearance::fetch_profile_skin(token.clone()), move |res| {
                Message::ProfileSkinLoaded(index, res)
            });
        let name_task = Task::perform(appearance::fetch_name_change_status(token), move |res| {
            Message::NameChangeStatusLoaded(index, res)
        });
        let laby_task = uuid
            .as_deref()
            .map(|u| self.maybe_fetch_laby_history(u))
            .unwrap_or_else(Task::none);
        Task::batch([profile_task, name_task, laby_task])
    }

    fn maybe_fetch_laby_history(&mut self, uuid: &str) -> Task<Message> {
        let key = appearance::format_laby_uuid(uuid);
        if key.is_empty() {
            return Task::none();
        }
        let now = Instant::now();
        let cache = self.laby_history_by_uuid.entry(key.clone()).or_default();
        if cache.loading {
            return Task::none();
        }
        if let Some(retry_at) = cache.retry_after {
            if now < retry_at {
                return Task::none();
            }
        }
        if let Some(fetched_at) = cache.fetched_at {
            if now.duration_since(fetched_at)
                < Duration::from_secs(appearance::LABY_HISTORY_CACHE_TTL_SECS)
            {
                return Task::none();
            }
        }
        cache.loading = true;
        Task::perform(
            appearance::fetch_laby_skin_history(key.clone()),
            move |res| Message::LabyHistoryLoaded(key, res),
        )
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
            "Katto" => iced::color!(0x8b70d6),
            "Amethyst" => iced::color!(0x9c68b3),
            _ => iced::color!(0x8b70d6),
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
                    text(lang(match label {
                        "Play" => "nav.tab.play",
                        "Appearance" => "nav.tab.appearance",
                        "Discover" => "nav.tab.discover",
                        "Configuration" => "nav.tab.configuration",
                        _ => "nav.tab.play",
                    }))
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

struct ConsoleLine {
    text: String,
    color: Color,
}

fn console_line_color(line: &str) -> Color {
    let lower = line.to_ascii_lowercase();
    if [
        "error",
        "failed",
        "failure",
        "exception",
        "fatal",
        "mismatch",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
        || lower.contains("known indicators")
    {
        Color::from_rgb8(255, 107, 107)
    } else if ["warning", "warn", "skipped", "deprecated"]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        Color::from_rgb8(255, 205, 86)
    } else if [
        "success",
        "downloaded",
        "installed",
        "imported",
        "no known malicious filenames",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        Color::from_rgb8(126, 220, 143)
    } else if ["info", "starting", "launching", "preparing", "analysis:"]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        Color::from_rgb8(125, 190, 255)
    } else if lower.contains("debug") || lower.contains("trace") {
        Color::from_rgb8(150, 160, 175)
    } else {
        Color::from_rgb8(220, 224, 232)
    }
}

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
    lines: Vec<ConsoleLine>,
    scroll_y: f32,
    viewport_height: f32,
    viewport_width: f32,
    modified: Option<std::time::SystemTime>,
    minimize_icon: svg::Handle,
    close_icon: svg::Handle,
}

impl ConsoleApp {
    fn reflow_lines(&mut self) {
        const MONOSPACE_CHAR_WIDTH: f32 = 8.0;
        if self.contents.is_empty() {
            self.lines.clear();
            return;
        }
        let columns = ((self.viewport_width / MONOSPACE_CHAR_WIDTH).floor() as usize).max(1);
        self.lines = self
            .contents
            .split('\n')
            .flat_map(|line| {
                let line = line.strip_suffix('\r').unwrap_or(line);
                if line.is_empty() {
                    return vec![ConsoleLine {
                        text: String::new(),
                        color: console_line_color(line),
                    }];
                }
                let chars = line.chars().collect::<Vec<_>>();
                let color = console_line_color(line);
                chars
                    .chunks(columns)
                    .map(|chunk| ConsoleLine {
                        text: chunk.iter().collect::<String>(),
                        color,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        if self.contents.ends_with('\n') {
            self.lines.pop();
        }
        let content_height = self.lines.len() as f32 * CONSOLE_LINE_HEIGHT;
        self.scroll_y = self
            .scroll_y
            .min((content_height - self.viewport_height).max(0.0));
    }

    fn update(&mut self, message: ConsoleMessage) -> Task<ConsoleMessage> {
        match message {
            ConsoleMessage::Refresh => {
                if let Ok(metadata) = std::fs::metadata(&self.log_path) {
                    let modified = metadata.modified().ok();
                    if modified != self.modified {
                        if let Ok(contents) = std::fs::read_to_string(&self.log_path) {
                            let old_content_height = self.lines.len() as f32 * CONSOLE_LINE_HEIGHT;
                            let was_at_bottom = self.scroll_y + self.viewport_height
                                >= old_content_height - CONSOLE_LINE_HEIGHT;
                            self.contents = contents;
                            self.reflow_lines();
                            if was_at_bottom {
                                self.scroll_y = (self.lines.len() as f32 * CONSOLE_LINE_HEIGHT
                                    - self.viewport_height)
                                    .max(0.0);
                            }
                            self.modified = modified;
                        }
                    }
                }
                Task::none()
            }
            ConsoleMessage::Scroll(viewport) => {
                self.scroll_y = viewport.absolute_offset().y;
                self.viewport_height = viewport.bounds().height;
                let width = viewport.bounds().width;
                if (self.viewport_width - width).abs() > 1.0 {
                    self.viewport_width = width;
                    self.reflow_lines();
                }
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
                self.viewport_height = (size.height - TITLEBAR_HEIGHT - 56.0).max(80.0);
                self.viewport_width = (size.width - 32.0).max(80.0);
                self.reflow_lines();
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
                            text(langf(
                                "console.title.window",
                                &[("instance", &self.instance)]
                            ))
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
        .width(Fill)
        .height(TITLEBAR_HEIGHT)
        .padding([0, 16])
        .style(styles::console_titlebar(0.0));
        let visible_lines: Vec<Element<'_, ConsoleMessage>> = self
            .lines
            .iter()
            .map(|line| {
                text(&line.text)
                    .color(line.color)
                    .size(13)
                    .font(iced::Font::MONOSPACE)
                    .wrapping(Wrapping::None)
                    .width(Fill)
                    .height(Length::Fixed(CONSOLE_LINE_HEIGHT))
                    .into()
            })
            .collect::<Vec<_>>();
        let log_content = column(visible_lines).spacing(0);
        let toolbar = container(
            row![
                button(text(lang("console.action.open_logs")))
                    .on_press(ConsoleMessage::OpenLogsFolder)
                    .style(styles::console_button),
                button(text(lang("console.action.copy_log")))
                    .on_press(ConsoleMessage::CopyLog)
                    .style(styles::console_button),
                button(text(lang("console.action.clear")))
                    .on_press(ConsoleMessage::Clear)
                    .style(styles::console_button),
            ]
            .spacing(8),
        )
        .width(Fill)
        .padding([6, 16])
        .style(|_theme: &Theme| container::Style {
            background: Some(Color::from_rgba8(17, 19, 24, 1.0).into()),
            ..Default::default()
        });
        let body = container(
            scrollable(log_content)
                .direction(thin_vertical_scrollbar())
                .anchor_bottom()
                .height(Fill)
                .style(styles::scrollable_style)
                .on_scroll(ConsoleMessage::Scroll),
        )
        .padding([0, 16])
        .width(Fill)
        .height(Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(Color::from_rgb(0.035, 0.045, 0.06).into()),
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
        let panel = container(body)
            .width(Fill)
            .height(Fill)
            .style(|_theme: &Theme| container::Style {
                background: Some(Color::from_rgb(0.035, 0.045, 0.06).into()),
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
        column![top_bar, titlebar, middle, toolbar, bottom_bar]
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
        move || {
            let contents = std::fs::read_to_string(&log_path).unwrap_or_default();
            let modified = std::fs::metadata(&log_path)
                .and_then(|metadata| metadata.modified())
                .ok();
            let mut app = ConsoleApp {
                log_path: log_path.clone(),
                instance: instance.clone(),
                contents,
                lines: Vec::new(),
                scroll_y: 0.0,
                viewport_height: 280.0,
                viewport_width: 508.0,
                modified,
                minimize_icon: svg::Handle::from_memory(MINIMIZE_ICON),
                close_icon: svg::Handle::from_memory(CLOSE_ICON),
            };
            app.reflow_lines();
            app.scroll_y =
                (app.lines.len() as f32 * CONSOLE_LINE_HEIGHT - app.viewport_height).max(0.0);
            app
        },
        ConsoleApp::update,
        ConsoleApp::view,
    )
    .subscription(ConsoleApp::subscription)
    .title(|state: &ConsoleApp| format!("Catstrolith Console — {}", state.instance))
    .theme(|_state: &ConsoleApp| Theme::Dark)
    .style(|_state, _theme| iced::theme::Style {
        background_color: Color::from_rgba8(17, 19, 24, 1.0),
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
        transparent: false,
        blur: false,
        icon: app_icon(),
        ..window::Settings::default()
    })
    .run()
}

static CONSOLE_CHILD: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);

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
    let _ = std::fs::create_dir_all(launcher_temp_dir());
    let log_path = console_log_path();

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
    initialize_console_log();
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
        assert_eq!(
            loaded[0].token.as_deref(),
            Some("super-secret-access-token")
        );
        assert!(!legacy.exists());
        assert!(
            !std::fs::read(&encrypted)
                .unwrap()
                .windows(10)
                .any(|w| w == b"super-secr")
        );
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
