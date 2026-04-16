//! Profiler panel — frame time graph and performance stats.

use crate::theme;
use crate::widgets::ui as ui_helpers;
use std::collections::VecDeque;

/// State for the profiler panel.
pub struct ProfilerPanel {
    /// Rolling history of frame times in milliseconds.
    pub frame_times: VecDeque<f32>,
    /// Maximum number of frame time samples to keep.
    pub max_history: usize,
}

impl Default for ProfilerPanel {
    fn default() -> Self {
        Self {
            frame_times: VecDeque::new(),
            max_history: 120,
        }
    }
}

impl ProfilerPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a frame time sample (in seconds). Converts to milliseconds internally.
    pub fn push_frame_time(&mut self, dt: f32) {
        let ms = dt * 1000.0;
        self.frame_times.push_back(ms);
        if self.frame_times.len() > self.max_history {
            self.frame_times.pop_front();
        }
    }

    /// Average frame time in ms over the recorded history.
    fn avg_frame_time(&self) -> f32 {
        if self.frame_times.is_empty() {
            return 0.0;
        }
        self.frame_times.iter().sum::<f32>() / self.frame_times.len() as f32
    }

    /// Min/max frame times over the history (ms). Returns `(0, 0)` when empty.
    fn min_max_frame_time(&self) -> (f32, f32) {
        if self.frame_times.is_empty() {
            return (0.0, 0.0);
        }
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for &v in &self.frame_times {
            if v < lo {
                lo = v;
            }
            if v > hi {
                hi = v;
            }
        }
        (lo, hi)
    }

    /// Current FPS based on average frame time.
    fn fps(&self) -> f32 {
        let avg = self.avg_frame_time();
        if avg > 0.0 { 1000.0 / avg } else { 0.0 }
    }

    /// Render the profiler panel into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui_helpers::panel_title(ui, "Profiler");

        let avg = self.avg_frame_time();
        let fps = self.fps();
        let (min_ms, max_ms) = self.min_max_frame_time();
        let fps_col = theme::fps_color(fps as f64);

        // ---- Frame stats group ----
        ui_helpers::persisted_collapsing(
            ui,
            "profiler_frame_group",
            "Frame",
            Some("\u{23F1}"),
            true,
            |ui| {
                ui_helpers::labeled_row(ui, "FPS", |ui| {
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new(format!("{:.0}", fps))
                                    .color(fps_col)
                                    .strong(),
                            );
                        },
                    );
                });
                ui_helpers::labeled_row(ui, "Avg frame", |ui| {
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new(format!("{:.2} ms", avg))
                                    .color(theme::TEXT_PRIMARY),
                            );
                        },
                    );
                });
                ui_helpers::labeled_row(ui, "Min / Max", |ui| {
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            let max_col = if max_ms > 33.33 {
                                theme::STATUS_ERROR
                            } else if max_ms > 16.67 {
                                theme::STATUS_WARNING
                            } else {
                                theme::STATUS_SUCCESS
                            };
                            ui.label(
                                egui::RichText::new(format!("{:.2}", max_ms)).color(max_col),
                            );
                            ui.label(
                                egui::RichText::new(" / ").color(theme::TEXT_SECONDARY),
                            );
                            ui.label(
                                egui::RichText::new(format!("{:.2}", min_ms))
                                    .color(theme::STATUS_SUCCESS),
                            );
                            ui.label(
                                egui::RichText::new("ms ").color(theme::TEXT_SECONDARY),
                            );
                        },
                    );
                });
                ui_helpers::labeled_row(ui, "Samples", |ui| {
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} / {}",
                                    self.frame_times.len(),
                                    self.max_history
                                ))
                                .color(theme::TEXT_SECONDARY),
                            );
                        },
                    );
                });
            },
        );

        // ---- Frame-time graph group ----
        ui_helpers::persisted_collapsing(
            ui,
            "profiler_graph_group",
            "Frame-Time Graph",
            Some("\u{1F4C8}"),
            true,
            |ui| {
                if self.frame_times.is_empty() {
                    ui_helpers::empty_state(
                        ui,
                        "\u{1F4CA}",
                        "No frame data yet",
                        Some("Run the editor for a moment to gather samples."),
                    );
                    return;
                }

                let points: Vec<f32> = self.frame_times.iter().copied().collect();
                let graph_max_ms = points.iter().cloned().fold(0.0f32, f32::max).max(16.67);

                let graph_height = 100.0f32;
                let available_width = ui.available_width();
                let (rect, _response) = ui.allocate_exact_size(
                    egui::vec2(available_width, graph_height),
                    egui::Sense::hover(),
                );

                let painter = ui.painter_at(rect);

                // Background.
                painter.rect_filled(rect, 4.0, theme::BG_CARD.linear_multiply(0.7));

                let n = points.len();
                let bar_width = (rect.width() / n as f32).max(1.0);

                for (i, &ms) in points.iter().enumerate() {
                    let bar_height = (ms / graph_max_ms) * rect.height();
                    let x = rect.left() + i as f32 * bar_width;
                    let bar_rect = egui::Rect::from_min_size(
                        egui::pos2(x, rect.bottom() - bar_height),
                        egui::vec2(bar_width.max(1.0), bar_height),
                    );

                    let color = if ms > 33.33 {
                        theme::STATUS_ERROR
                    } else if ms > 16.67 {
                        theme::STATUS_WARNING
                    } else {
                        theme::STATUS_SUCCESS
                    };

                    painter.rect_filled(bar_rect, 0.0, color);
                }

                // 60 FPS reference line (16.67 ms).
                let y_60fps = rect.bottom() - (16.67 / graph_max_ms) * rect.height();
                painter.line_segment(
                    [
                        egui::pos2(rect.left(), y_60fps),
                        egui::pos2(rect.right(), y_60fps),
                    ],
                    egui::Stroke::new(1.0, theme::STATUS_WARNING.linear_multiply(0.6)),
                );

                // 30 FPS reference line (33.33 ms).
                if graph_max_ms > 33.33 {
                    let y_30fps = rect.bottom() - (33.33 / graph_max_ms) * rect.height();
                    painter.line_segment(
                        [
                            egui::pos2(rect.left(), y_30fps),
                            egui::pos2(rect.right(), y_30fps),
                        ],
                        egui::Stroke::new(1.0, theme::STATUS_ERROR.linear_multiply(0.6)),
                    );
                }

                ui.add_space(4.0);
                ui_helpers::hint(
                    ui,
                    "Green \u{2264} 60 FPS  \u{2022}  Yellow \u{2264} 30 FPS  \u{2022}  Red < 30 FPS",
                );
            },
        );
    }
}
