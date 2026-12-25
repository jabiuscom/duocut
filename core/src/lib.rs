//! 맥과 윈도우가 함께 쓰는 편집 계산. 영상이나 화면에는 손대지 않는다.
//! 저장 형식은 맥 엔진(engine/mac의 Model.swift)이 읽는 형식과 같아야 한다. 한쪽을 고치면 다른 쪽도 고친다.
pub mod analysis;
pub mod captions;
pub mod history;
pub mod model;
pub mod rank;
pub mod sound;
pub mod transcript;
pub mod voice;

pub use history::History;
pub use model::*;
pub use rank::{Rank, Ranked};
