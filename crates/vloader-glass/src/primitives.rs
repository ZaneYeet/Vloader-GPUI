use std::sync::Arc;

use gpui_kit::{
    canvas, div, hsla, linear_gradient, px, Bounds, Corners, Div, Hsla, InteractiveElement,
    IntoElement, PathBuilder, Pixels, Point, RenderImage, Styled, Window,
};

use crate::motion::StrokePath;

pub fn amoled_void() -> gpui_kit::Hsla {
    hsla(0.0, 0.0, 0.0, 1.0)
}

pub fn text_primary() -> gpui_kit::Hsla {
    hsla(0.0, 0.0, 1.0, 1.0)
}

pub fn text_secondary() -> gpui_kit::Hsla {
    hsla(0.0, 0.0, 0.63, 1.0)
}

pub fn text_muted() -> gpui_kit::Hsla {
    hsla(0.0, 0.0, 0.48, 1.0)
}

pub fn glass_capsule(radius_px: f32) -> Div {
    div()
        .rounded(px(radius_px))
        .bg(hsla(0.0, 0.0, 0.055, 0.72))
        .border_1()
        .border_color(hsla(0.0, 0.0, 1.0, 0.14))
}

pub fn glass_sheet(radius_px: f32) -> Div {
    div()
        .rounded(px(radius_px))
        .bg(hsla(0.0, 0.0, 0.07, 0.84))
        .border_1()
        .border_color(hsla(0.0, 0.0, 1.0, 0.16))
}

pub fn glass_card_shell() -> Div {
    div()
        .rounded(px(22.0))
        .bg(linear_gradient(
            155.0,
            gpui_kit::linear_color_stop(hsla(0.0, 0.0, 0.11, 0.88), 0.0),
            gpui_kit::linear_color_stop(hsla(0.0, 0.0, 0.05, 0.86), 1.0),
        ))
        .border_1()
        .border_color(hsla(0.0, 0.0, 1.0, 0.14))
}

pub fn circular_glass_button(size_px: f32) -> Div {
    div()
        .w(px(size_px))
        .h(px(size_px))
        .rounded(px(size_px * 0.5))
        .flex()
        .items_center()
        .justify_center()
        .bg(hsla(0.0, 0.0, 0.12, 0.78))
        .border_1()
        .border_color(hsla(0.0, 0.0, 1.0, 0.2))
        .cursor_pointer()
        .hover(|s| {
            s.bg(hsla(0.0, 0.0, 0.22, 0.88))
                .border_color(hsla(0.0, 0.0, 1.0, 0.42))
        })
}

pub fn render_image_canvas(
    image: Option<Arc<RenderImage>>,
    corner_radius: f32,
    grayscale: bool,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            if let Some(img) = &image {
                let _ = window.paint_image(
                    bounds,
                    bounds,
                    Corners::all(px(corner_radius)),
                    img.clone(),
                    0,
                    grayscale,
                );
            }
        },
    )
    .size_full()
}

pub fn specular_rim_canvas(corner_radius: f32, sweep_phase: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w <= 4.0 || h <= 4.0 {
                return;
            }
            let r = corner_radius.min(w * 0.5).min(h * 0.5);
            let mut pb = PathBuilder::stroke(px(1.0));
            pb.move_to(Point::new(px(x0 + r), px(y0 + 0.5)));
            pb.line_to(Point::new(px(x0 + w - r), px(y0 + 0.5)));
            if let Ok(path) = pb.build() {
                let alpha = 0.22 + 0.18 * (sweep_phase * std::f32::consts::TAU).sin().abs();
                window.paint_path(path, hsla(0.0, 0.0, 1.0, alpha));
            }
        },
    )
    .size_full()
    .absolute()
    .top_0()
    .left_0()
}

