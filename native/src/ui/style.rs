//! The look (style.css): colours, fonts, and the small widgets every page uses.

use iced::border::Radius;
use iced::font::Weight;
use iced::widget::{button, column, container, pick_list, row, slider, text, text_input, toggler, Space};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector};

use crate::app::Message;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}
const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba8(r, g, b, a)
}

pub const GOLD: Color = rgb(0xf5, 0xa6, 0x23);
pub const GOLD_DARK: Color = rgb(0xc4, 0x7d, 0x0e);
pub const GOLD_LIGHT: Color = rgb(0xff, 0xd1, 0x66);
pub const ORANGE: Color = rgb(0xe8, 0x57, 0x2a);
pub const BG: Color = rgb(0x09, 0x08, 0x06);
pub const BG_RAISED: Color = rgb(0x16, 0x13, 0x0e);
pub const CARD: Color = rgba(255, 255, 255, 0.035);
pub const HOVER: Color = rgba(255, 255, 255, 0.065);
pub const ACTIVE: Color = rgba(245, 166, 35, 0.14);
pub const BORDER: Color = rgba(255, 255, 255, 0.07);
pub const BORDER_GOLD: Color = rgba(245, 166, 35, 0.32);
pub const TEXT: Color = rgb(0xed, 0xe0, 0xcc);
pub const SUB: Color = rgb(0x86, 0x77, 0x5f);
pub const MUTED: Color = rgb(0x6b, 0x5d, 0x4b);
pub const FAINT: Color = rgb(0x3a, 0x30, 0x28);
pub const GREEN: Color = rgb(0x5c, 0xc2, 0x7a);
pub const RED: Color = rgb(0xe0, 0x5a, 0x4a);
pub const BLUE: Color = rgb(0x6a, 0xa8, 0xe8);

pub const RADIUS: f32 = 18.0;
pub const RADIUS_SM: f32 = 11.0;

pub const BODY: Font = Font::with_name("Outfit");
pub const MEDIUM: Font = Font { weight: Weight::Medium, ..BODY };
pub const SEMI: Font = Font { weight: Weight::Semibold, ..BODY };
pub const BOLD: Font = Font { weight: Weight::Bold, ..BODY };
pub const DISPLAY: Font = Font { weight: Weight::Semibold, ..Font::with_name("Cinzel") };
pub const DISPLAY_BOLD: Font = Font { weight: Weight::Bold, ..Font::with_name("Cinzel") };

pub fn theme() -> Theme {
    Theme::custom(
        "Swaralaya",
        iced::theme::Palette { background: BG, text: TEXT, primary: GOLD, success: GREEN, warning: GOLD_LIGHT, danger: RED },
    )
}

fn border(color: Color, width: f32, radius: f32) -> Border {
    Border { color, width, radius: Radius::from(radius) }
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

// ── Containers ──────────────────────────────────────────────────────

pub fn card_style(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(CARD)), border: border(BORDER, 1.0, RADIUS), ..Default::default() }
}

pub fn card_gold_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(rgba(245, 166, 35, 0.05))),
        border: border(BORDER_GOLD, 1.0, RADIUS),
        shadow: Shadow { color: rgba(245, 166, 35, 0.10), offset: Vector::ZERO, blur_radius: 40.0 },
        ..Default::default()
    }
}

pub fn inset_style(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(rgba(0, 0, 0, 0.25))), border: border(BORDER, 1.0, RADIUS_SM), ..Default::default() }
}

pub fn header_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(rgba(9, 8, 6, 0.96))),
        border: Border { color: BORDER, width: 0.0, radius: Radius::from(0.0) },
        shadow: Shadow { color: rgba(0, 0, 0, 0.5), offset: Vector::new(0.0, 1.0), blur_radius: 12.0 },
        ..Default::default()
    }
}

pub fn modal_style(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_RAISED)),
        border: border(BORDER_GOLD, 1.0, RADIUS),
        shadow: Shadow { color: rgba(0, 0, 0, 0.7), offset: Vector::new(0.0, 12.0), blur_radius: 48.0 },
        text_color: Some(TEXT),
        ..Default::default()
    }
}

pub fn backdrop_style(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(rgba(0, 0, 0, 0.72))), ..Default::default() }
}

pub fn tag_style(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(HOVER)), border: border(BORDER, 1.0, 999.0), ..Default::default() }
}

pub fn tag_gold_style(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(ACTIVE)), border: border(BORDER_GOLD, 1.0, 999.0), text_color: Some(GOLD), ..Default::default() }
}

pub fn toast_style(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(BG_RAISED)),
        border: border(with_alpha(color, 0.6), 1.0, RADIUS_SM),
        shadow: Shadow { color: rgba(0, 0, 0, 0.6), offset: Vector::new(0.0, 6.0), blur_radius: 24.0 },
        text_color: Some(TEXT),
        ..Default::default()
    }
}

