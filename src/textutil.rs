use gio::glib;
use icu_normalizer::DecomposingNormalizerBorrowed;
use icu_normalizer::properties::CanonicalCombiningClassMapBorrowed;
use icu_properties::CodePointMapData;
use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};

pub fn normalize_text(text: &str) -> String {
    let classes = CanonicalCombiningClassMapBorrowed::new();
    let plain: String = decompose(text)
        .chars()
        .filter(|character| classes.get_u8(*character) == 0)
        .collect();
    glib::casefold(plain).into()
}

pub fn decompose(text: &str) -> String {
    DecomposingNormalizerBorrowed::new_nfkd()
        .normalize(text)
        .into_owned()
}

fn is_in(character: char, group: GeneralCategoryGroup) -> bool {
    group.contains(CodePointMapData::<GeneralCategory>::new().get(character))
}

pub fn is_word_letter(character: char) -> bool {
    let letters = GeneralCategoryGroup::Letter
        .union(GeneralCategoryGroup::LetterNumber)
        .union(GeneralCategoryGroup::OtherNumber);
    is_in(character, letters)
}

pub fn is_invisible(character: char) -> bool {
    is_in(character, GeneralCategoryGroup::Other)
}
