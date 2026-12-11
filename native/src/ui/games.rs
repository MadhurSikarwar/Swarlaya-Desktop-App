//! Riyaz Games: the hub, Swar Pehchaan and Sam Pakdo.

use std::time::Duration;

use iced::widget::{button, canvas, column, container, mouse_area, row, text, Space};
use iced::{Alignment, Element, Length};

use super::draw;
use super::icons::*;
use super::style::*;
use crate::app::{App, Message};
use crate::games::{multiplier, stage_unlocked, swar, Mark, Msg, Panel, SamScreen, BLACK, LIVES, SAM_STAGES, SWAR_LEVELS, WHITE};

fn m(msg: Msg) -> Message {
    Message::Games(msg)
}

pub fn view(app: &App) -> Element<'_, Message> {
    let g = &app.games;
    let body = match g.panel {
        Panel::Hub => hub(app),
        Panel::Swar => swar_view(app),
        Panel::Sam => sam_view(app),
    };
    column![super::style::hero("Riyaz", "Games", "Train your ear and your laya — one round at a time."), body].spacing(28).into()
}

fn hub(app: &App) -> Element<'_, Message> {
    let p = &app.games.progress;
    let earned = p.earned_stars();
    let game_card = |glyph: Icon, title: &'static str, body: &'static str, meta: String, msg: Message| -> Element<'_, Message> {
        button(
            row![
                container(icon(glyph, 24.0, GOLD_LIGHT)).center(50).style(medallion_style),
                column![text(title).font(DISPLAY).size(20).color(TEXT), sub(body), text(meta).font(SEMI).size(12).color(GOLD)].spacing(8).width(Length::Fill),
                container(icon(Icon::ChevronRight, 18.0, with_alpha(GOLD, 0.6))).center_y(50),
            ]
            .spacing(16),
        )
        .padding(22)
        .width(Length::Fill)
        .style(card_btn)
        .on_press(msg)
        .into()
    };
    row![
        game_card(
            Icon::Note,
            "Swar Pehchaan",
            "A drone holds Sa, a swar is sung — which one was it? Three lives, rising levels.",
            if p.swar_best > 0 { format!("Best score: {}", p.swar_best) } else { "No score yet".into() },
            m(Msg::Open(Panel::Swar))
        ),
        game_card(
            Icon::Clock,
            "Sam Pakdo",
            "The lehra plays — tap exactly on sam. Six stages, from Teentaal to drut.",
            format!("{earned} / {} stars", SAM_STAGES.len() * 3),
            m(Msg::Open(Panel::Sam))
        ),
    ]
    .spacing(16)
    .into()
}

fn hud_item<'a>(label: &'a str, value: String, wide: bool) -> Element<'a, Message> {
    hud_box(label, text(value).font(DISPLAY).size(20).color(GOLD).into(), wide)
}

/// A HUD cell: a small label over its value.
fn hud_box<'a>(label: &'a str, value: Element<'a, Message>, wide: bool) -> Element<'a, Message> {
    container(column![muted(label), container(value).center_y(28)].spacing(2).align_x(Alignment::Center))
        .padding([8, 14])
        .width(if wide { Length::FillPortion(2) } else { Length::FillPortion(1) })
        .center_x(Length::Fill)
        .style(inset_style)
        .into()
}

fn top<'a>(title: &'a str) -> Element<'a, Message> {
    row![button(row![icon(Icon::ChevronLeft, 14.0, TEXT), text("Games").font(MEDIUM).size(13)].spacing(4).align_y(Alignment::Center)).padding([7, 14]).style(ghost_btn).on_press(m(Msg::Back)), panel_title(title).size(16)].spacing(16).align_y(Alignment::Center).into()
}