pub fn conic_progress_ring_canvas(percent: f32, phase: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let radius =
                (f32::from(bounds.size.width).min(f32::from(bounds.size.height)) * 0.5) - 2.0;
            if radius <= 2.0 {
                return;
            }

            let mut track = PathBuilder::stroke(px(2.0));
            let steps = 36;
            for i in 0..=steps {
                let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
                let pt = Point::new(px(cx + a.cos() * radius), px(cy + a.sin() * radius));
                if i == 0 {
                    track.move_to(pt);
                } else {
                    track.line_to(pt);
                }
            }
            if let Ok(p) = track.build() {
                window.paint_path(p, hsla(0.0, 0.0, 1.0, 0.14));
            }

            let frac = (percent / 100.0).clamp(0.02, 1.0);
            let arc_steps = ((steps as f32 * frac).ceil() as usize).max(2);
            let start_angle = -std::f32::consts::FRAC_PI_2 + phase * 0.6;
            let mut arc = PathBuilder::stroke(px(2.2));
            for i in 0..=arc_steps {
                let t = i as f32 / arc_steps as f32;
                let a = start_angle + t * frac * std::f32::consts::TAU;
                let pt = Point::new(px(cx + a.cos() * radius), px(cy + a.sin() * radius));
                if i == 0 {
                    arc.move_to(pt);
                } else {
                    arc.line_to(pt);
                }
            }
            if let Ok(p) = arc.build() {
                window.paint_path(p, hsla(0.0, 0.0, 1.0, 0.92));
            }
        },
    )
    .size_full()
}

pub fn stroke_path_canvas(
    stroke_path: StrokePath,
    progress: f32,
    scale: f32,
    stroke_width: f32,
    tip_glow: bool,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            let (maybe_path, maybe_tip) =
                stroke_path.build_progressive(progress, bounds.origin, scale, stroke_width);
            if let Some(path) = maybe_path {
                window.paint_path(path, hsla(0.0, 0.0, 1.0, 0.96));
            }
            if tip_glow {
                if let Some(tip) = maybe_tip {
                    if progress > 0.01 && progress < 0.995 {
                        let r_outer = px(5.5);
                        let b_outer = Bounds::new(
                            Point::new(tip.x - r_outer, tip.y - r_outer),
                            gpui_kit::size(r_outer * 2.0, r_outer * 2.0),
                        );
                        window.paint_quad(gpui_kit::fill(b_outer, hsla(0.0, 0.0, 1.0, 0.25)));
                        let r_inner = px(2.2);
                        let b_inner = Bounds::new(
                            Point::new(tip.x - r_inner, tip.y - r_inner),
                            gpui_kit::size(r_inner * 2.0, r_inner * 2.0),
                        );
                        window.paint_quad(gpui_kit::fill(b_inner, hsla(0.0, 0.0, 1.0, 0.98)));
                    }
                }
            }
        },
    )
    .size_full()
}

#[derive(Debug, Clone, Copy)]
pub enum VectorIcon {
    Download,
    Image,
    Close,
    Play,
    Pause,
    Folder,
    Log,
    ArrowRight,
    Search,
}

