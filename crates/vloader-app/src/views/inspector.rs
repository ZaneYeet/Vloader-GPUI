use gpui_kit::{
    div, hsla, prelude::FluentBuilder, px, Context, InteractiveElement, IntoElement, MouseButton,
    ParentElement, StatefulInteractiveElement, Styled,
};
use vloader_core::{
    downloader::{compile_playlist_item_request, parse_index_range},
    types::{
        format_duration, DownloadRequest, PlaylistAudioMode, PlaylistMode, PlaylistQuality,
        PlaylistSubMode, VideoOverride,
    },
};
use vloader_glass::{
    circular_glass_button, glass_capsule, glass_sheet, render_image_canvas, text_muted,
    text_primary, text_secondary, uiverse_download_button, vector_icon_canvas, VectorIcon,
};

use crate::state::{AppPage, InspectorState, PlaylistTextField, SingleInspector, VloaderApp};

fn build_override_from_single(si: &SingleInspector, default_container: &str) -> VideoOverride {
    let active_fmt = si
        .info
        .formats
        .iter()
        .find(|f| Some(&f.format_id) == si.selected_video_format_id.as_ref());
    let resolution_label = active_fmt
        .map(|f| f.resolution.clone())
        .unwrap_or_else(|| "Best".to_string());
    let container = if si.audio_only {
        "mp3".to_string()
    } else if si.selected_audio_ids.len() > 1 || !si.selected_subtitles.is_empty() || si.embed_all_subs
    {
        "mkv".to_string()
    } else {
        default_container.to_string()
    };
    VideoOverride {
        title: si.editable_title.clone(),
        audio_only: si.audio_only,
        video_format_id: si.selected_video_format_id.clone(),
        resolution_label,
        audio_format_ids: si.selected_audio_ids.clone(),
        container,
        subtitles: si.selected_subtitles.clone(),
        embed_all_subs: si.embed_all_subs,
        recode_compatible: si.recode_compatible,
        download_thumbnail: si.download_thumbnail,
        embed_chapters: si.embed_chapters,
        sponsorblock: si.sponsorblock,
        skip_intro: si.skip_intro,
        skip_outro: si.skip_outro,
        separate_mp3: si.separate_mp3,
        custom_flags: si.custom_flags.clone(),
    }
}

