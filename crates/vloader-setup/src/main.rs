#![deny(warnings)]
#![windows_subsystem = "windows"]

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use gpui_kit::{
    div, hsla, px, size, App, AppContext, Bounds, Context,
    InteractiveElement, IntoElement, MouseMoveEvent, ParentElement, Render, RenderImage,
    StatefulInteractiveElement, Styled, Window, WindowBounds, WindowDecorations, WindowOptions,
};
use vloader_core::win32::{
    apply_dark_chrome, create_shortcut, find_current_process_window, pick_folder,
    register_uninstall_entry, remove_uninstall_entry, reveal_window, set_window_alpha,
};
use vloader_glass::{
    amoled_void, ease_in_out_cubic, ease_out_cubic, glass_capsule, glass_sheet,
    render_image_canvas, specular_rim_canvas, stroke_path_canvas, text_muted, text_primary,
    text_secondary, Spring, SpringConfig, StrokePath, WgpuGlassEngine,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetupStage {
    Welcome,
    Installing,
    SparkCollapse,
    ThankYouStroke,
    FadeOut,
    Uninstalled,
}

enum InstallMsg {
    Progress { percent: f32, status: String },
    Done { exe_path: PathBuf },
    Error(String),
}

struct SetupApp {
    stage: SetupStage,
    stage_started: Instant,
    last_frame: Instant,
    time_sec: f32,
    pointer_uv: [f32; 2],
    sculpture: Option<Arc<RenderImage>>,

    customize_open: bool,
    install_dir: PathBuf,
    create_desktop_shortcut: bool,
    create_start_menu_shortcut: bool,
    auto_provision_tools: bool,

    sites_counter: f32,
    progress_spring: Spring,
    status_line: String,
    error_msg: Option<String>,
    installed_exe: Option<PathBuf>,
    launched: bool,

    window_revealed: bool,
    hwnd: Option<isize>,
    rx: Option<mpsc::Receiver<InstallMsg>>,
}

impl SetupApp {
    fn new(is_uninstall: bool) -> Self {
        let local_app = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("C:\\Program Files"));
        let install_dir = local_app.join("Vloader");

        let mut app = Self {
            stage: SetupStage::Welcome,
            stage_started: Instant::now(),
            last_frame: Instant::now(),
            time_sec: 0.0,
            pointer_uv: [0.5, 0.5],
            sculpture: None,
            customize_open: false,
            install_dir,
            create_desktop_shortcut: true,
            create_start_menu_shortcut: true,
            auto_provision_tools: true,
            sites_counter: 0.0,
            progress_spring: Spring::new(0.0, SpringConfig::GENTLE),
            status_line: "Ready to install".to_string(),
            error_msg: None,
            installed_exe: None,
            launched: false,
            window_revealed: false,
            hwnd: None,
            rx: None,
        };

        if is_uninstall {
            app.perform_uninstall();
        }
        app
    }

    fn perform_uninstall(&mut self) {
        let _ = remove_uninstall_entry();
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let desktop = PathBuf::from(&profile).join("Desktop").join("Vloader.lnk");
            let _ = std::fs::remove_file(desktop);
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            let start = PathBuf::from(&appdata)
                .join("Microsoft\\Windows\\Start Menu\\Programs\\Vloader.lnk");
            let _ = std::fs::remove_file(start);
        }
        let target_exe = self.install_dir.join("Vloader.exe");
        let _ = std::fs::remove_file(target_exe);
        let _ = std::fs::remove_dir_all(self.install_dir.join("resources"));
        self.stage = SetupStage::Uninstalled;
        self.status_line = "Vloader has been uninstalled.".to_string();
    }

    fn start_install(&mut self) {
        self.stage = SetupStage::Installing;
        self.stage_started = Instant::now();
        self.error_msg = None;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);

        let install_dir = self.install_dir.clone();
        let desktop_sc = self.create_desktop_shortcut;
        let start_sc = self.create_start_menu_shortcut;

        std::thread::spawn(move || {
            let send = |p: f32, s: &str| {
                let _ = tx.send(InstallMsg::Progress {
                    percent: p,
                    status: s.to_string(),
                });
            };

            send(12.0, "Preparing installation directory...");
            if let Err(e) = std::fs::create_dir_all(&install_dir) {
                let _ = tx.send(InstallMsg::Error(format!("Failed to create directory: {e}")));
                return;
            }
            std::thread::sleep(Duration::from_millis(260));

            send(38.0, "Extracting Vloader.exe...");
            let cur_exe = std::env::current_exe().unwrap_or_default();
            let cur_dir = cur_exe.parent().unwrap_or_else(|| Path::new("."));
            let dst_exe = install_dir.join("Vloader.exe");
            let src_exe = cur_dir.join("Vloader.exe");
            if src_exe.is_file() {
                if let Err(e) = std::fs::copy(&src_exe, &dst_exe) {
                    let _ = tx.send(InstallMsg::Error(format!("Failed to copy Vloader.exe: {e}")));
                    return;
                }
            } else {
                // Create placeholder marker only if Vloader.exe is not adjacent
                if !dst_exe.exists() {
                    let _ = std::fs::copy(&cur_exe, &dst_exe);
                }
            }
            let dst_setup = install_dir.join("Vloader-Setup.exe");
            if cur_exe.is_file() && cur_exe != dst_setup {
                let _ = std::fs::copy(&cur_exe, &dst_setup);
            }
            std::thread::sleep(Duration::from_millis(300));

            send(66.0, "Provisioning yt-dlp & FFmpeg...");
            let src_bin = cur_dir.join("resources").join("bin");
            let dev_bin = PathBuf::from("resources").join("bin");
            let bin_source = if src_bin.is_dir() {
                Some(src_bin)
            } else if dev_bin.is_dir() {
                Some(dev_bin)
            } else {
                None
            };
            if let Some(src) = bin_source {
                let dst_bin = install_dir.join("resources").join("bin");
                let _ = std::fs::create_dir_all(&dst_bin);
                if let Ok(entries) = std::fs::read_dir(src) {
                    for e in entries.flatten() {
                        let p = e.path();
                        if p.is_file() {
                            if let Some(name) = p.file_name() {
                                let _ = std::fs::copy(&p, dst_bin.join(name));
                            }
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(280));

            send(84.0, "Creating Windows shortcuts...");
            if desktop_sc {
                if let Ok(profile) = std::env::var("USERPROFILE") {
                    let lnk = PathBuf::from(profile).join("Desktop").join("Vloader.lnk");
                    let _ = create_shortcut(&dst_exe, &lnk, "", "Vloader Media Engine");
                }
            }
            if start_sc {
                if let Ok(appdata) = std::env::var("APPDATA") {
                    let lnk = PathBuf::from(appdata)
                        .join("Microsoft\\Windows\\Start Menu\\Programs\\Vloader.lnk");
                    let _ = create_shortcut(&dst_exe, &lnk, "", "Vloader Media Engine");
                }
            }
            std::thread::sleep(Duration::from_millis(220));

            send(96.0, "Registering Uninstall entry in HKCU...");
            let _ = register_uninstall_entry(&install_dir, &dst_exe, &dst_setup);
            std::thread::sleep(Duration::from_millis(220));

            send(100.0, "Installation complete");
            let _ = tx.send(InstallMsg::Done { exe_path: dst_exe });
        });
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.05);
        self.last_frame = now;
        self.time_sec += dt;

        // Smooth rolling 0 -> 1800+ counter
        if self.sites_counter < 1800.0 {
            self.sites_counter = (self.sites_counter + dt * 1650.0).min(1800.0);
        }

        if let Some(rx) = &self.rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    InstallMsg::Progress { percent, status } => {
                        self.progress_spring.set_target(percent);
                        self.status_line = status;
                    }
                    InstallMsg::Done { exe_path } => {
                        self.installed_exe = Some(exe_path);
                        self.stage = SetupStage::SparkCollapse;
                        self.stage_started = Instant::now();
                    }
                    InstallMsg::Error(e) => {
                        self.error_msg = Some(e);
                        self.stage = SetupStage::Welcome;
                    }
                }
            }
        }
        self.progress_spring.step(dt);

        let elapsed = self.stage_started.elapsed().as_secs_f32();
        let mut collapse = 0.0f32;
        match self.stage {
            SetupStage::SparkCollapse => {
                collapse = (elapsed / 0.28).clamp(0.0, 1.0);
                if elapsed >= 0.28 {
                    self.stage = SetupStage::ThankYouStroke;
                    self.stage_started = Instant::now();
                }
            }
            SetupStage::ThankYouStroke => {
                // 1.35s stroke + 1.0s hold = 2.35s
                if elapsed >= 2.35 {
                    self.stage = SetupStage::FadeOut;
                    self.stage_started = Instant::now();
                }
            }
            SetupStage::FadeOut => {
                let t = (elapsed / 0.65).clamp(0.0, 1.0);
                let alpha = ((1.0 - ease_out_cubic(t)) * 255.0).round() as u8;
                if let Some(hwnd) = self.hwnd {
                    set_window_alpha(hwnd, alpha);
                }
                if !self.launched && t >= 0.95 {
                    self.launched = true;
                    if let Some(exe) = &self.installed_exe {
                        if exe.is_file() {
                            #[cfg(windows)]
                            {
                                use std::os::windows::process::CommandExt;
                                let _ = std::process::Command::new(exe)
                                    .creation_flags(0x00000008) // DETACHED_PROCESS
                                    .spawn();
                            }
                        }
                    }
                    cx.quit();
                }
            }
            _ => {}
        }

        if matches!(
            self.stage,
            SetupStage::Welcome | SetupStage::Installing | SetupStage::SparkCollapse
        ) {
            let energy = match self.stage {
                SetupStage::Installing => 0.25 + (self.progress_spring.value / 100.0) * 1.15,
                SetupStage::SparkCollapse => 1.4,
                _ => 0.18,
            };
            let mut eng = WgpuGlassEngine::global().lock().unwrap();
            self.sculpture = eng.render_spatial_sculpture(
                240,
                240,
                self.time_sec,
                self.pointer_uv,
                energy,
                collapse,
                0.35,
                None,
            );
        }
    }
}

