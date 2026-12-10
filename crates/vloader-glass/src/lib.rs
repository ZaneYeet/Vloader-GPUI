#![deny(warnings)]

pub mod gpu;
pub mod motion;
pub mod primitives;
pub mod uiverse_buttons;

pub use gpu::{bgra_to_render_image, rgba_to_bgra, WgpuGlassEngine};
pub use motion::{
    ease_in_out_cubic, ease_out_cubic, CubicBezierSegment, Spring, Spring2D, Spring3D,
    SpringConfig, StrokePath,
};
pub use primitives::{
    amoled_void, circular_glass_button, conic_progress_ring_canvas, glass_capsule,
    glass_card_shell, glass_sheet, hover_glow_canvas, render_image_canvas, specular_rim_canvas,
    stroke_path_canvas, text_muted, text_primary, text_secondary, vector_icon_canvas, VectorIcon,
};
pub use uiverse_buttons::{uiverse_delete_button, uiverse_download_button};

pub fn glass_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
