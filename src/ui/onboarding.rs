//! First-run onboarding wizard
//!
//! Guides new users through initial setup.

use eframe::egui;
use tracing::{debug, info};

use super::app::DevCamApp;

/// Total number of onboarding steps
const TOTAL_STEPS: usize = 4;

/// Show the onboarding wizard
pub fn show_onboarding(ctx: &egui::Context, app: &mut DevCamApp) {
    // Dark background overlay
    egui::CentralPanel::default()
        .frame(egui::Frame::central_panel(&ctx.style()).fill(egui::Color32::from_rgb(25, 25, 30)))
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);

                // Logo/Title area
                ui.heading(egui::RichText::new("DevCam").size(32.0).strong());
                ui.label(egui::RichText::new("Developer Body Camera").size(14.0).weak());

                ui.add_space(30.0);

                // Content card
                egui::Frame::group(ui.style())
                    .inner_margin(egui::Margin::same(20.0))
                    .rounding(egui::Rounding::same(8.0))
                    .show(ui, |ui| {
                        ui.set_min_width(450.0);
                        ui.set_max_width(500.0);

                        match app.onboarding_step {
                            0 => show_welcome_step(ui),
                            1 => show_permissions_step(ui, app),
                            2 => show_shortcuts_step(ui),
                            3 => show_ready_step(ui, app),
                            _ => {}
                        }
                    });

                ui.add_space(25.0);

                // Navigation buttons
                ui.horizontal(|ui| {
                    ui.add_space(50.0);

                    if app.onboarding_step > 0 {
                        if ui.button("← Back").clicked() {
                            app.onboarding_step -= 1;
                        }
                    }

                    ui.add_space(20.0);

                    if app.onboarding_step < TOTAL_STEPS - 1 {
                        if ui.button("Next →").clicked() {
                            app.onboarding_step += 1;
                        }
                    } else {
                        let button = egui::Button::new(
                            egui::RichText::new("Get Started").strong()
                        ).fill(egui::Color32::from_rgb(66, 133, 244));

                        if ui.add(button).clicked() {
                            finish_onboarding(app);
                        }
                    }
                });

                // Progress indicator
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    ui.add_space(200.0);
                    for i in 0..TOTAL_STEPS {
                        let (color, size) = if i == app.onboarding_step {
                            (egui::Color32::from_rgb(66, 133, 244), 10.0)
                        } else if i < app.onboarding_step {
                            (egui::Color32::from_rgb(100, 181, 246), 8.0)
                        } else {
                            (egui::Color32::from_rgb(100, 100, 100), 8.0)
                        };

                        ui.add_space(5.0);
                        ui.colored_label(color, egui::RichText::new("●").size(size));
                    }
                });

                ui.add_space(15.0);

                // Skip option
                if app.onboarding_step < TOTAL_STEPS - 1 {
                    if ui.small_button("Skip setup").clicked() {
                        finish_onboarding(app);
                    }
                }
            });
        });
}

/// Complete onboarding and save settings
fn finish_onboarding(app: &mut DevCamApp) {
    info!("Onboarding complete");

    // Mark onboarding as complete in settings
    app.settings_mut().complete_onboarding();

    // Save settings
    if let Err(e) = app.settings().save() {
        debug!("Failed to save settings after onboarding: {}", e);
    }

    app.finish_onboarding();
}

/// Step 0: Welcome
fn show_welcome_step(ui: &mut egui::Ui) {
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new("Welcome!").size(20.0).strong());
        ui.add_space(15.0);
    });

    ui.label("DevCam is a developer body camera that continuously records your screen.");
    ui.add_space(15.0);

    ui.label(egui::RichText::new("Key features:").strong());
    ui.add_space(8.0);

    let features = [
        ("🎬", "Continuous 60fps recording with minimal CPU usage"),
        ("⏱", "Rolling 15-minute buffer - never lose important moments"),
        ("⌨", "Quick save with keyboard shortcuts"),
        ("📌", "Runs quietly in your system tray"),
    ];

    for (icon, text) in features {
        ui.horizontal(|ui| {
            ui.label(icon);
            ui.label(text);
        });
        ui.add_space(4.0);
    }
}

