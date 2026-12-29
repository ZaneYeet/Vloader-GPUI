use std::path::PathBuf;

use gpui_kit::{
    div, hsla, prelude::FluentBuilder, px, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled,
};
use vloader_core::{
    types::{MeteredPolicy, NavPosition, Spatial3DMode},
    win32::pick_folder,
};
use vloader_glass::{
    circular_glass_button, glass_capsule, glass_card_shell, text_muted, text_primary,
    text_secondary,
};

use crate::state::{AppUpdateState, VloaderApp};

pub fn render_settings(app: &VloaderApp, cx: &mut Context<VloaderApp>) -> impl IntoElement {
    let mut root = div()
        .id("settings-scroll")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .items_center()
        .px(px(32.0))
        .py(px(36.0))
        .gap(px(20.0));

    root = root.child(
        div()
            .w_full()
            .max_w(px(820.0))
            .text_size(px(36.0))
            .italic()
            .font_family("Georgia")
            .text_color(text_primary())
            .child("Settings"),
    );

    // 1. Appearance & Spatial 3D
    let dock_positions = [
        NavPosition::Left,
        NavPosition::Right,
        NavPosition::Top,
        NavPosition::Bottom,
    ];
    let spatial_modes = [Spatial3DMode::Full, Spatial3DMode::Lite, Spatial3DMode::Off];

    let mut appearance = glass_card_shell()
        .w_full()
        .max_w(px(820.0))
        .p(px(20.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(section_label("APPEARANCE & SPATIAL 3D"));

    let mut dock_row = div().flex().items_center().justify_between().child(
        div().text_size(px(12.5)).text_color(text_primary()).child("Navigation Dock Position"),
    );
    let mut dock_seg = glass_capsule(9999.0).p(px(4.0)).flex().gap(px(4.0));
    for (idx, pos) in dock_positions.iter().enumerate() {
        let active = app.settings.nav_position == *pos;
        let p_val = *pos;
        dock_seg = dock_seg.child(
            div()
                .id(("dock-pos", idx))
                .px(px(12.0))
                .py(px(5.0))
                .rounded(px(9999.0))
                .cursor_pointer()
                .bg(if active { hsla(0.0, 0.0, 1.0, 0.16) } else { hsla(0.0, 0.0, 0.0, 0.0) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.nav_position = p_val;
                    this.persist_settings();
                    cx.notify();
                }))
                .child(div().text_size(px(10.0)).text_color(text_primary()).child(pos.label())),
        );
    }
    dock_row = dock_row.child(dock_seg);
    appearance = appearance.child(dock_row);

    let mut mode_row = div().flex().items_center().justify_between().child(
        div().text_size(px(12.5)).text_color(text_primary()).child("3D Spatial Effects"),
    );
    let mut mode_seg = glass_capsule(9999.0).p(px(4.0)).flex().gap(px(4.0));
    for (idx, m) in spatial_modes.iter().enumerate() {
        let active = app.settings.spatial_3d_mode == *m;
        let m_val = *m;
        mode_seg = mode_seg.child(
            div()
                .id(("spatial-mode", idx))
                .px(px(12.0))
                .py(px(5.0))
                .rounded(px(9999.0))
                .cursor_pointer()
                .bg(if active { hsla(0.0, 0.0, 1.0, 0.16) } else { hsla(0.0, 0.0, 0.0, 0.0) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.spatial_3d_mode = m_val;
                    this.persist_settings();
                    cx.notify();
                }))
                .child(div().text_size(px(10.0)).text_color(text_primary()).child(m.label())),
        );
    }
    mode_row = mode_row.child(mode_seg);
    appearance = appearance.child(mode_row);

    // Chromatic dispersion stepper + Reduced Motion toggle
    appearance = appearance
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(text_primary())
                        .child("Glass Chromatic Dispersion"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            circular_glass_button(28.0)
                                .id("disp-minus")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.settings.glass_dispersion =
                                        (this.settings.glass_dispersion - 0.1).clamp(0.0, 1.0);
                                    this.persist_settings();
                                    cx.notify();
                                }))
                                .child(div().text_size(px(12.0)).text_color(text_primary()).child("−")),
                        )
                        .child(
                            div()
                                .w(px(46.0))
                                .text_center()
                                .text_size(px(11.5))
                                .text_color(text_secondary())
                                .child(format!("{}%", (app.settings.glass_dispersion * 100.0).round() as u32)),
                        )
                        .child(
                            circular_glass_button(28.0)
                                .id("disp-plus")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.settings.glass_dispersion =
                                        (this.settings.glass_dispersion + 0.1).clamp(0.0, 1.0);
                                    this.persist_settings();
                                    cx.notify();
                                }))
                                .child(div().text_size(px(12.0)).text_color(text_primary()).child("+")),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(px(12.5)).text_color(text_primary()).child("Reduced Motion"))
                .child(
                    glass_capsule(9999.0)
                        .id("reduced-motion-toggle")
                        .px(px(14.0))
                        .py(px(5.0))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings.reduced_motion = !this.settings.reduced_motion;
                            this.persist_settings();
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(text_primary())
                                .child(if app.settings.reduced_motion { "ON" } else { "OFF" }),
                        ),
                ),
        );

    root = root.child(appearance);

    // 2. Storage & Defaults
    let mut storage = glass_card_shell()
        .w_full()
        .max_w(px(820.0))
        .p(px(20.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(section_label("STORAGE & DEFAULTS"))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(div().text_size(px(12.5)).text_color(text_primary()).child("Download Folder"))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(text_muted())
                                .truncate()
                                .child(app.settings.download_dir.clone()),
                        ),
                )
                .child(
                    glass_capsule(9999.0)
                        .id("pick-dl-dir")
                        .px(px(14.0))
                        .py(px(6.0))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let init = PathBuf::from(&this.settings.download_dir);
                            if let Some(p) = pick_folder(Some(&init)) {
                                this.settings.download_dir = p.to_string_lossy().to_string();
                                this.persist_settings();
                                cx.notify();
                            }
                        }))
                        .child(div().text_size(px(11.0)).text_color(text_primary()).child("Browse")),
                ),
        );

    let containers = ["mp4", "mkv", "webm"];
    let mut c_row = div().flex().items_center().justify_between().child(
        div().text_size(px(12.5)).text_color(text_primary()).child("Default Video Container"),
    );
    let mut c_seg = glass_capsule(9999.0).p(px(4.0)).flex().gap(px(4.0));
    for (idx, c) in containers.iter().enumerate() {
        let active = app.settings.default_video_container.eq_ignore_ascii_case(c);
        let c_str = (*c).to_string();
        c_seg = c_seg.child(
            div()
                .id(("def-cont", idx))
                .px(px(12.0))
                .py(px(5.0))
                .rounded(px(9999.0))
                .cursor_pointer()
                .bg(if active { hsla(0.0, 0.0, 1.0, 0.16) } else { hsla(0.0, 0.0, 0.0, 0.0) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.default_video_container = c_str.clone();
                    this.persist_settings();
                    cx.notify();
                }))
                .child(div().text_size(px(10.0)).text_color(text_primary()).child(c.to_uppercase())),
        );
    }
    c_row = c_row.child(c_seg);
    storage = storage.child(c_row);
    root = root.child(storage);

    // 3. Extraction & Network
    let has_aria2c = app.binary_status.aria2c.is_some();
    let browsers = ["None", "Zen", "Chrome", "Firefox", "Brave", "Edge"];
    let mut network = glass_card_shell()
        .w_full()
        .max_w(px(820.0))
        .p(px(20.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(section_label("EXTRACTION & NETWORK"));

    let mut b_row = div().flex().items_center().justify_between().child(
        div().text_size(px(12.5)).text_color(text_primary()).child("Cookie Browser"),
    );
    let mut b_seg = glass_capsule(9999.0).p(px(4.0)).flex().gap(px(4.0));
    for (idx, b) in browsers.iter().enumerate() {
        let active = app.settings.cookie_browser.eq_ignore_ascii_case(b);
        let b_str = (*b).to_string();
        b_seg = b_seg.child(
            div()
                .id(("cookie-browser", idx))
                .px(px(10.0))
                .py(px(5.0))
                .rounded(px(9999.0))
                .cursor_pointer()
                .bg(if active { hsla(0.0, 0.0, 1.0, 0.16) } else { hsla(0.0, 0.0, 0.0, 0.0) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.cookie_browser = b_str.clone();
                    this.persist_settings();
                    cx.notify();
                }))
                .child(div().text_size(px(10.0)).text_color(text_primary()).child(*b)),
        );
    }
    b_row = b_row.child(b_seg);
    network = network.child(b_row);

    // Max concurrent downloads (1..=5)
    network = network.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(12.5)).text_color(text_primary()).child("Max Concurrent Downloads"))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(text_muted())
                            .child("YouTube jobs cap at 2 concurrently to prevent CDN throttling"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        circular_glass_button(28.0)
                            .id("conc-minus")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings.max_concurrent_downloads =
                                    this.settings.max_concurrent_downloads.saturating_sub(1).clamp(1, 5);
                                this.persist_settings();
                                cx.notify();
                            }))
                            .child(div().text_size(px(12.0)).text_color(text_primary()).child("−")),
                    )
                    .child(
                        div()
                            .w(px(28.0))
                            .text_center()
                            .text_size(px(12.0))
                            .text_color(text_primary())
                            .child(format!("{}", app.settings.max_concurrent_downloads)),
                    )
                    .child(
                        circular_glass_button(28.0)
                            .id("conc-plus")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings.max_concurrent_downloads =
                                    (this.settings.max_concurrent_downloads + 1).clamp(1, 5);
                                this.persist_settings();
                                cx.notify();
                            }))
                            .child(div().text_size(px(12.0)).text_color(text_primary()).child("+")),
                    ),
            ),
    );

    // Concurrent Fragments (1..=8)
    network = network.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(12.5)).text_color(text_primary()).child("Concurrent Fragments"))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(text_muted())
                            .child("6 recommended — higher values risk YouTube rate limits"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        circular_glass_button(28.0)
                            .id("frag-minus")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings.concurrent_fragments =
                                    this.settings.concurrent_fragments.saturating_sub(1).clamp(1, 8);
                                this.persist_settings();
                                cx.notify();
                            }))
                            .child(div().text_size(px(12.0)).text_color(text_primary()).child("−")),
                    )
                    .child(
                        div()
                            .w(px(28.0))
                            .text_center()
                            .text_size(px(12.0))
                            .text_color(text_primary())
                            .child(format!("{}x", app.settings.concurrent_fragments)),
                    )
                    .child(
                        circular_glass_button(28.0)
                            .id("frag-plus")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings.concurrent_fragments =
                                    (this.settings.concurrent_fragments + 1).clamp(1, 8);
                                this.persist_settings();
                                cx.notify();
                            }))
                            .child(div().text_size(px(12.0)).text_color(text_primary()).child("+")),
                    ),
            ),
    );

    // Force IPv4 & aria2c
    network = network
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(px(12.5)).text_color(text_primary()).child("Force IPv4"))
                .child(
                    glass_capsule(9999.0)
                        .id("force-ipv4-toggle")
                        .px(px(14.0))
                        .py(px(5.0))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings.force_ipv4 = !this.settings.force_ipv4;
                            this.persist_settings();
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(text_primary())
                                .child(if app.settings.force_ipv4 { "ON" } else { "OFF" }),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(12.5)).text_color(text_primary()).child("Use aria2c Accelerator"))
                        .when(!has_aria2c, |el| {
                            el.child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(text_muted())
                                    .child("aria2c.exe not found"),
                            )
                        }),
                )
                .child(
                    glass_capsule(9999.0)
                        .id("aria2c-toggle")
                        .px(px(14.0))
                        .py(px(5.0))
                        .opacity(if has_aria2c { 1.0 } else { 0.4 })
                        .when(has_aria2c, |el| {
                            el.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                                this.settings.use_aria2c = !this.settings.use_aria2c;
                                this.persist_settings();
                                cx.notify();
                            }))
                        })
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(text_primary())
                                .child(if app.settings.use_aria2c && has_aria2c {
                                    "ON"
                                } else {
                                    "OFF"
                                }),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(px(12.5)).text_color(text_primary()).child("Metered Network Policy"))
                .child(
                    glass_capsule(9999.0)
                        .id("metered-policy-cycle")
                        .px(px(14.0))
                        .py(px(5.0))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings.metered_policy = match this.settings.metered_policy {
                                MeteredPolicy::Ask => MeteredPolicy::PauseAutomatically,
                                MeteredPolicy::PauseAutomatically => MeteredPolicy::Allow,
                                MeteredPolicy::Allow => MeteredPolicy::Ask,
                            };
                            this.persist_settings();
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(text_primary())
                                .child(app.settings.metered_policy.label()),
                        ),
                ),
        );

    root = root.child(network);

    // 4. Diagnostics Panel
    let diag = glass_card_shell()
        .w_full()
        .max_w(px(820.0))
        .p(px(20.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(section_label("DIAGNOSTICS"))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .child(diag_pill("yt-dlp", app.binary_status.yt_dlp.is_some()))
                .child(diag_pill("ffmpeg", app.binary_status.ffmpeg.is_some()))
                .child(diag_pill("ffprobe", app.binary_status.ffprobe.is_some()))
                .child(diag_pill("aria2c", app.binary_status.aria2c.is_some()))
                .child(diag_pill(
                    &format!(
                        "JS: {}",
                        app.binary_status.js_runtime.as_deref().unwrap_or("None")
                    ),
                    app.binary_status.js_runtime.is_some(),
                ))
                .child(diag_pill(&format!("HW: {}", app.binary_status.hw_encoder), true))
                .child(diag_pill(&format!("3D: {}", app.binary_status.wgpu_adapter), true)),
        );

    root = root.child(diag);

    // 5. Updates & About
    let (status_text, btn_label, can_check, can_install) = match &app.update_state {
        AppUpdateState::Idle => (
            format!("Version {} · Updates from ZaneYeet/Vloader-GPUI", vloader_core::core_version()),
            "Check for Updates".to_string(),
            true,
            false,
        ),
        AppUpdateState::Checking => (
            "Checking GitHub Releases...".to_string(),
            "Checking...".to_string(),
            false,
            false,
        ),
        AppUpdateState::UpToDate(v) => (
            format!("Up to date (v{v})"),
            "Check Again".to_string(),
            true,
            false,
        ),
        AppUpdateState::Available(info) => (
            format!("Update v{} available ({:.1} MB)", info.version, info.asset_size as f64 / (1024.0 * 1024.0)),
            format!("Update to v{} & Relaunch", info.version),
            false,
            true,
        ),
        AppUpdateState::Downloading { percent, status } => (
            format!("{status} ({percent:.0}%)"),
            format!("Updating {percent:.0}%"),
            false,
            false,
        ),
        AppUpdateState::Error(err) => (
            format!("Update error: {err}"),
            "Retry Check".to_string(),
            true,
            false,
        ),
    };

    let updates = glass_card_shell()
        .w_full()
        .max_w(px(820.0))
        .p(px(20.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(section_label("UPDATES"))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(text_primary())
                                .child(format!("Vloader v{}", vloader_core::core_version())),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(text_muted())
                                .child(status_text),
                        ),
                )
                .child(
                    glass_capsule(9999.0)
                        .id("update-action-btn")
                        .px(px(16.0))
                        .py(px(7.0))
                        .opacity(if can_check || can_install { 1.0 } else { 0.55 })
                        .when(can_check || can_install, |el| {
                            el.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                if can_install {
                                    this.install_update();
                                } else {
                                    this.check_for_updates(true);
                                }
                                cx.notify();
                            }))
                        })
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(text_primary())
                                .child(btn_label),
                        ),
                ),
        );

    root = root.child(updates);
    root
}

fn section_label(text: &str) -> impl IntoElement {
    div()
        .text_size(px(10.0))
        .text_color(text_muted())
        .child(text.to_string())
}

fn diag_pill(label: &str, ok: bool) -> impl IntoElement {
    glass_capsule(9999.0)
        .px(px(12.0))
        .py(px(5.0))
        .child(
            div()
                .text_size(px(10.5))
                .text_color(if ok { text_primary() } else { text_muted() })
                .child(format!("{} {}", if ok { "●" } else { "○" }, label)),
        )
}
