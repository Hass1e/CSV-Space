use eframe::egui;
use egui_extras::{Column, TableBuilder};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let icon_image = image::load_from_memory_with_format(
        include_bytes!("../Resourse/SCV_space.ico"),
        image::ImageFormat::Ico,
    )?
    .to_rgba8();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 740.0])
            .with_min_inner_size([760.0, 500.0])
            .with_title("CSV Space")
            .with_icon(egui::IconData {
                width: icon_image.width(),
                height: icon_image.height(),
                rgba: icon_image.into_raw(),
            }),
        ..Default::default()
    };

    eframe::run_native(
        "CSV Space",
        options,
        Box::new(|_cc| Ok(Box::new(CsvSpaceApp::default()))),
    )?;
    Ok(())
}

#[derive(Clone, Default)]
struct TableData {
    headers: Vec<String>,
    columns: Vec<Vec<String>>,
    row_count: usize,
}

#[derive(Clone, Default)]
struct DocumentTab {
    data: TableData,
    current_file: Option<PathBuf>,
    search_query: String,
    delimiter: u8,
    text_mode: bool,
    text_buffer: String,
    dirty: bool,
    dirty_since: Option<SystemTime>,
    document_created_at: Option<SystemTime>,
    table_scroll_x: f32,
    table_scroll_y: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SavedSettings {
    language: String,
    theme: Theme,
    recent_files: Vec<PathBuf>,
}

impl Default for SavedSettings {
    fn default() -> Self {
        Self {
            language: "ru".to_owned(),
            theme: Theme::Light,
            recent_files: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Theme {
    Light,
    Dark,
    Blue,
    Pink,
}

#[derive(Clone, Copy)]
enum ToolbarIcon {
    New,
    Open,
    Save,
    SaveAs,
    Table,
    Text,
    AddRow,
    AddColumn,
    Delimiter,
    Info,
    Settings,
}

enum CloseDecision {
    Save,
    Discard,
    Cancel,
}

impl Theme {
    const ALL: [Self; 4] = [Self::Light, Self::Dark, Self::Blue, Self::Pink];

    fn key(self) -> &'static str {
        match self {
            Self::Light => "theme.light",
            Self::Dark => "theme.dark",
            Self::Blue => "theme.blue",
            Self::Pink => "theme.pink",
        }
    }

    fn accent(self) -> egui::Color32 {
        match self {
            Self::Light => egui::Color32::from_rgb(63, 103, 214),
            Self::Dark => egui::Color32::from_rgb(137, 160, 255),
            Self::Blue => egui::Color32::from_rgb(100, 190, 255),
            Self::Pink => egui::Color32::from_rgb(212, 77, 137),
        }
    }

    fn accent_surface(self) -> egui::Color32 {
        match self {
            Self::Light => egui::Color32::from_rgb(232, 238, 250),
            Self::Dark => egui::Color32::from_rgb(39, 44, 64),
            Self::Blue => egui::Color32::from_rgb(29, 55, 80),
            Self::Pink => egui::Color32::from_rgb(252, 231, 241),
        }
    }

    fn index_surface(self) -> egui::Color32 {
        match self {
            Self::Light => egui::Color32::from_rgb(231, 235, 243),
            Self::Dark => egui::Color32::from_rgb(14, 16, 21),
            Self::Blue => egui::Color32::from_rgb(16, 33, 50),
            Self::Pink => egui::Color32::from_rgb(246, 230, 238),
        }
    }

    fn preview_color(self) -> egui::Color32 {
        match self {
            Self::Light => egui::Color32::from_rgb(244, 247, 252),
            Self::Dark => egui::Color32::from_rgb(17, 19, 25),
            Self::Blue => egui::Color32::from_rgb(104, 178, 235),
            Self::Pink => egui::Color32::from_rgb(224, 90, 150),
        }
    }

    fn config_value(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Blue => "blue",
            Self::Pink => "pink",
        }
    }

    fn from_config_value(value: &str) -> Option<Self> {
        match value {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "blue" => Some(Self::Blue),
            "pink" => Some(Self::Pink),
            _ => None,
        }
    }
}

struct CsvSpaceApp {
    data: TableData,
    current_file: Option<PathBuf>,
    tabs: Vec<DocumentTab>,
    active_tab: usize,
    search_query: String,
    status_msg: String,
    delimiter: u8,
    text_mode: bool,
    text_buffer: String,
    settings_open: bool,
    info_open: bool,
    close_confirmation_open: bool,
    pending_close_tab: Option<usize>,
    recent_files: Vec<PathBuf>,
    dirty: bool,
    dirty_since: Option<SystemTime>,
    document_created_at: Option<SystemTime>,
    table_scroll_x: f32,
    table_scroll_y: f32,
    middle_pan_active: bool,
    language: String,
    theme: Theme,
    window_title: Option<String>,
    japanese_font_attempted: bool,
}

fn empty_tab() -> DocumentTab {
    DocumentTab {
        delimiter: b',',
        ..DocumentTab::default()
    }
}

fn settings_file_path() -> Result<PathBuf, String> {
    let config_dir = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .ok_or_else(|| "APPDATA is not set".to_owned())?
            .join("CSV Space")
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| "HOME is not set".to_owned())?
            .join("Library")
            .join("Application Support")
            .join("CSV Space")
    } else if let Some(config_home) = std::env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(config_home).join("csv-space")
    } else {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| "HOME and XDG_CONFIG_HOME are not set".to_owned())?
            .join(".config")
            .join("csv-space")
    };
    Ok(config_dir.join("settings.ini"))
}

fn read_saved_settings() -> Result<Option<SavedSettings>, String> {
    let path = settings_file_path()?;
    let contents = match std::fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    parse_settings(&contents).map(Some)
}

fn write_saved_settings(settings: &SavedSettings) -> Result<(), String> {
    let path = settings_file_path()?;
    write_settings_to_path(&path, settings).map_err(|error| error.to_string())
}

fn write_settings_to_path(path: &Path, settings: &SavedSettings) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "settings path has no parent")
    })?;
    std::fs::create_dir_all(parent)?;
    std::fs::write(path, serialize_settings(settings))
}

fn parse_settings(contents: &str) -> Result<SavedSettings, String> {
    let mut settings = SavedSettings::default();
    let mut recent_files = Vec::new();
    for (line_number, line) in contents.lines().enumerate() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with(';')
            || line.starts_with('[')
        {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("invalid settings entry on line {}", line_number + 1))?;
        let value = decode_ini_value(value);
        match key.trim() {
            "language" => {
                if !["ru", "en", "fr", "es", "de", "ja"].contains(&value.as_str()) {
                    return Err(format!("invalid language in settings: {value}"));
                }
                settings.language = value;
            }
            "theme" => {
                settings.theme = Theme::from_config_value(&value)
                    .ok_or_else(|| format!("invalid theme in settings: {value}"))?;
            }
            key if key.starts_with("recent_") => {
                let index = key[7..]
                    .parse::<usize>()
                    .map_err(|_| format!("invalid recent file index: {key}"))?;
                recent_files.push((index, PathBuf::from(value)));
            }
            _ => {}
        }
    }
    recent_files.sort_by_key(|(index, _)| *index);
    settings.recent_files = recent_files
        .into_iter()
        .map(|(_, path)| path)
        .take(10)
        .collect();
    Ok(settings)
}

fn serialize_settings(settings: &SavedSettings) -> String {
    let mut contents = format!(
        "[settings]\nlanguage={}\ntheme={}\n",
        encode_ini_value(&settings.language),
        settings.theme.config_value()
    );
    for (index, path) in settings.recent_files.iter().take(10).enumerate() {
        contents.push_str(&format!(
            "recent_{index}={}\n",
            encode_ini_value(&path.to_string_lossy())
        ));
    }
    contents
}