/// Step 1: Permissions and Save Location
fn show_permissions_step(ui: &mut egui::Ui, app: &mut DevCamApp) {
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new("Setup").size(20.0).strong());
        ui.add_space(15.0);
    });

    // Platform-specific permission info
    ui.group(|ui| {
        ui.label(egui::RichText::new("Screen Recording Permission").strong());
        ui.add_space(5.0);

        #[cfg(target_os = "linux")]
        {
            ui.label("On Linux, DevCam uses X11 for screen capture.");
            ui.add_space(3.0);
            ui.label(
                egui::RichText::new("Note: Wayland support is limited. For best results, use X11.")
                    .small()
                    .weak()
            );
        }

        #[cfg(target_os = "windows")]
        {
            ui.label("Windows grants screen recording access automatically.");
            ui.add_space(3.0);
            ui.label(
                egui::RichText::new("If you see a privacy prompt, please allow DevCam to record.")
                    .small()
                    .weak()
            );
        }

        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            ui.label("Screen recording permission may be required on your platform.");
        }
    });

    ui.add_space(15.0);

    // Clips directory selection
    ui.group(|ui| {
        ui.label(egui::RichText::new("Save Location").strong());
        ui.add_space(5.0);

        ui.label("Where should clips be saved?");
        ui.add_space(5.0);

        let settings = app.settings_mut();
        let mut path_str = settings.clips_directory.to_string_lossy().to_string();

        ui.horizontal(|ui| {
            let response = ui.add(
                egui::TextEdit::singleline(&mut path_str)
                    .desired_width(300.0)
                    .hint_text("Clips directory...")
            );

            if response.changed() {
                settings.clips_directory = std::path::PathBuf::from(&path_str);
            }

            if ui.button("Browse...").clicked() {
                // Note: In production, use rfd or native-dialog crate
                debug!("Browse button clicked");
            }
        });

        ui.add_space(3.0);
        ui.label(
            egui::RichText::new("Clips will be saved as MP4 files in this directory.")
                .small()
                .weak()
        );
    });
}

/// Step 2: Keyboard shortcuts
fn show_shortcuts_step(ui: &mut egui::Ui) {
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new("Keyboard Shortcuts").size(20.0).strong());
        ui.add_space(15.0);
    });

    ui.label("Save clips instantly with these global shortcuts:");
    ui.add_space(15.0);

    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            egui::Grid::new("shortcuts_grid")
                .num_columns(2)
                .spacing([40.0, 12.0])
                .show(ui, |ui| {
                    // Shortcut styling
                    let shortcut_style = |text: &str| {
                        egui::RichText::new(text)
                            .strong()
                            .background_color(egui::Color32::from_rgb(60, 60, 70))
                    };

                    ui.label(shortcut_style("Ctrl + Alt + 5"));
                    ui.label("Save last 5 minutes");
                    ui.end_row();

                    ui.label(shortcut_style("Ctrl + Alt + 6"));
                    ui.label("Save last 10 minutes");
                    ui.end_row();

                    ui.label(shortcut_style("Ctrl + Alt + 7"));
                    ui.label("Save last 15 minutes");
                    ui.end_row();
                });
        });

    ui.add_space(15.0);

    ui.horizontal(|ui| {
        ui.label("💡");
        ui.label(
            egui::RichText::new("Tip: You can also save clips from the system tray menu.")
                .small()
                .weak()
        );
    });
}

/// Step 3: Ready to go
fn show_ready_step(ui: &mut egui::Ui, app: &mut DevCamApp) {
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new("You're All Set!").size(20.0).strong());
        ui.add_space(15.0);

        ui.label("🎉");
        ui.add_space(10.0);
    });

    ui.label("DevCam is ready to start recording.");
    ui.add_space(15.0);

    // Final options
    ui.group(|ui| {
        ui.label(egui::RichText::new("Startup Options").strong());
        ui.add_space(8.0);

        let settings = app.settings_mut();

        ui.checkbox(
            &mut settings.start_recording_on_launch,
            "Start recording automatically"
        );

        ui.checkbox(
            &mut settings.launch_at_login,
            "Launch DevCam at login"
        );

        ui.checkbox(
            &mut settings.notifications_enabled,
            "Show notifications when clips are saved"
        );
    });

    ui.add_space(15.0);

    ui.horizontal(|ui| {
        ui.label("📌");
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("Look for the camera icon in your system tray.")
                    .small()
            );
            ui.label(
                egui::RichText::new("Recording continues in the background - press the shortcut when you need a clip!")
                    .small()
                    .weak()
            );
        });
    });
}
