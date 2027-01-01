//! 태양 위치 표 출력 (다른 천문 라이브러리와 견줘 볼 때 쓴다)
use engine_core::sun::{position, Date};
fn main() {
    for month in 1..=12 {
        for minute in (480..=960).step_by(120) {
            let p = position(37.5665, 126.9780, Date { year: 2026, month, day: 15 }, minute as f64);
            println!("{month} {minute} {:.4} {:.4}", p.azimuth, p.elevation);
        }
    }
}
