//! Which language a page is in: the script comes from Tesseract's orientation and
//! script detection, the language from common words in a first reading.

/// Languages whose models take the first reading of a page in `script` (the
/// name Tesseract reports). Empty for a script Charted cannot read.
pub fn models_for(script: &str) -> &'static [&'static str] {
    match script {
        "Latin" => &["en"],
        "Arabic" => &["ar", "fa", "ur"],
        "Cyrillic" => &["ru"],
        "Han" | "Japanese" => &["zh", "zh-Hant", "ja"],
        "Hangul" | "Korean" => &["ko"],
        "Devanagari" => &["hi"],
        "Bengali" => &["bn"],
        "Thai" => &["th"],
        _ => &[],
    }
}

const LATIN: &[(&str, &str)] = &[
    ("en", "the and of to is that for with this are was you from have not"),
    ("es", "el los las del que por una con para es como pero más está y"),
    ("pt", "os não uma com para do da em é são mais mas também você ao"),
    ("fr", "le les des est une pour dans que avec sur pas vous ce aux et"),
    ("de", "der die das und ist nicht mit für ein eine auf den sich auch von"),
    ("tr", "bir ve bu için ile olarak olan daha çok gibi değil kadar icin cok"),
    ("vi", "và của là có không được trong cho các một những người này đã"),
    ("ht", "nan yo ak pou li se ki pa mwen gen sou yon anpil kapab"),
    ("qu", "kay chay huk mana kaq ima hina nisqa runa wan kanku kachkan llaqta"),
];

const ARABIC: &[(&str, &str)] = &[
    ("ar", "في من على إلى الى أن ان هذا هذه التي الذي عن مع كان"),
    ("fa", "در از که را این است با به برای آن می شود های"),
    ("ur", "ہے ہیں میں کے کی کا اور سے کو پر نے یہ اس"),
];

/// Characters found mostly in one of the two ways of writing Chinese.
const SIMPLIFIED: &str = "这个们来说国会学与为时对发经过还进种现实";
const TRADITIONAL: &str = "這個們來說國會學與為時對發經過還進種現實";

/// The one language clearly ahead, with at least three hits.
fn best(scores: impl Iterator<Item = (&'static str, usize)>) -> Option<&'static str> {
    let mut all: Vec<_> = scores.collect();
    all.sort_by(|a, b| b.1.cmp(&a.1));
    let (first, hits) = *all.first()?;
    let next = all.get(1).map_or(0, |s| s.1);
    (hits >= 3 && hits * 2 >= next * 3).then_some(first)
}

fn by_words(text: &str, lists: &'static [(&'static str, &'static str)]) -> Option<&'static str> {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || c.is_ascii_punctuation() || "،؛؟۔«»“”¿¡".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    best(lists.iter().map(|&(code, common)| {
        let hits = words.iter().filter(|w| common.split(' ').any(|c| c == **w)).count();
        (code, hits)
    }))
}

/// Labels and headings often have no common words. Many words with the article
/// "ال", and no letter Persian or Urdu adds, still point to Arabic.
fn arabic_article(text: &str) -> Option<&'static str> {
    if text.chars().any(|c| "پچژگٹڈڑںھہے".contains(c)) {
        return None;
    }
    let words = text.split_whitespace().count();
    let with = text.split_whitespace().filter(|w| w.starts_with("ال") && w.chars().count() > 3).count();
    (with >= 2 && with * 3 >= words).then_some("ar")
}

/// The language of a first reading, or `None` when it is not clear.
pub fn guess(script: &str, text: &str) -> Option<&'static str> {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    // Too little to judge, whatever the script.
    if letters < 12 {
        return None;
    }
    match script {
        "Latin" => by_words(text, LATIN),
        "Arabic" => by_words(text, ARABIC).or_else(|| arabic_article(text)),
        "Han" | "Japanese" => {
            let count = |set: &str| text.chars().filter(|c| set.contains(*c)).count();
            let kana = text.chars().filter(|c| ('\u{3040}'..='\u{30ff}').contains(c)).count();
            if kana * 10 >= letters {
                return Some("ja");
            }
            // These two lists are short, so one hit more on either side decides.
            let (s, t) = (count(SIMPLIFIED), count(TRADITIONAL));
            match s.cmp(&t) {
                std::cmp::Ordering::Greater => Some("zh"),
                std::cmp::Ordering::Less => Some("zh-Hant"),
                std::cmp::Ordering::Equal => None,
            }
        }
        // One certified language per script.
        _ => match models_for(script) {
            [only] => Some(only),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_languages_apart_by_common_words() {
        let case = |script, text| guess(script, text);
        assert_eq!(case("Latin", "The total of the bill is due for this month."), Some("en"));
        assert_eq!(case("Latin", "El total de la factura es para los clientes del mes."), Some("es"));
        assert_eq!(case("Latin", "Die Rechnung ist nicht mit der Post und das war auch gut."), Some("de"));
        assert_eq!(case("Arabic", "هي موسوعة من على الإنترنت في العالم التي"), Some("ar"));
        assert_eq!(case("Arabic", "فاتورة الكهرباء المبلغ المستحق"), Some("ar"));
        assert_eq!(case("Arabic", "این متن است که در آن از فارسی استفاده می شود"), Some("fa"));
        assert_eq!(case("Arabic", "یہ اردو میں لکھا گیا ہے اور اس کے بارے میں ہے"), Some("ur"));
        assert_eq!(case("Han", "我们这个国家的学校很多很好很大"), Some("zh"));
        assert_eq!(case("Han", "これはにほんごのぶんしょうです日本語"), Some("ja"));
    }

    #[test]
    fn stays_unsure_on_little_or_mixed_text() {
        assert_eq!(guess("Latin", "Total 48213"), None);
        assert_eq!(guess("Latin", "Lorem ipsum dolor sit amet consectetur"), None);
        assert_eq!(guess("Armenian", "abcdefghijklmnop"), None);
    }
}
