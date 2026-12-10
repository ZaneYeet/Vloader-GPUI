// From Uiverse.io by mrhyddenn - https://uiverse.io/mrhyddenn/tricky-baboon-12
// MIT License, Copyright (c) mrhyddenn
//
// From Uiverse.io by vinodjangid07 - https://uiverse.io/vinodjangid07/smart-emu-83
// MIT License, Copyright (c) vinodjangid07 (Vinod Jangid)

use gpui_kit::{
    canvas, div, hsla, point, px, Bounds, BoxShadow, Div, FontWeight, Hsla,
    InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels, Point, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

fn trash_icon_canvas(size_px: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let s = size_px / 16.0;
            let pt = |dx: f32, dy: f32| Point::new(px(cx + dx * s), px(cy + dy * s));

            let mut pb = PathBuilder::stroke(px((1.5 * s).max(1.2)));
            // Lid handle & top bar
            pb.move_to(pt(-2.5, -5.5));
            pb.line_to(pt(-2.0, -7.0));
            pb.line_to(pt(2.0, -7.0));
            pb.line_to(pt(2.5, -5.5));
            pb.move_to(pt(-6.2, -5.0));
            pb.line_to(pt(6.2, -5.0));

            // Bin body
            pb.move_to(pt(-4.8, -3.2));
            pb.line_to(pt(-3.8, 6.8));
            pb.line_to(pt(3.8, 6.8));
            pb.line_to(pt(4.8, -3.2));
            pb.close();

            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(px(size_px))
    .h(px(size_px))
}

fn skewed_sweep_canvas(hover_t: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            let t = hover_t.clamp(0.0, 1.0);
            if t <= 0.005 {
                return;
            }
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w <= 1.0 || h <= 1.0 {
                return;
            }
            // Skew -15deg: tan(15deg) ~= 0.268
            let skew = h * 0.268;
            let sweep_w = (w + skew + 16.0) * t;
            let left_x = x0 - 8.0;
            let mut pb = PathBuilder::fill();
            pb.move_to(Point::new(px(left_x + skew), px(y0)));
            pb.line_to(Point::new(px(left_x + skew + sweep_w), px(y0)));
            pb.line_to(Point::new(px(left_x + sweep_w), px(y0 + h + 1.0)));
            pb.line_to(Point::new(px(left_x), px(y0 + h + 1.0)));
            pb.close();
            if let Ok(path) = pb.build() {
                // #ff4655
                let crimson = gpui_kit::Rgba {
                    r: 1.0,
                    g: 70.0 / 255.0,
                    b: 85.0 / 255.0,
                    a: 1.0,
                };
                window.paint_path(path, crimson);
            }
        },
    )
    .size_full()
    .absolute()
    .top_0()
    .left_0()
}

/// Rounded tactical sweep Download button ported from Uiverse.io (`mrhyddenn/tricky-baboon-12`).
/// `hover_t` smoothly animates the skewed `#ff4655` sweep from `0.0` (idle) to `1.0` (hover).
pub fn uiverse_download_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    hover_t: f32,
    compact: bool,
) -> gpui_kit::Stateful<Div> {
    let t = hover_t.clamp(0.0, 1.0);
    let label_upper = label.into().to_string().to_uppercase();
    let (frame_pad, pad_x, pad_y, font_px) = if compact {
        (3.5, 11.0, 5.0, 10.5)
    } else {
        (5.5, 20.0, 10.0, 13.5)
    };
    let dark_slate = gpui_kit::Rgba {
        r: 15.0 / 255.0,
        g: 25.0 / 255.0,
        b: 35.0 / 255.0,
        a: 1.0,
    };
    let bracket_border = gpui_kit::Rgba {
        r: 125.0 / 255.0,
        g: 128.0 / 255.0,
        b: 130.0 / 255.0,
        a: 1.0,
    };
    let dot_color = if t > 0.5 {
        hsla(0.0, 0.0, 1.0, 1.0)
    } else {
        hsla(0.0, 0.0, 1.0, 0.25)
    };

    div()
        .id(id)
        .relative()
        .p(px(frame_pad))
        .rounded(px(9999.0))
        .border_1()
        .border_color(bracket_border)
        .cursor_pointer()
        .active(|s| s.p(px(frame_pad + 1.5)))
        .child(
            div()
                .relative()
                .px(px(pad_x))
                .py(px(pad_y))
                .rounded(px(9999.0))
                .bg(dark_slate)
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .child(skewed_sweep_canvas(t))
                .child(
                    div()
                        .relative()
                        .text_size(px(font_px))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hsla(0.0, 0.0, 1.0, 1.0))
                        .child(label_upper),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(6.0))
                        .bottom(px(4.0))
                        .w(px(3.5))
                        .h(px(3.5))
                        .rounded(px(9999.0))
                        .bg(dot_color),
                ),
        )
}

/// Animated expanding Delete button ported from Uiverse.io (`vinodjangid07/smart-emu-83`).
/// `hover_t` smoothly animates from `0.0` (idle circle) to `1.0` (expanded red pill).
pub fn uiverse_delete_button(
    id: impl Into<gpui_kit::ElementId>,
    hover_t: f32,
    base_size: f32,
) -> gpui_kit::Stateful<Div> {
    let t = hover_t.clamp(0.0, 1.0);
    let scale = base_size / 50.0;
    let width = base_size + (base_size * 2.8 - base_size) * t;

    // Interpolate rgb(20, 20, 20) -> rgb(255, 69, 69)
    let r = (20.0 + (255.0 - 20.0) * t) / 255.0;
    let g = (20.0 + (69.0 - 20.0) * t) / 255.0;
    let b = (20.0 + (69.0 - 20.0) * t) / 255.0;
    let bg_color = gpui_kit::Rgba { r, g, b, a: 1.0 };

    let icon_size = (13.0 + 7.0 * t) * scale;
    let icon_y_offset = 24.0 * scale * t;

    let label_size = (2.0 + 13.0 * t) * scale;
    let label_top = -14.0 * scale + 18.0 * scale * t;

    div()
        .id(id)
        .w(px(width))
        .h(px(base_size))
        .rounded(px(9999.0))
        .bg(bg_color)
        .overflow_hidden()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .shadow(vec![BoxShadow {
            color: hsla(0.0, 0.0, 0.0, 0.164),
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(20.0),
            spread_radius: px(0.0),
            inset: false,
        }])
        .child(
            div()
                .absolute()
                .top(px(label_top))
                .opacity(t)
                .text_size(px(label_size.max(1.0)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hsla(0.0, 0.0, 1.0, 1.0))
                .child("Delete"),
        )
        .child(
            div()
                .mt(px(icon_y_offset))
                .flex()
                .items_center()
                .justify_center()
                .child(trash_icon_canvas(icon_size, hsla(0.0, 0.0, 1.0, 1.0))),
        )
}