fn swar_view(app: &App) -> Element<'_, Message> {
    let g = &app.games;
    if let Some(r) = &g.swar_results {
        let mut c = column![
            muted("GAME OVER"),
            text(r.score.to_string()).font(DISPLAY_BOLD).size(52).color(GOLD),
            text(r.best.as_str()).font(SEMI).size(14).color(if r.new_best { GREEN } else { SUB }),
            sub(r.stats.as_str()),
        ]
        .spacing(10)
        .align_x(Alignment::Center);
        if !r.tricky.is_empty() {
            c = c.push(muted("TRICKY ONES")).push(column(r.tricky.iter().map(|s| t(s.as_str()).into())).spacing(4).align_x(Alignment::Center));
        }
        c = c.push(row![cta("Play again", Some(m(Msg::SwarStart))), btn("Games", m(Msg::Back))].spacing(10));
        return card(column![top("Swar Pehchaan"), container(c).center_x(Length::Fill)].spacing(20)).into();
    }
    let (score, level, streak, lives) = match &g.swar {
        Some(s) => (s.score, s.level, s.streak, s.lives),
        None => (0, g.pool_level, 0, LIVES),
    };
    let hearts = container(
        row((0..LIVES).map(|i| if i < lives { icon(Icon::Heart, 18.0, RED) } else { icon(Icon::HeartOutline, 18.0, with_alpha(RED, 0.4)) })).spacing(4),
    );
    let hud = row![
        hud_item("Score", score.to_string(), false),
        hud_item("Level", format!("{} · {}", level + 1, SWAR_LEVELS[level].name), true),
        hud_item("Streak", format!("×{}", multiplier(streak)), false),
        hud_box("Lives", hearts.into(), false),
    ]
    .spacing(10);
    let orb_color = match g.orb_mark {
        Some(Mark::Right) => GREEN,
        Some(Mark::Wrong) => RED,
        None => GOLD,
    };
    let pulse = g.orb_pulse.map(|t| (1.0 - t.elapsed().as_secs_f32() / 0.6).max(0.0)).unwrap_or(0.0);
    let orb = button(text(g.orb.as_str()).font(DISPLAY_BOLD).size(34).color(orb_color).center())
        .width(110.0 + pulse * 10.0)
        .height(110.0 + pulse * 10.0)
        .style(move |_, _| button::Style {
            background: Some(iced::Background::Color(with_alpha(orb_color, 0.10 + pulse * 0.15))),
            text_color: orb_color,
            border: iced::Border { color: with_alpha(orb_color, 0.6), width: 2.0, radius: 999.0.into() },
            shadow: iced::Shadow { color: with_alpha(orb_color, 0.3), offset: iced::Vector::ZERO, blur_radius: 30.0 },
            snap: true,
        })
        .on_press(m(Msg::SwarReplay));

    // the keyboard: white keys with the komal/tivra keys above them
    let pool = g.swar_pool();
    let key = |id: char, black: bool| -> Element<'_, Message> {
        let s = swar(id);
        let enabled = pool.contains(&id) && g.swar.as_ref().is_some_and(|sg| !sg.locked && sg.question.is_some());
        let mark = g.marks.get(&id).copied();
        let (bg, fg, line) = match mark {
            Some(Mark::Right) => (with_alpha(GREEN, 0.25), GREEN, GREEN),
            Some(Mark::Wrong) => (with_alpha(RED, 0.2), RED, RED),
            None if !pool.contains(&id) => (with_alpha(BG_RAISED, 0.6), FAINT, BORDER),
            None if black => (BG_RAISED, TEXT, BORDER_GOLD),
            None => (CARD, TEXT, BORDER),
        };
        let mut label = column![text(s.1).font(SEMI).size(if black { 13 } else { 16 }).color(fg)].align_x(Alignment::Center);
        if let Some(q) = s.2 {
            label = label.push(text(q).font(BODY).size(10).color(SUB));
        }
        button(label)
            .width(if black { 56 } else { 68 })
            .height(if black { 52 } else { 70 })
            .padding([8, 4])
            .style(move |_, status| button::Style {
                background: Some(iced::Background::Color(if matches!(status, button::Status::Hovered) && mark.is_none() { HOVER } else { bg })),
                text_color: fg,
                border: iced::Border { color: line, width: 1.0, radius: 10.0.into() },
                shadow: iced::Shadow::default(),
                snap: true,
            })
            .on_press_maybe(enabled.then(|| m(Msg::SwarAnswer(id))))
            .into()
    };
    let white_w = 68.0 + 6.0;
    let mut black_row = row![].spacing(0);
    let mut x = 0.0;
    for (id, after) in BLACK {
        let target = after as f32 * white_w - 28.0 - 3.0;
        black_row = black_row.push(Space::new().width(target - x));
        black_row = black_row.push(key(id, true));
        x = target + 56.0;
    }
    let white_row = row(WHITE.iter().map(|&id| key(id, false))).spacing(6);
    let keyboard = column![black_row, white_row].spacing(6);

    let playing = g.swar.is_some();
    let actions = row![
        cta(if playing { "Restart" } else { "Start" }, Some(m(Msg::SwarStart))),
        btn("Hear Sa", m(Msg::SwarHearSa)),
    ]
    .spacing(10);
    card(
        column![
            top("Swar Pehchaan"),
            hud,
            container(column![orb, t(g.prompt.as_str()).center(), keyboard, actions].spacing(18).align_x(Alignment::Center)).center_x(Length::Fill),
            muted("Keyboard: S R G M P D N · Shift + R G D N for komal, Shift + M for tivra · Space plays it again"),
        ]
        .spacing(20),
    )
    .into()
}

