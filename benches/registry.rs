use std::hint::black_box;
use std::path::PathBuf;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use custicon::registry::{Backend, Entry, Settings};
use custicon::store::Store;

fn entry(number: usize) -> Entry {
    Entry {
        folder: format!("/home/user/Documents/Folder {number:04}"),
        digest: format!("{number:032x}"),
        theme: "Adwaita".to_owned(),
        color: "#438de6".to_owned(),
        settings: [
            ("glyph_name", "phosphor:heart".into()),
            ("size", 1.5.into()),
        ]
        .into_iter()
        .map(|(key, value): (&str, serde_json::Value)| (key.to_owned(), value))
        .collect::<Settings>(),
        previous: None,
        backend: Backend::Gvfs,
        directory_created: false,
    }
}

fn registry(criterion: &mut Criterion) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("registry-bench");
    let store = Store::new(&root);
    let Ok(writer) = store.begin() else {
        return;
    };
    for number in 0..150 {
        if writer.put(entry(number)).is_err() {
            return;
        }
    }
    criterion.bench_function("read_150", |b| b.iter(|| black_box(store.all())));
    criterion.bench_function("put_in_150", |b| {
        b.iter(|| black_box(writer.put(entry(75))))
    });
    drop(writer);
    let _ = std::fs::remove_dir_all(&root);
}

criterion_group! {
    name = benches;
    config = Criterion::default().warm_up_time(Duration::from_millis(500)).measurement_time(Duration::from_secs(3));
    targets = registry
}
criterion_main!(benches);
