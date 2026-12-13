//! Bundled font faces and style → face resolution (FR-005d).

use rustybuzz::Face;

use crate::template::schema::{Family, Shape, TextStyle};

macro_rules! font {
    ($file:literal) => {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts/", $file))
    };
}

/// One bundled font face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FaceId {
    Roman10,
    Roman10Bold,
    Roman10Italic,
    Roman10BoldItalic,
    Roman12,
    Roman12Bold,
    Roman12Italic,
    Slant10,
    Caps10,
    Caps10Oblique,
    Heros,
    HerosBold,
    HerosItalic,
    HerosBoldItalic,
}

impl FaceId {
    pub const ALL: [Self; 14] = [
        Self::Roman10,
        Self::Roman10Bold,
        Self::Roman10Italic,
        Self::Roman10BoldItalic,
        Self::Roman12,
        Self::Roman12Bold,
        Self::Roman12Italic,
        Self::Slant10,
        Self::Caps10,
        Self::Caps10Oblique,
        Self::Heros,
        Self::HerosBold,
        Self::HerosItalic,
        Self::HerosBoldItalic,
    ];

    /// The face's OpenType data.
    #[must_use]
    pub fn data(self) -> &'static [u8] {
        match self {
            Self::Roman10 => font!("lmroman10-regular.otf"),
            Self::Roman10Bold => font!("lmroman10-bold.otf"),
            Self::Roman10Italic => font!("lmroman10-italic.otf"),
            Self::Roman10BoldItalic => font!("lmroman10-bolditalic.otf"),
            Self::Roman12 => font!("lmroman12-regular.otf"),
            Self::Roman12Bold => font!("lmroman12-bold.otf"),
            Self::Roman12Italic => font!("lmroman12-italic.otf"),
            Self::Slant10 => font!("lmromanslant10-regular.otf"),
            Self::Caps10 => font!("lmromancaps10-regular.otf"),
            Self::Caps10Oblique => font!("lmromancaps10-oblique.otf"),
            Self::Heros => font!("texgyreheros-regular.otf"),
            Self::HerosBold => font!("texgyreheros-bold.otf"),
            Self::HerosItalic => font!("texgyreheros-italic.otf"),
            Self::HerosBoldItalic => font!("texgyreheros-bolditalic.otf"),
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|f| *f == self).unwrap_or(0)
    }
}

/// Sizes from this one up use Latin Modern's 12 pt optical size.
const OPTICAL_12: f32 = 11.5;

/// Picks the bundled face for a style.
///
/// # Errors
/// A combination with no bundled face, described for the user.
pub fn resolve(style: &TextStyle) -> Result<FaceId, String> {
    let large = style.size >= OPTICAL_12;
    match (style.family, style.small_caps, style.bold, style.shape) {
        (Family::Sans, true, _, _) => Err("the sans font has no small caps".into()),
        (Family::Sans, false, _, Shape::Slanted) => Err("the sans font has no slanted face; use italic".into()),
        (Family::Sans, false, false, Shape::Upright) => Ok(FaceId::Heros),
        (Family::Sans, false, true, Shape::Upright) => Ok(FaceId::HerosBold),
        (Family::Sans, false, false, Shape::Italic) => Ok(FaceId::HerosItalic),
        (Family::Sans, false, true, Shape::Italic) => Ok(FaceId::HerosBoldItalic),
        (Family::Serif, true, true, _) => Err("there is no bold small caps face".into()),
        (Family::Serif, true, false, Shape::Upright) => Ok(FaceId::Caps10),
        (Family::Serif, true, false, Shape::Italic | Shape::Slanted) => Ok(FaceId::Caps10Oblique),
        (Family::Serif, false, true, Shape::Slanted) => Err("there is no bold slanted face".into()),
        (Family::Serif, false, true, Shape::Italic) => Ok(FaceId::Roman10BoldItalic),
        (Family::Serif, false, false, Shape::Slanted) => Ok(FaceId::Slant10),
        (Family::Serif, false, true, Shape::Upright) => Ok(if large { FaceId::Roman12Bold } else { FaceId::Roman10Bold }),
        (Family::Serif, false, false, Shape::Italic) => Ok(if large { FaceId::Roman12Italic } else { FaceId::Roman10Italic }),
        (Family::Serif, false, false, Shape::Upright) => Ok(if large { FaceId::Roman12 } else { FaceId::Roman10 }),
    }
}