pub fn vector_icon_canvas(icon: VectorIcon, size_px: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let s = (size_px / 16.0).clamp(0.6, 1.5);
            let pt = |dx: f32, dy: f32| Point::new(px(cx + dx * s), px(cy + dy * s));

            let mut pb = PathBuilder::stroke(px(1.6));
            match icon {
                VectorIcon::Download => {
                    pb.move_to(pt(0.0, -5.5));
                    pb.line_to(pt(0.0, 3.0));
                    pb.move_to(pt(-3.8, -0.8));
                    pb.line_to(pt(0.0, 3.2));
                    pb.line_to(pt(3.8, -0.8));
                    pb.move_to(pt(-5.2, 5.5));
                    pb.line_to(pt(5.2, 5.5));
                }
                VectorIcon::Image => {
                    pb.move_to(pt(-5.5, -4.5));
                    pb.line_to(pt(5.5, -4.5));
                    pb.line_to(pt(5.5, 4.5));
                    pb.line_to(pt(-5.5, 4.5));
                    pb.close();
                    pb.move_to(pt(-4.5, 3.2));
                    pb.line_to(pt(-1.0, -0.5));
                    pb.line_to(pt(1.8, 2.0));
                    pb.line_to(pt(3.5, 0.2));
                    pb.line_to(pt(4.8, 3.2));
                }
                VectorIcon::Close => {
                    pb.move_to(pt(-4.2, -4.2));
                    pb.line_to(pt(4.2, 4.2));
                    pb.move_to(pt(4.2, -4.2));
                    pb.line_to(pt(-4.2, 4.2));
                }
                VectorIcon::Play => {
                    pb.move_to(pt(-3.0, -4.5));
                    pb.line_to(pt(4.5, 0.0));
                    pb.line_to(pt(-3.0, 4.5));
                    pb.close();
                }
                VectorIcon::Pause => {
                    pb.move_to(pt(-2.8, -4.5));
                    pb.line_to(pt(-2.8, 4.5));
                    pb.move_to(pt(2.8, -4.5));
                    pb.line_to(pt(2.8, 4.5));
                }
                VectorIcon::Folder => {
                    pb.move_to(pt(-5.5, -4.0));
                    pb.line_to(pt(-1.2, -4.0));
                    pb.line_to(pt(0.2, -2.5));
                    pb.line_to(pt(5.5, -2.5));
                    pb.line_to(pt(5.5, 4.5));
                    pb.line_to(pt(-5.5, 4.5));
                    pb.close();
                }
                VectorIcon::Log => {
                    for y in [-3.5, 0.0, 3.5] {
                        pb.move_to(pt(-4.8, y));
                        pb.line_to(pt(4.8, y));
                    }
                }
                VectorIcon::ArrowRight => {
                    pb.move_to(pt(-5.0, 0.0));
                    pb.line_to(pt(4.8, 0.0));
                    pb.move_to(pt(1.0, -3.8));
                    pb.line_to(pt(5.0, 0.0));
                    pb.line_to(pt(1.0, 3.8));
                }
                VectorIcon::Search => {
                    let r = 4.2;
                    for i in 0..=16 {
                        let a = (i as f32 / 16.0) * std::f32::consts::TAU;
                        let p = pt(-1.2 + a.cos() * r, -1.2 + a.sin() * r);
                        if i == 0 {
                            pb.move_to(p);
                        } else {
                            pb.line_to(p);
                        }
                    }
                    pb.move_to(pt(2.0, 2.0));
                    pb.line_to(pt(5.6, 5.6));
                }
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(px(size_px))
    .h(px(size_px))
}

pub fn hover_glow_canvas(
    mouse_pos: Option<Point<Pixels>>,
    _corner_radius: f32,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            let Some(mp) = mouse_pos else {
                return;
            };
            let mx = f32::from(mp.x);
            let my = f32::from(mp.y);
            let bx = f32::from(bounds.origin.x);
            let by = f32::from(bounds.origin.y);
            let bw = f32::from(bounds.size.width);
            let bh = f32::from(bounds.size.height);
            if mx < bx || mx > bx + bw || my < by || my > by + bh {
                return;
            }
            window.with_content_mask(Some(gpui_kit::ContentMask { bounds }), |window| {
                // Concentric GPU SDF radial spotlight (zero texture-atlas bleeding / thin lines)
                let layers: &[(f32, f32)] = &[
                    (155.0, 0.012),
                    (132.0, 0.014),
                    (112.0, 0.016),
                    (94.0, 0.018),
                    (78.0, 0.020),
                    (64.0, 0.022),
                    (52.0, 0.024),
                    (40.0, 0.026),
                    (30.0, 0.026),
                    (20.0, 0.024),
                ];
                for &(r, alpha) in layers {
                    let b = Bounds::new(
                        Point::new(px(mx - r), px(my - r)),
                        gpui_kit::size(px(r * 2.0), px(r * 2.0)),
                    );
                    window.paint_quad(
                        gpui_kit::fill(b, hsla(0.0, 0.0, 1.0, alpha))
                            .corner_radii(Corners::all(px(r))),
                    );
                }
            });
        },
    )
    .size_full()
    .absolute()
    .top_0()
    .left_0()
}