fn encode_ini_value(value: &str) -> String {
    value
        .replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

fn decode_ini_value(value: &str) -> String {
    value
        .replace("%0A", "\n")
        .replace("%0D", "\r")
        .replace("%25", "%")
}

fn update_recent_files(recent_files: &mut Vec<PathBuf>, path: PathBuf) {
    recent_files.retain(|recent| recent != &path);
    recent_files.insert(0, path);
    recent_files.truncate(10);
}

impl Default for CsvSpaceApp {
    fn default() -> Self {
        let mut app = Self {
            data: TableData::default(),
            current_file: None,
            tabs: vec![empty_tab()],
            active_tab: 0,
            search_query: String::new(),
            status_msg: String::new(),
            delimiter: b',',
            text_mode: false,
            text_buffer: String::new(),
            settings_open: false,
            info_open: false,
            close_confirmation_open: false,
            pending_close_tab: None,
            recent_files: Vec::new(),
            dirty: false,
            dirty_since: None,
            document_created_at: None,
            table_scroll_x: 0.0,
            table_scroll_y: 0.0,
            middle_pan_active: false,
            language: "ru".into(),
            theme: Theme::Light,
            window_title: None,
            japanese_font_attempted: false,
        };
        match read_saved_settings() {
            Ok(Some(settings)) => {
                app.language = settings.language;
                app.theme = settings.theme;
                app.recent_files = settings.recent_files;
            }
            Ok(None) => {}
            Err(error) => {
                app.status_msg = format!("{}: {error}", app.tr("status.settings_load_error"));
            }
        }
        app
    }
}

impl CsvSpaceApp {
    fn active_document(&self) -> DocumentTab {
        DocumentTab {
            data: self.data.clone(),
            current_file: self.current_file.clone(),
            search_query: self.search_query.clone(),
            delimiter: self.delimiter,
            text_mode: self.text_mode,
            text_buffer: self.text_buffer.clone(),
            dirty: self.dirty,
            dirty_since: self.dirty_since,
            document_created_at: self.document_created_at,
            table_scroll_x: self.table_scroll_x,
            table_scroll_y: self.table_scroll_y,
        }
    }

    fn store_active_tab(&mut self) {
        let document = self.active_document();
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            *tab = document;
        }
    }

    fn activate_tab(&mut self, index: usize) {
        if index >= self.tabs.len() || index == self.active_tab {
            return;
        }
        self.store_active_tab();
        self.active_tab = index;
        self.restore_tab(self.tabs[index].clone());
    }

    fn restore_tab(&mut self, tab: DocumentTab) {
        self.data = tab.data;
        self.current_file = tab.current_file;
        self.search_query = tab.search_query;
        self.delimiter = tab.delimiter;
        self.text_mode = tab.text_mode;
        self.text_buffer = tab.text_buffer;
        self.dirty = tab.dirty;
        self.dirty_since = tab.dirty_since;
        self.document_created_at = tab.document_created_at;
        self.table_scroll_x = tab.table_scroll_x;
        self.table_scroll_y = tab.table_scroll_y;
        self.middle_pan_active = false;
    }

    fn create_tab(&mut self) {
        self.tabs.push(empty_tab());
        self.activate_tab(self.tabs.len() - 1);
        self.new_document();
    }

    fn tab_is_dirty(&self, index: usize) -> bool {
        if index == self.active_tab {
            self.dirty
        } else {
            self.tabs.get(index).is_some_and(|tab| tab.dirty)
        }
    }

    fn request_close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if self.tab_is_dirty(index) {
            self.pending_close_tab = Some(index);
            self.close_confirmation_open = true;
        } else {
            self.close_tab(index);
        }
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.store_active_tab();
        let previous_active = self.active_tab;
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.tabs.push(empty_tab());
            self.active_tab = 0;
            self.restore_tab(self.tabs[0].clone());
        } else {
            self.active_tab = if index < previous_active {
                previous_active - 1
            } else {
                previous_active.min(self.tabs.len() - 1)
            };
            self.restore_tab(self.tabs[self.active_tab].clone());
        }
        self.middle_pan_active = false;
    }

    fn save_and_close_tab(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() {
            return false;
        }
        let previous_active = self.active_tab;
        if index != self.active_tab {
            self.activate_tab(index);
        }
        let saved = if let Some(path) = self.current_file.clone() {
            self.save_csv(path)
        } else {
            self.save_as()
        };
        if !saved {
            if previous_active != index {
                self.activate_tab(previous_active);
            }
            return false;
        }
        if previous_active != index {
            self.activate_tab(previous_active);
        }
        self.close_tab(index);
        true
    }

    fn remember_recent_file(&mut self, path: PathBuf) {
        update_recent_files(&mut self.recent_files, path);
        self.persist_settings();
    }

    fn persist_settings(&mut self) {
        let settings = SavedSettings {
            language: self.language.clone(),
            theme: self.theme,
            recent_files: self.recent_files.clone(),
        };
        if let Err(error) = write_saved_settings(&settings) {
            self.status_msg = format!("{}: {error}", self.tr("status.settings_save_error"));
        }
    }

    fn tr(&self, key: &'static str) -> &'static str {
        translations()
            .get(&(key, self.language.as_str()))
            .copied()
            .unwrap_or(key)
    }

    fn load_csv(&mut self, path: PathBuf) {
        match std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|contents| {
                let delimiter = detect_delimiter(&contents);
                parse_csv(&contents, delimiter)
                    .map(|data| (data, delimiter))
                    .map_err(|error| error.to_string())
            }) {
            Ok((data, delimiter)) => {
                self.status_msg = format!("{}: {}", self.tr("status.loaded"), data.row_count);
                self.data = data;
                self.delimiter = delimiter;
                self.text_buffer.clear();
                self.text_mode = false;
                self.current_file = Some(path.clone());
                self.dirty = false;
                self.dirty_since = None;
                self.table_scroll_x = 0.0;
                self.table_scroll_y = 0.0;
                self.middle_pan_active = false;
                self.document_created_at = self
                    .current_file
                    .as_deref()
                    .and_then(|path| std::fs::metadata(path).ok())
                    .and_then(|metadata| metadata.created().ok());
                if let Some(path) = self.current_file.clone() {
                    self.remember_recent_file(path);
                }
            }
            Err(error) => {
                self.status_msg = format!("{}: {error}", self.tr("status.read_error"));
            }
        }
    }

    fn set_delimiter(&mut self, delimiter: u8) {
        if self.delimiter == delimiter {
            return;
        }

        if self.text_mode {
            let data = match parse_csv(&self.text_buffer, self.delimiter) {
                Ok(data) => data,
                Err(error) => {
                    self.status_msg = format!("{}: {error}", self.tr("status.invalid_csv"));
                    return;
                }
            };
            let text = match serialize_csv(&data, delimiter) {
                Ok(text) => text,
                Err(error) => {
                    self.status_msg = format!("{}: {error}", self.tr("status.invalid_csv"));
                    return;
                }
            };
            self.data = data;
            self.text_buffer = text;
        }

        self.delimiter = delimiter;
        self.mark_dirty();
    }

    fn save_csv(&mut self, path: PathBuf) -> bool {
        if self.text_mode {
            match parse_csv(&self.text_buffer, self.delimiter) {
                Ok(data) => self.data = data,
                Err(error) => {
                    self.status_msg = format!("{}: {error}", self.tr("status.invalid_csv"));
                    return false;
                }
            }
        }

        match write_csv_file(&path, &self.data, self.delimiter) {
            Ok(()) => {
                self.status_msg = self.tr("status.saved").to_owned();
                self.current_file = Some(path.clone());
                self.dirty = false;
                self.dirty_since = None;
                self.document_created_at = self
                    .current_file
                    .as_deref()
                    .and_then(|path| std::fs::metadata(path).ok())
                    .and_then(|metadata| metadata.created().ok())
                    .or(self.document_created_at);
                self.remember_recent_file(path);
                true
            }
            Err(error) => {
                self.status_msg = format!("{}: {error}", self.tr("status.save_error"));
                false
            }
        }
    }

    fn save_as(&mut self) -> bool {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("CSV", &["csv"])
            .save_file()
        {
            self.save_csv(path)
        } else {
            false
        }
    }

    fn new_document(&mut self) {
        self.data = TableData {
            headers: vec![String::new(), String::new(), String::new()],
            columns: vec![Vec::new(), Vec::new(), Vec::new()],
            row_count: 0,
        };
        self.current_file = None;
        self.text_buffer.clear();
        self.text_mode = false;
        self.delimiter = b',';
        self.dirty = false;
        self.dirty_since = None;
        self.document_created_at = Some(SystemTime::now());
        self.table_scroll_x = 0.0;
        self.table_scroll_y = 0.0;
        self.middle_pan_active = false;
        self.search_query.clear();
        self.status_msg = self.tr("status.new_document").to_owned();
    }

    fn request_new_document(&mut self) {
        if self.has_document() {
            self.create_tab();
        } else {
            self.new_document();
        }
    }

    fn request_load_file(&mut self, path: PathBuf) {
        if self.has_document() {
            self.create_tab();
        }
        self.load_csv(path);
    }

    fn mark_dirty(&mut self) {
        if !self.dirty {
            self.dirty_since = Some(SystemTime::now());
        }
        self.dirty = true;
    }

    fn has_document(&self) -> bool {
        self.current_file.is_some() || !self.data.headers.is_empty()
    }

    fn toggle_text_mode(&mut self) {
        if self.text_mode {
            match parse_csv(&self.text_buffer, self.delimiter) {
                Ok(data) => {
                    self.data = data;
                    self.text_mode = false;
                    self.status_msg = self.tr("status.text_parsed").to_owned();
                }
                Err(error) => {
                    self.status_msg = format!("{}: {error}", self.tr("status.invalid_csv"));
                }
            }
        } else {
            match serialize_csv(&self.data, self.delimiter) {
                Ok(text) => {
                    self.text_buffer = text;
                    self.text_mode = true;
                }
                Err(error) => {
                    self.status_msg = format!("{}: {error}", self.tr("status.text_error"));
                }
            }
        }
    }

    fn add_row(&mut self) {
        for column in &mut self.data.columns {
            column.push(String::new());
        }
        self.data.row_count += 1;
        self.mark_dirty();
    }

    fn add_column(&mut self) {
        self.data.headers.push(String::new());
        self.data
            .columns
            .push(vec![String::new(); self.data.row_count]);
        self.mark_dirty();
    }

    fn show_settings(&mut self, ctx: &egui::Context) {
        let title = self.tr("settings.title");
        let appearance_title = self.tr("settings.appearance");
        let language_title = self.tr("settings.language");
        let theme_title = self.tr("settings.theme");
        let language_labels =
            ["ru", "en", "fr", "es", "de", "ja"].map(|language| self.tr(language_key(language)));
        let theme_labels = Theme::ALL.map(|theme| self.tr(theme.key()));
        let subtitle = self.tr("settings.subtitle");
        let version = self.tr("settings.version");
        let language_hint = self.tr("settings.language_hint");
        let theme_hint = self.tr("settings.theme_hint");
        let mut settings_changed = false;
        egui::Window::new(title)
            .open(&mut self.settings_open)
            .movable(true)
            .constrain(true)
            .collapsible(false)
            .resizable(false)
            .default_size([780.0, 600.0])
            .min_size([700.0, 460.0])
            .default_pos(ctx.screen_rect().center() - egui::vec2(390.0, 300.0))
            .show(ctx, |ui| {
                ui.heading(appearance_title);
                ui.label(subtitle);
                ui.weak(version);
                ui.add_space(24.0);

                ui.group(|ui| {
                    ui.label(egui::RichText::new(language_title).strong());
                    ui.label(egui::RichText::new(language_hint).weak());
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        for (index, language) in
                            ["ru", "en", "fr", "es", "de", "ja"].into_iter().enumerate()
                        {
                            let response = ui.selectable_value(
                                &mut self.language,
                                language.to_owned(),
                                language_labels[index],
                            );
                            settings_changed |= response.changed();
                            response.on_hover_text(language_labels[index]);
                        }
                    });
                });

                ui.add_space(20.0);
                ui.label(egui::RichText::new(theme_title).strong());
                ui.label(egui::RichText::new(theme_hint).weak());
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    for (index, theme) in Theme::ALL.into_iter().enumerate() {
                        let (rect, response) =
                            ui.allocate_exact_size(egui::vec2(164.0, 58.0), egui::Sense::click());
                        let selected = self.theme == theme;
                        let fill = if selected {
                            theme.accent_surface()
                        } else {
                            ui.visuals().widgets.inactive.bg_fill
                        };
                        ui.painter()
                            .rect_filled(rect, egui::CornerRadius::same(16), fill);
                        ui.painter().circle_filled(
                            rect.left_center() + egui::vec2(24.0, 0.0),
                            8.0,
                            theme.preview_color(),
                        );
                        ui.painter().text(
                            rect.left_center() + egui::vec2(44.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            theme_labels[index],
                            egui::FontId::proportional(15.0),
                            ui.visuals().text_color(),
                        );
                        if response.clicked() {
                            if self.theme != theme {
                                self.theme = theme;
                                settings_changed = true;
                            }
                        }
                        response.on_hover_text(theme_labels[index]);
                    }
                });
            });
        if settings_changed {
            self.persist_settings();
        }
    }

    fn show_file_info(&mut self, ctx: &egui::Context) {
        if self.dirty_since.is_some() {
            ctx.request_repaint_after(Duration::from_secs(30));
        }
        let title = self.tr("info.title");
        let created_label = self.tr("info.created");
        let modified_label = self.tr("info.modified");
        let size_label = self.tr("info.size");
        let unsaved_label = self.tr("info.unsaved");
        let saved_label = self.tr("info.saved");
        let not_available = self.tr("info.not_available");
        let in_memory_label = self.tr("info.in_memory");
        let untitled_label = self.tr("document.untitled");
        let is_dirty = self.dirty;
        let path = self.current_file.clone();
        let (file_created, file_modified, disk_size) = path
            .as_deref()
            .and_then(|path| std::fs::metadata(path).ok())
            .map(|metadata| {
                (
                    metadata.created().ok().map(format_system_time),
                    metadata.modified().ok().map(format_system_time),
                    Some(metadata.len()),
                )
            })
            .unwrap_or((None, None, None));
        let created = self
            .document_created_at
            .map(format_system_time)
            .or(file_created);
        let modified = self.dirty_since.map(format_system_time).or(file_modified);
        let size = self
            .current_csv_text()
            .map(|text| text.len() as u64)
            .unwrap_or_default();
        let unsaved_duration = self.dirty_since.map(|since| {
            format_elapsed(
                SystemTime::now().duration_since(since).unwrap_or_default(),
                &self.language,
            )
        });

        egui::Window::new(title)
            .open(&mut self.info_open)
            .movable(true)
            .constrain(true)
            .collapsible(false)
            .resizable(false)
            .default_size([620.0, 400.0])
            .min_size([560.0, 340.0])
            .default_pos(ctx.screen_rect().center() - egui::vec2(310.0, 200.0))
            .show(ctx, |ui| {
                ui.set_min_width(520.0);
                ui.heading(
                    path.as_deref()
                        .and_then(Path::file_name)
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| untitled_label.to_owned()),
                );
                ui.add_space(12.0);
                egui::Grid::new("file_information")
                    .num_columns(2)
                    .spacing([28.0, 12.0])
                    .show(ui, |ui| {
                        ui.weak(created_label);
                        ui.label(created.as_deref().unwrap_or(not_available));
                        ui.end_row();
                        ui.weak(modified_label);
                        ui.label(modified.as_deref().unwrap_or(not_available));
                        ui.end_row();
                        ui.weak(size_label);
                        ui.label(match disk_size {
                            Some(on_disk) if !is_dirty => format_bytes(on_disk),
                            _ => format!("{} ({})", format_bytes(size), in_memory_label),
                        });
                        ui.end_row();
                        ui.weak(unsaved_label);
                        ui.label(unsaved_duration.unwrap_or_else(|| saved_label.to_owned()));
                        ui.end_row();
                    });
            });
    }

    fn current_csv_text(&self) -> Result<String, csv::Error> {
        if self.text_mode {
            Ok(self.text_buffer.clone())
        } else {
            serialize_csv(&self.data, self.delimiter)
        }
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let mut style = (*ctx.style()).clone();
        style.interaction.tooltip_delay = 2.0;
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(19.2, 6.4);
        style.spacing.interact_size = egui::vec2(48.0, 32.0);

        let (dark, accent, panel, surface, border, hovered_surface) = match self.theme {
            Theme::Light => (
                false,
                self.theme.accent(),
                egui::Color32::from_rgb(244, 247, 252),
                egui::Color32::WHITE,
                egui::Color32::from_rgb(218, 224, 234),
                egui::Color32::from_rgb(232, 238, 250),
            ),
            Theme::Dark => (
                true,
                self.theme.accent(),
                egui::Color32::from_rgb(17, 19, 25),
                egui::Color32::from_rgb(29, 32, 40),
                egui::Color32::from_rgb(48, 52, 63),
                egui::Color32::from_rgb(41, 45, 56),
            ),
            Theme::Blue => (
                true,
                self.theme.accent(),
                egui::Color32::from_rgb(12, 25, 40),
                egui::Color32::from_rgb(20, 42, 64),
                egui::Color32::from_rgb(36, 64, 92),
                egui::Color32::from_rgb(30, 58, 87),
            ),
            Theme::Pink => (
                false,
                self.theme.accent(),
                egui::Color32::from_rgb(255, 244, 249),
                egui::Color32::WHITE,
                egui::Color32::from_rgb(239, 215, 226),
                egui::Color32::from_rgb(252, 231, 241),
            ),
        };
        let text_color = if dark {
            egui::Color32::from_rgb(241, 244, 249)
        } else {
            egui::Color32::from_rgb(34, 40, 52)
        };
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = panel;
        visuals.window_fill = surface;
        visuals.extreme_bg_color = panel;
        visuals.faint_bg_color = hovered_surface;
        visuals.code_bg_color = panel;
        visuals.override_text_color = Some(text_color);
        visuals.selection.bg_fill = accent;
        visuals.hyperlink_color = accent;
        visuals.widgets.noninteractive.bg_fill = panel;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, border);
        visuals.widgets.noninteractive.fg_stroke.color = text_color;
        visuals.widgets.inactive.bg_fill = surface;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, border);
        visuals.widgets.inactive.fg_stroke.color = text_color;
        visuals.widgets.hovered.bg_fill = hovered_surface;
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, accent);
        visuals.widgets.hovered.fg_stroke.color = text_color;
        visuals.widgets.open.bg_fill = hovered_surface;
        visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, accent);
        visuals.widgets.active.bg_fill = accent;
        visuals.widgets.active.fg_stroke.color = egui::Color32::WHITE;
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.corner_radius = egui::CornerRadius::same(16);
        }
        style.visuals = visuals;
        ctx.set_style(style);
    }
}

