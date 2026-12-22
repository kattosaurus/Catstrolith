"""Run from the Catstrolith project folder:  python apply_polish.py
Edits src/main.rs and src/styles.rs; originals are kept as *.bak. Nothing is written if any step fails."""
import os, re, sys, shutil

def load(p):
    with open(p, encoding="utf-8") as f:
        return f.read()

if not os.path.isfile("src/main.rs"):
    sys.exit("Run this from the folder that contains src/main.rs")
m, s = load("src/main.rs"), load("src/styles.rs")
if "results_anim" in m:
    sys.exit("Already applied.")

def r(t, a, b, n=1):
    pat = r"\s+".join(re.escape(x) for x in a.split())
    found = len(re.findall(pat, t))
    if found != n:
        sys.exit(f"Could not apply (found {found}, wanted {n}): {a[:70]!r}. Nothing was changed.")
    lead = a[:len(a) - len(a.lstrip())]
    tail = a[len(a.rstrip()):]
    return re.sub(pat, lambda _: b[len(lead):len(b) - len(tail)] if b.startswith(lead) and b.endswith(tail) else b, t)

# state
m=r(m,"    avatar_anim: Animation<bool>,\n}","    avatar_anim: Animation<bool>,\n    results_anim: Animation<bool>,\n    search_started: Instant,\n}")
m=r(m,"            avatar_anim: transition(350),\n        }","            avatar_anim: transition(350),\n            results_anim: fade_in(now),\n            search_started: now,\n        }")
m=r(m,"""    fn is_animating(&self) -> bool {
        let now = self.now;
        self.launch_started.is_some()
""","""    fn is_animating(&self) -> bool {
        let now = self.now;
        self.launch_started.is_some()
            || self.mod_search_loading
            || self.results_anim.is_animating(now)
""")
m=r(m,"        self.mod_search_loading = true;\n","        self.mod_search_loading = true;\n        self.search_started = self.now;\n")
m=r(m,"                self.mod_search_loading = false;\n                Task::none()","                self.mod_search_loading = false;\n                self.results_anim = fade_in(now);\n                Task::none()")

# launch bar pulse
m=r(m,"""                    .style(|_| container::Style {
                        background: Some(styles::ACCENT_COLOR.into()),
                        ..container::Style::default()
                    }),
                container(iced::widget::Space::new())""","""                    .style(styles::progress_fill(pulse)),
                container(iced::widget::Space::new())""")
m=r(m,"        let progress_bar = container(","""        let pulse = self
            .launch_started
            .map_or(0.0, |t| 0.5 + 0.5 * (self.now.duration_since(t).as_secs_f32() * 4.0).sin());
        let progress_bar = container(""")

# titlebar subtitle fades on tab change
m=r(m,".style(styles::titlebar_subtitle),",""".style(move |_: &Theme| text::Style {
                    color: Some(Color::from_rgba8(0x73, 0x73, 0x73, content_p)),
                }),""")

# indicator stretches while travelling
m=r(m,"let indicator_y = indicator_pos * (NAV_BUTTON_HEIGHT + NAV_SPACING) + 10.0;","""let stretch = (tab_index(&self.name) as f32 - indicator_pos).abs().min(1.0) * 18.0;
        let indicator_y = indicator_pos * (NAV_BUTTON_HEIGHT + NAV_SPACING) + 10.0 - stretch / 2.0;""")
m=r(m,".width(3).height(24).style(",".width(3).height(24.0 + stretch).style(")
m=r(m,".on_press(Message::ChangeTab(label.to_string()))\n            .style(styles::sidebar)",".on_press(Message::ChangeTab(label.to_string()))\n            .style(styles::nav_item(self.name == label))")

# quick play hover
m=r(m,"quick_cards = quick_cards.push(container(\n","""let quick_key = format!("quick:{}", instance.name);
                let quick_hover = self
                    .cards
                    .get(&quick_key.to_lowercase())
                    .map_or(0.0, |a| a.hover.interpolate(0.0, 1.0, now));
                let tile = container(
""")
m=r(m,".style(styles::quick_play_tile));",""".style(styles::quick_play_tile(quick_hover));
                quick_cards = quick_cards.push(
                    mouse_area(tile)
                        .on_enter(Message::CardHover(quick_key.clone(), true))
                        .on_exit(Message::CardHover(quick_key, false)),
                );""")

# library: stagger, lift, glow
m=r(m,"let card_p = content_p * anim.map_or(1.0, |a| a.presence.interpolate(0.0, 1.0, now));","""let enter = ((content_p - 0.08 * index.min(5) as f32) / 0.6).clamp(0.0, 1.0);
                let card_p = enter * anim.map_or(1.0, |a| a.presence.interpolate(0.0, 1.0, now));""")
