pub mod auto_zoom;
pub mod dead_air;
pub mod evaluator;
pub mod one_euro;
pub mod spline;
pub mod spring;

#[cfg(test)]
mod tests;

pub use auto_zoom::{apply_deadzone, apply_deadzone_in_rect, plan_auto_zoom};
pub use dead_air::{
    detect_dead_air_segments, suggest_dead_air_trim, TimeMapSpan, TimelineTimeMap,
};
pub use evaluator::MotionEvaluator;
pub use one_euro::{OneEuroFilter1D, OneEuroFilter2D};
pub use spline::{CatmullRomSpline2D, SplineEval, SplinePoint};
pub use spring::{
    clamp_camera_center, clamp_camera_center_for_aspect, CameraSnapshot, CameraSpring, Spring1D,
    WindowRect,
};
