#![expect(clippy::print_stdout, reason = "this program prints its measurements")]

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use custicon::registry::Backend;
use custicon::service::{Service, Surroundings};
use custicon::settings::Settings;
use custicon::store::Store;

const SINGLE: usize = 50;
const BATCH: usize = 100;

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn median(mut samples: Vec<Duration>) -> f64 {
    samples.sort_unstable();
    samples
        .get(samples.len() / 2)
        .copied()
        .map_or(0.0, milliseconds)
}

fn resident_memory() -> String {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find(|line| line.starts_with("VmRSS"));
    line.unwrap_or("VmRSS unknown").to_owned()
}

fn measure(root: &Path) -> Result<(), Box<dyn Error>> {
    let around = Surroundings {
        theme_name: Box::new(|| "Adwaita".to_owned()),
        accent_color: Box::new(|| "#3584e4".to_owned()),
        search_dirs: Some(vec![PathBuf::from("/usr/share/icons")]),
        backend: Backend::Gvfs,
        icon_sets: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/custicon"),
    };
    let service = Service::new(Store::new(root.join("data")), around);
    let names = service
        .icon_sets()
        .get("phosphor")
        .ok_or("phosphor")?
        .all_names();
    let settings: Vec<Settings> = names.iter().map(|name| Settings::named(name)).collect();
    let folders: Vec<PathBuf> = (0..SINGLE + BATCH)
        .map(|number| root.join(format!("dossiers/Dossier é {number}")))
        .collect();
    for folder in &folders {
        fs::create_dir_all(folder)?;
    }
    let (single, batch) = folders.split_at(SINGLE);
    let start = Instant::now();
    service.build(settings.first().ok_or("names")?, None)?;
    println!(
        "build, first        {:8.3} ms",
        milliseconds(start.elapsed())
    );
    let mut builds = Vec::new();
    let mut applies = Vec::new();
    for (folder, settings) in single.iter().zip(&settings) {
        let start = Instant::now();
        service.build(settings, None)?;
        builds.push(start.elapsed());
        let start = Instant::now();
        service.apply(folder, settings)?;
        applies.push(start.elapsed());
    }
    println!("build, median       {:8.3} ms", median(builds));
    println!("apply, median       {:8.3} ms", median(applies));
    let start = Instant::now();
    let report = service.apply_many(batch, settings.get(7).ok_or("names")?);
    let elapsed = milliseconds(start.elapsed());
    println!(
        "apply {:3} folders   {elapsed:8.1} ms",
        report.applied.len()
    );
    let start = Instant::now();
    let report = service.regenerate_all()?;
    let elapsed = milliseconds(start.elapsed());
    println!(
        "regenerate {:3}      {elapsed:8.1} ms",
        report.unchanged.len()
    );
    let start = Instant::now();
    let known = service.customized()?;
    let stale = service.outdated(&known).len();
    let elapsed = milliseconds(start.elapsed());
    println!("check {:3}, {stale} stale  {elapsed:8.1} ms", known.len());
    println!("{}", resident_memory());
    let start = Instant::now();
    let report = service.reset_all()?;
    let elapsed = milliseconds(start.elapsed());
    println!(
        "reset {:3}           {elapsed:8.1} ms",
        report.restored.len()
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let base =
        std::env::var_os("CUSTICON_BENCH_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let root = base.join(format!("custicon-bench-{}", std::process::id()));
    fs::create_dir_all(&root)?;
    let outcome = measure(&root);
    fs::remove_dir_all(&root)?;
    outcome
}
