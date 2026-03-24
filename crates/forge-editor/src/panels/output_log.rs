//! Output Log — collapsible log panel with level filtering and search.

use crate::panels::helpers::matches_search;
use crate::theme::{
    BG_CARD, CORNER_RADIUS, STATUS_ERROR, STATUS_SUCCESS, STATUS_WARNING, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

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

// ---------------------------------------------------------------------------
// OutputLog
// ---------------------------------------------------------------------------

/// Collapsible output log panel with filtering and search.
pub struct OutputLog {
    /// Whether the panel is showing the full expanded view.
    pub is_expanded: bool,
    /// Log entry buffer.
    pub entries: Vec<LogEntry>,
    /// Minimum level to display.
    pub filter_level: LogLevel,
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
            let excess = self.entries.len() - self.max_entries;
            self.entries.drain(..excess);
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
            1 => self.use_separate_window = false,  // dock
            2 => {
                self.use_separate_window = false;
                self.is_expanded = false;
            }
            _ => {}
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
        // Header.
        ui.horizontal(|ui| {
            ui.colored_label(TEXT_PRIMARY, egui::RichText::new("Output Log").strong());
            ui.separator();

            // Filter level dropdown.
            ui.label("Level:");
            egui::ComboBox::from_id_salt("output_log_level_filter")
                .selected_text(self.filter_level.label())
                .show_ui(ui, |ui| {
                    for &level in LogLevel::all() {
                        ui.selectable_value(&mut self.filter_level, level, level.label());
                    }
                });

            ui.separator();

            // Search box.
            ui.add(
                egui::TextEdit::singleline(&mut self.search_filter)
                    .hint_text("Search...")
                    .desired_width(140.0),
            );

            ui.separator();

            if ui.button("Clear").clicked() {
                self.clear();
            }

            ui.checkbox(&mut self.auto_scroll, "Auto-scroll");

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("\u{25BC} Collapse").clicked() {
                    self.is_expanded = false;
                }
            });
        });

        ui.separator();

        // Scrollable entry list.
        let search_lower = self.search_filter.to_lowercase();

        egui::ScrollArea::vertical()
            .stick_to_bottom(self.auto_scroll)
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for entry in &self.entries {
                    // Level filter.
                    if entry.level < self.filter_level {
                        continue;
                    }
                    // Text search filter.
                    if !matches_search(&entry.message, &search_lower) {
                        continue;
                    }

                    ui.horizontal(|ui| {
                        // Level badge.
                        let badge = format!("[{}]", entry.level.label());
                        let badge_color = entry.level.color();

                        // Small rounded background behind the badge.
                        let badge_galley = ui.painter().layout_no_wrap(
                            badge.clone(),
                            egui::FontId::monospace(11.0),
                            badge_color,
                        );
                        let badge_size = badge_galley.size();
                        let (badge_rect, _) = ui.allocate_exact_size(
                            badge_size + egui::vec2(6.0, 2.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(
                            badge_rect,
                            egui::CornerRadius::same(CORNER_RADIUS),
                            BG_CARD,
                        );
                        ui.painter().galley(
                            badge_rect.min + egui::vec2(3.0, 1.0),
                            badge_galley,
                            badge_color,
                        );

                        // Timestamp.
                        ui.colored_label(
                            TEXT_SECONDARY,
                            egui::RichText::new(&entry.timestamp).small(),
                        );

                        // Source tag.
                        if let Some(ref source) = entry.source {
                            ui.colored_label(
                                TEXT_SECONDARY,
                                egui::RichText::new(format!("({})", source)).small(),
                            );
                        }

                        // Message.
                        ui.label(egui::RichText::new(&entry.message).color(TEXT_PRIMARY));
                    });
                }
            });
    }
}
