//! The bundled `en_US` Hunspell dictionary (`spellbook`).

use super::Checker;

const AFF: &str = include_str!("../../assets/dict/en_US.aff");
const DIC: &str = include_str!("../../assets/dict/en_US.dic");

pub struct Hunspell {
    dict: spellbook::Dictionary,
}

impl Hunspell {
    /// Loads the bundled dictionary.
    ///
    /// # Panics
    /// If the bundled dictionary is corrupt, which the tests rule out.
    #[must_use]
    pub fn new() -> Self {
        let dict = spellbook::Dictionary::new(AFF, DIC).expect("bundled en_US dictionary parses");
        Self { dict }
    }
}

impl Default for Hunspell {
    fn default() -> Self {
        Self::new()
    }
}

impl Checker for Hunspell {
    fn misspelled(&mut self, words: &str) -> Vec<String> {
        words.split(' ').filter(|w| !w.is_empty() && !self.dict.check(w)).map(String::from).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn us_english() {
        let mut h = Hunspell::new();
        assert_eq!(h.misspelled("the color teh accomodate it's Organize"), ["teh", "accomodate"]);
        assert_eq!(h.misspelled("colour"), ["colour"]);
    }
}
