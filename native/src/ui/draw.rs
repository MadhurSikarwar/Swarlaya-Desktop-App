//! The drawn parts: taal circle, the now-playing mandala and waveform,
//! tuner gauge, Sam wheel, riyaz chart and the intonation graph.

use std::f32::consts::{PI, TAU};

use iced::alignment::Vertical;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};

use super::style::*;
use crate::catalogue::{Role, Taal};
use crate::tuner::IntonationReport;

fn label(frame: &mut Frame, s: impl Into<String>, at: Point, size: f32, color: Color, font: iced::Font) {
    frame.fill_text(Text {
        content: s.into(),
        position: at,
        color,
        size: size.into(),
        font,
        align_x: iced::alignment::Horizontal::Center.into(),
        align_y: Vertical::Center,
        ..Text::default()
    });
}

fn polar(c: Point, r: f32, angle: f32) -> Point {
    Point::new(c.x + r * angle.cos(), c.y + r * angle.sin())
}

// ── Taal circle (taal-circle.js) ─────────────────────────────────────

pub struct TaalCircle {
    pub taal: &'static Taal,
    /// the cumulative beat heard now (fractional), when playing
    pub beat: Option<f64>,
}

impl<M> canvas::Program<M> for TaalCircle {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let c = f.center();
        let r = bounds.width.min(bounds.height) / 2.0 - 22.0;
        let cycle = self.taal.cycle();
        let n = cycle.len().max(1);
        let len = self.taal.cycle_length().max(1) as f64;
        f.stroke(&Path::circle(c, r), Stroke::default().with_color(with_alpha(GOLD, 0.18)).with_width(1.5));
        let lit = self.beat.map(|b| (b.floor() as i64).rem_euclid(len as i64) as usize);
        for (i, m) in cycle.iter().enumerate() {
            let a = -PI / 2.0 + TAU * i as f32 / n as f32;
            let p = polar(c, r, a);
            let (color, size) = match m.role {
                Some(Role::Sam) => (GOLD, 9.0),
                Some(Role::Taali) => (GOLD_LIGHT, 7.0),
                Some(Role::Khali) => (BLUE, 7.0),
                None => (SUB, 4.5),
            };
            let on = lit == Some(i);
            if on {
                f.fill(&Path::circle(p, size + 7.0), with_alpha(color, 0.25));
            }
            f.fill(&Path::circle(p, if on { size + 2.0 } else { size }), if on { color } else { with_alpha(color, 0.75) });
            if !m.marker.is_empty() {
                label(&mut f, m.marker.clone(), polar(c, r + 16.0, a), 12.0, color, SEMI);
            }
        }
        if let Some(b) = self.beat {
            let frac = (b / len).rem_euclid(1.0) as f32;
            let a = -PI / 2.0 + TAU * frac;
            f.stroke(&Path::line(c, polar(c, r - 14.0, a)), Stroke::default().with_color(GOLD).with_width(2.5));
            f.fill(&Path::circle(c, 4.0), GOLD);
            let m = (b.floor() as i64).rem_euclid(len as i64) as usize;
            if let Some(cm) = cycle.get(m) {
                if !cm.bol.is_empty() {
                    label(&mut f, cm.bol.clone(), Point::new(c.x, c.y + 22.0), 15.0, TEXT, DISPLAY);
                }
            }
        }
        vec![f.into_geometry()]
    }
}

// ── Now playing: mandala and the waveform (visuals.js) ───────────────

pub struct Mandala {
    pub t: f32,
    pub playing: bool,
}

impl<M> canvas::Program<M> for Mandala {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let c = f.center();
        let s = bounds.width.min(bounds.height) / 200.0;
        let spin = if self.playing { self.t * 0.35 } else { 0.0 };
        let pulse = if self.playing { 1.0 + 0.04 * (self.t * 3.0).sin() } else { 1.0 };
        for ring in 0..2 {
            let (rr, petals, alpha, dir) = if ring == 0 { (60.0, 8, 0.4, 1.0) } else { (36.0, 8, 0.25, -1.0) };
            for i in 0..petals {
                let a = spin * dir + TAU * i as f32 / petals as f32 + ring as f32 * PI / petals as f32;
                let p = polar(c, rr * s * pulse, a - PI / 2.0);
                let petal = Path::new(|b| {
                    b.ellipse(canvas::path::arc::Elliptical {
                        center: p,
                        radii: Vector::new(8.0 * s, 20.0 * s),
                        rotation: iced::Radians(a),
                        start_angle: iced::Radians(0.0),
                        end_angle: iced::Radians(TAU),
                    })
                });
                f.fill(&petal, with_alpha(if ring == 0 { GOLD } else { ORANGE }, alpha));
            }
        }
        f.stroke(&Path::circle(c, 84.0 * s), Stroke::default().with_color(with_alpha(GOLD, 0.25)).with_width(1.0));
        f.fill(&Path::circle(c, 14.0 * s * pulse), with_alpha(GOLD, 0.8));
        vec![f.into_geometry()]
    }
}