pub fn render_inspector_modal(app: &VloaderApp, cx: &mut Context<VloaderApp>) -> impl IntoElement {
    let Some(inspector) = &app.inspector else {
        return div().into_any_element();
    };

    let overlay = div()
        .id("inspector-veil")
        .absolute()
        .inset_0()
        .occlude()
        .bg(hsla(0.0, 0.0, 0.0, 0.76))
        .flex()
        .items_center()
        .justify_center()
        .p(px(28.0))
        .on_scroll(|_, _, cx| cx.stop_propagation())
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| cx.stop_propagation());

    match inspector {
        InspectorState::Single(s) => {
            let thumb = app.thumbs.get(&s.info.thumbnail_url).cloned();
            let active_fmt = s
                .info
                .formats
                .iter()
                .find(|f| Some(&f.format_id) == s.selected_video_format_id.as_ref())
                .or_else(|| s.info.formats.first());

            let mkv_locked = s.selected_audio_ids.len() > 1
                || !s.selected_subtitles.is_empty()
                || s.embed_all_subs;
            let effective_container = if mkv_locked {
                "mkv".to_string()
            } else {
                app.settings.default_video_container.clone()
            };

            let mut modal = glass_sheet(24.0)
                .id("single-inspector-modal")
                .w_full()
                .max_w(px(680.0))
                .max_h(px(620.0))
                .overflow_y_scroll()
                .p(px(22.0))
                .flex()
                .flex_col()
                .gap(px(16.0))
                .on_click(|_, _, _| {});

            // Header + Close
            modal = modal.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(text_muted())
                            .child("MEDIA INSPECTOR"),
                    )
                    .child(
                        circular_glass_button(30.0)
                            .id("close-inspector")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.inspector = None;
                                if let Some(pl) = this.stashed_playlist.take() {
                                    this.inspector = Some(InspectorState::Playlist(pl));
                                }
                                cx.notify();
                            }))
                            .child(vector_icon_canvas(VectorIcon::Close, 12.0, text_primary())),
                    ),
            );

            // Hero thumbnail banner
            modal = modal.child(
                div()
                    .w_full()
                    .h(px(180.0))
                    .rounded(px(16.0))
                    .overflow_hidden()
                    .relative()
                    .bg(hsla(0.0, 0.0, 0.04, 1.0))
                    .child(render_image_canvas(thumb, 16.0, false))
                    .child(
                        glass_capsule(9999.0)
                            .absolute()
                            .bottom(px(10.0))
                            .left(px(10.0))
                            .px(px(10.0))
                            .py(px(4.0))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(text_primary())
                                    .child(if s.info.is_live {
                                        "● LIVE".to_string()
                                    } else {
                                        format!(
                                            "{} · {}",
                                            format_duration(s.info.duration_sec),
                                            s.info.channel
                                        )
                                    }),
                            ),
                    ),
            );

            // Editable Title
            modal = modal.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(text_muted())
                            .child("FILENAME TITLE"),
                    )
                    .child(
                        glass_capsule(14.0)
                            .px(px(14.0))
                            .py(px(10.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(text_primary())
                                    .child(s.editable_title.clone()),
                            ),
                    ),
            );

            // Video+Audio vs Audio Only sliding liquid segmented switch
            let thumb_t = s.audio_switch_spring.value.clamp(0.0, 1.0);
            modal = modal.child(
                glass_capsule(9999.0)
                    .relative()
                    .p(px(4.0))
                    .flex()
                    .gap(px(4.0))
                    .child(
                        div()
                            .absolute()
                            .top(px(4.0))
                            .bottom(px(4.0))
                            .left(px(4.0 + thumb_t * 314.0))
                            .w(px(312.0))
                            .rounded(px(9999.0))
                            .bg(hsla(0.0, 0.0, 1.0, 0.16))
                            .border_1()
                            .border_color(hsla(0.0, 0.0, 1.0, 0.24)),
                    )
                    .child(
                        div()
                            .id("mode-video")
                            .flex_1()
                            .py(px(7.0))
                            .rounded(px(9999.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                    si.audio_only = false;
                                    si.audio_switch_spring.set_target(0.0);
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(text_primary())
                                    .child("Video + Audio"),
                            ),
                    )
                    .child(
                        div()
                            .id("mode-audio")
                            .flex_1()
                            .py(px(7.0))
                            .rounded(px(9999.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                    si.audio_only = true;
                                    si.audio_switch_spring.set_target(1.0);
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(text_primary())
                                    .child("Audio Only"),
                            ),
                    ),
            );

            // Active format pills + Format Drawer
            if !s.audio_only {
                let res = active_fmt
                    .map(|f| f.resolution.clone())
                    .unwrap_or_else(|| "Best".into());
                let codec = active_fmt
                    .map(|f| f.vcodec.clone())
                    .unwrap_or_else(|| "auto".into());
                let size_str = active_fmt
                    .map(|f| f.size_display())
                    .unwrap_or_else(|| "Auto".into());

                modal = modal.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(info_pill(&res))
                        .child(info_pill(&effective_container.to_uppercase()))
                        .child(info_pill(&codec))
                        .child(info_pill(&size_str))
                        .child(
                            glass_capsule(9999.0)
                                .id("toggle-format-drawer")
                                .px(px(12.0))
                                .py(px(5.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                        si.format_drawer_open = !si.format_drawer_open;
                                        si.format_drawer_spring.set_target(if si.format_drawer_open {
                                            1.0
                                        } else {
                                            0.0
                                        });
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(text_primary())
                                        .child(if s.format_drawer_open {
                                            "Hide Formats ▴"
                                        } else {
                                            "Change Format ▾"
                                        }),
                                ),
                        ),
                );

                if mkv_locked {
                    modal = modal.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(text_secondary())
                            .child("Container switched to .mkv to accommodate subtitles / multiple audio tracks"),
                    );
                }

                let drawer_t = s.format_drawer_spring.value.clamp(0.0, 1.0);
                if drawer_t > 0.02 {
                    let mut list = div()
                        .id("fmt-drawer-list")
                        .h(px(220.0 * drawer_t))
                        .min_h(px(220.0 * drawer_t))
                        .flex_shrink_0()
                        .opacity(drawer_t)
                        .overflow_y_scroll()
                        .on_scroll(|_, _, cx| cx.stop_propagation())
                        .flex()
                        .flex_col()
                        .gap(px(6.0));
                    for (idx, fmt) in s.info.formats.iter().filter(|f| f.has_video).enumerate() {
                        let fid = fmt.format_id.clone();
                        let selected = s.selected_video_format_id.as_ref() == Some(&fid);
                        list = list.child(
                            glass_capsule(12.0)
                                .id(("fmt-row", idx))
                                .px(px(12.0))
                                .py(px(8.0))
                                .flex()
                                .items_center()
                                .justify_between()
                                .cursor_pointer()
                                .bg(if selected {
                                    hsla(0.0, 0.0, 1.0, 0.16)
                                } else {
                                    hsla(0.0, 0.0, 0.05, 0.72)
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                        si.selected_video_format_id = Some(fid.clone());
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(text_primary())
                                        .child(format!(
                                            "{} · {} · {}fps",
                                            fmt.resolution, fmt.vcodec, fmt.fps as u32
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(text_secondary())
                                        .child(fmt.size_display()),
                                ),
                        );
                    }
                    modal = modal.child(list);
                }
            }

            // Audio Tracks selector
            if !s.info.audio_tracks.is_empty() {
                let mut tracks_row = div().flex().flex_wrap().items_center().gap(px(6.0)).child(
                    div()
                        .text_size(px(9.5))
                        .text_color(text_muted())
                        .child("AUDIO TRACKS:"),
                );
                for (idx, tr) in s.info.audio_tracks.iter().take(8).enumerate() {
                    let fid = tr.format_id.clone();
                    let active = s.selected_audio_ids.contains(&fid);
                    tracks_row = tracks_row.child(
                        glass_capsule(9999.0)
                            .id(("aud-track", idx))
                            .px(px(10.0))
                            .py(px(4.0))
                            .cursor_pointer()
                            .bg(if active {
                                hsla(0.0, 0.0, 1.0, 0.18)
                            } else {
                                hsla(0.0, 0.0, 0.06, 0.72)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                    if let Some(p) = si.selected_audio_ids.iter().position(|x| x == &fid) {
                                        si.selected_audio_ids.remove(p);
                                    } else {
                                        si.selected_audio_ids.push(fid.clone());
                                    }
                                }
                                cx.notify();
                            }))
                            .child(div().text_size(px(10.0)).text_color(text_primary()).child(tr.label.clone())),
                    );
                }
                modal = modal.child(tracks_row);
            }

            // Subtitle Tracks selector
            if !s.info.subtitles.is_empty() {
                let mut subs_row = div().flex().flex_wrap().items_center().gap(px(6.0)).child(
                    div()
                        .text_size(px(9.5))
                        .text_color(text_muted())
                        .child("SUBTITLES:"),
                );
                for (idx, sub) in s.info.subtitles.iter().take(10).enumerate() {
                    let code = sub.language_code.clone();
                    let active = s.selected_subtitles.contains(&code);
                    subs_row = subs_row.child(
                        glass_capsule(9999.0)
                            .id(("sub-track", idx))
                            .px(px(10.0))
                            .py(px(4.0))
                            .cursor_pointer()
                            .bg(if active {
                                hsla(0.0, 0.0, 1.0, 0.18)
                            } else {
                                hsla(0.0, 0.0, 0.06, 0.72)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                    if let Some(p) = si.selected_subtitles.iter().position(|x| x == &code) {
                                        si.selected_subtitles.remove(p);
                                    } else {
                                        si.selected_subtitles.push(code.clone());
                                    }
                                }
                                cx.notify();
                            }))
                            .child(div().text_size(px(10.0)).text_color(text_primary()).child(sub.language.clone())),
                    );
                }
                modal = modal.child(subs_row);
            }

            // Options toggles
            let instant_thumb_title = s.editable_title.clone();
            let instant_thumb_url = s.info.thumbnail_url.clone();
            modal = modal.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(toggle_chip("recode-toggle", "Recode Compatible", s.recode_compatible, cx.listener(|this, _, _, cx| {
                        if let Some(InspectorState::Single(si)) = &mut this.inspector {
                            si.recode_compatible = !si.recode_compatible;
                        }
                        cx.notify();
                    })))
                    .child(toggle_chip("thumb-toggle", "Embed Thumbnail", s.download_thumbnail, cx.listener(|this, _, _, cx| {
                        if let Some(InspectorState::Single(si)) = &mut this.inspector {
                            si.download_thumbnail = !si.download_thumbnail;
                        }
                        cx.notify();
                    })))
                    .child(toggle_chip("chapters-toggle", "Embed Chapters", s.embed_chapters, cx.listener(|this, _, _, cx| {
                        if let Some(InspectorState::Single(si)) = &mut this.inspector {
                            si.embed_chapters = !si.embed_chapters;
                        }
                        cx.notify();
                    })))
                    .child(toggle_chip("sb-toggle", "SponsorBlock", s.sponsorblock, cx.listener(|this, _, _, cx| {
                        if let Some(InspectorState::Single(si)) = &mut this.inspector {
                            si.sponsorblock = !si.sponsorblock;
                        }
                        cx.notify();
                    })))
                    .child(toggle_chip("intro-toggle", "Skip Intro", s.skip_intro, cx.listener(|this, _, _, cx| {
                        if let Some(InspectorState::Single(si)) = &mut this.inspector {
                            si.skip_intro = !si.skip_intro;
                        }
                        cx.notify();
                    })))
                    .child(toggle_chip("outro-toggle", "Skip Outro", s.skip_outro, cx.listener(|this, _, _, cx| {
                        if let Some(InspectorState::Single(si)) = &mut this.inspector {
                            si.skip_outro = !si.skip_outro;
                        }
                        cx.notify();
                    })))
                    .child(
                        glass_capsule(9999.0)
                            .id("inspector-save-thumb-now")
                            .px(px(12.0))
                            .py(px(6.0))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.download_thumbnail_now(&instant_thumb_title, &instant_thumb_url);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(text_primary())
                                    .child("Save Thumbnail Now"),
                            ),
                    )
                    .child(toggle_chip("mp3-toggle", "Separate MP3", s.separate_mp3, cx.listener(|this, _, _, cx| {
                        if let Some(InspectorState::Single(si)) = &mut this.inspector {
                            si.separate_mp3 = !si.separate_mp3;
                        }
                        cx.notify();
                    })))
                    .child(
                        glass_capsule(9999.0)
                            .id("toggle-embed-subs-menu")
                            .px(px(12.0))
                            .py(px(6.0))
                            .cursor_pointer()
                            .bg(if s.embed_subs_menu_open || s.embed_all_subs || !s.selected_subtitles.is_empty() {
                                hsla(0.0, 0.0, 1.0, 0.18)
                            } else {
                                hsla(0.0, 0.0, 0.06, 0.72)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                    si.embed_subs_menu_open = !si.embed_subs_menu_open;
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(text_primary())
                                    .child(if s.embed_subs_menu_open {
                                        "Embed Subtitles ▴"
                                    } else {
                                        "Embed Subtitles ▾"
                                    }),
                            ),
                    )
                    .child(
                        glass_capsule(9999.0)
                            .id("toggle-transcript-menu")
                            .px(px(12.0))
                            .py(px(6.0))
                            .cursor_pointer()
                            .bg(if s.transcript_menu_open {
                                hsla(0.0, 0.0, 1.0, 0.18)
                            } else {
                                hsla(0.0, 0.0, 0.06, 0.72)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                    si.transcript_menu_open = !si.transcript_menu_open;
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(text_primary())
                                    .child(if s.transcript_menu_open {
                                        "Extract Transcript ▴"
                                    } else {
                                        "Extract Transcript ▾"
                                    }),
                            ),
                    ),
            );

            // Embed Subtitles Language Menu (English default when available, plus other languages)
            if s.embed_subs_menu_open {
                let mut es_box = glass_capsule(16.0)
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0));

                if s.info.subtitles.is_empty() {
                    es_box = es_box.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(text_muted())
                            .child("No subtitles available for this video"),
                    );
                } else {
                    let mut ordered = s.info.subtitles.clone();
                    ordered.sort_by_key(|sub| {
                        let c = sub.language_code.to_ascii_lowercase();
                        if c == "en" || c.starts_with("en-") {
                            0
                        } else {
                            1
                        }
                    });
                    let mut lang_row = div().flex().flex_wrap().items_center().gap(px(6.0)).child(
                        div()
                            .text_size(px(10.0))
                            .text_color(text_muted())
                            .child("SUBTITLE LANGUAGES:"),
                    );
                    for (eidx, sub) in ordered.iter().take(12).enumerate() {
                        let code = sub.language_code.clone();
                        let active = s.selected_subtitles.contains(&code);
                        lang_row = lang_row.child(
                            glass_capsule(9999.0)
                                .id(("embed-sub-lang", eidx))
                                .px(px(9.0))
                                .py(px(3.0))
                                .cursor_pointer()
                                .bg(if active {
                                    hsla(0.0, 0.0, 1.0, 0.20)
                                } else {
                                    hsla(0.0, 0.0, 0.05, 0.72)
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                        if let Some(p) =
                                            si.selected_subtitles.iter().position(|x| x == &code)
                                        {
                                            si.selected_subtitles.remove(p);
                                        } else {
                                            si.selected_subtitles.push(code.clone());
                                        }
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(text_primary())
                                        .child(sub.language.clone()),
                                ),
                        );
                    }
                    es_box = es_box.child(lang_row);
                }
                modal = modal.child(es_box);
            }

            // Extract Transcript Menu
            if s.transcript_menu_open {
                let tr_url = s.info.url.clone();
                let tr_title = s.editable_title.clone();
                let tr_lang = s.transcript_lang.clone();
                let tr_fmt = s.transcript_format.clone();
                let tr_strip = s.transcript_strip_timecodes;
                let mut tr_box = glass_capsule(16.0)
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0));

                let mut fmt_row = div().flex().items_center().gap(px(8.0)).child(
                    div()
                        .text_size(px(10.0))
                        .text_color(text_muted())
                        .child("FORMAT:"),
                );
                for (fidx, fmt) in ["srt", "vtt", "txt"].iter().enumerate() {
                    let active = s.transcript_format.eq_ignore_ascii_case(fmt);
                    let fmt_s = (*fmt).to_string();
                    fmt_row = fmt_row.child(
                        glass_capsule(9999.0)
                            .id(("tr-fmt", fidx))
                            .px(px(10.0))
                            .py(px(4.0))
                            .cursor_pointer()
                            .bg(if active {
                                hsla(0.0, 0.0, 1.0, 0.20)
                            } else {
                                hsla(0.0, 0.0, 0.05, 0.72)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                    si.transcript_format = fmt_s.clone();
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(text_primary())
                                    .child(fmt.to_uppercase()),
                            ),
                    );
                }
                tr_box = tr_box.child(fmt_row);

                if !s.info.subtitles.is_empty() {
                    let mut lang_row = div().flex().flex_wrap().items_center().gap(px(6.0)).child(
                        div()
                            .text_size(px(10.0))
                            .text_color(text_muted())
                            .child("LANGUAGE:"),
                    );
                    for (lidx, sub) in s.info.subtitles.iter().take(8).enumerate() {
                        let code = sub.language_code.clone();
                        let active = s.transcript_lang == code;
                        lang_row = lang_row.child(
                            glass_capsule(9999.0)
                                .id(("tr-lang", lidx))
                                .px(px(9.0))
                                .py(px(3.0))
                                .cursor_pointer()
                                .bg(if active {
                                    hsla(0.0, 0.0, 1.0, 0.20)
                                } else {
                                    hsla(0.0, 0.0, 0.05, 0.72)
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                        si.transcript_lang = code.clone();
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(text_primary())
                                        .child(sub.language.clone()),
                                ),
                        );
                    }
                    tr_box = tr_box.child(lang_row);
                }

                tr_box = tr_box.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(toggle_chip(
                            "tr-strip-tc",
                            "Strip Timecodes",
                            s.transcript_strip_timecodes,
                            cx.listener(|this, _, _, cx| {
                                if let Some(InspectorState::Single(si)) = &mut this.inspector {
                                    si.transcript_strip_timecodes = !si.transcript_strip_timecodes;
                                }
                                cx.notify();
                            }),
                        ))
                        .child(
                            glass_capsule(9999.0)
                                .id("tr-extract-go")
                                .px(px(16.0))
                                .py(px(6.0))
                                .bg(hsla(0.0, 0.0, 1.0, 0.90))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.extract_transcript_now(
                                        tr_url.clone(),
                                        tr_title.clone(),
                                        tr_lang.clone(),
                                        tr_fmt.clone(),
                                        tr_strip,
                                    );
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(hsla(0.0, 0.0, 0.0, 1.0))
                                        .child(if s.transcript_extracting {
                                            "Extracting..."
                                        } else {
                                            "Extract"
                                        }),
                                ),
                        ),
                );
                modal = modal.child(tr_box);
            }

            // Primary CTA (Override Mode vs Single Download Mode)
            if let Some(ov_target) = &s.override_target {
                let target_id = ov_target.playlist_item_id.clone();
                let sel_count = ov_target.selected_count;
                modal = modal.child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(10.0))
                        .pt(px(4.0))
                        .child(
                            glass_capsule(9999.0)
                                .id("apply-all-selected-btn")
                                .px(px(18.0))
                                .py(px(10.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(InspectorState::Single(si)) = this.inspector.take() {
                                        let ov = build_override_from_single(
                                            &si,
                                            &this.settings.default_video_container,
                                        );
                                        if let Some(mut pl) = this.stashed_playlist.take() {
                                            let ids: Vec<String> =
                                                pl.selected_ids.iter().cloned().collect();
                                            for id in ids {
                                                let mut item_ov = ov.clone();
                                                if let Some(it) = pl
                                                    .info
                                                    .playlist_items
                                                    .iter()
                                                    .find(|x| x.id == id)
                                                {
                                                    item_ov.title = it.title.clone();
                                                }
                                                pl.overrides.insert(id, item_ov);
                                            }
                                            this.inspector = Some(InspectorState::Playlist(pl));
                                        }
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(text_primary())
                                        .child(format!("Apply to All Selected ({sel_count})")),
                                ),
                        )
                        .child(
                            glass_capsule(9999.0)
                                .id("save-override-btn")
                                .px(px(22.0))
                                .py(px(10.0))
                                .bg(hsla(0.0, 0.0, 1.0, 0.92))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(InspectorState::Single(si)) = this.inspector.take() {
                                        let ov = build_override_from_single(
                                            &si,
                                            &this.settings.default_video_container,
                                        );
                                        if let Some(mut pl) = this.stashed_playlist.take() {
                                            pl.overrides.insert(target_id.clone(), ov);
                                            this.inspector = Some(InspectorState::Playlist(pl));
                                        }
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(hsla(0.0, 0.0, 0.0, 1.0))
                                        .child("Save Override"),
                                ),
                        ),
                );
            } else {
                let dl_hover_t = app
                    .dl_hover_springs
                    .get("start-download-btn")
                    .map(|s| s.value)
                    .unwrap_or(0.0);
                modal = modal.child(
                    div().flex().justify_end().pt(px(4.0)).child(
                        uiverse_download_button("start-download-btn", "Download Now", dl_hover_t, false)
                            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                if *hovered {
                                    this.hovered_dl_id = Some("start-download-btn".to_string());
                                    this.dl_hover_springs
                                        .entry("start-download-btn".to_string())
                                        .or_insert_with(|| {
                                            vloader_glass::Spring::new(0.0, vloader_glass::SpringConfig::SNAPPY)
                                        });
                                } else if this.hovered_dl_id.as_deref() == Some("start-download-btn") {
                                    this.hovered_dl_id = None;
                                }
                                cx.notify();
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(InspectorState::Single(si)) = this.inspector.take() {
                                    let fmt_obj = si.info.formats.iter().find(|f| {
                                        Some(&f.format_id) == si.selected_video_format_id.as_ref()
                                    });
                                    let needs_aac = !si.audio_only
                                        && this.settings.default_video_container == "mp4"
                                        && fmt_obj
                                            .map(|f| {
                                                f.vcodec.contains("vp9") || f.vcodec.contains("av01")
                                            })
                                            .unwrap_or(false);
                                    let req = DownloadRequest {
                                        id: uuid::Uuid::new_v4().to_string(),
                                        title: si.editable_title,
                                        url: si.info.url,
                                        thumbnail_url: si.info.thumbnail_url,
                                        channel: si.info.channel,
                                        duration_sec: si.info.duration_sec,
                                        output_dir: this.settings.download_dir.clone(),
                                        video_format_id: si.selected_video_format_id,
                                        audio_format_ids: si.selected_audio_ids,
                                        container: if this.settings.default_video_container.is_empty()
                                        {
                                            "mp4".into()
                                        } else {
                                            this.settings.default_video_container.clone()
                                        },
                                        audio_only: si.audio_only,
                                        audio_only_format: this.settings.default_audio_format.clone(),
                                        subtitles: si.selected_subtitles,
                                        embed_all_subs: si.embed_all_subs,
                                        recode_compatible: si.recode_compatible,
                                        download_thumbnail: si.download_thumbnail,
                                        embed_chapters: si.embed_chapters,
                                        sponsorblock: si.sponsorblock,
                                        skip_intro: si.skip_intro,
                                        skip_outro: si.skip_outro,
                                        separate_mp3: si.separate_mp3,
                                        custom_flags: si.custom_flags,
                                        is_batch: false,
                                        is_live: si.info.is_live,
                                        is_hls_or_dash: fmt_obj
                                            .map(|f| f.is_hls_or_dash)
                                            .unwrap_or(false),
                                        needs_aac_transcode: needs_aac,
                                        format_selector_override: None,
                                        format_sort_override: None,
                                        audio_multistreams: false,
                                        include_auto_subs_fallback: true,
                                    };
                                    this.enqueue_download(req);
                                    this.switch_page(AppPage::Downloads);
                                }
                                cx.notify();
                            })),
                    ),
                );
            }

            overlay.child(modal).into_any_element()
        }
        InspectorState::Playlist(p) => {
            let total_count = p.info.playlist_items.len();
            let selected_count = p.selected_ids.len();
            let custom_count = p
                .selected_ids
                .iter()
                .filter(|id| p.overrides.contains_key(*id))
                .count();
            let parsed_range = parse_index_range(&p.filter_or_range, total_count);
            let filter_low = p.filter_or_range.trim().to_ascii_lowercase();
            let global_badge = p.global.summary_badge();
            let mkv_locked = p.global.mode == PlaylistMode::VideoAudio
                && (p.global.is_multi_audio() || p.global.subtitles != PlaylistSubMode::None);

            // Sticky Header + Scrollable Row List + Sticky Footer
            let mut modal = glass_sheet(24.0)
                .id("playlist-inspector-modal")
                .w_full()
                .max_w(px(900.0))
                .h(px(660.0))
                .p(px(20.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .on_click(|_, _, _| {});

            // 1. Sticky Top Header
            modal = modal.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(text_muted())
                                    .child(format!("PLAYLIST COMMAND DECK · {total_count} ITEMS")),
                            )
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .italic()
                                    .font_family("Georgia")
                                    .text_color(text_primary())
                                    .max_w(px(740.0))
                                    .truncate()
                                    .child(p.info.title.clone()),
                            ),
                    )
                    .child(
                        circular_glass_button(30.0)
                            .id("close-pl-inspector")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.inspector = None;
                                this.stashed_playlist = None;
                                cx.notify();
                            }))
                            .child(vector_icon_canvas(VectorIcon::Close, 12.0, text_primary())),
                    ),
            );

            // 2. Sticky Global Command Deck
            let mut deck = glass_capsule(16.0)
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(8.0));

            // Row A: Mode + Quality + Container
            let mut row_a = div().flex().flex_wrap().items_center().gap(px(8.0));
            for (midx, (m, lbl)) in [
                (PlaylistMode::VideoAudio, "Video+Audio"),
                (PlaylistMode::AudioOnly, "Audio Only"),
            ]
            .into_iter()
            .enumerate()
            {
                let active = p.global.mode == m;
                row_a = row_a.child(
                    glass_capsule(9999.0)
                        .id(("pl-mode", midx))
                        .px(px(10.0))
                        .py(px(4.0))
                        .cursor_pointer()
                        .bg(if active {
                            hsla(0.0, 0.0, 1.0, 0.20)
                        } else {
                            hsla(0.0, 0.0, 0.05, 0.72)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.global.mode = m;
                            }
                            cx.notify();
                        }))
                        .child(div().text_size(px(10.0)).text_color(text_primary()).child(lbl)),
                );
            }

            if p.global.mode == PlaylistMode::VideoAudio {
                row_a = row_a.child(div().text_size(px(10.0)).text_color(text_muted()).child("|"));
                for (qidx, q) in [
                    PlaylistQuality::Best,
                    PlaylistQuality::Max2160p,
                    PlaylistQuality::Max1440p,
                    PlaylistQuality::Max1080p,
                    PlaylistQuality::Max720p,
                    PlaylistQuality::Max480p,
                ]
                .into_iter()
                .enumerate()
                {
                    let active = p.global.quality == q;
                    row_a = row_a.child(
                        glass_capsule(9999.0)
                            .id(("pl-qual", qidx))
                            .px(px(9.0))
                            .py(px(4.0))
                            .cursor_pointer()
                            .bg(if active {
                                hsla(0.0, 0.0, 1.0, 0.20)
                            } else {
                                hsla(0.0, 0.0, 0.05, 0.72)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                    pl.global.quality = q;
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(text_primary())
                                    .child(q.label()),
                            ),
                    );
                }
            }

            row_a = row_a.child(div().text_size(px(10.0)).text_color(text_muted()).child("|"));
            let containers = if p.global.mode == PlaylistMode::AudioOnly {
                ["mp3", "m4a", "opus"]
            } else {
                ["mp4", "mkv", "webm"]
            };
            for (cidx, c) in containers.into_iter().enumerate() {
                let eff = p.global.effective_container();
                let active = eff.eq_ignore_ascii_case(c);
                let c_str = c.to_string();
                let is_aud = p.global.mode == PlaylistMode::AudioOnly;
                row_a = row_a.child(
                    glass_capsule(9999.0)
                        .id(("pl-cont", cidx))
                        .px(px(9.0))
                        .py(px(4.0))
                        .cursor_pointer()
                        .bg(if active {
                            hsla(0.0, 0.0, 1.0, 0.20)
                        } else {
                            hsla(0.0, 0.0, 0.05, 0.72)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                if is_aud {
                                    pl.global.audio_format = c_str.clone();
                                } else {
                                    pl.global.container = c_str.clone();
                                }
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(text_primary())
                                .child(c.to_uppercase()),
                        ),
                );
            }
            deck = deck.child(row_a);

            // Row B: Audio Tracks + Subtitles + More Global Options toggle
            let mut row_b = div().flex().flex_wrap().items_center().gap(px(8.0));
            row_b = row_b.child(
                div()
                    .text_size(px(9.5))
                    .text_color(text_muted())
                    .child("AUDIO:"),
            );
            for (aidx, (mode, lbl)) in [
                (PlaylistAudioMode::DefaultBest, "Best"),
                (PlaylistAudioMode::AllAvailable, "All Tracks"),
                (
                    PlaylistAudioMode::PreferredLanguages(parse_lang_csv(&p.audio_lang_input)),
                    "Langs",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let active = matches!(
                    (&p.global.audio_tracks, aidx),
                    (PlaylistAudioMode::DefaultBest, 0)
                        | (PlaylistAudioMode::AllAvailable, 1)
                        | (PlaylistAudioMode::PreferredLanguages(_), 2)
                );
                row_b = row_b.child(
                    glass_capsule(9999.0)
                        .id(("pl-aud-mode", aidx))
                        .px(px(9.0))
                        .py(px(3.0))
                        .cursor_pointer()
                        .bg(if active {
                            hsla(0.0, 0.0, 1.0, 0.20)
                        } else {
                            hsla(0.0, 0.0, 0.05, 0.72)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.global.audio_tracks = mode.clone();
                                if aidx == 2 {
                                    pl.active_text_field = Some(PlaylistTextField::AudioLangs);
                                }
                            }
                            cx.notify();
                        }))
                        .child(div().text_size(px(10.0)).text_color(text_primary()).child(lbl)),
                );
            }
            if matches!(p.global.audio_tracks, PlaylistAudioMode::PreferredLanguages(_)) {
                let focused = p.active_text_field == Some(PlaylistTextField::AudioLangs);
                row_b = row_b.child(
                    glass_capsule(9999.0)
                        .id("pl-aud-langs-input")
                        .px(px(10.0))
                        .py(px(3.0))
                        .min_w(px(76.0))
                        .border_color(if focused {
                            hsla(0.0, 0.0, 1.0, 0.5)
                        } else {
                            hsla(0.0, 0.0, 1.0, 0.14)
                        })
                        .cursor_text()
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.active_text_field = Some(PlaylistTextField::AudioLangs);
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(if p.audio_lang_input.is_empty() {
                                    text_muted()
                                } else {
                                    text_primary()
                                })
                                .child(if p.audio_lang_input.is_empty() {
                                    "en, hi".to_string()
                                } else {
                                    p.audio_lang_input.clone()
                                }),
                        ),
                );
            }

            row_b = row_b.child(
                div()
                    .text_size(px(9.5))
                    .text_color(text_muted())
                    .child("SUBS:"),
            );
            for (sidx, (smode, lbl)) in [
                (PlaylistSubMode::None, "None"),
                (PlaylistSubMode::English, "EN"),
                (
                    PlaylistSubMode::PreferredLanguages(parse_lang_csv(&p.sub_lang_input)),
                    "Langs",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let active = matches!(
                    (&p.global.subtitles, sidx),
                    (PlaylistSubMode::None, 0)
                        | (PlaylistSubMode::English, 1)
                        | (PlaylistSubMode::PreferredLanguages(_), 2)
                );
                row_b = row_b.child(
                    glass_capsule(9999.0)
                        .id(("pl-sub-mode", sidx))
                        .px(px(9.0))
                        .py(px(3.0))
                        .cursor_pointer()
                        .bg(if active {
                            hsla(0.0, 0.0, 1.0, 0.20)
                        } else {
                            hsla(0.0, 0.0, 0.05, 0.72)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.global.subtitles = smode.clone();
                                if sidx == 2 {
                                    pl.active_text_field = Some(PlaylistTextField::SubLangs);
                                }
                            }
                            cx.notify();
                        }))
                        .child(div().text_size(px(10.0)).text_color(text_primary()).child(lbl)),
                );
            }
            if matches!(p.global.subtitles, PlaylistSubMode::PreferredLanguages(_)) {
                let focused = p.active_text_field == Some(PlaylistTextField::SubLangs);
                row_b = row_b.child(
                    glass_capsule(9999.0)
                        .id("pl-sub-langs-input")
                        .px(px(10.0))
                        .py(px(3.0))
                        .min_w(px(76.0))
                        .border_color(if focused {
                            hsla(0.0, 0.0, 1.0, 0.5)
                        } else {
                            hsla(0.0, 0.0, 1.0, 0.14)
                        })
                        .cursor_text()
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.active_text_field = Some(PlaylistTextField::SubLangs);
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(if p.sub_lang_input.is_empty() {
                                    text_muted()
                                } else {
                                    text_primary()
                                })
                                .child(if p.sub_lang_input.is_empty() {
                                    "en, ja".to_string()
                                } else {
                                    p.sub_lang_input.clone()
                                }),
                        ),
                );
            }

            row_b = row_b.child(
                glass_capsule(9999.0)
                    .id("pl-more-opts-toggle")
                    .px(px(10.0))
                    .py(px(3.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                            pl.more_options_open = !pl.more_options_open;
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(text_secondary())
                            .child(if p.more_options_open {
                                "More Global Options ▴"
                            } else {
                                "More Global Options ▾"
                            }),
                    ),
            );
            deck = deck.child(row_b);

            if mkv_locked {
                deck = deck.child(
                    div()
                        .text_size(px(10.0))
                        .text_color(text_secondary())
                        .child("Multi-audio / subtitles auto-switched container to MKV"),
                );
            }

            if p.more_options_open {
                let flags_focused = p.active_text_field == Some(PlaylistTextField::CustomFlags);
                deck = deck.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .pt(px(2.0))
                        .child(toggle_chip("pl-recode", "Compatible Codec", p.global.recode_compatible, cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.global.recode_compatible = !pl.global.recode_compatible;
                            }
                            cx.notify();
                        })))
                        .child(toggle_chip("pl-autosubs", "Auto-Subs Fallback", p.global.include_auto_subs_fallback, cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.global.include_auto_subs_fallback = !pl.global.include_auto_subs_fallback;
                            }
                            cx.notify();
                        })))
                        .child(toggle_chip("pl-thumb", "Embed Thumbnail", p.global.download_thumbnail, cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.global.download_thumbnail = !pl.global.download_thumbnail;
                            }
                            cx.notify();
                        })))
                        .child(toggle_chip("pl-chap", "Embed Chapters", p.global.embed_chapters, cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.global.embed_chapters = !pl.global.embed_chapters;
                            }
                            cx.notify();
                        })))
                        .child(toggle_chip("pl-sb", "SponsorBlock", p.global.sponsorblock, cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.global.sponsorblock = !pl.global.sponsorblock;
                            }
                            cx.notify();
                        })))
                        .child(toggle_chip("pl-intro", "Skip Intro", p.global.skip_intro, cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.global.skip_intro = !pl.global.skip_intro;
                            }
                            cx.notify();
                        })))
                        .child(toggle_chip("pl-outro", "Skip Outro", p.global.skip_outro, cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.global.skip_outro = !pl.global.skip_outro;
                            }
                            cx.notify();
                        })))
                        .child(toggle_chip("pl-mp3", "Separate MP3", p.global.separate_mp3, cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.global.separate_mp3 = !pl.global.separate_mp3;
                            }
                            cx.notify();
                        })))
                        .child(
                            glass_capsule(9999.0)
                                .id("pl-custom-flags-input")
                                .px(px(10.0))
                                .py(px(4.0))
                                .min_w(px(160.0))
                                .border_color(if flags_focused {
                                    hsla(0.0, 0.0, 1.0, 0.5)
                                } else {
                                    hsla(0.0, 0.0, 1.0, 0.14)
                                })
                                .cursor_text()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                        pl.active_text_field = Some(PlaylistTextField::CustomFlags);
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_family("Consolas")
                                        .text_color(if p.global.custom_flags.is_empty() {
                                            text_muted()
                                        } else {
                                            text_primary()
                                        })
                                        .child(if p.global.custom_flags.is_empty() {
                                            "Custom yt-dlp flags...".to_string()
                                        } else {
                                            p.global.custom_flags.clone()
                                        }),
                                ),
                        ),
                );
            }
            modal = modal.child(deck);

            // 3. Selection Toolbar (Quick Pills + Filter/Range Input)
            let filter_focused = p.active_text_field == Some(PlaylistTextField::FilterOrRange);
            let mut sel_bar = div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .child(small_action_pill("pl-sel-all", "Select All", cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                for it in &pl.info.playlist_items {
                                    if !it.is_unavailable {
                                        pl.selected_ids.insert(it.id.clone());
                                    }
                                }
                            }
                            cx.notify();
                        })))
                        .child(small_action_pill("pl-desel-all", "Deselect All", cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.selected_ids.clear();
                            }
                            cx.notify();
                        })))
                        .child(small_action_pill("pl-invert", "Invert", cx.listener(|this, _, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                for it in &pl.info.playlist_items {
                                    if it.is_unavailable {
                                        continue;
                                    }
                                    if !pl.selected_ids.remove(&it.id) {
                                        pl.selected_ids.insert(it.id.clone());
                                    }
                                }
                            }
                            cx.notify();
                        })))
                        .when(parsed_range.is_none() && !filter_low.is_empty(), |el| {
                            el.child(small_action_pill("pl-sel-filt", "Select Filtered", cx.listener(|this, _, _, cx| {
                                if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                    let fl = pl.filter_or_range.trim().to_ascii_lowercase();
                                    for it in &pl.info.playlist_items {
                                        if !it.is_unavailable && it.title.to_ascii_lowercase().contains(&fl) {
                                            pl.selected_ids.insert(it.id.clone());
                                        }
                                    }
                                }
                                cx.notify();
                            })))
                            .child(small_action_pill("pl-desel-filt", "Deselect Filtered", cx.listener(|this, _, _, cx| {
                                if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                    let fl = pl.filter_or_range.trim().to_ascii_lowercase();
                                    for it in &pl.info.playlist_items {
                                        if it.title.to_ascii_lowercase().contains(&fl) {
                                            pl.selected_ids.remove(&it.id);
                                        }
                                    }
                                }
                                cx.notify();
                            })))
                        }),
                );

            let mut range_box = div().flex().items_center().gap(px(6.0)).child(
                glass_capsule(9999.0)
                    .id("pl-filter-range-input")
                    .w(px(260.0))
                    .px(px(12.0))
                    .py(px(5.0))
                    .border_color(if filter_focused {
                        hsla(0.0, 0.0, 1.0, 0.52)
                    } else {
                        hsla(0.0, 0.0, 1.0, 0.14)
                    })
                    .cursor_text()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                            pl.active_text_field = Some(PlaylistTextField::FilterOrRange);
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(if p.filter_or_range.is_empty() {
                                text_muted()
                            } else {
                                text_primary()
                            })
                            .truncate()
                            .child(if p.filter_or_range.is_empty() {
                                "Filter title or range (1-12, 15)".to_string()
                            } else {
                                p.filter_or_range.clone()
                            }),
                    ),
            );
            if let Some(indices) = parsed_range {
                let idx_sel = indices.clone();
                let idx_only = indices.clone();
                let idx_desel = indices;
                range_box = range_box
                    .child(small_action_pill("pl-range-only", "Only Range", cx.listener(move |this, _, _, cx| {
                        if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                            pl.selected_ids.clear();
                            for i in &idx_only {
                                if let Some(it) = pl.info.playlist_items.get(*i) {
                                    if !it.is_unavailable {
                                        pl.selected_ids.insert(it.id.clone());
                                    }
                                }
                            }
                        }
                        cx.notify();
                    })))
                    .child(small_action_pill("pl-range-sel", "Select Range", cx.listener(move |this, _, _, cx| {
                        if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                            for i in &idx_sel {
                                if let Some(it) = pl.info.playlist_items.get(*i) {
                                    if !it.is_unavailable {
                                        pl.selected_ids.insert(it.id.clone());
                                    }
                                }
                            }
                        }
                        cx.notify();
                    })))
                    .child(small_action_pill("pl-range-desel", "Deselect Range", cx.listener(move |this, _, _, cx| {
                        if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                            for i in &idx_desel {
                                if let Some(it) = pl.info.playlist_items.get(*i) {
                                    pl.selected_ids.remove(&it.id);
                                }
                            }
                        }
                        cx.notify();
                    })));
            }
            sel_bar = sel_bar.child(range_box);
            modal = modal.child(sel_bar);

            // 4. Scrollable Playlist Items
            let mut list = div()
                .id("pl-items-list")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(6.0));
            let is_range_mode = parse_index_range(&p.filter_or_range, total_count).is_some();
            for (idx, item) in p.info.playlist_items.iter().enumerate() {
                if !is_range_mode
                    && !filter_low.is_empty()
                    && !item.title.to_ascii_lowercase().contains(&filter_low)
                {
                    continue;
                }
                let checked = p.selected_ids.contains(&item.id);
                let is_focused = p.focused_row_index == Some(idx);
                let ov_badge = p.overrides.get(&item.id).map(|ov| ov.summary_badge());
                let item_id_cb = item.id.clone();
                let item_id_drag = item.id.clone();
                let item_id_reset = item.id.clone();
                let item_id_inspect = item.id.clone();
                let item_url_inspect = item.url.clone();
                let unavail = item.is_unavailable;

                let mut row = glass_capsule(14.0)
                    .id(("pl-item", idx))
                    .px(px(12.0))
                    .py(px(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .opacity(if unavail { 0.42 } else { 1.0 })
                    .border_color(if is_focused {
                        hsla(0.0, 0.0, 1.0, 0.42)
                    } else {
                        hsla(0.0, 0.0, 1.0, 0.12)
                    })
                    .when(!unavail, |el| {
                        el.on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                            if *hovered {
                                if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                    if let Some(paint) = pl.drag_paint_state {
                                        if paint {
                                            pl.selected_ids.insert(item_id_drag.clone());
                                        } else {
                                            pl.selected_ids.remove(&item_id_drag);
                                        }
                                        pl.last_interacted_index = Some(idx);
                                        cx.notify();
                                    }
                                }
                            }
                        }))
                    });

                // Left: Checkbox + Index + Title
                let mut cb = div()
                    .id(("pl-cb", idx))
                    .w(px(18.0))
                    .h(px(18.0))
                    .rounded(px(5.0))
                    .border_1()
                    .border_color(if checked {
                        hsla(0.0, 0.0, 1.0, 0.9)
                    } else {
                        hsla(0.0, 0.0, 1.0, 0.3)
                    })
                    .bg(if checked {
                        hsla(0.0, 0.0, 1.0, 0.88)
                    } else {
                        hsla(0.0, 0.0, 0.0, 0.0)
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(hsla(0.0, 0.0, 0.0, 1.0))
                            .child(if checked { "✓" } else { "" }),
                    );

                if !unavail {
                    cb = cb.cursor_pointer().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                            if let Some(InspectorState::Playlist(pl)) = &mut this.inspector {
                                pl.active_text_field = None;
                                pl.focused_row_index = Some(idx);
                                let new_state = !pl.selected_ids.contains(&item_id_cb);
                                if ev.modifiers.shift {
                                    let anchor = pl.last_interacted_index.unwrap_or(idx);
                                    let lo = anchor.min(idx);
                                    let hi = anchor.max(idx);
                                    for i in lo..=hi {
                                        if let Some(it) = pl.info.playlist_items.get(i) {
                                            if !it.is_unavailable {
                                                if new_state {
                                                    pl.selected_ids.insert(it.id.clone());
                                                } else {
                                                    pl.selected_ids.remove(&it.id);
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    if new_state {
                                        pl.selected_ids.insert(item_id_cb.clone());
                                    } else {
                                        pl.selected_ids.remove(&item_id_cb);
                                    }
                                    pl.drag_paint_state = Some(new_state);
                                }
                                pl.last_interacted_index = Some(idx);
                            }
                            cx.notify();
                        }),
                    );
                }

                row = row
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .flex_1()
                            .child(cb)
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(text_primary())
                                    .max_w(px(360.0))
                                    .truncate()
                                    .child(format!("{}. {}", item.index, item.title)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                glass_capsule(9999.0)
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .child(
                                        div()
                                            .text_size(px(9.5))
                                            .text_color(if ov_badge.is_some() {
                                                text_primary()
                                            } else {
                                                text_muted()
                                            })
                                            .child(
                                                ov_badge
                                                    .clone()
                                                    .unwrap_or_else(|| global_badge.clone()),
                                            ),
                                    ),
                            )
                            .when(ov_badge.is_some(), |el| {
                                el.child(small_action_pill(
                                    ("pl-reset", idx),
                                    "Reset",
                                    cx.listener(move |this, _, _, cx| {
                                        if let Some(InspectorState::Playlist(pl)) =
                                            &mut this.inspector
                                        {
                                            pl.overrides.remove(&item_id_reset);
                                        }
                                        cx.notify();
                                    }),
                                ))
                            })
                            .when(!unavail, |el| {
                                el.child(small_action_pill(
                                    ("pl-inspect-row", idx),
                                    "Inspect",
                                    cx.listener(move |this, _, _, cx| {
                                        this.inspect_playlist_item(
                                            item_id_inspect.clone(),
                                            item_url_inspect.clone(),
                                        );
                                        cx.notify();
                                    }),
                                ))
                            })
                            .child(
                                div()
                                    .w(px(40.0))
                                    .text_right()
                                    .text_size(px(10.0))
                                    .text_color(text_muted())
                                    .child(format_duration(item.duration_sec)),
                            ),
                    );
                list = list.child(row);
            }
            modal = modal.child(list);

            // 5. Sticky Bottom Action Footer
            modal = modal.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt(px(4.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(text_secondary())
                            .child(format!(
                                "{selected_count} of {total_count} selected · {custom_count} custom"
                            )),
                    )
                    .child({
                        let dl_hover_t = app
                            .dl_hover_springs
                            .get("pl-download-all")
                            .map(|s| s.value)
                            .unwrap_or(0.0);
                        uiverse_download_button(
                            "pl-download-all",
                            format!("Download Selected ({selected_count})"),
                            dl_hover_t,
                            false,
                        )
                        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                            if *hovered {
                                this.hovered_dl_id = Some("pl-download-all".to_string());
                                this.dl_hover_springs
                                    .entry("pl-download-all".to_string())
                                    .or_insert_with(|| {
                                        vloader_glass::Spring::new(0.0, vloader_glass::SpringConfig::SNAPPY)
                                    });
                            } else if this.hovered_dl_id.as_deref() == Some("pl-download-all") {
                                this.hovered_dl_id = None;
                            }
                            cx.notify();
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(InspectorState::Playlist(mut pl)) =
                                    this.inspector.take()
                                {
                                    // Sync comma-separated languages if PreferredLanguages active
                                    if matches!(
                                        pl.global.audio_tracks,
                                        PlaylistAudioMode::PreferredLanguages(_)
                                    ) {
                                        pl.global.audio_tracks =
                                            PlaylistAudioMode::PreferredLanguages(parse_lang_csv(
                                                &pl.audio_lang_input,
                                            ));
                                    }
                                    if matches!(
                                        pl.global.subtitles,
                                        PlaylistSubMode::PreferredLanguages(_)
                                    ) {
                                        pl.global.subtitles =
                                            PlaylistSubMode::PreferredLanguages(parse_lang_csv(
                                                &pl.sub_lang_input,
                                            ));
                                    }
                                    for item in &pl.info.playlist_items {
                                        if item.is_unavailable || !pl.selected_ids.contains(&item.id)
                                        {
                                            continue;
                                        }
                                        let ov = pl.overrides.get(&item.id);
                                        let req = compile_playlist_item_request(
                                            item,
                                            &pl.global,
                                            ov,
                                            &this.settings.download_dir,
                                        );
                                        this.enqueue_download(req);
                                    }
                                    this.switch_page(AppPage::Downloads);
                                }
                                cx.notify();
                            }))
                    }),
            );

            overlay.child(modal).into_any_element()
        }
    }
}