impl eframe::App for CsvSpaceApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_theme(ctx);

        let (save_shortcut, open_shortcut) = ctx.input(|input| {
            let pressed = |key| {
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key {
                            physical_key: Some(physical_key),
                            pressed: true,
                            repeat: false,
                            modifiers,
                            ..
                        } if *physical_key == key
                            && modifiers.command
                            && !modifiers.shift
                            && !modifiers.alt
                    )
                })
            };
            (pressed(egui::Key::S), pressed(egui::Key::O))
        });
        if save_shortcut && self.has_document() {
            if let Some(path) = self.current_file.clone() {
                self.save_csv(path);
            } else {
                self.save_as();
            }
        }
        if open_shortcut {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("CSV", &["csv"])
                .pick_file()
            {
                self.request_load_file(path);
            }
        }

        let dropped_files = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect::<Vec<_>>()
        });
        if let Some(path) = dropped_files.into_iter().next() {
            self.request_load_file(path);
        }

        let has_document = self.has_document();
        let filename = self
            .current_file
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.tr("document.untitled").to_owned());
        let title = if self.dirty {
            format!("{filename}* — CSV Space")
        } else {
            format!("{filename} — CSV Space")
        };
        if self.window_title.as_deref() != Some(title.as_str()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = Some(title);
        }

        let mut recent_to_open = None;
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let filename_label = if self.dirty {
                    format!("{filename}*")
                } else {
                    filename.clone()
                };
                ui.label(
                    egui::RichText::new(filename_label)
                        .strong()
                        .size(16.0)
                        .color(ui.visuals().text_color()),
                );

                let new_document = toolbar_button(ui, true, ToolbarIcon::New)
                    .on_hover_text(self.tr("tip.new_document"));
                if new_document.clicked() {
                    self.request_new_document();
                }

                let open_tooltip = format!("{} ({}+O)", self.tr("tip.open"), shortcut_modifier());
                let open = toolbar_button(ui, true, ToolbarIcon::Open).on_hover_text(open_tooltip);
                if open.clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("CSV", &["csv"])
                        .pick_file()
                    {
                        self.request_load_file(path);
                    }
                }

                let recent = ui.menu_button(self.tr("action.recent"), |ui| {
                    if self.recent_files.is_empty() {
                        ui.weak(self.tr("recent.empty"));
                    } else {
                        for path in &self.recent_files {
                            let name = path
                                .file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_else(|| path.display().to_string());
                            if ui
                                .button(name)
                                .on_hover_text(path.display().to_string())
                                .clicked()
                            {
                                recent_to_open = Some(path.clone());
                                ui.close_menu();
                            }
                        }
                    }
                });
                recent.response.on_hover_text(self.tr("tip.recent"));

                let save_tooltip = format!("{} ({}+S)", self.tr("tip.save"), shortcut_modifier());
                let save = toolbar_button(ui, has_document, ToolbarIcon::Save)
                    .on_disabled_hover_text(self.tr("tip.disabled_no_document"))
                    .on_hover_text(save_tooltip);
                if save.clicked() {
                    if let Some(path) = self.current_file.clone() {
                        self.save_csv(path);
                    } else {
                        self.save_as();
                    }
                }

                let save_as = toolbar_button(ui, has_document, ToolbarIcon::SaveAs)
                    .on_disabled_hover_text(self.tr("tip.disabled_no_document"))
                    .on_hover_text(self.tr("tip.save_as"));
                if save_as.clicked() {
                    self.save_as();
                }

                let mode_icon = if self.text_mode {
                    ToolbarIcon::Table
                } else {
                    ToolbarIcon::Text
                };
                let mode = toolbar_button(ui, has_document, mode_icon)
                    .on_disabled_hover_text(self.tr("tip.disabled_no_document"))
                    .on_hover_text(self.tr("tip.view"));
                if mode.clicked() {
                    self.toggle_text_mode();
                }

                if has_document {
                    let menu = ui.menu_button(delimiter_symbol(self.delimiter), |ui| {
                        ui.set_min_width(190.0);
                        for delimiter in [b',', b';', b'\t', b'|'] {
                            let response = ui
                                .selectable_label(
                                    self.delimiter == delimiter,
                                    delimiter_symbol(delimiter),
                                )
                                .on_hover_text(self.delimiter_label_for(delimiter));
                            if response.clicked() {
                                if self.delimiter != delimiter {
                                    self.set_delimiter(delimiter);
                                }
                                ui.close_menu();
                            }
                        }
                    });
                    menu.response.on_hover_text(self.tr("tip.delimiter"));
                } else {
                    toolbar_button(ui, false, ToolbarIcon::Delimiter)
                        .on_disabled_hover_text(self.tr("tip.disabled_no_document"))
                        .on_hover_text(self.tr("tip.delimiter"));
                }

                let info = toolbar_button(ui, has_document, ToolbarIcon::Info)
                    .on_disabled_hover_text(self.tr("tip.disabled_no_document"))
                    .on_hover_text(self.tr("tip.info"));
                if info.clicked() {
                    self.info_open = true;
                    self.settings_open = false;
                }

                let settings = toolbar_button(ui, true, ToolbarIcon::Settings)
                    .on_hover_text(self.tr("tip.settings"));
                if settings.clicked() {
                    self.settings_open = true;
                    self.info_open = false;
                }

                ui.separator();
                ui.label(self.tr("action.search"));
                let search_hint = self.tr("search.hint");
                ui.add_enabled(
                    has_document,
                    egui::TextEdit::singleline(&mut self.search_query)
                        .desired_width(140.0)
                        .hint_text(search_hint),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(&self.status_msg);
                });
            });
            ui.add_space(8.0);
        });
        if let Some(path) = recent_to_open {
            self.request_load_file(path);
        }

        let mut selected_tab = None;
        let mut tab_to_close = None;
        if self.tabs.len() > 1 || self.has_document() {
            egui::TopBottomPanel::top("tabs_bar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let tab_width = ui.available_width() / self.tabs.len() as f32;
                    for (index, tab) in self.tabs.iter().enumerate() {
                        let tab_filename = if index == self.active_tab {
                            filename.clone()
                        } else {
                            tab.current_file
                                .as_deref()
                                .and_then(Path::file_name)
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_else(|| self.tr("document.untitled").to_owned())
                        };
                        let tab_dirty = if index == self.active_tab {
                            self.dirty
                        } else {
                            tab.dirty
                        };
                        let label = if tab_dirty {
                            format!("{tab_filename}*")
                        } else {
                            tab_filename
                        };
                        let (rect, _) = ui
                            .allocate_exact_size(egui::vec2(tab_width, 38.0), egui::Sense::hover());
                        let (clicked, close_clicked) =
                            self.paint_tab(ui, rect, &label, tab_dirty, index);
                        if clicked {
                            selected_tab = Some(index);
                        }
                        if close_clicked {
                            tab_to_close = Some(index);
                        }
                    }
                });
            });
        }
        if let Some(index) = tab_to_close {
            self.request_close_tab(index);
        } else if let Some(index) = selected_tab {
            self.activate_tab(index);
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.text_mode {
                ui.label(self.tr("text.hint"));
                ui.add_space(8.0);
                egui::ScrollArea::both().show(ui, |ui| {
                    let response = ui.add(
                        egui::TextEdit::multiline(&mut self.text_buffer)
                            .desired_width(f32::INFINITY)
                            .desired_rows(24)
                            .code_editor(),
                    );
                    if response.changed() {
                        self.mark_dirty();
                    }
                });
            } else if !self.has_document() {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.heading(self.tr("welcome.title"));
                        ui.add_space(8.0);
                        ui.label(self.tr("welcome.drop"));
                        ui.add_space(4.0);
                        ui.weak(self.tr("welcome.open"));
                    });
                });
            } else {
                self.show_table(ui);
            }
        });

        let is_hovering_file = ctx.input(|input| !input.raw.hovered_files.is_empty());
        if is_hovering_file {
            egui::Area::new(egui::Id::new("drop_overlay"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(300.0, 100.0));
                        ui.centered_and_justified(|ui| {
                            ui.heading(self.tr("welcome.drop"));
                        });
                    });
                });
        }

        if self.settings_open {
            self.show_settings(ctx);
        }
        if self.info_open {
            self.show_file_info(ctx);
        }
        if self.close_confirmation_open {
            self.show_close_confirmation(ctx);
        }
        if self.language == "ja" && !self.japanese_font_attempted {
            self.japanese_font_attempted = true;
            if !install_japanese_font(ctx) {
                self.status_msg = self.tr("status.japanese_font_missing").to_owned();
            }
        }
    }
}

