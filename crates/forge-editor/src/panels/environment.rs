//! Environment panel — sky, fog, and ambient lighting controls.

/// Environment settings panel state.
pub struct EnvironmentPanel {
    pub sky_enabled: bool,
    pub time_of_day: f32,
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
    pub fog_enabled: bool,
    pub fog_density: f32,
    pub fog_color: [f32; 3],
    pub ambient_color: [f32; 3],
    pub ambient_intensity: f32,
}

impl Default for EnvironmentPanel {
    fn default() -> Self {
        Self {
            sky_enabled: true,
            time_of_day: 12.0,
            sun_color: [1.0, 0.95, 0.85],
            sun_intensity: 1.0,
            fog_enabled: false,
            fog_density: 0.005,
            fog_color: [0.5, 0.6, 0.8],
            ambient_color: [0.4, 0.45, 0.55],
            ambient_intensity: 0.1,
        }
    }
}

impl EnvironmentPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Environment");
        ui.separator();

        // Sky section
        egui::CollapsingHeader::new("Sky")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Enabled");
                    ui.checkbox(&mut self.sky_enabled, "");
                });
                ui.horizontal(|ui| {
                    ui.label("Time of Day");
                    ui.add(egui::Slider::new(&mut self.time_of_day, 0.0..=24.0).suffix("h"));
                });
            });

        ui.separator();

        // Sun section
        egui::CollapsingHeader::new("Sun")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Color");
                    ui.color_edit_button_rgb(&mut self.sun_color);
                });
                ui.horizontal(|ui| {
                    ui.label("Intensity");
                    ui.add(
                        egui::DragValue::new(&mut self.sun_intensity)
                            .speed(0.01)
                            .range(0.0..=10.0),
                    );
                });
            });

        ui.separator();

        // Fog section
        egui::CollapsingHeader::new("Fog")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Enabled");
                    ui.checkbox(&mut self.fog_enabled, "");
                });
                ui.horizontal(|ui| {
                    ui.label("Density");
                    ui.add(egui::Slider::new(&mut self.fog_density, 0.0..=0.1).logarithmic(true));
                });
                ui.horizontal(|ui| {
                    ui.label("Color");
                    ui.color_edit_button_rgb(&mut self.fog_color);
                });
            });

        ui.separator();

        // Ambient section
        egui::CollapsingHeader::new("Ambient")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Color");
                    ui.color_edit_button_rgb(&mut self.ambient_color);
                });
                ui.horizontal(|ui| {
                    ui.label("Intensity");
                    ui.add(
                        egui::DragValue::new(&mut self.ambient_intensity)
                            .speed(0.01)
                            .range(0.0..=2.0),
                    );
                });
            });
    }
}