pub fn fill_style(color: Color, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style { background: Some(Background::Color(color)), border: border(Color::TRANSPARENT, 0.0, radius), ..Default::default() }
}

pub fn outline_style(bg: Color, line: Color, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style { background: Some(Background::Color(bg)), border: border(line, 1.0, radius), ..Default::default() }
}

// ── Buttons ─────────────────────────────────────────────────────────

/// The gold call to action (.cta-primary, .btn-tap).
pub fn primary_btn(_: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => GOLD_LIGHT,
        button::Status::Pressed => GOLD_DARK,
        button::Status::Disabled => with_alpha(GOLD, 0.35),
        button::Status::Active => GOLD,
    };
    button::Style { background: Some(Background::Color(bg)), text_color: BG, border: border(Color::TRANSPARENT, 0.0, 999.0), shadow: Shadow::default(), snap: true }
}

/// The quiet button (.header-icon-btn, .cta-secondary).
pub fn ghost_btn(_: &Theme, status: button::Status) -> button::Style {
    let (bg, line, fg) = match status {
        button::Status::Hovered => (HOVER, BORDER_GOLD, TEXT),
        button::Status::Pressed => (ACTIVE, BORDER_GOLD, GOLD),
        button::Status::Disabled => (CARD, BORDER, MUTED),
        button::Status::Active => (CARD, BORDER, TEXT),
    };
    button::Style { background: Some(Background::Color(bg)), text_color: fg, border: border(line, 1.0, 999.0), shadow: Shadow::default(), snap: true }
}

pub fn danger_btn(_: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered | button::Status::Pressed => with_alpha(RED, 0.3),
        _ => with_alpha(RED, 0.15),
    };
    button::Style { background: Some(Background::Color(bg)), text_color: rgb(0xff, 0xb0, 0xa4), border: border(with_alpha(RED, 0.5), 1.0, 999.0), shadow: Shadow::default(), snap: true }
}

/// Text-only (links, the logo, the nav).
pub fn link_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let fg = if active {
            GOLD
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => GOLD_LIGHT,
                button::Status::Disabled => MUTED,
                button::Status::Active => SUB,
            }
        };
        button::Style { background: None, text_color: fg, border: Border::default(), shadow: Shadow::default(), snap: true }
    }
}

/// A navigation tab in the header.
pub fn nav_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, fg) = if active {
            (ACTIVE, GOLD)
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => (HOVER, TEXT),
                _ => (Color::TRANSPARENT, SUB),
            }
        };
        button::Style { background: Some(Background::Color(bg)), text_color: fg, border: border(Color::TRANSPARENT, 0.0, 999.0), shadow: Shadow::default(), snap: true }
    }
}

/// A choice in a list or a group (.selector-item, .toggle-btn, .tempo-pill).
pub fn choice_btn(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, line, fg) = if selected {
            (ACTIVE, BORDER_GOLD, GOLD)
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => (HOVER, BORDER, TEXT),
                button::Status::Disabled => (Color::TRANSPARENT, BORDER, MUTED),
                button::Status::Active => (Color::TRANSPARENT, BORDER, TEXT),
            }
        };
        button::Style { background: Some(Background::Color(bg)), text_color: fg, border: border(line, 1.0, RADIUS_SM), shadow: Shadow::default(), snap: true }
    }
}

/// A whole card that opens something (.dashboard-card).
pub fn card_btn(_: &Theme, status: button::Status) -> button::Style {
    let (bg, line) = match status {
        button::Status::Hovered | button::Status::Pressed => (HOVER, BORDER_GOLD),
        _ => (CARD, BORDER),
    };
    button::Style { background: Some(Background::Color(bg)), text_color: TEXT, border: border(line, 1.0, RADIUS), shadow: Shadow::default(), snap: true }
}

/// The round transport buttons.
pub fn round_btn(lit: bool, big: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (bg, line, fg) = if big {
            (if hovered { GOLD_LIGHT } else { GOLD }, Color::TRANSPARENT, BG)
        } else if lit {
            (ACTIVE, BORDER_GOLD, GOLD)
        } else {
            (if hovered { HOVER } else { CARD }, BORDER, TEXT)
        };
        let shadow = if big { Shadow { color: rgba(245, 166, 35, 0.35), offset: Vector::ZERO, blur_radius: 24.0 } } else { Shadow::default() };
        button::Style { background: Some(Background::Color(bg)), text_color: fg, border: border(line, 1.0, 999.0), shadow, snap: true }
    }
}

// ── Inputs ──────────────────────────────────────────────────────────