impl CsvSpaceApp {
    fn paint_tab(
        &self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        label: &str,
        dirty: bool,
        index: usize,
    ) -> (bool, bool) {
        let visuals = ui.visuals();
        let selected = index == self.active_tab;
        let close_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 16.0, rect.center().y),
            egui::vec2(22.0, 22.0),
        );
        let label_rect =
            egui::Rect::from_min_max(rect.min, egui::pos2(close_rect.left() - 2.0, rect.max.y));
        let tab_response = ui.interact(
            label_rect,
            egui::Id::new(("document-tab", index)),
            egui::Sense::click(),
        );
        let close_response = ui.interact(
            close_rect,
            egui::Id::new(("close-document-tab", index)),
            egui::Sense::click(),
        );
        let fill = if selected {
            visuals.widgets.inactive.bg_fill
        } else if tab_response.hovered() {
            visuals.widgets.hovered.bg_fill
        } else {
            visuals.panel_fill
        };
        let stroke = if selected {
            egui::Stroke::new(1.0_f32, self.theme.accent())
        } else {
            visuals.widgets.noninteractive.bg_stroke
        };
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(8), fill);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(8),
            stroke,
            egui::StrokeKind::Inside,
        );
        ui.painter().with_clip_rect(label_rect.shrink(8.0)).text(
            label_rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(14.0),
            if dirty {
                self.theme.accent()
            } else {
                visuals.text_color()
            },
        );
        if close_response.hovered() {
            ui.painter()
                .circle_filled(close_rect.center(), 10.0, visuals.widgets.hovered.bg_fill);
        }
        let close_color = if close_response.hovered() {
            self.theme.accent()
        } else {
            visuals.text_color()
        };
        let close_stroke = egui::Stroke::new(1.4_f32, close_color);
        for direction in [-1.0, 1.0] {
            let (from, to) = if direction < 0.0 {
                (egui::vec2(-3.0, -3.0), egui::vec2(3.0, 3.0))
            } else {
                (egui::vec2(-3.0, 3.0), egui::vec2(3.0, -3.0))
            };
            ui.painter().line_segment(
                [close_rect.center() + from, close_rect.center() + to],
                close_stroke,
            );
        }
        (tab_response.clicked(), close_response.clicked())
    }

    fn show_close_confirmation(&mut self, ctx: &egui::Context) {
        let Some(index) = self.pending_close_tab else {
            self.close_confirmation_open = false;
            return;
        };
        if index >= self.tabs.len() {
            self.pending_close_tab = None;
            self.close_confirmation_open = false;
            return;
        }

        let filename = if index == self.active_tab {
            self.current_file
                .as_deref()
                .and_then(Path::file_name)
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.tr("document.untitled").to_owned())
        } else {
            self.tabs[index]
                .current_file
                .as_deref()
                .and_then(Path::file_name)
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.tr("document.untitled").to_owned())
        };
        let title = self.tr("tab.close_title");
        let prompt = self.tr("tab.close_prompt");
        let save_label = self.tr("tab.save_close");
        let discard_label = self.tr("tab.discard_close");
        let cancel_label = self.tr("tab.cancel_close");
        let mut decision = None;
        let modal = egui::Modal::new(egui::Id::new("close_tab_confirmation")).show(ctx, |ui| {
            ui.set_min_width(440.0);
            ui.heading(title);
            ui.add_space(8.0);
            ui.label(format!("{prompt}\n{filename}"));
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                let save_button =
                    egui::Button::new(egui::RichText::new(save_label).color(egui::Color32::WHITE))
                        .fill(self.theme.accent())
                        .stroke(egui::Stroke::new(1.0_f32, self.theme.accent()));
                if ui.add_sized([176.0, 36.0], save_button).clicked() {
                    decision = Some(CloseDecision::Save);
                }

                let pale_fill = self.theme.accent_surface();
                let pale_button = |label| {
                    egui::Button::new(label)
                        .fill(pale_fill)
                        .stroke(egui::Stroke::new(1.0_f32, pale_fill))
                };
                if ui
                    .add_sized([142.0, 36.0], pale_button(discard_label))
                    .clicked()
                {
                    decision = Some(CloseDecision::Discard);
                }
                if ui
                    .add_sized([106.0, 36.0], pale_button(cancel_label))
                    .clicked()
                {
                    decision = Some(CloseDecision::Cancel);
                }
            });
        });

        if modal.should_close() {
            decision = Some(CloseDecision::Cancel);
        }
        match decision {
            Some(CloseDecision::Save) if self.save_and_close_tab(index) => {
                self.pending_close_tab = None;
                self.close_confirmation_open = false;
            }
            Some(CloseDecision::Discard) => {
                self.close_tab(index);
                self.pending_close_tab = None;
                self.close_confirmation_open = false;
            }
            Some(CloseDecision::Cancel) => {
                self.pending_close_tab = None;
                self.close_confirmation_open = false;
            }
            Some(CloseDecision::Save) | None => {}
        }
    }

    fn show_table(&mut self, ui: &mut egui::Ui) {
        let query = self.search_query.to_lowercase();
        let visible_rows: Vec<usize> = (0..self.data.row_count)
            .filter(|&row_idx| {
                query.is_empty()
                    || self
                        .data
                        .columns
                        .iter()
                        .any(|column| column[row_idx].to_lowercase().contains(&query))
            })
            .collect();

        let header_hint = self.tr("table.header_hint");
        let add_column_tip = self.tr("tip.add_column");
        let add_row_tip = self.tr("tip.add_row");
        let col_count = self.data.headers.len();
        let index_fill = self.theme.index_surface();
        let table_rect = ui.available_rect_before_wrap();
        let (middle_pressed, middle_down, pointer_pos, pointer_delta) = ui.input(|input| {
            (
                input.pointer.button_pressed(egui::PointerButton::Middle),
                input.pointer.button_down(egui::PointerButton::Middle),
                input.pointer.interact_pos(),
                input.pointer.delta(),
            )
        });
        if middle_pressed && pointer_pos.is_some_and(|pos| table_rect.contains(pos)) {
            self.middle_pan_active = true;
        }
        if self.middle_pan_active {
            if middle_down {
                self.table_scroll_x = (self.table_scroll_x - pointer_delta.x).max(0.0);
                self.table_scroll_y = (self.table_scroll_y - pointer_delta.y).max(0.0);
                if pointer_delta != egui::Vec2::ZERO {
                    ui.ctx().request_repaint();
                }
            } else {
                self.middle_pan_active = false;
            }
        }

        let horizontal_offset = self.table_scroll_x;
        let vertical_offset = self.table_scroll_y;
        let mut changed = false;
        let mut add_row_clicked = false;
        let mut add_column_clicked = false;
        let total_table_width =
            124.0 + col_count as f32 * 220.0 + (col_count + 2) as f32 * ui.spacing().item_spacing.x;

        let horizontal_scroll = egui::ScrollArea::horizontal()
            .id_salt("csv_table_horizontal_scroll")
            .horizontal_scroll_offset(horizontal_offset)
            .drag_to_scroll(false)
            .show(ui, |table_ui| {
                let available_width = table_ui.available_width();
                table_ui.set_width(available_width.max(total_table_width));

                let mut table = TableBuilder::new(table_ui)
                    .striped(true)
                    .resizable(true)
                    .drag_to_scroll(false)
                    .vertical_scroll_offset(vertical_offset)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::initial(54.0).at_least(54.0));
                for _ in 0..col_count {
                    table = table.column(Column::initial(220.0).at_least(80.0).clip(true));
                }
                table = table.column(Column::initial(54.0).at_least(54.0));

                let body_output = table
                    .header(54.0, |mut header| {
                        header.col(|ui| {
                            ui.painter().rect_filled(
                                ui.max_rect(),
                                egui::CornerRadius::ZERO,
                                index_fill,
                            );
                            ui.centered_and_justified(|ui| {
                                ui.strong("#");
                            });
                        });
                        for (column_index, title) in self.data.headers.iter_mut().enumerate() {
                            header.col(|ui| {
                                ui.vertical(|ui| {
                                    let (letter_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(ui.available_width(), 18.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        letter_rect,
                                        egui::CornerRadius::ZERO,
                                        index_fill,
                                    );
                                    ui.painter().text(
                                        letter_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        excel_column_name(column_index),
                                        egui::FontId::proportional(13.0),
                                        ui.visuals().text_color(),
                                    );
                                    let response = ui.add(
                                        egui::TextEdit::singleline(title)
                                            .frame(false)
                                            .desired_width(f32::INFINITY)
                                            .hint_text(header_hint),
                                    );
                                    changed |= response.changed();
                                });
                            });
                        }
                        header.col(|ui| {
                            let response = toolbar_button(ui, true, ToolbarIcon::AddColumn)
                                .on_hover_text(add_column_tip);
                            add_column_clicked |= response.clicked();
                        });
                    })
                    .body(|body| {
                        body.rows(32.0, visible_rows.len() + 1, |mut row| {
                            let row_index = row.index();
                            if row_index == visible_rows.len() {
                                row.col(|ui| {
                                    ui.painter().rect_filled(
                                        ui.max_rect(),
                                        egui::CornerRadius::ZERO,
                                        index_fill,
                                    );
                                    let response = toolbar_button(ui, true, ToolbarIcon::AddRow)
                                        .on_hover_text(add_row_tip);
                                    add_row_clicked |= response.clicked();
                                });
                                for _ in 0..col_count {
                                    row.col(|_| {});
                                }
                            } else {
                                let data_row = visible_rows[row_index];
                                row.col(|ui| {
                                    ui.painter().rect_filled(
                                        ui.max_rect(),
                                        egui::CornerRadius::ZERO,
                                        index_fill,
                                    );
                                    ui.centered_and_justified(|ui| {
                                        ui.weak((data_row + 1).to_string());
                                    });
                                });
                                for column_index in 0..col_count {
                                    row.col(|ui| {
                                        let response = ui.add(
                                            egui::TextEdit::singleline(
                                                &mut self.data.columns[column_index][data_row],
                                            )
                                            .frame(false)
                                            .desired_width(f32::INFINITY),
                                        );
                                        changed |= response.changed();
                                    });
                                }
                            }
                            row.col(|_| {});
                        });
                    });
                self.table_scroll_y = body_output.state.offset.y;
            });
        self.table_scroll_x = horizontal_scroll.state.offset.x;

        if changed {
            self.mark_dirty();
        }
        if add_row_clicked {
            self.add_row();
        }
        if add_column_clicked {
            self.add_column();
        }
    }
}

