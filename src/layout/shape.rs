//! Word shaping with ligatures and kerning (`rustybuzz`).

use rustybuzz::{Face, UnicodeBuffer};

use super::faces::{FaceId, Fonts};

/// A positioned glyph. Lengths are in points.
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub id: u16,
    /// Byte offset of the glyph's cluster in the shaped text.
    pub cluster: usize,
    pub advance: f32,
    pub x_offset: f32,
    pub y_offset: f32,
}

/// Shaped text in one face and size.
#[derive(Debug, Clone, PartialEq)]
pub struct Shaped {
    pub face: FaceId,
    pub size: f32,
    pub text: String,
    pub glyphs: Vec<Glyph>,
}

impl Shaped {
    #[must_use]
    pub fn width(&self) -> f32 {
        self.glyphs.iter().map(|g| g.advance).sum()
    }
}

fn scale(face: &Face<'_>, size: f32) -> f32 {
    size / f32_from(face.units_per_em())
}

/// Shapes `text`. Returns the first character the face cannot show.
///
/// # Errors
/// A character with no glyph in the face.
pub fn shape(fonts: &Fonts, face_id: FaceId, size: f32, text: &str) -> Result<Shaped, char> {
    let face = fonts.face(face_id);
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    let output = rustybuzz::shape(face, &[], buffer);
    let k = scale(face, size);
    let mut glyphs = Vec::with_capacity(output.len());
    for (info, pos) in output.glyph_infos().iter().zip(output.glyph_positions()) {
        let cluster = info.cluster as usize;
        let id = u16::try_from(info.glyph_id).unwrap_or(0);
        if id == 0 {
            return Err(text[cluster..].chars().next().unwrap_or('\u{fffd}'));
        }
        glyphs.push(Glyph {
            id,
            cluster,
            advance: f32_from(pos.x_advance) * k,
            x_offset: f32_from(pos.x_offset) * k,
            y_offset: f32_from(pos.y_offset) * k,
        });
    }
    Ok(Shaped { face: face_id, size, text: text.to_string(), glyphs })
}

/// Height above the baseline of the tallest glyph, in points.
#[must_use]
pub fn height(fonts: &Fonts, shaped: &Shaped) -> f32 {
    let face = fonts.face(shaped.face);
    let k = scale(face, shaped.size);
    shaped
        .glyphs
        .iter()
        .filter_map(|g| face.glyph_bounding_box(rustybuzz::ttf_parser::GlyphId(g.id)))
        .map(|b| f32::from(b.y_max) * k)
        .fold(0.0, f32::max)
}

/// Font units fit in f32 exactly (|v| < 2^24).
fn f32_from(v: i32) -> f32 {
    // Glyph positions are font units (|v| far below 2^24), so this is exact.
    #[allow(clippy::cast_precision_loss)]
    let f = v as f32;
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ligatures_and_clusters() {
        let fonts = Fonts::load();
        let s = shape(&fonts, FaceId::Roman10, 10.0, "first").unwrap();
        // "fi" becomes one ligature glyph covering clusters 0..2.
        assert_eq!(s.glyphs.len(), 4);
        assert_eq!(s.glyphs[1].cluster, 2);
        assert!(s.width() > 15.0 && s.width() < 25.0, "{}", s.width());
    }

    #[test]
    fn width_scales_with_size() {
        let fonts = Fonts::load();
        let a = shape(&fonts, FaceId::Heros, 10.0, "Foo bar").unwrap().width();
        let b = shape(&fonts, FaceId::Heros, 20.0, "Foo bar").unwrap().width();
        assert!((b - 2.0 * a).abs() < 1e-3);
    }

    #[test]
    fn missing_glyph_reports_character() {
        let fonts = Fonts::load();
        assert_eq!(shape(&fonts, FaceId::Roman10, 10.0, "ok \u{1F600}"), Err('\u{1F600}'));
    }

    #[test]
    fn height_of_capitals_is_about_cap_height() {
        let fonts = Fonts::load();
        let s = shape(&fonts, FaceId::Roman10, 10.0, "H").unwrap();
        let h = height(&fonts, &s);
        assert!((6.5..7.2).contains(&h), "{h}");
    }
}
