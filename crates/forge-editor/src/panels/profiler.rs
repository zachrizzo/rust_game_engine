//! Profiler panel — frame time graph and performance stats.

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

    /// Current FPS based on average frame time.
    fn fps(&self) -> f32 {
        let avg = self.avg_frame_time();
        if avg > 0.0 {
            1000.0 / avg
        } else {
            0.0
        }
    }

    /// Render the profiler panel into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let avg = self.avg_frame_time();
        let fps = self.fps();

        // FPS and frame time stats.
        ui.horizontal(|ui| {
            let fps_color = if fps >= 55.0 {
                egui::Color32::from_rgb(100, 220, 100)
            } else if fps >= 30.0 {
                egui::Color32::YELLOW
            } else {
                egui::Color32::from_rgb(255, 100, 100)
            };
            ui.colored_label(fps_color, format!("FPS: {:.0}", fps));
            ui.separator();
            ui.label(format!("Frame: {:.2} ms", avg));
            ui.separator();
            ui.label(format!("Samples: {}", self.frame_times.len()));
        });

        ui.separator();

        // Bar graph of recent frame times.
        if self.frame_times.is_empty() {
            ui.colored_label(egui::Color32::GRAY, "(no frame data)");
            return;
        }

        let points: Vec<f32> = self.frame_times.iter().copied().collect();
        let max_ms = points.iter().cloned().fold(0.0f32, f32::max).max(16.67);

        let graph_height = 100.0f32;
        let available_width = ui.available_width();
        let (rect, _response) = ui.allocate_exact_size(
            egui::vec2(available_width, graph_height),
            egui::Sense::hover(),
        );

        let painter = ui.painter_at(rect);

        // Background.
        painter.rect_filled(rect, 2.0, egui::Color32::from_rgb(20, 20, 20));

        let n = points.len();
        let bar_width = (rect.width() / n as f32).max(1.0);

        for (i, &ms) in points.iter().enumerate() {
            let bar_height = (ms / max_ms) * rect.height();
            let x = rect.left() + i as f32 * bar_width;
            let bar_rect = egui::Rect::from_min_size(
                egui::pos2(x, rect.bottom() - bar_height),
                egui::vec2(bar_width.max(1.0), bar_height),
            );

            let color = if ms > 33.33 {
                egui::Color32::from_rgb(255, 80, 80)
            } else if ms > 16.67 {
                egui::Color32::YELLOW
            } else {
                egui::Color32::from_rgb(80, 200, 80)
            };

            painter.rect_filled(bar_rect, 0.0, color);
        }

        // 60 FPS reference line (16.67 ms).
        let y_60fps = rect.bottom() - (16.67 / max_ms) * rect.height();
        painter.line_segment(
            [
                egui::pos2(rect.left(), y_60fps),
                egui::pos2(rect.right(), y_60fps),
            ],
            egui::Stroke::new(
                1.0,
                egui::Color32::from_rgba_premultiplied(255, 255, 0, 120),
            ),
        );

        // 30 FPS reference line (33.33 ms).
        if max_ms > 33.33 {
            let y_30fps = rect.bottom() - (33.33 / max_ms) * rect.height();
            painter.line_segment(
                [
                    egui::pos2(rect.left(), y_30fps),
                    egui::pos2(rect.right(), y_30fps),
                ],
                egui::Stroke::new(
                    1.0,
                    egui::Color32::from_rgba_premultiplied(255, 80, 80, 120),
                ),
            );
        }
    }
}