m=r(m,"styles::library_card_animated(card_p)","styles::library_card_animated(card_p, hover)")
m=r(m,"container(card).padding(Padding::new(0.0).top(14.0 * (1.0 - card_p))))","""container(card).padding(
                    Padding::new(0.0)
                        .top(14.0 * (1.0 - card_p) + 4.0 * (1.0 - hover))
                        .bottom(4.0 * hover),
                ))""")
# empty library
m=r(m,"            scrollable(\n                column![\n                    container(","""            if self.instances.is_empty() {
                library_rows = library_rows.push(
                    container(
                        column![
                            image(self.instance_icon.clone()).width(56).height(56).opacity(content_p),
                            text("No instances yet").size(16).font(semibold()).style(faded(content_p)),
                            text("Create one to start playing.").size(13).style(faded(content_p * 0.65)),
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
                    container(""")

# mod results: stagger + skeletons
m=r(m,"for project in &self.mod_search_results {","""let results_p: f32 = self.results_anim.interpolate(0.0, 1.0, now);
            let shown = self.mod_search_results.iter().filter(|_| !self.mod_search_loading);
            for (i, project) in shown.enumerate() {
                let p = ((results_p - 0.08 * i.min(5) as f32) / 0.6).clamp(0.0, 1.0);""")
a=m.index("let p = ((results_p"); b=m.index("if self.mod_search_loading {",a)
c=m[a:b]
c=r(c,".content_fit(ContentFit::Contain),",".content_fit(ContentFit::Contain)\n                                .opacity(p),")
c=r(c,".size(17).font(semibold()),",".size(17).font(semibold()).style(faded(p)),")
for al in ("0.68","0.65","0.8"): c=r(c,f"faded({al})",f"faded(p * {al})")
c=r(c,"styles::secondary_button)","styles::faded_button(styles::secondary_button, p))")
c=r(c,"styles::primary_button)","styles::faded_button(styles::primary_button, p))")
c=r(c,""".padding(12)
                    .style(styles::library_card),
                );""",""".padding(Padding::new(12.0).top(12.0 + 10.0 * (1.0 - p)).bottom(12.0 - 10.0 * (1.0 - p)))
                    .style(styles::library_card_animated(p, 0.0)),
                );""")
m=m[:a]+c+m[b:]
m=r(m,"""results = results.push(text("Searching Modrinth and CurseForge…").size(13));""","""results = results.push(text("Searching Modrinth and CurseForge…").size(13));
                let t = now.duration_since(self.search_started).as_secs_f32();
                for i in 0..3 {
                    let glow = 0.5 + 0.5 * (t * 4.0 - i as f32 * 0.7).sin();
                    results = results.push(
                        container(iced::widget::Space::new())
                            .width(Fill)
                            .height(80)
                            .style(styles::skeleton(glow)),
                    );
                }""")

# inputs and pickers
m=r(m,".on_input(Message::AccountNameChanged),",".on_input(Message::AccountNameChanged)\n                    .padding(9)\n                    .style(styles::input),")
for x in ("DraftInstanceNameChanged","RenameInstanceDraftChanged","ModSearchQueryChanged"):
    m=r(m,f".on_input(Message::{x})",f".on_input(Message::{x})\n                        .padding(9)\n                        .style(styles::input)")
for x in ('.placeholder("Select instance")','.placeholder("latest")'):
    n=m.count(x); m=m.replace(x,x+"\n                    .padding(9)\n                    .style(styles::picker)\n                    .menu_style(styles::menu)")
m=r(m,"Message::DraftLoaderChanged,\n                            )\n","Message::DraftLoaderChanged,\n                            )\n                            .padding(9)\n                            .style(styles::picker)\n                            .menu_style(styles::menu)\n")

# ---- styles
s=r(s,"use iced::widget::{button, container, text};","use iced::overlay::menu;\nuse iced::widget::{button, container, pick_list, text_input};")
s=r(s,"use iced::{Background, Border, Color, Radians, Theme, color, gradient};","use iced::{Background, Border, Color, Radians, Shadow, Theme, Vector, color, gradient};")
a=s.index("pub fn titlebar_subtitle"); b=s.index("pub fn library_card(_theme")
s=s[:a]+s[b:]
def cut(t,start,end,new):
    a=t.index(start); b=t.index(end,a); return t[:a]+new+t[b:]
