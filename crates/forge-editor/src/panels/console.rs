//! Console panel — log viewer with level filtering and Rhai REPL input.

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
    fn label(&self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }

    fn color(&self) -> egui::Color32 {
        match self {
            Self::Trace => egui::Color32::GRAY,
            Self::Debug => egui::Color32::LIGHT_GRAY,
            Self::Info => egui::Color32::from_rgb(100, 220, 100),
            Self::Warn => egui::Color32::YELLOW,
            Self::Error => egui::Color32::from_rgb(255, 100, 100),
        }
    }

    fn all() -> &'static [LogLevel] {
        &[
            LogLevel::Trace,
            LogLevel::Debug,
            LogLevel::Info,
            LogLevel::Warn,
            LogLevel::Error,
        ]
    }
}

/// A single log entry with timestamp and optional source.
#[derive(Debug, Clone)]
pub struct LogEntry {
    pub level: LogLevel,
    pub message: String,
    pub timestamp: String,
    pub source: Option<String>,
}

/// State for the console panel.
pub struct ConsolePanel {
    /// Log buffer.
    pub logs: Vec<LogEntry>,
    /// Command input text for the REPL.
    pub input_text: String,
    /// Maximum entries to keep.
    pub max_logs: usize,
    /// Minimum level to display.
    pub filter_level: LogLevel,
    /// Whether to auto-scroll to the bottom.
    pub auto_scroll: bool,
}

impl Default for ConsolePanel {
    fn default() -> Self {
        Self {
            logs: Vec::new(),
            input_text: String::new(),
            max_logs: 1000,
            filter_level: LogLevel::Trace,
            auto_scroll: true,
        }
    }
}

impl ConsolePanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a log entry with a timestamp.
    pub fn add_log(&mut self, level: LogLevel, message: impl Into<String>) {
        // Use a simple incrementing counter as timestamp since we don't have chrono.
        let timestamp = format!("{:>5}", self.logs.len());
        self.logs.push(LogEntry {
            level,
            message: message.into(),
            timestamp,
            source: None,
        });
        if self.logs.len() > self.max_logs {
            self.logs.remove(0);
        }
    }

    /// Add a log entry with a source tag.
    pub fn add_log_with_source(
        &mut self,
        level: LogLevel,
        message: impl Into<String>,
        source: impl Into<String>,
    ) {
        let timestamp = format!("{:>5}", self.logs.len());
        self.logs.push(LogEntry {
            level,
            message: message.into(),
            timestamp,
            source: Some(source.into()),
        });
        if self.logs.len() > self.max_logs {
            self.logs.remove(0);
        }
    }

    /// Clear all log entries.
    pub fn clear(&mut self) {
        self.logs.clear();
    }

    /// Render the console panel into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Output Log");
            ui.separator();
            ui.label(format!("{} entries", self.logs.len()));
        });

        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            ui.label("Level:");
            egui::ComboBox::from_id_salt("console_level_filter")
                .selected_text(self.filter_level.label())
                .show_ui(ui, |ui| {
                    for &level in LogLevel::all() {
                        ui.selectable_value(&mut self.filter_level, level, level.label());
                    }
                });

            ui.separator();

            if ui.button("Clear").clicked() {
                self.clear();
            }

            ui.separator();

            ui.checkbox(&mut self.auto_scroll, "Auto-scroll");
        });

        ui.separator();

        // Scrollable log list.
        let available_height = ui.available_height() - 30.0;
        let scroll = egui::ScrollArea::vertical()
            .stick_to_bottom(self.auto_scroll)
            .max_height(available_height.max(40.0));

        scroll.show(ui, |ui| {
            for entry in &self.logs {
                if entry.level < self.filter_level {
                    continue;
                }

                ui.horizontal(|ui| {
                    // Level badge with color.
                    let badge_text = format!("[{}]", entry.level.label());
                    ui.colored_label(entry.level.color(), &badge_text);

                    // Timestamp.
                    ui.colored_label(egui::Color32::DARK_GRAY, &entry.timestamp);

                    // Source tag if present.
                    if let Some(ref source) = entry.source {
                        ui.colored_label(
                            egui::Color32::from_rgb(150, 150, 200),
                            format!("({})", source),
                        );
                    }

                    // Message text.
                    ui.label(&entry.message);
                });
            }
        });

        ui.separator();

        // Bottom REPL input.
        let response = ui.horizontal(|ui| {
            ui.label(">");
            let te = ui.text_edit_singleline(&mut self.input_text);
            te
        });

        if response.inner.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && !self.input_text.is_empty()
        {
            let cmd = std::mem::take(&mut self.input_text);
            self.add_log_with_source(LogLevel::Info, format!("> {}", cmd), "repl");
            // Rhai evaluation would go here — for now echo the command.
            self.add_log_with_source(LogLevel::Debug, "(Rhai eval not yet connected)", "repl");
        }
    }
}
