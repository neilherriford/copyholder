//! The macOS system spell checker (`NSSpellChecker`), fixed to US English.
//! See research.md "Spelling on macOS".

use objc2::rc::Retained;
use objc2_app_kit::NSSpellChecker;
use objc2_foundation::NSString;

use super::Checker;

pub struct Macos {
    checker: Retained<NSSpellChecker>,
}

impl Macos {
    /// The shared checker set to `en_US` with language detection off, or
    /// `None` if US English is unavailable.
    #[must_use]
    pub fn new() -> Option<Self> {
        let checker = NSSpellChecker::sharedSpellChecker();
        checker.setAutomaticallyIdentifiesLanguages(false);
        checker.setLanguage(&NSString::from_str("en_US")).then_some(Self { checker })
    }
}

impl Checker for Macos {
    fn misspelled(&mut self, words: &str) -> Vec<String> {
        let text = NSString::from_str(words);
        let units: Vec<u16> = words.encode_utf16().collect();
        let mut out = Vec::new();
        let mut start = 0usize;
        while start < units.len() {
            let Ok(from) = isize::try_from(start) else { break };
            let range = self.checker.checkSpellingOfString_startingAt(&text, from);
            // The scan wraps to the start; stop when it does, or finds nothing.
            if range.length == 0 || range.location < start || range.location >= units.len() {
                break;
            }
            let end = (range.location + range.length).min(units.len());
            out.push(String::from_utf16_lossy(&units[range.location..end]));
            start = end;
        }
        out
    }
}