fn sam_view(app: &App) -> Element<'_, Message> {
    let g = &app.games;
    match g.sam_screen {
        SamScreen::Stages => {
            let p = &g.progress;
            let list = column(SAM_STAGES.iter().enumerate().map(|(i, st)| {
                let open = stage_unlocked(i, &p.sam_stars);
                let got = p.sam_stars.get(st.id).copied().unwrap_or(0);
                let best = p.sam_best.get(st.id).copied().unwrap_or(0);
                button(
                    row![
                        text(format!("{}", i + 1)).font(DISPLAY_BOLD).size(20).color(if open { GOLD } else { FAINT }).width(30),
                        column![text(st.title).font(SEMI).size(15).color(if open { TEXT } else { MUTED }), sub(st.sub)].spacing(2).width(Length::Fill),
                        column![
                            if open { stars(got, 16.0) } else { icon(Icon::Lock, 16.0, MUTED) },
                            muted(if best > 0 { format!("Best {best}") } else { String::new() })
                        ]
                        .align_x(Alignment::End),
                    ]
                    .spacing(14)
                    .align_y(Alignment::Center),
                )
                .padding([12, 16])
                .width(Length::Fill)
                .style(choice_btn(false))
                .on_press_maybe(open.then(|| m(Msg::SamStart(i))))
                .into()
            }))
            .spacing(8);
            card(
                column![
                    top("Sam Pakdo"),
                    sub("Sam is the first, heaviest beat of the taal cycle — the X on the wheel. Listen to one cycle, then tap on every sam. Earn a star to unlock the next stage."),
                    list
                ]
                .spacing(18),
            )
            .into()
        }
        SamScreen::Play => {
            let (score, combo, count, taal) = match &g.round {
                Some(r) => (r.score, r.combo, format!("{} / {}", r.hits.len(), r.cycles), Some(r.taal)),
                None => (0, 0, "0 / 0".into(), None),
            };
            let hud = row![
                hud_item("Score", score.to_string(), false),
                hud_item("Combo", if combo > 1 { format!("×{combo}") } else { "—".into() }, false),
                hud_item("Sam", count, false)
            ]
            .spacing(10);
            let flash = g.hit_flash.map(|t| (1.0 - t.elapsed().as_secs_f32() / 0.35).max(0.0)).unwrap_or(0.0);
            let wheel: Element<'_, Message> = match taal {
                Some(tl) => mouse_area(canvas(draw::SamWheel { taal: tl, hand: g.hand, flash }).width(300).height(300)).on_press(m(Msg::SamTap)).into(),
                None => container(sub("Loading the lehra…")).height(300).center_y(300).into(),
            };
            let feedback: Element<'_, Message> = match &g.feedback {
                Some((grade, detail, at)) if at.elapsed() < Duration::from_millis(900) => {
                    let color = match grade.as_str() {
                        "Perfect" => GREEN,
                        "Great" => GOLD_LIGHT,
                        "Good" => GOLD,
                        _ => RED,
                    };
                    column![text(grade.as_str()).font(DISPLAY_BOLD).size(24).color(color), muted(detail.as_str())].align_x(Alignment::Center).into()
                }
                _ => Space::new().height(46).into(),
            };
            card(
                column![
                    top("Sam Pakdo"),
                    hud,
                    container(text(g.sam_stage_name.as_str()).font(DISPLAY).size(18).color(TEXT)).center_x(Length::Fill),
                    container(
                        column![
                            feedback,
                            wheel,
                            button(text("Sam!").font(DISPLAY_BOLD).size(22).center()).width(180).height(56).style(primary_btn).on_press(m(Msg::SamTap)),
                            t(g.sam_prompt.as_str()),
                            muted("Tap the button (or the wheel), or press Space. Use wired headphones or speakers — Bluetooth adds delay."),
                            btn("Stop", m(Msg::SamQuit)),
                        ]
                        .spacing(14)
                        .align_x(Alignment::Center)
                    )
                    .center_x(Length::Fill),
                ]
                .spacing(18),
            )
            .into()
        }
        SamScreen::Results => {
            let Some(r) = &g.sam_results else { return card(top("Sam Pakdo")).into() };
            let mut actions = row![].spacing(10);
            if r.next_open && r.stage_index + 1 < SAM_STAGES.len() {
                actions = actions.push(cta("Next stage", Some(m(Msg::SamStart(r.stage_index + 1)))));
            }
            actions = actions.push(cta("Try again", Some(m(Msg::SamStart(r.stage_index))))).push(btn("Stages", m(Msg::Open(Panel::Sam))));
            card(
                column![
                    top("Sam Pakdo"),
                    container(
                        column![
                            stars(r.stars, 40.0),
                            text(r.score.to_string()).font(DISPLAY_BOLD).size(48).color(GOLD),
                            text(r.best.as_str()).font(SEMI).size(14).color(if r.new_best { GREEN } else { SUB }),
                            sub(r.stats.as_str()),
                            sub(r.timing.as_str()),
                            actions,
                        ]
                        .spacing(10)
                        .align_x(Alignment::Center)
                    )
                    .center_x(Length::Fill),
                ]
                .spacing(18),
            )
            .into()
        }
    }
}

