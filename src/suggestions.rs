use crate::iconsets::{BRANDS, EMOJI, IconSets, PHOSPHOR, Rank};
use crate::keywords::{PHOSPHOR_KEYWORDS, english_fragments};
use crate::textutil::{is_word_letter, normalize_text};

pub const DEFAULT_COUNT: usize = 8;

const MIN_WORD_LENGTH: usize = 3;
const QUOTAS: [usize; 3] = [4, 2, 3];
const PHOSPHOR_PER_WORD: usize = 3;

fn push_new(list: &mut Vec<String>, names: impl IntoIterator<Item = String>) {
    for name in names {
        if !list.contains(&name) {
            list.push(name);
        }
    }
}

fn split_camel_case(name: &str) -> String {
    let mut result = String::with_capacity(name.len() + 4);
    let mut after_lowercase = false;
    for character in name.chars() {
        if after_lowercase && character.is_ascii_uppercase() {
            result.push(' ');
        }
        result.push(character);
        after_lowercase = character.is_ascii_lowercase();
    }
    result
}

pub fn folder_words(folder_name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let text = normalize_text(&split_camel_case(folder_name));
    let long = text
        .split(|character| !is_word_letter(character))
        .filter(|word| word.chars().count() >= MIN_WORD_LENGTH);
    push_new(&mut words, long.map(str::to_owned));
    words
}

fn candidates(word: &str) -> Vec<&str> {
    let mut found = vec![word];
    if word.chars().count() > MIN_WORD_LENGTH {
        found.extend(word.strip_suffix(['s', 'x']));
    }
    found
}

fn round_robin(lists: &[Vec<String>]) -> Vec<String> {
    let mut merged = Vec::new();
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    for position in 0..longest {
        push_new(
            &mut merged,
            lists
                .iter()
                .filter_map(|items| items.get(position))
                .cloned(),
        );
    }
    merged
}

fn phosphor_matches(sets: &IconSets, word: &str) -> Vec<String> {
    let mut found = Vec::new();
    for candidate in candidates(word) {
        for fragment in english_fragments(candidate, PHOSPHOR_KEYWORDS) {
            push_new(&mut found, sets.search(PHOSPHOR, fragment, 1, Rank::Tag));
        }
    }
    if found.is_empty() {
        for candidate in candidates(word) {
            push_new(
                &mut found,
                sets.search(PHOSPHOR, candidate, 2, Rank::Prefix),
            );
        }
    }
    found.truncate(PHOSPHOR_PER_WORD);
    found
}

fn emoji_matches(sets: &IconSets, word: &str) -> Vec<String> {
    candidates(word)
        .into_iter()
        .map(|candidate| sets.search(EMOJI, candidate, 2, Rank::Word))
        .find(|found| !found.is_empty())
        .unwrap_or_default()
}

fn brand_matches(sets: &IconSets, word: &str) -> Vec<String> {
    candidates(word)
        .into_iter()
        .flat_map(|candidate| sets.search(BRANDS, candidate, 1, Rank::Exact))
        .collect()
}

pub fn suggest(folder_name: &str, sets: &IconSets, limit: usize) -> Vec<String> {
    let words = folder_words(folder_name);
    let pool = |matches: fn(&IconSets, &str) -> Vec<String>| {
        let lists: Vec<Vec<String>> = words.iter().map(|word| matches(sets, word)).collect();
        round_robin(&lists)
    };
    let pools = [
        pool(phosphor_matches),
        pool(brand_matches),
        pool(emoji_matches),
    ];
    let mut chosen = Vec::new();
    for (names, quota) in pools.iter().zip(QUOTAS) {
        push_new(&mut chosen, names.iter().take(quota).cloned());
    }
    push_new(&mut chosen, pools.into_iter().flatten());
    chosen.truncate(limit);
    chosen
}
