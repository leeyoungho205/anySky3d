//! 타일 내용 훑어보기: cargo run --example inspect_tile -- 파일.pbf
use engine_core::mvt;
use std::collections::BTreeMap;
fn main() {
    let path = std::env::args().nth(1).expect("타일 파일 경로");
    let bytes = std::fs::read(path).unwrap();
    let names = ["building", "landcover", "landuse", "park", "water", "waterway", "transportation", "poi", "place"];
    for l in mvt::decode(&bytes, &names).unwrap() {
        let mut classes = BTreeMap::new();
        for f in &l.features {
            let c = format!("{:?} {} {}", f.kind, l.str(f, "class").unwrap_or("-"), l.str(f, "subclass").unwrap_or(""));
            *classes.entry(c).or_insert(0) += 1;
        }
        println!("{} ({}개, extent {})", l.name, l.features.len(), l.extent);
        if l.name == "building" {
            let h: Vec<f64> = l.features.iter().filter_map(|f| l.num(f, "render_height")).collect();
            let known = h.iter().filter(|&&v| v != 5.0).count();
            let hide = l.features.iter().filter(|f| l.truthy(f, "hide_3d")).count();
            println!("  높이 있음 {known}/{}, 최고 {:?}, hide_3d {hide}", h.len(), h.iter().copied().fold(0.0, f64::max));
        } else if l.name != "poi" {
            println!("  {classes:?}");
        } else {
            let r: Vec<_> = classes.iter().filter(|c| c.0.contains("railway") || c.0.contains("school")).collect();
            println!("  {r:?}");
        }
    }
}
