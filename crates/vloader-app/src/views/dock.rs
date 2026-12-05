use std::time::Instant;

use gpui_kit::{
    canvas, div, hsla, px, Bounds, Context, InteractiveElement, IntoElement, ParentElement,
    PathBuilder, Pixels, Point, StatefulInteractiveElement, Styled, Window,
};
use vloader_core::types::{DownloadState, NavPosition};
use vloader_glass::{
    conic_progress_ring_canvas, glass_capsule, render_image_canvas, specular_rim_canvas,
    text_muted, text_primary, text_secondary,
};

use crate::state::{AppPage, VloaderApp};

pub fn render_dock(app: &VloaderApp, cx: &mut Context<VloaderApp>) -> impl IntoElement {
    let pos = app.settings.nav_position;
    let is_vert = pos.is_vertical();
    let active_count = app.active_download_count();
    let first_active = app.jobs.iter().find(|j| {
        matches!(
            j.state,
            DownloadState::Queued | DownloadState::Downloading | DownloadState::PostProcessing
        )
    });

    let pages = [
        AppPage::Search,
        AppPage::Downloads,
        AppPage::Library,
        AppPage::Settings,
    ];

    let halo_pos = app.dock_halo_spring.value;

    let mut dock_pill = glass_capsule(9999.0)
        .relative()
        .p(px(6.0))
        .flex()
        .gap(px(4.0))
        .shadow_lg();

    if is_vert {
        dock_pill = dock_pill.flex_col().w(px(58.0));
    } else {
        dock_pill = dock_pill.flex_row().h(px(56.0)).items_center();
    }

    // Liquid morphing active halo
    let halo = div()
        .absolute()
        .rounded(px(9999.0))
        .bg(hsla(0.0, 0.0, 1.0, 0.14))
        .border_1()
        .border_color(hsla(0.0, 0.0, 1.0, 0.28));

    let halo = if is_vert {
        halo.left(px(6.0))
            .w(px(46.0))
            .h(px(44.0))
            .top(px(6.0 + halo_pos * 48.0))
    } else {
        halo.top(px(6.0))
            .h(px(44.0))
            .w(px(46.0))
            .left(px(6.0 + halo_pos * 50.0))
    };

    dock_pill = dock_pill
        .child(halo)
        .child(specular_rim_canvas(28.0, app.time_sec * 0.25));

    // Compute 0.3s hover label reveal
    let hover_alpha = match (app.dock_hovered_tab, app.dock_hover_started) {
        (Some(_), Some(start)) => {
            let elapsed = start.elapsed().as_secs_f32();
            if elapsed >= 0.30 {
                ((elapsed - 0.30) / 0.14).clamp(0.0, 1.0)
            } else {
                0.0
            }
        }
        _ => 0.0,
    };

    for page in pages {
        let is_active = app.active_page == page;
        let is_hovered = app.dock_hovered_tab == Some(page);
        let label = page.label();
        let badge = if page == AppPage::Downloads && active_count > 0 {
            Some(format!("{active_count}"))
        } else {
            None
        };

        let mut btn = div()
            .id(("dock-tab", page.index()))
            .relative()
            .w(px(46.0))
            .h(px(44.0))
            .cursor_pointer()
            .rounded(px(9999.0))
            .flex()
            .items_center()
            .justify_center()
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    if this.dock_hovered_tab != Some(page) {
                        this.dock_hovered_tab = Some(page);
                        this.dock_hover_started = Some(Instant::now());
                    }
                } else if this.dock_hovered_tab == Some(page) {
                    this.dock_hovered_tab = None;
                    this.dock_hover_started = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.switch_page(page);
                cx.notify();
            }))
            .child(dock_icon_canvas(page, is_active));

        if let Some(cnt) = badge {
            btn = btn.child(
                div()
                    .absolute()
                    .top(px(5.0))
                    .right(px(5.0))
                    .min_w(px(14.0))
                    .h(px(14.0))
                    .px(px(3.0))
                    .rounded(px(9999.0))
                    .bg(hsla(0.0, 0.0, 1.0, 0.92))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(hsla(0.0, 0.0, 0.0, 1.0))
                    .text_size(px(8.0))
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .child(cnt),
            );
        }

        // Floating label revealed on hover after 0.3s
        if is_hovered && hover_alpha > 0.01 {
            let mut tip = glass_capsule(9999.0)
                .absolute()
                .px(px(10.0))
                .py(px(5.0))
                .opacity(hover_alpha)
                .child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(text_primary())
                        .child(label),
                );
            tip = match pos {
                NavPosition::Left => tip.left(px(56.0)),
                NavPosition::Right => tip.right(px(56.0)),
                NavPosition::Top => tip.top(px(54.0)),
                NavPosition::Bottom => tip.bottom(px(54.0)),
            };
            btn = btn.child(tip);
        }

        dock_pill = dock_pill.child(btn);
    }

    // Active Download Mini-Ring (vertical) or Mini-Pill (horizontal)
    let mini_widget = first_active.map(|job| {
        let pct = job.display_percent.value.round() as u32;
        if is_vert {
            glass_capsule(9999.0)
                .id("mini-ring")
                .w(px(54.0))
                .h(px(54.0))
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.switch_page(AppPage::Downloads);
                    cx.notify();
                }))
                .child(conic_progress_ring_canvas(job.display_percent.value, app.time_sec))
                .child(
                    div()
                        .absolute()
                        .text_size(px(10.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(text_primary())
                        .child(format!("{pct}%")),
                )
        } else {
            let thumb = app.thumbs.get(&job.thumbnail_url).cloned();
            glass_capsule(9999.0)
                .id("mini-pill")
                .h(px(46.0))
                .px(px(12.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.switch_page(AppPage::Downloads);
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(30.0))
                        .h(px(30.0))
                        .rounded(px(15.0))
                        .overflow_hidden()
                        .child(render_image_canvas(thumb, 15.0, false)),
                )
                .child(
                    div()
                        .max_w(px(180.0))
                        .text_size(px(11.0))
                        .text_color(text_primary())
                        .truncate()
                        .child(job.title.clone()),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(text_secondary())
                        .child(format!("{pct}%")),
                )
        }
    });

    let mut container = div().absolute().flex().items_center().justify_center().gap(px(12.0));
    match pos {
        NavPosition::Left => {
            container = container.left(px(18.0)).top_0().bottom_0().flex_col();
        }
        NavPosition::Right => {
            container = container.right(px(18.0)).top_0().bottom_0().flex_col();
        }
        NavPosition::Top => {
            container = container.top(px(18.0)).left_0().right_0().flex_col();
        }
        NavPosition::Bottom => {
            container = container.bottom(px(18.0)).left_0().right_0().flex_col_reverse();
        }
    }

    container = container.child(dock_pill);
    if let Some(mw) = mini_widget {
        container = container.child(mw);
    }
    container
}

