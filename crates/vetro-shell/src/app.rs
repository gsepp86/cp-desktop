//! The shell process: panel, flyouts, clock, alarms, power ladder and IPC.
//!
//! One loop, one thread, no polling when nothing is animating: the timeout is
//! either one frame (16 ms) while something moves, or the next clock tick
//! (200 ms), and the power ladder gets its own deadline. That is the whole
//! resource story of the panel.

use crate::ipc_server::IpcServer;
use crate::platform::{self, Platform, PlatformEvent, SurfaceId, SurfaceKind, SurfaceSpec};

/// Which popup a command refers to; `close` takes this so it never borrows a
/// field of `self` at the same time as `self`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SurfaceSlot {
    Start,
    Calendar,
    Preview,
    Assistant,
}
use chrono::{Datelike, Local, NaiveDateTime, Timelike};
use std::process::{Child, Command};
use std::time::{Duration, Instant, SystemTime};
use vetro_calendar::nlp::parse_quick_add;use vetro_calendar::store::CalendarStore;
use vetro_calendar::AlarmScheduler;
use vetro_core::apps::{self, AppEntry};
use vetro_core::assistant::{self, Intent};
use vetro_core::config::{Config, PanelPosition, ThemeStyle};
use vetro_core::gesture::{action_for, Direction, GestureEvent};
use vetro_core::ipc::{self, Command as IpcCommand, Event as IpcEvent};
use vetro_core::power::{PowerAction, PowerManager};
use vetro_core::theme::Theme;
use vetro_core::{tr, Lang};
use vetro_ui::calendar_view::{self, CalendarAction, CalendarState};
use vetro_ui::assistant_view::{self, AssistantAction, AssistantState};
use vetro_ui::panel::{self, PanelAction, PanelState, TaskItem};
use vetro_ui::screensaver::{self, SaverState};
use vetro_ui::settings_view::{SettingsEvent, SettingsPage, SettingsState};
use vetro_ui::startmenu::{self, StartAction, StartMenuState};
use vetro_ui::widgets::AppIcons;
use vetro_ui::{Canvas, Icon, Ui};

struct Entry {
    id: SurfaceId,
    kind: SurfaceKind,
    ui: Ui,
}

pub struct Shell {
    platform: Box<dyn Platform>,
    config: Config,
    theme: Theme,
    lang: Lang,
    scale: f32,
    screen: (f32, f32),
    apps: Vec<AppEntry>,
    icons: AppIcons,
    store: CalendarStore,
    scheduler: AlarmScheduler,
    panel_state: PanelState,
    start: StartMenuState,
    calendar: CalendarState,
    saver: SaverState,
    settings: SettingsState,
    entries: Vec<Entry>,
    panel_id: Option<SurfaceId>,
    start_id: Option<SurfaceId>,
    calendar_id: Option<SurfaceId>,
    preview_id: Option<SurfaceId>,
    preview_tasks: Vec<(u64, Option<tiny_skia::Pixmap>)>,
    assistant_id: Option<SurfaceId>,
    assistant: AssistantState,
    hover_since: Option<(u64, Instant)>,
    ipc: Option<IpcServer>,
    started: Instant,
    last_second: u64,
    last_task_refresh: Instant,
    power: PowerManager,
    saver_child: Option<Child>,
    config_mtime: Option<SystemTime>,
    calendar_mtime: Option<SystemTime>,
    /// When the wallpaper last changed, and which file was used.
    wallpaper_last: Instant,
    wallpaper_file: Option<std::path::PathBuf>,
    running: bool,
    task_view_open: bool,
    /// Spawned helpers (settings windows, notify-send, feh, ...) reaped on
    /// every tick so they never pile up as zombies.
    children: Vec<Child>,
    /// The running swaybg, killed before a new wallpaper replaces it.
    swaybg_child: Option<Child>,
    /// Assistant model call running on a worker thread.
    assistant_rx: Option<std::sync::mpsc::Receiver<Result<assistant::Reply, String>>>,
    /// Something changed since the last frame; idle loops skip rendering.
    dirty: bool,
    last_input: Instant,
}

impl Shell {
    pub fn new() -> Result<Shell, String> {
        let (config, warnings) = Config::load();
        for warning in &warnings {
            eprintln!("vetro: {warning}");
        }
        let theme = Theme::from_config(&config);
        let lang = config.lang();
        let mut platform = platform::connect()?;
        let scale = platform.scale();
        let screen = platform
            .screen_size()
            .unwrap_or((1920.0, 1080.0));
        let apps = apps::load_all();
        let mut store = CalendarStore::open_default();
        let mut scheduler = AlarmScheduler::new();
        scheduler.rebuild(&mut store, Local::now().naive_local(), 30);

        let mut panel_state = PanelState::default();
        panel_state.volume = 0.6;
        let mut start = StartMenuState::default();        start.user = std::env::var("USER").unwrap_or_else(|_| "user".into());
        startmenu::refresh(&mut start, &apps);
        start.pinned = config
            .panel
            .pinned
            .iter()
            .filter_map(|id| apps.iter().position(|app| app.id.eq_ignore_ascii_case(id)))
            .collect();

        let mut shell = Shell {
            platform,
            power: PowerManager::new(config.power.clone()),
            config_mtime: file_mtime(&Config::path()),
            calendar_mtime: file_mtime(&CalendarStore::path()),
            wallpaper_last: Instant::now(),
            wallpaper_file: None,
            config,
            theme,
            lang,
            scale,
            screen,
            apps,
            icons: AppIcons::new(),
            store,
            scheduler,
            panel_state,
            start,
            calendar: CalendarState::new(Local::now().date_naive(), &Config::default()),
            saver: SaverState::default(),
            settings: SettingsState::new(SettingsPage::System, Lang::En),
            entries: Vec::new(),
            panel_id: None,
            start_id: None,
            calendar_id: None,
            preview_id: None,
            preview_tasks: Vec::new(),
            assistant_id: None,
            assistant: AssistantState::default(),
            hover_since: None,
            ipc: None,
            started: Instant::now(),
            last_second: 0,
            last_task_refresh: Instant::now() - Duration::from_secs(10),
            saver_child: None,
            running: true,
            task_view_open: false,
            children: Vec::new(),
            swaybg_child: None,
            assistant_rx: None,
            dirty: true,
            last_input: Instant::now(),
        };

        shell.ipc = match IpcServer::bind() {
            Ok(server) => Some(server),
            Err(err) => {
                eprintln!("vetro: ipc socket unavailable: {err}");
                None
            }
        };
        shell.create_panel()?;
        eprintln!(
            "vetro: panel on {} at scale {} ({}x{})",
            shell.platform.name(),
            shell.scale,
            shell.screen.0,
            shell.screen.1
        );
        Ok(shell)
    }

    /// Panel height from config, clamped so a hand-edited config.toml cannot
    /// ask for a negative or screen-filling bar.
    fn panel_height(&self) -> f32 {
        let height = self.config.panel.height;
        if height.is_finite() {
            height.clamp(36.0, 96.0)
        } else {
            48.0
        }
    }

    fn panel_anchor(&self) -> platform::Anchor {
        match self.config.panel.position {
            PanelPosition::Bottom => platform::Anchor::Bottom,
            PanelPosition::Top => platform::Anchor::Top,
        }
    }

    /// Flyout spec attached to the panel edge (top panel -> flyouts hang
    /// below it), with the absolute left margin Wayland needs for offsets.
    fn flyout_spec(&self, width: f32, height: f32, margin: f32, offset: f32) -> SurfaceSpec {
        let width = width.clamp(1.0, self.screen.0.max(1.0));
        let height = height.clamp(1.0, self.screen.1.max(1.0));
        let mut spec = SurfaceSpec::flyout_at(width, height, margin, offset, self.panel_anchor());
        spec.margin_left = (self.screen.0 / 2.0 + offset - width / 2.0)
            .clamp(0.0, (self.screen.0 - width).max(0.0));
        spec
    }

