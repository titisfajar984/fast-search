pub mod icons;
pub mod theme;

use crate::file_ops::{export_results_csv, export_results_txt, move_to_recycle_bin, rename_entry};
use crate::indexer::{cache, start_background_indexer, IndexCommand, IndexStore};
use crate::media::format_media_time;
use crate::model::{
    format_bytes, format_timestamp, trim_process_memory, AppConfig, DisplayEntry, DriveInfo,
    FileCategory, IndexMethod, SortField, ViewMode,
};
use crate::preview::{PreviewContent, PreviewController};
use crate::search::{execute_search, SearchOptions};
use crate::tray::{SystemAction, SystemIntegration};
use crate::ui::theme::Palette;
use egui::{
    vec2, Align, Button, Color32, CursorIcon, Frame, Key, Layout, Margin, Rect, RichText, Rounding,
    Sense, Stroke, TextEdit, ViewportCommand,
};
use std::collections::HashSet;
use std::process::Command;
use std::sync::mpsc::Sender;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

const MAX_RECENT_SEARCHES: usize = 8;

pub struct FastSearchApp {
    store: Arc<RwLock<IndexStore>>,
    cmd_tx: Sender<IndexCommand>,
    config: AppConfig,
    pinned_set: HashSet<String>,

    query: String,
    view_mode: ViewMode,
    chip_category: FileCategory,
    expanded_category: Option<FileCategory>,
    selected_subfilter: Option<(&'static str, &'static [&'static str])>,
    pinned_only: bool,
    selected_drive: Option<char>,
    sort_field: SortField,
    sort_asc: bool,

    results: Vec<DisplayEntry>,
    total_matched: usize,
    reclaimable_bytes: u64,
    duplicate_groups: usize,
    last_search_ms: f64,
    content_search_active: bool,
    last_revision: u64,
    search_dirty: bool,
    selected_idx: Option<usize>,

    preview: PreviewController,
    last_pdf_scroll: Instant,
    logo_texture: Option<egui::TextureHandle>,
    sys: SystemIntegration,
    window_visible: bool,
    force_exit: bool,
    sidebar_collapsed: bool,

    settings_open: bool,
    help_open: bool,
    new_exclude_input: String,

    // Safe modals for Recycle Bin delete & F2 Rename
    confirm_delete_path: Option<(String, String)>, // (path, name)
    rename_dialog: Option<(String, String, Option<String>)>, // (old_path, edit_name, error)

    toast_msg: Option<(String, Instant)>,
    focus_search_next_frame: bool,
}

impl FastSearchApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_theme(&cc.egui_ctx);

        let config = cache::load_config();
        let pinned_set: HashSet<String> = config.pinned_paths.iter().cloned().collect();
        let store = Arc::new(RwLock::new(IndexStore::default()));
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel();

        start_background_indexer(
            Arc::clone(&store),
            config.excluded_folders.clone(),
            cmd_rx,
            cc.egui_ctx.clone(),
        );

        let logo_texture = load_logo_texture(&cc.egui_ctx);
        let preview = PreviewController::new(cc.egui_ctx.clone());
        let sys = SystemIntegration::init(cc.egui_ctx.clone());

        Self {
            store,
            cmd_tx,
            config,
            pinned_set,
            query: String::new(),
            view_mode: ViewMode::Search,
            chip_category: FileCategory::All,
            expanded_category: None,
            selected_subfilter: None,
            pinned_only: false,
            selected_drive: None,
            sort_field: SortField::Name,
            sort_asc: true,
            results: Vec::new(),
            total_matched: 0,
            reclaimable_bytes: 0,
            duplicate_groups: 0,
            last_search_ms: 0.0,
            content_search_active: false,
            last_revision: 0,
            search_dirty: true,
            selected_idx: None,
            preview,
            last_pdf_scroll: Instant::now(),
            logo_texture,
            sys,
            window_visible: true,
            force_exit: false,
            sidebar_collapsed: false,
            settings_open: false,
            help_open: false,
            new_exclude_input: String::new(),
            confirm_delete_path: None,
            rename_dialog: None,
            toast_msg: None,
            focus_search_next_frame: true,
        }
    }

    fn run_search_now(&mut self) {
        let search_out = if let Ok(store) = self.store.read() {
            let sub_exts = self.selected_subfilter.map(|(_, exts)| exts).unwrap_or(&[]);
            let opts = SearchOptions {
                raw_query: &self.query,
                view_mode: self.view_mode,
                chip_category: self.chip_category,
                sub_extensions: sub_exts,
                selected_drive: self.selected_drive,
                include_offline: self.config.show_offline_drives,
                fuzzy_enabled: self.config.fuzzy_search,
                pinned_only: self.pinned_only,
                pinned_set: &self.pinned_set,
                sort_field: self.sort_field,
                sort_asc: self.sort_asc,
            };
            let out = execute_search(&store, &opts);
            Some((out, store.revision))
        } else {
            None
        };

        if let Some((out, rev)) = search_out {
            self.results = out.items;
            self.total_matched = out.total_matched;
            self.reclaimable_bytes = out.reclaimable_bytes;
            self.duplicate_groups = out.duplicate_groups;
            self.last_search_ms = out.elapsed_ms;
            self.content_search_active = out.content_search_active;
            self.last_revision = rev;
            self.search_dirty = false;

            if self.results.is_empty() {
                self.selected_idx = None;
                self.preview.release_memory();
            } else if self.selected_idx.is_none_or(|i| i >= self.results.len()) {
                self.selected_idx = Some(0);
            }
            self.trigger_preview_for_selection();
        }
    }

    fn record_recent_search(&mut self) {
        let q = self.query.trim().to_string();
        if q.len() < 2 {
            return;
        }
        self.config.recent_searches.retain(|x| x != &q);
        self.config.recent_searches.insert(0, q);
        if self.config.recent_searches.len() > MAX_RECENT_SEARCHES {
            self.config.recent_searches.truncate(MAX_RECENT_SEARCHES);
        }
        cache::save_config(&self.config);
    }

    fn toggle_pin(&mut self, path: &str) {
        if self.pinned_set.contains(path) {
            self.pinned_set.remove(path);
            self.config.pinned_paths.retain(|p| p != path);
            self.set_toast("Dilepas dari Pin");
        } else {
            self.pinned_set.insert(path.to_string());
            self.config.pinned_paths.push(path.to_string());
            self.set_toast("Ditambahkan ke Pin");
        }
        cache::save_config(&self.config);
        if self.pinned_only {
            self.search_dirty = true;
        }
    }

    fn trigger_preview_for_selection(&mut self) {
        if !self.config.preview_open || !self.window_visible {
            return;
        }
        if let Some(idx) = self.selected_idx {
            if let Some(item) = self.results.get(idx) {
                self.preview.request(item);
            }
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast_msg = Some((msg.into(), Instant::now()));
    }

    fn open_file(&mut self, path: &str, is_online: bool) {
        if !is_online {
            self.set_toast("Drive sedang offline. Colokkan drive eksternal untuk membuka file.");
            return;
        }
        self.record_recent_search();
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::UI::Shell::ShellExecuteW;
            use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

            let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
            let target: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                ShellExecuteW(
                    None,
                    PCWSTR(op.as_ptr()),
                    PCWSTR(target.as_ptr()),
                    None,
                    None,
                    SW_SHOWNORMAL,
                );
            }
        }
        #[cfg(not(windows))]
        {
            let _ = Command::new("xdg-open").arg(path).spawn();
        }
    }

    fn reveal_in_explorer(&mut self, path: &str, is_online: bool) {
        if !is_online {
            self.set_toast("Drive sedang offline. Colokkan drive eksternal untuk membuka folder.");
            return;
        }
        self.record_recent_search();
        let arg = format!("/select,{}", path);
        let _ = Command::new("explorer.exe").arg(arg).spawn();
    }

    fn copy_text(&mut self, text: &str, toast: &str) {
        if let Ok(mut cb) = arboard::Clipboard::new() {
            if cb.set_text(text.to_string()).is_ok() {
                self.set_toast(toast);
            }
        }
    }

    fn start_rename(&mut self, path: &str, current_name: &str, is_online: bool) {
        if !is_online {
            self.set_toast("Drive sedang offline — tidak dapat mengubah nama.");
            return;
        }
        self.rename_dialog = Some((path.to_string(), current_name.to_string(), None));
    }

    fn start_delete(&mut self, path: &str, name: &str, is_online: bool) {
        if !is_online {
            self.set_toast("Drive sedang offline — tidak dapat menghapus file.");
            return;
        }
        self.confirm_delete_path = Some((path.to_string(), name.to_string()));
    }

    fn execute_export(&mut self, as_csv: bool) {
        if self.results.is_empty() {
            self.set_toast("Tidak ada hasil untuk di-export.");
            return;
        }
        let res = if as_csv {
            export_results_csv(&self.results)
        } else {
            export_results_txt(&self.results)
        };
        match res {
            Ok(out_path) => {
                let p_str = out_path.to_string_lossy().into_owned();
                let fname = out_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p_str.clone());
                self.set_toast(format!("Berhasil export: {}", fname));
                self.reveal_in_explorer(&p_str, true);
            }
            Err(e) => self.set_toast(e),
        }
    }

    fn hide_to_tray(&mut self, ctx: &egui::Context) {
        self.window_visible = false;
        self.preview.release_memory();
        trim_process_memory();
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, ShowWindow, SW_HIDE};
            let title: Vec<u16> = "fast-search"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            if let Ok(hwnd) = unsafe { FindWindowW(None, PCWSTR(title.as_ptr())) } {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                return;
            }
        }
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }

    fn show_from_tray(&mut self, ctx: &egui::Context) {
        self.window_visible = true;
        self.focus_search_next_frame = true;
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::UI::WindowsAndMessaging::{
                FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
            };
            let title: Vec<u16> = "fast-search"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            if let Ok(hwnd) = unsafe { FindWindowW(None, PCWSTR(title.as_ptr())) } {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                }
            }
        }
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        self.trigger_preview_for_selection();
    }

    fn handle_system_events(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().focused == Some(true)) {
            self.window_visible = true;
        }

        if ctx.input(|i| i.viewport().close_requested())
            && !self.force_exit
            && self.config.minimize_to_tray
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide_to_tray(ctx);
        }

        for action in self.sys.poll_actions() {
            match action {
                SystemAction::ToggleWindow => {
                    if self.window_visible {
                        self.hide_to_tray(ctx);
                    } else {
                        self.show_from_tray(ctx);
                    }
                }
                SystemAction::ShowWindow => {
                    self.show_from_tray(ctx);
                }
                SystemAction::ExitApp => {
                    self.force_exit = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if !self.window_visible {
            return;
        }
        if ctx.input(|i| i.modifiers.ctrl && (i.key_pressed(Key::L) || i.key_pressed(Key::F))) {
            self.focus_search_next_frame = true;
        }

        let modal_open = self.settings_open
            || self.help_open
            || self.confirm_delete_path.is_some()
            || self.rename_dialog.is_some();

        if modal_open {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.settings_open = false;
                self.help_open = false;
                self.confirm_delete_path = None;
                self.rename_dialog = None;
            }
            return;
        }

        if !self.results.is_empty() {
            if ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
                let next = match self.selected_idx {
                    Some(i) => (i + 1).min(self.results.len() - 1),
                    None => 0,
                };
                self.selected_idx = Some(next);
                self.trigger_preview_for_selection();
            } else if ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
                let prev = match self.selected_idx {
                    Some(i) => i.saturating_sub(1),
                    None => 0,
                };
                self.selected_idx = Some(prev);
                self.trigger_preview_for_selection();
            } else if ctx.input(|i| i.key_pressed(Key::F2)) {
                if let Some(item) = self.selected_idx.and_then(|i| self.results.get(i)).cloned() {
                    self.start_rename(&item.path, &item.name, item.is_online);
                }
            } else if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::Enter)) {
                if let Some(item) = self.selected_idx.and_then(|i| self.results.get(i)) {
                    let p = item.path.clone();
                    let online = item.is_online;
                    self.reveal_in_explorer(&p, online);
                }
            } else if ctx.input(|i| i.key_pressed(Key::Enter)) {
                if let Some(item) = self.selected_idx.and_then(|i| self.results.get(i)) {
                    let p = item.path.clone();
                    let online = item.is_online;
                    self.open_file(&p, online);
                }
            } else if ctx.input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(Key::C))
            {
                if let Some(item) = self.selected_idx.and_then(|i| self.results.get(i)) {
                    let p = item.path.clone();
                    self.copy_text(&p, "Path disalin ke clipboard");
                }
            }
        }
    }
}

