use crate::{ffi::*, model};
use chrono::{Datelike, Duration, NaiveDate, Utc};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    ffi::{c_void, CString},
    fs,
    os::unix::{io::AsRawFd, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr,
    sync::{
        atomic::{AtomicI32, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration as Wait, Instant, SystemTime},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn c(text: &str) -> CString {
    CString::new(text.replace('\0', "�")).expect("sanitized text")
}
fn guard(work: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err() {
        eprintln!("A widget action could not finish; cached data is retained.");
    }
}
unsafe fn class(w: P, name: &str) {
    gtk_style_context_add_class(gtk_widget_get_style_context(w), c(name).as_ptr());
}
unsafe fn label(text: &str, style: &str) -> P {
    let w = gtk_label_new(c(text).as_ptr());
    gtk_label_set_xalign(w, 0.);
    gtk_label_set_ellipsize(w, 3);
    if !style.is_empty() {
        class(w, style);
    }
    w
}
unsafe fn set_label(w: P, text: &str) {
    gtk_label_set_text(w, c(text).as_ptr());
}
unsafe fn tip(w: P, text: &str) {
    gtk_widget_set_tooltip_text(w, c(text).as_ptr());
}
unsafe fn pack(parent: P, child: P, expand: bool) {
    gtk_box_pack_start(parent, child, expand as i32, 1, 0);
}
unsafe fn clear_children(parent: P) {
    let list = gtk_container_get_children(parent);
    let mut current = list;
    while !current.is_null() {
        let next = (*current).next;
        gtk_widget_destroy((*current).data);
        current = next;
    }
    g_list_free(list);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Calendar,
    Github,
    Codeforces,
    Leetcode,
}
impl Kind {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "calendar" => Self::Calendar,
            "github" => Self::Github,
            "codeforces" => Self::Codeforces,
            "leetcode" => Self::Leetcode,
            _ => return None,
        })
    }
    fn key(self) -> &'static str {
        match self {
            Self::Calendar => "calendar",
            Self::Github => "github",
            Self::Codeforces => "codeforces",
            Self::Leetcode => "leetcode",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Calendar => "Desktop Calendar",
            Self::Github => "GitHub",
            Self::Codeforces => "Codeforces",
            Self::Leetcode => "LeetCode",
        }
    }
}
#[derive(Clone, Copy)]
enum Action {
    Refresh,
    Profile,
    Today,
    Shift(i32),
    Day(NaiveDate),
    Undated,
    Anchor,
    Reset,
    Quit,
}
struct Event {
    app: *const App,
    action: Action,
    edge: &'static str,
}
#[derive(Clone)]
struct Drag {
    edge: &'static str,
    start: (f64, f64),
    rect: Rect,
}
#[derive(Clone, Copy)]
struct Widgets {
    window: P,
    panel: P,
    heading: P,
    summary: P,
    problems: P,
    status: P,
    grid: P,
    agenda: P,
    agenda_title: P,
    graph: P,
    month: P,
    css: P,
}
impl Default for Widgets {
    fn default() -> Self {
        Self {
            window: ptr::null_mut(),
            panel: ptr::null_mut(),
            heading: ptr::null_mut(),
            summary: ptr::null_mut(),
            problems: ptr::null_mut(),
            status: ptr::null_mut(),
            grid: ptr::null_mut(),
            agenda: ptr::null_mut(),
            agenda_title: ptr::null_mut(),
            graph: ptr::null_mut(),
            month: ptr::null_mut(),
            css: ptr::null_mut(),
        }
    }
}
struct App {
    kind: Kind,
    config: PathBuf,
    cache: PathBuf,
    position: PathBuf,
    backend: PathBuf,
    appearance: PathBuf,
    cfg: RefCell<Value>,
    data: RefCell<Value>,
    widgets: Cell<Widgets>,
    selected: Cell<NaiveDate>,
    shown: Cell<(i32, u32)>,
    undated: Cell<bool>,
    closed: Cell<bool>,
    offline: Cell<bool>,
    busy: Cell<bool>,
    dirty: Cell<bool>,
    drag: RefCell<Option<Drag>>,
    last_sync: Cell<Instant>,
    last_minute: Cell<i64>,
    style_time: Cell<Option<SystemTime>>,
    tx: mpsc::Sender<bool>,
    rx: mpsc::Receiver<bool>,
    child: Arc<AtomicI32>,
    offline_mode: bool,
    worker: PathBuf,
}
impl App {
    fn new(
        kind: Kind,
        test_root: Option<PathBuf>,
        offline: bool,
        backend: Option<PathBuf>,
    ) -> Self {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into()));
        let (config, cache, position) = if let Some(root) = test_root {
            (
                root.join("config.json"),
                root.join(format!("{}-cache.json", kind.key())),
                root.join(format!("{}-position.json", kind.key())),
            )
        } else if kind == Kind::Calendar {
            (
                home.join(".config/laptop-calendar/config.json"),
                home.join(".cache/laptop-calendar/events.json"),
                home.join(".config/laptop-calendar/position.json"),
            )
        } else {
            (
                home.join(".config/laptop-activity/config.json"),
                home.join(format!(".cache/laptop-activity/{}.json", kind.key())),
                home.join(format!(
                    ".config/laptop-activity/{}-position.json",
                    kind.key()
                )),
            )
        };
        let cfg = model::read(&config);
        let today = model::today(model::timezone(&cfg));
        let (tx, rx) = mpsc::channel();
        let backend = backend.unwrap_or_else(|| {
            home.join(if kind == Kind::Calendar {
                ".local/share/laptop-calendar"
            } else {
                ".local/share/laptop-activity"
            })
        });
        let worker = backend.join("rust_sync_worker.py");
        Self {
            kind,
            config,
            cache: cache.clone(),
            position,
            backend,
            appearance: home.join(".config/desktop-controls/appearance.json"),
            cfg: RefCell::new(cfg),
            data: RefCell::new(model::read(&cache)),
            widgets: Cell::new(Widgets::default()),
            selected: Cell::new(today),
            shown: Cell::new((today.year(), today.month())),
            undated: Cell::new(false),
            closed: Cell::new(false),
            offline: Cell::new(false),
            busy: Cell::new(false),
            dirty: Cell::new(false),
            drag: RefCell::new(None),
            last_sync: Cell::new(Instant::now()),
            last_minute: Cell::new(-1),
            style_time: Cell::new(None),
            tx,
            rx,
            child: Arc::new(AtomicI32::new(0)),
            offline_mode: offline,
            worker,
        }
    }
    unsafe fn signal(
        &self,
        w: P,
        name: &str,
        callback: Callback,
        action: Action,
        edge: &'static str,
    ) {
        let event = Box::into_raw(Box::new(Event {
            app: self,
            action,
            edge,
        }));
        g_signal_connect_data(
            w,
            c(name).as_ptr(),
            Some(callback),
            event.cast(),
            Some(free_event),
            0,
        );
    }
    unsafe fn button(&self, text: &str, action: Action, tooltip: &str) -> P {
        let b = gtk_button_new_with_label(c(text).as_ptr());
        gtk_button_set_focus_on_click(b, 0);
        tip(b, tooltip);
        self.signal(
            b,
            "clicked",
            std::mem::transmute::<unsafe extern "C" fn(P, P), Callback>(clicked),
            action,
            "",
        );
        b
    }
    unsafe fn build(&self) {
        let window = gtk_window_new(0);
        gtk_window_set_title(window, c(self.kind.name()).as_ptr());
        gtk_window_set_decorated(window, 0);
        gtk_window_set_resizable(window, 1);
        gtk_window_set_type_hint(window, 7);
        gtk_window_set_keep_below(window, 1);
        gtk_window_set_skip_taskbar_hint(window, 1);
        gtk_window_set_skip_pager_hint(window, 1);
        gtk_window_set_accept_focus(window, 0);
        gtk_window_set_focus_on_map(window, 0);
        gtk_widget_set_app_paintable(window, 1);
        let visual = gdk_screen_get_rgba_visual(gtk_widget_get_screen(window));
        if !visual.is_null() {
            gtk_widget_set_visual(window, visual);
        }
        let position = model::read(&self.position);
        let defaults = if self.kind == Kind::Calendar {
            (400, 560)
        } else if self.kind == Kind::Leetcode {
            (360, 192)
        } else {
            (464, 170)
        };
        let minimum = if self.kind == Kind::Calendar {
            (320, 340)
        } else {
            (300, 125)
        };
        gtk_widget_set_size_request(window, minimum.0, minimum.1);
        gtk_window_set_default_size(
            window,
            position["width"].as_i64().unwrap_or(defaults.0) as i32,
            position["height"].as_i64().unwrap_or(defaults.1) as i32,
        );
        let css = gtk_css_provider_new();
        gtk_style_context_add_provider_for_screen(gtk_widget_get_screen(window), css, 601);
        let panel = gtk_box_new(1, if self.kind == Kind::Calendar { 8 } else { 5 });
        class(panel, "native-panel");
        let overlay = gtk_overlay_new();
        gtk_container_add(overlay, panel);
        gtk_container_add(window, overlay);
        let header = gtk_box_new(0, 8);
        let grip = gtk_event_box_new();
        gtk_event_box_set_visible_window(grip, 0);
        let heading = label(self.kind.name(), "heading");
        gtk_container_add(grip, heading);
        pack(header, grip, true);
        let menu_button = gtk_button_new_with_label(c("⋮").as_ptr());
        gtk_button_set_focus_on_click(menu_button, 0);
        tip(menu_button, "Widget menu");
        pack(header, menu_button, false);
        self.signal(
            menu_button,
            "button-press-event",
            std::mem::transmute::<unsafe extern "C" fn(P, P, P) -> i32, Callback>(menu_press),
            Action::Profile,
            "",
        );
        pack(panel, header, false);
        let mut widgets = Widgets {
            window,
            panel,
            heading,
            css,
            ..Widgets::default()
        };
        if self.kind == Kind::Calendar {
            let date_label = label("", "date-title");
            pack(panel, date_label, false);
            widgets.summary = date_label;
            let navigation = gtk_box_new(0, 8);
            pack(
                navigation,
                self.button("‹", Action::Shift(-1), "Previous month"),
                false,
            );
            widgets.month = label("", "heading");
            gtk_widget_set_hexpand(widgets.month, 1);
            pack(navigation, widgets.month, true);
            pack(
                navigation,
                self.button("Today", Action::Today, "Return to today"),
                false,
            );
            pack(
                navigation,
                self.button("›", Action::Shift(1), "Next month"),
                false,
            );
            pack(panel, navigation, false);
            widgets.grid = gtk_grid_new();
            gtk_grid_set_column_homogeneous(widgets.grid, 1);
            gtk_grid_set_row_spacing(widgets.grid, 3);
            gtk_grid_set_column_spacing(widgets.grid, 3);
            pack(panel, widgets.grid, false);
            widgets.agenda_title = label("", "muted");
            pack(panel, widgets.agenda_title, false);
            let scroll = gtk_scrolled_window_new(ptr::null_mut(), ptr::null_mut());
            gtk_scrolled_window_set_policy(scroll, 2, 1);
            gtk_scrolled_window_set_min_content_height(scroll, 55);
            gtk_scrolled_window_set_propagate_natural_height(scroll, 0);
            widgets.agenda = gtk_box_new(1, 9);
            gtk_container_add(scroll, widgets.agenda);
            pack(panel, scroll, true);
        } else {
            if self.kind == Kind::Leetcode {
                widgets.problems = label("", "heading");
                pack(panel, widgets.problems, false);
            }
            widgets.summary = label("", "muted");
            pack(panel, widgets.summary, false);
            widgets.graph = gtk_drawing_area_new();
            gtk_widget_set_size_request(widgets.graph, 260, 50);
            gtk_widget_set_has_tooltip(widgets.graph, 1);
            self.signal(
                widgets.graph,
                "draw",
                std::mem::transmute::<unsafe extern "C" fn(P, P, P) -> i32, Callback>(draw_heatmap),
                Action::Refresh,
                "",
            );
            self.signal(widgets.graph,"query-tooltip",std::mem::transmute::<unsafe extern "C" fn(P,i32,i32,i32,P,P)->i32,Callback>(graph_tooltip),Action::Refresh,"");
            gtk_widget_add_events(widgets.graph, (1 << 2) | (1 << 13));
            self.signal(
                widgets.graph,
                "motion-notify-event",
                std::mem::transmute::<unsafe extern "C" fn(P, P, P) -> i32, Callback>(graph_motion),
                Action::Refresh,
                "",
            );
            self.signal(
                widgets.graph,
                "leave-notify-event",
                std::mem::transmute::<unsafe extern "C" fn(P, P, P) -> i32, Callback>(graph_leave),
                Action::Refresh,
                "",
            );
            pack(panel, widgets.graph, true);
        }
        let footer = gtk_box_new(0, 8);
        widgets.status = label("", "muted");
        pack(footer, widgets.status, true);
        if self.kind == Kind::Calendar {
            pack(
                footer,
                self.button("↗", Action::Profile, "Open Google Calendar"),
                false,
            );
            pack(
                footer,
                self.button("↻", Action::Refresh, "Refresh calendar"),
                false,
            );
        }
        pack(panel, footer, false);
        self.widgets.set(widgets);
        self.bind_drag(grip, "move");
        for edge in ["n", "s", "w", "e", "nw", "ne", "sw", "se"] {
            let h = gtk_event_box_new();
            gtk_event_box_set_visible_window(h, 0);
            gtk_event_box_set_above_child(h, 1);
            gtk_widget_set_halign(
                h,
                if edge.contains('w') {
                    1
                } else if edge.contains('e') {
                    2
                } else {
                    0
                },
            );
            gtk_widget_set_valign(
                h,
                if edge.contains('n') {
                    1
                } else if edge.contains('s') {
                    2
                } else {
                    0
                },
            );
            gtk_widget_set_size_request(
                h,
                if edge.len() == 2 {
                    18
                } else if edge == "w" || edge == "e" {
                    8
                } else {
                    -1
                },
                if edge.len() == 2 {
                    18
                } else if edge == "n" || edge == "s" {
                    8
                } else {
                    -1
                },
            );
            if edge == "se" {
                let drawing = gtk_drawing_area_new();
                gtk_widget_set_size_request(drawing, 18, 18);
                self.signal(
                    drawing,
                    "draw",
                    std::mem::transmute::<unsafe extern "C" fn(P, P, P) -> i32, Callback>(
                        draw_grip,
                    ),
                    Action::Refresh,
                    "",
                );
                gtk_container_add(h, drawing);
            }
            tip(h, "Drag to resize · hold Shift to keep proportions");
            self.bind_drag(h, edge);
            gtk_overlay_add_overlay(overlay, h);
        }
        self.signal(
            window,
            "draw",
            std::mem::transmute::<unsafe extern "C" fn(P, P, P) -> i32, Callback>(draw_background),
            Action::Refresh,
            "",
        );
        self.signal(
            window,
            "destroy",
            std::mem::transmute::<unsafe extern "C" fn(P, P), Callback>(destroyed),
            Action::Quit,
            "",
        );
        self.signal(
            window,
            "configure-event",
            std::mem::transmute::<unsafe extern "C" fn(P, P, P) -> i32, Callback>(configured),
            Action::Refresh,
            "",
        );
        self.apply_style(true);
        self.render();
        gtk_widget_show_all(window);
        self.place(false);
    }
    unsafe fn bind_drag(&self, w: P, edge: &'static str) {
        gtk_widget_add_events(w, (1 << 8) | (1 << 9) | (1 << 2) | (1 << 12) | (1 << 13));
        for (name, callback) in [
            (
                "button-press-event",
                press as unsafe extern "C" fn(P, P, P) -> i32,
            ),
            ("motion-notify-event", motion),
            ("button-release-event", release),
            ("enter-notify-event", enter),
            ("leave-notify-event", leave),
        ] {
            self.signal(
                w,
                name,
                std::mem::transmute::<unsafe extern "C" fn(P, P, P) -> i32, Callback>(callback),
                Action::Refresh,
                edge,
            );
        }
    }
    unsafe fn apply_style(&self, force: bool) {
        let time = fs::metadata(&self.appearance)
            .ok()
            .and_then(|m| m.modified().ok());
        if !force && self.style_time.get() == time {
            return;
        }
        self.style_time.set(time);
        let opacity = model::read(&self.appearance)["opacity"]
            .as_f64()
            .unwrap_or(92.)
            .clamp(40., 100.)
            / 100.;
        let css=format!("window {{background-color:transparent;}} .native-panel {{background-color:rgba(19,22,30,{opacity});border:1px solid rgba(255,255,255,0.16);border-radius:18px;padding:13px;}} label {{color:#edf1fa;font-family:DejaVu Sans;font-size:12px;}} .heading {{font-size:13px;font-weight:600;}} .date-title {{font-size:22px;}} .muted {{color:#a3afc4;font-size:10px;}} button {{background:transparent;background-image:none;color:#edf1fa;border:0;box-shadow:none;text-shadow:none;padding:2px 5px;min-height:20px;}} button:hover {{background-color:rgba(255,255,255,0.1);border-radius:7px;}} button.day {{padding:1px;min-width:26px;min-height:25px;}} button.outside label {{color:#697489;}} button.today {{border:1px solid #8d89df;border-radius:8px;}} button.selected {{background:#55507d;border-radius:8px;}} button.event-day label {{text-decoration-line:underline;}} .completed label {{color:#929bac;}} menu.native-menu {{background:#191f2b;}} menuitem {{padding:8px 12px;}} menuitem:hover {{background:#344462;}} tooltip {{background:#191f2b;color:#edf1fa;}}");
        gtk_css_provider_load_from_data(
            self.widgets.get().css,
            c(&css).as_ptr(),
            css.len() as isize,
            ptr::null_mut(),
        );
    }
    unsafe fn render(&self) {
        if self.closed.get() {
            return;
        }
        if self.kind == Kind::Calendar {
            self.render_calendar();
        } else {
            self.render_activity();
        }
        gtk_widget_show_all(self.widgets.get().panel);
    }
    unsafe fn render_activity(&self) {
        let w = self.widgets.get();
        let data = self.data.borrow().clone();
        let cfg = self.cfg.borrow().clone();
        let year = data["year"]
            .as_i64()
            .unwrap_or(model::today(model::timezone(&cfg)).year() as i64);
        set_label(w.heading, &format!("{} · {year}", self.kind.name()));
        let username = data["username"]
            .as_str()
            .or_else(|| cfg[self.kind.key()].as_str())
            .unwrap_or("");
        set_label(
            w.summary,
            &format!(
                "{username}  ·  {} {}",
                data["total"]
                    .as_i64()
                    .map(|n| n.to_string())
                    .unwrap_or("—".into()),
                data["unit"].as_str().unwrap_or("activity")
            ),
        );
        if self.kind == Kind::Leetcode {
            let p = &data["problems"];
            let solved = p["solved"]
                .as_i64()
                .map(|n| n.to_string())
                .unwrap_or("—".into());
            let total = p["available"]
                .as_i64()
                .map(|n| n.to_string())
                .unwrap_or("—".into());
            set_label(w.problems, &format!("{solved} / {total} problems solved"));
            let mut detail=String::from("All-time unique solved problems / current problem bank.\nThe yearly heatmap counts submissions, including repeated attempts.");
            if let Some(levels) = p["difficulty"].as_object() {
                for (name, row) in levels {
                    detail.push_str(&format!(
                        "\n{name}: {} / {}",
                        row["solved"], row["available"]
                    ));
                }
            }
            tip(w.problems, &detail);
        }
        self.status();
        gtk_widget_queue_draw(w.graph);
    }
    unsafe fn render_calendar(&self) {
        let w = self.widgets.get();
        let cfg = self.cfg.borrow().clone();
        let data = self.data.borrow().clone();
        let zone = model::timezone(&cfg);
        let today = model::today(zone);
        let (year, month) = self.shown.get();
        set_label(w.summary, &today.format("%a, %d %B").to_string());
        let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
        set_label(w.month, &first.format("%B %Y").to_string());
        clear_children(w.grid);
        for (column, name) in ["S", "M", "T", "W", "T", "F", "S"].iter().enumerate() {
            let title = label(name, "muted");
            gtk_label_set_xalign(title, 0.5);
            gtk_grid_attach(w.grid, title, column as i32, 0, 1, 1);
        }
        let events = data["events"].as_array().cloned().unwrap_or_default();
        for (index, day) in model::month_days(year, month).into_iter().enumerate() {
            let button = self.button(
                &day.day().to_string(),
                Action::Day(day),
                &day.format("%A, %d %B %Y").to_string(),
            );
            class(button, "day");
            if day.month() != month {
                class(button, "outside");
            }
            if day == today {
                class(button, "today");
            }
            if day == self.selected.get() {
                class(button, "selected");
            }
            if events.iter().any(|event| model::on_day(event, day, zone)) {
                class(button, "event-day");
            }
            gtk_grid_attach(
                w.grid,
                button,
                (index % 7) as i32,
                (index / 7 + 1) as i32,
                1,
                1,
            );
        }
        clear_children(w.agenda);
        let rows: Vec<Value> = if self.undated.get() {
            data["undated_tasks"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        } else {
            events
                .into_iter()
                .filter(|event| model::on_day(event, self.selected.get(), zone))
                .collect()
        };
        set_label(
            w.agenda_title,
            &if self.undated.get() {
                "UNSCHEDULED TASKS".into()
            } else {
                format!(
                    "{}{}",
                    if self.selected.get() == today {
                        "TODAY · "
                    } else {
                        ""
                    },
                    self.selected.get().format("%A, %d %B")
                )
                .to_uppercase()
            },
        );
        if rows.is_empty() {
            pack(
                w.agenda,
                label(
                    if data.get("updated").is_some() {
                        "No events or tasks for this day"
                    } else {
                        "Calendar not connected · cached events appear here"
                    },
                    "muted",
                ),
                false,
            );
        }
        for event in rows {
            let item = gtk_box_new(1, 3);
            let done = event["completed"].as_bool().unwrap_or(false);
            if done {
                class(item, "completed");
            }
            let task = event["type"].as_str() == Some("task");
            let prefix = if task {
                if done {
                    "✓ "
                } else {
                    "☐ "
                }
            } else {
                ""
            };
            let title = event["title"].as_str().unwrap_or("Untitled event");
            let title_widget = label(&format!("{prefix}{title}"), "");
            gtk_label_set_max_width_chars(title_widget, 40);
            tip(title_widget, title);
            pack(item, title_widget, false);
            let mut stamp = event["start"]
                .as_str()
                .and_then(|s| model::instant(s, zone))
                .map(|s| {
                    if event["all_day"].as_bool().unwrap_or(false) {
                        s.format("%a %d %b · All day").to_string()
                    } else {
                        s.format("%a %d %b · %-I:%M %p").to_string()
                    }
                })
                .unwrap_or("No due date".into());
            if task {
                stamp.push_str(if done { " · Completed" } else { " · Task" });
            }
            pack(item, label(&stamp, "muted"), false);
            pack(w.agenda, item, false);
        }
        self.status();
        tip(
            w.status,
            &format!(
                "Calendar timezone: {zone}\nRefresh interval: {} minutes",
                cfg["refresh_minutes"].as_u64().unwrap_or(5)
            ),
        );
    }
    unsafe fn status(&self) {
        let data = self.data.borrow();
        let text = if self.busy.get() {
            "Refreshing…".into()
        } else if self.offline.get() {
            "Offline · keeping cached data".into()
        } else if let Some(stamp) = data["updated"].as_str() {
            model::instant(stamp, model::timezone(&self.cfg.borrow()))
                .map(|v| format!("Updated {}", v.format("%d %b, %-I:%M %p")))
                .unwrap_or("Cached reading".into())
        } else {
            "Offline ready · configure a source to refresh".into()
        };
        set_label(self.widgets.get().status, &text);
    }
    fn refresh(&self) {
        if self.offline_mode || self.busy.replace(true) {
            return;
        }
        self.last_sync.set(Instant::now());
        *self.cfg.borrow_mut() = model::read(&self.config);
        let backend = self.backend.clone();
        let worker = self.worker.clone();
        let kind = self.kind;
        let tx = self.tx.clone();
        let pid = self.child.clone();
        unsafe {
            self.status();
        }
        thread::spawn(move || {
            let python = if kind == Kind::Calendar && backend.join(".venv/bin/python").exists() {
                backend.join(".venv/bin/python")
            } else {
                PathBuf::from("/usr/bin/python3")
            };
            let result = (|| -> bool {
                let mut child = match Command::new(python)
                    .arg(worker)
                    .arg(kind.key())
                    .arg(&backend)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .process_group(0)
                    .spawn()
                {
                    Ok(c) => c,
                    Err(_) => return false,
                };
                pid.store(child.id() as i32, Ordering::SeqCst);
                let begin = Instant::now();
                loop {
                    match child.try_wait() {
                        Ok(Some(status)) => return status.success(),
                        Ok(None) => {}
                        Err(_) => return false,
                    }
                    if begin.elapsed() > Wait::from_secs(150) {
                        unsafe {
                            libc::kill(-(child.id() as i32), libc::SIGKILL);
                        }
                        let _ = child.wait();
                        return false;
                    }
                    thread::sleep(Wait::from_millis(100));
                }
            })();
            pid.store(0, Ordering::SeqCst);
            let _ = tx.send(result);
        });
    }
    unsafe fn action(&self, action: Action) {
        if self.closed.get() {
            return;
        }
        match action {
            Action::Refresh => self.refresh(),
            Action::Profile => self.open_profile(),
            Action::Today => {
                let d = model::today(model::timezone(&self.cfg.borrow()));
                self.selected.set(d);
                self.shown.set((d.year(), d.month()));
                self.undated.set(false);
                self.render();
            }
            Action::Shift(delta) => {
                let (y, m) = self.shown.get();
                let next = model::shifted(y, m, delta);
                if (1901..=9997).contains(&next.0) {
                    self.shown.set(next);
                }
                self.render();
            }
            Action::Day(day) => {
                self.selected.set(day);
                self.shown.set((day.year(), day.month()));
                self.undated.set(false);
                self.render();
            }
            Action::Undated => {
                self.undated.set(true);
                self.render();
            }
            Action::Anchor => {
                let _ = self.save(true);
            }
            Action::Reset => {
                self.place(true);
                let _ = self.save(false);
            }
            Action::Quit => self.quit(),
        }
    }
    fn open_profile(&self) {
        let cfg = self.cfg.borrow();
        let url = if self.kind == Kind::Calendar {
            format!(
                "https://calendar.google.com/calendar/?authuser={}",
                model::encode(cfg["account"].as_str().unwrap_or(""))
            )
        } else {
            let base = match self.kind {
                Kind::Github => "https://github.com/",
                Kind::Codeforces => "https://codeforces.com/profile/",
                _ => "https://leetcode.com/u/",
            };
            format!(
                "{base}{}{}",
                model::encode(cfg[self.kind.key()].as_str().unwrap_or("")),
                if self.kind == Kind::Leetcode { "/" } else { "" }
            )
        };
        let _ = Command::new("xdg-open")
            .arg(url)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    unsafe fn menu(&self, event: P) {
        let menu = gtk_menu_new();
        class(menu, "native-menu");
        let mut actions = vec![
            ("Refresh", Action::Refresh),
            (
                if self.kind == Kind::Calendar {
                    "Open Google Calendar"
                } else {
                    "Open profile"
                },
                Action::Profile,
            ),
        ];
        if self.kind == Kind::Calendar {
            actions.extend([
                ("Today", Action::Today),
                ("Unscheduled tasks", Action::Undated),
            ]);
        }
        actions.extend([
            ("Set position", Action::Anchor),
            ("Reset position", Action::Reset),
            ("Quit widget", Action::Quit),
        ]);
        for (text, action) in actions {
            let item = gtk_menu_item_new_with_label(c(text).as_ptr());
            self.signal(
                item,
                "activate",
                std::mem::transmute::<unsafe extern "C" fn(P, P), Callback>(clicked),
                action,
                "",
            );
            gtk_menu_shell_append(menu, item);
        }
        g_signal_connect_data(
            menu,
            c("selection-done").as_ptr(),
            Some(std::mem::transmute::<unsafe extern "C" fn(P, P), Callback>(
                menu_done,
            )),
            ptr::null_mut(),
            None,
            0,
        );
        gtk_widget_show_all(menu);
        gtk_menu_popup_at_pointer(menu, event);
    }
    unsafe fn geometry(&self) -> Rect {
        let w = self.widgets.get().window;
        let (mut x, mut y, mut width, mut height) = (0, 0, 0, 0);
        gtk_window_get_position(w, &mut x, &mut y);
        gtk_window_get_size(w, &mut width, &mut height);
        Rect {
            x,
            y,
            width,
            height,
        }
    }
    unsafe fn save(&self, anchor: bool) -> std::io::Result<()> {
        let rect = self.geometry();
        let mut pos = model::read(&self.position);
        if !pos.is_object() {
            pos = json!({});
        }
        pos["x"] = json!(rect.x);
        pos["y"] = json!(rect.y);
        pos["width"] = json!(rect.width);
        pos["height"] = json!(rect.height);
        if anchor {
            pos["preferred_position"] = json!({"x":rect.x,"y":rect.y});
        }
        model::write(&self.position, &pos)
    }
    unsafe fn place(&self, anchor: bool) {
        let w = self.widgets.get().window;
        let d = gtk_widget_get_display(w);
        let mut monitor = gdk_display_get_primary_monitor(d);
        if monitor.is_null() {
            monitor = gdk_display_get_monitor(d, 0);
        }
        let mut area = Rect::default();
        gdk_monitor_get_geometry(monitor, &mut area);
        let saved = model::read(&self.position);
        let pos = if anchor {
            saved.get("preferred_position").unwrap_or(&saved)
        } else {
            &saved
        };
        let size = self.geometry();
        let index = match self.kind {
            Kind::Github => 0,
            Kind::Codeforces => 1,
            Kind::Leetcode => 2,
            _ => 0,
        };
        let fallback = if self.kind == Kind::Calendar {
            (area.x + (area.width - size.width - 24).max(0), area.y + 70)
        } else if self.kind == Kind::Leetcode {
            (
                area.x + (area.width as f64 * 0.625) as i32,
                area.y + (area.height as f64 * 0.365) as i32,
            )
        } else {
            (area.x + 24, area.y + 76 + index * 172)
        };
        let mut x = pos["x"].as_i64().unwrap_or(fallback.0 as i64) as i32;
        let mut y = pos["y"].as_i64().unwrap_or(fallback.1 as i64) as i32;
        let mut visible = false;
        for i in 0..gdk_display_get_n_monitors(d) {
            let mut r = Rect::default();
            gdk_monitor_get_geometry(gdk_display_get_monitor(d, i), &mut r);
            if x < r.x + r.width
                && x + size.width > r.x
                && y < r.y + r.height
                && y + size.height > r.y
            {
                visible = true;
            }
        }
        if !visible {
            x = fallback.0;
            y = fallback.1;
        }
        gtk_window_move(w, x, y);
    }
    unsafe fn quit(&self) {
        if self.closed.get() {
            return;
        }
        let _ = self.save(false);
        let pid = self.child.load(Ordering::SeqCst);
        if pid > 0 {
            libc::kill(-pid, libc::SIGTERM);
        }
        gtk_widget_destroy(self.widgets.get().window);
    }
    unsafe fn tick(&self) -> bool {
        if self.closed.get() {
            return false;
        }
        while let Ok(success) = self.rx.try_recv() {
            self.busy.set(false);
            self.offline.set(!success);
            if success {
                *self.data.borrow_mut() = model::read(&self.cache);
            }
            self.render();
        }
        if self.drag.borrow().is_none() && self.dirty.replace(false) {
            let _ = self.save(false);
        }
        self.apply_style(false);
        let minute = Utc::now().timestamp() / 60;
        if self.last_minute.replace(minute) != minute {
            self.render();
        }
        let interval = if self.kind == Kind::Calendar {
            self.cfg.borrow()["refresh_minutes"]
                .as_u64()
                .unwrap_or(5)
                .max(1)
                * 60
        } else {
            3600
        };
        if self.last_sync.get().elapsed() > Wait::from_secs(interval) {
            self.refresh();
        }
        true
    }
    fn graph_geometry(&self) -> (i32, NaiveDate, usize, f64, f64, f64) {
        let data = self.data.borrow();
        let year = data["year"].as_i64().unwrap_or(Utc::now().year() as i64) as i32;
        let year = year.clamp(1900, 9998);
        let first = NaiveDate::from_ymd_opt(year, 1, 1).unwrap();
        let start = first - Duration::days(first.weekday().num_days_from_sunday() as i64);
        let weeks = ((NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap() - start).num_days() + 6)
            as usize
            / 7;
        let (width, height) = unsafe {
            (
                gtk_widget_get_allocated_width(self.widgets.get().graph) as f64,
                gtk_widget_get_allocated_height(self.widgets.get().graph) as f64,
            )
        };
        let step = ((width - 21.) / weeks as f64)
            .min((height - 18.) / 7.)
            .max(2.);
        let ox = 19. + ((width - 19. - weeks as f64 * step) / 2.).max(0.);
        let oy = 14. + ((height - 14. - 7. * step) / 2.).max(0.);
        (year, start, weeks, step, ox, oy)
    }
    fn cell_text(&self, x: f64, y: f64) -> Option<String> {
        let (year, start, weeks, step, ox, oy) = self.graph_geometry();
        if x < ox || y < oy {
            return None;
        }
        let week = ((x - ox) / step).floor() as usize;
        let day = ((y - oy) / step).floor() as usize;
        if week >= weeks || day >= 7 {
            return None;
        }
        let date = start + Duration::days((week * 7 + day) as i64);
        if date.year() != year {
            return None;
        }
        let data = self.data.borrow();
        let item = &data["cells"][date.to_string()];
        let suffix = if item.get("count").is_some_and(Value::is_null) {
            format!("Activity level {}/4", item["level"])
        } else {
            format!(
                "{} {}",
                item["count"].as_i64().unwrap_or(0),
                data["unit"].as_str().unwrap_or("events")
            )
        };
        Some(format!("{} · {suffix}", date.format("%a %d %b %Y")))
    }
    unsafe fn heatmap(&self, cr: P) {
        let (year, start, weeks, step, ox, oy) = self.graph_geometry();
        let data = self.data.borrow();
        let today = model::today(model::timezone(&self.cfg.borrow()));
        let colors = match self.kind {
            Kind::Github => [0x283041, 0x174d36, 0x236d41, 0x37a85b, 0x72df91],
            Kind::Codeforces => [0x283041, 0x283f64, 0x315d94, 0x4682c4, 0x83b7ee],
            _ => [0x283041, 0x624b25, 0x94691f, 0xcb902d, 0xffc451],
        };
        cairo_set_font_size(cr, 9.);
        cairo_set_source_rgb(cr, 0.64, 0.69, 0.77);
        let mut last = 0;
        for week in 0..weeks {
            let day = start + Duration::days(week as i64 * 7 + 3);
            if day.year() == year && day.month() != last {
                cairo_move_to(cr, ox + week as f64 * step, 9.);
                cairo_show_text(cr, c(&day.format("%b").to_string()).as_ptr());
                last = day.month();
            }
        }
        for (row, title) in [(1, "M"), (3, "W"), (5, "F")] {
            cairo_move_to(cr, 1., oy + row as f64 * step + 7.);
            cairo_show_text(cr, c(title).as_ptr());
        }
        for week in 0..weeks {
            for weekday in 0..7 {
                let day = start + Duration::days((week * 7 + weekday) as i64);
                if day.year() != year {
                    continue;
                }
                let level = data["cells"][day.to_string()]["level"]
                    .as_i64()
                    .unwrap_or(0)
                    .clamp(0, 4) as usize;
                let color = colors[level];
                cairo_set_source_rgba(
                    cr,
                    ((color >> 16) & 255) as f64 / 255.,
                    ((color >> 8) & 255) as f64 / 255.,
                    (color & 255) as f64 / 255.,
                    if day > today { 0.3 } else { 1. },
                );
                cairo_rectangle(
                    cr,
                    ox + week as f64 * step,
                    oy + weekday as f64 * step,
                    (step - 2.).max(2.),
                    (step - 2.).max(2.),
                );
                cairo_fill(cr);
            }
        }
    }
    unsafe fn snapshot(&self, path: &Path) -> Result<()> {
        let r = self.geometry();
        let pixels =
            gdk_pixbuf_get_from_window(gdk_get_default_root_window(), r.x, r.y, r.width, r.height);
        if pixels.is_null() {
            return Err("Cannot capture isolated test window".into());
        }
        let result = gdk_pixbuf_savev(
            pixels,
            c(&path.to_string_lossy()).as_ptr(),
            c("png").as_ptr(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        );
        g_object_unref(pixels);
        if result == 0 {
            return Err("Cannot save test preview".into());
        }
        Ok(())
    }
}

unsafe fn event_app<'a>(data: P) -> (&'a Event, &'a App) {
    let e = &*(data as *const Event);
    (e, &*e.app)
}
unsafe extern "C" fn free_event(data: P, _closure: P) {
    drop(Box::from_raw(data as *mut Event));
}
unsafe extern "C" fn clicked(_w: P, data: P) {
    guard(|| {
        let (e, a) = event_app(data);
        a.action(e.action);
    });
}
unsafe extern "C" fn menu_done(w: P, _data: P) {
    gtk_widget_destroy(w);
}
unsafe extern "C" fn menu_press(_w: P, event: P, data: P) -> i32 {
    guard(|| {
        let (_, a) = event_app(data);
        a.menu(event);
    });
    1
}
unsafe extern "C" fn destroyed(_w: P, data: P) {
    guard(|| {
        let (_, a) = event_app(data);
        a.closed.set(true);
        let pid = a.child.load(Ordering::SeqCst);
        if pid > 0 {
            libc::kill(-pid, libc::SIGTERM);
        }
        gtk_main_quit();
    });
}
unsafe extern "C" fn configured(_w: P, _event: P, data: P) -> i32 {
    let (_, a) = event_app(data);
    a.dirty.set(true);
    0
}
unsafe extern "C" fn draw_background(_w: P, cr: P, _data: P) -> i32 {
    cairo_set_operator(cr, 1);
    cairo_set_source_rgba(cr, 0., 0., 0., 0.);
    cairo_paint(cr);
    cairo_set_operator(cr, 2);
    0
}
unsafe extern "C" fn draw_grip(_w: P, cr: P, _data: P) -> i32 {
    cairo_set_source_rgba(cr, 0.6, 0.65, 0.75, 0.6);
    cairo_set_line_width(cr, 1.);
    for n in [5., 10.] {
        cairo_move_to(cr, 16. - n, 16.);
        cairo_line_to(cr, 16., 16. - n);
    }
    cairo_stroke(cr);
    0
}
unsafe extern "C" fn draw_heatmap(_w: P, cr: P, data: P) -> i32 {
    guard(|| {
        let (_, a) = event_app(data);
        a.heatmap(cr);
    });
    0
}
unsafe extern "C" fn graph_tooltip(
    _w: P,
    x: i32,
    y: i32,
    _keyboard: i32,
    tooltip: P,
    data: P,
) -> i32 {
    let (_, a) = event_app(data);
    if let Some(text) = a.cell_text(x as f64, y as f64) {
        gtk_tooltip_set_text(tooltip, c(&text).as_ptr());
        1
    } else {
        0
    }
}
unsafe extern "C" fn graph_motion(_w: P, event: P, data: P) -> i32 {
    guard(|| {
        let (_, a) = event_app(data);
        let (mut x, mut y) = (0., 0.);
        if gdk_event_get_coords(event, &mut x, &mut y) != 0 {
            if let Some(text) = a.cell_text(x, y) {
                set_label(a.widgets.get().status, &text);
            } else {
                a.status();
            }
        }
    });
    0
}
unsafe extern "C" fn graph_leave(_w: P, _event: P, data: P) -> i32 {
    guard(|| {
        let (_, a) = event_app(data);
        a.status();
    });
    0
}
unsafe fn cursor(w: P, name: Option<&str>) {
    let window = gtk_widget_get_window(w);
    if window.is_null() {
        return;
    }
    let p = name
        .map(|name| gdk_cursor_new_from_name(gtk_widget_get_display(w), c(name).as_ptr()))
        .unwrap_or(ptr::null_mut());
    gdk_window_set_cursor(window, p);
    if !p.is_null() {
        g_object_unref(p);
    }
}
unsafe extern "C" fn press(w: P, event: P, data: P) -> i32 {
    let mut button = 0;
    gdk_event_get_button(event, &mut button);
    if button != 1 {
        return 0;
    }
    guard(|| {
        let (e, a) = event_app(data);
        let (mut x, mut y) = (0., 0.);
        if gdk_event_get_root_coords(event, &mut x, &mut y) != 0 {
            *a.drag.borrow_mut() = Some(Drag {
                edge: e.edge,
                start: (x, y),
                rect: a.geometry(),
            });
            gtk_grab_add(w);
        }
    });
    1
}
unsafe extern "C" fn motion(_w: P, event: P, data: P) -> i32 {
    let (_, a) = event_app(data);
    let drag = a.drag.borrow().clone();
    let Some(drag) = drag else { return 0 };
    guard(|| {
        let (mut x, mut y, mut state) = (0., 0., 0);
        gdk_event_get_root_coords(event, &mut x, &mut y);
        gdk_event_get_state(event, &mut state);
        let (dx, dy) = ((x - drag.start.0) as i32, (y - drag.start.1) as i32);
        let window = a.widgets.get().window;
        if drag.edge == "move" {
            gtk_window_move(window, drag.rect.x + dx, drag.rect.y + dy);
        } else {
            let mut minimum = Requisition::default();
            gtk_widget_get_preferred_size(window, &mut minimum, ptr::null_mut());
            let r = model::resized(
                drag.rect,
                drag.edge,
                dx,
                dy,
                (minimum.width, minimum.height),
                state & 1 != 0,
            );
            gtk_window_move(window, r.x, r.y);
            gtk_window_resize(window, r.width, r.height);
        }
        a.dirty.set(true);
    });
    1
}
unsafe extern "C" fn release(w: P, event: P, data: P) -> i32 {
    let (_, a) = event_app(data);
    if a.drag.borrow().is_none() {
        return 0;
    }
    motion(w, event, data);
    guard(|| {
        a.drag.borrow_mut().take();
        gtk_grab_remove(w);
        cursor(w, None);
        a.dirty.set(true);
    });
    1
}
unsafe extern "C" fn enter(w: P, _event: P, data: P) -> i32 {
    guard(|| {
        let (e, _) = event_app(data);
        let name = if e.edge == "move" {
            "move".into()
        } else {
            format!("{}-resize", e.edge)
        };
        cursor(w, Some(&name));
    });
    0
}
unsafe extern "C" fn leave(w: P, _event: P, data: P) -> i32 {
    let (_, a) = event_app(data);
    if a.drag.borrow().is_none() {
        cursor(w, None);
    }
    0
}
unsafe extern "C" fn poll(data: P) -> i32 {
    let a = &*(data as *const App);
    let mut keep = false;
    guard(|| {
        keep = a.tick();
    });
    keep as i32
}
unsafe extern "C" fn terminate(data: P) -> i32 {
    guard(|| {
        (&*(data as *const App)).quit();
    });
    1
}
struct Smoke {
    app: *const App,
    preview: Option<PathBuf>,
    failed: Arc<std::sync::atomic::AtomicBool>,
}
unsafe extern "C" fn smoke(data: P) -> i32 {
    let smoke = Box::from_raw(data as *mut Smoke);
    let a = &*smoke.app;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<()> {
        if a.kind == Kind::Calendar {
            let original = a.shown.get();
            a.action(Action::Shift(1));
            assert_ne!(a.shown.get(), original);
            a.action(Action::Shift(-1));
            assert_eq!(a.shown.get(), original);
            a.action(Action::Undated);
            assert!(a.undated.get());
            a.action(Action::Today);
            assert!(!a.undated.get());
            let list = gtk_container_get_children(a.widgets.get().grid);
            assert!(!list.is_null());
            g_list_free(list);
        } else {
            let (_, _, _, step, ox, oy) = a.graph_geometry();
            assert!(step > 0.);
            let mut found = false;
            for x in 0..54 {
                for y in 0..7 {
                    if a.cell_text(ox + x as f64 * step + 1., oy + y as f64 * step + 1.)
                        .is_some()
                    {
                        found = true;
                    }
                }
            }
            assert!(found);
        }
        a.save(true)?;
        assert!(model::private_mode(&a.position));
        let saved = model::read(&a.position);
        assert!(saved["preferred_position"].is_object());
        if let Some(path) = &smoke.preview {
            a.snapshot(path)?;
        }
        println!(
            "Self-test passed: {} navigation, rendering, position and cache",
            a.kind.key()
        );
        Ok(())
    }));
    if !matches!(result, Ok(Ok(()))) {
        smoke.failed.store(true, Ordering::SeqCst);
        eprintln!("Self-test failed");
    }
    a.quit();
    0
}

