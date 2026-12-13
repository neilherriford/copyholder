//! Folder names from company and position names (spec FR-005, research "Folder names").

use crate::error::Error;

/// Turns `value` into a folder name: transliterated to ASCII, lowercased, with every run of
/// characters other than `a`–`z` and `0`–`9` replaced by one `-`, and no `-` at either end.
///
/// # Errors
/// [`Error::EmptyName`] when nothing is left (FR-006); `arg` names the argument in the message.
pub fn slug(arg: &'static str, value: &str) -> Result<String, Error> {
    let ascii = deunicode::deunicode(value);
    let mut out = String::with_capacity(ascii.len());
    let mut gap = false;
    for c in ascii.chars() {
        if c.is_ascii_alphanumeric() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(c.to_ascii_lowercase());
        } else {
            gap = true;
        }
    }
    if out.is_empty() {
        Err(Error::EmptyName { arg, value: value.into() })
    } else {
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_slug(s: &str) -> bool {
        !s.is_empty()
            && s.split('-').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
    }

    #[test]
    fn twenty_varied_names_give_clean_stable_slugs() {
        let cases = [
            ("Acme", "acme"),
            ("Acme Corp", "acme-corp"),
            ("Acme, Inc.", "acme-inc"),
            ("acme inc", "acme-inc"),
            ("  Foo   Bar  ", "foo-bar"),
            ("Staff Engineer (Platform)", "staff-engineer-platform"),
            ("Sr. Software Engineer II", "sr-software-engineer-ii"),
            ("C# / .NET Developer", "c-net-developer"),
            ("Node.js Engineer", "node-js-engineer"),
            ("Café Société", "cafe-societe"),
            ("Straße", "strasse"),
            ("Ørsted", "orsted"),
            ("a/b", "a-b"),
            ("../../etc", "etc"),
            ("..", ""),
            ("Foo\\Bar", "foo-bar"),
            ("MiXeD CaSe", "mixed-case"),
            ("2025 Q4 -- Backend", "2025-q4-backend"),
            ("東京", "dong-jing"),
            ("O'Reilly Media", "o-reilly-media"),
            ("---Foo---", "foo"),
        ];
        for (input, want) in cases {
            let got = slug("company", input).unwrap_or_default();
            assert_eq!(got, want, "{input:?}");
            if !want.is_empty() {
                assert!(is_slug(&got), "{got:?} is not a clean slug");
                assert_eq!(slug("company", input).unwrap(), got, "same input, same name");
            }
        }
    }

    #[test]
    fn names_without_letters_or_digits_are_errors() {
        for input in ["", "   ", "!!!", "..", "/", "—"] {
            let e = slug("position", input).unwrap_err();
            assert!(matches!(e, Error::EmptyName { arg: "position", .. }), "{input:?}");
        }
    }
}