impl eframe::App for FastSearchApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Palette::CANVAS.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_system_events(ctx);
        self.handle_shortcuts(ctx);
        self.preview.poll(ctx);

        let (store_rev, drives, total_files) = if let Ok(s) = self.store.read() {
            (
                s.revision,
                s.drives_sorted(),
                s.total_files(self.config.show_offline_drives),
            )
        } else {
            (self.last_revision, Vec::new(), 0)
        };

        if store_rev != self.last_revision || self.search_dirty {
            self.run_search_now();
        }

        if let Some((_, ts)) = &self.toast_msg {
            if ts.elapsed().as_secs() >= 4 {
                self.toast_msg = None;
            }
        }

        // 1. LEFT SIDEBAR
        let side_w = if self.sidebar_collapsed { 64.0 } else { 224.0 };
        egui::SidePanel::left("left_sidebar")
            .resizable(false)
            .exact_width(side_w)
            .frame(
                Frame::none()
                    .fill(Palette::SURFACE)
                    .inner_margin(Margin::symmetric(12.0, 14.0))
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER)),
            )
            .show(ctx, |ui| {
                self.render_sidebar(ui, &drives);
            });

        // 2. RIGHT SIDE PREVIEW PANE
        if self.config.preview_open {
            egui::SidePanel::right("preview_pane")
                .resizable(true)
                .default_width(370.0)
                .min_width(280.0)
                .max_width(600.0)
                .frame(
                    Frame::none()
                        .fill(Palette::CANVAS)
                        .inner_margin(Margin {
                            left: 0.0,
                            right: 14.0,
                            top: 14.0,
                            bottom: 14.0,
                        }),
                )
                .show(ctx, |ui| {
                    card_frame().show(ui, |ui| {
                        self.render_preview_pane(ui);
                    });
                });
        }

        // 3. CENTRAL CANVAS
        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(Palette::CANVAS)
                    .inner_margin(Margin::same(14.0)),
            )
            .show(ctx, |ui| {
                self.render_top_bar(ui);
                ui.add_space(12.0);
                self.render_overview_strip(ui, &drives, total_files);
                ui.add_space(12.0);
                card_frame()
                    .inner_margin(Margin::same(0.0))
                    .show(ui, |ui| {
                        self.render_results_card(ui);
                    });
            });

        // 4. MODALS
        if self.settings_open {
            self.render_settings_window(ctx);
        }
        if self.help_open {
            self.render_help_window(ctx);
        }
        if self.confirm_delete_path.is_some() {
            self.render_delete_confirm_window(ctx);
        }
        if self.rename_dialog.is_some() {
            self.render_rename_window(ctx);
        }
    }
}

fn card_frame() -> Frame {
    Frame::none()
        .fill(Palette::SURFACE)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .rounding(Rounding::same(14.0))
        .inner_margin(Margin::same(14.0))
}

