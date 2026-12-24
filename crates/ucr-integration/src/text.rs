//! Texts in several languages.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

/// A text in one or more languages, as the Remote shows it in the language of the user.
///
/// A language is named by its code: two lowercase letters, optionally followed by an underscore
/// and a country code, for example `en`, `de` or `de_CH`. Always provide English: the Remote
/// falls back to it.
///
/// A string converts into an English text:
///
/// ```
/// use ucr_integration::Text;
///
/// let name: Text = "Living room".into();
/// assert_eq!(name.get("en"), Some("Living room"));
///
/// let name = Text::en("Living room").with("de", "Wohnzimmer");
/// assert_eq!(name.get("de"), Some("Wohnzimmer"));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Text(BTreeMap<String, String>);

impl Text {
    /// A text in English.
    pub fn en(text: impl Into<String>) -> Self {
        Self::default().with("en", text)
    }

    /// Adds the text in another language, or replaces it.
    #[must_use]
    pub fn with(mut self, language: impl Into<String>, text: impl Into<String>) -> Self {
        self.0.insert(language.into(), text.into());
        self
    }

    /// The text in the given language, if there is one.
    pub fn get(&self, language: &str) -> Option<&str> {
        self.0.get(language).map(String::as_str)
    }

    /// Whether there is no text in any language.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The English text, or else the text in any language.
    pub(crate) fn any(&self) -> Option<&str> {
        self.get("en")
            .or_else(|| self.0.values().next().map(String::as_str))
    }

    /// The text made from this one in each of its languages.
    pub(crate) fn map(&self, f: impl Fn(&str) -> String) -> Text {
        Text(
            self.0
                .iter()
                .map(|(code, text)| (code.clone(), f(text)))
                .collect(),
        )
    }

    /// This text with another one below it, in every language of either. A language one of
    /// them does not have takes its English text, or else its text in any language.
    pub(crate) fn above(&self, below: &Text) -> Text {
        let text = |text: &Text, language: &str| {
            let found = text.get(language).or_else(|| text.any());
            found.unwrap_or_default().to_owned()
        };
        let languages = self.0.keys().chain(below.0.keys());
        let joined = languages.map(|language| {
            let joined = format!("{}\n\n{}", text(self, language), text(below, language));
            (language.clone(), joined)
        });
        Text(joined.collect())
    }

    /// The first language key that is not a valid language code of the Integration API. Valid
    /// codes are two lowercase letters with an optional region, such as `en` or `de_CH`.
    pub(crate) fn invalid_language(&self) -> Option<&str> {
        let valid = |key: &str| {
            let (language, region) = key.split_once('_').unwrap_or((key, ""));
            let word = |c: char| c.is_alphanumeric() || c == '_';
            language.len() == 2
                && language.chars().all(|c| c.is_ascii_lowercase())
                && (!key.contains('_') || (!region.is_empty() && region.chars().all(word)))
        };
        self.0.keys().map(String::as_str).find(|key| !valid(key))
    }

    /// The form of the text in the `uc_api` types.
    pub(crate) fn to_map(&self) -> HashMap<String, String> {
        let texts = self.0.iter();
        texts
            .map(|(language, text)| (language.clone(), text.clone()))
            .collect()
    }
}