fn toolbar_button(ui: &mut egui::Ui, enabled: bool, icon: ToolbarIcon) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(48.0, 32.0), sense);
    let dark = ui.visuals().dark_mode;
    let (fill, stroke, icon_color) = if enabled {
        let visuals = ui.style().interact(&response);
        (visuals.bg_fill, visuals.bg_stroke, visuals.fg_stroke.color)
    } else if dark {
        (
            egui::Color32::from_rgb(43, 48, 59),
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(59, 66, 79)),
            egui::Color32::from_rgb(190, 199, 215),
        )
    } else {
        (
            egui::Color32::from_rgb(229, 234, 242),
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(207, 215, 227)),
            egui::Color32::from_rgb(91, 101, 119),
        )
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(14), fill);
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(14),
        stroke,
        egui::StrokeKind::Inside,
    );
    draw_toolbar_icon(ui.painter(), rect.center(), icon, icon_color);
    response
}

fn draw_toolbar_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    icon: ToolbarIcon,
    color: egui::Color32,
) {
    let stroke = egui::Stroke::new(1.6_f32, color);
    let point = |x: f32, y: f32| center + egui::vec2(x, y);
    let line = |from, to| painter.line_segment([from, to], stroke);

    match icon {
        ToolbarIcon::New => {
            line(point(-5.0, 0.0), point(5.0, 0.0));
            line(point(0.0, -5.0), point(0.0, 5.0));
        }
        ToolbarIcon::Open => {
            painter.add(egui::Shape::line(
                vec![
                    point(-7.0, -4.0),
                    point(-2.0, -4.0),
                    point(0.0, -2.0),
                    point(7.0, -2.0),
                    point(5.0, 5.0),
                    point(-7.0, 5.0),
                    point(-7.0, -4.0),
                ],
                stroke,
            ));
        }
        ToolbarIcon::Save => {
            painter.add(egui::Shape::line(
                vec![
                    point(-6.0, -6.0),
                    point(4.0, -6.0),
                    point(7.0, -3.0),
                    point(7.0, 6.0),
                    point(-7.0, 6.0),
                    point(-7.0, -5.0),
                    point(-6.0, -6.0),
                ],
                stroke,
            ));
            line(point(-3.0, -5.0), point(-3.0, -2.0));
            line(point(3.0, -5.0), point(3.0, -2.0));
            line(point(-3.0, 2.0), point(3.0, 2.0));
            line(point(-3.0, 5.0), point(3.0, 5.0));
        }
        ToolbarIcon::SaveAs => {
            painter.add(egui::Shape::line(
                vec![
                    point(-5.0, -7.0),
                    point(2.0, -7.0),
                    point(6.0, -3.0),
                    point(6.0, 0.0),
                ],
                stroke,
            ));
            line(point(-5.0, -7.0), point(-5.0, 7.0));
            line(point(-5.0, 7.0), point(1.0, 7.0));
            line(point(2.0, -7.0), point(2.0, -3.0));
            line(point(2.0, -3.0), point(6.0, -3.0));
            line(point(1.0, 4.0), point(7.0, 4.0));
            line(point(4.0, 1.0), point(7.0, 4.0));
            line(point(7.0, 4.0), point(4.0, 7.0));
        }
        ToolbarIcon::Table | ToolbarIcon::AddRow | ToolbarIcon::AddColumn => {
            let adding_row = matches!(icon, ToolbarIcon::AddRow);
            let adding_column = matches!(icon, ToolbarIcon::AddColumn);
            let adding = adding_row || adding_column;
            let left = if adding { -7.0 } else { -6.0 };
            let right = if adding { 3.0 } else { 6.0 };
            line(point(left, -5.0), point(right, -5.0));
            line(point(left, -1.0), point(right, -1.0));
            line(point(left, 3.0), point(right, 3.0));
            line(point(left, -5.0), point(left, 5.0));
            line(point(-1.0, -5.0), point(-1.0, 3.0));
            line(point(right, -5.0), point(right, 3.0));
            if adding_row {
                line(point(5.0, 3.0), point(5.0, 9.0));
                line(point(2.0, 6.0), point(8.0, 6.0));
            } else if adding_column {
                line(point(5.0, -3.0), point(5.0, 3.0));
                line(point(2.0, 0.0), point(8.0, 0.0));
            } else {
                line(point(left, 5.0), point(right, 5.0));
            }
        }
        ToolbarIcon::Text => {
            for y in [-5.0, -1.0, 3.0] {
                line(point(-6.0, y), point(6.0, y));
            }
        }
        ToolbarIcon::Delimiter => {
            line(point(-6.0, -4.0), point(6.0, -4.0));
            line(point(-3.0, 0.0), point(3.0, 0.0));
            line(point(-6.0, 4.0), point(6.0, 4.0));
        }
        ToolbarIcon::Info => {
            painter.circle_stroke(center, 6.5, stroke);
            line(point(0.0, -1.0), point(0.0, 4.0));
            painter.circle_filled(point(0.0, -3.0), 0.8, color);
        }
        ToolbarIcon::Settings => {
            painter.circle_stroke(center, 4.0, stroke);
            painter.circle_stroke(center, 1.6, stroke);
            for index in 0..8 {
                let angle = index as f32 * std::f32::consts::TAU / 8.0;
                let direction = egui::vec2(angle.cos(), angle.sin());
                line(center + direction * 4.8, center + direction * 7.0);
            }
        }
    }
}

