//! The Notation Studio page.

use iced::widget::{button, column, container, row, text, text_input, Space};
use iced::{Alignment, Element, Length};

use super::icons::*;
use super::style::*;
use crate::app::{App, Message, Modal};
use crate::notation::{matras_per_line, palette, templates, Cell, Lang, Mode, Modifier, Msg, System, CELL_INPUT, FORMAT_OPTS, TAALS};

fn m(msg: Msg) -> Message {
    Message::Notation(msg)
}

const CELL_W: f32 = 58.0;
const FIT: usize = 16;

pub fn view(app: &App) -> Element<'_, Message> {
    row![sidebar(app), workspace(app)].spacing(20).align_y(Alignment::Start).width(Length::Fill).into()
}

fn sidebar(app: &App) -> Element<'_, Message> {
    let n = &app.notation;
    let q = n.palette_search.trim().to_lowercase();
    let items = palette(n.mode, n.language).iter().filter(|p| q.is_empty() || p.to_lowercase().contains(&q)).map(|p| {
        button(text(*p).font(SEMI).size(14).center()).width(Length::Fill).padding([8, 4]).style(choice_btn(false)).on_press(m(Msg::Insert(p.to_string()))).into()
    });
    let mut grid = column![].spacing(6);
    let all: Vec<Element<'_, Message>> = items.collect();
    let mut it = all.into_iter();
    loop {
        match (it.next(), it.next()) {
            (Some(a), Some(b)) => grid = grid.push(row![a, b].spacing(6)),
            (Some(a), None) => {
                grid = grid.push(row![a, Space::new().width(Length::Fill)].spacing(6));
                break;
            }
            _ => break,
        }
    }
    container(column![panel_title("PALETTE"), input("Search...", &n.palette_search, |s| m(Msg::PaletteSearch(s))), grid].spacing(12))
        .padding(16)
        .width(200)
        .style(card_style)
        .into()
}

