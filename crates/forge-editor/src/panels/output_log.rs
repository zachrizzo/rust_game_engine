//! Output Log — collapsible log panel with level filtering and search.

use crate::panels::helpers::matches_search;
use crate::theme::{
    STATUS_ERROR, STATUS_INFO, STATUS_SUCCESS, STATUS_WARNING, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets::ui as ui_helpers;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Log severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    /// Short uppercase label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }

    /// Color used for the level badge.
    pub fn color(&self) -> egui::Color32 {
        match self {
            Self::Trace | Self::Debug => TEXT_SECONDARY,
            Self::Info => STATUS_SUCCESS,
            Self::Warn => STATUS_WARNING,
            Self::Error => STATUS_ERROR,
        }
    }

    /// All variants in order.
    pub fn all() -> &'static [LogLevel] {
        &[
            LogLevel::Trace,
            LogLevel::Debug,
            LogLevel::Info,
            LogLevel::Warn,
            LogLevel::Error,
        ]
    }
}

/// A single log entry with timestamp and optional source tag.
#[derive(Debug, Clone)]
pub struct LogEntry {
    pub level: LogLevel,
    pub message: String,
    pub timestamp: String,
    pub source: Option<String>,
}

/// Per-level visibility toggles used by the pill row.
#[derive(Debug, Clone, Copy)]
pub struct LevelFilter {
    pub debug: bool,
    pub info: bool,
    pub warn: bool,
    pub error: bool,
}

impl Default for LevelFilter {
    fn default() -> Self {
        Self {
            debug: true,
            info: true,
            warn: true,
            error: true,
        }
    }
}

impl LevelFilter {
    /// Returns `true` if the given level is allowed through the filter.
    fn allows(&self, level: LogLevel) -> bool {
        match level {
            // Trace piggy-backs on Debug visibility.
            LogLevel::Trace | LogLevel::Debug => self.debug,
            LogLevel::Info => self.info,
            LogLevel::Warn => self.warn,
            LogLevel::Error => self.error,
        }
    }

    fn get_mut(&mut self, level: LogLevel) -> &mut bool {
        match level {
            LogLevel::Trace | LogLevel::Debug => &mut self.debug,
            LogLevel::Info => &mut self.info,
            LogLevel::Warn => &mut self.warn,
            LogLevel::Error => &mut self.error,
        }
    }
}

// ---------------------------------------------------------------------------
// OutputLog
// ---------------------------------------------------------------------------

/// Collapsible output log panel with filtering and search.
pub struct OutputLog {
    /// Whether the panel is showing the full expanded view.
    pub is_expanded: bool,
    /// Log entry buffer.
    pub entries: Vec<LogEntry>,
    /// Minimum level to display (retained for API compatibility).
    pub filter_level: LogLevel,
    /// Per-level visibility toggles driving the pill filter row.
    pub enabled_levels: LevelFilter,
    /// Automatically scroll to the newest entry.
    pub auto_scroll: bool,
    /// Text filter for searching messages.
    pub search_filter: String,
    /// Maximum number of entries to keep (oldest are trimmed).
    pub max_entries: usize,
    /// When `true`, the output log is shown in a separate OS window.
    pub use_separate_window: bool,
}

impl Default for OutputLog {
    fn default() -> Self {
        Self {
            is_expanded: false,
            entries: Vec::new(),
            filter_level: LogLevel::Info,
            enabled_levels: LevelFilter::default(),
            auto_scroll: true,
            search_filter: String::new(),
            max_entries: 1000,
            use_separate_window: false,
        }
    }
}