pub struct Wave {
    pub t: f32,
    pub playing: bool,
}

impl<M> canvas::Program<M> for Wave {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let mid = bounds.height / 2.0;
        let bars = 48;
        let w = bounds.width / bars as f32;
        for i in 0..bars {
            let x = i as f32 * w;
            let h = if self.playing {
                let v = ((self.t * 4.0 + i as f32 * 0.45).sin() * 0.5 + 0.5) * ((self.t * 2.3 + i as f32 * 0.17).cos() * 0.35 + 0.65);
                2.0 + v * (bounds.height - 6.0)
            } else {
                2.0
            };
            f.fill(&Path::rounded_rectangle(Point::new(x + 1.0, mid - h / 2.0), Size::new((w - 2.0).max(1.0), h), 1.5.into()), with_alpha(GOLD, 0.65));
        }
        vec![f.into_geometry()]
    }
}

// ── Tuner gauge ──────────────────────────────────────────────────────

pub struct Gauge {
    /// −50 … 50, None when nothing is heard
    pub needle: Option<f32>,
    pub color: Color,
}

impl<M> canvas::Program<M> for Gauge {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let y = 34.0;
        let x_of = |c: f32| 10.0 + (c + 50.0) / 100.0 * (w - 20.0);
        f.fill(&Path::rounded_rectangle(Point::new(10.0, y - 4.0), Size::new(w - 20.0, 8.0), 4.0.into()), with_alpha(Color::WHITE, 0.08));
        // the in-tune zone (±10 cents)
        f.fill(&Path::rounded_rectangle(Point::new(x_of(-10.0), y - 4.0), Size::new(x_of(10.0) - x_of(-10.0), 8.0), 4.0.into()), with_alpha(GREEN, 0.45));
        for c in [-50.0, -25.0, 0.0, 25.0, 50.0] {
            let x = x_of(c);
            f.stroke(&Path::line(Point::new(x, y + 8.0), Point::new(x, y + 14.0)), Stroke::default().with_color(MUTED).with_width(1.0));
            let s = if c > 0.0 { format!("+{c}") } else if c < 0.0 { format!("−{}", -c) } else { "0".into() };
            label(&mut f, s, Point::new(x, y + 24.0), 11.0, MUTED, BODY);
        }
        match self.needle {
            Some(n) => {
                let x = x_of(n.clamp(-50.0, 50.0));
                f.stroke(&Path::line(Point::new(x, 6.0), Point::new(x, y + 6.0)), Stroke::default().with_color(self.color).with_width(3.0));
                f.fill(&Path::circle(Point::new(x, 6.0), 4.0), self.color);
            }
            None => {
                let x = x_of(0.0);
                f.stroke(&Path::line(Point::new(x, 6.0), Point::new(x, y + 6.0)), Stroke::default().with_color(FAINT).with_width(3.0));
            }
        }
        vec![f.into_geometry()]
    }
}

// ── Sam Pakdo wheel ──────────────────────────────────────────────────

pub struct SamWheel {
    pub taal: &'static Taal,
    /// hand position (0–1), the matra lit, hand hidden
    pub hand: Option<(f64, u32, bool)>,
    /// 0–1: the flash of a hit
    pub flash: f32,
}