s=cut(s,"fn accent_button_background","/// Translucent dark","""fn mix(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

fn shadow(color: Color, y: f32, blur: f32) -> Shadow {
    Shadow { color, offset: Vector::new(0.0, y), blur_radius: blur }
}

fn accent_gradient(lift: f32) -> Background {
    gradient::Linear::new(Radians::PI)
        .add_stop(0.0, mix(ACCENT_COLOR, Color::WHITE, 0.12 + lift))
        .add_stop(1.0, mix(ACCENT_COLOR, Color::BLACK, 0.08 - lift))
        .into()
}

fn accent_button(status: button::Status, radius: f32) -> button::Style {
    let (lift, glow) = match status {
        button::Status::Hovered => (0.08, 0.45),
        button::Status::Pressed => (-0.06, 0.15),
        _ => (0.0, 0.0),
    };
    let mut style = button::Style {
        background: Some(accent_gradient(lift)),
        text_color: Color::WHITE,
        border: Border { radius: radius.into(), color: white(0.12), width: 1.0 },
        shadow: shadow(ACCENT_COLOR.scale_alpha(glow), 3.0, 12.0),
        ..button::Style::default()
    };
    if status == button::Status::Disabled {
        style.background = Some(accent_gradient(0.0).scale_alpha(0.30));
        style.text_color = white(0.58);
    }
    style
}

""")
s=cut(s,"pub fn primary_button","pub fn close_button","""pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    accent_button(status, 8.0)
}

pub fn secondary_button(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = titlebar_button(theme, status);
    style.background = style.background.or(Some(Background::Color(white(0.04))));
    style.border = Border { radius: 8.0.into(), color: white(0.10), width: 1.0 };
    style
}

""")
s=cut(s,"pub fn quick_play_tile","pub fn instance_menu_button","""pub fn quick_play_tile(hover: f32) -> impl Fn(&Theme) -> container::Style {
    library_card_animated(1.0, hover)
}

pub fn library_launch_button(_theme: &Theme, status: button::Status) -> button::Style {
    accent_button(status, 8.0)
}

""")
a=s.index("/// Library card style faded")
s=s[:a]+"""/// Library card faded by `alpha`, with an accent glow as `hover` goes to 1.
pub fn library_card_animated(alpha: f32, hover: f32) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let mut style = library_card(theme);
        let base = Color::from_rgba8(24, 26, 33, 0.86);
        let lit = Color::from_rgba8(33, 33, 44, 0.96);
        style.background = Some(Background::Color(mix(base, lit, hover).scale_alpha(alpha)));
        style.border.color = mix(white(0.08), ACCENT_COLOR, hover).scale_alpha(alpha);
        style.shadow = shadow(ACCENT_COLOR.scale_alpha(0.28 * hover * alpha), 4.0, 18.0 * hover);
        style
    }
}

/// Selected tab gets a soft accent fill.
pub fn nav_item(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = sidebar(theme, status);
        if active {
            style.background = Some(Background::Color(ACCENT_COLOR.scale_alpha(0.18)));
        }
        style
    }
}

pub fn progress_fill(pulse: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(accent_gradient(0.14 * pulse)),
        border: iced::border::rounded(4),
        ..container::Style::default()
    }
}

pub fn skeleton(glow: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(white(0.025 + 0.045 * glow))),
        border: iced::border::rounded(12),
        ..container::Style::default()
    }
}

pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let mut style = text_input::default(theme, status);
    style.background = Background::Color(white(0.04));
    style.border = Border {
        color: match status {
            text_input::Status::Focused { .. } => ACCENT_COLOR,
            text_input::Status::Hovered => white(0.22),
            _ => white(0.10),
        },
        width: 1.0,
        radius: 8.0.into(),
    };
    style
}

pub fn picker(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let mut style = pick_list::default(theme, status);
    style.background = Background::Color(white(0.04));
    style.border = Border {
        color: match status {
            pick_list::Status::Opened { .. } => ACCENT_COLOR,
            pick_list::Status::Hovered => white(0.22),
            _ => white(0.10),
        },
        width: 1.0,
        radius: 8.0.into(),
    };
    style
}

pub fn menu(theme: &Theme) -> menu::Style {
    let mut style = menu::default(theme);
    style.background = Background::Color(Color::from_rgba8(22, 24, 31, 0.98));
    style.selected_background = Background::Color(ACCENT_COLOR.scale_alpha(0.55));
    style.selected_text_color = Color::WHITE;
    style.border = Border { color: white(0.10), width: 1.0, radius: 8.0.into() };
    style
}
"""
s=r(s,"""            radius: 12.0.into(),
        },
        ..container::Style::default()
    }
}

pub fn titlebar_button""","""            radius: 12.0.into(),
        },
        shadow: shadow(Color::from_rgba8(0, 0, 0, 0.45), 8.0, 24.0),
        ..container::Style::default()
    }
}

pub fn titlebar_button""")

for path, text in (("src/main.rs", m), ("src/styles.rs", s)):
    shutil.copy(path, path + ".bak")
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)
print("Done. Now run: cargo run")