/// All bundled faces, parsed once.
pub struct Fonts {
    faces: Vec<Face<'static>>,
}

impl Fonts {
    /// Parses every bundled face.
    ///
    /// # Panics
    /// If a bundled font is corrupt, which the tests rule out.
    #[must_use]
    pub fn load() -> Self {
        let faces = FaceId::ALL
            .iter()
            .map(|id| Face::from_slice(id.data(), 0).unwrap_or_else(|| panic!("bundled font {id:?} is corrupt")))
            .collect();
        Self { faces }
    }

    #[must_use]
    pub fn face(&self, id: FaceId) -> &Face<'static> {
        &self.faces[id.index()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template::schema::Color;

    fn style(family: Family, size: f32, bold: bool, shape: Shape, small_caps: bool) -> TextStyle {
        TextStyle {
            family,
            size,
            bold,
            shape,
            small_caps,
            color: Color::BLACK,
            line_height: 1.2,
            space_before: 0.0,
            space_after: 0.0,
        }
    }

    #[test]
    fn every_face_loads_and_has_basic_glyphs() {
        let fonts = Fonts::load();
        for id in FaceId::ALL {
            let face = fonts.face(id);
            for c in ['a', 'Z', ' ', '-', '•', '–', '—', '\u{2019}'] {
                assert!(face.glyph_index(c).is_some(), "{id:?} lacks {c:?}");
            }
        }
    }

    #[test]
    fn resolves_like_the_specimens() {
        use Family::{Sans, Serif};
        use Shape::{Italic, Slanted, Upright};
        assert_eq!(resolve(&style(Serif, 9.96, false, Upright, false)), Ok(FaceId::Roman10));
        assert_eq!(resolve(&style(Serif, 11.96, false, Italic, false)), Ok(FaceId::Roman12Italic));
        assert_eq!(resolve(&style(Serif, 11.96, false, Upright, false)), Ok(FaceId::Roman12));
        assert_eq!(resolve(&style(Serif, 11.96, true, Upright, false)), Ok(FaceId::Roman12Bold));
        assert_eq!(resolve(&style(Serif, 9.96, true, Upright, false)), Ok(FaceId::Roman10Bold));
        assert_eq!(resolve(&style(Serif, 9.96, false, Italic, false)), Ok(FaceId::Roman10Italic));
        assert_eq!(resolve(&style(Serif, 20.66, true, Italic, false)), Ok(FaceId::Roman10BoldItalic));
        assert_eq!(resolve(&style(Serif, 9.96, false, Slanted, false)), Ok(FaceId::Slant10));
        assert_eq!(resolve(&style(Serif, 11.96, false, Italic, true)), Ok(FaceId::Caps10Oblique));
        assert_eq!(resolve(&style(Serif, 11.96, false, Upright, true)), Ok(FaceId::Caps10));
        assert_eq!(resolve(&style(Sans, 9.96, false, Upright, false)), Ok(FaceId::Heros));
        assert_eq!(resolve(&style(Sans, 9.96, true, Upright, false)), Ok(FaceId::HerosBold));
        assert_eq!(resolve(&style(Sans, 9.96, false, Italic, false)), Ok(FaceId::HerosItalic));
        assert_eq!(resolve(&style(Sans, 9.96, true, Italic, false)), Ok(FaceId::HerosBoldItalic));
    }

    #[test]
    fn unsupported_combinations_are_errors() {
        use Family::{Sans, Serif};
        use Shape::{Slanted, Upright};
        assert!(resolve(&style(Serif, 10.0, true, Upright, true)).is_err());
        assert!(resolve(&style(Sans, 10.0, false, Upright, true)).is_err());
        assert!(resolve(&style(Sans, 10.0, false, Slanted, false)).is_err());
        assert!(resolve(&style(Serif, 10.0, true, Slanted, false)).is_err());
    }
}