fn shortcut_modifier() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    }
}

fn delimiter_symbol(delimiter: u8) -> &'static str {
    match delimiter {
        b',' => ",",
        b';' => ";",
        b'\t' => "\\t",
        b'|' => "|",
        _ => "?",
    }
}

fn excel_column_name(index: usize) -> String {
    let mut number = index + 1;
    let mut name = Vec::new();
    while number > 0 {
        number -= 1;
        name.push((b'A' + (number % 26) as u8) as char);
        number /= 26;
    }
    name.iter().rev().collect()
}

fn format_system_time(time: SystemTime) -> String {
    let Ok(since_epoch) = time.duration_since(UNIX_EPOCH) else {
        return "—".into();
    };
    let days = (since_epoch.as_secs() / 86_400) as i64;
    let seconds_in_day = since_epoch.as_secs() % 86_400;
    let shifted_days = days + 719_468;
    let era = if shifted_days >= 0 {
        shifted_days
    } else {
        shifted_days - 146_096
    } / 146_097;
    let day_of_era = shifted_days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += if month <= 2 { 1 } else { 0 };
    let hour = seconds_in_day / 3_600;
    let minute = (seconds_in_day % 3_600) / 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

fn format_elapsed(duration: Duration, language: &str) -> String {
    let total_minutes = duration.as_secs() / 60;
    let days = total_minutes / (24 * 60);
    let hours = (total_minutes % (24 * 60)) / 60;
    let minutes = total_minutes % 60;
    let days_label = translations()
        .get(&("time.days", language))
        .copied()
        .unwrap_or("d");
    let hours_label = translations()
        .get(&("time.hours", language))
        .copied()
        .unwrap_or("h");
    let minutes_label = translations()
        .get(&("time.minutes", language))
        .copied()
        .unwrap_or("m");
    format!("{days} {days_label} {hours} {hours_label} {minutes} {minutes_label}")
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1_000.0 && unit < UNITS.len() - 1 {
        value /= 1_000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn parse_csv(contents: &str, delimiter: u8) -> Result<TableData, csv::Error> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(true)
        .flexible(true)
        .from_reader(contents.as_bytes());
    let mut headers: Vec<String> = reader.headers()?.iter().map(str::to_owned).collect();
    let mut records = Vec::new();
    let mut width = headers.len();
    for record in reader.records() {
        let record = record?;
        width = width.max(record.len());
        records.push(record);
    }
    headers.resize_with(width, String::new);
    let mut columns = vec![Vec::with_capacity(records.len()); width];
    for record in &records {
        for (index, column) in columns.iter_mut().enumerate() {
            column.push(record.get(index).unwrap_or_default().to_owned());
        }
    }
    Ok(TableData {
        headers,
        columns,
        row_count: records.len(),
    })
}

fn detect_delimiter(contents: &str) -> u8 {
    let mut best_delimiter = b',';
    let mut best_score = (0_usize, 0_usize, 0_usize);

    for delimiter in [b',', b';', b'\t', b'|'] {
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .has_headers(false)
            .flexible(true)
            .from_reader(contents.as_bytes());
        let mut width_counts = HashMap::<usize, usize>::new();
        let mut valid = true;

        for record in reader.records() {
            match record {
                Ok(record) if record.len() > 1 => {
                    *width_counts.entry(record.len()).or_default() += 1;
                }
                Ok(_) => {}
                Err(_) => {
                    valid = false;
                    break;
                }
            }
        }
        if !valid {
            continue;
        }

        if let Some((width, count)) = width_counts
            .into_iter()
            .max_by_key(|(width, count)| (count * width.saturating_sub(1), *count, *width))
        {
            let score = (count * width.saturating_sub(1), count, width);
            if score > best_score {
                best_score = score;
                best_delimiter = delimiter;
            }
        }
    }

    best_delimiter
}

fn serialize_csv(data: &TableData, delimiter: u8) -> Result<String, csv::Error> {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .from_writer(Vec::new());
    writer.write_record(&data.headers)?;
    for row in 0..data.row_count {
        let record: Vec<&str> = data
            .columns
            .iter()
            .map(|column| column.get(row).map(String::as_str).unwrap_or_default())
            .collect();
        writer.write_record(record)?;
    }
    let bytes = writer.into_inner().map_err(|error| error.into_error())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn write_csv_file(path: &PathBuf, data: &TableData, delimiter: u8) -> Result<(), csv::Error> {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .from_path(path)?;
    writer.write_record(&data.headers)?;
    for row in 0..data.row_count {
        let record: Vec<&str> = data
            .columns
            .iter()
            .map(|column| column.get(row).map(String::as_str).unwrap_or_default())
            .collect();
        writer.write_record(record)?;
    }
    writer.flush().map_err(csv::Error::from)
}

fn translations() -> &'static HashMap<(&'static str, &'static str), &'static str> {
    static TRANSLATIONS: OnceLock<HashMap<(&str, &str), &str>> = OnceLock::new();
    TRANSLATIONS.get_or_init(|| {
        let mut map = HashMap::new();
        let contents = include_str!("../locales.csv");
        for line in contents.lines().skip(1) {
            let mut fields = line.splitn(7, ',');
            let key = fields.next().expect("locale key must exist");
            let ru = fields.next().expect("Russian translation must exist");
            let en = fields.next().expect("English translation must exist");
            let fr = fields.next().expect("French translation must exist");
            let es = fields.next().expect("Spanish translation must exist");
            let de = fields.next().expect("German translation must exist");
            let ja = fields.next().expect("Japanese translation must exist");
            map.insert((key, "ru"), ru);
            map.insert((key, "en"), en);
            map.insert((key, "fr"), fr);
            map.insert((key, "es"), es);
            map.insert((key, "de"), de);
            map.insert((key, "ja"), ja);
        }
        map
    })
}

fn language_key(language: &str) -> &'static str {
    match language {
        "ru" => "language.ru",
        "en" => "language.en",
        "fr" => "language.fr",
        "es" => "language.es",
        "de" => "language.de",
        "ja" => "language.ja",
        _ => "language.en",
    }
}

fn install_japanese_font(ctx: &egui::Context) -> bool {
    let candidates = [
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJKjp-Regular.otf",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJKjp-Regular.otf",
        "/usr/share/fonts/opentype/noto/NotoSansJP-Regular.otf",
        "/usr/share/fonts/truetype/fonts-japanese-gothic.ttf",
        "C:\\Windows\\Fonts\\YuGothR.ttc",
        "C:\\Windows\\Fonts\\meiryo.ttc",
    ];
    let Some(font_bytes) = candidates.iter().find_map(|path| std::fs::read(path).ok()) else {
        return false;
    };

    let mut definitions = egui::FontDefinitions::default();
    definitions.font_data.insert(
        "japanese-cjk".to_owned(),
        std::sync::Arc::new(egui::FontData::from_owned(font_bytes)),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        definitions
            .families
            .entry(family)
            .or_default()
            .push("japanese-cjk".to_owned());
    }
    ctx.set_fonts(definitions);
    true
}

impl CsvSpaceApp {
    fn delimiter_label_for(&self, delimiter: u8) -> &'static str {
        let key = match delimiter {
            b',' => "delimiter.comma",
            b';' => "delimiter.semicolon",
            b'\t' => "delimiter.tab",
            b'|' => "delimiter.pipe",
            _ => "action.delimiter",
        };
        self.tr(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_text_round_trips_quoted_delimiters() {
        let source = "name,note\nAda,\"hello, world\"\n";
        let data = parse_csv(source, b',').expect("valid CSV should parse");
        assert_eq!(data.headers, ["name", "note"]);
        assert_eq!(data.columns[1][0], "hello, world");
        assert_eq!(
            serialize_csv(&data, b',').expect("table should serialize"),
            source
        );
    }

    #[test]
    fn parser_pads_short_rows_and_respects_custom_delimiter() {
        let data = parse_csv("a;b;c\n1;2\n", b';').expect("valid CSV should parse");
        assert_eq!(data.row_count, 1);
        assert_eq!(data.headers.len(), 3);
        assert_eq!(data.columns[2][0], "");
    }

    #[test]
    fn delimiter_detection_ignores_separators_inside_quoted_fields() {
        let source = "name;note\nAda;\"contains , ; and |\"\nGrace;\"x, y\"\n";
        let delimiter = detect_delimiter(source);
        assert_eq!(delimiter, b';');
        let data = parse_csv(source, delimiter).expect("detected CSV should parse");
        assert_eq!(data.columns[1][0], "contains , ; and |");
    }

    #[test]
    fn changing_delimiter_rewrites_text_without_changing_quoted_values() {
        let source = "name,note\nAda,\"contains ; and, commas\"\n";
        let mut app = CsvSpaceApp::default();
        app.text_mode = true;
        app.text_buffer = source.to_owned();

        app.set_delimiter(b';');

        assert_eq!(app.delimiter, b';');
        assert!(app.dirty);
        assert_eq!(
            app.text_buffer,
            "name;note\nAda;\"contains ; and, commas\"\n"
        );
        let data = parse_csv(&app.text_buffer, app.delimiter).expect("converted CSV should parse");
        assert_eq!(data.columns[1][0], "contains ; and, commas");
    }

    #[test]
    fn file_information_formats_timestamps_and_unsaved_age() {
        assert_eq!(format_system_time(UNIX_EPOCH), "1970-01-01 00:00 UTC");
        assert_eq!(
            format_elapsed(Duration::from_secs(90 * 60), "en"),
            "0 d 1 h 30 m"
        );
    }

    #[test]
    fn excel_column_names_continue_after_z() {
        assert_eq!(excel_column_name(0), "A");
        assert_eq!(excel_column_name(25), "Z");
        assert_eq!(excel_column_name(26), "AA");
        assert_eq!(excel_column_name(51), "AZ");
        assert_eq!(excel_column_name(52), "BA");
    }

    #[test]
    fn new_document_stays_in_memory_until_saved_and_edits_mark_it_dirty() {
        let mut app = CsvSpaceApp::default();
        app.new_document();
        assert!(app.has_document());
        assert!(app.current_file.is_none());
        assert!(!app.dirty);
        assert_eq!(app.data.headers.len(), 3);

        app.add_row();
        assert!(app.dirty);
        assert!(app.dirty_since.is_some());
        assert_eq!(app.data.row_count, 1);

        app.add_column();
        assert_eq!(app.data.headers[3], "");
        assert_eq!(app.data.columns[3][0], "");
    }

    #[test]
    fn switching_tabs_preserves_each_documents_data_and_unsaved_state() {
        let mut app = CsvSpaceApp::default();
        app.new_document();
        app.data.headers[0] = "first".to_owned();
        app.mark_dirty();
        app.create_tab();
        app.data.headers[0] = "second".to_owned();
        app.activate_tab(0);

        assert_eq!(app.data.headers[0], "first");
        assert!(app.dirty);
        app.activate_tab(1);
        assert_eq!(app.data.headers[0], "second");
        assert!(!app.dirty);
    }

    #[test]
    fn every_locale_has_translations_including_japanese() {
        let translations = translations();
        for language in ["ru", "en", "fr", "es", "de", "ja"] {
            assert!(translations.contains_key(&("settings.title", language)));
            assert!(translations.contains_key(&("language.ja", language)));
            assert!(translations.contains_key(&("tab.save_close", language)));
            assert!(translations.contains_key(&("action.recent", language)));
        }
        assert_eq!(translations.get(&("settings.title", "ja")), Some(&"設定"));
        assert_eq!(
            translations.get(&("settings.version", "ru")),
            Some(&"Версия Alpha 0.5")
        );
        assert_eq!(
            translations.get(&("settings.version", "ja")),
            Some(&"バージョン Alpha 0.5")
        );
    }

    #[test]
    fn settings_ini_round_trips_preferences_and_recent_paths() {
        let mut recent_files = Vec::new();
        for index in 0..12 {
            update_recent_files(
                &mut recent_files,
                PathBuf::from(format!("/tmp/document-{index}.csv")),
            );
        }
        let special_path = PathBuf::from("/tmp/日本%25\nfile=1.csv");
        update_recent_files(&mut recent_files, special_path.clone());
        update_recent_files(&mut recent_files, PathBuf::from("/tmp/document-11.csv"));
        assert_eq!(recent_files.len(), 10);
        assert_eq!(recent_files[0], PathBuf::from("/tmp/document-11.csv"));
        assert_eq!(recent_files[1], special_path);

        let settings = SavedSettings {
            language: "ja".to_owned(),
            theme: Theme::Pink,
            recent_files,
        };
        assert_eq!(
            parse_settings(&serialize_settings(&settings)).expect("settings should parse"),
            settings
        );

        let unique_id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("test time should be after epoch")
            .as_nanos();
        let test_dir = std::env::temp_dir().join(format!(
            "csv-space-settings-{}-{unique_id}",
            std::process::id()
        ));
        let settings_path = test_dir.join("settings.ini");
        write_settings_to_path(&settings_path, &settings).expect("settings should be written");
        let saved_text =
            std::fs::read_to_string(&settings_path).expect("settings should be readable");
        assert_eq!(
            parse_settings(&saved_text).expect("written settings should parse"),
            settings
        );
        std::fs::remove_file(&settings_path).expect("test settings should be removed");
        std::fs::remove_dir(&test_dir).expect("test settings directory should be removed");
    }

    #[test]
    fn closing_a_dirty_tab_requests_confirmation_without_discarding_it() {
        let mut app = CsvSpaceApp::default();
        app.new_document();
        app.mark_dirty();

        app.request_close_tab(0);

        assert!(app.close_confirmation_open);
        assert_eq!(app.pending_close_tab, Some(0));
        assert!(app.dirty);
        assert_eq!(app.tabs.len(), 1);
    }

    #[test]
    fn closing_the_only_clean_tab_returns_to_the_empty_workspace() {
        let mut app = CsvSpaceApp::default();
        app.new_document();

        app.request_close_tab(0);

        assert_eq!(app.tabs.len(), 1);
        assert!(!app.has_document());
        assert!(!app.close_confirmation_open);
    }

    #[test]
    fn app_icon_resource_decodes_as_a_nonempty_image() {
        let image = image::load_from_memory_with_format(
            include_bytes!("../Resourse/SCV_space.ico"),
            image::ImageFormat::Ico,
        )
        .expect("application icon should decode");
        assert!(image.width() > 0);
        assert!(image.height() > 0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn japanese_font_includes_kanji_hiragana_and_katakana() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(install_japanese_font(ctx));
        });
        let _ = ctx.run(Default::default(), |_| {});
        assert!(ctx.fonts(|fonts| {
            let font_id = egui::FontId::proportional(16.0);
            ['日', '本', '語', 'あ', 'ア']
                .into_iter()
                .all(|character| fonts.has_glyph(&font_id, character))
        }));
    }
}