impl FastSearchApp {
    fn render_sidebar(&mut self, ui: &mut egui::Ui, drives: &[DriveInfo]) {
        ui.horizontal(|ui| {
            if let Some(ref tex) = self.logo_texture {
                ui.add(
                    egui::Image::new(tex)
                        .fit_to_exact_size(vec2(28.0, 28.0))
                        .rounding(Rounding::same(7.0)),
                );
            }
            if !self.sidebar_collapsed {
                ui.label(
                    RichText::new("fast-search")
                        .strong()
                        .size(16.0)
                        .color(Palette::INK),
                );
                ui.label(
                    RichText::new("v1.0.2")
                        .size(10.5)
                        .color(Palette::INK_MUTED),
                );
            }
        });

        ui.add_space(10.0);

        // Scrollable middle section so expanded dropdowns never push the bottom card off-screen
        let bottom_reserve = if self.sidebar_collapsed { 34.0 } else { 132.0 };
        let nav_scroll_h = (ui.available_height() - bottom_reserve).max(120.0);

        egui::ScrollArea::vertical()
            .id_salt("sidebar_main_scroll")
            .max_height(nav_scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let categories = [
                    FileCategory::All,
                    FileCategory::Document,
                    FileCategory::Image,
                    FileCategory::Video,
                    FileCategory::Audio,
                    FileCategory::Archive,
                    FileCategory::Code,
                    FileCategory::Folder,
                ];

                for cat in categories {
                    let subfilters = cat.subfilters();
                    let has_children = !subfilters.is_empty();
                    let is_expanded =
                        !self.sidebar_collapsed && self.expanded_category == Some(cat);
                    let active = self.view_mode == ViewMode::Search
                        && !self.pinned_only
                        && self.chip_category == cat
                        && self.selected_subfilter.is_none();
                    let parent_has_active_child = self.view_mode == ViewMode::Search
                        && !self.pinned_only
                        && self.chip_category == cat
                        && self.selected_subfilter.is_some();

                    if self.sidebar_nav_item(
                        ui,
                        cat,
                        cat.label(),
                        active || parent_has_active_child,
                        None,
                        if has_children { Some(is_expanded) } else { None },
                    ) {
                        self.view_mode = ViewMode::Search;
                        self.pinned_only = false;
                        if has_children {
                            if self.chip_category == cat && self.selected_subfilter.is_none() {
                                // Clicking active parent again toggles dropdown open/closed
                                self.expanded_category =
                                    if is_expanded { None } else { Some(cat) };
                            } else {
                                // Selecting parent shows all items in category & expands dropdown
                                self.chip_category = cat;
                                self.selected_subfilter = None;
                                self.expanded_category = Some(cat);
                            }
                        } else {
                            self.chip_category = cat;
                            self.selected_subfilter = None;
                            self.expanded_category = None;
                        }
                        self.search_dirty = true;
                    }

                    // Render indented Acru-style sub-items with left vertical connector line!
                    if is_expanded {
                        for &(sub_label, sub_exts) in subfilters {
                            let sub_active = self.view_mode == ViewMode::Search
                                && !self.pinned_only
                                && self.chip_category == cat
                                && self.selected_subfilter.map(|(l, _)| l) == Some(sub_label);
                            if self.sidebar_sub_item(ui, sub_label, sub_active) {
                                self.view_mode = ViewMode::Search;
                                self.pinned_only = false;
                                self.chip_category = cat;
                                if sub_active {
                                    self.selected_subfilter = None;
                                } else {
                                    self.selected_subfilter = Some((sub_label, sub_exts));
                                }
                                self.search_dirty = true;
                            }
                        }
                        ui.add_space(2.0);
                    }
                }

                let pin_badge = if self.pinned_set.is_empty() {
                    None
                } else {
                    Some(self.pinned_set.len())
                };
                if self.sidebar_nav_item(
                    ui,
                    FileCategory::Other,
                    "Pin / Favorit",
                    self.view_mode == ViewMode::Search && self.pinned_only,
                    pin_badge,
                    None,
                ) {
                    self.view_mode = ViewMode::Search;
                    self.pinned_only = !self.pinned_only;
                    self.selected_subfilter = None;
                    self.search_dirty = true;
                }

                // Stage 5 — PEMBERSIH / ALAT Section
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                if !self.sidebar_collapsed {
                    ui.label(
                        RichText::new("PEMBERSIH")
                            .size(10.0)
                            .strong()
                            .color(Palette::INK_MUTED),
                    );
                    ui.add_space(2.0);
                }

                if self.sidebar_tool_item(
                    ui,
                    "File Terbesar",
                    self.view_mode == ViewMode::LargestFiles,
                    true,
                ) {
                    if self.view_mode == ViewMode::LargestFiles {
                        self.view_mode = ViewMode::Search;
                    } else {
                        self.view_mode = ViewMode::LargestFiles;
                        self.pinned_only = false;
                    }
                    self.search_dirty = true;
                }

                if self.sidebar_tool_item(
                    ui,
                    "Cari Duplikat",
                    self.view_mode == ViewMode::Duplicates,
                    false,
                ) {
                    if self.view_mode == ViewMode::Duplicates {
                        self.view_mode = ViewMode::Search;
                    } else {
                        self.view_mode = ViewMode::Duplicates;
                        self.pinned_only = false;
                    }
                    self.search_dirty = true;
                }

                if !self.sidebar_collapsed {
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("DRIVES")
                                .size(10.0)
                                .strong()
                                .color(Palette::INK_MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if self.selected_drive.is_some()
                                && ui
                                    .add(
                                        Button::new(
                                            RichText::new("Semua")
                                                .size(10.5)
                                                .color(Palette::LIME_DARK)
                                                .strong(),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                            {
                                self.selected_drive = None;
                                self.search_dirty = true;
                            }
                        });
                    });
                    ui.add_space(3.0);

                    for d in drives {
                        if !d.is_online && !self.config.show_offline_drives {
                            continue;
                        }
                        self.draw_sidebar_drive_item(ui, d);
                    }
                }
            });

        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            let collapse_lbl = if self.sidebar_collapsed {
                ">>"
            } else {
                "<<  Tutup sidebar"
            };
            if ui
                .add(
                    Button::new(RichText::new(collapse_lbl).size(11.8).color(Palette::INK_SECONDARY))
                        .frame(false),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.sidebar_collapsed = !self.sidebar_collapsed;
            }

            if !self.sidebar_collapsed {
                ui.add_space(6.0);
                let mft_active = drives
                    .iter()
                    .any(|d| d.is_online && d.method == IndexMethod::NtfsMft);

                Frame::none()
                    .fill(Palette::SURFACE_SUBTLE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("Pencarian Cepat Aktif")
                                    .strong()
                                    .size(12.0)
                                    .color(Palette::INK),
                            );
                            ui.label(
                                RichText::new(if mft_active {
                                    "Otomatis memantau semua drive real-time."
                                } else {
                                    "Pantau file baru otomatis • Hemat RAM."
                                })
                                .size(10.8)
                                .color(Palette::INK_SECONDARY),
                            );
                            ui.add_space(6.0);
                            let cta = Button::new(
                                RichText::new("Rescan Semua")
                                    .size(11.8)
                                    .strong()
                                    .color(Palette::SURFACE),
                            )
                            .fill(Palette::INK)
                            .stroke(Stroke::NONE)
                            .rounding(Rounding::same(8.0))
                            .min_size(vec2(ui.available_width(), 28.0));
                            if ui.add(cta).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                let _ = self.cmd_tx.send(IndexCommand::RescanAll {
                                    excluded: self.config.excluded_folders.clone(),
                                });
                                self.set_toast("Memindai ulang semua drive...");
                            }
                        });
                    });
            }
        });
    }

    fn sidebar_tool_item(&self, ui: &mut egui::Ui, label: &str, active: bool, is_largest: bool) -> bool {
        let h = 32.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            let bg = if active {
                Palette::LIME_SOFT
            } else if resp.hovered() {
                Palette::SURFACE_SUBTLE
            } else {
                Color32::TRANSPARENT
            };
            if bg != Color32::TRANSPARENT {
                p.rect_filled(rect, Rounding::same(8.0), bg);
            }
            if active {
                let bar = Rect::from_min_size(
                    egui::pos2(rect.left(), rect.top() + 7.0),
                    vec2(3.0, rect.height() - 14.0),
                );
                p.rect_filled(bar, Rounding::same(2.0), Palette::LIME_DARK);
            }

            let icon_rect = Rect::from_center_size(
                egui::pos2(rect.left() + 18.0, rect.center().y),
                vec2(15.0, 15.0),
            );
            let icon_color = if active {
                Palette::LIME_DARK
            } else if is_largest {
                Palette::ARCHIVE
            } else {
                Palette::VIDEO
            };
            if is_largest {
                icons::paint_largest_icon(p, icon_rect, icon_color);
            } else {
                icons::paint_duplicate_icon(p, icon_rect, icon_color);
            }

            if !self.sidebar_collapsed {
                p.text(
                    egui::pos2(rect.left() + 34.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(12.8),
                    if active {
                        Palette::INK
                    } else {
                        Palette::INK_SECONDARY
                    },
                );
            }
        }

        if self.sidebar_collapsed {
            resp.on_hover_text(label).clicked()
        } else {
            resp.clicked()
        }
    }

    fn sidebar_nav_item(
        &self,
        ui: &mut egui::Ui,
        cat: FileCategory,
        label: &str,
        active: bool,
        badge: Option<usize>,
        chevron_expanded: Option<bool>,
    ) -> bool {
        let h = 31.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            let bg = if active {
                Palette::PILL_BG
            } else if resp.hovered() {
                Palette::SURFACE_SUBTLE
            } else {
                Color32::TRANSPARENT
            };
            if bg != Color32::TRANSPARENT {
                p.rect_filled(rect, Rounding::same(8.0), bg);
            }
            if active {
                let bar = Rect::from_min_size(
                    egui::pos2(rect.left(), rect.top() + 7.0),
                    vec2(3.0, rect.height() - 14.0),
                );
                p.rect_filled(bar, Rounding::same(2.0), Palette::INK);
            }

            let icon_rect = Rect::from_center_size(
                egui::pos2(rect.left() + 18.0, rect.center().y),
                vec2(15.0, 15.0),
            );
            icons::paint_category_icon(p, icon_rect, cat);

            if !self.sidebar_collapsed {
                let text_color = if active {
                    Palette::INK
                } else {
                    Palette::INK_SECONDARY
                };
                p.text(
                    egui::pos2(rect.left() + 34.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(12.8),
                    text_color,
                );

                if let Some(count) = badge {
                    let count_str = count.to_string();
                    let badge_w = (count_str.len() as f32 * 7.0 + 12.0).max(22.0);
                    let badge_rect = Rect::from_center_size(
                        egui::pos2(rect.right() - badge_w * 0.5 - 8.0, rect.center().y),
                        vec2(badge_w, 17.0),
                    );
                    p.rect_filled(badge_rect, Rounding::same(9.0), Palette::INK);
                    p.text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        count_str,
                        egui::FontId::proportional(10.0),
                        Palette::SURFACE,
                    );
                } else if let Some(expanded) = chevron_expanded {
                    // Crisp vector chevron (> collapsed, v expanded)
                    let cx = rect.right() - 14.0;
                    let cy = rect.center().y;
                    let c_stroke = Stroke::new(1.4_f32, Palette::INK_MUTED);
                    if expanded {
                        p.line_segment(
                            [egui::pos2(cx - 3.5, cy - 1.5), egui::pos2(cx, cy + 2.0)],
                            c_stroke,
                        );
                        p.line_segment(
                            [egui::pos2(cx, cy + 2.0), egui::pos2(cx + 3.5, cy - 1.5)],
                            c_stroke,
                        );
                    } else {
                        p.line_segment(
                            [egui::pos2(cx - 1.5, cy - 3.5), egui::pos2(cx + 2.0, cy)],
                            c_stroke,
                        );
                        p.line_segment(
                            [egui::pos2(cx + 2.0, cy), egui::pos2(cx - 1.5, cy + 3.5)],
                            c_stroke,
                        );
                    }
                }
            }
        }

        if self.sidebar_collapsed {
            resp.on_hover_text(label).clicked()
        } else {
            resp.clicked()
        }
    }

    /// Indented sub-category item with clean vertical tree line (matching reference sidebar!).
    fn sidebar_sub_item(&self, ui: &mut egui::Ui, label: &str, active: bool) -> bool {
        let h = 26.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            let line_x = rect.left() + 18.0;
            // Subtle vertical connector line on the left
            p.line_segment(
                [egui::pos2(line_x, rect.top()), egui::pos2(line_x, rect.bottom())],
                Stroke::new(1.2_f32, Palette::BORDER),
            );

            let pill_rect = Rect::from_min_max(
                egui::pos2(rect.left() + 26.0, rect.top() + 1.0),
                egui::pos2(rect.right(), rect.bottom() - 1.0),
            );
            if active {
                p.rect_filled(pill_rect, Rounding::same(6.0), Palette::LIME_SOFT);
                p.line_segment(
                    [
                        egui::pos2(line_x, rect.top() + 5.0),
                        egui::pos2(line_x, rect.bottom() - 5.0),
                    ],
                    Stroke::new(2.0_f32, Palette::LIME_DARK),
                );
            } else if resp.hovered() {
                p.rect_filled(pill_rect, Rounding::same(6.0), Palette::SURFACE_SUBTLE);
            }

            p.text(
                egui::pos2(rect.left() + 34.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(12.0),
                if active {
                    Palette::LIME_DARK
                } else {
                    Palette::INK_SECONDARY
                },
            );
        }

        resp.clicked()
    }

    fn draw_sidebar_drive_item(&mut self, ui: &mut egui::Ui, d: &DriveInfo) {
        let active = self.selected_drive == Some(d.letter);
        let h = if d.total_bytes > 0 { 42.0 } else { 30.0 };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            let fill = if active {
                Palette::LIME_SOFT
            } else if resp.hovered() {
                Palette::SURFACE_SUBTLE
            } else {
                Palette::SURFACE
            };
            let stroke = if active {
                Stroke::new(1.0_f32, Palette::LIME)
            } else {
                Stroke::new(1.0_f32, Palette::BORDER)
            };
            p.rect(rect, Rounding::same(9.0), fill, stroke);

            let top_y = rect.top() + 13.0;
            let dot_color = if d.is_scanning {
                Palette::AMBER
            } else if !d.is_online {
                Palette::INK_MUTED
            } else if d.is_external() {
                Palette::IMAGE
            } else {
                Palette::LIME
            };
            p.circle_filled(egui::pos2(rect.left() + 14.0, top_y), 4.0_f32, dot_color);

            let title = if d.label.is_empty() {
                format!("Drive {}:", d.letter)
            } else {
                format!("{}: {}", d.letter, d.label)
            };
            let right_label = if !d.is_online {
                ("OFFLINE".to_string(), Palette::AMBER_TEXT)
            } else if d.is_scanning {
                ("memindai".to_string(), Palette::AMBER_TEXT)
            } else {
                (format_compact(d.file_count), Palette::INK_SECONDARY)
            };

            let title_clip = Rect::from_min_max(
                egui::pos2(rect.left() + 24.0, rect.top()),
                egui::pos2(rect.right() - 56.0, rect.top() + 25.0),
            );
            p.with_clip_rect(title_clip).text(
                egui::pos2(rect.left() + 24.0, top_y),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional(11.8),
                if d.is_online {
                    Palette::INK
                } else {
                    Palette::INK_MUTED
                },
            );

            p.text(
                egui::pos2(rect.right() - 10.0, top_y),
                egui::Align2::RIGHT_CENTER,
                right_label.0,
                egui::FontId::proportional(10.0),
                right_label.1,
            );

            if d.total_bytes > 0 {
                let bar_rect = Rect::from_min_max(
                    egui::pos2(rect.left() + 10.0, rect.bottom() - 11.0),
                    egui::pos2(rect.right() - 10.0, rect.bottom() - 7.0),
                );
                let used = (d.total_bytes.saturating_sub(d.free_bytes) as f32
                    / d.total_bytes as f32)
                    .clamp(0.0, 1.0);
                p.rect_filled(bar_rect, Rounding::same(2.0), Palette::PILL_BG);
                if used > 0.01 {
                    let fill_c = if used > 0.90 {
                        Palette::AMBER
                    } else {
                        Palette::LIME
                    };
                    p.rect_filled(
                        Rect::from_min_size(
                            bar_rect.min,
                            vec2(bar_rect.width() * used, bar_rect.height()),
                        ),
                        Rounding::same(2.0),
                        fill_c,
                    );
                }
            }
        }

        let tip = format!(
            "{}\nStatus: {}\nFile: {}\nKapasitas bebas: {} / {}",
            d.display_name(),
            if d.is_online {
                "Online"
            } else {
                "Offline (tersimpan di cache)"
            },
            format_count(d.file_count),
            format_bytes(d.free_bytes),
            format_bytes(d.total_bytes),
        );

        if resp.on_hover_text(tip).clicked() {
            if self.selected_drive == Some(d.letter) {
                self.selected_drive = None;
            } else {
                self.selected_drive = Some(d.letter);
            }
            self.search_dirty = true;
        }
        ui.add_space(4.0);
    }

    fn render_top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let search_w = (ui.available_width() - 340.0).max(190.0);
            Frame::none()
                .fill(Palette::SURFACE)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::symmetric(12.0, 8.0))
                .show(ui, |ui| {
                    ui.set_width(search_w);
                    ui.horizontal(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
                        icons::draw_search_icon(ui.painter(), icon_rect, Palette::INK_SECONDARY);

                        let resp = ui.add(
                            TextEdit::singleline(&mut self.query)
                                .frame(false)
                                .desired_width(ui.available_width() - 22.0)
                                .hint_text("Cari file atau folder di seluruh laptop..."),
                        );
                        if self.focus_search_next_frame {
                            resp.request_focus();
                            self.focus_search_next_frame = false;
                        }
                        if resp.changed() {
                            self.search_dirty = true;
                        }

                        if !self.query.is_empty()
                            && ui
                                .add(
                                    Button::new(
                                        RichText::new("x")
                                            .color(Palette::INK_SECONDARY)
                                            .strong(),
                                    )
                                    .frame(false),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text("Bersihkan pencarian")
                                .clicked()
                        {
                            self.query.clear();
                            self.search_dirty = true;
                        }
                    });
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Settings
                if ui
                    .add(
                        Button::new(RichText::new("Pengaturan").size(12.0).color(Palette::INK))
                            .fill(Palette::SURFACE)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .rounding(Rounding::same(10.0))
                            .min_size(vec2(0.0, 34.0)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    self.settings_open = true;
                }

                // Help (?)
                if ui
                    .add(
                        Button::new(RichText::new("?").size(12.5).strong().color(Palette::INK))
                            .fill(Palette::SURFACE)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .rounding(Rounding::same(10.0))
                            .min_size(vec2(32.0, 34.0)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Panduan & Shortcut")
                    .clicked()
                {
                    self.help_open = true;
                }

                // Preview toggle
                let preview_btn = if self.config.preview_open {
                    Button::new(
                        RichText::new("Preview")
                            .size(12.0)
                            .strong()
                            .color(Palette::SURFACE),
                    )
                    .fill(Palette::INK)
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(10.0))
                    .min_size(vec2(0.0, 34.0))
                } else {
                    Button::new(RichText::new("Preview").size(12.0).color(Palette::INK))
                        .fill(Palette::SURFACE)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .rounding(Rounding::same(10.0))
                        .min_size(vec2(0.0, 34.0))
                };
                if ui
                    .add(preview_btn)
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    self.config.preview_open = !self.config.preview_open;
                    cache::save_config(&self.config);
                    if self.config.preview_open {
                        self.trigger_preview_for_selection();
                    } else {
                        self.preview.release_memory();
                    }
                }

                // Stage 5 — Export dropdown menu (CSV / TXT)
                let mut do_csv = false;
                let mut do_txt = false;
                ui.menu_button(
                    RichText::new("Export").size(12.0).color(Palette::INK),
                    |ui| {
                        if ui.button("Export ke CSV (Excel)").clicked() {
                            do_csv = true;
                            ui.close_menu();
                        }
                        if ui.button("Export ke TXT (Daftar Teks)").clicked() {
                            do_txt = true;
                            ui.close_menu();
                        }
                    },
                );
                if do_csv {
                    self.execute_export(true);
                } else if do_txt {
                    self.execute_export(false);
                }
            });
        });
    }

    fn render_overview_strip(&mut self, ui: &mut egui::Ui, drives: &[DriveInfo], total_files: usize) {
        card_frame()
            .inner_margin(Margin::symmetric(16.0, 12.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format_count(self.total_matched))
                                    .strong()
                                    .size(21.0)
                                    .color(Palette::INK),
                            );
                            Frame::none()
                                .fill(Palette::LIME_SOFT)
                                .rounding(Rounding::same(6.0))
                                .inner_margin(Margin::symmetric(6.0, 2.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("{:.2} ms", self.last_search_ms))
                                            .size(11.0)
                                            .strong()
                                            .color(Palette::LIME_DARK),
                                    );
                                });

                            match self.view_mode {
                                ViewMode::LargestFiles => {
                                    Frame::none()
                                        .fill(Palette::AMBER_SOFT)
                                        .rounding(Rounding::same(6.0))
                                        .inner_margin(Margin::symmetric(6.0, 2.0))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("Mode File Terbesar")
                                                    .size(11.0)
                                                    .strong()
                                                    .color(Palette::AMBER_TEXT),
                                            );
                                        });
                                }
                                ViewMode::Duplicates => {
                                    Frame::none()
                                        .fill(Palette::AMBER_SOFT)
                                        .rounding(Rounding::same(6.0))
                                        .inner_margin(Margin::symmetric(6.0, 2.0))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} grup duplikat • Potensi hemat {}",
                                                    format_count(self.duplicate_groups),
                                                    format_bytes(self.reclaimable_bytes)
                                                ))
                                                .size(11.0)
                                                .strong()
                                                .color(Palette::AMBER_TEXT),
                                            );
                                        });
                                }
                                ViewMode::Search if self.selected_subfilter.is_some() => {
                                    if let Some((sub_name, _)) = self.selected_subfilter {
                                        Frame::none()
                                            .fill(Palette::PILL_BG)
                                            .rounding(Rounding::same(6.0))
                                            .inner_margin(Margin::symmetric(6.0, 2.0))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} • {}",
                                                        self.chip_category.label(),
                                                        sub_name
                                                    ))
                                                    .size(11.0)
                                                    .strong()
                                                    .color(Palette::INK),
                                                );
                                            });
                                    }
                                }
                                ViewMode::Search if self.content_search_active => {
                                    Frame::none()
                                        .fill(Palette::AMBER_SOFT)
                                        .rounding(Rounding::same(6.0))
                                        .inner_margin(Margin::symmetric(6.0, 2.0))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("Pencarian Isi File")
                                                    .size(11.0)
                                                    .strong()
                                                    .color(Palette::AMBER_TEXT),
                                            );
                                        });
                                }
                                _ => {}
                            }
                        });

                        let subtitle = match self.view_mode {
                            ViewMode::LargestFiles => format!(
                                "Diurutkan dari file terbesar • total {} file di {} drive",
                                format_count(total_files),
                                drives.len()
                            ),
                            ViewMode::Duplicates => {
                                "File dengan nama & ukuran sama persis (klik kanan -> Hapus ke Recycle Bin untuk bersih-bersih)".to_string()
                            }
                            ViewMode::Search => format!(
                                "Ditemukan dari {} file di {} drive",
                                format_count(total_files),
                                drives.len()
                            ),
                        };
                        ui.label(RichText::new(subtitle).size(11.3).color(Palette::INK_SECONDARY));
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let any_scanning = drives.iter().any(|d| d.is_scanning);
                        if any_scanning {
                            Frame::none()
                                .fill(Palette::AMBER_SOFT)
                                .rounding(Rounding::same(8.0))
                                .inner_margin(Margin::symmetric(10.0, 5.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("Sedang memindai drive...")
                                            .size(11.5)
                                            .strong()
                                            .color(Palette::AMBER_TEXT),
                                    );
                                });
                        } else if let Some((ref msg, _)) = self.toast_msg {
                            Frame::none()
                                .fill(Palette::LIME_SOFT)
                                .rounding(Rounding::same(8.0))
                                .inner_margin(Margin::symmetric(10.0, 5.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(msg)
                                            .size(11.5)
                                            .strong()
                                            .color(Palette::LIME_DARK),
                                    );
                                });
                        } else if self.view_mode != ViewMode::Search {
                            if ui
                                .button("Kembali ke Pencarian")
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.view_mode = ViewMode::Search;
                                self.search_dirty = true;
                            }
                        } else if self.query.is_empty() && !self.config.recent_searches.is_empty() {
                            let mut picked: Option<String> = None;
                            for recent in self.config.recent_searches.iter().take(4) {
                                let btn = Button::new(
                                    RichText::new(recent)
                                        .size(11.0)
                                        .color(Palette::INK_SECONDARY),
                                )
                                .fill(Palette::PILL_BG)
                                .stroke(Stroke::NONE)
                                .rounding(Rounding::same(6.0));
                                if ui
                                    .add(btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    picked = Some(recent.clone());
                                }
                            }
                            ui.label(
                                RichText::new("Terakhir:")
                                    .size(11.0)
                                    .color(Palette::INK_MUTED),
                            );
                            if let Some(q) = picked {
                                self.query = q;
                                self.search_dirty = true;
                            }
                        }
                    });
                });
            });
    }

    fn render_results_card(&mut self, ui: &mut egui::Ui) {
        let total_w = ui.available_width();
        let col_type_w = 108.0;
        let col_size_w = 84.0;
        let col_mod_w = 124.0;
        let col_name_w = (total_w * 0.32).clamp(160.0, 320.0);
        let col_path_w =
            (total_w - col_name_w - col_type_w - col_size_w - col_mod_w - 36.0).max(100.0);

        Frame::none()
            .fill(Palette::SURFACE_SUBTLE)
            .inner_margin(Margin::symmetric(14.0, 9.0))
            .rounding(Rounding {
                nw: 14.0,
                ne: 14.0,
                sw: 0.0,
                se: 0.0,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    self.sort_header(ui, "Nama", SortField::Name, col_name_w, Align::LEFT);
                    self.sort_header(ui, "Jenis", SortField::FileType, col_type_w, Align::LEFT);
                    self.sort_header(ui, "Lokasi", SortField::Path, col_path_w, Align::LEFT);
                    self.sort_header(ui, "Ukuran", SortField::Size, col_size_w, Align::RIGHT);
                    self.sort_header(ui, "Diubah", SortField::Modified, col_mod_w, Align::RIGHT);
                });
            });

        let (div_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter()
            .rect_filled(div_rect, Rounding::ZERO, Palette::BORDER);

        if self.results.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new(if self.view_mode == ViewMode::Duplicates {
                        "Mantap! Tidak ditemukan file duplikat yang cocok dengan filter ini."
                    } else if self.pinned_only {
                        "Belum ada file yang di-Pin. Klik kanan hasil lalu pilih 'Pin / Favorit'."
                    } else if self.query.is_empty() {
                        "Memindai drive... hasil akan muncul otomatis."
                    } else {
                        "Tidak ada file yang cocok dengan kata kunci atau filter ini."
                    })
                    .color(Palette::INK_SECONDARY)
                    .size(13.0),
                );
            });
            return;
        }

        let row_height = 32.0;
        let total_rows = self.results.len();
        let mut clicked_row: Option<usize> = None;
        let mut double_clicked_row: Option<usize> = None;
        let mut ctx_open: Option<(String, bool)> = None;
        let mut ctx_reveal: Option<(String, bool)> = None;
        let mut ctx_copy: Option<String> = None;
        let mut ctx_pin: Option<String> = None;
        let mut ctx_rename: Option<(String, String, bool)> = None;
        let mut ctx_delete: Option<(String, String, bool)> = None;
        let mut lazy_meta_updates: Vec<(usize, u64, i64)> = Vec::new();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, row_height, total_rows, |ui, row_range| {
                let font_name = egui::FontId::proportional(12.8);
                let font_meta = egui::FontId::proportional(11.6);
                let font_badge = egui::FontId::proportional(9.2);

                for idx in row_range {
                    let item = &self.results[idx];
                    if item.is_online && item.modified_secs == 0 {
                        if let Ok(m) = std::fs::metadata(&item.path) {
                            let sz = if item.is_dir { 0 } else { m.len() };
                            let ts = m
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                .map(|d| d.as_secs() as i64)
                                .unwrap_or(1);
                            lazy_meta_updates.push((idx, sz, ts));
                        } else {
                            lazy_meta_updates.push((idx, item.size, -1));
                        }
                    }

                    let is_selected = self.selected_idx == Some(idx);
                    let is_pinned = self.pinned_set.contains(&item.path);

                    let (rect, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), row_height),
                        Sense::click(),
                    );
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

                    if ui.is_rect_visible(rect) {
                        let p = ui.painter();
                        let bg = if is_selected {
                            Palette::LIME_SOFT
                        } else if resp.hovered() {
                            Palette::SURFACE_SUBTLE
                        } else {
                            Palette::SURFACE
                        };
                        p.rect_filled(rect, Rounding::ZERO, bg);
                        if is_selected {
                            p.rect_filled(
                                Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                                Rounding::ZERO,
                                Palette::LIME,
                            );
                        }
                        p.line_segment(
                            [
                                egui::pos2(rect.left() + 14.0, rect.bottom()),
                                egui::pos2(rect.right() - 14.0, rect.bottom()),
                            ],
                            Stroke::new(0.6_f32, Palette::BORDER),
                        );

                        let cy = rect.center().y;
                        let x0 = rect.left() + 14.0;

                        let badge_accent = file_type_accent(item.ext(), item.category);
                        p.rect_filled(
                            Rect::from_center_size(egui::pos2(x0 + 5.0, cy), vec2(8.0, 8.0)),
                            Rounding::same(2.0),
                            badge_accent,
                        );
                        let mut text_x = x0 + 16.0;
                        if is_pinned {
                            p.circle_filled(egui::pos2(text_x + 3.0, cy), 3.0_f32, Palette::AMBER);
                            text_x += 11.0;
                        }
                        if item.dup_group_count >= 2 {
                            let tag = format!("{}x", item.dup_group_count);
                            let bw = (tag.len() as f32 * 6.5 + 8.0).max(22.0);
                            let br = Rect::from_min_size(
                                egui::pos2(text_x, cy - 7.5),
                                vec2(bw, 15.0),
                            );
                            p.rect_filled(br, Rounding::same(4.0), Palette::AMBER_SOFT);
                            p.text(
                                br.center(),
                                egui::Align2::CENTER_CENTER,
                                tag,
                                font_badge.clone(),
                                Palette::AMBER_TEXT,
                            );
                            text_x += bw + 5.0;
                        }

                        let name_clip = Rect::from_min_max(
                            egui::pos2(text_x, rect.top()),
                            egui::pos2(x0 + col_name_w - 8.0, rect.bottom()),
                        );
                        p.with_clip_rect(name_clip).text(
                            egui::pos2(text_x, cy),
                            egui::Align2::LEFT_CENTER,
                            &item.name,
                            font_name.clone(),
                            if item.is_online {
                                Palette::INK
                            } else {
                                Palette::INK_MUTED
                            },
                        );

                        let type_x = x0 + col_name_w;
                        let type_label = item.type_label();
                        let type_clip = Rect::from_min_max(
                            egui::pos2(type_x, rect.top()),
                            egui::pos2(type_x + col_type_w - 8.0, rect.bottom()),
                        );
                        let (pill_bg, pill_stroke, pill_fg) = if badge_accent == Palette::INK_MUTED
                        {
                            (Palette::PILL_BG, Palette::BORDER, Palette::INK_SECONDARY)
                        } else {
                            let bg = Color32::from_rgba_unmultiplied(
                                badge_accent.r(),
                                badge_accent.g(),
                                badge_accent.b(),
                                24,
                            );
                            let st = Color32::from_rgba_unmultiplied(
                                badge_accent.r(),
                                badge_accent.g(),
                                badge_accent.b(),
                                68,
                            );
                            // Darken slightly for crisp contrast on light background
                            let fg = Color32::from_rgb(
                                ((badge_accent.r() as u16 * 3) / 4) as u8,
                                ((badge_accent.g() as u16 * 3) / 4) as u8,
                                ((badge_accent.b() as u16 * 3) / 4) as u8,
                            );
                            (bg, st, fg)
                        };
                        let type_font = egui::FontId::proportional(10.6);
                        let galley = p.layout_no_wrap(type_label.into_owned(), type_font, pill_fg);
                        let pill_w = (galley.size().x + 12.0).min(col_type_w - 10.0);
                        let pill_r = Rect::from_min_size(
                            egui::pos2(type_x, cy - 9.0),
                            vec2(pill_w, 18.0),
                        );
                        let tp = p.with_clip_rect(type_clip);
                        tp.rect(
                            pill_r,
                            Rounding::same(5.0),
                            pill_bg,
                            Stroke::new(0.75_f32, pill_stroke),
                        );
                        let text_pos = egui::pos2(
                            pill_r.left() + 6.0,
                            cy - galley.size().y * 0.5,
                        );
                        tp.galley(text_pos, galley, pill_fg);

                        let mut path_x = x0 + col_name_w + col_type_w;
                        if !item.is_online {
                            let badge_r = Rect::from_min_size(
                                egui::pos2(path_x, cy - 7.5),
                                vec2(46.0, 15.0),
                            );
                            p.rect_filled(badge_r, Rounding::same(4.0), Palette::AMBER_SOFT);
                            p.text(
                                badge_r.center(),
                                egui::Align2::CENTER_CENTER,
                                "OFFLINE",
                                font_badge.clone(),
                                Palette::AMBER_TEXT,
                            );
                            path_x += 52.0;
                        }
                        let path_clip = Rect::from_min_max(
                            egui::pos2(path_x, rect.top()),
                            egui::pos2(x0 + col_name_w + col_type_w + col_path_w - 8.0, rect.bottom()),
                        );
                        p.with_clip_rect(path_clip).text(
                            egui::pos2(path_x, cy),
                            egui::Align2::LEFT_CENTER,
                            &item.parent_dir,
                            font_meta.clone(),
                            Palette::INK_SECONDARY,
                        );

                        let sz_txt = if item.is_dir || (item.size == 0 && item.modified_secs <= 0)
                        {
                            "-".to_string()
                        } else {
                            format_bytes(item.size)
                        };
                        let size_right =
                            x0 + col_name_w + col_type_w + col_path_w + col_size_w - 4.0;
                        p.text(
                            egui::pos2(size_right, cy),
                            egui::Align2::RIGHT_CENTER,
                            sz_txt,
                            font_meta.clone(),
                            Palette::INK_SECONDARY,
                        );

                        let mod_right = x0
                            + col_name_w
                            + col_type_w
                            + col_path_w
                            + col_size_w
                            + col_mod_w
                            - 4.0;
                        p.text(
                            egui::pos2(mod_right, cy),
                            egui::Align2::RIGHT_CENTER,
                            format_timestamp(item.modified_secs),
                            font_meta.clone(),
                            Palette::INK_MUTED,
                        );
                    }

                    if resp.clicked() {
                        clicked_row = Some(idx);
                    }
                    if resp.double_clicked() {
                        double_clicked_row = Some(idx);
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Buka File  (Enter)").clicked() {
                            ctx_open = Some((item.path.clone(), item.is_online));
                            ui.close_menu();
                        }
                        if ui.button("Buka Folder di Explorer  (Ctrl+Enter)").clicked() {
                            ctx_reveal = Some((item.path.clone(), item.is_online));
                            ui.close_menu();
                        }
                        if ui.button("Copy Full Path  (Ctrl+Shift+C)").clicked() {
                            ctx_copy = Some(item.path.clone());
                            ui.close_menu();
                        }
                        ui.separator();
                        let pin_txt = if is_pinned {
                            "Lepas Pin"
                        } else {
                            "Pin / Favorit"
                        };
                        if ui.button(pin_txt).clicked() {
                            ctx_pin = Some(item.path.clone());
                            ui.close_menu();
                        }
                        if ui.button("Ubah Nama  (F2)").clicked() {
                            ctx_rename =
                                Some((item.path.clone(), item.name.clone(), item.is_online));
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui
                            .button(
                                RichText::new("Hapus ke Recycle Bin").color(Palette::DESTRUCTIVE),
                            )
                            .clicked()
                        {
                            ctx_delete =
                                Some((item.path.clone(), item.name.clone(), item.is_online));
                            ui.close_menu();
                        }
                    });
                }
            });

        for (idx, sz, ts) in lazy_meta_updates {
            if let Some(item) = self.results.get_mut(idx) {
                item.size = sz;
                item.modified_secs = ts;
            }
        }

        if let Some(idx) = clicked_row {
            self.selected_idx = Some(idx);
            self.trigger_preview_for_selection();
        }
        if let Some(idx) = double_clicked_row {
            self.selected_idx = Some(idx);
            if let Some(item) = self.results.get(idx) {
                let p = item.path.clone();
                let online = item.is_online;
                self.open_file(&p, online);
            }
        }
        if let Some((p, online)) = ctx_open {
            self.open_file(&p, online);
        }
        if let Some((p, online)) = ctx_reveal {
            self.reveal_in_explorer(&p, online);
        }
        if let Some(p) = ctx_copy {
            self.copy_text(&p, "Path disalin ke clipboard");
        }
        if let Some(p) = ctx_pin {
            self.toggle_pin(&p);
        }
        if let Some((p, name, online)) = ctx_rename {
            self.start_rename(&p, &name, online);
        }
        if let Some((p, name, online)) = ctx_delete {
            self.start_delete(&p, &name, online);
        }
    }

    fn sort_header(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        field: SortField,
        width: f32,
        align: Align,
    ) {
        let active = self.sort_field == field;
        let text = if active {
            format!("{} {}", label, if self.sort_asc { "^" } else { "v" })
        } else {
            label.to_string()
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if ui.is_rect_visible(rect) {
            let color = if active || resp.hovered() {
                Palette::INK
            } else {
                Palette::INK_SECONDARY
            };
            let (pos, anchor) = if align == Align::RIGHT {
                (
                    egui::pos2(rect.right() - 4.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                )
            } else {
                (
                    egui::pos2(rect.left(), rect.center().y),
                    egui::Align2::LEFT_CENTER,
                )
            };
            ui.painter()
                .text(pos, anchor, text, egui::FontId::proportional(11.8), color);
        }
        if resp.clicked() {
            if self.sort_field == field {
                self.sort_asc = !self.sort_asc;
            } else {
                self.sort_field = field;
                self.sort_asc = true;
            }
            self.search_dirty = true;
        }
    }

    fn render_preview_pane(&mut self, ui: &mut egui::Ui) {
        let Some(selected) = self.selected_idx.and_then(|i| self.results.get(i)).cloned() else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new("Pilih file atau folder untuk melihat pratinjau cepat.")
                        .color(Palette::INK_SECONDARY),
                );
            });
            return;
        };

        let is_pinned = self.pinned_set.contains(&selected.path);

        ui.label(
            RichText::new("Pratinjau")
                .size(11.0)
                .strong()
                .color(Palette::INK_MUTED),
        );
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            icons::draw_category_icon(ui, selected.category, 19.0);
            ui.add(
                egui::Label::new(
                    RichText::new(&selected.name)
                        .size(14.0)
                        .strong()
                        .color(Palette::INK),
                )
                .wrap(),
            );
        });
        ui.add_space(8.0);

        // Quick Actions Row
        ui.horizontal_wrapped(|ui| {
            let open_btn = Button::new(RichText::new("Buka").color(Palette::SURFACE).strong())
                .fill(if selected.is_online {
                    Palette::INK
                } else {
                    Palette::INK_MUTED
                })
                .stroke(Stroke::NONE)
                .rounding(Rounding::same(8.0));
            if ui
                .add_enabled(selected.is_online, open_btn)
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.open_file(&selected.path, selected.is_online);
            }
            if ui
                .add_enabled(selected.is_online, Button::new("Folder"))
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.reveal_in_explorer(&selected.path, selected.is_online);
            }
            if ui
                .button("Copy")
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.copy_text(&selected.path, "Path disalin ke clipboard");
            }
            let pin_btn = if is_pinned {
                Button::new(RichText::new("Pinned").color(Palette::AMBER_TEXT).strong())
                    .fill(Palette::AMBER_SOFT)
                    .stroke(Stroke::new(1.0_f32, Palette::AMBER))
            } else {
                Button::new("Pin")
            };
            if ui
                .add(pin_btn)
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.toggle_pin(&selected.path);
            }
            if ui
                .add_enabled(selected.is_online, Button::new("Rename"))
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.start_rename(&selected.path, &selected.name, selected.is_online);
            }
            if ui
                .add_enabled(
                    selected.is_online,
                    Button::new(RichText::new("Hapus").color(Palette::DESTRUCTIVE)),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.start_delete(&selected.path, &selected.name, selected.is_online);
            }
        });

        ui.add_space(10.0);

        let preview_height = (ui.available_height() - 148.0).max(180.0);
        let mut next_pdf_page: Option<u32> = None;
        let mut copy_snippet_text: Option<String> = None;
        let mut open_child_path: Option<String> = None;

        Frame::none()
            .fill(Palette::SURFACE_SUBTLE)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .rounding(Rounding::same(12.0))
            .inner_margin(Margin::same(10.0))
            .show(ui, |ui| {
                ui.set_min_height(preview_height);
                ui.set_max_height(preview_height);
                ui.set_width(ui.available_width());

                match self.preview.current.as_ref().map(|p| &p.content) {
                    Some(PreviewContent::Loading) | None => {
                        ui.centered_and_justified(|ui| {
                            ui.label(
                                RichText::new("Memuat pratinjau...")
                                    .size(12.0)
                                    .color(Palette::INK_SECONDARY),
                            );
                        });
                    }
                    Some(PreviewContent::Offline { drive_label }) => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(28.0);
                            ui.label(
                                RichText::new("DRIVE OFFLINE")
                                    .strong()
                                    .size(13.0)
                                    .color(Palette::AMBER_TEXT),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!(
                                    "File tersimpan di {}. Colokkan kembali drive eksternal untuk membuka atau melihat pratinjau.",
                                    drive_label
                                ))
                                .color(Palette::INK_SECONDARY)
                                .size(12.0),
                            );
                        });
                    }
                    // LIVE VIDEO PLAYER inside Preview Pane!
                    Some(PreviewContent::VideoPlayer) => {
                        ui.vertical_centered(|ui| {
                            let video_box_h = (preview_height - 74.0).max(110.0);
                            if let Some(ref err) = self.preview.video.error {
                                ui.add_space(24.0);
                                ui.label(
                                    RichText::new(err)
                                        .size(12.0)
                                        .color(Palette::INK_SECONDARY),
                                );
                            } else if let Some(ref tex) = self.preview.video.texture {
                                let max_w = ui.available_width() - 4.0;
                                let img_resp = ui
                                    .add(
                                        egui::Image::new(tex)
                                            .max_size(vec2(max_w, video_box_h))
                                            .rounding(Rounding::same(8.0))
                                            .sense(Sense::click()),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Klik video untuk Play / Pause");
                                if img_resp.clicked() {
                                    self.preview.video.toggle_play();
                                }
                            } else {
                                ui.add_space(36.0);
                                ui.label(
                                    RichText::new("Memuat frame video...")
                                        .size(12.0)
                                        .color(Palette::INK_SECONDARY),
                                );
                            }

                            ui.add_space(8.0);

                            // Scrubber slider
                            let dur = self.preview.video.duration_secs.max(0.01);
                            let mut ratio = (self.preview.video.pos_secs / dur).clamp(0.0, 1.0);
                            ui.spacing_mut().slider_width = (ui.available_width() - 12.0).max(120.0);
                            if ui
                                .add(
                                    egui::Slider::new(&mut ratio, 0.0..=1.0)
                                        .show_value(false),
                                )
                                .changed()
                            {
                                self.preview.video.seek_ratio(ratio);
                            }

                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let play_lbl = if self.preview.video.is_playing {
                                    "Pause"
                                } else if self.preview.video.ended {
                                    "Putar Ulang"
                                } else {
                                    "Play"
                                };
                                let play_btn = Button::new(
                                    RichText::new(play_lbl)
                                        .size(11.5)
                                        .strong()
                                        .color(Palette::SURFACE),
                                )
                                .fill(Palette::INK)
                                .stroke(Stroke::NONE)
                                .rounding(Rounding::same(7.0));
                                if ui
                                    .add(play_btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.preview.video.toggle_play();
                                }

                                ui.label(
                                    RichText::new(format!(
                                        "{} / {}",
                                        format_media_time(self.preview.video.pos_secs),
                                        format_media_time(self.preview.video.duration_secs)
                                    ))
                                    .monospace()
                                    .size(11.0)
                                    .color(Palette::INK_SECONDARY),
                                );

                                if let Some((w, h)) = self.preview.video.resolution {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!("{}x{}", w, h))
                                                .size(10.5)
                                                .color(Palette::INK_MUTED),
                                        );
                                    });
                                }
                            });
                        });
                    }
                    // LIVE AUDIO PLAYER inside Preview Pane!
                    Some(PreviewContent::AudioPlayer) => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(22.0);
                            icons::draw_category_icon(ui, FileCategory::Audio, 42.0);
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(&selected.name)
                                    .strong()
                                    .size(13.0)
                                    .color(Palette::INK),
                            );
                            ui.add_space(12.0);

                            let dur = self.preview.audio.duration_secs.max(0.01);
                            let mut ratio = (self.preview.audio.pos_secs / dur).clamp(0.0, 1.0);
                            ui.spacing_mut().slider_width = (ui.available_width() - 24.0).max(120.0);
                            if ui
                                .add(
                                    egui::Slider::new(&mut ratio, 0.0..=1.0)
                                        .show_value(false),
                                )
                                .changed()
                            {
                                self.preview.audio.seek_ratio(ratio);
                            }

                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let play_lbl = if self.preview.audio.is_playing {
                                    "Pause"
                                } else {
                                    "Play Audio"
                                };
                                let play_btn = Button::new(
                                    RichText::new(play_lbl)
                                        .size(12.0)
                                        .strong()
                                        .color(Palette::SURFACE),
                                )
                                .fill(Palette::INK)
                                .stroke(Stroke::NONE)
                                .rounding(Rounding::same(8.0));
                                if ui
                                    .add(play_btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.preview.audio.toggle_play();
                                }

                                ui.label(
                                    RichText::new(format!(
                                        "{} / {}",
                                        format_media_time(self.preview.audio.pos_secs),
                                        format_media_time(self.preview.audio.duration_secs)
                                    ))
                                    .monospace()
                                    .size(11.5)
                                    .color(Palette::INK_SECONDARY),
                                );
                            });
                        });
                    }
                    // MULTI-PAGE PDF VIEWER (Prev / Next / Scroll wheel!)
                    Some(PreviewContent::PdfPage {
                        page_index,
                        page_count,
                        ..
                    }) => {
                        let cur_page = *page_index;
                        let total_pages = *page_count;

                        // Navigation toolbar
                        ui.horizontal(|ui| {
                            let can_prev = cur_page > 0;
                            let can_next = cur_page + 1 < total_pages;

                            if ui
                                .add_enabled(can_prev, Button::new("< Prev"))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                next_pdf_page = Some(cur_page - 1);
                            }

                            ui.label(
                                RichText::new(format!(
                                    "Halaman {} / {}",
                                    cur_page + 1,
                                    total_pages
                                ))
                                .strong()
                                .size(11.5)
                                .color(Palette::INK),
                            );

                            if ui
                                .add_enabled(can_next, Button::new("Next >"))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                next_pdf_page = Some(cur_page + 1);
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new("Scroll ganti hal.")
                                        .size(10.0)
                                        .color(Palette::INK_MUTED),
                                );
                            });
                        });

                        ui.add_space(6.0);

                        let pdf_box_h = (preview_height - 44.0).max(120.0);
                        ui.vertical_centered(|ui| {
                            if let Some(ref tex) = self.preview.current_texture {
                                let max_w = ui.available_width() - 4.0;
                                let resp = ui.add(
                                    egui::Image::new(tex)
                                        .max_size(vec2(max_w, pdf_box_h))
                                        .rounding(Rounding::same(6.0)),
                                );
                                // Scroll wheel over PDF page flips pages smoothly!
                                if resp.hovered()
                                    && self.last_pdf_scroll.elapsed() >= Duration::from_millis(220)
                                {
                                    let scroll_y = ui.input(|i| i.raw_scroll_delta.y);
                                    if scroll_y < -8.0 && cur_page + 1 < total_pages {
                                        next_pdf_page = Some(cur_page + 1);
                                        self.last_pdf_scroll = Instant::now();
                                    } else if scroll_y > 8.0 && cur_page > 0 {
                                        next_pdf_page = Some(cur_page - 1);
                                        self.last_pdf_scroll = Instant::now();
                                    }
                                }
                            }
                        });
                    }
                    // IMAGE PREVIEW
                    Some(PreviewContent::Image { caption, .. }) => {
                        let cap = caption.clone();
                        ui.vertical_centered(|ui| {
                            if let Some(ref tex) = self.preview.current_texture {
                                let max_w = ui.available_width() - 4.0;
                                let max_h = preview_height - 28.0;
                                ui.add(
                                    egui::Image::new(tex)
                                        .max_size(vec2(max_w, max_h))
                                        .rounding(Rounding::same(8.0)),
                                );
                            }
                            ui.add_space(4.0);
                            ui.label(RichText::new(cap).size(11.0).color(Palette::INK_SECONDARY));
                        });
                    }
                    // ZIP ARCHIVE INSPECTOR
                    Some(PreviewContent::Archive(listing)) => {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Isi Arsip ZIP ({} item • {})",
                                    format_count(listing.total_entries),
                                    format_bytes(listing.total_uncompressed)
                                ))
                                .strong()
                                .size(12.0)
                                .color(Palette::INK),
                            );
                        });
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for entry in &listing.entries {
                                    ui.horizontal(|ui| {
                                        icons::draw_category_icon(
                                            ui,
                                            if entry.is_dir {
                                                FileCategory::Folder
                                            } else {
                                                FileCategory::Other
                                            },
                                            12.0,
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&entry.name)
                                                    .size(11.5)
                                                    .color(Palette::INK),
                                            )
                                            .truncate(),
                                        );
                                        if !entry.is_dir {
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(format_bytes(
                                                            entry.uncompressed_size,
                                                        ))
                                                        .size(10.5)
                                                        .color(Palette::INK_MUTED),
                                                    );
                                                },
                                            );
                                        }
                                    });
                                }
                                if listing.truncated {
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("... menampilkan 100 item pertama")
                                            .size(10.5)
                                            .color(Palette::INK_MUTED),
                                    );
                                }
                            });
                    }
                    // CODE / TEXT / OFFICE DOCUMENT PREVIEW
                    Some(PreviewContent::Text {
                        snippet,
                        truncated,
                        show_line_numbers,
                        header_note,
                    }) => {
                        ui.horizontal(|ui| {
                            if let Some(note) = header_note {
                                ui.label(
                                    RichText::new(note)
                                        .strong()
                                        .size(11.5)
                                        .color(Palette::LIME_DARK),
                                );
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("Copy Teks")
                                                .size(10.5)
                                                .color(Palette::INK_SECONDARY),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    copy_snippet_text = Some(snippet.clone());
                                }
                            });
                        });
                        ui.add_space(2.0);
                        egui::ScrollArea::both()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if *show_line_numbers {
                                    let numbered: String = snippet
                                        .lines()
                                        .take(400)
                                        .enumerate()
                                        .map(|(i, l)| format!("{:>3} | {}", i + 1, l))
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(numbered)
                                                .monospace()
                                                .size(11.0)
                                                .color(Palette::INK),
                                        )
                                        .selectable(true),
                                    );
                                } else {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(snippet)
                                                .size(12.0)
                                                .color(Palette::INK),
                                        )
                                        .wrap()
                                        .selectable(true),
                                    );
                                }
                                if *truncated {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(
                                            "... (ditampilkan 64 KB pertama agar tetap instan)",
                                        )
                                        .size(11.0)
                                        .color(Palette::AMBER_TEXT),
                                    );
                                }
                            });
                    }
                    // FOLDER PREVIEW (clickable children!)
                    Some(PreviewContent::Folder {
                        item_count,
                        children,
                        truncated,
                    }) => {
                        ui.label(
                            RichText::new(format!(
                                "Isi folder ({}{} item)",
                                item_count,
                                if *truncated { "+" } else { "" }
                            ))
                            .strong()
                            .size(12.0)
                            .color(Palette::INK),
                        );
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for (name, is_dir) in children {
                                    ui.horizontal(|ui| {
                                        icons::draw_category_icon(
                                            ui,
                                            if *is_dir {
                                                FileCategory::Folder
                                            } else {
                                                FileCategory::Other
                                            },
                                            13.0,
                                        );
                                        let r = ui
                                            .add(
                                                Button::new(
                                                    RichText::new(name)
                                                        .size(11.8)
                                                        .color(Palette::INK),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        if r.double_clicked() {
                                            let child_full = if selected.path.ends_with('\\') {
                                                format!("{}{}", selected.path, name)
                                            } else {
                                                format!("{}\\{}", selected.path, name)
                                            };
                                            open_child_path = Some(child_full);
                                        }
                                    });
                                }
                            });
                    }
                    Some(PreviewContent::BinaryInfo { note }) => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(36.0);
                            ui.label(RichText::new(note).size(12.2).color(Palette::INK_SECONDARY));
                        });
                    }
                    Some(PreviewContent::Error(err)) => {
                        ui.label(RichText::new(err).size(12.0).color(Palette::DESTRUCTIVE));
                    }
                }
            });

        if let Some(p) = next_pdf_page {
            self.preview.request_pdf_page(p);
        }
        if let Some(txt) = copy_snippet_text {
            self.copy_text(&txt, "Isi teks disalin ke clipboard");
        }
        if let Some(cp) = open_child_path {
            self.open_file(&cp, true);
        }

        ui.add_space(10.0);

        let (eff_size, eff_mod) = self
            .preview
            .current
            .as_ref()
            .filter(|p| p.path == selected.path)
            .map(|p| (p.size, p.modified_secs))
            .unwrap_or((selected.size, selected.modified_secs));

        let ext = selected.ext();
        egui::Grid::new("meta_grid")
            .num_columns(2)
            .spacing([12.0, 5.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Jenis").size(11.5).color(Palette::INK_MUTED));
                let detail_type = {
                    let lbl = selected.type_label();
                    if selected.is_dir || ext.is_empty() || lbl.contains('·') {
                        lbl.into_owned()
                    } else {
                        format!("{} ({})", selected.category.label(), lbl)
                    }
                };
                ui.label(
                    RichText::new(detail_type)
                        .size(11.5)
                        .strong()
                        .color(Palette::INK),
                );
                ui.end_row();

                ui.label(RichText::new("Ukuran").size(11.5).color(Palette::INK_MUTED));
                ui.label(
                    RichText::new(if selected.is_dir {
                        "-".to_string()
                    } else {
                        format_bytes(eff_size)
                    })
                    .size(11.5)
                    .color(Palette::INK),
                );
                ui.end_row();

                ui.label(RichText::new("Diubah").size(11.5).color(Palette::INK_MUTED));
                ui.label(
                    RichText::new(format_timestamp(eff_mod))
                        .size(11.5)
                        .color(Palette::INK),
                );
                ui.end_row();

                ui.label(RichText::new("Drive").size(11.5).color(Palette::INK_MUTED));
                ui.label(
                    RichText::new(format!(
                        "{} ({})",
                        selected.drive_label,
                        if selected.is_online {
                            "Online"
                        } else {
                            "Offline"
                        }
                    ))
                    .size(11.5)
                    .strong()
                    .color(if selected.is_online {
                        Palette::LIME_DARK
                    } else {
                        Palette::AMBER_TEXT
                    }),
                );
                ui.end_row();
            });

        ui.add_space(6.0);
        ui.label(
            RichText::new(&selected.path)
                .monospace()
                .size(10.5)
                .color(Palette::INK_SECONDARY),
        );
    }

    fn render_delete_confirm_window(&mut self, ctx: &egui::Context) {
        let Some((path, name)) = self.confirm_delete_path.clone() else {
            return;
        };
        let mut close_modal = false;
        let mut confirmed = false;

        egui::Window::new("Pindah ke Recycle Bin?")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("Pindahkan \"{}\" ke Windows Recycle Bin?", name))
                        .strong()
                        .size(13.5)
                        .color(Palette::INK),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(&path)
                        .monospace()
                        .size(11.0)
                        .color(Palette::INK_SECONDARY),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Aman — file tidak dihapus permanen dan masih bisa dikembalikan dari Recycle Bin.")
                        .size(11.5)
                        .color(Palette::LIME_DARK),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let del_btn = Button::new(
                        RichText::new("Pindahkan ke Recycle Bin")
                            .color(Palette::SURFACE)
                            .strong(),
                    )
                    .fill(Palette::DESTRUCTIVE)
                    .stroke(Stroke::NONE);
                    if ui.add(del_btn).clicked() {
                        confirmed = true;
                        close_modal = true;
                    }
                    if ui.button("Batal").clicked() {
                        close_modal = true;
                    }
                });
            });

        if confirmed {
            self.preview.invalidate_path(&path);
            match move_to_recycle_bin(&path) {
                Ok(()) => {
                    if let Ok(mut s) = self.store.write() {
                        s.remove_path(&path);
                    }
                    self.search_dirty = true;
                    self.set_toast(format!("\"{}\" dipindahkan ke Recycle Bin", name));
                }
                Err(e) => self.set_toast(e),
            }
        }
        if close_modal {
            self.confirm_delete_path = None;
        }
    }

    fn render_rename_window(&mut self, ctx: &egui::Context) {
        let Some((old_path, mut edit_name, mut err_msg)) = self.rename_dialog.take() else {
            return;
        };
        let mut close_modal = false;
        let mut do_rename = false;

        egui::Window::new("Ubah Nama")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Masukkan nama baru:")
                        .size(12.5)
                        .color(Palette::INK),
                );
                ui.add_space(6.0);
                let resp = ui.add(
                    TextEdit::singleline(&mut edit_name).desired_width(ui.available_width()),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    do_rename = true;
                }
                if let Some(ref e) = err_msg {
                    ui.add_space(4.0);
                    ui.label(RichText::new(e).size(11.5).color(Palette::DESTRUCTIVE));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let save_btn = Button::new(
                        RichText::new("Simpan")
                            .color(Palette::SURFACE)
                            .strong(),
                    )
                    .fill(Palette::INK)
                    .stroke(Stroke::NONE);
                    if ui.add(save_btn).clicked() {
                        do_rename = true;
                    }
                    if ui.button("Batal").clicked() {
                        close_modal = true;
                    }
                });
            });

        if do_rename {
            self.preview.invalidate_path(&old_path);
            match rename_entry(&old_path, &edit_name) {
                Ok(_new_path) => {
                    if let Ok(mut s) = self.store.write() {
                        s.rename_path(&old_path, edit_name.trim());
                    }
                    self.search_dirty = true;
                    self.set_toast(format!("Nama diubah menjadi \"{}\"", edit_name.trim()));
                    close_modal = true;
                }
                Err(e) => {
                    err_msg = Some(e);
                }
            }
        }

        if !close_modal {
            self.rename_dialog = Some((old_path, edit_name, err_msg));
        }
    }

    fn render_help_window(&mut self, ctx: &egui::Context) {
        let mut open = self.help_open;
        egui::Window::new("Panduan Cepat Fast Search")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(480.0)
            .show(ctx, |ui| {
                ui.heading(RichText::new("Shortcut Keyboard").size(14.0).color(Palette::INK));
                ui.add_space(4.0);
                egui::Grid::new("help_keys").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                    for (k, desc) in [
                        ("Alt + Space", "Buka / sembunyikan Fast Search dari mana saja"),
                        ("Ctrl + F / Ctrl + L", "Fokus langsung ke kotak pencarian"),
                        ("Panah Atas / Bawah", "Pindah hasil & tampilkan pratinjau instan"),
                        ("Enter", "Buka file yang dipilih"),
                        ("Ctrl + Enter", "Buka folder lokasi file di Windows Explorer"),
                        ("F2", "Ubah nama file / folder"),
                        ("Ctrl + Shift + C", "Salin lokasi lengkap file (Path)"),
                    ] {
                        ui.label(RichText::new(k).monospace().strong().size(11.5).color(Palette::INK));
                        ui.label(RichText::new(desc).size(11.5).color(Palette::INK_SECONDARY));
                        ui.end_row();
                    }
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                ui.heading(RichText::new("Filter Pintar (Opsional)").size(14.0).color(Palette::INK));
                ui.add_space(4.0);
                egui::Grid::new("help_filters").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                    for (ex, desc) in [
                        ("ext:pdf atau *.mp4", "Cari berdasarkan ekstensi file"),
                        ("size:>100mb", "Cari file yang lebih besar dari 100 MB"),
                        ("dm:today / dm:7d", "File yang diubah hari ini / 7 hari terakhir"),
                        ("drive:D:", "Cari khusus di drive tertentu"),
                        ("content:\"kata\"", "Cari isi teks di dalam dokumen kode/txt/log"),
                    ] {
                        ui.label(RichText::new(ex).monospace().strong().size(11.5).color(Palette::LIME_DARK));
                        ui.label(RichText::new(desc).size(11.5).color(Palette::INK_SECONDARY));
                        ui.end_row();
                    }
                });
            });
        self.help_open = open;
    }

    fn render_settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.settings_open;
        egui::Window::new("Pengaturan Fast Search")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(470.0)
            .show(ctx, |ui| {
                ui.heading(RichText::new("Pencarian & Sistem").size(14.5).color(Palette::INK));
                if ui
                    .checkbox(
                        &mut self.config.fuzzy_search,
                        "Aktifkan Fuzzy Search (toleran salah ketik & singkatan)",
                    )
                    .changed()
                {
                    cache::save_config(&self.config);
                    self.search_dirty = true;
                }
                if ui
                    .checkbox(
                        &mut self.config.show_offline_drives,
                        "Tampilkan file dari HDD/SSD eksternal yang sedang dicabut (Offline Index)",
                    )
                    .changed()
                {
                    cache::save_config(&self.config);
                    self.search_dirty = true;
                }
                if ui
                    .checkbox(
                        &mut self.config.minimize_to_tray,
                        "Minimize ke System Tray saat klik X (buka lagi via Alt+Space)",
                    )
                    .changed()
                {
                    cache::save_config(&self.config);
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);

                ui.heading(
                    RichText::new("Folder yang Dikecualikan (Exclude)")
                        .size(14.5)
                        .color(Palette::INK),
                );
                ui.label(
                    RichText::new(
                        "Folder di daftar ini dilewati saat memindai agar hasil bersih & RAM hemat.",
                    )
                    .size(11.5)
                    .color(Palette::INK_SECONDARY),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.new_exclude_input)
                            .desired_width(330.0)
                            .hint_text("Contoh: target, dist, AppData\\Local\\Temp"),
                    );
                    if ui.button("Tambah").clicked() {
                        let val = self.new_exclude_input.trim().to_string();
                        if !val.is_empty() && !self.config.excluded_folders.contains(&val) {
                            self.config.excluded_folders.push(val);
                            self.new_exclude_input.clear();
                            cache::save_config(&self.config);
                            let _ = self.cmd_tx.send(IndexCommand::UpdateExcluded(
                                self.config.excluded_folders.clone(),
                            ));
                        }
                    }
                });

                ui.add_space(6.0);
                let mut remove_idx = None;
                egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                    for (idx, folder) in self.config.excluded_folders.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(folder).monospace().size(12.0));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("Hapus")
                                                .color(Palette::DESTRUCTIVE)
                                                .size(11.0),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    remove_idx = Some(idx);
                                }
                            });
                        });
                    }
                });

                if let Some(i) = remove_idx {
                    self.config.excluded_folders.remove(i);
                    cache::save_config(&self.config);
                    let _ = self.cmd_tx.send(IndexCommand::UpdateExcluded(
                        self.config.excluded_folders.clone(),
                    ));
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            Button::new(
                                RichText::new("Simpan & Rescan Semua")
                                    .color(Palette::SURFACE)
                                    .strong(),
                            )
                            .fill(Palette::INK)
                            .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        cache::save_config(&self.config);
                        let _ = self.cmd_tx.send(IndexCommand::RescanAll {
                            excluded: self.config.excluded_folders.clone(),
                        });
                        self.set_toast("Pengaturan disimpan, memindai ulang...");
                    }

                    if !self.config.recent_searches.is_empty()
                        && ui.button("Hapus Riwayat Pencarian").clicked()
                    {
                        self.config.recent_searches.clear();
                        cache::save_config(&self.config);
                        self.set_toast("Riwayat pencarian dibersihkan");
                    }
                });
            });
        self.settings_open = open;
    }
}

