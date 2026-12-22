mod support;

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use roxmltree::Document;
use serde_json::Value;
use support::TestResult;

type Failure = Box<dyn Error>;
type Tag = (String, BTreeMap<String, String>);

const SITE: &str = "https://gor3pig.github.io/Custicon/";
const METAINFO: &str = "data/io.github.gor3pig.Custicon.metainfo.xml.in";
const DESKTOP: &str = "data/io.github.gor3pig.Custicon.desktop.in";
const MANIFEST: &str = "build-aux/io.github.gor3pig.Custicon.json";
const PAGES: [(&str, &str, &str); 2] = [
    ("en", "fr", "data/website/index.html"),
    ("fr", "en", "data/website/fr/index.html"),
];
const SCREENS: [&str; 7] = [
    "picker", "phosphor", "emoji", "brands", "tint", "choosing", "states",
];
const GENERATED: [&str; 4] = [
    "images/custicon-64x64.png",
    "images/custicon-256x256.png",
    "images/share.png",
    "custicon.flatpakref",
];
const PERMISSIONS: [&str; 8] = [
    "--device=dri",
    "--filesystem=home",
    "--nosocket=x11",
    "--share=ipc",
    "--socket=fallback-x11",
    "--socket=wayland",
    "--talk-name=org.gtk.vfs.Daemon",
    "--talk-name=org.gtk.vfs.Metadata",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> Result<String, Failure> {
    fs::read_to_string(root().join(path)).map_err(|error| format!("{path}: {error}").into())
}

fn attributes(mut text: &str) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    while let Some((before, rest)) = text.split_once("=\"") {
        let Some((value, after)) = rest.split_once('"') else {
            break;
        };
        let name = before.split_whitespace().last().unwrap_or_default();
        found.insert(name.to_owned(), value.to_owned());
        text = after;
    }
    found
}

fn tags(html: &str) -> Vec<Tag> {
    let mut found = Vec::new();
    for part in html.split('<').skip(1) {
        let end = part.find(|letter: char| letter.is_whitespace() || letter == '>');
        let (name, rest) = part.split_at(end.unwrap_or(part.len()));
        let mut is_quoted = false;
        let close = rest.find(|letter| {
            is_quoted ^= letter == '"';
            letter == '>' && !is_quoted
        });
        let inside = rest.get(..close.unwrap_or(rest.len())).unwrap_or_default();
        found.push((name.to_owned(), attributes(inside)));
    }
    found
}

fn values<'a>(tags: &'a [Tag], names: &[&str], attribute: &str) -> Vec<&'a str> {
    let wanted = tags
        .iter()
        .filter(|(name, _)| names.contains(&name.as_str()));
    wanted
        .filter_map(|(_, attributes)| Some(attributes.get(attribute)?.as_str()))
        .collect()
}

fn size(path: &Path) -> Result<u64, Failure> {
    let info = fs::metadata(path);
    Ok(info
        .map_err(|error| format!("{}: {error}", path.display()))?
        .len())
}

#[test]
fn the_launcher_accepts_folders() -> TestResult {
    let entry = read(DESKTOP)?;
    assert!(
        entry
            .lines()
            .any(|line| line.starts_with("Exec=") && line.ends_with(" %F"))
    );
    assert!(
        entry
            .lines()
            .any(|line| line == "MimeType=inode/directory;")
    );
    Ok(())
}

#[test]
fn the_package_asks_for_the_reviewed_permissions_only() -> TestResult {
    let manifest: Value = serde_json::from_str(&read(MANIFEST)?)?;
    let asked = manifest["finish-args"].as_array().ok_or("no permission")?;
    let mut asked: Vec<&str> = asked.iter().filter_map(Value::as_str).collect();
    asked.sort_unstable();
    assert_eq!(asked, PERMISSIONS);
    Ok(())
}