fn dock_icon_canvas(page: AppPage, active: bool) -> impl IntoElement {
    let color = if active { text_primary() } else { text_muted() };
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let pt = |dx: f32, dy: f32| Point::new(px(cx + dx), px(cy + dy));

            let mut pb = PathBuilder::stroke(px(1.65));
            match page {
                AppPage::Search => {
                    // Magnifying glass circle + handle
                    let r = 5.5;
                    for i in 0..=20 {
                        let a = (i as f32 / 20.0) * std::f32::consts::TAU;
                        let p = pt(-1.5 + a.cos() * r, -1.5 + a.sin() * r);
                        if i == 0 {
                            pb.move_to(p);
                        } else {
                            pb.line_to(p);
                        }
                    }
                    pb.move_to(pt(2.6, 2.6));
                    pb.line_to(pt(7.2, 7.2));
                }
                AppPage::Downloads => {
                    // Down arrow + tray base
                    pb.move_to(pt(0.0, -7.0));
                    pb.line_to(pt(0.0, 4.0));
                    pb.move_to(pt(-4.5, -0.5));
                    pb.line_to(pt(0.0, 4.2));
                    pb.line_to(pt(4.5, -0.5));
                    pb.move_to(pt(-6.5, 7.0));
                    pb.line_to(pt(6.5, 7.0));
                }
                AppPage::Library => {
                    // 2x2 grid squares
                    for (ox, oy) in [(-5.5, -5.5), (1.5, -5.5), (-5.5, 1.5), (1.5, 1.5)] {
                        pb.move_to(pt(ox, oy));
                        pb.line_to(pt(ox + 4.5, oy));
                        pb.line_to(pt(ox + 4.5, oy + 4.5));
                        pb.line_to(pt(ox, oy + 4.5));
                        pb.close();
                    }
                }
                AppPage::Settings => {
                    // 3 minimal horizontal sliders
                    for (y, knob_x) in [(-5.0, -2.5), (0.0, 3.0), (5.0, -1.0)] {
                        pb.move_to(pt(-7.0, y));
                        pb.line_to(pt(7.0, y));
                        pb.move_to(pt(knob_x, y - 2.0));
                        pb.line_to(pt(knob_x, y + 2.0));
                    }
                }
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(px(22.0))
    .h(px(22.0))
}