    fn create_panel(&mut self) -> Result<(), String> {
        let width = if self.platform.name() == "wayland" {
            0.0
        } else {
            self.screen.0
        };
        let exclusive = if self.config.panel.reserve_space {
            self.panel_height()
        } else {
            0.0
        };
        let spec = SurfaceSpec::panel(width, self.panel_height(), self.panel_anchor(), exclusive);
        let drawn_width = if width > 0.0 { width } else { self.screen.0 };
        let id = self.platform.create_surface(spec)?;
        let canvas = Canvas::try_new(
            drawn_width,
            self.panel_height(),
            self.scale,
            &self.config.theme.font,
        )?;
        self.entries.push(Entry {
            id,
            kind: SurfaceKind::Panel,
            ui: Ui::new(canvas, self.theme.clone()),
        });
        self.panel_id = Some(id);
        Ok(())
    }

    fn rebuild_panel(&mut self) -> Result<(), String> {
        if let Some(id) = self.panel_id.take() {
            self.platform.destroy_surface(id);
            self.entries.retain(|entry| entry.id != id);
        }
        self.create_panel()
    }

    fn make_flyout(&mut self, spec: SurfaceSpec) -> Result<SurfaceId, String> {
        let width = spec.width.max(1.0);
        let height = spec.height.max(1.0);
        let id = self.platform.create_surface(spec)?;
        let canvas = match Canvas::try_new(width, height, self.scale, &self.config.theme.font) {
            Ok(canvas) => canvas,
            Err(err) => {
                self.platform.destroy_surface(id);
                return Err(err);
            }
        };
        self.entries.push(Entry {
            id,
            kind: SurfaceKind::Flyout,
            ui: Ui::new(canvas, self.theme.clone()),
        });
        Ok(id)
    }

    fn close(&mut self, which: SurfaceSlot) {
        let id = match which {
            SurfaceSlot::Start => self.start_id.take(),
            SurfaceSlot::Calendar => self.calendar_id.take(),
            SurfaceSlot::Preview => self.preview_id.take(),
            SurfaceSlot::Assistant => self.assistant_id.take(),
        };
        if let Some(surface) = id {
            self.platform.destroy_surface(surface);
            self.entries.retain(|entry| entry.id != surface);
        }
    }


    fn open_start(&mut self) -> Result<(), String> {
        if self.start_id.is_some() {
            return Ok(());
        }
        let layout = panel::layout(
            self.screen.0,
            self.panel_height(),
            &self.panel_state,
            &self.config,
        );
        let offset = layout.start.center_x() - self.screen.0 / 2.0;
        let (width, height) = startmenu::size_clamped(
            self.config.panel.start_menu,
            self.screen.0,
            (self.screen.1 - self.panel_height()).max(1.0),
        );
        // The macOS theme floats the menu above the bar; every other style
        // starts exactly where the bar ends, with no overlap.
        let gap = match self.config.theme.style {
            ThemeStyle::MacOs => 10.0,
            ThemeStyle::Windows11 => 0.0,
        };
        let spec = self.flyout_spec(width, height, self.panel_height() + gap, offset);
        self.start.detached = gap > 0.0;
        let id = self.make_flyout(spec)?;
        self.start_id = Some(id);
        self.start.anim = 0.0;
        self.start.lang = self.lang;
        self.startmenu_home();
        Ok(())
    }

    fn startmenu_home(&mut self) {
        self.start.view = startmenu::StartView::Home;
        self.start.query.clear();
        startmenu::refresh(&mut self.start, &self.apps);
        self.start.pinned = self
            .config
            .panel
            .pinned
            .iter()
            .filter_map(|id| self.apps.iter().position(|app| app.id.eq_ignore_ascii_case(id)))
            .collect();
    }

    fn toggle_start(&mut self) -> Result<(), String> {
        if self.start_id.is_some() {
            self.close(SurfaceSlot::Start);
            Ok(())
        } else {
            self.close(SurfaceSlot::Calendar);
            self.open_start()
        }
    }

    fn open_calendar(&mut self) -> Result<(), String> {
        if self.calendar_id.is_some() {
            return Ok(());
        }
        self.close(SurfaceSlot::Start);
        let width = 420.0;
        let height = (self.screen.1 - self.panel_height()).clamp(1.0, 660.0);
        // Attached to the bar, like the start menu.
        let spec = self.flyout_spec(width, height, self.panel_height(), 0.0);
        let id = self.make_flyout(spec)?;
        self.calendar_id = Some(id);
        Ok(())
    }

    fn toggle_calendar(&mut self) -> Result<(), String> {
        if self.calendar_id.is_some() {
            self.close(SurfaceSlot::Calendar);
            Ok(())
        } else {
            self.open_calendar()
        }
    }

    fn spawn_sidecar(&mut self, program: &str, args: &[&str]) {
        match Command::new(program).args(args).spawn() {
            Ok(child) => self.children.push(child),
            Err(err) => eprintln!("vetro: cannot start {program}: {err}"),
        }
    }

    fn spawn_tracked(&mut self, mut command: Command) {
        match command.spawn() {
            Ok(child) => self.children.push(child),
            Err(err) => eprintln!("vetro: cannot spawn helper: {err}"),
        }
    }

