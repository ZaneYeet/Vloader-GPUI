use gpui_kit::{
    div, hsla, px, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled,
};
use vloader_core::types::{format_duration, SearchFilter};
use vloader_glass::{
    circular_glass_button, conic_progress_ring_canvas, glass_capsule, glass_card_shell,
    hover_glow_canvas, render_image_canvas, specular_rim_canvas, text_muted, text_primary,
    text_secondary, uiverse_download_button, vector_icon_canvas, Spring, SpringConfig, VectorIcon,
};

use crate::state::VloaderApp;

pub fn render_search(app: &VloaderApp, cx: &mut Context<VloaderApp>) -> impl IntoElement {
    let has_results = !app.search_items.is_empty() || app.is_searching || app.last_entered_video.is_some();

    // Fixed full-bleed ambient backdrop behind the scroll container (never scrolls up or cuts off)
    let mut root = div()
        .id("search-scroll")
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&app.scroll_handle)
        .flex()
        .flex_col()
        .items_center()
        .px(px(32.0))
        .py(px(36.0))
        .gap(px(22.0));

    // 3D Raymarched Optical Monolith + Editorial Italic Serif Title on clean startup
    if !has_results {
        let mut hero = div()
            .w_full()
            .pt(px(48.0))
            .pb(px(12.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .relative();

        if let Some(sculp) = &app.hero_sculpture {
            if app.hero_fade.value > 0.02 {
                hero = hero.child(
                    div()
                        .w(px(240.0))
                        .h(px(240.0))
                        .opacity(app.hero_fade.value)
                        .child(render_image_canvas(Some(sculp.clone()), 120.0, false)),
                );
            }
        }

        hero = hero.child(
            div()
                .mt(px(-28.0))
                .text_size(px(44.0))
                .italic()
                .font_family("Georgia")
                .text_color(text_primary())
                .child("Vloader"),
        );
        root = root.child(hero);
    } else {
        root = root.child(
            div()
                .w_full()
                .max_w(px(960.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(34.0))
                        .italic()
                        .font_family("Georgia")
                        .text_color(text_primary())
                        .child("Vloader"),
                ),
        );
    }

    // Universal Liquid Glass Search & URL Capsule with clear focus indication
    let cursor_on = app.search_focused && (app.time_sec * 2.4).sin() > -0.2;
    let search_bar = glass_capsule(9999.0)
        .id("search-capsule")
        .w_full()
        .max_w(px(720.0))
        .h(px(54.0))
        .px(px(20.0))
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .border_color(if app.search_focused {
            hsla(0.0, 0.0, 1.0, 0.56)
        } else {
            hsla(0.0, 0.0, 1.0, 0.14)
        })
        .bg(if app.search_focused {
            hsla(0.0, 0.0, 0.09, 0.86)
        } else {
            hsla(0.0, 0.0, 0.055, 0.72)
        })
        .cursor_text()
        .on_click(cx.listener(|this, _, window, cx| {
            this.search_focused = true;
            window.focus(&this.focus_handle, cx);
            cx.notify();
        }))
        .child(specular_rim_canvas(27.0, app.time_sec * 0.3))
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .text_size(px(14.5))
                .text_color(if app.search_query.is_empty() {
                    text_muted()
                } else {
                    text_primary()
                })
                .truncate()
                .child(if app.search_query.is_empty() {
                    if cursor_on {
                        "| Paste URL or search YouTube...".to_string()
                    } else {
                        "Paste URL or search YouTube...".to_string()
                    }
                } else if cursor_on {
                    format!("{}|", app.search_query)
                } else {
                    app.search_query.clone()
                }),
        )
        .child(
            circular_glass_button(36.0)
                .id("search-go-btn")
                .relative()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit_search_or_url();
                    cx.notify();
                }))
                .child(if app.inspecting_url || app.is_searching {
                    div()
                        .w(px(22.0))
                        .h(px(22.0))
                        .child(conic_progress_ring_canvas(28.0, app.time_sec * 5.0))
                        .into_any_element()
                } else {
                    vector_icon_canvas(VectorIcon::ArrowRight, 15.0, text_primary())
                        .into_any_element()
                }),
        );

    root = root.child(search_bar);

    // Recent search chips on startup
    if !has_results && !app.settings.recent_searches.is_empty() {
        let mut chips = div().flex().flex_wrap().justify_center().gap(px(8.0)).max_w(px(720.0));
        for (idx, q) in app.settings.recent_searches.iter().enumerate() {
            let q_clone = q.clone();
            chips = chips.child(
                glass_capsule(9999.0)
                    .id(("recent-chip", idx))
                    .px(px(14.0))
                    .py(px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(hsla(0.0, 0.0, 1.0, 0.35)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.search_query = q_clone.clone();
                        this.submit_search_or_url();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(text_secondary())
                            .child(q.clone()),
                    ),
            );
        }
        root = root.child(chips);
    }

    // Inline error banner with Copy button
    if let Some(err) = &app.search_error {
        let err_copy = err.clone();
        root = root.child(
            glass_capsule(16.0)
                .w_full()
                .max_w(px(720.0))
                .px(px(18.0))
                .py(px(10.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.5))
                        .text_color(text_primary())
                        .child(err.clone()),
                )
                .child(
                    glass_capsule(9999.0)
                        .id("copy-search-err")
                        .px(px(12.0))
                        .py(px(4.0))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                err_copy.clone(),
                            ));
                            this.toast = Some(crate::state::ToastState {
                                message: "Copied error to clipboard".to_string(),
                                created_at: std::time::Instant::now(),
                                pop_spring: {
                                    let mut s = Spring::new(0.0, SpringConfig::SNAPPY);
                                    s.set_target(1.0);
                                    s
                                },
                            });
                            cx.notify();
                        }))
                        .child(div().text_size(px(10.5)).text_color(text_secondary()).child("Copy")),
                ),
        );
    }

    // Last Entered Video compact card
    if let Some(last) = &app.last_entered_video {
        let thumb = app.thumbs.get(&last.thumbnail_url).cloned();
        let url_clone = last.url.clone();
        let thumb_save_title = last.title.clone();
        let thumb_save_url = last.thumbnail_url.clone();
        root = root.child(
            glass_card_shell()
                .w_full()
                .max_w(px(720.0))
                .p(px(14.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .w(px(88.0))
                                .h(px(50.0))
                                .rounded(px(10.0))
                                .overflow_hidden()
                                .child(render_image_canvas(thumb, 10.0, false)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .text_color(text_muted())
                                        .child("LAST ENTERED VIDEO"),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(text_primary())
                                        .max_w(px(360.0))
                                        .truncate()
                                        .child(last.title.clone()),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            glass_capsule(9999.0)
                                .id("last-save-thumb")
                                .px(px(12.0))
                                .py(px(7.0))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.download_thumbnail_now(&thumb_save_title, &thumb_save_url);
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(text_secondary())
                                        .child("Save Thumbnail"),
                                ),
                        )
                        .child(
                            glass_capsule(9999.0)
                                .id("reopen-last-inspector")
                                .px(px(14.0))
                                .py(px(7.0))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.inspect_url(url_clone.clone());
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(text_primary())
                                        .child("Inspect"),
                                ),
                        ),
                ),
        );
    }

    // Initial search loading skeletons
    if app.is_searching {
        let mut skels = div()
            .w_full()
            .max_w(px(960.0))
            .flex()
            .flex_wrap()
            .gap(px(16.0));
        for _ in 0..6 {
            skels = skels.child(
                glass_card_shell()
                    .w(px(296.0))
                    .h(px(250.0))
                    .opacity(0.45 + 0.25 * (app.time_sec * 3.0).sin().abs()),
            );
        }
        root = root.child(skels);
        return root.into_any_element();
    }

    // Filter chips + Search Results Grid
    if !app.search_items.is_empty() {
        let filters = [
            SearchFilter::All,
            SearchFilter::Videos,
            SearchFilter::Live,
            SearchFilter::Shorts,
        ];
        let mut strip = div().flex().gap(px(8.0)).w_full().max_w(px(960.0));
        for (idx, f) in filters.iter().enumerate() {
            let active = app.search_filter == *f;
            let f_val = *f;
            strip = strip.child(
                glass_capsule(9999.0)
                    .id(("filter-chip", idx))
                    .px(px(16.0))
                    .py(px(7.0))
                    .cursor_pointer()
                    .bg(if active {
                        hsla(0.0, 0.0, 1.0, 0.18)
                    } else {
                        hsla(0.0, 0.0, 0.06, 0.72)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.search_filter = f_val;
                        this.submit_search_or_url();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(if active {
                                text_primary()
                            } else {
                                text_secondary()
                            })
                            .child(f.label()),
                    ),
            );
        }
        root = root.child(strip);

        let mut grid = div()
            .w_full()
            .max_w(px(960.0))
            .flex()
            .flex_wrap()
            .gap(px(16.0));

        for (idx, item) in app.search_items.iter().enumerate() {
            let is_hovered = app.hovered_card_id.as_ref() == Some(&item.thumbnail_url);
            let lift_y = app
                .card_hover_lift
                .get(&item.thumbnail_url)
                .map(|s| s.value)
                .unwrap_or(0.0);
            let thumb = app.thumbs.get(&item.thumbnail_url).cloned();
            let is_saving_thumb = app.saving_thumb_url.as_ref() == Some(&item.thumbnail_url);
            let url_for_inspect = item.url.clone();
            let url_for_dl = item.url.clone();
            let thumb_for_hover = item.thumbnail_url.clone();
            let thumb_for_save = item.thumbnail_url.clone();
            let title_for_save = item.title.clone();
            let duration_label = if item.is_live {
                "● LIVE".to_string()
            } else if !item.duration_text.is_empty() {
                item.duration_text.clone()
            } else {
                format_duration(item.duration_sec)
            };

            let card = glass_card_shell()
                .id(("search-card", idx))
                .w(px(296.0))
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .relative()
                .overflow_hidden()
                .top(px(lift_y))
                .border_color(if is_hovered {
                    hsla(0.0, 0.0, 1.0, 0.34)
                } else {
                    hsla(0.0, 0.0, 1.0, 0.14)
                })
                .child(hover_glow_canvas(app.last_mouse_pos, 22.0))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.hovered_card_id = Some(thumb_for_hover.clone());
                        this.card_hover_lift
                            .entry(thumb_for_hover.clone())
                            .or_insert_with(|| Spring::new(0.0, SpringConfig::SNAPPY));
                    } else if this.hovered_card_id.as_ref() == Some(&thumb_for_hover) {
                        this.hovered_card_id = None;
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .w_full()
                        .h(px(154.0))
                        .rounded(px(14.0))
                        .overflow_hidden()
                        .relative()
                        .bg(hsla(0.0, 0.0, 0.04, 1.0))
                        .child(render_image_canvas(thumb, 14.0, false))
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
                                        .text_color(text_primary())
                                        .child(duration_label),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(19.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(text_primary())
                        .h(px(40.0))
                        .overflow_hidden()
                        .child(item.title.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(text_muted())
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(format!("{} · {}", item.channel, item.views_text)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    circular_glass_button(30.0)
                                        .id(("save-thumb-btn", idx))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.download_thumbnail_now(&title_for_save, &thumb_for_save);
                                            cx.notify();
                                        }))
                                        .child(if is_saving_thumb {
                                            div()
                                                .w(px(18.0))
                                                .h(px(18.0))
                                                .child(conic_progress_ring_canvas(35.0, app.time_sec * 5.0))
                                                .into_any_element()
                                        } else {
                                            vector_icon_canvas(
                                                VectorIcon::Image,
                                                14.0,
                                                text_secondary(),
                                            )
                                            .into_any_element()
                                        }),
                                )
                                .child(
                                    glass_capsule(9999.0)
                                        .id(("formats-btn", idx))
                                        .px(px(10.0))
                                        .py(px(5.0))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.inspect_url(url_for_inspect.clone());
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(text_secondary())
                                                .child("Formats"),
                                        ),
                                )
                                .child({
                                    let dl_key = format!("quick-dl-{idx}");
                                    let dl_key_hover = dl_key.clone();
                                    let dl_hover_t = app
                                        .dl_hover_springs
                                        .get(&dl_key)
                                        .map(|s| s.value)
                                        .unwrap_or(0.0);
                                    uiverse_download_button(
                                        ("quick-dl-btn", idx),
                                        "Download",
                                        dl_hover_t,
                                        true,
                                    )
                                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                        if *hovered {
                                            this.hovered_dl_id = Some(dl_key_hover.clone());
                                            this.dl_hover_springs
                                                .entry(dl_key_hover.clone())
                                                .or_insert_with(|| {
                                                    Spring::new(0.0, SpringConfig::SNAPPY)
                                                });
                                        } else if this.hovered_dl_id.as_ref() == Some(&dl_key_hover)
                                        {
                                            this.hovered_dl_id = None;
                                        }
                                        cx.notify();
                                    }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.inspect_url(url_for_dl.clone());
                                        cx.notify();
                                    }))
                                }),
                        ),
                );

            grid = grid.child(card);
        }
        root = root.child(grid);

        // Infinite scroll footer pill
        let footer_text = if app.is_loading_more {
            "Loading more..."
        } else if app.continuation_token.is_some() {
            "Scroll for more"
        } else {
            "End of results"
        };
        let mut footer = glass_capsule(9999.0)
            .px(px(16.0))
            .py(px(6.0))
            .flex()
            .items_center()
            .gap(px(8.0));
        if app.is_loading_more {
            footer = footer.child(
                div()
                    .w(px(14.0))
                    .h(px(14.0))
                    .child(conic_progress_ring_canvas(35.0, app.time_sec * 5.0)),
            );
        }
        root = root.child(
            footer.child(
                div()
                    .text_size(px(10.5))
                    .text_color(text_muted())
                    .child(footer_text),
            ),
        );
    }

    root.into_any_element()
}