/// Distinct semantic accent color per iconic file format (PDF red, Word blue, Excel green,
/// PowerPoint orange, Visio indigo) falling back to category palette colors.
fn file_type_accent(ext: &str, category: FileCategory) -> Color32 {
    if ext.eq_ignore_ascii_case("pdf") {
        return Color32::from_rgb(220, 38, 38); // PDF crimson
    }
    if ext.eq_ignore_ascii_case("doc")
        || ext.eq_ignore_ascii_case("docx")
        || ext.eq_ignore_ascii_case("rtf")
        || ext.eq_ignore_ascii_case("odt")
    {
        return Color32::from_rgb(37, 99, 235); // Word blue
    }
    if ext.eq_ignore_ascii_case("xls")
        || ext.eq_ignore_ascii_case("xlsx")
        || ext.eq_ignore_ascii_case("xlsm")
        || ext.eq_ignore_ascii_case("xlsb")
        || ext.eq_ignore_ascii_case("csv")
        || ext.eq_ignore_ascii_case("ods")
    {
        return Color32::from_rgb(22, 163, 74); // Excel emerald
    }
    if ext.eq_ignore_ascii_case("ppt")
        || ext.eq_ignore_ascii_case("pptx")
        || ext.eq_ignore_ascii_case("odp")
    {
        return Color32::from_rgb(234, 88, 12); // PowerPoint orange
    }
    if ext.eq_ignore_ascii_case("vsd")
        || ext.eq_ignore_ascii_case("vsdx")
        || ext.eq_ignore_ascii_case("vss")
        || ext.eq_ignore_ascii_case("vssx")
        || ext.eq_ignore_ascii_case("vst")
        || ext.eq_ignore_ascii_case("vstx")
    {
        return Color32::from_rgb(79, 70, 229); // Visio indigo
    }
    match category {
        FileCategory::Folder => Palette::FOLDER,
        FileCategory::Image => Palette::IMAGE,
        FileCategory::Video => Palette::VIDEO,
        FileCategory::Audio => Palette::AUDIO,
        FileCategory::Document => Palette::DOC,
        FileCategory::Code => Palette::CODE,
        FileCategory::Archive => Palette::ARCHIVE,
        _ => Palette::INK_MUTED,
    }
}

fn load_logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../../assets/logo.png");
    let img = image::load_from_memory(bytes).ok()?;
    let small = img.thumbnail(64, 64).to_rgba8();
    let ci = egui::ColorImage::from_rgba_unmultiplied(
        [small.width() as usize, small.height() as usize],
        small.as_raw(),
    );
    Some(ctx.load_texture("app_logo", ci, egui::TextureOptions::LINEAR))
}

fn format_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn format_compact(n: usize) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.0}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}
