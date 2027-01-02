use geomera::{CompletionIndex, CompletionQuery, parse, parse_with_source_map};
use std::{fs, hint::black_box, time::Instant};

fn measure(label: &str, rounds: usize, mut run: impl FnMut()) {
    let mut samples = [0; 9];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..rounds {
            run();
        }
        *sample = start.elapsed().as_nanos() / rounds as u128;
    }
    samples.sort();
    println!(
        "{label}: {} ns per gallery pass ({}–{})",
        samples[4], samples[0], samples[8]
    );
}

fn source_maps(paths: &[std::path::PathBuf]) {
    for path in paths {
        let source = fs::read_to_string(path).unwrap();
        let (_, map) = parse_with_source_map(&source).unwrap();
        println!(
            "{} {:?}",
            path.file_name().unwrap().display(),
            map.constraint_insertion()
        );
        for constraint in map.constraints() {
            println!("{constraint:?}");
        }
        for (row, line) in source.lines().enumerate() {
            let references: Vec<_> = line
                .char_indices()
                .filter_map(|(byte, _)| map.entity_at(row, byte).map(|entity| (byte, entity)))
                .collect();
            if !references.is_empty() {
                println!("{row}: {references:?}");
            }
            let start = line.len() - line.trim_start().len();
            for dimension in map.dimensions_at(row, start..line.len()) {
                println!("{dimension:?}");
            }
        }
        for index in 0.. {
            if map
                .declaration(geomera::SourceEntity::Point(index))
                .is_none()
            {
                break;
            }
            if let Some(position) = map.point_position(index) {
                println!(
                    "point {index}: {position:?}, {:?}",
                    map.soft_origin_target(index)
                );
            }
        }
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let input = args.next().expect("path to an example corpus");
    let mut paths: Vec<_> = fs::read_dir(input)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "geom"))
        .collect();
    paths.sort();
    if args.next().is_some_and(|flag| flag == "--source-maps") {
        source_maps(&paths);
        return;
    }
    let source: Vec<_> = paths
        .iter()
        .map(|p| fs::read_to_string(p).unwrap())
        .collect();
    let indexes: Vec<_> = source
        .iter()
        .map(|text| CompletionIndex::from_source(text))
        .collect();
    let rows: Vec<_> = source
        .iter()
        .map(|text| {
            text.lines()
                .enumerate()
                .filter(|(_, line)| line.contains(" = ") || line.contains(" at "))
                .collect::<Vec<_>>()
        })
        .collect();
    measure("parse", 1200, || {
        for text in &source {
            black_box(parse(black_box(text)).unwrap());
        }
    });
    measure("parse with source map", 1000, || {
        for text in &source {
            black_box(parse_with_source_map(black_box(text)).unwrap());
        }
    });
    measure("completion", 1200, || {
        for (index, rows) in indexes.iter().zip(&rows) {
            for &(row, line) in rows {
                let at = line.find(" = ").or_else(|| line.find(" at ")).unwrap();
                let byte = at + if line[at..].starts_with(" = ") { 3 } else { 4 };
                black_box(
                    CompletionQuery::at(black_box(line), byte)
                        .and_then(|query| query.complete(index, row)),
                );
            }
        }
    });
}