fn parse_lang_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn small_action_pill<F>(
    id: impl Into<gpui_kit::ElementId>,
    label: &'static str,
    on_click: F,
) -> impl IntoElement
where
    F: Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
{
    glass_capsule(9999.0)
        .id(id)
        .px(px(10.0))
        .py(px(4.0))
        .cursor_pointer()
        .hover(|s| s.border_color(hsla(0.0, 0.0, 1.0, 0.35)))
        .on_click(on_click)
        .child(
            div()
                .text_size(px(10.0))
                .text_color(text_secondary())
                .child(label),
        )
}

fn info_pill(text: &str) -> impl IntoElement {
    glass_capsule(9999.0)
        .px(px(10.0))
        .py(px(4.0))
        .child(div().text_size(px(10.0)).text_color(text_secondary()).child(text.to_string()))
}

fn toggle_chip<F>(id: &'static str, label: &str, active: bool, on_click: F) -> impl IntoElement
where
    F: Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
{
    glass_capsule(9999.0)
        .id(id)
        .px(px(12.0))
        .py(px(6.0))
        .cursor_pointer()
        .bg(if active {
            hsla(0.0, 0.0, 1.0, 0.16)
        } else {
            hsla(0.0, 0.0, 0.06, 0.72)
        })
        .on_click(on_click)
        .child(
            div()
                .text_size(px(10.5))
                .text_color(if active { text_primary() } else { text_secondary() })
                .child(format!("{} {}", if active { "●" } else { "○" }, label)),
        )
}
