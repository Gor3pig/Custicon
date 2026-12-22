use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use regex::Regex;
use serde_json::Value;

use crate::Outcome;
use crate::icon_sets::{Files, Source};

const PARALLEL_DOWNLOADS: &str = "12";
const OPTIONS: [&str; 10] = [
    "--silent",
    "--show-error",
    "--fail",
    "--location",
    "--retry",
    "3",
    "--create-dirs",
    "--parallel",
    "--parallel-max",
    PARALLEL_DOWNLOADS,
];

#[derive(Debug)]
pub struct Workspace {
    folder: PathBuf,
    is_temporary: bool,
}

impl Drop for Workspace {
    fn drop(&mut self) {
        if self.is_temporary {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }
}

fn encoded(path: &str) -> String {
    let mut output = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            output.push(char::from(byte));
        } else {
            let _ = write!(output, "%{byte:02X}");
        }
    }
    output
}

pub fn safe_place(folder: &Path, path: &str) -> Outcome<PathBuf> {
    let mut components = Path::new(path).components();
    if path.is_empty() || !components.all(|part| matches!(part, Component::Normal(_))) {
        return Err(format!("{path} leads outside the cache").into());
    }
    Ok(folder.join(path))
}

fn curl(requests: &[(String, PathBuf)]) -> Outcome<()> {
    if requests.is_empty() {
        return Ok(());
    }
    let mut config = String::new();
    for (url, place) in requests {
        let place = place.display().to_string();
        let place = place.replace('\\', "\\\\").replace('"', "\\\"");
        writeln!(config, "url = \"{url}\"\noutput = \"{place}\"")?;
    }
    let mut child = Command::new("curl")
        .args(OPTIONS)
        .args(["--config", "-"])
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().ok_or("curl has no input")?;
    input.write_all(config.as_bytes())?;
    drop(input);
    if child.wait()?.success() {
        Ok(())
    } else {
        Err("the download failed".into())
    }
}

impl Workspace {
    pub fn new(cache: Option<PathBuf>) -> Outcome<Self> {
        let is_temporary = cache.is_none();
        let name = format!("custicon-icon-sets-{}", std::process::id());
        let folder = cache.unwrap_or_else(|| std::env::temp_dir().join(name));
        fs::create_dir_all(&folder)?;
        Ok(Self {
            folder,
            is_temporary,
        })
    }

    fn list(&self, source: &Source) -> Outcome<Vec<String>> {
        let place = self.folder.join(format!("{}.json", source.commit));
        if !place.is_file() {
            let (repository, commit) = (source.repository, source.commit);
            let api = "https://api.github.com/repos";
            let url = format!("{api}/{repository}/git/trees/{commit}?recursive=1");
            curl(&[(url, place.clone())])?;
        }
        let tree: Value = serde_json::from_slice(&fs::read(place)?)?;
        if tree.get("truncated") == Some(&Value::Bool(true)) {
            return Err("the list of files is too long to be read at once".into());
        }
        let wanted = Regex::new(source.wanted)?;
        let items = tree.get("tree").and_then(Value::as_array);
        let items = items.ok_or("the list of files cannot be read")?.iter();
        Ok(items
            .filter(|item| item.get("type").and_then(Value::as_str) == Some("blob"))
            .filter_map(|item| item.get("path")?.as_str())
            .filter(|path| wanted.is_match(path))
            .map(str::to_owned)
            .collect())
    }

    pub fn fetch(&self, source: &Source) -> Outcome<Files> {
        let mut wanted = Vec::new();
        for path in self.list(source)? {
            wanted.push((path.clone(), source.repository, source.commit, path));
        }
        for extra in source.extra {
            for path in extra.paths {
                let name = format!("extra:{path}");
                wanted.push((name, extra.repository, extra.commit, (*path).to_owned()));
            }
        }
        let mut places = Vec::new();
        let mut missing = Vec::new();
        for (name, repository, commit, path) in wanted {
            let folder = self.folder.join(repository).join(commit);
            let place = safe_place(&folder, &path)?;
            if !place.is_file() {
                let host = "https://raw.githubusercontent.com";
                let url = format!("{host}/{repository}/{commit}/{}", encoded(&path));
                missing.push((url, place.with_added_extension("part")));
            }
            places.push((name, place));
        }
        curl(&missing)?;
        for (_, part) in &missing {
            fs::rename(part, part.with_extension(""))?;
        }
        let mut files = Files::new();
        for (name, place) in places {
            files.insert(name, fs::read(place)?);
        }
        Ok(files)
    }
}