fn toggle_group<'a, T: Copy + PartialEq + 'a>(items: &[(T, &'a str)], current: T, msg: impl Fn(T) -> Msg) -> Element<'a, Message> {
    container(row(items.iter().map(|&(v, label)| choice(label, v == current, m(msg(v))).padding([5, 12]).into())).spacing(2))
        .padding(3)
        .style(outline_style(rgba_black(), BORDER, RADIUS_SM))
        .into()
}

fn rgba_black() -> iced::Color {
    iced::Color::from_rgba8(0, 0, 0, 0.25)
}

fn workspace(app: &App) -> Element<'_, Message> {
    let n = &app.notation;
    let toggles = row![
        toggle_group(&[(Mode::Tabla, "Tabla"), (Mode::Vocal, "Vocal")], n.mode, Msg::Mode),
        toggle_group(&[(System::Bhatkhande, "Bhatkhande"), (System::Paluskar, "Paluskar")], n.system, Msg::System),
        toggle_group(&[(Lang::En, "English"), (Lang::Hi, "हिंदी")], n.language, Msg::Lang),
    ]
    .spacing(10)
    .wrap();
    let actions = row![
        tip(round_icon(if n.is_playing() { Icon::Pause } else { Icon::Play }, 14.0, 36.0, n.is_playing(), false).on_press(m(Msg::TogglePlay)), if n.is_playing() { "Pause" } else { "Play the composition" }),
        muted(format!("{} BPM", n.bpm)),
        if n.saved_flash.is_some() {
            button(icon_label(Icon::Check, "Saved", GREEN)).padding([8, 16]).style(ghost_btn).on_press(Message::OpenModal(Modal::NotationLibrary))
        } else {
            btn("Save / Share", Message::OpenModal(Modal::NotationLibrary))
        },
        tip(icon_btn(Icon::Undo, 15.0, n.can_undo().then(|| m(Msg::Undo))), "Undo (Ctrl+Z)"),
        tip(icon_btn(Icon::Redo, 15.0, n.can_redo().then(|| m(Msg::Redo))), "Redo (Ctrl+Y)"),
        btn_maybe(if n.exporting_pdf { "PDF…" } else { "PDF" }, (!n.exporting_pdf).then(|| m(Msg::ExportPdf))),
        tip(icon_btn(Icon::Help, 16.0, Some(Message::OpenModal(Modal::NotationHelp))), "How notation works"),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let taal_opts = opts(TAALS.iter().map(|t| (t.id, format!("{} ({})", t.name, t.matras))));
    let tmpl_opts = opts(templates(n.mode).iter().map(|t| (t.id, t.name)));
    let formats = row(FORMAT_OPTS.iter().map(|(md, icon, title)| {
        let active = n.lines.get(n.active.0).and_then(|l| l.get(n.active.1)).is_some_and(|c| c.modifier == *md && md.is_some());
        iced::widget::tooltip(
            button(text(*icon).font(SEMI).size(15).center()).width(40).height(32).style(choice_btn(active)).on_press(m(Msg::Format(*md))),
            container(text(*title).font(BODY).size(12)).padding([4, 8]).style(modal_style),
            iced::widget::tooltip::Position::Bottom,
        )
        .into()
    }))
    .spacing(4);
    let toolbar = row![
        select(taal_opts, &n.taal, |v| m(Msg::Taal(v))),
        select_placeholder(tmpl_opts, "", "Templates...", |v| m(Msg::Template(v))),
        spacer(),
        formats,
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let title = text_input("Composition Title", &n.title)
        .on_input(|s| m(Msg::Title(s)))
        .font(DISPLAY_BOLD)
        .size(26)
        .padding([6, 10])
        .align_x(Alignment::Center)
        .style(|_, status| {
            let mut s = input_style(&iced::Theme::Dark, status);
            if !matches!(status, text_input::Status::Focused { .. }) {
                s.background = iced::Background::Color(iced::Color::TRANSPARENT);
                s.border.color = iced::Color::TRANSPARENT;
            }
            s
        });

    let document = container(
        column![title, grid(app), container(button(icon_label(Icon::Plus, "Add line", TEXT)).padding([8, 18]).style(ghost_btn).on_press(m(Msg::AddLine))).center_x(Length::Fill)]
            .spacing(18),
    )
    .padding(24)
    .width(Length::Fill)
    .style(card_gold_style);

    column![row![toggles, spacer(), actions].spacing(12).align_y(Alignment::Center), toolbar, document].spacing(14).width(Length::Fill).into()
}

fn marks<'a>(cell: &Cell, system: System) -> (Option<&'a str>, Option<&'a str>, bool) {
    // (above, below, underline bar)
    match (cell.modifier, system) {
        (Some(Modifier::Underline), System::Bhatkhande) => (None, None, true),
        (Some(Modifier::DotBelow), System::Bhatkhande) => (None, Some("•"), false),
        (Some(Modifier::DotAbove), System::Bhatkhande) => (Some("•"), None, false),
        (Some(Modifier::Vertical), System::Bhatkhande) => (Some("|"), None, false),
        (Some(Modifier::Underline), System::Paluskar) => (None, Some("/"), false),
        (Some(Modifier::Vertical), System::Paluskar) => (None, Some("\\"), false),
        (Some(Modifier::DotBelow), System::Paluskar) => (Some("•"), None, false),
        (Some(Modifier::DotAbove), System::Paluskar) => (Some("|"), None, false),
        (None, _) => (None, None, false),
    }
}

fn cell_view<'a>(app: &'a App, l: usize, mi: usize, cell: &'a Cell) -> Element<'a, Message> {
    let n = &app.notation;
    let active = n.active == (l, mi);
    let playing = n.playing_cell == Some((l, mi));
    let (above, below, underline) = marks(cell, n.system);
    let mark = |s: Option<&'a str>| -> Element<'a, Message> {
        match s {
            Some(s) => text(s).font(SEMI).size(10).color(GOLD).height(12).into(),
            None => Space::new().height(12).into(),
        }
    };
    let content: Element<'a, Message> = if active {
        text_input("", &cell.content)
            .id(CELL_INPUT)
            .on_input(|s| m(Msg::CellInput(s)))
            .on_submit(m(Msg::CellNext))
            .font(SEMI)
            .size(15)
            .padding([3, 2])
            .align_x(Alignment::Center)
            .style(cell_input_style)
            .into()
    } else {
        let mut c = column![text(cell.content.as_str()).font(SEMI).size(15).color(if cell.content == "-" || cell.content == "ऽ" { MUTED } else { TEXT }).center()]
            .align_x(Alignment::Center);
        if underline {
            c = c.push(container(Space::new()).width(22).height(2).style(fill_style(GOLD, 1.0)));
        }
        button(c).padding([3, 2]).width(Length::Fill).style(move |_, status| button::Style {
            background: Some(iced::Background::Color(if playing {
                with_alpha(GOLD, 0.30)
            } else if matches!(status, button::Status::Hovered) {
                HOVER
            } else {
                iced::Color::TRANSPARENT
            })),
            text_color: TEXT,
            border: iced::Border { color: iced::Color::TRANSPARENT, width: 0.0, radius: 6.0.into() },
            shadow: iced::Shadow::default(),
            snap: true,
        })
        .on_press(m(Msg::Select(l, mi)))
        .into()
    };
    column![mark(above), content, mark(below)].align_x(Alignment::Center).width(CELL_W).into()
}

fn grid(app: &App) -> Element<'_, Message> {
    let n = &app.notation;
    let cfg = n.config();
    let per_line = matras_per_line(cfg.vibhags, FIT);
    // vibhag starts → marker
    let mut starts = Vec::new();
    let mut acc = 0;
    for (vi, &v) in cfg.vibhags.iter().enumerate() {
        let mut marker = cfg.tali_khali.get(vi).copied().unwrap_or("").to_string();
        if n.system == System::Paluskar {
            marker = match marker.as_str() {
                "X" => "1".into(),
                "0" => "+".into(),
                o => o.into(),
            };
        }
        starts.push((acc, marker));
        acc += v;
    }
    let mut rows = column![].spacing(14);
    for (l, line) in n.lines.iter().enumerate() {
        // split the cycle at vibhag boundaries into displayed lines
        let mut segments: Vec<(usize, usize)> = Vec::new();
        let (mut seg_start, mut seg_len, mut pos) = (0, 0, 0);
        for &v in cfg.vibhags {
            if seg_len + v > per_line && seg_len > 0 {
                segments.push((seg_start, seg_len));
                seg_start = pos;
                seg_len = 0;
            }
            seg_len += v;
            pos += v;
        }
        segments.push((seg_start, seg_len));
        for (first, count) in segments {
            let mut cells = row![].spacing(0).align_y(Alignment::End);
            for mi in first..first + count {
                let vib = starts.iter().find(|(s, _)| *s == mi);
                if vib.is_some() && mi != first {
                    cells = cells.push(container(Space::new()).width(2).height(64).style(fill_style(BORDER_GOLD, 1.0)));
                }
                let head = row![
                    text(vib.map(|(_, mk)| mk.clone()).unwrap_or_default()).font(SEMI).size(11).color(GOLD).width(Length::Fill),
                    text((mi + 1).to_string()).font(BODY).size(10).color(MUTED),
                ]
                .width(CELL_W)
                .padding([0, 4]);
                let cell = line.get(mi).map(|c| cell_view(app, l, mi, c)).unwrap_or_else(|| Space::new().width(CELL_W).into());
                cells = cells.push(column![head, cell].spacing(2));
            }
            rows = rows.push(container(cells).padding([6, 6]).style(inset_style));
        }
    }
    rows.into()
}
