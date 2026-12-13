//! PDF output with `krilla` (FR-007, FR-011): real text with font subsets,
//! link annotations, keywords metadata, and no dates.

use std::collections::BTreeMap;

use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::geom::{Point, Rect};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::text::{Font, GlyphId, KrillaGlyph};
use krilla::{Data, Document, SerializeSettings};

use crate::error::Error;
use crate::layout::faces::FaceId;
use crate::layout::paginate::Layout;

/// Document-level metadata.
#[derive(Debug, Clone, Default)]
pub struct Info {
    pub title: Option<String>,
    /// Shown by Finder and PDF readers as Authors.
    pub author: Option<String>,
    /// Shown as Description (the PDF subject).
    pub description: Option<String>,
    pub keywords: Vec<String>,
    /// Deterministic document ID derived from the inputs.
    pub id: String,
}

/// Serializes a layout to PDF bytes.
///
/// # Errors
/// Only if `krilla` fails, which would be a bug.
pub fn write(layout: &Layout, info: &Info) -> Result<Vec<u8>, Error> {
    let pdf_err = |message: String| Error::Pdf { message };
    let settings = SerializeSettings { enable_tagging: false, ..SerializeSettings::default() };
    let mut document = Document::new_with(settings);
    let mut fonts: BTreeMap<FaceId, Font> = BTreeMap::new();
    for face in FaceId::ALL {
        let font = Font::new(Data::from(face.data()), 0).ok_or_else(|| pdf_err(format!("cannot load font {face:?}")))?;
        fonts.insert(face, font);
    }
    for page in &layout.pages {
        let size = PageSettings::from_wh(layout.width, layout.height).ok_or_else(|| pdf_err("bad page size".into()))?;
        let mut pdf_page = document.start_page_with(size);
        let mut links = Vec::new();
        {
            let mut surface = pdf_page.surface();
            for placed in &page.lines {
                for run in &placed.line.runs {
                    if run.glyphs.is_empty() {
                        continue;
                    }
                    let glyphs: Vec<KrillaGlyph> = run
                        .glyphs
                        .iter()
                        .map(|g| KrillaGlyph {
                            glyph_id: GlyphId::new(u32::from(g.id)),
                            text_range: g.text.clone(),
                            x_advance: g.advance / run.size,
                            x_offset: g.x_offset / run.size,
                            y_offset: -g.y_offset / run.size,
                            y_advance: 0.0,
                            location: None,
                        })
                        .collect();
                    surface.set_fill(Some(Fill {
                        paint: rgb::Color::new(run.color.r, run.color.g, run.color.b).into(),
                        ..Fill::default()
                    }));
                    let x = placed.x + run.x;
                    surface.draw_glyphs(Point::from_xy(x, placed.baseline), &glyphs, fonts[&run.face].clone(), &run.text, run.size, false);
                    if let Some(uri) = &run.link {
                        let text_width: f32 = run.glyphs.iter().filter(|g| run.text[g.text.clone()].trim() != "").map(|g| g.advance).sum();
                        if let Some(rect) = Rect::from_xywh(x, placed.baseline - run.size * 0.8, text_width.max(1.0), run.size * 1.05) {
                            links.push((rect, uri.clone()));
                        }
                    }
                }
            }
            surface.finish();
        }
        for (rect, uri) in links {
            let link = LinkAnnotation::new(rect, Target::Action(Action::Link(LinkAction::new(uri))));
            pdf_page.add_annotation(Annotation::new_link(link, None));
        }
        pdf_page.finish();
    }
    let mut metadata = Metadata::new()
        .keywords(info.keywords.clone())
        .creator("copyholder".into())
        .producer(format!("copyholder {}", env!("CARGO_PKG_VERSION")))
        .document_id(info.id.clone());
    if let Some(title) = &info.title {
        metadata = metadata.title(title.clone());
    }
    if let Some(author) = &info.author {
        metadata = metadata.authors(vec![author.clone()]);
    }
    if let Some(description) = &info.description {
        metadata = metadata.description(description.clone());
    }
    document.set_metadata(metadata);
    document.finish().map_err(|e| pdf_err(format!("{e:?}")))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::document::Document as Doc;
    use crate::layout::faces::Fonts;
    use crate::layout::paginate;
    use crate::template::lookup::Locations;

    fn pdf(src: &str, style: &str, info: &Info) -> Vec<u8> {
        let doc = Doc::parse(Path::new("t.md"), src).unwrap();
        let t = Locations::default().load(style).unwrap();
        let l = paginate::layout(&doc, &t, &Fonts::load()).unwrap();
        write(&l, info).unwrap()
    }

    #[test]
    fn writes_extractable_text_without_images() {
        let bytes = pdf("# Foo\n\nLorem ipsum dolor sit [amet](https://example.com).\n", "notes", &Info::default());
        assert!(bytes.starts_with(b"%PDF-"));
        let text = pdf_extract::extract_text_from_mem(&bytes).unwrap();
        // pdf-extract adds a space where a run changes style (here, the
        // blue link), so compare with whitespace removed.
        let squeezed: String = text.split_whitespace().collect();
        assert!(squeezed.contains("Loremipsumdolorsitamet."), "{text}");
        assert!(text.contains("Lorem ipsum dolor sit"), "{text}");
        let doc = lopdf::Document::load_mem(&bytes).unwrap();
        assert_eq!(doc.get_pages().len(), 1);
        let raw = String::from_utf8_lossy(&bytes);
        assert!(!raw.contains("/Subtype /Image") && !raw.contains("/Subtype/Image"));
        assert!(raw.contains("example.com"), "link annotation present");
    }

    #[test]
    fn output_is_deterministic() {
        let info = Info {
            title: Some("Foo Bar: Resume".into()),
            author: Some("Foo Bar".into()),
            description: Some("Resume".into()),
            keywords: vec!["Rust".into()],
            id: "abc".into(),
        };
        let a = pdf("Lorem ipsum.\n", "notes", &info);
        let b = pdf("Lorem ipsum.\n", "notes", &info);
        assert_eq!(a, b);
        let raw = String::from_utf8_lossy(&a);
        assert!(!raw.contains("CreationDate"));
        let squeezed = raw.replace(' ', "");
        for field in ["/Title(FooBar:Resume)", "/Author(FooBar)", "/Subject(Resume)", "/Keywords(Rust)"] {
            assert!(squeezed.contains(field), "Info dictionary lacks {field}");
        }
    }

    #[test]
    fn keywords_are_in_metadata_and_text_and_never_hyphenated() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/resume.md");
        let doc = Doc::read(&path).unwrap();
        let t = Locations::default().load("resume").unwrap();
        let layout = paginate::layout(&doc, &t, &Fonts::load()).unwrap();
        let info = Info { keywords: doc.keywords().to_vec(), id: "k".into(), ..Info::default() };
        let bytes = write(&layout, &info).unwrap();

        let pdf = lopdf::Document::load_mem(&bytes).unwrap();
        let info_ref = pdf.trailer.get(b"Info").unwrap().as_reference().unwrap();
        let dict = pdf.get_object(info_ref).unwrap().as_dict().unwrap();
        let meta = String::from_utf8_lossy(dict.get(b"Keywords").unwrap().as_str().unwrap()).into_owned();
        let text = pdf_extract::extract_text_from_mem(&bytes).unwrap();
        // A word split by hyphenation extracts with a soft hyphen at the break.
        let joined = text.replace("\u{ad}\n", "").replace('\u{ad}', "");
        for k in doc.keywords() {
            assert!(meta.contains(k.as_str()), "metadata lacks {k}: {meta}");
            assert!(joined.contains(k.as_str()), "text lacks {k}");
        }
        // Without the keyword the sample hyphenates "reprehen-derit"; with
        // it, that word is never broken (FR-007b).
        let breaks = |l: &paginate::Layout| l.pages.iter().flat_map(|p| &p.lines)
            .filter(|x| x.line.text().ends_with("reprehen\u{ad}"))
            .count();
        let mut plain = doc.clone();
        if let Some(f) = plain.front.as_mut() {
            f.keywords.clear();
        }
        let without = paginate::layout(&plain, &t, &Fonts::load()).unwrap();
        assert!(breaks(&without) > 0, "sample should hyphenate the word without the keyword");
        assert_eq!(breaks(&layout), 0);
    }

    #[test]
    fn hyphenated_words_extract_whole() {
        let words = "Lorem ipsum dolor sit amet reprehenderit consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore magna aliqua exercitation ullamco ";
        let bytes = pdf(&words.repeat(6), "notes", &Info::default());
        let text = pdf_extract::extract_text_from_mem(&bytes).unwrap();
        let joined = text.replace("\u{ad}\n", "").replace('\u{ad}', "");
        for w in words.split_whitespace() {
            assert!(joined.contains(w), "{w} not whole in {text:?}");
        }
    }
}