    /// Reap every finished helper so the long-lived panel leaves no zombies.
    fn reap_children(&mut self) {
        self.children
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        if let Some(child) = self.swaybg_child.as_mut() {
            if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
                self.swaybg_child = None;
            }
        }
        if let Some(child) = self.saver_child.as_mut() {
            if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
                self.saver_child = None;
            }
        }
    }

    fn run_screensaver(&mut self, mode: &str) {
        // Reap first: on Wayland idle() is None, so a finished saver used to
        // block every later manual screensaver forever.
        self.reap_children();
        if self.saver_child.is_some() {
            return;
        }
        match Command::new("cpdesktop-screensaver")
            .args(["--once", mode])
            .spawn()
        {
            Ok(child) => self.saver_child = Some(child),
            Err(err) => eprintln!("vetro: cannot start cpdesktop-screensaver: {err}"),
        }
    }

    fn notify(&mut self, summary: &str, body: &str) {
        let mut command = Command::new("notify-send");
        command.args(["-a", "Vetro", "-i", "appointment-soon", summary, body]);
        self.spawn_tracked(command);
    }

    /// Collect the assistant model reply from its worker thread.
    fn poll_assistant(&mut self) {
        let Some(rx) = self.assistant_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(reply)) => {
                self.assistant_rx = None;
                if self.config.assistant.speak {
                    assistant::speak(&reply.text);
                }
                self.assistant.show_reply(&reply);
                self.dirty = true;
            }
            Ok(Err(err)) => {
                self.assistant_rx = None;
                self.assistant.show_error(err);
                self.dirty = true;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.assistant_rx = None;
                self.assistant.thinking = false;
                self.dirty = true;
            }
        }
    }

    /// One second tick: clock, tasks, idle, alarms, file watching.
    fn update(&mut self) {
        self.reap_children();
        self.poll_assistant();
        let now = Local::now();
        let second = now.timestamp() as u64;
        if second != self.last_second {
            self.last_second = second;
            self.update_clock(now.naive_local());
            self.fire_alarms(now.naive_local());
            if let Some(size) = self.platform.screen_size() {
                if (size.0 - self.screen.0).abs() > 1.0 || (size.1 - self.screen.1).abs() > 1.0 {
                    self.screen = size;
                }
            }
            self.dirty = true;
        }
        if self.last_task_refresh.elapsed() > Duration::from_millis(1000) {
            self.last_task_refresh = Instant::now();
            self.refresh_tasks();
        }
        if let Some(idle) = self.platform.idle() {
            match self.power.update(idle) {
                PowerAction::Dim => {
                    if self.config.power.enabled {
                        self.run_screensaver("dim");
                    }
                }
                PowerAction::ScreenOff => self.run_screensaver("blank"),
                PowerAction::Lock => {
                    self.run_screensaver("blank");
                    let _ = Command::new("loginctl").arg("lock-session").status();
                }
                PowerAction::Suspend => {
                    let _ = Command::new("systemctl").arg("suspend").status();
                }
                PowerAction::Undim | PowerAction::ScreenOn | PowerAction::None => {}
            }
            if idle.as_secs() < 2 {
                if let Some(child) = self.saver_child.as_mut() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                self.saver_child = None;
            }
        }
        self.reload_if_changed();
        self.poll_ipc();
        self.rotate_wallpaper();
    }

    /// Change the wallpaper when the schedule says so. The desktop cannot set it
    /// itself: the compositor owns the background, so `swaybg` is asked (or
    /// `feh` on X11). That is one short child every `every_min` minutes and
    /// nothing at all in between.
    fn rotate_wallpaper(&mut self) {
        let settings = &self.config.wallpaper;
        if !settings.enabled || settings.every_min == 0 {
            return;
        }
        let interval = Duration::from_secs(settings.every_min.saturating_mul(60));
        if self.wallpaper_file.is_some() && self.wallpaper_last.elapsed() < interval {
            return;
        }
        self.wallpaper_last = Instant::now();
        let files = wallpaper_files(settings);
        if files.is_empty() {
            eprintln!("vetro: no wallpapers in {}", wallpaper_dir(settings).display());
            return;
        }
        let chosen = if settings.shuffle {
            // A cheap deterministic shuffle: the clock, mixed with the count.
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.subsec_nanos() as usize)
                .unwrap_or(0);
            files[seed % files.len()].clone()
        } else {
            let current = self
                .wallpaper_file
                .as_ref()
                .and_then(|file| files.iter().position(|candidate| candidate == file))
                .unwrap_or(0);
            files[(current + 1) % files.len()].clone()
        };
        self.wallpaper_file = Some(chosen.clone());
        let mode = settings.mode.clone();
        self.set_wallpaper(&chosen, &mode);
    }

    /// Ask the compositor for a virtual desktop. Every compositor spells it
    /// differently, so try the two text-based ones and stay quiet if neither is
    /// installed: the shell only drives what it can see.
    fn switch_workspace(&mut self, index: u8) {
        self.panel_state.active_workspace = index;
        let target = (index + 1).to_string();
        for (program, args) in [
            ("swaymsg", vec!["workspace", "number", &target]),
            ("hyprctl", vec!["dispatch", "workspace", &target]),
            ("wmctrl", vec!["-s", &index.to_string()]),
        ] {
            match Command::new(program)
                .args(&args)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
            {
                Ok(status) if status.success() => return,
                _ => continue,
            }
        }
        eprintln!("vetro: no compositor answered for workspace {target}");
    }

    fn toggle_assistant(&mut self) -> Result<(), String> {
        if self.assistant_id.is_some() {
            self.close(SurfaceSlot::Assistant);
            return Ok(());
        }
        self.close(SurfaceSlot::Start);
        self.close(SurfaceSlot::Calendar);
        self.assistant.lang = self.lang;
        self.assistant.max_lines = self.config.assistant.max_lines;
        self.assistant.anim = 0.0;
        let layout = panel::layout(
            self.screen.0,
            self.panel_height(),
            &self.panel_state,
            &self.config,
        );
        let offset = layout.tray.center_x() + 12.0 - self.screen.0 / 2.0;
        let (aw, ah) = assistant_view::size_clamped(
            self.screen.0,
            (self.screen.1 - self.panel_height()).max(1.0),
        );
        let spec = self.flyout_spec(
            aw,
            ah,
            self.panel_height(),
            offset,
        );
        let id = self.make_flyout(spec)?;
        self.assistant_id = Some(id);
        Ok(())
    }

    /// Run an intent on the device first; the model only sees questions.
    fn run_intent(&mut self, intent: Intent) {
        match intent {
            Intent::Time => {
                let now = Local::now();
                self.assistant.answer = Some(format!(
                    "{}\n{}",
                    now.format("%H:%M"),
                    now.format("%A %-d %B %Y")
                ));
                self.assistant.thinking = false;
                self.assistant.source = Some(tr(self.lang, "ai.offline").to_string());
            }
            Intent::Date => {
                let now = Local::now();
                self.assistant.answer = Some(now.format("%A %-d %B %Y").to_string());
                self.assistant.thinking = false;
                self.assistant.source = Some(tr(self.lang, "ai.offline").to_string());
            }
            Intent::OpenApp(name) => {
                let lower = name.to_lowercase();
                let found = self.apps.iter().position(|app| {
                    let app_name = app.name.to_lowercase();
                    app_name.contains(&lower) || lower.contains(&app_name)
                });
                match found {
                    Some(index) => {
                        let launched = self.apps[index].launch();
                        self.assistant.answer = Some(match launched {
                            Ok(()) => format!("▶ {}", self.apps[index].name),
                            Err(err) => err,
                        });
                    }
                    None => {
                        self.assistant.answer = Some(format!("{}: {name}", tr(self.lang, "shell.empty")))
                    }
                }
                self.assistant.thinking = false;
            }
            Intent::AddEvent(text) => {
                let now = Local::now().naive_local();
                let quick = parse_quick_add(&text, now);
                if let Some(start) = quick.start {
                    let id = self.store.add_from_quick_add(
                        &quick,
                        now,
                        self.config.calendar.default_reminder_min,
                    );
                    self.after_calendar_change();
                    self.assistant.answer = Some(format!(
                        "✓ {} · {}",
                        quick.title,
                        start.format("%a %-d %b %H:%M")
                    ));
                    let _ = id;
                } else {
                    self.assistant.answer = Some(text);
                }
                self.assistant.thinking = false;
            }
            Intent::AddReminder(text) => {
                self.store.add_reminder(
                    text.clone(),
                    None,
                    self.config.calendar.default_reminder_min,
                );
                self.after_calendar_change();
                self.assistant.answer = Some(format!("✓ {text}"));
                self.assistant.thinking = false;
            }
            Intent::Volume(percent) => {
                set_volume(&self.config.sound.mixer, percent);
                self.assistant.answer = Some(format!("♪ {percent}%"));
                self.assistant.thinking = false;
            }
            Intent::Mute(_) => {
                toggle_mute(&self.config.sound.mixer);
                self.assistant.answer = Some("♪".to_string());
                self.assistant.thinking = false;
            }
            Intent::Lock => {
                let _ = Command::new("loginctl").arg("lock-session").status();
                self.close(SurfaceSlot::Assistant);
            }
            Intent::Screensaver => {
                self.close(SurfaceSlot::Assistant);
                self.run_screensaver("clock");
            }
            Intent::Settings(page) => {
                self.spawn_sidecar("cpdesktop-settings", &["--page", &page]);
                self.close(SurfaceSlot::Assistant);
            }
            Intent::Search(query) => {
                if query == "calendar" {
                    self.close(SurfaceSlot::Assistant);
                    let _ = self.open_calendar();
                } else {
                    self.close(SurfaceSlot::Assistant);
                    let _ = self.open_start();
                    startmenu::set_query(&mut self.start, &self.apps, query);
                }
            }
            Intent::Question(question) => {
                // The only case that leaves the device. It is a blocking HTTP
                // call, so it runs after the frame is presented, never inside
                // it, and only when the assistant is enabled.
                if question.trim().is_empty() {
                    self.assistant.thinking = false;
                    return;
                }
                if !self.config.assistant.enabled {
                    self.assistant
                        .show_error(tr(self.lang, "ai.disabled").to_string());
                    return;
                }
                if self.assistant_rx.is_some() {
                    return; // one question at a time; thinking frame is shown
                }
                // The HTTP call runs on a worker thread so the panel, clock
                // and alarms never freeze waiting for the model.
                self.assistant.thinking = true;
                self.dirty = true;
                let cfg = self.config.assistant.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                self.assistant_rx = Some(rx);
                std::thread::spawn(move || {
                    let _ = tx.send(assistant::ask(&cfg, &question));
                });
            }
        }
    }

    fn update_clock(&mut self, now: NaiveDateTime) {
        let cfg = &self.config.panel;
        self.panel_state.time = if cfg.clock_24h {
            if cfg.show_seconds {
                format!("{:02}:{:02}:{:02}", now.hour(), now.minute(), now.second())
            } else {
                format!("{:02}:{:02}", now.hour(), now.minute())
            }
        } else if cfg.show_seconds {
            format!("{}{}", now.format("%-I:%M:%S %p"), "")
        } else {
            now.format("%-I:%M %p").to_string()
        };
        self.panel_state.date = format!("{:02}/{:02}/{}", now.day(), now.month(), now.year());
        self.panel_state.battery = read_battery();
        self.calendar.today = now.date();
    }

    fn refresh_tasks(&mut self) {
        let windows = self.platform.windows();
        self.panel_state.active_window = self.platform.active_window();
        let mut tasks = Vec::new();
        for window in windows {
            // Minimized windows stay listed so they can be restored.
            let _ = window.minimized;
            let index = self.find_app(&window.app_id, &window.title);
            let icon = match index {
                Some(index) => self
                    .icons
                    .get(self.apps[index].icon.as_deref())
                    .unwrap_or_else(|| std::sync::Arc::new(fallback_icon())),
                None => std::sync::Arc::new(fallback_icon()),
            };
            let glyph = index
                .map(|index| glyph_for(&self.apps[index].categories))
                .unwrap_or(Icon::Grid);
            tasks.push(TaskItem {
                window: window.id,
                title: window.title,
                app_id: window.app_id,
                icon: Some(icon),
                glyph,
            });
        }
        let changed = tasks.len() != self.panel_state.tasks.len()
            || tasks.iter().zip(self.panel_state.tasks.iter()).any(|(a, b)| {
                a.window != b.window || a.title != b.title
            });
        self.panel_state.tasks = tasks;
        if changed {
            self.dirty = true;
        }
    }

    /// Index into `self.apps` for a window, matching `StartupWMClass`, the desktop
    /// file id, or the window title.
    fn find_app(&self, app_id: &str, title: &str) -> Option<usize> {
        let needle = app_id.to_lowercase();
        self.apps
            .iter()
            .position(|app| {
                app.startup_wm_class
                    .as_deref()
                    .map(|class| class.eq_ignore_ascii_case(app_id))
                    .unwrap_or(false)
            })
            .or_else(|| {
                self.apps.iter().position(|app| {
                    let id = app.id.to_lowercase();
                    let base = id.trim_end_matches(".desktop");
                    !needle.is_empty() && (base == needle || base.contains(&needle))
                })
            })
            .or_else(|| {
                let needle = title.to_lowercase();
                self.apps.iter().position(|app| {
                    app.name.len() > 2 && needle.contains(&app.name.to_lowercase())
                })
            })
    }

    fn fire_alarms(&mut self, now: NaiveDateTime) {
        let fired = self.scheduler.fire(now);
        for alarm in fired {
            if self.config.calendar.alarm_sound {
                let mut command = Command::new("canberra-gtk-play");
                command.args(["-i", "alarm-clock-elapsed"]);
                self.spawn_tracked(command);
            }
            let body = if alarm.late_minutes > 0 {
                format!(
                    "{} ({} min late)",
                    alarm.when.format("%H:%M"),
                    alarm.late_minutes
                )
            } else {
                alarm.when.format("%H:%M").to_string()
            };
            self.notify(&alarm.title, &body);
        }
    }

    /// Re-read the application catalog after an app was installed or removed.
    fn reload_apps(&mut self) {
        self.apps = apps::load_all();
        self.icons = AppIcons::new();
        startmenu::refresh(&mut self.start, &self.apps);
        self.start.pinned = self
            .config
            .panel
            .pinned
            .iter()
            .filter_map(|id| self.apps.iter().position(|app| app.id.eq_ignore_ascii_case(id)))
            .collect();
    }

    fn reload_if_changed(&mut self) {
        let config_path = Config::path();
        let mtime = file_mtime(&config_path);
        if mtime != self.config_mtime {
            self.config_mtime = mtime;
            let (config, _warnings) = Config::load();
            self.config = config;
            self.theme = Theme::from_config(&self.config);
            self.lang = self.config.lang();
            self.power.set_settings(self.config.power.clone());
            for entry in &mut self.entries {
                entry.ui.theme = self.theme.clone();
            }
            let _ = self.rebuild_panel();
            self.dirty = true;
        }
        let calendar_path = CalendarStore::path();
        let mtime = file_mtime(&calendar_path);
        if mtime != self.calendar_mtime {
            self.calendar_mtime = mtime;
            self.store = CalendarStore::open_default();
            self.scheduler
                .rebuild(&mut self.store, Local::now().naive_local(), 30);
        }
    }

    fn poll_ipc(&mut self) {
        let mut replies: Vec<(usize, IpcEvent)> = Vec::new();
        let commands: Vec<(usize, IpcCommand)> = match self.ipc.as_mut() {
            Some(server) => server.poll(),
            None => Vec::new(),
        };
        for (client, command) in commands {
            let reply = self.handle_command(command);
            replies.push((client, reply));
        }
        if let Some(server) = self.ipc.as_mut() {
            for (client, event) in replies {
                server.respond(client, &event);
            }
        }
    }

    fn handle_command(&mut self, command: IpcCommand) -> IpcEvent {
        match command {
            IpcCommand::Ping => IpcEvent::Ok,
            IpcCommand::Status => IpcEvent::Status {
                version: env!("CARGO_PKG_VERSION").to_string(),
                backend: self.platform.name().to_string(),
                session: std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".into()),
                idle_secs: self.platform.idle().map(|idle| idle.as_secs()).unwrap_or(0),
                surfaces: self.entries.len(),
            },
            IpcCommand::OpenApp { id } => {
                if let Some(app) = self.apps.iter().find(|app| app.id == id) {
                    if let Err(err) = app.launch() {
                        return IpcEvent::Error { message: err };
                    }
                }
                self.close(SurfaceSlot::Start);
                IpcEvent::Ok
            }
            IpcCommand::ToggleStart => {
                let _ = self.toggle_start();
                IpcEvent::Ok
            }
            IpcCommand::CloseStart => {
                self.close(SurfaceSlot::Start);
                IpcEvent::Ok
            }
            IpcCommand::ToggleCalendar => {
                let _ = self.toggle_calendar();
                IpcEvent::Ok
            }
            IpcCommand::OpenCalendar => {
                let _ = self.open_calendar();
                IpcEvent::Ok
            }
            IpcCommand::OpenSettings { page } => {
                self.spawn_sidecar("cpdesktop-settings", &["--page", &page]);
                self.close(SurfaceSlot::Start);
                IpcEvent::Ok
            }
            IpcCommand::ShowDesktop => {
                self.platform.show_desktop();
                IpcEvent::Ok
            }
            IpcCommand::TaskView => {
                self.task_view();
                IpcEvent::Ok
            }
            IpcCommand::SwitchApp { forward } => {
                if let Some(window) = self.next_window(forward) {
                    self.platform.focus_window(window);
                }
                IpcEvent::Ok
            }
            IpcCommand::SwitchWorkspace { forward } => {
                let count = self.config.panel.workspaces.clamp(1, 16);
                let current = self.panel_state.active_workspace.min(count - 1);
                let next = if forward {
                    (current + 1) % count
                } else {
                    (current + count - 1) % count
                };
                self.switch_workspace(next);
                IpcEvent::Ok
            }
            IpcCommand::Lock => {
                let _ = Command::new("loginctl").arg("lock-session").status();
                IpcEvent::Ok
            }
            IpcCommand::StartScreensaver => {
                self.run_screensaver("clock");
                IpcEvent::Ok
            }
            IpcCommand::StopScreensaver => {
                if let Some(child) = self.saver_child.as_mut() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                self.saver_child = None;
                IpcEvent::Ok
            }
            IpcCommand::Gesture { fingers, direction } => {
                let direction = match direction.to_lowercase().as_str() {
                    "up" => Direction::Up,
                    "down" => Direction::Down,
                    "left" => Direction::Left,
                    _ => Direction::Right,
                };
                let event = GestureEvent {
                    fingers,
                    direction,
                    distance: 120.0,
                    velocity: 1.0,
                };
                let action = action_for(&self.config.gestures, &event);
                let _ = self.run_gesture(action);
                IpcEvent::Ok
            }
            IpcCommand::Apply { change } => {
                self.config.apply(&change);
                if let Err(err) = self.config.save() {
                    return IpcEvent::Error {
                        message: err.to_string(),
                    };
                }
                self.theme = Theme::from_config(&self.config);
                self.lang = self.config.lang();
                self.power.set_settings(self.config.power.clone());
                for entry in &mut self.entries {
                    entry.ui.theme = self.theme.clone();
                }
                self.rebuild_panel().ok();
                self.config_mtime = file_mtime(&Config::path());
                self.dirty = true;
                IpcEvent::Ok
            }
            IpcCommand::Reload => {
                let (config, _) = Config::load();
                self.config = config;
                self.theme = Theme::from_config(&self.config);
                self.lang = self.config.lang();
                self.power.set_settings(self.config.power.clone());
                for entry in &mut self.entries {
                    entry.ui.theme = self.theme.clone();
                }
                self.rebuild_panel().ok();
                self.config_mtime = file_mtime(&Config::path());
                self.dirty = true;
                IpcEvent::Ok
            }
            IpcCommand::ReloadApps => {
                self.reload_apps();
                IpcEvent::Ok
            }
            IpcCommand::Quit => {
                self.running = false;
                IpcEvent::Ok
            }
        }
    }

    fn next_window(&mut self, forward: bool) -> Option<u64> {
        let windows = self.platform.windows();
        if windows.is_empty() {
            return None;
        }
        let active = self.platform.active_window();
        let index = windows
            .iter()
            .position(|window| Some(window.id) == active)
            .unwrap_or(0);
        let count = windows.len();
        let next = if forward {
            (index + 1) % count
        } else {
            (index + count - 1) % count
        };
        Some(windows[next].id)
    }

    /// Minimal task view: open the preview cards for all windows when there
    /// are any (clicking one focuses it), otherwise cycle to the next window.
    fn task_view(&mut self) {
        self.task_view_open = !self.task_view_open;
        self.refresh_tasks();
        if self.task_view_open && !self.panel_state.tasks.is_empty() {
            self.hover_since = self
                .panel_state
                .tasks
                .first()
                .map(|task| (task.window, Instant::now() - Duration::from_secs(10)));
            self.open_preview();
        } else if let Some(window) = self.next_window(true) {
            self.platform.focus_window(window);
        }
        self.dirty = true;
    }

    fn run_gesture(&mut self, action: vetro_core::GestureAction) -> Result<(), String> {
        use vetro_core::GestureAction as A;
        match action {
            A::TaskView => {
                self.task_view();
                Ok(())
            }
            A::ShowDesktop => {
                self.platform.show_desktop();
                Ok(())
            }
            A::NextApp => {
                if let Some(window) = self.next_window(true) {
                    self.platform.focus_window(window);
                }
                Ok(())
            }
            A::PrevApp => {
                if let Some(window) = self.next_window(false) {
                    self.platform.focus_window(window);
                }
                Ok(())
            }
            A::ToggleStart => self.toggle_start(),
            A::Search => self.open_start(),
            A::OpenCalendar => self.toggle_calendar(),
            A::OpenSettings => {
                self.spawn_sidecar("cpdesktop-settings", &["--page", "system"]);
                Ok(())
            }
            A::Lock => {
                let _ = Command::new("loginctl").arg("lock-session").status();
                Ok(())
            }
            A::Screensaver => {
                self.run_screensaver("clock");
                Ok(())
            }
            A::NextWorkspace => {
                let count = self.config.panel.workspaces.clamp(1, 16);
                let next = (self.panel_state.active_workspace + 1) % count;
                self.switch_workspace(next);
                Ok(())
            }
            A::PrevWorkspace => {
                let count = self.config.panel.workspaces.clamp(1, 16);
                let current = self.panel_state.active_workspace.min(count - 1);
                self.switch_workspace((current + count - 1) % count);
                Ok(())
            }
            A::Widgets | A::Nothing => Ok(()),
        }
    }

    /// Draw every surface. Drawing may close its own surface (clicking an
    /// app in Start launches it and closes the flyout), so the entry is
    /// re-validated by id after the draw before end_frame/present: indexing
    /// with the pre-draw position used to panic or present the wrong surface.
    fn render(&mut self) {
        let dt = 1.0 / 60.0;
        vetro_ui::icons::set_style(self.theme.icons);
        let ids: Vec<SurfaceId> = self.entries.iter().map(|entry| entry.id).collect();
        for id in ids {
            let Some(index) = self.entries.iter().position(|entry| entry.id == id) else {
                continue;
            };
            let kind = self.entries[index].kind;
            self.entries[index].ui.begin_frame(dt);
            match kind {
                SurfaceKind::Panel => self.draw_panel(index),
                SurfaceKind::Flyout => self.draw_flyout(index, id),
                _ => {}
            }
            let Some(index) = self.entries.iter().position(|entry| entry.id == id) else {
                continue; // the draw closed this surface; nothing to present
            };
            self.entries[index].ui.end_frame();
            if self.platform.opaque() {
                self.entries[index]
                    .ui
                    .canvas
                    .flatten(self.theme.surface.fade(1.0));
            }
            if let Err(err) = self
                .platform
                .present(id, &self.entries[index].ui.canvas)
            {
                eprintln!("vetro: present failed: {err}");
            }
        }
        self.dirty = false;
    }

    fn animating(&self) -> bool {
        (self.start_id.is_some() && self.start.anim < 1.0)
            || (self.assistant_id.is_some() && self.assistant.anim < 1.0)
            // Hover lift animations settle ~300 ms after the last input;
            // a resting pointer must not keep the panel at 60 fps.
            || (self.last_input.elapsed() < Duration::from_millis(400)
                && self
                    .entries
                    .iter()
                    .any(|entry| entry.ui.hover.is_some() || entry.ui.pressed.is_some()))
            || (self.config.panel.thumbnails
                && self.preview_id.is_none()
                && self.hover_since.is_some())
    }

    fn draw_panel(&mut self, index: usize) {
        let mut panel_state = self.panel_state.clone();
        panel_state.start_open = self.start_id.is_some();
        panel_state.calendar_open = self.calendar_id.is_some();
        panel_state.start_anim = self.start.anim;
        panel_state.workspaces = self.config.panel.workspaces;
        panel_state.show_workspaces = self.config.panel.show_workspaces;
        if panel_state.active_workspace >= panel_state.workspaces {
            panel_state.active_workspace = 0;
        }
        // The config is the source of truth for the mixer.
        panel_state.volume = self.config.sound.volume;
        panel_state.muted = self.config.sound.muted;
        let action = {
            let ui = &mut self.entries[index].ui;
            panel::draw(ui, &panel_state, &self.config)
        };
        // Track how long a task has been hovered for the preview delay.
        let hover = self.entries.get(index).and_then(|entry| entry.ui.hover);
        if let Some(hover_id) = hover {
            if hover_id >= panel::hit_id(200) && hover_id < panel::hit_id(400) {
                let slot = (hover_id - panel::hit_id(200)) as usize;
                if let Some(task) = panel_state.tasks.get(slot) {
                    match self.hover_since {
                        Some((window, _)) if window == task.window => {}
                        _ => {
                            self.hover_since = Some((task.window, Instant::now()));
                            self.close_preview();
                        }
                    }
                    self.panel_state.hover_window = Some(task.window);
                }
            }
        } else {
            self.panel_state.hover_window = None;
            self.hover_since = None;
            self.close_preview();
        }

        match action {
            Some(PanelAction::ToggleStart) => {
                let _ = self.toggle_start();
            }
            Some(PanelAction::ToggleCalendar) => {
                let _ = self.toggle_calendar();
            }
            Some(PanelAction::Activate(window)) => {
                self.platform.focus_window(window);
            }
            Some(PanelAction::Close(window)) => {
                self.platform.close_window(window);
                self.close_preview();
            }
            Some(PanelAction::ShowDesktop) => self.platform.show_desktop(),
            Some(PanelAction::Workspace(index)) => self.switch_workspace(index),
            Some(PanelAction::Assistant) => {
                let _ = self.toggle_assistant();
            }
            Some(PanelAction::NewInstance(index)) => {
                // Index into the pinned strip: launch a fresh instance.
                if let Some(app_index) = self.start.pinned.get(index).copied() {
                    if let Some(app) = self.apps.get(app_index) {
                        if let Err(err) = app.launch() {
                            eprintln!("vetro: {err}");
                        }
                    }
                }
            }
            Some(PanelAction::TaskView) => self.task_view(),
            Some(PanelAction::Tray) => {
                // Quick-settings entry point: sound page (volume/mute live
                // there), which is what the tray icons represent.
                self.spawn_sidecar("cpdesktop-settings", &["--page", "sound"]);
            }
            None => {}
        }

        // Open the preview popup once the hover delay elapsed.
        if self.config.panel.thumbnails {
            if let Some((_, since)) = self.hover_since {
                if since.elapsed().as_millis() as u64 >= self.config.panel.thumbnail_delay_ms
                    && self.preview_id.is_none()
                {
                    self.open_preview();
                }
            }
        }
    }

    fn open_preview(&mut self) {
        let plan = panel::plan_previews(
            self.screen.0,
            self.panel_height(),
            &self.panel_state,
            &self.config,
        );
        let Some(plan) = plan else { return };
        let Some(first_card) = plan.cards.first() else {
            return;
        };
        let offset = plan.x + plan.width / 2.0 - self.screen.0 / 2.0;
        let mut spec = self.flyout_spec(
            plan.width,
            plan.height,
            self.panel_height() + 6.0,
            offset,
        );
        spec.keyboard = false; // hovering must never steal typing
        let thumb_w = first_card.1.w.clamp(16.0, 640.0);
        let thumb_h = first_card.1.h.clamp(16.0, 480.0);
        match self.make_flyout(spec) {
            Ok(id) => {
                self.preview_id = Some(id);
                let width = (thumb_w * self.scale).clamp(16.0, 1280.0) as u32;
                let height = (thumb_h * self.scale).clamp(16.0, 960.0) as u32;
                let windows: Vec<u64> = self
                    .panel_state
                    .tasks
                    .iter()
                    .take(plan.cards.len())
                    .map(|task| task.window)
                    .collect();
                self.preview_tasks = Vec::with_capacity(windows.len());
                for window in windows {
                    let thumbnail = self.platform.thumbnail(window, width, height);
                    self.preview_tasks.push((window, thumbnail));
                }
            }
            Err(err) => eprintln!("vetro: cannot open preview: {err}"),
        }
    }

    fn close_preview(&mut self) {
        self.close(SurfaceSlot::Preview);
        self.preview_tasks.clear();
    }

    fn draw_flyout(&mut self, index: usize, id: SurfaceId) {
        if self.start_id == Some(id) {
            self.start.anim = (self.start.anim + 0.16).min(1.0);
            let action = {
                let ui = &mut self.entries[index].ui;
                let apps = &self.apps;
                startmenu::draw(ui, &mut self.start, apps, &mut self.icons, self.config.panel.start_menu)
            };
            if let Some(action) = action {
                self.run_start_action(action);
            }
            return;
        }
        if self.calendar_id == Some(id) {
            let action = {
                let ui = &mut self.entries[index].ui;
                let store = &self.store;
                let config = &self.config;
                calendar_view::draw(ui, &mut self.calendar, store, config)
            };
            if let Some(action) = action {
                self.run_calendar_action(action);
            }
            return;
        }
        if self.assistant_id == Some(id) {
            self.assistant.anim = (self.assistant.anim + 0.18).min(1.0);
            let asked = {
                let ui = &mut self.entries[index].ui;
                assistant_view::draw(ui, &mut self.assistant)
            };
            if asked {
                self.assistant.thinking = true;
            }
            return;
        }
        if self.preview_id == Some(id) {
            let Some(plan) = panel::plan_previews(
                self.screen.0,
                self.panel_height(),
                &self.panel_state,
                &self.config,
            ) else {
                return;
            };
            let action = {
                let ui = &mut self.entries[index].ui;
                panel::draw_previews(ui, &plan, &self.panel_state, &self.preview_tasks)
            };
            match action {
                Some(PanelAction::Activate(window)) => {
                    self.platform.focus_window(window);
                    self.close_preview();
                }
                Some(PanelAction::Close(window)) => {
                    self.platform.close_window(window);
                    self.close_preview();
                }
                _ => {}
            }
        }
    }

    fn run_start_action(&mut self, action: StartAction) {
        match action {
            StartAction::Launch(index) => {
                if let Some(app) = self.apps.get(index) {
                    if let Err(err) = app.launch() {
                        eprintln!("vetro: {err}");
                    }
                }
                self.close(SurfaceSlot::Start);
            }
            StartAction::NewInstance(index) => {
                if let Some(app) = self.apps.get(index) {
                    if let Err(err) = app.launch() {
                        eprintln!("vetro: {err}");
                    }
                }
                self.close(SurfaceSlot::Start);
            }
            StartAction::Uninstall(indices) => {
                for index in indices {
                    let Some(app) = self.apps.get(index) else {
                        continue;
                    };
                    match apps::uninstall(app) {
                        Ok(name) => eprintln!("vetro: {name} removed"),
                        Err(err) => eprintln!("vetro: cannot remove {}: {err}", app.name),
                    }
                }
                // The catalog changed: reload it and rebuild the pinned strip.
                self.reload_apps();
                self.startmenu_home();
                self.start.trash.clear();
                self.start.editing = false;
                self.start.trash_open = false;
                self.start.page = 0;
            }
            StartAction::OpenSettings => {
                self.spawn_sidecar("cpdesktop-settings", &["--page", "system"]);
                self.close(SurfaceSlot::Start);
            }
            StartAction::OpenCalendar => {
                let _ = self.open_calendar();
            }
            StartAction::Suspend => {
                let _ = Command::new("systemctl").arg("suspend").status();
            }
            StartAction::Restart => {
                let _ = Command::new("systemctl").arg("reboot").status();
            }
            StartAction::Shutdown => {
                let _ = Command::new("systemctl").arg("poweroff").status();
            }
            StartAction::Close => self.close(SurfaceSlot::Start),
        }
    }

    fn run_calendar_action(&mut self, action: CalendarAction) {
        match action {
            CalendarAction::AddEvent(quick) => {
                let now = Local::now().naive_local();
                self.store.add_from_quick_add(
                    &quick,
                    now,
                    self.config.calendar.default_reminder_min,
                );
                self.after_calendar_change();
                self.calendar.set_quick(String::new());
            }
            CalendarAction::AddReminder(text) => {
                self.store
                    .add_reminder(text, None, self.config.calendar.default_reminder_min);
                self.after_calendar_change();
            }
            CalendarAction::SelectDay(day) => {
                self.calendar.selected = day;
                self.calendar.agenda_scroll = 0;
                if day.month() != self.calendar.month.month() {
                    self.calendar.month =
                        chrono::NaiveDate::from_ymd_opt(day.year(), day.month(), 1).unwrap_or(day);
                }
            }
            CalendarAction::PrevMonth => {
                self.calendar.month = prev_month(self.calendar.month);
            }
            CalendarAction::NextMonth => {
                self.calendar.month = next_month(self.calendar.month);
            }
            CalendarAction::Today => {
                self.calendar.today = Local::now().date_naive();
                self.calendar.selected = self.calendar.today;
            }
            CalendarAction::ToggleView => {}
            CalendarAction::ToggleDone(id) => {
                self.store.toggle_done(id);
                self.after_calendar_change();
            }
            CalendarAction::ToggleReminder(id) => {
                self.store.complete_reminder(id);
                self.after_calendar_change();
            }
            CalendarAction::RemoveEvent(id) => {
                self.store.remove_event(id);
                self.after_calendar_change();
            }
            CalendarAction::Close => self.close(SurfaceSlot::Calendar),
        }
    }

    fn after_calendar_change(&mut self) {
        if let Err(err) = self.store.save() {
            eprintln!("vetro: cannot save calendar: {err}");
        }
        self.calendar_mtime = file_mtime(&CalendarStore::path());
        self.scheduler
            .rebuild(&mut self.store, Local::now().naive_local(), 30);
    }

    fn handle(&mut self, event: PlatformEvent) {
        self.dirty = true;
        self.last_input = Instant::now();
        match event {
            PlatformEvent::Configure { id, width, height } => {
                let is_panel = self.panel_id == Some(id);
                if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
                    let _ = entry.ui.canvas.resize(width.max(1.0), height.max(1.0), self.scale);
                }
                if is_panel && width > 0.0 {
                    self.screen.0 = width;
                    // Panel configure height is the bar height, not the
                    // screen's; only adopt a taller height as screen height
                    // when the backend reports the full output (X11 dock
                    // configure is bar-sized too, so keep the known screen
                    // height unless it was never set).
                    if self.screen.1 <= self.panel_height() && height > self.panel_height() {
                        self.screen.1 = height;
                    }
                }
            }
            PlatformEvent::Pointer { id, x, y } => {
                if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
                    entry.ui.set_pointer(x, y, true);
                }
            }
            PlatformEvent::Leave { id } => {
                if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
                    entry.ui.pointer_leave();
                }
            }
            PlatformEvent::Button {
                id,
                x,
                y,
                button,
                pressed,
            } => {
                // Only the left button activates; right/middle are not clicks.
                if button == 1 {
                    if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
                        if pressed {
                            entry.ui.pointer_down(x, y);
                        } else {
                            entry.ui.pointer_up(x, y);
                        }
                    }
                }
            }
            PlatformEvent::Scroll { id, x, y, dy } => {
                if dy == 0.0 {
                    return;
                }
                if self.start_id == Some(id) {
                    let steps = if dy > 0.0 { -2 } else { 2 };
                    startmenu::scroll(&mut self.start, self.config.panel.start_menu, steps);
                } else if self.calendar_id == Some(id) {
                    let delta = if dy > 0.0 { -1 } else { 1 };
                    self.calendar.agenda_scroll =
                        (self.calendar.agenda_scroll as i32 + delta).max(0) as u32;
                }
                if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
                    entry.ui.set_pointer(x, y, true);
                }
            }
            PlatformEvent::Key { id, key } => self.handle_key(id, key),
            PlatformEvent::CloseRequest { id } => {
                if self.start_id == Some(id) {
                    self.close(SurfaceSlot::Start);
                } else if self.calendar_id == Some(id) {
                    self.close(SurfaceSlot::Calendar);
                } else if self.preview_id == Some(id) {
                    self.close_preview();
                } else if self.assistant_id == Some(id) {
                    self.close(SurfaceSlot::Assistant);
                } else if self.panel_id == Some(id) {
                    self.running = false;
                }
            }
            PlatformEvent::Gesture(gesture) => {
                let action = action_for(&self.config.gestures, &gesture);
                let _ = self.run_gesture(action);
            }
            PlatformEvent::Focus { .. } => {}
            PlatformEvent::Disconnected => self.running = false,
        }
    }

    fn handle_key(&mut self, id: SurfaceId, key: vetro_core::KeyPress) {
        if self.assistant_id == Some(id) {
            match assistant_view::handle_key(&mut self.assistant, key) {
                Some(AssistantAction::Ask(question)) => {
                    // The intent parser runs first: common requests never
                    // leave the machine.
                    let intent = vetro_core::assistant::parse_intent(&question, self.lang);
                    if let Intent::Question(_) = intent {
                        self.assistant.thinking = true;
                        self.run_intent(intent);
                    } else {
                        self.run_intent(intent);
                    }
                }
                Some(AssistantAction::Close) => self.close(SurfaceSlot::Assistant),
                None => {}
            }
            return;
        }
        if self.start_id == Some(id) {
            let action = startmenu::handle_key(
                &mut self.start,
                &self.apps,
                self.config.panel.start_menu,
                key,
            );
            if let Some(action) = action {
                self.run_start_action(action);
            }
            return;
        }
        if self.calendar_id == Some(id) {
            use vetro_core::keys::sym;
            if key.pressed && (key.keysym == sym::RETURN || key.keysym == sym::KP_ENTER) {
                if let Some(quick) = self.calendar.quick_preview.clone() {
                    if quick.start.is_some() {
                        self.run_calendar_action(CalendarAction::AddEvent(quick));
                    } else if !quick.title.trim().is_empty() {
                        let text = quick.title.clone();
                        self.run_calendar_action(CalendarAction::AddReminder(text));
                        self.calendar.set_quick(String::new());
                    }
                }
                return;
            }
            if key.pressed && key.keysym == sym::BACKSPACE {
                let mut text = self.calendar.quick.clone();
                text.pop();
                self.calendar.set_quick(text);
                return;
            }
            if key.pressed {
                if let Some(c) = key.text {
                    if !key.ctrl && !key.alt {
                        let mut text = self.calendar.quick.clone();
                        text.push(c);
                        self.calendar.set_quick(text);
                        return;
                    }
                }
            }
            if let Some(action) = calendar_view::handle_key(&mut self.calendar, key) {
                self.run_calendar_action(action);
            }
            return;
        }
        // Panel shortcuts, Windows 11 style.
        use vetro_core::keys::sym;
        if key.pressed && key.keysym == sym::ESCAPE {
            self.close(SurfaceSlot::Start);
            self.close(SurfaceSlot::Calendar);
            self.close(SurfaceSlot::Assistant);
            self.close_preview();
        }
    }

    pub fn run(mut self) -> Result<(), String> {
        while self.running {
            self.update();
            if self.dirty || self.animating() {
                self.render();
            }
            // Frame rate only while something moves; otherwise wake a few
            // times a second for IPC/clock and render only when dirty.
            let timeout = if self.animating() {
                platform::FRAME
            } else {
                Duration::from_millis(250)
            };
            match self.platform.poll(timeout) {
                Ok(events) => {
                    for event in events {
                        self.handle(event);
                    }
                }
                Err(err) => {
                    eprintln!("vetro: {err}");
                    break;
                }
            }
        }
        self.store.save_if_dirty();
        Ok(())
    }
}