pub fn input_style(_: &Theme, status: text_input::Status) -> text_input::Style {
    let line = match status {
        text_input::Status::Focused { .. } => GOLD,
        text_input::Status::Hovered => BORDER_GOLD,
        _ => BORDER,
    };
    text_input::Style {
        background: Background::Color(rgba(0, 0, 0, 0.3)),
        border: border(line, 1.0, RADIUS_SM),
        icon: SUB,
        placeholder: MUTED,
        value: TEXT,
        selection: with_alpha(GOLD, 0.35),
    }
}

/// A cell of the notation grid while it is edited.
pub fn cell_input_style(_: &Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(ACTIVE),
        border: border(GOLD, 1.5, 6.0),
        icon: SUB,
        placeholder: MUTED,
        value: TEXT,
        selection: with_alpha(GOLD, 0.35),
    }
}

pub fn pick_style(_: &Theme, status: pick_list::Status) -> pick_list::Style {
    let line = match status {
        pick_list::Status::Hovered | pick_list::Status::Opened { .. } => BORDER_GOLD,
        _ => BORDER,
    };
    pick_list::Style { text_color: TEXT, placeholder_color: MUTED, handle_color: GOLD, background: Background::Color(rgba(0, 0, 0, 0.3)), border: border(line, 1.0, RADIUS_SM) }
}

pub fn slider_style(_: &Theme, status: slider::Status) -> slider::Style {
    let handle = if matches!(status, slider::Status::Hovered | slider::Status::Dragged) { GOLD_LIGHT } else { GOLD };
    slider::Style {
        rail: slider::Rail { backgrounds: (Background::Color(GOLD), Background::Color(rgba(255, 255, 255, 0.1))), width: 4.0, border: border(Color::TRANSPARENT, 0.0, 2.0) },
        handle: slider::Handle { shape: slider::HandleShape::Circle { radius: 7.0 }, background: Background::Color(handle), border_width: 2.0, border_color: BG },
    }
}

pub fn toggler_style(_: &Theme, status: toggler::Status) -> toggler::Style {
    let on = matches!(status, toggler::Status::Active { is_toggled: true } | toggler::Status::Hovered { is_toggled: true });
    toggler::Style {
        background: Background::Color(if on { GOLD } else { rgba(255, 255, 255, 0.1) }),
        background_border_width: 1.0,
        background_border_color: if on { GOLD } else { BORDER },
        foreground: Background::Color(if on { BG } else { SUB }),
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
        text_color: Some(TEXT),
        border_radius: None,
        padding_ratio: 0.1,
    }
}

// ── Small building blocks ───────────────────────────────────────────

pub fn t<'a>(s: impl text::IntoFragment<'a>) -> text::Text<'a> {
    text(s).font(BODY).size(14).color(TEXT)
}

pub fn sub<'a>(s: impl text::IntoFragment<'a>) -> text::Text<'a> {
    text(s).font(BODY).size(13).color(SUB)
}

pub fn muted<'a>(s: impl text::IntoFragment<'a>) -> text::Text<'a> {
    text(s).font(BODY).size(12).color(MUTED)
}

/// .panel-title: small caps gold
pub fn panel_title<'a>(s: impl text::IntoFragment<'a>) -> text::Text<'a> {
    text(s).font(SEMI).size(13).color(GOLD)
}

/// A hero title with its last words in gold.
pub fn hero<'a>(plain: &'a str, gold: &'a str, subtitle: &'a str) -> Element<'a, Message> {
    column![
        row![text(plain).font(DISPLAY_BOLD).size(38).color(TEXT), text(gold).font(DISPLAY_BOLD).size(38).color(GOLD)].spacing(12).wrap(),
        text(subtitle).font(BODY).size(16).color(SUB),
    ]
    .spacing(12)
    .max_width(820)
    .into()
}

pub fn card<'a>(content: impl Into<Element<'a, Message>>) -> container::Container<'a, Message> {
    container(content).padding(20).style(card_style).width(Length::Fill)
}

pub fn btn<'a>(label: impl text::IntoFragment<'a>, msg: Message) -> button::Button<'a, Message> {
    button(text(label).font(MEDIUM).size(13)).padding([7, 14]).style(ghost_btn).on_press(msg)
}

pub fn btn_maybe<'a>(label: impl text::IntoFragment<'a>, msg: Option<Message>) -> button::Button<'a, Message> {
    button(text(label).font(MEDIUM).size(13)).padding([7, 14]).style(ghost_btn).on_press_maybe(msg)
}

pub fn cta<'a>(label: impl text::IntoFragment<'a>, msg: Option<Message>) -> button::Button<'a, Message> {
    button(text(label).font(SEMI).size(14)).padding([9, 20]).style(primary_btn).on_press_maybe(msg)
}

pub fn choice<'a>(label: impl text::IntoFragment<'a>, selected: bool, msg: Message) -> button::Button<'a, Message> {
    button(text(label).font(MEDIUM).size(13)).padding([7, 12]).style(choice_btn(selected)).on_press(msg)
}

