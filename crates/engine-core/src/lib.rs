//! anySky3d 핵심 엔진.
//!
//! 브라우저에 의존하지 않는 순수 Rust 코드라서 `cargo test`로 바로 검증할 수 있다.
//! 좌표계: 원점 = 영역 중심, x = 동쪽(m), y = 위(m, 해발), z = 남쪽(m).

pub mod atmosphere;
pub mod camera;
pub mod chunk;
pub mod far;
pub mod geo;
pub mod glb;
pub mod mesh;
pub mod mvt;
pub mod raycast;
pub mod scene;
pub mod shade;
pub mod sky;
pub mod sun;
pub mod terrain;

/// 한 층의 높이(m). 층수를 어림하거나 층별 일조를 계산할 때 쓴다.
pub const FLOOR_HEIGHT: f64 = 3.3;
