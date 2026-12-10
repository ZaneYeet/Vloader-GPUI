use std::path::PathBuf;

use gpui_kit::{
    div, hsla, px, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled,
};
use vloader_core::{
    types::format_bytes,
    win32::{open_file_default, reveal_in_explorer},
};
use vloader_glass::{
    circular_glass_button, glass_capsule, glass_card_shell, glass_sheet, hover_glow_canvas,
    render_image_canvas, text_muted, text_primary, text_secondary, uiverse_delete_button,
    vector_icon_canvas, Spring, SpringConfig, VectorIcon,
};

use crate::state::VloaderApp;

pub fn render_library(app: &VloaderApp, cx: &mut Context<VloaderApp>) -> impl IntoElement {
    let mut root = div()
        .id("library-scroll")
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&app.library_scroll_handle)
        .flex()
        .flex_col()
        .items_center()
        .px(px(32.0))
        .py(px(36.0))
        .gap(px(20.0));

    root = root.child(
        div()
            .w_full()
            .max_w(px(960.0))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(36.0))
                    .italic()
                    .font_family("Georgia")
                    .text_color(text_primary())
                    .child("Library"),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(text_muted())
                    .child(format!("{} ITEMS", app.history.len())),
            ),
    );

    if app.history.is_empty() {
        root = root.child(
            glass_card_shell()
                .w_full()
                .max_w(px(960.0))
                .p(px(40.0))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px(13.5))
                        .text_color(text_secondary())
                        .child("Completed downloads will appear here."),
                ),
        );
        return root;
    }

    let filter = app.library_filter.to_ascii_lowercase();
    let mut grid = div()
        .w_full()
        .max_w(px(960.0))
        .flex()
        .flex_wrap()
        .gap(px(16.0));

    for (idx, entry) in app.history.iter().enumerate() {
        if !filter.is_empty() && !entry.title.to_ascii_lowercase().contains(&filter) {
            continue;
        }
        let thumb = app.thumbs.get(&entry.thumbnail_url).cloned();
        let path_open = PathBuf::from(&entry.file_path);
        let path_reveal = path_open.clone();
        let entry_id = entry.id.clone();
        let del_hover_id = entry.id.clone();
        let del_hover_t = app
            .del_hover_springs
            .get(&entry.id)
            .map(|s| s.value)
            .unwrap_or(0.0);

        let card = glass_card_shell()
            .id(("lib-card", idx))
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
                    .bg(hsla(0.0, 0.0, 0.04, 1.0))
                    .child(render_image_canvas(thumb, 14.0, false)),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(text_primary())
                    .truncate()
                    .child(entry.title.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(text_muted())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(format!(
                                "{} · {}",
                                entry.format_label,
                                format_bytes(entry.size_bytes)
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(
                                circular_glass_button(30.0)
                                    .id(("lib-open", idx))
                                    .on_click(move |_, _, _| {
                                        open_file_default(&path_open);
                                    })
                                    .child(vector_icon_canvas(VectorIcon::Play, 13.0, text_primary())),
                            )
                            .child(
                                circular_glass_button(30.0)
                                    .id(("lib-folder", idx))
                                    .on_click(move |_, _, _| {
                                        reveal_in_explorer(&path_reveal);
                                    })
                                    .child(vector_icon_canvas(VectorIcon::Folder, 13.0, text_secondary())),
                            )
                            .child(
                                uiverse_delete_button(("lib-del", idx), del_hover_t, 30.0)
                                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                        if *hovered {
                                            this.hovered_del_id = Some(del_hover_id.clone());
                                            this.del_hover_springs
                                                .entry(del_hover_id.clone())
                                                .or_insert_with(|| {
                                                    Spring::new(0.0, SpringConfig::SNAPPY)
                                                });
                                        } else if this.hovered_del_id.as_ref() == Some(&del_hover_id)
                                        {
                                            this.hovered_del_id = None;
                                        }
                                        cx.notify();
                                    }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.delete_confirm_id = Some(entry_id.clone());
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        grid = grid.child(card);
    }

    root = root.child(grid);

    if let Some(del_id) = &app.delete_confirm_id {
        let id_hist = del_id.clone();
        let id_disk = del_id.clone();
        root = root.child(
            div()
                .absolute()
                .inset_0()
                .bg(hsla(0.0, 0.0, 0.0, 0.78))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    glass_sheet(22.0)
                        .w(px(380.0))
                        .p(px(22.0))
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(text_primary())
                                .child("Remove from Library?"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    glass_capsule(9999.0)
                                        .id("del-hist-only")
                                        .py(px(9.0))
                                        .flex()
                                        .justify_center()
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.history.retain(|h| h.id != id_hist);
                                            this.persist_history();
                                            this.delete_confirm_id = None;
                                            cx.notify();
                                        }))
                                        .child(div().text_size(px(11.5)).text_color(text_primary()).child("History Only")),
                                )
                                .child(
                                    glass_capsule(9999.0)
                                        .id("del-disk-too")
                                        .py(px(9.0))
                                        .flex()
                                        .justify_center()
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(item) = this.history.iter().find(|h| h.id == id_disk) {
                                                let _ = std::fs::remove_file(&item.file_path);
                                            }
                                            this.history.retain(|h| h.id != id_disk);
                                            this.persist_history();
                                            this.delete_confirm_id = None;
                                            cx.notify();
                                        }))
                                        .child(div().text_size(px(11.5)).text_color(text_primary()).child("Delete File from Disk")),
                                )
                                .child(
                                    glass_capsule(9999.0)
                                        .id("del-cancel")
                                        .py(px(9.0))
                                        .flex()
                                        .justify_center()
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.delete_confirm_id = None;
                                            cx.notify();
                                        }))
                                        .child(div().text_size(px(11.5)).text_color(text_muted()).child("Cancel")),
                                ),
                        ),
                ),
        );
    }

    root
}