pub fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(mode) = args.next() else {
        println!("Usage: laptop-native-widgets calendar|github|codeforces|leetcode [--offline] [--data-root PATH] [--backend-root PATH] [--self-test] [--preview PNG] [--quit-after SECONDS]");
        return Ok(());
    };
    let kind = Kind::parse(&mode).ok_or("Choose calendar, github, codeforces or leetcode")?;
    let (mut root, mut backend, mut preview, mut offline, mut self_test, mut seconds) =
        (None, None, None, false, false, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-root" => root = Some(PathBuf::from(args.next().ok_or("Missing data root")?)),
            "--backend-root" => {
                backend = Some(PathBuf::from(args.next().ok_or("Missing backend root")?))
            }
            "--preview" => {
                preview = Some(PathBuf::from(args.next().ok_or("Missing preview path")?))
            }
            "--offline" => offline = true,
            "--self-test" => self_test = true,
            "--quit-after" => {
                let n: u32 = args.next().ok_or("Missing duration")?.parse()?;
                if !(1..=86400).contains(&n) {
                    return Err("Duration must be 1–86400 seconds".into());
                }
                seconds = Some(n)
            }
            _ => return Err(format!("Unknown argument: {arg}").into()),
        }
    }
    if (self_test || preview.is_some()) && (!offline || root.is_none()) {
        return Err("Self-tests and previews require --offline --data-root PATH".into());
    }
    if let Some(root) = &root {
        fs::create_dir_all(root)?;
    }
    let runtime = root.clone().unwrap_or_else(|| {
        std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })))
    });
    use std::os::unix::fs::OpenOptionsExt;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(runtime.join(if kind == Kind::Calendar {
            "laptop-calendar.lock".into()
        } else {
            format!("laptop-activity-{}.lock", kind.key())
        }))?;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err("This widget is already running".into());
    }
    let app = Box::new(App::new(kind, root, offline, backend));
    let data = (&*app as *const App).cast_mut().cast::<c_void>();
    let failed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    unsafe {
        gtk_init(ptr::null_mut(), ptr::null_mut());
        app.build();
        let poll_id = g_timeout_add(250, Some(poll), data);
        let signals = [
            g_unix_signal_add(libc::SIGTERM, Some(terminate), data),
            g_unix_signal_add(libc::SIGINT, Some(terminate), data),
        ];
        let mut stop_id = 0;
        if self_test {
            let smoke_data = Box::into_raw(Box::new(Smoke {
                app: &*app,
                preview,
                failed: failed.clone(),
            }));
            g_timeout_add(1000, Some(smoke), smoke_data.cast());
        } else if let Some(seconds) = seconds {
            stop_id = g_timeout_add(seconds * 1000, Some(terminate), data);
        }
        if !offline {
            app.refresh();
        }
        println!("Widget ready: {} (PID {})", kind.key(), std::process::id());
        gtk_main();
        if !app.closed.get() {
            app.quit();
        }
        if stop_id != 0 {
            g_source_remove(stop_id);
        }
        g_source_remove(poll_id);
        for id in signals {
            g_source_remove(id);
        }
        g_object_unref(app.widgets.get().css);
    }
    if failed.load(Ordering::SeqCst) {
        return Err("Widget self-test did not pass".into());
    }
    Ok(())
}
