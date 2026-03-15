//! Console panel — log output and command entry.

/// A single log entry.
#[derive(Debug, Clone)]
pub struct LogEntry {
    pub level: LogLevel,
    pub message: String,
}

/// Log level for console entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    fn color(&self) -> egui::Color32 {
        match self {
            Self::Trace => egui::Color32::GRAY,
            Self::Debug => egui::Color32::LIGHT_GRAY,
            Self::Info => egui::Color32::WHITE,
            Self::Warn => egui::Color32::YELLOW,
            Self::Error => egui::Color32::from_rgb(255, 100, 100),
        }
    }
}

/// State for the console panel.
pub struct ConsolePanel {
    /// Log buffer.
    entries: Vec<LogEntry>,
    /// Command input text.
    command_input: String,
    /// Whether to auto-scroll to the bottom.
    auto_scroll: bool,
    /// Maximum entries to keep.
    max_entries: usize,
}

impl Default for ConsolePanel {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            command_input: String::new(),
            auto_scroll: true,
            max_entries: 1000,
        }
    }
}

impl ConsolePanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a log entry to the console.
    pub fn log(&mut self, level: LogLevel, message: impl Into<String>) {
        self.entries.push(LogEntry {
            level,
            message: message.into(),
        });
        if self.entries.len() > self.max_entries {
            self.entries.remove(0);
        }
    }

    /// Clear all log entries.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Render the console panel into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.label("Console");
        ui.separator();

        ui.horizontal(|ui| {
            if ui.button("Clear").clicked() {
                self.clear();
            }
            ui.checkbox(&mut self.auto_scroll, "Auto-scroll");
        });

        ui.separator();

        let scroll = egui::ScrollArea::vertical()
            .stick_to_bottom(self.auto_scroll)
            .max_height(ui.available_height() - 30.0);

        scroll.show(ui, |ui| {
            for entry in &self.entries {
                ui.colored_label(entry.level.color(), &entry.message);
            }
        });

        ui.separator();

        let response = ui.horizontal(|ui| {
            ui.label(">");
            let response = ui.text_edit_singleline(&mut self.command_input);
            response
        });

        if response.inner.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && !self.command_input.is_empty()
        {
            let cmd = std::mem::take(&mut self.command_input);
            self.log(LogLevel::Info, format!("> {}", cmd));
            // Command execution would go here.
        }
    }
}