impl<M> canvas::Program<M> for SamWheel {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let c = f.center();
        let r = bounds.width.min(bounds.height) / 2.0 - 24.0;
        if self.flash > 0.0 {
            f.fill(&Path::circle(c, r + 14.0), with_alpha(GOLD, 0.18 * self.flash));
        }
        f.stroke(&Path::circle(c, r), Stroke::default().with_color(with_alpha(GOLD, 0.2)).with_width(2.0));
        let cycle = self.taal.cycle();
        let n = cycle.len().max(1);
        let hidden = self.hand.is_some_and(|h| h.2);
        for (i, m) in cycle.iter().enumerate() {
            let a = -PI / 2.0 + TAU * i as f32 / n as f32;
            let p = polar(c, r, a);
            let lit = !hidden && self.hand.is_some_and(|h| h.1 as usize == i + 1);
            let (color, size) = match m.role {
                Some(Role::Sam) => (GOLD, 11.0),
                Some(Role::Khali) => (BLUE, 7.0),
                Some(Role::Taali) => (GOLD_LIGHT, 7.0),
                None => (SUB, 5.0),
            };
            if lit {
                f.fill(&Path::circle(p, size + 6.0), with_alpha(color, 0.3));
            }
            f.fill(&Path::circle(p, size), if lit { color } else { with_alpha(color, 0.7) });
            if !m.marker.is_empty() {
                label(&mut f, m.marker.clone(), polar(c, r + 18.0, a), 13.0, color, SEMI);
            }
        }
        if let Some((frac, _, false)) = self.hand {
            let a = -PI / 2.0 + TAU * frac as f32;
            f.stroke(&Path::line(c, polar(c, r - 18.0, a)), Stroke::default().with_color(GOLD).with_width(3.0));
        }
        f.fill(&Path::circle(c, 6.0), GOLD);
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, _: &(), bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if cursor.is_over(bounds) { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
}

// ── Riyaz chart (the stats modal) ────────────────────────────────────

pub struct WeekChart {
    /// (short day, seconds, is today)
    pub days: Vec<(String, u64, bool)>,
    pub goal_secs: u64,
}

impl<M> canvas::Program<M> for WeekChart {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let top = 18.0;
        let bottom = bounds.height - 22.0;
        let max = self.days.iter().map(|d| d.1).max().unwrap_or(0).max(self.goal_secs).max(60) as f32;
        let n = self.days.len().max(1) as f32;
        let slot = bounds.width / n;
        let bw = (slot * 0.55).min(36.0);
        for (i, (day, secs, today)) in self.days.iter().enumerate() {
            let x = slot * i as f32 + slot / 2.0;
            let h = (*secs as f32 / max) * (bottom - top);
            let met = self.goal_secs > 0 && *secs >= self.goal_secs;
            let color = if met { GREEN } else if *today { GOLD } else { with_alpha(GOLD, 0.55) };
            if h > 0.5 {
                f.fill(&Path::rounded_rectangle(Point::new(x - bw / 2.0, bottom - h), Size::new(bw, h), 4.0.into()), color);
                label(&mut f, crate::riyaz::format_practice(*secs), Point::new(x, bottom - h - 9.0), 10.0, SUB, BODY);
            }
            label(&mut f, day.clone(), Point::new(x, bottom + 12.0), 11.0, if *today { GOLD } else { SUB }, if *today { SEMI } else { BODY });
        }
        if self.goal_secs > 0 {
            let y = bottom - self.goal_secs as f32 / max * (bottom - top);
            let mut x = 0.0;
            while x < bounds.width {
                f.stroke(&Path::line(Point::new(x, y), Point::new((x + 5.0).min(bounds.width), y)), Stroke::default().with_color(with_alpha(GREEN, 0.7)).with_width(1.0));
                x += 9.0;
            }
        }
        vec![f.into_geometry()]
    }
}

// ── Intonation graph (intonation.js) ─────────────────────────────────

pub struct Intonation<'a> {
    pub report: &'a IntonationReport,
}

const SWAR_LINES: [(f64, &str); 12] = [
    (0.0, "S"),
    (111.7, "r"),
    (203.9, "R"),
    (315.6, "g"),
    (386.3, "G"),
    (498.0, "M"),
    (590.2, "m"),
    (702.0, "P"),
    (813.7, "d"),
    (884.4, "D"),
    (1017.6, "n"),
    (1088.3, "N"),
];

impl<M> canvas::Program<M> for Intonation<'_> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let pts = &self.report.points;
        if pts.is_empty() {
            return vec![f.into_geometry()];
        }
        let (mut lo, mut hi) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.cents), b.max(p.cents)));
        lo -= 60.0;
        hi += 60.0;
        let secs = self.report.seconds.max(pts.last().map_or(1.0, |p| p.t)).max(0.1);
        let left = 28.0;
        let w = bounds.width - left - 6.0;
        let h = bounds.height - 8.0;
        let y_of = |c: f64| 4.0 + ((hi - c) / (hi - lo)) as f32 * h;
        let x_of = |t: f64| left + (t / secs) as f32 * w;
        // swar lines across the octaves in view
        let first = (lo / 1200.0).floor() as i64;
        let last = (hi / 1200.0).ceil() as i64;
        for oct in first..=last {
            for (cents, name) in SWAR_LINES {
                let c = cents + oct as f64 * 1200.0;
                if c < lo || c > hi {
                    continue;
                }
                let y = y_of(c);
                let strong = name == "S" || name == "P";
                f.stroke(&Path::line(Point::new(left, y), Point::new(bounds.width - 4.0, y)), Stroke::default().with_color(with_alpha(Color::WHITE, if strong { 0.14 } else { 0.06 })).with_width(1.0));
                label(&mut f, name, Point::new(12.0, y), 10.0, if strong { GOLD } else { MUTED }, SEMI);
            }
        }
        for p in pts {
            let color = if !p.held { with_alpha(SUB, 0.6) } else if p.in_tune { GREEN } else { GOLD };
            f.fill(&Path::circle(Point::new(x_of(p.t), y_of(p.cents)), if p.held { 1.8 } else { 1.2 }), color);
        }
        vec![f.into_geometry()]
    }
}
