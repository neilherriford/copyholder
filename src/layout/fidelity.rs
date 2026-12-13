//! SC-006: the farmer samples reproduce the specimen measurements in
//! contracts/files.md (fonts, sizes, edges and vertical gaps, ±1 pt).

use std::path::Path;

use super::faces::{FaceId, Fonts};
use super::paginate::{self, Layout, LineKind, PlacedLine};
use crate::document::Document;
use crate::template::lookup::Locations;

const TOL: f32 = 1.0;
const LEFT: f32 = 72.0;
const RIGHT: f32 = 540.0;

fn sample(name: &str) -> Layout {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples").join(name);
    let doc = Document::read(&path).unwrap();
    let style = doc.front.as_ref().and_then(|f| f.style.clone()).unwrap();
    let template = Locations::default().load(&style).unwrap();
    paginate::layout(&doc, &template, &Fonts::load()).unwrap()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= TOL
}

fn left(l: &PlacedLine) -> f32 {
    l.x + l.line.runs.first().map_or(0.0, |r| r.x)
}

fn right(l: &PlacedLine) -> f32 {
    l.x + l.line.width()
}

fn faces(l: &PlacedLine) -> Vec<(FaceId, f32)> {
    l.line.runs.iter().map(|r| (r.face, r.size)).collect()
}

/// Allowed baseline gaps between consecutive body lines, by style pair.
fn allowed_gap(prev: &PlacedLine, next: &PlacedLine) -> &'static [f32] {
    use LineKind::{Bullet, Heading, Paragraph, Table};
    match (&prev.kind, prev.style.as_str(), &next.kind, next.style.as_str()) {
        (Paragraph | Bullet, _, Paragraph | Bullet, _) => &[11.955, 17.93],
        (Paragraph | Bullet | Table, _, Heading(_), "section" | "entry") => &[27.88],
        (Heading(_), "section", Heading(_), _) => &[20.38, 18.39],
        (Heading(_), "section" | "entry", Paragraph | Bullet, _) => &[18.39],
        (Paragraph, _, Heading(_), "project") | (Heading(_), "project", Paragraph, _) => &[17.94],
        (Heading(_), "section", Table, _) => &[15.8],
        (Table, _, Table, _) => &[11.955],
        _ => &[],
    }
}

#[test]
fn farmer_resume_matches_specimen() {
    let l = sample("resume-farmer.md");
    assert_eq!(l.pages.len(), 2, "specimen has 2 pages");
    let p1 = &l.pages[0].lines;
    // Header.
    assert_eq!(faces(&p1[0]), [(FaceId::Roman10BoldItalic, 20.66)]);
    assert!(near(f32::midpoint(left(&p1[0]), right(&p1[0])), 306.0), "name centered");
    assert!(near(p1[0].baseline, 792.0 - 705.53), "name baseline {}", p1[0].baseline);
    assert!(near(left(&p1[1]), LEFT) && near(right(&p1[1]), RIGHT));
    assert!(faces(&p1[1]).iter().all(|f| *f == (FaceId::Roman10Bold, 9.96)));
    assert!(near(left(&p1[2]), LEFT) && near(right(&p1[2]), RIGHT));
    assert!(near(p1[1].baseline, 792.0 - 686.70) && near(p1[2].baseline, 792.0 - 674.75));
    // Body.
    for page in &l.pages {
        let body: Vec<&PlacedLine> = page.lines.iter().filter(|x| !matches!(x.kind, LineKind::Header | LineKind::Running)).collect();
        for pair in body.windows(2) {
            let gap = pair[1].baseline - pair[0].baseline;
            let allowed = allowed_gap(pair[0], pair[1]);
            assert!(allowed.iter().any(|g| near(gap, *g)), "{:?}/{} → {:?}/{}: gap {gap}, allowed {allowed:?}", pair[0].kind, pair[0].style, pair[1].kind, pair[1].style);
        }
        for line in &body {
            assert!(line.baseline <= 792.0 - 72.0 + 0.01, "bottom margin");
            match (&line.kind, line.style.as_str()) {
                (LineKind::Heading(_), "section") => {
                    assert_eq!(faces(line)[0], (FaceId::Caps10Oblique, 11.96));
                    assert!(near(left(line), LEFT));
                }
                (LineKind::Heading(_), "entry") => assert_eq!(faces(line)[0], (FaceId::Roman12Italic, 11.96)),
                (LineKind::Heading(_), "project") => assert_eq!(faces(line)[0], (FaceId::Roman10Bold, 9.96)),
                (LineKind::Bullet, _) => {
                    let x = line.x + line.line.runs[0].x;
                    assert!(near(x, 69.23) || near(x, 81.96), "bullet x {x}");
                }
                (LineKind::Table, _) => {
                    assert!(near(left(line), 77.98));
                    assert_eq!(faces(line)[0].0, FaceId::Roman10Italic);
                    assert!(near(line.x + line.line.runs.last().unwrap().x, 170.89) || line.line.runs.len() > 2);
                }
                (LineKind::Paragraph, _) => assert!(near(left(line), LEFT) && right(line) <= RIGHT + TOL),
                _ => {}
            }
        }
    }
    // First body line on page 2 sits top_skip below the margin; running header.
    let p2 = &l.pages[1].lines;
    let running = p2.iter().find(|x| x.kind == LineKind::Running).unwrap();
    assert!(near(running.baseline, 792.0 - 744.91));
    assert_eq!(running.line.runs[0].face, FaceId::Slant10);
    assert!(near(right(running), RIGHT));
    let first_body = p2.iter().find(|x| x.kind != LineKind::Running).unwrap();
    assert!(near(first_body.baseline, 792.0 - 710.04), "{}", first_body.baseline);
}