/// The folder wallpapers are read from: the config one, or `~/Pictures/Wallpapers`.
fn wallpaper_dir(settings: &vetro_core::config::WallpaperSettings) -> std::path::PathBuf {
    if !settings.directory.trim().is_empty() {
        let dir = std::path::PathBuf::from(settings.directory.trim());
        return if dir.is_absolute() {
            dir
        } else {
            vetro_core::home_dir().join(dir)
        };
    }
    let pictures = vetro_core::home_dir().join("Pictures").join("Wallpapers");
    if pictures.is_dir() {
        return pictures;
    }
    vetro_core::home_dir().join("Immagini").join("Sfondi")
}

fn wallpaper_files(settings: &vetro_core::config::WallpaperSettings) -> Vec<std::path::PathBuf> {
    let dir = wallpaper_dir(settings);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            matches!(
                path.extension().and_then(|extension| extension.to_str()),
                Some("jpg") | Some("jpeg") | Some("png") | Some("webp")
            )
        })
        .collect();
    files.sort();
    files
}

impl Shell {
    /// Ask the compositor's background tool to show the file. The previous
    /// swaybg is killed first (they otherwise accumulate and fight), and a
    /// swaybg that exits immediately (X11 session) falls back to feh.
    fn set_wallpaper(&mut self, path: &std::path::Path, mode: &str) {
        let fill = match mode {
            "fit" => "fit",
            "stretch" => "stretch",
            "center" => "center",
            _ => "fill",
        };
        if let Some(child) = self.swaybg_child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.swaybg_child = None;
        let spawned = Command::new("swaybg")
            .args(["-i", &path.to_string_lossy() as &str, "-m", fill])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        if let Ok(mut child) = spawned {
            std::thread::sleep(Duration::from_millis(60));
            if matches!(child.try_wait(), Ok(None)) {
                self.swaybg_child = Some(child);
                return;
            }
        }
        // X11, or a session without swaybg.
        let mut command = Command::new("feh");
        command
            .args(["--bg-fill", &path.to_string_lossy() as &str])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        self.spawn_tracked(command);
    }
}