impl Render for SetupApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.window_revealed {
            if self.hwnd.is_none() {
                self.hwnd = find_current_process_window("Vloader Setup");
            }
            if let Some(hwnd) = self.hwnd {
                apply_dark_chrome(hwnd);
                reveal_window(hwnd);
                self.window_revealed = true;
            }
        }

        self.tick(cx);
        window.request_animation_frame();

        let mut root = div()
            .id("setup-root")
            .size_full()
            .bg(amoled_void())
            .relative()
            .overflow_hidden()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .p(px(28.0))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, _| {
                let b = window.bounds();
                let w = f32::from(b.size.width).max(1.0);
                let h = f32::from(b.size.height).max(1.0);
                this.pointer_uv = [
                    (f32::from(ev.position.x) / w).clamp(0.0, 1.0),
                    (f32::from(ev.position.y) / h).clamp(0.0, 1.0),
                ];
            }));

        // Close button in top-right (hidden during finale)
        if matches!(self.stage, SetupStage::Welcome | SetupStage::Uninstalled) {
            root = root.child(
                glass_capsule(9999.0)
                    .id("setup-close")
                    .absolute()
                    .top(px(14.0))
                    .right(px(14.0))
                    .w(px(28.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(|_, _, _, cx| cx.quit()))
                    .child(div().text_size(px(11.0)).text_color(text_secondary()).child("✕")),
            );
        }

        match self.stage {
            SetupStage::Welcome => {
                let mut col = div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(14.0));

                if let Some(sculp) = &self.sculpture {
                    col = col.child(
                        div()
                            .w(px(150.0))
                            .h(px(150.0))
                            .child(render_image_canvas(Some(sculp.clone()), 75.0, false)),
                    );
                }

                col = col
                    .child(
                        div()
                            .mt(px(-14.0))
                            .text_size(px(40.0))
                            .italic()
                            .font_family("Georgia")
                            .text_color(text_primary())
                            .child("Vloader"),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(text_muted())
                            .child("Native Windows Media Engine"),
                    )
                    // Supported sites 0 -> 1,800+ showcase pill
                    .child(
                        glass_capsule(9999.0)
                            .px(px(18.0))
                            .py(px(8.0))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(text_primary())
                                    .child(format!(
                                        "{}+ SUPPORTED SITES",
                                        self.sites_counter.round() as u32
                                    )),
                            )
                            .child(
                                div()
                                    .max_w(px(260.0))
                                    .truncate()
                                    .text_size(px(10.5))
                                    .text_color(text_secondary())
                                    .child("YouTube · Twitch · Vimeo · X · Reddit · SoundCloud · Bandcamp · TikTok"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(text_muted())
                            .child("120 FPS GPUI 3D  ·  8K HDR & HW Encode  ·  Zero Bloat"),
                    );

                if let Some(err) = &self.error_msg {
                    col = col.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(text_primary())
                            .child(err.clone()),
                    );
                }

                if self.customize_open {
                    col = col.child(
                        glass_sheet(16.0)
                            .w_full()
                            .max_w(px(520.0))
                            .p(px(14.0))
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_size(px(11.0))
                                            .text_color(text_secondary())
                                            .truncate()
                                            .child(self.install_dir.to_string_lossy().to_string()),
                                    )
                                    .child(
                                        glass_capsule(9999.0)
                                            .id("setup-browse")
                                            .px(px(12.0))
                                            .py(px(4.0))
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(p) = pick_folder(Some(&this.install_dir)) {
                                                    this.install_dir = p;
                                                    cx.notify();
                                                }
                                            }))
                                            .child(div().text_size(px(10.5)).text_color(text_primary()).child("Browse")),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(10.0))
                                    .child(opt_toggle("sc-desk", "Desktop Shortcut", self.create_desktop_shortcut, cx.listener(|this, _, _, cx| {
                                        this.create_desktop_shortcut = !this.create_desktop_shortcut;
                                        cx.notify();
                                    })))
                                    .child(opt_toggle("sc-start", "Start Menu Shortcut", self.create_start_menu_shortcut, cx.listener(|this, _, _, cx| {
                                        this.create_start_menu_shortcut = !this.create_start_menu_shortcut;
                                        cx.notify();
                                    })))
                                    .child(opt_toggle("sc-tools", "Provision yt-dlp & FFmpeg", self.auto_provision_tools, cx.listener(|this, _, _, cx| {
                                        this.auto_provision_tools = !this.auto_provision_tools;
                                        cx.notify();
                                    }))),
                            ),
                    );
                }

                col = col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .pt(px(4.0))
                        .child(
                            glass_capsule(9999.0)
                                .id("setup-install-btn")
                                .px(px(28.0))
                                .py(px(10.0))
                                .bg(hsla(0.0, 0.0, 1.0, 0.94))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_install();
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(hsla(0.0, 0.0, 0.0, 1.0))
                                        .child("Install"),
                                ),
                        )
                        .child(
                            glass_capsule(9999.0)
                                .id("setup-customize-btn")
                                .px(px(16.0))
                                .py(px(10.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.customize_open = !this.customize_open;
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(text_secondary())
                                        .child(if self.customize_open { "Hide" } else { "Customize" }),
                                ),
                        ),
                );

                root = root.child(col);
            }
            SetupStage::Installing | SetupStage::SparkCollapse => {
                let pct = self.progress_spring.value.clamp(0.0, 100.0);
                let mut col = div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(18.0));

                if let Some(sculp) = &self.sculpture {
                    col = col.child(
                        div()
                            .w(px(190.0))
                            .h(px(190.0))
                            .child(render_image_canvas(Some(sculp.clone()), 95.0, false)),
                    );
                }

                if self.stage == SetupStage::Installing {
                    col = col
                        .child(
                            glass_capsule(9999.0)
                                .w(px(360.0))
                                .h(px(10.0))
                                .relative()
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(px(360.0 * (pct / 100.0)))
                                        .rounded(px(9999.0))
                                        .bg(hsla(0.0, 0.0, 1.0, 0.92)),
                                )
                                .child(specular_rim_canvas(5.0, self.time_sec)),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_family("Consolas")
                                .text_color(text_secondary())
                                .child(format!("{}  ({:.0}%)", self.status_line, pct)),
                        );
                }
                root = root.child(col);
            }
            SetupStage::ThankYouStroke | SetupStage::FadeOut => {
                let elapsed = self.stage_started.elapsed().as_secs_f32();
                let stroke_prog = if self.stage == SetupStage::ThankYouStroke {
                    ease_in_out_cubic((elapsed / 1.35).clamp(0.0, 1.0))
                } else {
                    1.0
                };
                let label_alpha = if self.stage == SetupStage::ThankYouStroke {
                    ((elapsed - 0.85) / 0.45).clamp(0.0, 1.0)
                } else {
                    1.0
                };

                root = root.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(16.0))
                        .child(
                            div()
                                .w(px(320.0))
                                .h(px(90.0))
                                .child(stroke_path_canvas(
                                    StrokePath::thank_you(),
                                    stroke_prog,
                                    1.22,
                                    2.8,
                                    true,
                                )),
                        )
                        .child(
                            div()
                                .opacity(label_alpha)
                                .text_size(px(11.5))
                                .text_color(text_muted())
                                .child("Launching Vloader..."),
                        ),
                );
            }
            SetupStage::Uninstalled => {
                root = root.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(16.0))
                        .child(
                            div()
                                .text_size(px(28.0))
                                .italic()
                                .font_family("Georgia")
                                .text_color(text_primary())
                                .child("Vloader Removed"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(text_secondary())
                                .child(self.status_line.clone()),
                        ),
                );
            }
        }

        root
    }
}