/// An option of a drop-down: shown by its label, chosen by its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Opt {
    pub value: String,
    pub label: String,
}

impl std::fmt::Display for Opt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub fn opts<V: ToString, L: ToString>(items: impl IntoIterator<Item = (V, L)>) -> Vec<Opt> {
    items.into_iter().map(|(v, l)| Opt { value: v.to_string(), label: l.to_string() }).collect()
}

pub fn select<'a>(options: Vec<Opt>, value: &str, on: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    let selected = options.iter().find(|o| o.value == value).cloned();
    pick_list(options, selected, move |o: Opt| on(o.value)).font(BODY).text_size(13).padding([6, 10]).style(pick_style).into()
}

pub fn select_placeholder<'a>(options: Vec<Opt>, value: &str, placeholder: &'a str, on: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    let selected = options.iter().find(|o| o.value == value).cloned();
    pick_list(options, selected, move |o: Opt| on(o.value)).placeholder(placeholder).font(BODY).text_size(13).padding([6, 10]).style(pick_style).into()
}

pub fn input<'a>(placeholder: &str, value: &str, on: impl Fn(String) -> Message + 'a) -> text_input::TextInput<'a, Message> {
    text_input(placeholder, value).on_input(on).font(BODY).size(13).padding([7, 10]).style(input_style)
}

pub fn num_input<'a>(value: &str, on: impl Fn(String) -> Message + 'a, submit: Message, width: f32) -> Element<'a, Message> {
    text_input("", value).on_input(on).on_submit(submit).font(SEMI).size(14).padding([6, 8]).width(width).align_x(Alignment::Center).style(input_style).into()
}

/// A labelled volume-style slider with its value after it.
pub fn level<'a>(name: &'a str, value: i32, range: std::ops::RangeInclusive<i32>, shown: String, on: impl Fn(i32) -> Message + 'a) -> Element<'a, Message> {
    row![
        text(name).font(MEDIUM).size(13).color(SUB).width(84),
        slider(range, value, on).style(slider_style).width(Length::Fill),
        text(shown).font(SEMI).size(12).color(GOLD).width(46).align_x(Alignment::End),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

pub fn switch<'a>(label: &'a str, on: bool, msg: impl Fn(bool) -> Message + 'a) -> Element<'a, Message> {
    toggler(on).label(label).on_toggle(msg).size(18).text_size(13).font(BODY).spacing(8).style(toggler_style).into()
}

/// A thin progress bar (.tool-progress).
pub fn bar<'a>(fraction: f32, color: Color) -> Element<'a, Message> {
    let f = fraction.clamp(0.0, 1.0);
    let filled: Element<'a, Message> = if f > 0.0 {
        container(Space::new()).width(Length::FillPortion((f * 1000.0).round().max(1.0) as u16)).height(6).style(fill_style(color, 3.0)).into()
    } else {
        Space::new().width(0).into()
    };
    let rest = ((1.0 - f) * 1000.0).round() as u16;
    let mut r = row![filled];
    if rest > 0 {
        r = r.push(Space::new().width(Length::FillPortion(rest)));
    }
    container(r).height(6).width(Length::Fill).style(fill_style(rgba(255, 255, 255, 0.08), 3.0)).into()
}

pub fn tag<'a>(label: impl text::IntoFragment<'a>, gold: bool) -> Element<'a, Message> {
    container(text(label).font(MEDIUM).size(12).color(if gold { GOLD } else { TEXT }))
        .padding([4, 10])
        .style(if gold { tag_gold_style } else { tag_style })
        .into()
}

/// A labelled field (.carnatic-fields label, .tool-grid label).
pub fn field<'a>(label: &'a str, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row![text(label).font(MEDIUM).size(13).color(SUB), control.into()].spacing(8).align_y(Alignment::Center).into()
}

/// A collapsible section (.tool-box <details>).
pub fn tool_box<'a>(title: &'a str, subtitle: &'a str, open: bool, toggle: Message, body: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let head = button(
        row![
            text(if open { "▾" } else { "▸" }).size(13).color(GOLD),
            text(title).font(SEMI).size(14).color(TEXT),
            text(subtitle).font(BODY).size(12).color(MUTED),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([10, 14])
    .width(Length::Fill)
    .style(link_btn(false))
    .on_press(toggle);
    let mut c = column![head];
    if open {
        c = c.push(container(body).padding(iced::Padding { top: 0.0, right: 16.0, bottom: 14.0, left: 16.0 }));
    }
    container(c).style(inset_style).width(Length::Fill).into()
}

pub fn spacer() -> Space {
    Space::new().width(Length::Fill)
}

pub fn vspace(h: f32) -> Space {
    Space::new().height(h)
}
