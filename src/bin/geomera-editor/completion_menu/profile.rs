use super::*;
use std::hint::black_box;
use std::time::Instant;

const QUERIES: &[&str] = &[
    "line New = P000 -- P0",
    "arc Trial = P000 -- P001 around P0",
    "ellipse Trial = G",
    "        tangent L000 ",
    "        tangent L000 H000 at P0",
    "        H000.center = midpoint(P001, P0",
    "        on P001 L0",
    "        rigid",
    "            H0",
];

fn corpus(points: usize, padding: usize) -> String {
    let mut text = "sketch profile\n".to_owned();
    for number in 0..points {
        text.push_str(&format!("    point P{number:03}\n"));
    }
    for number in 0..points / 2 {
        text.push_str(&format!(
            "    line L{number:03} = P{number:03} -- P{:03}\n",
            number + 1
        ));
    }
    for number in 0..(points / 4).max(1) {
        text.push_str(&format!("    circle H{number:03}\n"));
    }
    text.push_str("    arc Cap = P000 -- P001 around P002\n    ellipse Guide = P002 axes P003 P004\n    spline Curve = controls P000, P001, P002, P003\n");
    for query in &QUERIES[..3] {
        text.push_str("    ");
        text.push_str(query);
        text.push('\n');
    }
    text.push_str("    constrain\n");
    for _ in 0..padding {
        text.push_str("        on P001 L000\n");
    }
    for query in &QUERIES[3..] {
        text.push_str(query);
        text.push('\n');
    }
    text
}

#[test]
#[ignore = "optimized-build timing probe"]
fn completion_workloads() {
    for (name, points, padding) in [("mixed", 24, 160), ("stress", 520, 185)] {
        let text = corpus(points, padding);
        let (source, _hover, mut completion) = crate::source_editor::document(&text);
        let rows: Vec<_> = QUERIES
            .iter()
            .filter(|query| query.trim() != "rigid")
            .map(|query| {
                let (row, line) = text
                    .lines()
                    .enumerate()
                    .find(|(_, line)| line.trim_start() == query.trim_start())
                    .unwrap();
                Pos::new(row, line.len())
            })
            .collect();
        let edited_row = rows[5];
        let mut query = |at| {
            source.set_selection(Selection::caret(at));
            black_box(Menu::new(&source, &mut completion, Trigger::Explicit))
                .map_or(0, |menu| menu.items.len())
        };

        for workload in ["unchanged", "typing", "declaration-edit"] {
            let mut timings = Vec::new();
            let mut returned = 0;
            for _ in 0..5 {
                let mut total = 0;
                let start = Instant::now();
                for iteration in 0..800 {
                    if workload == "typing" {
                        let start = Pos::new(edited_row.line, edited_row.col - 1);
                        let text = if iteration % 2 == 0 { "1" } else { "0" };
                        source
                            .edit(
                                None,
                                vec![Change::new(start, edited_row, text)],
                                Why::Edit(EditKind::Completion),
                                None,
                                "profile",
                            )
                            .unwrap();
                    } else if workload == "declaration-edit" {
                        let start = Pos::new(2, 10);
                        let end = Pos::new(2, 11);
                        let text = if iteration % 2 == 0 { "Q" } else { "P" };
                        source
                            .edit(
                                None,
                                vec![Change::new(start, end, text)],
                                Why::Edit(EditKind::Completion),
                                None,
                                "profile",
                            )
                            .unwrap();
                    }
                    total += if workload == "typing" {
                        query(edited_row)
                    } else {
                        query(rows[iteration % rows.len()])
                    };
                }
                timings.push(start.elapsed());
                returned = total;
            }
            timings.sort_unstable();
            println!(
                "{name} {workload}: {:.3} ms for 800 requests ({returned} suggestions)",
                timings[2].as_secs_f64() * 1000.0
            );
        }
    }
}
