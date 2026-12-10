//! PDF export of a composition. The web app rasterised the page with
//! html2pdf; here the score is drawn (tiny-skia + cosmic-text, black on
//! white, A4 at 150 dpi) and each page is embedded as an image in a minimal
//! PDF. Saved into the Downloads folder.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use cosmic_text::{fontdb, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use tiny_skia::{Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::notation::{matras_per_line, taal_config, Composition, Modifier, System};

const W: u32 = 1240;
const H: u32 = 1754;
const MARGIN: f32 = 80.0;
const ROW_H: f32 = 120.0;
const GAP: f32 = 22.0;

struct Painter {
    fonts: FontSystem,
    cache: SwashCache,
}

impl Painter {
    fn new() -> Painter {
        let sources = [
            &include_bytes!("../fonts/Cinzel-SemiBold.ttf")[..],
            &include_bytes!("../fonts/Cinzel-Bold.ttf")[..],
            &include_bytes!("../fonts/Outfit-Regular.ttf")[..],
            &include_bytes!("../fonts/Outfit-SemiBold.ttf")[..],
            &include_bytes!("../fonts/NotoSansDevanagari-Regular.ttf")[..],
            &include_bytes!("../fonts/NotoSansDevanagari-SemiBold.ttf")[..],
        ]
        .map(|b| fontdb::Source::Binary(Arc::new(b.to_vec())));
        Painter { fonts: FontSystem::new_with_fonts(sources), cache: SwashCache::new() }
    }

    /// Draw `text` centred in the box (x, y, w) with its first line's top at y; returns the text height.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, pix: &mut Pixmap, text: &str, family: &str, weight: Weight, size: f32, x: f32, y: f32, w: f32, gray: u8) -> f32 {
        let mut buf = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.25));
        buf.set_size(Some(w), None);
        let attrs = Attrs::new().family(Family::Name(family)).weight(weight);
        buf.set_text(text, &attrs, Shaping::Advanced, Some(cosmic_text::Align::Center));
        buf.shape_until_scroll(&mut self.fonts, false);
        let height = buf.layout_runs().map(|r| r.line_top + r.line_height).fold(0.0f32, f32::max);
        let (pw, ph) = (pix.width() as i32, pix.height() as i32);
        let data = pix.data_mut();
        buf.draw(&mut self.fonts, &mut self.cache, Color::rgb(gray, gray, gray), |gx, gy, gw, gh, c| {
            let a = c.a() as u32;
            if a == 0 {
                return;
            }
            for yy in gy..gy + gh as i32 {
                for xx in gx..gx + gw as i32 {
                    let (px, py) = (xx + x as i32, yy + y as i32);
                    if px < 0 || py < 0 || px >= pw || py >= ph {
                        continue;
                    }
                    let i = ((py * pw + px) * 4) as usize;
                    for (k, v) in [c.r(), c.g(), c.b()].into_iter().enumerate() {
                        let d = data[i + k] as u32;
                        data[i + k] = ((v as u32 * a + d * (255 - a)) / 255) as u8;
                    }
                }
            }
        });
        height
    }
}

fn line(pix: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, gray: u8, dash: bool) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    let Some(path) = pb.finish() else { return };
    let mut paint = Paint::default();
    paint.set_color_rgba8(gray, gray, gray, 255);
    paint.anti_alias = true;
    let mut stroke = Stroke { width, ..Default::default() };
    if dash {
        stroke.dash = tiny_skia::StrokeDash::new(vec![4.0, 4.0], 0.0);
    }
    pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

