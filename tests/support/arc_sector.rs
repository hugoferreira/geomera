const SECTOR: &str = include_str!("../fixtures/arc_sector.geom");

pub fn source(sweep: i32, (x, y): (i32, i32)) -> String {
    format!("{SECTOR}        Rim.sweep = {sweep}\n        Hole = ({x}, {y}) radius 1\n")
}