#[test]
fn the_store_page_points_to_what_is_published() -> TestResult {
    let text = read(METAINFO)?;
    let document = Document::parse(&text)?;
    let nodes = || document.descendants();
    let link = |kind: &str| {
        let mut links = nodes().filter(|node| node.has_tag_name("url"));
        links
            .find(|node| node.attribute("type") == Some(kind))
            .and_then(|node| node.text())
    };
    assert_eq!(link("homepage"), Some(SITE));
    assert!(link("bugtracker").is_some() && link("help").is_some());
    let release = nodes()
        .find(|node| node.has_tag_name("release"))
        .ok_or("no release")?;
    assert_eq!(release.attribute("version"), Some(custicon::VERSION));
    let images: Vec<&str> = nodes()
        .filter(|node| node.has_tag_name("image"))
        .filter_map(|node| node.text())
        .collect();
    assert!(!images.is_empty());
    for image in images {
        let name = image
            .trim()
            .strip_prefix(SITE)
            .and_then(|path| path.strip_prefix("screenshots/"));
        size(
            &root()
                .join("data/screenshots")
                .join(name.ok_or("another address")?),
        )?;
    }
    assert!(
        read(".github/workflows/pages.yml")?
            .contains("cp data/screenshots/*.png _site/screenshots/")
    );
    Ok(())
}

#[test]
fn every_link_of_the_site_leads_somewhere() -> TestResult {
    let site = root().join("data/website").canonicalize()?;
    for (_, _, page) in PAGES {
        let tags = tags(&read(page)?);
        let folder = root()
            .join(page)
            .parent()
            .ok_or("no folder")?
            .canonicalize()?;
        let everything: Vec<&str> = tags.iter().map(|(name, _)| name.as_str()).collect();
        let anchors = values(&tags, &everything, "id");
        let mut links = values(&tags, &["a", "link"], "href");
        links.extend(values(&tags, &["img", "script"], "src"));
        assert!(links.len() > 20, "{page}");
        for link in links {
            let (target, anchor) = link.split_once('#').unwrap_or((link, ""));
            if target.is_empty() {
                assert!(anchors.contains(&anchor), "{page}: {link}");
            } else if !target.contains(':') {
                let mut place = folder.clone();
                for part in target.split('/') {
                    match part {
                        ".." => assert!(place.pop()),
                        "." | "" => {}
                        name => place.push(name),
                    }
                }
                let relative = place.strip_prefix(&site)?.to_string_lossy();
                assert!(
                    GENERATED.contains(&&*relative) || place.exists(),
                    "{page}: {link}"
                );
            }
        }
        let thumbs = values(&tags, &everything, "data-thumb");
        assert_eq!(thumbs.len(), SCREENS.len());
        for thumb in thumbs {
            assert!(size(&folder.join(thumb))? < 40_000, "{thumb}");
        }
    }
    for item in fs::read_dir(site.join("images"))? {
        let path = item?.path();
        if path.extension().is_some_and(|end| end == "webp") {
            assert!(size(&path)? < 90_000, "{}", path.display());
        }
    }
    Ok(())
}

#[test]
fn the_site_speaks_both_languages() -> TestResult {
    for (language, other, page) in PAGES {
        let text = read(page)?;
        let tags = tags(&text);
        for screen in SCREENS {
            assert!(
                text.contains(&format!("{language}-{screen}.webp")),
                "{screen}"
            );
        }
        assert!(!text.contains(&format!("{other}-main.webp")));
        assert!(text.contains(&format!("data-language=\"{other}\"")));
        for (code, address) in [("en", SITE.to_owned()), ("fr", format!("{SITE}fr/"))] {
            let mut links = tags.iter().filter(|(name, _)| name == "link");
            let link =
                links.find(|(_, found)| found.get("hreflang").is_some_and(|name| name == code));
            assert_eq!(
                link.and_then(|(_, found)| found.get("href")),
                Some(&address)
            );
        }
        let redirects = values(&tags, &["script"], "src")
            .iter()
            .any(|name| name.ends_with("language.js"));
        assert_eq!(redirects, language == "en");
    }
    let script = read("data/website/language.js")?;
    let map = script
        .split_once("FRENCH_ANCHORS = ")
        .and_then(|(_, rest)| rest.split_once(';'));
    let map: BTreeMap<String, String> = serde_json::from_str(map.ok_or("no anchors")?.0)?;
    assert!(!map.is_empty());
    for (english, french) in map {
        for (anchor, page) in [(english, PAGES[0].2), (french, PAGES[1].2)] {
            let id = format!("id=\"{}\"", anchor.trim_start_matches('#'));
            assert!(read(page)?.contains(&id), "{page}: {anchor}");
        }
    }
    let map = read("data/website/sitemap.xml")?;
    assert!(
        map.contains(&format!("<loc>{SITE}</loc>"))
            && map.contains(&format!("<loc>{SITE}fr/</loc>"))
    );
    for name in ["language.js", "script.js"] {
        assert!(
            read(&format!("data/website/{name}"))?.contains("\"custicon-language\""),
            "{name}"
        );
    }
    Ok(())
}
