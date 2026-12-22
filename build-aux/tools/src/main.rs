use std::path::PathBuf;
use std::process::ExitCode;

use custicon_tools::icon_sets::{SOURCES, Source, build, content_digest, write_set};
use custicon_tools::{Outcome, cargo_sources, download, project};

const USAGE: &str = "usage:
  custicon-tools cargo-sources [--check]
  custicon-tools icon-sets [--cache FOLDER] [--print-digest] [phosphor|emoji|brands]...";

fn update_cargo_sources(arguments: &[String]) -> Outcome<()> {
    match arguments {
        [] => cargo_sources::update(),
        [option] if option == "--check" => cargo_sources::check(),
        _ => Err(USAGE.into()),
    }
}

fn update_icon_sets(arguments: &[String]) -> Outcome<()> {
    let mut cache = None;
    let mut only_digest = false;
    let mut chosen: Vec<&Source> = Vec::new();
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--cache" => cache = Some(PathBuf::from(rest.next().ok_or(USAGE)?)),
            "--print-digest" => only_digest = true,
            name => chosen.push(SOURCES.iter().find(|set| set.name == name).ok_or(USAGE)?),
        }
    }
    if chosen.is_empty() {
        chosen.extend(&SOURCES);
    }
    let workspace = download::Workspace::new(cache)?;
    for source in chosen {
        let files = workspace.fetch(source)?;
        let digest = content_digest(&files);
        if only_digest {
            println!("{} {digest}", source.name);
            continue;
        }
        if digest != source.digest {
            let message = "the content digest is not the pinned one";
            return Err(format!("{}: {message}: {digest}", source.name).into());
        }
        let built = build(source, &files)?;
        write_set(&project().join("src/custicon").join(source.name), &built)?;
        println!("{}: {} icons written", source.name, built.svgs.len());
    }
    Ok(())
}

fn run() -> Outcome<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.split_first() {
        Some((command, rest)) if command == "cargo-sources" => update_cargo_sources(rest),
        Some((command, rest)) if command == "icon-sets" => update_icon_sets(rest),
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
