//! 그래픽 카드나 운영체제 기능 없이 CPU로 영상을 합치는 길.
//! 윈도우 엔진이 이 위에 올라간다. 맥에서도 그대로 돌려 볼 수 있어서 여기서 시험한다.
#[cfg(any(windows, test))]
pub mod boxes;
pub mod image;
pub mod text;
pub mod media;
pub mod plan;
#[cfg(test)]
pub mod fake;
#[cfg(test)]
pub mod round;
pub mod paint;
pub mod mix;
pub mod pick;
pub mod run;
pub mod small;
pub mod stage;
#[cfg(not(windows))]
pub mod ff;
