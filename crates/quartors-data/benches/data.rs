use std::hint::black_box;

use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};
use quartors_core::{ACTION_SIZE, Action, Outcome, Piece, Player, Position, State};
use quartors_data::{Dataset, DatasetWriter, TrainingSample};

const SAMPLE_COUNT: u64 = 256;

fn sample(index: u64) -> TrainingSample {
    let selected = Piece::try_from((index % 16) as u8).expect("selected piece");
    let state = State::initial(Player::P0)
        .apply(Action::give_only(selected))
        .expect("selected state");
    let mut visits = [0; ACTION_SIZE];
    let action = Action::place_and_give(
        Position::try_from((index % 16) as u8).expect("position"),
        Piece::try_from(((index + 1) % 16) as u8).expect("give piece"),
    );
    visits[action.index()] = index as u32 + 1;
    TrainingSample::new(state, visits, index, 1, Outcome::P0Win).expect("valid sample")
}

fn write_dataset(path: &std::path::Path, samples: &[TrainingSample]) {
    let mut writer =
        DatasetWriter::create(path, 64, serde_json::Value::Null).expect("create dataset");
    for sample in samples {
        writer.append(sample.clone()).expect("append sample");
    }
    writer.close().expect("close dataset");
}

fn data_benchmarks(criterion: &mut Criterion) {
    let samples: Vec<_> = (0..SAMPLE_COUNT).map(sample).collect();

    let mut writer = criterion.benchmark_group("dataset_write_v2");
    writer.throughput(Throughput::Elements(SAMPLE_COUNT));
    writer.sample_size(10);
    writer.bench_function("256_samples_4_shards", |bencher| {
        bencher.iter_batched(
            || tempfile::tempdir().expect("temporary directory"),
            |directory| write_dataset(&directory.path().join("dataset"), black_box(&samples)),
            BatchSize::LargeInput,
        );
    });
    writer.finish();

    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("dataset");
    write_dataset(&path, &samples);

    let mut reader = criterion.benchmark_group("dataset_read_v2");
    reader.throughput(Throughput::Elements(SAMPLE_COUNT));
    reader.bench_function("open_iter_256_samples", |bencher| {
        bencher.iter(|| {
            let dataset = Dataset::open(black_box(&path)).expect("open dataset");
            dataset
                .iter_batches(64)
                .expect("batch iterator")
                .map(|batch| batch.expect("batch").len())
                .sum::<usize>()
        });
    });
    reader.bench_function("deep_validate_256_samples", |bencher| {
        let dataset = Dataset::open(&path).expect("open dataset");
        bencher.iter(|| dataset.validate(black_box(true)).expect("deep validation"));
    });
    reader.finish();
}

criterion_group!(benches, data_benchmarks);
criterion_main!(benches);
