//! Home, the Hindustani overview and Your Progress.

use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length};

use super::icons::*;
use super::style::*;
use crate::app::{App, Message, Modal};
use crate::ctx::Page;
use crate::games::SAM_STAGES;
use crate::riyaz;

fn tool_card<'a>(glyph: Icon, title: &'a str, body: &'a str, meta: Option<String>, msg: Message) -> Element<'a, Message> {
    let mut c = column![text(title).font(DISPLAY).size(18).color(TEXT), text(body).font(BODY).size(14).color(SUB)].spacing(8);
    if let Some(m) = meta {
        c = c.push(row![dot(GREEN, 7.0), text(m).font(SEMI).size(12).color(GREEN)].spacing(7).align_y(Alignment::Center));
    }
    button(
        row![
            container(icon(glyph, 24.0, GOLD_LIGHT)).center(48).style(medallion_style),
            c.width(Length::Fill),
            container(icon(Icon::ChevronRight, 18.0, with_alpha(GOLD, 0.6))).center_y(48),
        ]
        .spacing(16)
        .align_y(Alignment::Start),
    )
    .padding(20)
    .width(Length::Fill)
    .style(card_btn)
    .on_press(msg)
    .into()
}

fn grid<'a>(cards: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut rows = column![].spacing(16);
    let mut it = cards.into_iter();
    loop {
        match (it.next(), it.next()) {
            (Some(a), Some(b)) => rows = rows.push(row![a, b].spacing(16)),
            (Some(a), None) => {
                rows = rows.push(row![a, container(text("")).width(Length::Fill)].spacing(16));
                break;
            }
            _ => break,
        }
    }
    rows.into()
}

fn group<'a>(title: &'a str, subtitle: &'a str, cards: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    column![
        row![text(title).font(DISPLAY).size(20).color(TEXT), sub(subtitle)].spacing(14).align_y(Alignment::Center),
        grid(cards)
    ]
    .spacing(14)
    .into()
}

