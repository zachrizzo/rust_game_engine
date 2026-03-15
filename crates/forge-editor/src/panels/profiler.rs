//! Profiler panel — frame times and performance stats.

use std::collections::VecDeque;

/// State for the profiler panel.
pub struct ProfilerPanel {
    /// Rolling history of frame times in milliseconds.
    frame_times: VecDeque<f32>,
    /// Maximum number of frame time samples to keep.
    max_samples: usize,
}

impl Default for ProfilerPanel {
    fn default() -> Self {
        Self {
            frame_times: VecDeque::new(),
            max_samples: 300,
        }
    }
}

impl ProfilerPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a frame time sample (in seconds).
    pub fn record_frame_time(&mut self, dt_seconds: f32) {
        let ms = dt_seconds * 1000.0;
        self.frame_times.push_back(ms);
        if self.frame_times.len() > self.max_samples {
            self.frame_times.pop_front();
        }
    }

    /// Render the profiler panel into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.label("Profiler");
        ui.separator();

        let avg = if self.frame_times.is_empty() {
            0.0
        } else {
            self.frame_times.iter().sum::<f32>() / self.frame_times.len() as f32
        };

        let fps = if avg > 0.0 { 1000.0 / avg } else { 0.0 };

        ui.label(format!("FPS: {:.1}", fps));
        ui.label(format!("Frame time: {:.2} ms (avg)", avg));
        ui.label(format!("Samples: {}", self.frame_times.len()));

        ui.separator();

        // Simple frame time graph.
        if !self.frame_times.is_empty() {
            let points: Vec<f32> = self.frame_times.iter().copied().collect();
            let max_ms = points.iter().cloned().fold(0.0f32, f32::max).max(16.67);

            let (rect, _response) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 80.0),
                egui::Sense::hover(),
            );

            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 2.0, egui::Color32::from_rgb(20, 20, 20));

            let n = points.len();
            if n >= 2 {
                let step = rect.width() / (n - 1) as f32;
                let line_points: Vec<egui::Pos2> = points
                    .iter()
                    .enumerate()
                    .map(|(i, &ms)| {
                        let x = rect.left() + i as f32 * step;
                        let y = rect.bottom() - (ms / max_ms) * rect.height();
                        egui::pos2(x, y)
                    })
                    .collect();

                painter.add(egui::Shape::line(
                    line_points,
                    egui::Stroke::new(1.5, egui::Color32::GREEN),
                ));
            }

            // 16.67ms reference line (60 FPS).
            let y_60fps = rect.bottom() - (16.67 / max_ms) * rect.height();
            painter.line_segment(
                [
                    egui::pos2(rect.left(), y_60fps),
                    egui::pos2(rect.right(), y_60fps),
                ],
                egui::Stroke::new(1.0, egui::Color32::from_rgba_premultiplied(255, 255, 0, 80)),
            );
        }
    }
}
