#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use iced::futures::{SinkExt, Stream, channel::mpsc::Sender};
use iced::widget::{
    Space, button, checkbox, column, container, image, mouse_area, pick_list, progress_bar, row,
    scrollable, svg, text, text_input, toggler,
};
use iced::{Center, Color, Element, Fill, Font, Right, Size, Task, Theme, window};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[path = "../styles.rs"]
#[allow(dead_code)]
mod styles;

const APP_ICON: &[u8] = include_bytes!("../../assets/icon.png");
const MINIMIZE_ICON: &[u8] = include_bytes!("../../assets/window/minimize.svg");
const CLOSE_ICON: &[u8] = include_bytes!("../../assets/window/close.svg");
const UPDATE_BASE_URL: &str = "https://cdn.kattosaur.us/catstrolith/binaries/";
const DISCORD_URL: &str = "https://kattosaur.us/discord";
const THEMES: [&str; 6] = ["Katto", "Ocean", "Forest", "Rose", "Sunset", "Amethyst"];
const SCOPES: [&str; 2] = ["Only me", "Every user"];
const ELEVATED_FLAG: &str = "--all-users";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    hide_to_tray_on_launch: bool,
    theme: String,
    allocated_ram_mb: u32,
    install_java_if_missing: bool,
    open_console_on_launch: bool,
    synchronize_servers: bool,
}

impl Default for Settings {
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

fn env_dir(name: &str) -> Result<PathBuf, String> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .ok_or_else(|| format!("%{name}% is not set"))
}

fn settings_path() -> Result<PathBuf, String> {
    Ok(env_dir("APPDATA")?
        .join(".catstrolith")
        .join("catstrolith.conf"))
}

fn save_settings(settings: &Settings) -> Result<(), String> {
    let path = settings_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Welcome,
    Customize,
    Installing,
    Done,
}

#[derive(Debug, Clone)]
enum Message {
    Drag,
    Minimize,
    Close,
    Next,
    Scope(&'static str),
    Tray(bool),
    ThemePicked(&'static str),
    Ram(String),
    Java(bool),
    Console(bool),
    Sync(bool),
    Log(String),
    Progress(f32),
    Finished(Result<PathBuf, String>),
    OpenApp(bool),
    JoinDiscord(bool),
    Retry,
}

struct App {
    page: Page,
    settings: Settings,
    ram: String,
    scope: &'static str,
    logs: Vec<String>,
    progress: f32,
    failed: bool,
    installed: Option<PathBuf>,
    open_app: bool,
    join_discord: bool,
}

impl App {
    fn boot() -> (Self, Task<Message>) {
        let settings: Settings = settings_path()
            .ok()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut app = Self {
            page: Page::Welcome,
            ram: settings.allocated_ram_mb.to_string(),
            settings,
            scope: SCOPES[0],
            logs: Vec::new(),
            progress: 0.0,
            failed: false,
            installed: None,
            open_app: true,
            join_discord: false,
        };

        let task = if std::env::args().any(|a| a == ELEVATED_FLAG) {
            app.scope = SCOPES[1];
            app.start_install()
        } else {
            Task::none()
        };
        (app, task)
    }

    fn start_install(&mut self) -> Task<Message> {
        self.page = Page::Installing;
        self.failed = false;
        self.progress = 0.0;
        self.logs.clear();
        Task::run(install(self.scope == SCOPES[1]), |m| m)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Drag => return window::latest().and_then(window::drag),
            Message::Minimize => {
                return window::latest().and_then(|id| window::minimize(id, true));
            }
            Message::Close => {
                if self.page != Page::Installing || self.failed {
                    return iced::exit();
                }
            }
            Message::Next => match self.page {
                Page::Welcome => self.page = Page::Customize,
                Page::Customize => {
                    if let Err(error) = save_settings(&self.settings) {
                        self.logs = vec![format!("Could not save settings: {error}")];
                        self.page = Page::Installing;
                        self.failed = true;
                    } else if self.scope == SCOPES[1] {
                        match relaunch_as_admin() {
                            Ok(()) => return iced::exit(),
                            Err(error) => {
                                self.logs = vec![error];
                                self.page = Page::Installing;
                                self.failed = true;
                            }
                        }
                    } else {
                        return self.start_install();
                    }
                }
                Page::Installing => {}
                Page::Done => {
                    if self.open_app {
                        if let Some(exe) = &self.installed {
                            let _ = std::process::Command::new("explorer.exe").arg(exe).spawn();
                        }
                    }
                    if self.join_discord {
                        let _ = std::process::Command::new("explorer.exe")
                            .arg(DISCORD_URL)
                            .spawn();
                    }
                    return iced::exit();
                }
            },
            Message::Scope(scope) => self.scope = scope,
            Message::Tray(v) => self.settings.hide_to_tray_on_launch = v,
            Message::ThemePicked(v) => self.settings.theme = v.into(),
            Message::Ram(v) => {
                if v.len() <= 6 && v.chars().all(|c| c.is_ascii_digit()) {
                    if let Some(mb) = v.parse().ok().filter(|mb| (256..=131072).contains(mb)) {
                        self.settings.allocated_ram_mb = mb;
                    }
                    self.ram = v;
                }
            }
            Message::Java(v) => self.settings.install_java_if_missing = v,
            Message::Console(v) => self.settings.open_console_on_launch = v,
            Message::Sync(v) => self.settings.synchronize_servers = v,
            Message::Log(line) => self.logs.push(line),
            Message::Progress(p) => self.progress = p,
            Message::Finished(Ok(exe)) => {
                self.installed = Some(exe);
                self.page = Page::Done;
            }
            Message::Finished(Err(error)) => {
                self.logs.push(format!("Installation failed: {error}"));
                self.failed = true;
            }
            Message::OpenApp(v) => self.open_app = v,
            Message::JoinDiscord(v) => self.join_discord = v,
            Message::Retry => {
                self.failed = false;
                self.page = Page::Customize;
            }
        }
        Task::none()
    }

    fn theme(&self) -> Theme {
        let mut palette = iced::theme::Palette::DARK;
        palette.primary = match self.settings.theme.as_str() {
            "Ocean" => iced::color!(0x4e9bd1),
            "Forest" => iced::color!(0x5eaa78),
            "Rose" => iced::color!(0xd45f83),
            "Sunset" => iced::color!(0xe07b55),
            "Katto" => iced::color!(0x8b70d6),
            "Amethyst" => iced::color!(0x9c68b3),
            _ => iced::color!(0x8b70d6),
        };
        Theme::custom(self.settings.theme.clone(), palette)
    }

    fn view(&self) -> Element<'_, Message> {
        let icon_button = |icon: &'static [u8], message| {
            button(svg(svg::Handle::from_memory(icon)).width(16).height(16))
                .width(44)
                .height(36)
                .on_press(message)
        };
        let titlebar = row![
            mouse_area(
                container(
                    row![
                        image(image::Handle::from_bytes(APP_ICON))
                            .width(28)
                            .height(28),
                        text("Catstrolith Installer").size(16).font(semibold()),
                    ]
                    .spacing(8)
                    .align_y(Center),
                )
                .width(Fill),
            )
            .on_press(Message::Drag),
            icon_button(MINIMIZE_ICON, Message::Minimize).style(styles::titlebar_button),
            icon_button(CLOSE_ICON, Message::Close).style(styles::close_button),
        ]
        .padding([8, 12])
        .align_y(Center);

