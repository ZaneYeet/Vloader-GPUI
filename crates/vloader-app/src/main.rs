#![deny(warnings)]
#![windows_subsystem = "windows"]

mod state;
mod tray;
mod views;

use std::time::Duration;

use gpui_kit::{
    div, hsla, prelude::FluentBuilder, px, size, App, AppContext, Bounds, Context,
    InteractiveElement, IntoElement, KeyDownEvent, MouseMoveEvent, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use vloader_core::{
    types::NavPosition,
    win32::{apply_dark_chrome, hide_window, reveal_window, set_window_icon_rgba},
};
use vloader_glass::{
    amoled_void, circular_glass_button, glass_capsule, glass_sheet, render_image_canvas,
    stroke_path_canvas, text_muted, text_primary, vector_icon_canvas, StrokePath, VectorIcon,
};

use crate::state::{AppPage, InspectorState, PlaylistTextField, VloaderApp};
use crate::tray::create_tray_icon;

impl Render for VloaderApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Reveal window on first render if not yet revealed
        if !self.window_revealed {
            if let Some(hwnd) = self.hwnd {
                apply_dark_chrome(hwnd);
                reveal_window(hwnd);
                self.window_revealed = true;
            }
            window.focus(&self.focus_handle, cx);
        }

        for img in self.retired_images.drain(..) {
            let _ = window.drop_image(img);
        }

        if self.needs_animation_frame() {
            window.request_animation_frame();
        }

        let pos = self.settings.nav_position;
        let (pad_l, pad_r, pad_t, pad_b) = match pos {
            NavPosition::Left => (px(112.0), px(0.0), px(0.0), px(0.0)),
            NavPosition::Right => (px(0.0), px(112.0), px(0.0), px(0.0)),
            NavPosition::Top => (px(0.0), px(0.0), px(104.0), px(0.0)),
            NavPosition::Bottom => (px(0.0), px(0.0), px(0.0), px(116.0)),
        };

        // Orientation-aware spatial page transition offset
        let trans = 1.0 - self.page_transition.value.clamp(0.0, 1.0);
        let (off_x, off_y) = if pos.is_vertical() {
            (0.0, trans * 28.0)
        } else {
            (trans * 32.0, 0.0)
        };

        let page_content = match self.active_page {
            AppPage::Search => views::search::render_search(self, cx).into_any_element(),
            AppPage::Downloads => views::downloads::render_downloads(self, cx).into_any_element(),
            AppPage::Library => views::library::render_library(self, cx).into_any_element(),
            AppPage::Settings => views::settings::render_settings(self, cx).into_any_element(),
        };

        let mut root = div()
            .id("vloader-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(amoled_void())
            .relative()
            .overflow_hidden()
            .when_some(self.ambient_image.clone(), |el, amb| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(render_image_canvas(Some(amb), 0.0, false)),
                )
            })
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                let b = window.bounds();
                let w = f32::from(b.size.width).max(1.0);
                let h = f32::from(b.size.height).max(1.0);
                let moved = this
                    .last_mouse_pos
                    .map(|p| {
                        (f32::from(p.x) - f32::from(ev.position.x)).abs() >= 1.0
                            || (f32::from(p.y) - f32::from(ev.position.y)).abs() >= 1.0
                    })
                    .unwrap_or(true);
                this.last_mouse_pos = Some(ev.position);
                this.pointer_uv = [
                    (f32::from(ev.position.x) / w).clamp(0.0, 1.0),
                    (f32::from(ev.position.y) / h).clamp(0.0, 1.0),
                ];
                if moved
                    && this.inspector.is_none()
                    && (this.hovered_card_id.is_some()
                        || this.active_page == AppPage::Library
                        || this.active_page == AppPage::Downloads
                        || (this.active_page == AppPage::Search && !this.search_items.is_empty()))
                {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                gpui_kit::MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                        pl.drag_paint_state = None;
                    }
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                let key = ev.keystroke.key.as_str();
                if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                    if ev.keystroke.modifiers.control && key.eq_ignore_ascii_case("a") {
                        let filter_low = pl.filter_or_range.trim().to_ascii_lowercase();
                        let is_range = vloader_core::downloader::parse_index_range(
                            &pl.filter_or_range,
                            pl.info.playlist_items.len(),
                        )
                        .is_some();
                        for item in &pl.info.playlist_items {
                            if item.is_unavailable {
                                continue;
                            }
                            if is_range
                                || filter_low.is_empty()
                                || item.title.to_ascii_lowercase().contains(&filter_low)
                            {
                                pl.selected_ids.insert(item.id.clone());
                            }
                        }
                        cx.notify();
                        return;
                    }
                    match key {
                        "up" | "down" => {
                            let len = pl.info.playlist_items.len();
                            if len > 0 {
                                let cur = pl.focused_row_index.unwrap_or(0);
                                let next = if key == "up" {
                                    cur.saturating_sub(1)
                                } else {
                                    (cur + 1).min(len - 1)
                                };
                                pl.focused_row_index = Some(next);
                                if ev.keystroke.modifiers.shift {
                                    let anchor = pl.last_interacted_index.unwrap_or(cur);
                                    let lo = anchor.min(next);
                                    let hi = anchor.max(next);
                                    for i in lo..=hi {
                                        if let Some(it) = pl.info.playlist_items.get(i) {
                                            if !it.is_unavailable {
                                                pl.selected_ids.insert(it.id.clone());
                                            }
                                        }
                                    }
                                }
                                cx.notify();
                            }
                            return;
                        }
                        "space" if pl.active_text_field.is_none() => {
                            if let Some(idx) = pl.focused_row_index {
                                if let Some(it) = pl.info.playlist_items.get(idx) {
                                    if !it.is_unavailable {
                                        if !pl.selected_ids.remove(&it.id) {
                                            pl.selected_ids.insert(it.id.clone());
                                        }
                                        pl.last_interacted_index = Some(idx);
                                    }
                                }
                            }
                            cx.notify();
                            return;
                        }
                        "enter"
                            if pl.active_text_field == Some(PlaylistTextField::FilterOrRange) =>
                        {
                            if let Some(indices) = vloader_core::downloader::parse_index_range(
                                &pl.filter_or_range,
                                pl.info.playlist_items.len(),
                            ) {
                                for idx in indices {
                                    if let Some(it) = pl.info.playlist_items.get(idx) {
                                        if !it.is_unavailable {
                                            pl.selected_ids.insert(it.id.clone());
                                        }
                                    }
                                }
                                cx.notify();
                            }
                            return;
                        }
                        "backspace" => {
                            if let Some(field) = pl.active_text_field {
                                let target = match field {
                                    PlaylistTextField::FilterOrRange => &mut pl.filter_or_range,
                                    PlaylistTextField::AudioLangs => &mut pl.audio_lang_input,
                                    PlaylistTextField::SubLangs => &mut pl.sub_lang_input,
                                    PlaylistTextField::CustomFlags => &mut pl.global.custom_flags,
                                };
                                target.pop();
                                cx.notify();
                            }
                            return;
                        }
                        _ => {
                            if let Some(field) = pl.active_text_field {
                                if !ev.keystroke.modifiers.control && !ev.keystroke.modifiers.alt {
                                    let ch_str = if key == "space" {
                                        Some(" ".to_string())
                                    } else {
                                        ev.keystroke.key_char.as_ref().map(|s| {
                                            s.chars().filter(|c| !c.is_control()).collect()
                                        })
                                    };
                                    if let Some(txt) = ch_str {
                                        if !txt.is_empty() {
                                            let target = match field {
                                                PlaylistTextField::FilterOrRange => {
                                                    &mut pl.filter_or_range
                                                }
                                                PlaylistTextField::AudioLangs => {
                                                    &mut pl.audio_lang_input
                                                }
                                                PlaylistTextField::SubLangs => {
                                                    &mut pl.sub_lang_input
                                                }
                                                PlaylistTextField::CustomFlags => {
                                                    &mut pl.global.custom_flags
                                                }
                                            };
                                            target.push_str(&txt);
                                            cx.notify();
                                        }
                                    }
                                }
                            }
                            return;
                        }
                    }
                }
                if this.active_page == AppPage::Search && this.inspector.is_none() {
                    let key = ev.keystroke.key.as_str();
                    if ev.keystroke.modifiers.control && key.eq_ignore_ascii_case("v") {
                        if let Some(item) = cx.read_from_clipboard() {
                            if let Some(txt) = item.text() {
                                this.search_query.push_str(&txt);
                                cx.notify();
                            }
                        }
                        return;
                    }
                    match key {
                        "backspace" => {
                            this.search_query.pop();
                            cx.notify();
                        }
                        "enter" => {
                            this.submit_search_or_url();
                            cx.notify();
                        }
                        "space" => {
                            if !ev.keystroke.modifiers.control && !ev.keystroke.modifiers.alt {
                                this.search_query.push(' ');
                                cx.notify();
                            }
                        }
                        _ => {
                            if !ev.keystroke.modifiers.control && !ev.keystroke.modifiers.alt {
                                if let Some(ch) = &ev.keystroke.key_char {
                                    let printable: String = ch
                                        .chars()
                                        .filter(|c| !c.is_control())
                                        .collect();
                                    if !printable.is_empty() {
                                        this.search_query.push_str(&printable);
                                        cx.notify();
                                    }
                                }
                            }
                        }
                    }
                }
            }));

        // Main viewport with dock clearance
        root = root.child(
            div()
                .size_full()
                .pl(pad_l)
                .pr(pad_r)
                .pt(pad_t)
                .pb(pad_b)
                .child(
                    div()
                        .size_full()
                        .relative()
                        .left(px(off_x))
                        .top(px(off_y))
                        .opacity(self.page_transition.value.clamp(0.0, 1.0))
                        .child(page_content),
                ),
        );

        // Adaptive floating capsule dock
        root = root.child(views::dock::render_dock(self, cx));

        // Inspector Modal
        if self.inspector.is_some() {
            root = root.child(views::inspector::render_inspector_modal(self, cx));
        }

        // Completion Toast with vector draw-stroke checkmark + smooth exit fade
        if let Some(toast) = &self.toast {
            let elapsed = toast.created_at.elapsed().as_secs_f32();
            let check_prog = (elapsed / 0.45).clamp(0.0, 1.0);
            let exit_t = ((elapsed - 3.78) / 0.22).clamp(0.0, 1.0);
            let toast_alpha = toast.pop_spring.value.clamp(0.0, 1.0) * (1.0 - exit_t);
            let exit_y = exit_t * 12.0;
            root = root.child(
                glass_capsule(9999.0)
                    .absolute()
                    .bottom(px(
                        if pos == NavPosition::Bottom { 96.0 } else { 24.0 } - exit_y,
                    ))
                    .right(px(if pos == NavPosition::Right { 128.0 } else { 24.0 }))
                    .px(px(16.0))
                    .py(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .opacity(toast_alpha)
                    .child(
                        div()
                            .w(px(20.0))
                            .h(px(18.0))
                            .child(stroke_path_canvas(
                                StrokePath::checkmark(),
                                check_prog,
                                1.0,
                                2.0,
                                true,
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(text_primary())
                            .max_w(px(280.0))
                            .truncate()
                            .child(toast.message.clone()),
                    ),
            );
        }

        // Window Close Protection Modal
        if self.close_confirm_open {
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(hsla(0.0, 0.0, 0.0, 0.8))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        glass_sheet(22.0)
                            .w(px(400.0))
                            .p(px(22.0))
                            .flex()
                            .flex_col()
                            .gap(px(14.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .text_color(text_primary())
                                    .child("Active downloads in progress"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(text_muted())
                                    .child(format!(
                                        "{} download(s) are still running.",
                                        self.active_download_count()
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        glass_capsule(9999.0)
                                            .id("close-minimize-tray")
                                            .py(px(9.0))
                                            .flex()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if this.tray.is_none() {
                                                    this.tray = create_tray_icon();
                                                }
                                                if let Some(hwnd) = this.hwnd {
                                                    hide_window(hwnd);
                                                }
                                                this.close_confirm_open = false;
                                                cx.notify();
                                            }))
                                            .child(div().text_size(px(11.5)).text_color(text_primary()).child("Minimize to Tray")),
                                    )
                                    .child(
                                        glass_capsule(9999.0)
                                            .id("close-cancel-quit")
                                            .py(px(9.0))
                                            .flex()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                for j in &this.jobs {
                                                    j.cancel.cancel();
                                                }
                                                cx.quit();
                                            }))
                                            .child(div().text_size(px(11.5)).text_color(text_primary()).child("Cancel & Quit")),
                                    )
                                    .child(
                                        glass_capsule(9999.0)
                                            .id("close-keep-running")
                                            .py(px(9.0))
                                            .flex()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.close_confirm_open = false;
                                                cx.notify();
                                            }))
                                            .child(div().text_size(px(11.5)).text_color(text_muted()).child("Keep Running")),
                                    ),
                            ),
                    ),
            );
        }

        // Always-On-Top Global "Gathering info..." Pill (highest Z-index)
        let gp_t = self.gathering_pill_spring.value.clamp(0.0, 1.0);
        if self.inspecting_url || gp_t > 0.02 {
            let top_y = if pos == NavPosition::Top { 86.0 } else { 20.0 } - (1.0 - gp_t) * 16.0;
            let pulse = 0.45 + 0.55 * (self.time_sec * 5.0).sin().abs();
            root = root.child(
                div()
                    .absolute()
                    .top(px(top_y))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .opacity(gp_t)
                    .child(
                        glass_capsule(9999.0)
                            .bg(hsla(0.0, 0.0, 0.07, 0.88))
                            .border_color(hsla(0.0, 0.0, 1.0, 0.24))
                            .px(px(16.0))
                            .py(px(7.0))
                            .shadow_lg()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(7.0))
                                    .h(px(7.0))
                                    .rounded(px(9999.0))
                                    .bg(hsla(0.0, 0.0, 1.0, pulse)),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(text_primary())
                                    .child("Gathering info..."),
                            )
                            .child(
                                circular_glass_button(22.0)
                                    .id("cancel-gathering-btn")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cancel_active_inspect();
                                        cx.notify();
                                    }))
                                    .child(vector_icon_canvas(
                                        VectorIcon::Close,
                                        10.0,
                                        text_primary(),
                                    )),
                            ),
                    ),
            );
        }

        root
    }
}

