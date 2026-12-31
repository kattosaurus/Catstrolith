use iced::border::Radius;
use iced::overlay::menu;
use iced::widget::{button, container, pick_list, scrollable, text_input};
use iced::{Background, Border, Color, Radians, Shadow, Theme, Vector, color, gradient};

fn white(alpha: f32) -> Color {
    Color::from_rgba(1.0, 1.0, 1.0, alpha)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

fn shadow(color: Color, y: f32, blur: f32) -> Shadow {
    Shadow {
        color,
        offset: Vector::new(0.0, y),
        blur_radius: blur,
    }
}

fn accent_gradient(accent: Color, lift: f32) -> Background {
    gradient::Linear::new(Radians::PI)
        .add_stop(0.0, mix(accent, Color::WHITE, 0.12 + lift))
        .add_stop(1.0, mix(accent, Color::BLACK, 0.08 - lift))
        .into()
}

fn accent_button(accent: Color, status: button::Status, radius: f32) -> button::Style {
    let mut style = button::Style {
        background: Some(Background::Color(accent)),
        text_color: Color::WHITE,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    };
    if status == button::Status::Disabled {
        style.background = Some(Background::Color(accent.scale_alpha(0.30)));
        style.text_color = white(0.58);
    }
    style
}

fn glass_tint() -> Color {
    Color::from_rgba8(17, 19, 24, 0.45)
}

pub fn sidebar(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => Some(Background::Color(white(0.08))),
        button::Status::Pressed => Some(Background::Color(white(0.14))),
        _ => None,
    };
    button::Style {
        background,
        text_color: color!(0xf2f2f2),
        border: Border {
            radius: 8.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

pub fn glass_titlebar(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(glass_tint())),
        text_color: Some(Color::WHITE),
        border: Border {
            color: white(0.07),
            width: 1.0,
            radius: Radius {
                top_left: radius,
                top_right: radius,
                bottom_right: 0.0,
                bottom_left: 0.0,
            },
        },
        ..container::Style::default()
    }
}

pub fn console_titlebar(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(Color::from_rgba8(17, 19, 24, 1.0))),
        text_color: Some(Color::WHITE),
        border: Border {
            radius: Radius {
                top_left: radius,
                top_right: radius,
                bottom_right: 0.0,
                bottom_left: 0.0,
            },
            ..Border::default()
        },
        ..container::Style::default()
    }
}

pub fn console_button(_theme: &Theme, _status: button::Status) -> button::Style {
    button::Style {
        background: None,
        text_color: Color::WHITE,
        border: Border {
            color: color!(0x4d4d4d),
            width: 1.0,
            radius: 0.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn glass_sidebar(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(glass_tint())),
        text_color: Some(Color::WHITE),
        border: Border {
            color: white(0.07),
            width: 1.0,
            radius: Radius {
                top_left: 0.0,
                top_right: 0.0,
                bottom_right: radius,
                bottom_left: 0.0,
            },
        },
        ..container::Style::default()
    }
}

pub fn window_outline(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: None,
        border: Border {
            color: white(0.10),
            width: 1.0,
            radius: radius.into(),
        },
        ..container::Style::default()
    }
}

pub fn popup(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba8(17, 19, 24, 0.94))),
        text_color: Some(Color::WHITE),
        border: Border {
            color: white(0.08),
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: shadow(Color::from_rgba8(0, 0, 0, 0.45), 8.0, 24.0),
        ..container::Style::default()
    }
}

pub fn titlebar_button(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => Some(Background::Color(white(0.10))),
        button::Status::Pressed => Some(Background::Color(white(0.16))),
        _ => None,
    };
    button::Style {
        background,
        text_color: Color::WHITE,
        border: Border {
            radius: 6.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

pub fn primary_button(theme: &Theme, status: button::Status) -> button::Style {
    accent_button(theme.palette().primary, status, 8.0)
}

pub fn secondary_button(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = titlebar_button(theme, status);
    style.background = style.background.or(Some(Background::Color(white(0.04))));
    style.border = Border {
        radius: 8.0.into(),
        color: white(0.10),
        width: 1.0,
    };
    style
}

pub fn text_tab(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, _| button::Style {
        background: None,
        text_color: if active {
            Color::WHITE
        } else {
            Color::from_rgba8(111, 111, 111, 1.0)
        },
        border: Border::default(),
        ..button::Style::default()
    }
}

pub fn close_button(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => Some(Background::Color(Color::from_rgba8(232, 17, 35, 0.90))),
        button::Status::Pressed => Some(Background::Color(Color::from_rgba8(232, 17, 35, 0.70))),
        _ => None,
    };
    button::Style {
        background,
        text_color: Color::WHITE,
        border: Border {
            radius: 6.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

pub fn library_card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba8(24, 26, 33, 0.86))),
        border: Border {
            color: white(0.08),
            width: 1.0,
            radius: 12.0.into(),
        },
        ..container::Style::default()
    }
}

