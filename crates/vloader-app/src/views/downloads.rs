use gpui_kit::{
    div, hsla, prelude::FluentBuilder, px, ClipboardItem, Context, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement, Styled,
};
use vloader_core::types::{format_bytes, format_duration, DownloadState};
use vloader_glass::{
    circular_glass_button, conic_progress_ring_canvas, glass_capsule, glass_card_shell,
    glass_sheet, hover_glow_canvas, render_image_canvas, text_muted, text_primary,
    text_secondary, vector_icon_canvas, VectorIcon,
};

use crate::state::VloaderApp;

pub fn render_downloads(app: &VloaderApp, cx: &mut Context<VloaderApp>) -> impl IntoElement {
    let mut root = div()
        .id("downloads-scroll")
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&app.downloads_scroll_handle)
        .flex()
        .flex_col()
        .items_center()
        .px(px(32.0))
        .py(px(36.0))
        .gap(px(20.0));

    // Global network speed and max ETA across active downloads
    let global_speed: f64 = app
        .jobs
        .iter()
        .filter(|j| j.state == DownloadState::Downloading)
        .map(|j| j.speed_bps)
        .sum();
    let global_eta: Option<u64> = app
        .jobs
        .iter()
        .filter(|j| j.state == DownloadState::Downloading)
        .filter_map(|j| j.eta_sec)
        .max();

    let speed_str = if global_speed > 0.0 {
        format!("{}/s", format_bytes(global_speed as u64))
    } else {
        "0 B/s".to_string()
    };
    let eta_str = global_eta
        .map(format_duration)
        .unwrap_or_else(|| "—".to_string());

    root = root.child(
        div()
            .w_full()
            .max_w(px(960.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(36.0))
                            .italic()
                            .font_family("Georgia")
                            .text_color(text_primary())
                            .child("Downloads"),
                    )
                    .when(!app.cancelled_jobs.is_empty(), |el| {
                        el.child(
                            glass_capsule(9999.0)
                                .id("cancelled-pill-toggle")
                                .px(px(14.0))
                                .py(px(6.0))
                                .cursor_pointer()
                                .bg(if app.show_cancelled {
                                    hsla(0.0, 0.0, 1.0, 0.18)
                                } else {
                                    hsla(0.0, 0.0, 0.06, 0.72)
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_cancelled = !this.show_cancelled;
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(text_primary())
                                        .child(format!(
                                            "Cancelled ({})",
                                            app.cancelled_jobs.len()
                                        )),
                                ),
                        )
                    }),
            )
            .child(
                glass_capsule(9999.0)
                    .px(px(14.0))
                    .py(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_family("Consolas")
                            .text_color(text_primary())
                            .child(speed_str),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_family("Consolas")
                            .text_color(text_secondary())
                            .child(format!("ETA {eta_str}")),
                    ),
            ),
    );

    // Cancelled drawer when expanded
    if app.show_cancelled && !app.cancelled_jobs.is_empty() {
        let mut c_box = glass_card_shell()
            .w_full()
            .max_w(px(960.0))
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(text_muted())
                    .child("CANCELLED DOWNLOADS"),
            );

        for (cidx, cj) in app.cancelled_jobs.iter().enumerate() {
            let thumb = app.thumbs.get(&cj.thumbnail_url).cloned();
            let url_inspect = cj.url.clone();
            let id_retry = cj.id.clone();
            let id_rem = cj.id.clone();

            c_box = c_box.child(
                glass_capsule(14.0)
                    .px(px(12.0))
                    .py(px(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .flex_1()
                            .child(
                                div()
                                    .w(px(56.0))
                                    .h(px(32.0))
                                    .rounded(px(8.0))
                                    .overflow_hidden()
                                    .child(render_image_canvas(thumb, 8.0, true)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(text_primary())
                                    .max_w(px(520.0))
                                    .truncate()
                                    .child(cj.title.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon_action_btn(
                                ("c-inspect", cidx),
                                "Inspect",
                                VectorIcon::Search,
                                app.hovered_btn_tip.as_deref() == Some(&format!("c-inspect-{cidx}")),
                                format!("c-inspect-{cidx}"),
                                cx,
                                move |this, _, _, cx| {
                                    this.inspect_url(url_inspect.clone());
                                    cx.notify();
                                },
                            ))
                            .child(icon_action_btn(
                                ("c-retry", cidx),
                                "Retry",
                                VectorIcon::Download,
                                app.hovered_btn_tip.as_deref() == Some(&format!("c-retry-{cidx}")),
                                format!("c-retry-{cidx}"),
                                cx,
                                move |this, _, _, cx| {
                                    this.retry_cancelled(&id_retry);
                                    cx.notify();
                                },
                            ))
                            .child(icon_action_btn(
                                ("c-remove", cidx),
                                "Remove",
                                VectorIcon::Close,
                                app.hovered_btn_tip.as_deref() == Some(&format!("c-remove-{cidx}")),
                                format!("c-remove-{cidx}"),
                                cx,
                                move |this, _, _, cx| {
                                    this.remove_cancelled(&id_rem);
                                    cx.notify();
                                },
                            )),
                    ),
            );
        }
        root = root.child(c_box);
    }

    if app.jobs.is_empty() {
        root = root.child(
            glass_card_shell()
                .w_full()
                .max_w(px(960.0))
                .p(px(40.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(text_secondary())
                        .child("No active downloads"),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(text_muted())
                        .child("Search or paste a URL to begin."),
                ),
        );
        return root;
    }

    let mut list = div()
        .w_full()
        .max_w(px(960.0))
        .flex()
        .flex_wrap()
        .gap(px(16.0));

    for (idx, job) in app.jobs.iter().enumerate() {
        let thumb = app.thumbs.get(&job.thumbnail_url).cloned();
        let pct = job.display_percent.value.clamp(0.0, 100.0);
        let job_id_cancel = job.id.clone();
        let job_id_log = job.id.clone();
        let job_id_retry = job.id.clone();

        if job.state == DownloadState::Failed {
            let err_text = job
                .error_message
                .clone()
                .unwrap_or_else(|| "Unknown error".into());
            let err_copy = match &job.error_hint {
                Some(h) => format!("{err_text}\nHint: {h}"),
                None => err_text.clone(),
            };
            let err_card = glass_card_shell()
                .id(("dl-err-card", idx))
                .w(px(296.0))
                .p(px(14.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .border_color(hsla(0.0, 0.0, 1.0, 0.35))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(text_primary())
                                .max_w(px(200.0))
                                .truncate()
                                .child(job.title.clone()),
                        )
                        .child(
                            glass_capsule(9999.0)
                                .px(px(8.0))
                                .py(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(9.0))
                                        .text_color(text_primary())
                                        .child("FAILED"),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(text_secondary())
                        .h(px(48.0))
                        .overflow_hidden()
                        .child(err_text),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(
                            glass_capsule(9999.0)
                                .id(("copy-err-btn", idx))
                                .px(px(10.0))
                                .py(px(5.0))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        err_copy.clone(),
                                    ));
                                    this.toast = Some(crate::state::ToastState {
                                        message: "Copied error to clipboard".to_string(),
                                        created_at: std::time::Instant::now(),
                                        pop_spring: {
                                            let mut s = vloader_glass::Spring::new(
                                                0.0,
                                                vloader_glass::SpringConfig::SNAPPY,
                                            );
                                            s.set_target(1.0);
                                            s
                                        },
                                    });
                                    cx.notify();
                                }))
                                .child(div().text_size(px(10.0)).text_color(text_primary()).child("Copy")),
                        )
                        .child(
                            glass_capsule(9999.0)
                                .id(("open-log-btn", idx))
                                .px(px(10.0))
                                .py(px(5.0))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.log_modal_job_id = Some(job_id_log.clone());
                                    cx.notify();
                                }))
                                .child(div().text_size(px(10.0)).text_color(text_primary()).child("Log")),
                        )
                        .child(
                            glass_capsule(9999.0)
                                .id(("retry-job-btn", idx))
                                .px(px(10.0))
                                .py(px(5.0))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(pos) = this.jobs.iter().position(|j| j.id == job_id_retry) {
                                        let mut req = this.jobs[pos].request.clone();
                                        req.id = uuid::Uuid::new_v4().to_string();
                                        this.jobs.remove(pos);
                                        this.enqueue_download(req);
                                    }
                                    cx.notify();
                                }))
                                .child(div().text_size(px(10.0)).text_color(text_primary()).child("Retry")),
                        )
                        .child(
                            glass_capsule(9999.0)
                                .id(("dismiss-err-btn", idx))
                                .px(px(10.0))
                                .py(px(5.0))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.cancel_job(&job_id_cancel);
                                    cx.notify();
                                }))
                                .child(div().text_size(px(10.0)).text_color(text_muted()).child("Cancel")),
                        ),
                );
            list = list.child(err_card);
            continue;
        }

        let is_paused = job.state == DownloadState::Paused;
        let id_pause = job.id.clone();
        let card_speed = if job.speed_bps > 0.0 && !is_paused {
            format!("{}/s", format_bytes(job.speed_bps as u64))
        } else {
            "—".to_string()
        };
        let card_eta = if !is_paused {
            job.eta_sec.map(format_duration).unwrap_or_else(|| "—".to_string())
        } else {
            "Paused".to_string()
        };

        let card = glass_card_shell()
            .id(("dl-card", idx))
            .w(px(296.0))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .relative()
            .overflow_hidden()
            .hover(|s| s.border_color(hsla(0.0, 0.0, 1.0, 0.34)))
            .child(hover_glow_canvas(app.last_mouse_pos, 22.0))
            .child(
                div()
                    .w_full()
                    .h(px(148.0))
                    .rounded(px(14.0))
                    .overflow_hidden()
                    .relative()
                    .bg(hsla(0.0, 0.0, 0.04, 1.0))
                    .child(
                        div()
                            .size_full()
                            .opacity(0.65)
                            .child(render_image_canvas(thumb.clone(), 14.0, true)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .bottom_0()
                            .w(px(272.0 * (pct / 100.0)))
                            .overflow_hidden()
                            .child(
                                div()
                                    .w(px(272.0))
                                    .h(px(148.0))
                                    .child(render_image_canvas(thumb, 14.0, false)),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(8.0))
                            .right(px(8.0))
                            .w(px(28.0))
                            .h(px(28.0))
                            .child(conic_progress_ring_canvas(
                                pct,
                                if is_paused { 0.0 } else { app.time_sec },
                            )),
                    )
                    .child(
                        glass_capsule(9999.0)
                            .absolute()
                            .bottom(px(8.0))
                            .right(px(8.0))
                            .px(px(8.0))
                            .py(px(3.0))
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .font_family("Consolas")
                                    .text_color(text_primary())
                                    .child(format!("{:.0}% · {} · {}", pct, card_speed, card_eta)),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(text_primary())
                    .truncate()
                    .child(job.title.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(10.5))
                            .font_family("Consolas")
                            .text_color(text_muted())
                            .truncate()
                            .child(job.status_line.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .when(
                                matches!(
                                    job.state,
                                    DownloadState::Downloading
                                        | DownloadState::Queued
                                        | DownloadState::Paused
                                ),
                                |el| {
                                    let tip_key = format!("dl-pause-{idx}");
                                    el.child(icon_action_btn(
                                        ("dl-pause-btn", idx),
                                        if is_paused { "Resume" } else { "Pause" },
                                        if is_paused {
                                            VectorIcon::Play
                                        } else {
                                            VectorIcon::Pause
                                        },
                                        app.hovered_btn_tip.as_deref() == Some(tip_key.as_str()),
                                        tip_key,
                                        cx,
                                        move |this, _, _, cx| {
                                            if is_paused {
                                                this.resume_job(&id_pause);
                                            } else {
                                                this.pause_job(&id_pause);
                                            }
                                            cx.notify();
                                        },
                                    ))
                                },
                            )
                            .child(icon_action_btn(
                                ("dl-log-btn", idx),
                                "Log",
                                VectorIcon::Log,
                                app.hovered_btn_tip.as_deref() == Some(&format!("dl-log-{idx}")),
                                format!("dl-log-{idx}"),
                                cx,
                                move |this, _, _, cx| {
                                    this.log_modal_job_id = Some(job_id_log.clone());
                                    cx.notify();
                                },
                            ))
                            .child(icon_action_btn(
                                ("dl-cancel-btn", idx),
                                "Cancel",
                                VectorIcon::Close,
                                app.hovered_btn_tip.as_deref()
                                    == Some(&format!("dl-cancel-{idx}")),
                                format!("dl-cancel-{idx}"),
                                cx,
                                move |this, _, _, cx| {
                                    this.cancel_job(&job_id_cancel);
                                    cx.notify();
                                },
                            )),
                    ),
            );

        list = list.child(card);
    }

    root = root.child(list);

    if let Some(log_id) = &app.log_modal_job_id {
        if let Some(job) = app.jobs.iter().find(|j| &j.id == log_id) {
            let full_log = job.logs.join("\n");
            let full_log_copy = full_log.clone();
            root = root.child(
                div()
                    .id("log-modal-veil")
                    .absolute()
                    .inset_0()
                    .bg(hsla(0.0, 0.0, 0.0, 0.78))
                    .on_scroll(|_, _, cx| cx.stop_propagation())
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(28.0))
                    .child(
                        glass_sheet(22.0)
                            .w_full()
                            .max_w(px(720.0))
                            .h(px(460.0))
                            .p(px(20.0))
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(text_primary())
                                            .child(format!("LOG · {}", job.title)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(8.0))
                                            .child(
                                                glass_capsule(9999.0)
                                                    .id("copy-log-btn")
                                                    .px(px(12.0))
                                                    .py(px(5.0))
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(move |_, _, _, cx| {
                                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                                            full_log_copy.clone(),
                                                        ));
                                                    }))
                                                    .child(
                                                        div()
                                                            .text_size(px(10.5))
                                                            .text_color(text_primary())
                                                            .child("Copy Log"),
                                                    ),
                                            )
                                            .child(
                                                circular_glass_button(28.0)
                                                    .id("close-log-modal")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.log_modal_job_id = None;
                                                        cx.notify();
                                                    }))
                                                    .child(vector_icon_canvas(
                                                        VectorIcon::Close,
                                                        11.0,
                                                        text_primary(),
                                                    )),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("log-scroll-area")
                                    .flex_1()
                                    .overflow_y_scroll()
                                    .p(px(12.0))
                                    .rounded(px(12.0))
                                    .bg(hsla(0.0, 0.0, 0.03, 1.0))
                                    .text_size(px(11.0))
                                    .font_family("Consolas")
                                    .text_color(text_secondary())
                                    .child(full_log),
                            ),
                    ),
            );
        }
    }

    root
}

fn icon_action_btn<F>(
    id: (&'static str, usize),
    tooltip: &'static str,
    icon: VectorIcon,
    is_hovered: bool,
    tip_key: String,
    cx: &mut Context<VloaderApp>,
    on_click: F,
) -> impl IntoElement
where
    F: Fn(&mut VloaderApp, &gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut Context<VloaderApp>)
        + 'static,
{
    let key_hover = tip_key.clone();
    circular_glass_button(30.0)
        .id(id)
        .relative()
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            if *hovered {
                this.hovered_btn_tip = Some(key_hover.clone());
            } else if this.hovered_btn_tip.as_deref() == Some(key_hover.as_str()) {
                this.hovered_btn_tip = None;
            }
            cx.notify();
        }))
        .on_click(cx.listener(on_click))
        .child(vector_icon_canvas(icon, 12.0, text_primary()))
        .when(is_hovered, |el| {
            el.child(
                glass_capsule(9999.0)
                    .absolute()
                    .bottom(px(34.0))
                    .px(px(8.0))
                    .py(px(3.0))
                    .child(
                        div()
                            .text_size(px(9.0))
                            .text_color(text_primary())
                            .child(tooltip),
                    ),
            )
        })
}