        let page: Element<'_, Message> = match self.page {
            Page::Welcome => column![
                heading("Catstrolith Installer"),
                text("Install the Catstrolith launcher, a fast and lightweight, simple, secure and customizable Minecraft launcher."),
                Space::new().height(Fill),
                footer("Continue", Message::Next),
            ]
            .spacing(14)
            .into(),
            Page::Customize => {
                let options = column![
                    option("Install for", "Every user needs administrator rights. Settings below apply to you.",
                        pick_list(SCOPES, Some(self.scope), Message::Scope)
                            .style(styles::picker).menu_style(styles::menu).width(150)),
                    option("Hide to tray when an instance opens", "Keep Catstrolith running after Minecraft starts.",
                        toggler(self.settings.hide_to_tray_on_launch).on_toggle(Message::Tray)),
                    option("Theme", "Choose an accent color palette.",
                        pick_list(THEMES, THEMES.iter().copied().find(|t| *t == self.settings.theme), Message::ThemePicked)
                            .style(styles::picker).menu_style(styles::menu).width(150)),
                    option("Allocated RAM", "Memory for Minecraft in MB (256–131072).",
                        text_input("4096", &self.ram).on_input(Message::Ram).style(styles::input).width(100)),
                    option("Install Java if needed", "Download Java when a compatible version is missing.",
                        checkbox(self.settings.install_java_if_missing).on_toggle(Message::Java)),
                    option("Open console on launch", "Show the launcher log window on start.",
                        checkbox(self.settings.open_console_on_launch).on_toggle(Message::Console)),
                    option("Synchronize settings", "Share the server list and game options between instances.",
                        checkbox(self.settings.synchronize_servers).on_toggle(Message::Sync)),
                ]
                .spacing(8);
                column![
                    heading("Customize your installation"),
                    text("Customize your launcher before even opening it."),
                    scrollable(options)
                        .height(Fill)
                        .style(styles::scrollable_style),
                    footer("Continue to installation", Message::Next),
                ]
                .spacing(12)
                .into()
            }
            Page::Installing => {
                let logs = self.logs.iter().fold(column![].spacing(3), |col, line| {
                    col.push(text(line).size(12).font(Font::MONOSPACE))
                });
                let mut page = column![
                    heading("Installing"),
                    container(
                        scrollable(logs)
                            .anchor_bottom()
                            .width(Fill)
                            .height(Fill)
                            .style(styles::scrollable_style),
                    )
                        .padding(12)
                        .height(Fill)
                        .style(styles::library_card),
                    progress_bar(0.0..=1.0, self.progress).girth(7),
                ]
                .spacing(14);
                if self.failed {
                    page = page.push(footer("Back", Message::Retry));
                }
                page.into()
            }
            Page::Done => column![
                heading("You've installed Catstrolith!"),
                text("Thanks for installing! I hope you have fun playing, and a good experience!"),
                checkbox(self.open_app).label("Open Catstrolith").on_toggle(Message::OpenApp),
                checkbox(self.join_discord).label("Join the Discord!").on_toggle(Message::JoinDiscord),
                Space::new().height(Fill),
                footer("Finish", Message::Next),
            ]
            .spacing(14)
            .into(),
        };

        container(column![titlebar, container(page).padding(24).height(Fill)])
            .width(Fill)
            .height(Fill)
            .style(|_| container::Style {
                background: Some(Color::from_rgb8(17, 19, 24).into()),
                border: iced::Border {
                    color: Color::from_rgba8(255, 255, 255, 0.12),
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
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

fn heading<'a>(title: &'a str) -> Element<'a, Message> {
    text(title).size(26).font(semibold()).into()
}

fn footer<'a>(label: &'a str, message: Message) -> Element<'a, Message> {
    container(
        button(text(label).font(Font::with_name("Quicksand")))
            .padding([9, 18])
            .on_press(message)
            .style(styles::primary_button),
    )
    .width(Fill)
    .align_x(Right)
    .into()
}