fn main() {
    if !vloader_core::win32::ensure_single_instance("Local\\VloaderSingleInstanceMutex", "Vloader")
    {
        return;
    }

    gpui_kit::application().run(|cx: &mut App| {
        gpui_kit::init(cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1180.0), px(760.0)),
                cx,
            ))),
            show: false,
            ..Default::default()
        };

        if let Ok((_handle, view)) = gpui_kit::open_window(opts, cx, |window, cx| {
            window.set_window_title("Vloader");
            let hwnd_opt = HasWindowHandle::window_handle(window)
                .ok()
                .and_then(|h| match h.as_raw() {
                    RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                    _ => None,
                });
            if let Some(hwnd) = hwnd_opt {
                apply_dark_chrome(hwnd);
                if let Some(rgba) = crate::tray::load_app_icon_rgba_32() {
                    set_window_icon_rgba(hwnd, 32, &rgba);
                }
            }
            let entity = cx.new(|cx| {
                let mut app = VloaderApp::new(cx);
                app.hwnd = hwnd_opt;
                app
            });
            let fh = entity.read(cx).focus_handle.clone();
            window.focus(&fh, cx);
            let weak = entity.downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                let Some(ent) = weak.upgrade() else {
                    return true;
                };
                let has_active = ent.read(cx).active_download_count() > 0;
                if has_active {
                    ent.update(cx, |this, cx| {
                        this.close_confirm_open = true;
                        cx.notify();
                    });
                    false
                } else {
                    true
                }
            });
            entity
        }) {
            let weak = view.downgrade();
            cx.spawn(async move |cx| {
                let mut ticks = 0u32;
                let mut active = true;
                loop {
                    let sleep_ms = if active { 8 } else { 32 };
                    cx.background_executor()
                        .timer(Duration::from_millis(sleep_ms))
                        .await;
                    ticks = ticks.saturating_add(1);
                    let alive = cx.update(|cx| {
                        if let Some(ent) = weak.upgrade() {
                            let mut should_quit = false;
                            ent.update(cx, |this, cx| {
                                let mut should_notify = false;
                                if ticks >= 4 && !this.window_revealed {
                                    if let Some(hwnd) = this.hwnd {
                                        apply_dark_chrome(hwnd);
                                        reveal_window(hwnd);
                                        this.window_revealed = true;
                                        should_notify = true;
                                    }
                                }
                                if let Some(tray) = &this.tray {
                                    while let Ok(ev) =
                                        tray_icon::menu::MenuEvent::receiver().try_recv()
                                    {
                                        should_notify = true;
                                        if ev.id == tray.show_id {
                                            this.auto_minimized_for_download = false;
                                            if let Some(hwnd) = this.hwnd {
                                                reveal_window(hwnd);
                                            }
                                        } else if ev.id == tray.quit_id {
                                            for j in &this.jobs {
                                                j.cancel.cancel();
                                            }
                                            should_quit = true;
                                        }
                                    }
                                }
                                let tick_changed = this.tick();
                                if this.should_quit_for_update {
                                    should_quit = true;
                                }
                                active = this.needs_animation_frame();
                                if should_notify || active || tick_changed {
                                    cx.notify();
                                }
                            });
                            if should_quit {
                                cx.quit();
                                return false;
                            }
                            true
                        } else {
                            false
                        }
                    });
                    if !alive {
                        break;
                    }
                }
            })
            .detach();
        }
    });
}
