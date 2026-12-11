//! The Carnatic page: shruti box and talam keeper.

use iced::widget::{column, container, row, text};
use iced::{Alignment, Element, Length};

use super::icons::*;
use super::style::*;
use crate::app::{App, Message};
use crate::carnatic::{kriya_label, kriya_short, Kind, Msg, JATIS, KATTAI, TALAS};

fn m(msg: Msg) -> Message {
    Message::Carnatic(msg)
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let c = &app.carnatic;
    let s = &c.s;

    // Shruti
    let kattai = opts(KATTAI.iter().enumerate().map(|(i, (k, note, hz))| (i, format!("{k} kattai · {note} ({hz:.2} Hz)"))));
    let shruti = card(
        column![
            row![panel_title("SHRUTI"), live(c.shruti_playing()), spacer(), muted(c.sa_label())].spacing(12).align_y(Alignment::Center),
            row![
                field("Sa", select(kattai, &s.kattai.to_string(), |v| m(Msg::Kattai(v.parse().unwrap_or(2))))),
                field("Fine", num_input(&c.fine_text, |v| m(Msg::FineInput(v)), m(Msg::FineSubmit), 80.0)),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
            row![
                field("Sound", select(opts([("tanpura", "Tanpura (plucked)"), ("reed", "Shruti box (reed)")]), &s.sound, |v| m(Msg::Sound(v)))),
                field("With", select(opts([("pa", "Pa"), ("ma", "Ma"), ("ni", "Ni")]), &s.first, |v| m(Msg::First(v)))),
                field("Pace", select(opts([("slow", "Slow"), ("medium", "Medium"), ("fast", "Fast")]), &s.pace, |v| m(Msg::Pace(v)))),
            ]
            .spacing(14)
            .wrap(),
            level("Volume", s.shruti_vol as i32, 0..=100, format!("{}%", s.shruti_vol), |v| m(Msg::ShrutiVol(v as u32))),
            row![cta(if c.shruti_playing() { "Stop" } else { "Start" }, Some(m(Msg::ToggleShruti))), sub(c.shruti_status.as_str())].spacing(14).align_y(Alignment::Center),
            muted("Shortcuts: D starts or stops the drone."),
        ]
        .spacing(16),
    )
    .width(Length::FillPortion(1));

    // Talam
    let mut tala_opts = opts(TALAS.iter().map(|(id, name, _)| (*id, *name)));
    tala_opts.push(Opt { value: "custom".into(), label: "Other suladi tala…".into() });
    let mut fields = row![field("Tala", select(tala_opts, &s.tala, |v| m(Msg::Tala(v))))].spacing(12).align_y(Alignment::Center);
    if s.tala == "custom" {
        let fams = opts(crate::carnatic::FAMILIES.iter().map(|(id, _)| (*id, cap(id))));
        let jatis = opts(JATIS.iter().map(|(id, n)| (*id, format!("{} ({n})", cap(id)))));
        fields = fields.push(select(fams, &s.family, |v| m(Msg::Family(v)))).push(select(jatis, &s.jati, |v| m(Msg::Jati(v))));
    }
    let fields2 = row![
        field("Kalai", select(opts([(1, "1"), (2, "2")]), &s.kalai.to_string(), |v| m(Msg::Kalai(v.parse().unwrap_or(1))))),
        field(
            "Nadai",
            select(opts([(1, "—"), (2, "2"), (3, "Tisra 3"), (4, "Chatusra 4"), (5, "Khanda 5"), (7, "Misra 7")]), &s.nadai.to_string(), |v| m(Msg::Nadai(v.parse().unwrap_or(1))))
        ),
    ]
    .spacing(14)
    .align_y(Alignment::Center);
    let tempo = row![
        tip(button_step(Icon::Minus, -1), "Slower (↓)"),
        num_input(&c.bpm_text, |v| m(Msg::BpmInput(v)), m(Msg::BpmSubmit), 70.0),
        text("BPM").font(SEMI).size(13).color(SUB),
        tip(button_step(Icon::Plus, 1), "Faster (↑)"),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let st = &c.structure;
    let (now, count, now_kind, sam) = match c.current {
        Some((beat, cycle)) if c.talam_running() => {
            let b = &st.beats[beat.min(st.beats.len().saturating_sub(1))];
            (kriya_label(b), format!("Beat {} / {} · Avartanam {}", beat + 1, st.beats.len(), cycle + 1), Some(b.kind), beat == 0)
        }
        _ => ("—".to_string(), String::new(), None, false),
    };
    let kind_color = |k: Kind| match k {
        Kind::Clap => GOLD,
        Kind::Wave => BLUE,
        Kind::Finger => GOLD_LIGHT,
        Kind::Count | Kind::Hold => SUB,
    };
    let angas = row(st.angas.iter().map(|a| {
        let cells = row((a.start..a.start + a.length).filter_map(|i| st.beats.get(i).map(|b| (i, b))).map(|(i, b)| {
            let lit = c.talam_running() && c.current.is_some_and(|(beat, _)| beat == i);
            let color = kind_color(b.kind);
            let short = match b.kind {
                Kind::Finger => b.finger.unwrap_or("").to_string(),
                Kind::Count => "·".into(),
                Kind::Hold => "–".into(),
                _ => kriya_short(b).to_lowercase(),
            };
            container(column![text((i + 1).to_string()).font(SEMI).size(11).color(MUTED), text(short).font(MEDIUM).size(12).color(if lit { BG } else { color })].spacing(2).align_x(Alignment::Center))
                .padding([6, 6])
                .width(58)
                .center_x(58)
                .style(if lit {
                    outline_style(color, color, 8.0)
                } else if i == 0 {
                    outline_style(with_alpha(GOLD, 0.08), BORDER_GOLD, 8.0)
                } else {
                    outline_style(CARD, BORDER, 8.0)
                })
                .into()
        }))
        .spacing(4)
        .wrap();
        container(column![text(a.symbol.as_str()).font(DISPLAY).size(16).color(GOLD), cells].spacing(8)).padding(10).style(inset_style).into()
    }))
    .spacing(10)
    .wrap();
    let display = container(
        column![
            text(st.name.as_str()).font(DISPLAY).size(20).color(TEXT),
            text(now).font(DISPLAY_BOLD).size(30).color(match now_kind {
                Some(_) if sam => GOLD,
                Some(k) => kind_color(k),
                None => MUTED,
            }),
            sub(count),
            angas,
        ]
        .spacing(10)
        .align_x(Alignment::Center),
    )
    .padding(16)
    .width(Length::Fill)
    .center_x(Length::Fill)
    .style(inset_style);
    let talam = card(
        column![
            row![panel_title("TALAM"), live(c.talam_running()), spacer(), muted(format!("{} · {} aksharas", st.notation, st.beats.len()))].spacing(12).align_y(Alignment::Center),
            fields.wrap(),
            fields2,
            tempo,
            level("Volume", s.talam_vol as i32, 0..=100, format!("{}%", s.talam_vol), |v| m(Msg::TalamVol(v as u32))),
            display,
            row![cta(if c.talam_running() { "Stop" } else { "Start" }, Some(m(Msg::ToggleTalam))), muted("Space or T starts or stops · ↑↓ tempo")].spacing(14).align_y(Alignment::Center),
        ]
        .spacing(16),
    )
    .width(Length::FillPortion(1));

    column![
        super::style::hero(
            "Carnatic",
            "Suite",
            "Shruti box and tanpura at any kattai, plus talam keeper for Adi, Rupaka, Misra Chapu and all 35 suladi talas — free Carnatic practice tools on your computer."
        ),
        row![shruti, talam].spacing(20).align_y(Alignment::Start),
    ]
    .spacing(28)
    .into()
}

fn button_step<'a>(glyph: Icon, d: i32) -> Element<'a, Message> {
    iced::widget::button(container(icon(glyph, 16.0, GOLD)).center(Length::Fill))
        .padding(0)
        .width(34)
        .height(34)
        .style(round_btn(false, false))
        .on_press(m(Msg::BpmStep(d)))
        .into()
}