pub fn quick_play_tile(hover: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(white(0.045 + 0.045 * hover))),
        border: Border {
            radius: 15.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

pub fn library_launch_button(theme: &Theme, status: button::Status) -> button::Style {
    accent_button(theme.palette().primary, status, 8.0)
}

pub fn instance_menu_button(_theme: &Theme, status: button::Status) -> button::Style {
    button::Style {
        background: (status == button::Status::Hovered).then_some(Background::Color(white(0.08))),
        text_color: Color::WHITE,
        border: Border {
            radius: 5.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

pub fn instance_menu_delete(_theme: &Theme, status: button::Status) -> button::Style {
    button::Style {
        background: (status == button::Status::Hovered)
            .then_some(Background::Color(Color::from_rgba8(120, 28, 38, 0.35))),
        text_color: Color::from_rgba8(255, 92, 102, 1.0),
        border: Border {
            radius: 5.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

pub fn faded_button(
    base: fn(&Theme, button::Status) -> button::Style,
    alpha: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = base(theme, status);
        style.background = style.background.map(|b| b.scale_alpha(alpha));
        style.text_color = style.text_color.scale_alpha(alpha);
        style.border.color = style.border.color.scale_alpha(alpha);
        style
    }
}

pub fn faded_container(
    base: fn(&Theme) -> container::Style,
    alpha: f32,
) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let mut style = base(theme);
        style.background = style.background.map(|b| b.scale_alpha(alpha));
        style.text_color = style.text_color.map(|c| c.scale_alpha(alpha));
        style.border.color = style.border.color.scale_alpha(alpha);
        style
    }
}

pub fn backdrop(alpha: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(Color::from_rgba8(0, 0, 0, 0.58 * alpha))),
        ..container::Style::default()
    }
}

pub fn library_card_animated(alpha: f32, hover: f32) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let mut style = library_card(theme);
        let base = Color::from_rgba8(24, 26, 33, 0.86);
        let lit = Color::from_rgba8(33, 33, 44, 0.96);
        style.background = Some(Background::Color(mix(base, lit, hover).scale_alpha(alpha)));
        style.border.color = white(0.08).scale_alpha(alpha);
        style
    }
}

pub fn nav_item(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = sidebar(theme, status);
        if active {
            style.background = Some(Background::Color(theme.palette().primary.scale_alpha(0.18)));
        }
        style
    }
}

pub fn progress_fill(pulse: f32) -> impl Fn(&Theme) -> container::Style {
    move |theme| container::Style {
        background: Some(accent_gradient(theme.palette().primary, 0.14 * pulse)),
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
            text_input::Status::Focused { .. } => theme.palette().primary,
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
            pick_list::Status::Opened { .. } => theme.palette().primary,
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
    style.selected_background = Background::Color(theme.palette().primary.scale_alpha(0.55));
    style.selected_text_color = Color::WHITE;
    style.border = Border {
        color: white(0.10),
        width: 1.0,
        radius: 8.0.into(),
    };
    style
}

pub fn skin_card(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let hovered = status == button::Status::Hovered;
        let background = if selected {
            theme.palette().primary.scale_alpha(0.16)
        } else if hovered {
            Color::from_rgba8(36, 39, 50, 0.94)
        } else {
            Color::from_rgba8(24, 26, 33, 0.86)
        };
        let border_color = if selected {
            theme.palette().primary
        } else if hovered {
            white(0.22)
        } else {
            white(0.08)
        };
        button::Style {
            background: Some(Background::Color(background)),
            text_color: Color::WHITE,
            border: Border {
                color: border_color,
                width: if selected { 2.0 } else { 1.0 },
                radius: 12.0.into(),
            },
            ..button::Style::default()
        }
    }
}

pub fn separator(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(white(0.14))),
        ..container::Style::default()
    }
}

pub fn scrollable_style(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let alpha = match status {
        scrollable::Status::Active { .. } => 0.13,
        scrollable::Status::Hovered { .. } => 0.25,
        scrollable::Status::Dragged { .. } => 0.34,
    };
    let rail = scrollable::Rail {
        background: None,
        border: iced::border::rounded(3),
        scroller: scrollable::Scroller {
            background: Background::Color(white(alpha)),
            border: iced::border::rounded(3),
        },
    };
    style.vertical_rail = rail;
    style.horizontal_rail = rail;
    style
}
