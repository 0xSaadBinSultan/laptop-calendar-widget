//! Small audited GTK3 ABI surface; all widget operations stay on GTK's main thread.
#![allow(dead_code)]
use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};
pub type P = *mut c_void;
pub type Callback = unsafe extern "C" fn();
#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
#[repr(C)]
#[derive(Default)]
pub struct Requisition {
    pub width: i32,
    pub height: i32,
}
#[repr(C)]
pub struct GList {
    pub data: P,
    pub next: *mut GList,
    pub prev: *mut GList,
}
unsafe extern "C" {
    pub fn gtk_init(a: *mut c_int, b: *mut *mut *mut c_char);
    pub fn gtk_main();
    pub fn gtk_main_quit();
    pub fn gtk_window_new(kind: c_int) -> P;
    pub fn gtk_window_set_title(w: P, s: *const c_char);
    pub fn gtk_window_set_decorated(w: P, b: c_int);
    pub fn gtk_window_set_resizable(w: P, b: c_int);
    pub fn gtk_window_set_type_hint(w: P, h: c_int);
    pub fn gtk_window_set_keep_below(w: P, b: c_int);
    pub fn gtk_window_set_skip_taskbar_hint(w: P, b: c_int);
    pub fn gtk_window_set_skip_pager_hint(w: P, b: c_int);
    pub fn gtk_window_set_accept_focus(w: P, b: c_int);
    pub fn gtk_window_set_focus_on_map(w: P, b: c_int);
    pub fn gtk_window_set_default_size(w: P, x: c_int, y: c_int);
    pub fn gtk_window_resize(w: P, x: c_int, y: c_int);
    pub fn gtk_window_move(w: P, x: c_int, y: c_int);
    pub fn gtk_window_get_position(w: P, x: *mut c_int, y: *mut c_int);
    pub fn gtk_window_get_size(w: P, x: *mut c_int, y: *mut c_int);
    pub fn gtk_widget_set_size_request(w: P, x: c_int, y: c_int);
    pub fn gtk_widget_set_app_paintable(w: P, b: c_int);
    pub fn gtk_widget_get_screen(w: P) -> P;
    pub fn gtk_widget_get_display(w: P) -> P;
    pub fn gtk_widget_get_window(w: P) -> P;
    pub fn gtk_widget_set_visual(w: P, v: P);
    pub fn gtk_widget_show_all(w: P);
    pub fn gtk_widget_destroy(w: P);
    pub fn gtk_widget_set_hexpand(w: P, b: c_int);
    pub fn gtk_widget_set_vexpand(w: P, b: c_int);
    pub fn gtk_widget_set_halign(w: P, a: c_int);
    pub fn gtk_widget_set_valign(w: P, a: c_int);
    pub fn gtk_widget_get_allocated_width(w: P) -> c_int;
    pub fn gtk_widget_get_allocated_height(w: P) -> c_int;
    pub fn gtk_widget_set_tooltip_text(w: P, s: *const c_char);
    pub fn gtk_widget_set_has_tooltip(w: P, b: c_int);
    pub fn gtk_widget_get_style_context(w: P) -> P;
    pub fn gtk_style_context_add_class(c: P, s: *const c_char);
    pub fn gtk_widget_add_events(w: P, e: c_int);
    pub fn gtk_widget_queue_draw(w: P);
    pub fn gtk_widget_set_sensitive(w: P, b: c_int);
    pub fn gtk_widget_get_preferred_size(w: P, a: *mut Requisition, b: *mut Requisition);
    pub fn gtk_box_new(o: c_int, s: c_int) -> P;
    pub fn gtk_box_pack_start(b: P, w: P, e: c_int, f: c_int, p: c_uint);
    pub fn gtk_box_pack_end(b: P, w: P, e: c_int, f: c_int, p: c_uint);
    pub fn gtk_container_add(c: P, w: P);
    pub fn gtk_container_get_children(c: P) -> *mut GList;
    pub fn gtk_label_new(s: *const c_char) -> P;
    pub fn gtk_label_set_text(w: P, s: *const c_char);
    pub fn gtk_label_set_xalign(w: P, a: f32);
    pub fn gtk_label_set_ellipsize(w: P, m: c_int);
    pub fn gtk_label_set_line_wrap(w: P, b: c_int);
    pub fn gtk_label_set_max_width_chars(w: P, n: c_int);
    pub fn gtk_button_new_with_label(s: *const c_char) -> P;
    pub fn gtk_button_set_focus_on_click(w: P, b: c_int);
    pub fn gtk_button_clicked(w: P);
    pub fn gtk_grid_new() -> P;
    pub fn gtk_grid_set_column_homogeneous(w: P, b: c_int);
    pub fn gtk_grid_set_row_spacing(w: P, n: c_uint);
    pub fn gtk_grid_set_column_spacing(w: P, n: c_uint);
    pub fn gtk_grid_attach(w: P, c: P, x: c_int, y: c_int, width: c_int, height: c_int);
    pub fn gtk_scrolled_window_new(a: P, b: P) -> P;
    pub fn gtk_scrolled_window_set_policy(w: P, h: c_int, v: c_int);
    pub fn gtk_scrolled_window_set_min_content_height(w: P, h: c_int);
    pub fn gtk_scrolled_window_set_propagate_natural_height(w: P, b: c_int);
    pub fn gtk_overlay_new() -> P;
    pub fn gtk_overlay_add_overlay(w: P, c: P);
    pub fn gtk_event_box_new() -> P;
    pub fn gtk_event_box_set_visible_window(w: P, b: c_int);
    pub fn gtk_event_box_set_above_child(w: P, b: c_int);
    pub fn gtk_drawing_area_new() -> P;
    pub fn gtk_grab_add(w: P);
    pub fn gtk_grab_remove(w: P);
    pub fn gtk_css_provider_new() -> P;
    pub fn gtk_css_provider_load_from_data(p: P, s: *const c_char, len: isize, e: *mut P) -> c_int;
    pub fn gtk_style_context_add_provider_for_screen(s: P, p: P, priority: c_uint);
    pub fn gtk_menu_new() -> P;
    pub fn gtk_menu_item_new_with_label(s: *const c_char) -> P;
    pub fn gtk_menu_shell_append(m: P, w: P);
    pub fn gtk_menu_popup_at_pointer(m: P, e: P);
    pub fn gtk_tooltip_set_text(t: P, s: *const c_char);
    pub fn g_signal_connect_data(
        i: P,
        s: *const c_char,
        f: Option<Callback>,
        d: P,
        n: Option<unsafe extern "C" fn(P, P)>,
        flags: c_int,
    ) -> c_ulong;
    pub fn g_timeout_add(
        interval: c_uint,
        f: Option<unsafe extern "C" fn(P) -> c_int>,
        d: P,
    ) -> c_uint;
    pub fn g_unix_signal_add(
        sig: c_int,
        f: Option<unsafe extern "C" fn(P) -> c_int>,
        d: P,
    ) -> c_uint;
    pub fn g_source_remove(id: c_uint) -> c_int;
    pub fn g_list_free(l: *mut GList);
    pub fn g_object_unref(p: P);
    pub fn gdk_screen_get_rgba_visual(s: P) -> P;
    pub fn gdk_display_get_primary_monitor(d: P) -> P;
    pub fn gdk_display_get_monitor(d: P, n: c_int) -> P;
    pub fn gdk_display_get_n_monitors(d: P) -> c_int;
    pub fn gdk_monitor_get_geometry(m: P, r: *mut Rect);
    pub fn gdk_event_get_root_coords(e: P, x: *mut f64, y: *mut f64) -> c_int;
    pub fn gdk_event_get_coords(e: P, x: *mut f64, y: *mut f64) -> c_int;
    pub fn gdk_event_get_button(e: P, b: *mut c_uint) -> c_int;
    pub fn gdk_event_get_state(e: P, s: *mut c_uint) -> c_int;
    pub fn gdk_cursor_new_from_name(d: P, s: *const c_char) -> P;
    pub fn gdk_window_set_cursor(w: P, c: P);
    pub fn gdk_get_default_root_window() -> P;
    pub fn gdk_pixbuf_get_from_window(w: P, x: c_int, y: c_int, width: c_int, height: c_int) -> P;
    pub fn gdk_pixbuf_savev(
        p: P,
        file: *const c_char,
        kind: *const c_char,
        keys: *mut *mut c_char,
        values: *mut *mut c_char,
        error: *mut P,
    ) -> c_int;
    pub fn cairo_set_operator(c: P, o: c_int);
    pub fn cairo_set_source_rgba(c: P, r: f64, g: f64, b: f64, a: f64);
    pub fn cairo_set_source_rgb(c: P, r: f64, g: f64, b: f64);
    pub fn cairo_paint(c: P);
    pub fn cairo_rectangle(c: P, x: f64, y: f64, w: f64, h: f64);
    pub fn cairo_fill(c: P);
    pub fn cairo_move_to(c: P, x: f64, y: f64);
    pub fn cairo_line_to(c: P, x: f64, y: f64);
    pub fn cairo_set_line_width(c: P, w: f64);
    pub fn cairo_stroke(c: P);
    pub fn cairo_set_font_size(c: P, s: f64);
    pub fn cairo_show_text(c: P, s: *const c_char);
}
