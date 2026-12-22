use std::fs;
use std::path::{Path, PathBuf};

use gtk::glib;
use roxmltree::{Document, Node};

use crate::config::development_data;

const METAINFO_NAME: &str = "io.github.gor3pig.Custicon.metainfo.xml";
const HELP_BASE: &str = "https://github.com/Gor3pig/Custicon/blob/main/help";
const SITE: &str = "https://gor3pig.github.io/Custicon/";
const SOURCE_LANGUAGE: &str = "en";
const TRANSLATED_GUIDES: [&str; 1] = ["fr"];
const FRENCH: &str = "fr";
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";

pub fn guide_language<T: AsRef<str>>(languages: &[T]) -> &'static str {
    for language in languages {
        let code = language.as_ref().split(['_', '.', '@']).next();
        let code = code.unwrap_or_default();
        if let Some(guide) = TRANSLATED_GUIDES.into_iter().find(|guide| *guide == code) {
            return guide;
        }
        if code == SOURCE_LANGUAGE || code == "C" {
            break;
        }
    }
    SOURCE_LANGUAGE
}

pub fn help_url<T: AsRef<str>>(languages: &[T]) -> String {
    format!("{HELP_BASE}/{}/README.md", guide_language(languages))
}

pub fn website_url<T: AsRef<str>>(languages: &[T]) -> String {
    match guide_language(languages) {
        SOURCE_LANGUAGE => SITE.to_owned(),
        language => format!("{SITE}{language}/"),
    }
}

fn language_of<'a>(node: &Node<'a, '_>) -> Option<&'a str> {
    node.attribute((XML_NAMESPACE, "lang"))
}

fn text_of(node: &Node<'_, '_>) -> String {
    let texts = node.descendants().filter(Node::is_text);
    let text: String = texts.filter_map(|node| node.text()).collect();
    glib::markup_escape_text(crate::numfmt::py_strip(&text))
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
}

fn translated<'a, 'input>(
    parent: Node<'a, 'input>,
    french: bool,
) -> impl Iterator<Item = (&'a str, Node<'a, 'input>)> {
    let sources = parent
        .children()
        .filter(|node| node.is_element() && language_of(node).is_none());
    sources.map(move |node| {
        let following = node.next_sibling_element();
        let translation = following.filter(|next| french && language_of(next) == Some(FRENCH));
        (node.tag_name().name(), translation.unwrap_or(node))
    })
}

pub fn release_notes(metainfo: &str, version: &str, french: bool) -> Option<String> {
    let document = Document::parse(metainfo).ok()?;
    let release = document
        .descendants()
        .find(|node| node.has_tag_name("release") && node.attribute("version") == Some(version))?;
    let description = release
        .children()
        .find(|node| node.has_tag_name("description"))?;
    let mut notes = String::new();
    for (tag, shown) in translated(description, french) {
        match tag {
            "p" => notes.push_str(&format!("<p>{}</p>", text_of(&shown))),
            "ul" | "ol" => {
                let items: String = translated(shown, french)
                    .map(|(_, item)| format!("<li>{}</li>", text_of(&item)))
                    .collect();
                notes.push_str(&format!("<{tag}>{items}</{tag}>"));
            }
            _ => {}
        }
    }
    (!notes.is_empty()).then_some(notes)
}

fn find_metainfo<T: AsRef<Path>>(data_dirs: &[T]) -> Option<PathBuf> {
    let installed = data_dirs
        .iter()
        .map(|directory| directory.as_ref().join("metainfo").join(METAINFO_NAME))
        .find(|path| path.is_file());
    installed.or_else(|| Some(development_data()?.join(format!("{METAINFO_NAME}.in"))))
}

pub fn current_release_notes<T: AsRef<str>, P: AsRef<Path>>(
    version: &str,
    languages: &[T],
    data_dirs: &[P],
) -> Option<String> {
    let text = fs::read_to_string(find_metainfo(data_dirs)?).ok()?;
    let first = languages.first().map(AsRef::as_ref);
    let french = first.is_some_and(|language| language.starts_with(FRENCH));
    release_notes(&text, version, french)
}