fn dot(pix: &mut Pixmap, x: f32, y: f32, r: f32) {
    if let Some(path) = PathBuilder::from_circle(x, y, r) {
        let mut paint = Paint::default();
        paint.set_color_rgba8(0, 0, 0, 255);
        paint.anti_alias = true;
        pix.fill_path(&path, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
    }
}

fn blank_page() -> Result<Pixmap, String> {
    let mut p = Pixmap::new(W, H).ok_or("out of memory")?;
    p.fill(tiny_skia::Color::WHITE);
    Ok(p)
}

/// Draw the composition into A4 pages.
pub fn render_pages(c: &Composition) -> Result<Vec<Pixmap>, String> {
    let mut painter = Painter::new();
    let cfg = taal_config(&c.taal);
    let inner = W as f32 - 2.0 * MARGIN;
    let per_line = matras_per_line(cfg.vibhags, (inner / 60.0) as usize);
    let cell_w = inner / per_line as f32;
    let mut pages = Vec::new();
    let mut page = blank_page()?;
    let title_h = painter.text(&mut page, &c.title, "Cinzel", Weight::BOLD, 40.0, MARGIN, MARGIN, inner, 0);
    let mut y = MARGIN + title_h + 40.0;

    for row in &c.lines {
        // the matras of this line, split at vibhag boundaries into displayed lines
        let mut start = 0usize;
        let mut segments: Vec<(usize, usize)> = Vec::new(); // (first matra, count)
        let mut seg_len = 0;
        let mut seg_start = 0;
        for &v in cfg.vibhags {
            if seg_len + v > per_line && seg_len > 0 {
                segments.push((seg_start, seg_len));
                seg_start = start;
                seg_len = 0;
            }
            seg_len += v;
            start += v;
        }
        segments.push((seg_start, seg_len));

        for (first, count) in segments {
            if y + ROW_H > H as f32 - MARGIN {
                pages.push(std::mem::replace(&mut page, blank_page()?));
                y = MARGIN;
            }
            let x0 = MARGIN;
            let x1 = MARGIN + count as f32 * cell_w;
            // the row's frame
            line(&mut page, x0, y, x1, y, 1.5, 0, false);
            line(&mut page, x0, y + ROW_H, x1, y + ROW_H, 1.5, 0, false);
            line(&mut page, x0, y, x0, y + ROW_H, 1.5, 0, false);
            line(&mut page, x1, y, x1, y + ROW_H, 1.5, 0, false);
            // vibhag starts within the segment
            let mut vib_starts = Vec::new();
            let mut acc = 0;
            for (vi, &v) in cfg.vibhags.iter().enumerate() {
                vib_starts.push((acc, vi));
                acc += v;
            }
            for i in 0..count {
                let m = first + i;
                let cx = x0 + i as f32 * cell_w;
                if i > 0 {
                    let is_vibhag = vib_starts.iter().any(|&(s, _)| s == m);
                    if is_vibhag {
                        line(&mut page, cx, y, cx, y + ROW_H, 2.5, 0, false);
                    } else {
                        line(&mut page, cx, y + 6.0, cx, y + ROW_H - 6.0, 1.0, 190, true);
                    }
                }
                if let Some(&(_, vi)) = vib_starts.iter().find(|&&(s, _)| s == m) {
                    let mut marker = cfg.tali_khali.get(vi).copied().unwrap_or("").to_string();
                    if c.system == System::Paluskar {
                        marker = match marker.as_str() {
                            "X" => "1".into(),
                            "0" => "+".into(),
                            other => other.into(),
                        };
                    }
                    painter.text(&mut page, &marker, "Outfit", Weight::SEMIBOLD, 18.0, cx + 6.0, y + 6.0, 24.0, 0);
                }
                painter.text(&mut page, &(m + 1).to_string(), "Outfit", Weight::NORMAL, 15.0, cx, y + 12.0, cell_w, 110);
                let Some(cell) = row.get(m) else { continue };
                let ty = y + 48.0;
                let th = painter.text(&mut page, &cell.content, "Cinzel", Weight::SEMIBOLD, 24.0, cx + 4.0, ty, cell_w - 8.0, 0);
                let mid = cx + cell_w / 2.0;
                let (top, bottom) = (ty - 4.0, ty + th + 4.0);
                match (cell.modifier, c.system) {
                    (Some(Modifier::Underline), System::Bhatkhande) => line(&mut page, mid - 16.0, bottom, mid + 16.0, bottom, 2.0, 60, false),
                    (Some(Modifier::DotBelow), System::Bhatkhande) => dot(&mut page, mid, bottom + 5.0, 2.6),
                    (Some(Modifier::DotAbove), System::Bhatkhande) | (Some(Modifier::DotBelow), System::Paluskar) => dot(&mut page, mid, top - 4.0, 2.6),
                    (Some(Modifier::Vertical), System::Bhatkhande) | (Some(Modifier::DotAbove), System::Paluskar) => line(&mut page, mid, top - 14.0, mid, top - 2.0, 2.0, 0, false),
                    (Some(Modifier::Underline), System::Paluskar) => line(&mut page, mid - 6.0, bottom + 6.0, mid + 6.0, bottom - 1.0, 2.0, 0, false),
                    (Some(Modifier::Vertical), System::Paluskar) => line(&mut page, mid - 6.0, bottom - 1.0, mid + 6.0, bottom + 6.0, 2.0, 0, false),
                    _ => {}
                }
            }
            y += ROW_H + GAP;
        }
    }
    pages.push(page);
    Ok(pages)
}

/// A PDF with one image per page (Flate-compressed RGB), A4.
pub fn pdf_bytes(pages: &[Pixmap]) -> Result<Vec<u8>, String> {
    let mut out: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let n = pages.len();
    // objects: 1 catalog, 2 pages, then per page: page, content, image
    let page_obj = |i: usize| 3 + i * 3;
    let obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]| {
        offsets.push(out.len());
        let id = offsets.len();
        out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    obj(&mut out, &mut offsets, b"<< /Type /Catalog /Pages 2 0 R >>");
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", page_obj(i))).collect();
    obj(&mut out, &mut offsets, format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).as_bytes());
    let (pw, ph) = (595.28f32, 841.89f32);
    for (i, p) in pages.iter().enumerate() {
        let (content, image) = (page_obj(i) + 1, page_obj(i) + 2);
        obj(
            &mut out,
            &mut offsets,
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw} {ph}] /Resources << /XObject << /Im0 {image} 0 R >> >> /Contents {content} 0 R >>").as_bytes(),
        );
        let draw = format!("q {pw} 0 0 {ph} 0 0 cm /Im0 Do Q");
        obj(&mut out, &mut offsets, format!("<< /Length {} >>\nstream\n{draw}\nendstream", draw.len()).as_bytes());
        let mut rgb = Vec::with_capacity((p.width() * p.height() * 3) as usize);
        for px in p.data().chunks_exact(4) {
            rgb.extend_from_slice(&px[..3]);
        }
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&rgb).map_err(|e| e.to_string())?;
        let data = z.finish().map_err(|e| e.to_string())?;
        let mut body = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
            p.width(),
            p.height(),
            data.len()
        )
        .into_bytes();
        body.extend_from_slice(&data);
        body.extend_from_slice(b"\nendstream");
        obj(&mut out, &mut offsets, &body);
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1).as_bytes());
    Ok(out)
}