#[test]
fn farmer_cover_matches_specimen() {
    let l = sample("cover-letter-farmer.md");
    assert_eq!(l.pages.len(), 1);
    let lines = &l.pages[0].lines;
    let expect_top = [710.04, 698.08, 686.13, 674.17, 662.22, 648.14, 624.23, 612.28, 600.32, 570.44, 552.50];
    for (line, y) in lines.iter().zip(expect_top) {
        assert!(near(line.baseline, 792.0 - y), "{:?} at {} expected {}", line.line.text(), line.baseline, 792.0 - y);
    }
    assert_eq!(faces(&lines[0])[0], (FaceId::Caps10Oblique, 11.96));
    for l in &lines[..5] {
        assert!(near(right(l), RIGHT), "sender block right-aligned");
    }
    assert_eq!(faces(&lines[1])[0], (FaceId::Roman10, 9.96));
    assert_eq!(faces(&lines[6])[0], (FaceId::HerosBold, 9.96));
    assert_eq!(faces(&lines[10])[0], (FaceId::Heros, 9.96));
    let closing: Vec<&PlacedLine> = lines.iter().filter(|x| x.kind == LineKind::Closing).collect();
    assert_eq!(closing.len(), 6);
    assert!(near(closing[1].baseline - closing[0].baseline, 29.89));
    for pair in closing[1..].windows(2) {
        assert!(near(pair[1].baseline - pair[0].baseline, 11.955));
    }
    let targets: Vec<&str> = lines.iter().flat_map(|x| &x.line.runs).filter_map(|r| r.link.as_deref()).collect();
    assert!(targets.contains(&"mailto:first.last@example.com") && targets.contains(&"tel:212-555-1212"));
}

#[test]
fn specimen_fonts_appear_in_the_pdf() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/resume-farmer.md");
    let doc = Document::read(&path).unwrap();
    let template = Locations::default().load("farmer-resume").unwrap();
    let layout = paginate::layout(&doc, &template, &Fonts::load()).unwrap();
    let bytes = crate::pdf::write(&layout, &crate::pdf::Info::default()).unwrap();
    let pdf = lopdf::Document::load_mem(&bytes).unwrap();
    assert_eq!(pdf.get_pages().len(), 2);
    let raw = String::from_utf8_lossy(&bytes);
    for name in ["LMRoman10-Regular", "LMRoman10-BoldItalic", "LMRoman12-Italic", "LMRomanCaps10-Oblique", "LMRomanSlant10-Regular"] {
        assert!(raw.contains(name), "{name} embedded");
    }
}

#[test]
fn default_resume_exactly_fills_its_pages() {
    let l = sample_any("resume.md", "resume");
    assert_eq!(l.pages.len(), 2);
    let last = l.pages[1].lines.iter().map(|x| x.baseline).fold(0.0, f32::max);
    let room = 792.0 - 72.0 - last;
    assert!(room < 11.955, "room for another line: {room}");
}

fn sample_any(name: &str, style: &str) -> Layout {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples").join(name);
    let doc = Document::read(&path).unwrap();
    let template = Locations::default().load(style).unwrap();
    paginate::layout(&doc, &template, &Fonts::load()).unwrap()
}
