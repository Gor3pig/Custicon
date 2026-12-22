use std::hint::black_box;
use std::path::Path;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use custicon::iconsets::{EMOJI, IconSets, Rank};
use custicon::suggestions::{DEFAULT_COUNT, suggest};
use custicon::textglyph::text_to_svg;

fn catalog(criterion: &mut Criterion) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/custicon");
    criterion.bench_function("load_sets", |b| {
        b.iter(|| {
            let sets = IconSets::new(&root, None);
            black_box(sets.iter().map(|set| set.all_names().len()).sum::<usize>())
        });
    });
    let sets = IconSets::new(&root, None);
    criterion.bench_function("search_emoji", |b| {
        b.iter(|| black_box(sets.search(EMOJI, "photo", 200, Rank::Tag)));
    });
    criterion.bench_function("suggest", |b| {
        b.iter(|| black_box(suggest("Photos de vacances", &sets, DEFAULT_COUNT)));
    });
    criterion.bench_function("letters", |b| b.iter(|| black_box(text_to_svg("Été"))));
}

criterion_group! {
    name = benches;
    config = Criterion::default().warm_up_time(Duration::from_millis(500)).measurement_time(Duration::from_secs(2));
    targets = catalog
}
criterion_main!(benches);