/// Render and save `<title>.pdf` into the Downloads folder.
pub fn export(c: &Composition) -> Result<PathBuf, String> {
    let pages = render_pages(c)?;
    let bytes = pdf_bytes(&pages)?;
    let title = if c.title.trim().is_empty() { "Composition" } else { c.title.trim() };
    let safe: String = title.chars().map(|ch| if "\\/:*?\"<>|".contains(ch) { '-' } else { ch }).collect();
    let path = crate::lehra::export::unique_path(&crate::lehra::export::downloads_dir(), &format!("{safe}.pdf"));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_structure() {
        let p = blank_page().unwrap();
        let b = pdf_bytes(&[p.clone(), p]).unwrap();
        let s = String::from_utf8_lossy(&b);
        assert!(s.starts_with("%PDF-1.4"));
        assert!(s.contains("/Count 2"));
        assert!(s.trim_end().ends_with("%%EOF"));
        // the xref offset points at "xref"
        let at: usize = s.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        assert_eq!(&b[at..at + 4], b"xref");
    }

    #[test]
    fn renders_a_template() {
        let c = Composition {
            title: "Test – धा".into(),
            mode: crate::notation::Mode::Tabla,
            system: System::Paluskar,
            language: crate::notation::Lang::En,
            taal: "16".into(),
            lines: vec![vec![crate::notation::Cell { content: "Dha Ti".into(), modifier: Some(Modifier::Underline) }; 16]; 20],
        };
        let pages = render_pages(&c).unwrap();
        assert!(pages.len() >= 2);
        // something dark was drawn on the first page
        assert!(pages[0].data().chunks_exact(4).any(|p| p[0] < 100));
    }
}