impl OutputLog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a log entry, trimming the buffer to `max_entries`.
    pub fn push(&mut self, entry: LogEntry) {
        self.entries.push(entry);
        if self.entries.len() > self.max_entries {
            self.entries.drain(..self.entries.len() - self.max_entries);
        }
    }

    /// Remove all entries.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Show the output log in a separate OS window (viewport).
    /// Called each frame; renders nothing if `use_separate_window` is `false`.
    pub fn show_as_viewport(&mut self, ctx: &egui::Context) {
        if !self.use_separate_window || !self.is_expanded {
            return;
        }
        use crate::panels::helpers::ViewportResult;
        let result = crate::panels::helpers::show_in_viewport(
            ctx,
            "output_log_viewport",
            "Output Log",
            egui::vec2(900.0, 400.0),
            egui::vec2(400.0, 200.0),
            "Move back inside the main editor window",
            |ui| {
                self.expanded_ui(ui);
            },
        );
        match result {
            ViewportResult::Dock => self.use_separate_window = false,
            ViewportResult::Close => {
                self.use_separate_window = false;
                self.is_expanded = false;
            }
            ViewportResult::Open => {}
        }
    }

    // -----------------------------------------------------------------------
    // Collapsed view — single bar
    // -----------------------------------------------------------------------

    /// Render a single-line summary bar. Clicking it expands the log.
    pub fn collapsed_ui(&mut self, ui: &mut egui::Ui) {
        let response = ui.horizontal(|ui| {
            if let Some(last) = self.entries.last() {
                // Level badge.
                let badge = format!("[{}]", last.level.label());
                ui.colored_label(last.level.color(), &badge);

                // Truncated message.
                let max_len = 120;
                let msg = if last.message.len() > max_len {
                    format!("{}...", &last.message[..max_len])
                } else {
                    last.message.clone()
                };
                ui.colored_label(TEXT_PRIMARY, &msg);
            } else {
                ui.colored_label(TEXT_SECONDARY, "No messages");
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("\u{25B2} Expand").clicked() {
                    self.is_expanded = true;
                }
            });
        });

        // Also expand if the bar itself is clicked.
        if response.response.clicked() {
            self.is_expanded = true;
        }
    }

    // -----------------------------------------------------------------------
    // Expanded view — full log viewer
    // -----------------------------------------------------------------------

    /// Render the full log viewer with header, filters, and scrollable entries.
    pub fn expanded_ui(&mut self, ui: &mut egui::Ui) {
        // ---- Title row ----
        ui_helpers::panel_title(ui, "Output Log");

        // ---- Toolbar row: search | level pills | Clear | auto-scroll ----
        ui.horizontal(|ui| {
            // Search (takes up flexible space on the left, bounded width).
            ui.allocate_ui_with_layout(
                egui::vec2(220.0, ui.spacing().interact_size.y),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui_helpers::search_box(ui, &mut self.search_filter, "Filter log...");
                },
            );

            ui.add_space(8.0);

            // Level filter pills — click toggles.
            for (level, color) in [
                (LogLevel::Info, STATUS_INFO),
                (LogLevel::Warn, STATUS_WARNING),
                (LogLevel::Error, STATUS_ERROR),
                (LogLevel::Debug, TEXT_SECONDARY),
            ] {
                let enabled_slot = self.enabled_levels.get_mut(level);
                let fill = if *enabled_slot {
                    color
                } else {
                    color.linear_multiply(0.25)
                };
                // Interact over the pill rect.
                let before = ui.cursor().min;
                ui_helpers::badge(ui, level.label(), fill);
                let after = ui.cursor().min;
                let pill_rect = egui::Rect::from_min_max(
                    egui::pos2(before.x, ui.min_rect().top()),
                    egui::pos2(after.x, ui.min_rect().bottom()),
                );
                let resp = ui.interact(
                    pill_rect,
                    ui.id().with(("log_pill", level.label())),
                    egui::Sense::click(),
                );
                if resp.clicked() {
                    *enabled_slot = !*enabled_slot;
                }
            }

            // Right-aligned controls.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui_helpers::ghost_button(ui, "Clear").clicked() {
                    self.clear();
                }
                ui.add_space(6.0);
                ui.checkbox(&mut self.auto_scroll, "Auto-scroll");
                ui.add_space(6.0);
                if ui.small_button("\u{25BC} Collapse").clicked() {
                    self.is_expanded = false;
                }
            });
        });

        ui_helpers::divider(ui);

        // ---- Empty-state shortcut ----
        if self.entries.is_empty() {
            ui_helpers::empty_state(ui, "\u{1F4DD}", "No log messages yet", None);
            return;
        }

        // ---- Scrollable entry list ----
        let search_lower = self.search_filter.to_lowercase();

        egui::ScrollArea::vertical()
            .stick_to_bottom(self.auto_scroll)
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for entry in &self.entries {
                    // Per-level toggle filter (pills).
                    if !self.enabled_levels.allows(entry.level) {
                        continue;
                    }
                    // Legacy minimum-level filter (kept for API compatibility).
                    if entry.level < self.filter_level {
                        continue;
                    }
                    // Text search filter.
                    if !matches_search(&entry.message, &search_lower) {
                        continue;
                    }

                    let row = ui.horizontal(|ui| {
                        // Severity marker — a thin colored bar in the left column.
                        let marker_color = entry.level.color();
                        let (marker_rect, _) = ui.allocate_exact_size(
                            egui::vec2(3.0, ui.spacing().interact_size.y),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(
                            marker_rect,
                            egui::CornerRadius::same(2),
                            marker_color,
                        );

                        // Level label (small, colored).
                        ui.label(
                            egui::RichText::new(entry.level.label())
                                .monospace()
                                .small()
                                .color(marker_color)
                                .strong(),
                        );

                        // Timestamp (dimmed).
                        ui.label(
                            egui::RichText::new(&entry.timestamp)
                                .small()
                                .color(TEXT_SECONDARY),
                        );

                        // Source tag (dimmed).
                        if let Some(ref source) = entry.source {
                            ui.label(
                                egui::RichText::new(format!("({})", source))
                                    .small()
                                    .color(TEXT_SECONDARY),
                            );
                        }

                        // Message.
                        ui.label(egui::RichText::new(&entry.message).color(TEXT_PRIMARY));
                    });

                    // Hover highlight.
                    let row_resp = row.response.interact(egui::Sense::hover());
                    ui_helpers::paint_hover_background(ui, &row_resp);
                }
            });
    }
}