fn option<'a>(
    title: &'a str,
    hint: &'a str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(
        row![
            column![text(title).size(15).font(semibold()), text(hint).size(12)]
                .spacing(4)
                .width(Fill),
            control.into(),
        ]
        .spacing(16)
        .align_y(Center),
    )
    .padding(12)
    .style(styles::library_card)
    .into()
}

fn powershell(script: &str) -> Result<(), String> {
    let mut command = std::process::Command::new("powershell.exe");
    command.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let status = command.status().map_err(|e| e.to_string())?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| "PowerShell command failed".into())
}

fn quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "''"))
}

fn relaunch_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    powershell(&format!(
        "$ErrorActionPreference='Stop'; Start-Process -FilePath {} -ArgumentList '{ELEVATED_FLAG}' -Verb RunAs",
        quote(&exe)
    ))
    .map_err(|_| "Administrator permission was not granted.".into())
}

fn install(all_users: bool) -> impl Stream<Item = Message> {
    iced::stream::channel(64, async move |mut out: Sender<Message>| {
        let result = run_install(all_users, &mut out).await;
        let _ = out.send(Message::Finished(result)).await;
    })
}

async fn log(out: &mut Sender<Message>, line: impl Into<String>, progress: f32) {
    let _ = out.send(Message::Log(line.into())).await;
    let _ = out.send(Message::Progress(progress)).await;
}

fn latest_release(listing: &str) -> Option<String> {
    listing
        .split("Catstrolith-")
        .skip(1)
        .filter_map(|part| {
            let date = part.split_once(".exe")?.0;
            let parsed = chrono::NaiveDate::parse_from_str(date, "%d.%m.%Y").ok()?;
            Some((parsed, format!("Catstrolith-{date}.exe")))
        })
        .max_by_key(|(date, _)| *date)
        .map(|(_, name)| name)
}