fn opt_toggle<F>(id: &'static str, label: &str, active: bool, on_click: F) -> impl IntoElement
where
    F: Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
{
    glass_capsule(9999.0)
        .id(id)
        .px(px(10.0))
        .py(px(4.0))
        .cursor_pointer()
        .on_click(on_click)
        .child(
            div()
                .text_size(px(10.0))
                .text_color(if active { text_primary() } else { text_muted() })
                .child(format!("{} {}", if active { "●" } else { "○" }, label)),
        )
}

fn main() {
    let is_uninstall = std::env::args().any(|a| a == "--uninstall");

    gpui_kit::application().run(move |cx: &mut App| {
        gpui_kit::init(cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(660.0), px(460.0)),
                cx,
            ))),
            window_decorations: Some(WindowDecorations::Client),
            show: false,
            ..Default::default()
        };

        if let Ok((_handle, view)) = gpui_kit::open_window(opts, cx, |window, cx| {
            window.set_window_title("Vloader Setup");
            cx.new(|_| SetupApp::new(is_uninstall))
        }) {
            let weak = view.downgrade();
            cx.spawn(async move |cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(8))
                        .await;
                    let alive = cx.update(|cx| {
                        if let Some(ent) = weak.upgrade() {
                            ent.update(cx, |_, cx| cx.notify());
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