pub fn home(app: &App) -> Element<'_, Message> {
    let mut page = column![
        super::style::hero(
            "Free Indian Classical Music",
            "Practice Tools",
            "Lehra player, tanpura drone, Carnatic shruti box, talam keeper, notation editor and ear-training games — everything you need for your daily riyaz, free and offline on your computer."
        ),
        row![
            cta("Start a lehra", Some(Message::Nav(Page::Lehra))),
            button(icon_label(Icon::Gauge, "Tune up", TEXT)).padding([9, 20]).style(ghost_btn).on_press(Message::OpenModal(Modal::Tuner)),
        ]
        .spacing(12),
    ]
    .spacing(22);

    // Continue your riyaz
    let s = riyaz::summary(&app.ctx.store, app.lehra.running_seconds());
    if app.lehra.raag.is_some() || s.total > 0 {
        let title = app.lehra.raag.clone().unwrap_or_else(|| "Lehra Player".into());
        let subline = if app.lehra.raag.is_some() {
            [app.lehra.instrument.clone(), app.lehra.taal.as_deref().map(|t| crate::catalogue::short_taal(t).to_string()), Some(format!("{} BPM", app.lehra.bpm))]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ")
        } else {
            "Choose an instrument, taal and raag to begin.".into()
        };
        let goal = s.goal_secs.max(60);
        let today = if s.today >= goal {
            format!("Today's goal met: {}", riyaz::format_practice(s.today))
        } else {
            format!("{} of {} min today", riyaz::format_practice(s.today), goal / 60)
        };
        let streak = if s.streak > 0 { format!("{}-day streak", s.streak) } else { String::new() };
        page = page.push(
            container(
                row![
                    column![muted("CONTINUE YOUR RIYAZ"), text(title).font(DISPLAY).size(22).color(TEXT), sub(subline)].spacing(4).width(Length::FillPortion(3)),
                    column![row![t(today), spacer(), text(streak).font(SEMI).size(12).color(GOLD)], bar(s.today as f32 / goal as f32, GOLD)]
                        .spacing(8)
                        .width(Length::FillPortion(2)),
                    cta("Open the Lehra Player", Some(Message::Nav(Page::Lehra))),
                ]
                .spacing(24)
                .align_y(Alignment::Center),
            )
            .padding(22)
            .style(card_gold_style),
        );
    }

    // what is sounding right now, shown on its card
    let lehra_live = app.lehra.is_playing.then(|| format!("Playing{}", app.lehra.raag.as_deref().map(|r| format!(" · {r}")).unwrap_or_default()));
    let carnatic_live = match (app.carnatic.shruti_playing(), app.carnatic.talam_running()) {
        (true, true) => Some("Shruti and talam on".to_string()),
        (true, false) => Some("Shruti on".to_string()),
        (false, true) => Some("Talam running".to_string()),
        _ => None,
    };
    page = page.push(group(
        "Daily riyaz",
        "Accompaniment, drone, tuning and ear training",
        vec![
            tool_card(Icon::Waveform, "Lehra Player", "Sarangi, harmonium, sitar or esraj for tabla and Kathak riyaz, in any taal, tempo and Sa.", lehra_live, Message::Nav(Page::Lehra)),
            tool_card(Icon::Drone, "Carnatic Shruti & Talam", "Tanpura or reed shruti box at any kattai, and a talam keeper for all 35 suladi talas.", carnatic_live, Message::Nav(Page::Carnatic)),
            tool_card(Icon::Gauge, "Swar Tuner", "Sing or play: see your swar and how many cents sharp or flat, against your Sa.", None, Message::OpenModal(Modal::Tuner)),
            tool_card(Icon::Target, "Riyaz Games", "Swar Pehchaan trains your ear; Sam Pakdo trains your laya, judged to the millisecond.", None, Message::Nav(Page::Games)),
        ],
    ));
    page = page.push(group(
        "Compose",
        "Write your compositions down, hear them, share them",
        vec![tool_card(
            Icon::Pen,
            "Notation Editor",
            "Bhatkhande or Paluskar notation for tabla and vocal compositions; hear it, share it, print it.",
            None,
            Message::Nav(Page::Notation),
        )],
    ));
    page = page.push(
        row![
            sub("Browse by tradition:"),
            button(text("Hindustani").font(MEDIUM).size(13)).padding(0).style(link_btn(false)).on_press(Message::Nav(Page::Hindustani)),
            muted("·"),
            button(text("Carnatic").font(MEDIUM).size(13)).padding(0).style(link_btn(false)).on_press(Message::Nav(Page::Carnatic)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    let features = [
        ("Tabla Practice Lehra", "Lehra player for tabla riyaz in Teentaal, Jhaptaal, Ektaal, Roopak, Dhamar, Sool Taal and rarer taals, on sarangi, harmonium, sitar or esraj at any tempo."),
        ("Tanpura Drone", "Continuous tanpura accompaniment at any Sa and pitch, for vocal and instrument riyaz."),
        ("Carnatic Shruti Box", "Reed shruti box or plucked tanpura at any of 12 kattais for Carnatic vocal and instrument practice."),
        ("Talam Keeper", "Metronome for Adi tala, Rupaka, Misra Chapu, Khanda Chapu and all 35 suladi talas with kalai and nadai subdivisions."),
        ("Bhatkhande Notation Editor", "Write, play and export tabla compositions, bandish and vocal compositions in Bhatkhande or Paluskar notation, in English or Hindi."),
        ("Swar Ear Training", "Identify swars by ear against a Sa drone with Swar Pehchaan; improve tabla timing with Sam Pakdo."),
    ];
    page = page.push(card(
        column![text("Everything for your daily riyaz").font(DISPLAY).size(18).color(TEXT)]
            .extend(features.into_iter().map(|(a, b)| {
                row![container(icon(Icon::Check, 15.0, GOLD)).padding([2, 0]), text(a).font(SEMI).size(14).color(GOLD).width(220), sub(b).width(Length::Fill)].spacing(12).into()
            }))
            .spacing(12),
    ));
    page.into()
}

pub fn hindustani<'a>() -> Element<'a, Message> {
    column![
        super::style::hero(
            "Hindustani",
            "Music Suite",
            "Free tools for Hindustani riyaz: tabla practice lehra, tanpura drone, Bhatkhande notation editor — all offline on your computer."
        ),
        grid(vec![
            tool_card(
                Icon::Waveform,
                "Lehra Player",
                "Lehra for tabla riyaz in Teentaal, Jhaptaal, Ektaal and more — sarangi, harmonium, sitar and esraj at any tempo and Sa.",
                None,
                Message::Nav(Page::Lehra)
            ),
            tool_card(
                Icon::Pen,
                "Notation Editor",
                "Write tabla compositions, bandish and vocal notation in Bhatkhande or Paluskar style, play them back and export as PDF.",
                None,
                Message::Nav(Page::Notation)
            ),
        ]),
    ]
    .spacing(28)
    .into()
}

fn tile<'a>(value: String, label: &'a str) -> Element<'a, Message> {
    container(column![text(value).font(DISPLAY).size(24).color(GOLD), muted(label)].spacing(4).align_x(Alignment::Center))
        .padding([16, 12])
        .width(Length::Fill)
        .center_x(Length::Fill)
        .style(inset_style)
        .into()
}

pub fn progress(app: &App) -> Element<'_, Message> {
    let s = riyaz::summary(&app.ctx.store, app.lehra.running_seconds());
    let p = &app.games.progress;
    let stars: u32 = SAM_STAGES.iter().map(|st| p.sam_stars.get(st.id).copied().unwrap_or(0)).sum();
    let streak = if s.streak > 0 { format!("{} day{}", s.streak, if s.streak == 1 { "" } else { "s" }) } else { "—".into() };
    let days = if s.days > 0 {
        format!("Practised on {} day{} so far.", s.days, if s.days == 1 { "" } else { "s" })
    } else {
        "Nothing logged yet — time is counted whenever a lehra is playing.".into()
    };
    column![
        super::style::hero("Your", "Progress", "Your riyaz and your game scores, in one place."),
        card(
            column![
                row![
                    tile(riyaz::format_practice(s.today), "Riyaz today"),
                    tile(riyaz::format_practice(s.week), "Last 7 days"),
                    tile(riyaz::format_practice(s.total), "All time"),
                ]
                .spacing(12),
                row![
                    tile(streak, "Streak"),
                    tile(if p.swar_best > 0 { p.swar_best.to_string() } else { "—".into() }, "Swar Pehchaan best"),
                    tile(format!("{stars} / {}", SAM_STAGES.len() * 3), "Sam Pakdo stars"),
                ]
                .spacing(12),
                sub(days),
                row![
                    btn("Practise with a lehra", Message::Nav(Page::Lehra)),
                    btn("Play a game", Message::Nav(Page::Games)),
                    btn("Weekly chart & daily goal", Message::OpenModal(Modal::Stats)),
                ]
                .spacing(10),
                muted("Your riyaz log, daily goal and game scores are kept on this computer only."),
            ]
            .spacing(16)
        ),
    ]
    .spacing(28)
    .into()
}