async fn run_install(all_users: bool, out: &mut Sender<Message>) -> Result<PathBuf, String> {
    let err = |e: reqwest::Error| e.to_string();
    let folder = if all_users {
        env_dir("ProgramFiles")?.join("Catstrolith")
    } else {
        env_dir("LOCALAPPDATA")?
            .join("Programs")
            .join("Catstrolith")
    };

    log(out, "Looking for the latest version...", 0.05).await;
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(err)?;
    let latest_txt = client
        .get(format!("{UPDATE_BASE_URL}latest.txt"))
        .send()
        .await
        .ok()
        .filter(|r| r.status().is_success());
    let from_latest_txt = match latest_txt {
        Some(resp) => resp
            .text()
            .await
            .ok()
            .map(|t| t.trim().to_owned())
            .filter(|t| t.starts_with("Catstrolith-") && t.ends_with(".exe")),
        None => None,
    };
    let name = if let Some(name) = from_latest_txt {
        name
    } else {
        let listing = match client.get(UPDATE_BASE_URL).send().await {
            Ok(resp) if resp.status().is_success() => resp.text().await.unwrap_or_default(),
            _ => String::new(),
        };
        latest_release(&listing).unwrap_or_else(|| {
            format!(
                "Catstrolith-{}.exe",
                chrono::Local::now().format("%d.%m.%Y")
            )
        })
    };

    log(out, format!("Downloading {name}..."), 0.1).await;
    let mut response = client
        .get(format!("{UPDATE_BASE_URL}{name}"))
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?;
    let total = response.content_length().unwrap_or(0);
    let mut bytes = Vec::new();
    let mut shown = 0;
    while let Some(chunk) = response.chunk().await.map_err(err)? {
        bytes.extend_from_slice(&chunk);
        if total > 0 {
            let percent = bytes.len() as u64 * 100 / total;
            if percent > shown {
                shown = percent;
                let _ = out
                    .send(Message::Progress(0.1 + 0.75 * percent as f32 / 100.0))
                    .await;
            }
        }
    }
    if !bytes.starts_with(b"MZ") {
        return Err("The download is not a Windows program.".into());
    }

    log(out, format!("Installing to {}", folder.display()), 0.88).await;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let target = folder.join("Catstrolith.exe");
    let staging = folder.join("Catstrolith.exe.download");
    std::fs::write(&staging, &bytes).map_err(|e| e.to_string())?;
    if target.exists() {
        let old = folder.join("Catstrolith.exe.old");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(&target, &old).map_err(|e| format!("Close Catstrolith first: {e}"))?;
    }
    std::fs::rename(&staging, &target).map_err(|e| e.to_string())?;

    log(out, "Downloading catstrolith-updater.exe...", 0.90).await;
    let updater_resp = client
        .get(format!("{UPDATE_BASE_URL}catstrolith-updater.exe"))
        .send()
        .await
        .map_err(|e| format!("Could not download updater: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Could not download updater: {e}"))?;
    let updater_bytes = updater_resp
        .bytes()
        .await
        .map_err(|e| format!("Could not read updater download: {e}"))?;
    if !updater_bytes.starts_with(b"MZ") {
        return Err("The updater download is not a Windows program.".into());
    }
    let updater_target = folder.join("catstrolith-updater.exe");
    let updater_staging = folder.join("catstrolith-updater.exe.download");
    std::fs::write(&updater_staging, &updater_bytes).map_err(|e| e.to_string())?;
    if updater_target.exists() {
        let updater_old = folder.join("catstrolith-updater.exe.old");
        let _ = std::fs::remove_file(&updater_old);
        let _ = std::fs::rename(&updater_target, &updater_old);
    }
    std::fs::rename(&updater_staging, &updater_target).map_err(|e| e.to_string())?;

    log(out, "Creating the Start menu shortcut...", 0.95).await;
    let base = env_dir(if all_users { "ProgramData" } else { "APPDATA" })?;
    let link = base.join(r"Microsoft\Windows\Start Menu\Programs\Catstrolith.lnk");
    let shortcut = powershell(&format!(
        "$ErrorActionPreference='Stop'; $s=(New-Object -ComObject WScript.Shell).CreateShortcut({}); $s.TargetPath={}; $s.Save()",
        quote(&link),
        quote(&target)
    ));
    if let Err(error) = shortcut {
        log(out, format!("Could not create the shortcut: {error}"), 0.97).await;
    }

    log(out, "Done!", 1.0).await;
    Ok(target)
}

fn main() -> iced::Result {
    let icon = ::image::load_from_memory(APP_ICON).ok().and_then(|i| {
        let i = i.to_rgba8();
        let (w, h) = i.dimensions();
        window::icon::from_rgba(i.into_raw(), w, h).ok()
    });
    let settings = window::Settings {
        size: Size::new(620.0, 480.0),
        resizable: false,
        decorations: false,
        position: window::Position::Centered,
        exit_on_close_request: true,
        icon,
        #[cfg(windows)]
        platform_specific: window::settings::PlatformSpecific {
            corner_preference: window::settings::platform::CornerPreference::DoNotRound,
            ..Default::default()
        },
        ..Default::default()
    };
    iced::application(App::boot, App::update, App::view)
        .title("Catstrolith Installer")
        .theme(App::theme)
        .window(settings)
        .font(include_bytes!("../../assets/fonts/Montserrat-VariableFont_wght.ttf").as_slice())
        .font(include_bytes!("../../assets/fonts/Quicksand-VariableFont_wght.ttf").as_slice())
        .default_font(Font::with_name("Montserrat"))
        .run()
}