/// Keeps the texts of a language map that the user needs, for a Remote that asked for
/// `language`: the best text for it under that code, and English as a fallback, as the
/// Integration API asks of a setup. If the best text is the English one, it is sent once,
/// under `en`.
///
/// The best text is the one in `language`, or else in the same language: without a region,
/// in the region of the same name, or in another region (`de`, `de_DE`, then `de_CH` for
/// `de_AT`), or else the English one, found the same way. A text without
/// either keeps all its languages: the Remote picks one of them.
pub(crate) fn for_language(texts: &mut HashMap<String, String>, language: &str) {
    let base = language.split_once('_').map_or(language, |(base, _)| base);
    // `de`, or else `de_DE`, or else the first `de_…` in the order of the codes.
    let variant = |texts: &HashMap<String, String>, base: &str| {
        let main = format!("{base}_{}", base.to_uppercase());
        let regional = texts
            .iter()
            .filter(|(code, _)| code.split_once('_').is_some_and(|(b, _)| b == base))
            .min_by(|a, b| a.0.cmp(b.0));
        let text = texts.get(base).or_else(|| texts.get(&main));
        text.or(regional.map(|(_, text)| text)).cloned()
    };
    let best = texts
        .get(language)
        .cloned()
        .or_else(|| variant(texts, base));
    let english = variant(texts, "en");
    let reduced: HashMap<String, String> = match (best, english) {
        // The English text is the best one: once, under `en`, which every Remote falls back to.
        (Some(best), Some(english)) if best == english => [("en".to_owned(), english)].into(),
        (Some(best), english) => {
            let fallback = english.map(|english| ("en".to_owned(), english));
            [(language.to_owned(), best)]
                .into_iter()
                .chain(fallback)
                .collect()
        }
        (None, Some(english)) => [("en".to_owned(), english)].into(),
        (None, None) => return,
    };
    *texts = reduced;
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::en(text)
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Self::en(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_keys_are_codes() {
        assert_eq!(Text::en("x").with("de_CH", "y").invalid_language(), None);
        assert_eq!(Text::en("x").with("pt_BR", "y").invalid_language(), None);
        for key in ["english", "EN", "de-CH", "de_", "e"] {
            assert_eq!(Text::en("x").with(key, "y").invalid_language(), Some(key));
        }
    }

    fn for_language(language: &str, texts: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut texts = texts
            .iter()
            .map(|(code, text)| ((*code).to_owned(), (*text).to_owned()))
            .collect();
        super::for_language(&mut texts, language);
        let mut texts: Vec<_> = texts.into_iter().collect();
        texts.sort();
        texts
    }

    fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(code, text)| ((*code).to_owned(), (*text).to_owned()))
            .collect()
    }

    #[test]
    fn a_text_for_one_language_keeps_it_and_english() {
        let all = [("de", "Gerät"), ("en", "Device"), ("fr", "Appareil")];
        assert_eq!(
            for_language("de", &all),
            pairs(&[("de", "Gerät"), ("en", "Device")])
        );
        // English alone.
        assert_eq!(for_language("en", &all), pairs(&[("en", "Device")]));
        // The English text once, under `en`, which a Remote and tests fall back to.
        assert_eq!(for_language("en_US", &all), pairs(&[("en", "Device")]));
        assert_eq!(
            for_language("en_US", &[("en_US", "Color"), ("en", "Colour")]),
            pairs(&[("en", "Colour"), ("en_US", "Color")])
        );
        // Another region, or the language without one, under the code that was asked for.
        assert_eq!(
            for_language("de_AT", &all),
            pairs(&[("de_AT", "Gerät"), ("en", "Device")])
        );
        let regional = [("de_DE", "Gerät"), ("de_CH", "Gerät CH"), ("en", "Device")];
        assert_eq!(
            for_language("de_AT", &regional),
            pairs(&[("de_AT", "Gerät"), ("en", "Device")])
        );
        assert_eq!(
            for_language("de", &[("de_CH", "Gerät CH"), ("en", "Device")]),
            pairs(&[("de", "Gerät CH"), ("en", "Device")])
        );
        assert_eq!(
            for_language("de_DE", &regional),
            pairs(&[("de_DE", "Gerät"), ("en", "Device")])
        );
        // No text in the language: English only.
        assert_eq!(for_language("it", &all), pairs(&[("en", "Device")]));
        let us = [("en_US", "Color"), ("en_GB", "Colour")];
        assert_eq!(for_language("it", &us), pairs(&[("en", "Colour")]));
        // Neither: all languages stay.
        let neither = [("de", "Gerät"), ("fr", "Appareil")];
        assert_eq!(for_language("it", &neither), pairs(&neither));
        // A language without English.
        assert_eq!(
            for_language("de", &[("de", "Gerät")]),
            pairs(&[("de", "Gerät")])
        );
        assert_eq!(for_language("de", &[]), pairs(&[]));
    }

    #[test]
    fn a_string_is_english() {
        let text: Text = "Hello".into();
        assert_eq!(text, Text::en("Hello"));
        assert_eq!(text.get("en"), Some("Hello"));
        assert_eq!(text.get("de"), None);
        assert!(!text.is_empty());
        assert!(Text::default().is_empty());
    }

    #[test]
    fn with_adds_and_replaces() {
        let text = Text::en("Hello").with("de", "Hallo").with("en", "Hi");
        assert_eq!(text.get("en"), Some("Hi"));
        assert_eq!(text.get("de"), Some("Hallo"));
    }

    #[test]
    fn above_joins_in_every_language() {
        let top = Text::en("Error").with("fr", "Erreur");
        let below = Text::en("Text").with("de", "Text DE");
        let joined = top.above(&below);
        assert_eq!(joined.get("en"), Some("Error\n\nText"));
        assert_eq!(joined.get("de"), Some("Error\n\nText DE"));
        assert_eq!(joined.get("fr"), Some("Erreur\n\nText"));
    }

    #[test]
    fn json_is_a_language_map() {
        let text = Text::en("Hello").with("de", "Hallo");
        let json = serde_json::to_value(&text).unwrap();
        assert_eq!(json, serde_json::json!({ "de": "Hallo", "en": "Hello" }));
        assert_eq!(serde_json::from_value::<Text>(json).unwrap(), text);
    }
}