fn file_mtime(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

fn prev_month(date: chrono::NaiveDate) -> chrono::NaiveDate {
    let (year, month) = if date.month() == 1 {
        (date.year() - 1, 12)
    } else {
        (date.year(), date.month() - 1)
    };
    chrono::NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(date)
}

fn next_month(date: chrono::NaiveDate) -> chrono::NaiveDate {
    let (year, month) = if date.month() == 12 {
        (date.year() + 1, 1)
    } else {
        (date.year(), date.month() + 1)
    };
    chrono::NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(date)
}

/// A 1×1 transparent tile standing in for an app with no PNG icon.
fn fallback_icon() -> tiny_skia::Pixmap {
    match tiny_skia::Pixmap::new(1, 1) {
        Some(mut pixmap) => {
            pixmap.data_mut().fill(0);
            pixmap
        }
        None => tiny_skia::Pixmap::new(2, 2).expect("vetro: cannot allocate a pixmap"),
    }
}

fn glyph_for(categories: &[String]) -> Icon {
    for category in categories {
        let icon = match category.as_str() {
            "WebBrowser" | "Network" => Icon::Globe,
            "TerminalEmulator" => Icon::Monitor,
            "Calendar" => Icon::Calendar,
            "AudioVideo" | "Player" => Icon::Volume,
            "Settings" => Icon::Settings,
            "FileManager" => Icon::Folder,
            _ => continue,
        };
        return icon;
    }
    Icon::Grid
}

/// Route a volume change to the configured mixer, or to the one installed.
fn set_volume(mixer: &str, percent: u8) {
    let percent = percent.min(100);
    let wpctl_value = format!("{:.2}", percent as f32 / 100.0);
    let pactl_value = format!("{percent}%");
    let pactl_first = mixer.eq_ignore_ascii_case("pactl");
    let orders: [(&str, [&str; 3]); 2] = if pactl_first {
        [
            ("pactl", ["set-sink-volume", "@DEFAULT_SINK@", pactl_value.as_str()]),
            ("wpctl", ["set-volume", "@DEFAULT_AUDIO_SINK@", wpctl_value.as_str()]),
        ]
    } else {
        [
            ("wpctl", ["set-volume", "@DEFAULT_AUDIO_SINK@", wpctl_value.as_str()]),
            ("pactl", ["set-sink-volume", "@DEFAULT_SINK@", pactl_value.as_str()]),
        ]
    };
    for (program, args) in orders {
        if Command::new(program)
            .args(args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
        {
            return;
        }
    }
    eprintln!("vetro: no mixer answered (wpctl or pactl)");
}

fn toggle_mute(mixer: &str) {
    let wpctl_first = !mixer.eq_ignore_ascii_case("pactl");
    let orders: [(&str, [&str; 3]); 2] = if wpctl_first {
        [
            ("wpctl", ["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]),
            ("pactl", ["set-sink-mute", "@DEFAULT_SINK@", "toggle"]),
        ]
    } else {
        [
            ("pactl", ["set-sink-mute", "@DEFAULT_SINK@", "toggle"]),
            ("wpctl", ["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]),
        ]
    };
    for (program, args) in orders {
        if Command::new(program)
            .args(args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
        {
            return;
        }
    }
}

/// Read the battery from sysfs; `None` on desktops.
fn read_battery() -> Option<(f32, bool)> {
    let base = std::path::Path::new("/sys/class/power_supply");
    let entries = std::fs::read_dir(base).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .file_name()
            .map(|name| name.to_string_lossy().starts_with("BAT"))
            .unwrap_or(false)
        {
            continue;
        }
        let capacity = std::fs::read_to_string(path.join("capacity"))
            .ok()
            .and_then(|text| text.trim().parse::<f32>().ok());
        let status = std::fs::read_to_string(path.join("status")).unwrap_or_default();
        if let Some(capacity) = capacity {
            return Some((capacity / 100.0, status.trim() == "Charging"));
        }
    }
    None
}

/// Kept for the settings window: it draws its own copy of the same rows.
pub fn settings_page_from_name(name: &str) -> SettingsPage {
    SettingsPage::from_id(name)
}

/// Kept for the calendar binary: it needs the same quick-add preview.
pub fn quick_preview(text: &str, now: NaiveDateTime) -> Option<vetro_calendar::QuickAdd> {
    let parsed = parse_quick_add(text, now);
    if parsed.is_empty() {
        None
    } else {
        Some(parsed)
    }
}

/// Exposed for the bin targets that only need the translation helper.
pub fn label(lang: Lang, key: &'static str) -> &'static str {
    tr(lang, key)
}

/// Exposed so `vetro-settings` and `vetro-calendar` reuse the same saver code.
pub fn draw_saver(ui: &mut Ui, now: NaiveDateTime, state: &SaverState) {
    screensaver::draw(ui, now, state);
}

/// Exposed so the settings binary applies a change exactly like the panel does.
pub fn apply_change(config: &mut Config, change: &vetro_core::ipc::SettingChange) -> Theme {
    config.apply(change);
    Theme::from_config(config)
}

/// Exposed for the settings window's "open the calendar" row.
pub fn settings_event_name(event: &SettingsEvent) -> &'static str {
    match event {
        SettingsEvent::Change(_) => "change",
        SettingsEvent::Close => "close",
        SettingsEvent::RefreshDevices => "refresh-devices",
        SettingsEvent::OpenUrl(_) => "open-url",
        SettingsEvent::Uninstall(_) => "uninstall",
    }
}

/// Convenience for the binaries: is the panel already running?
pub fn panel_running() -> bool {
    ipc::send(&IpcCommand::Ping).is_ok()
}

/// Send a command without waiting for a reply.
pub fn notify_panel(command: IpcCommand) {
    ipc::send_detached(command);
}
