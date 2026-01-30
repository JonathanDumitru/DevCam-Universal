//! Preferences window
//!
//! Tabbed preferences interface using egui.

use eframe::egui;
use std::path::PathBuf;
use tracing::{debug, info};

use super::app::{DevCamApp, PreferencesTab};
use super::clips_browser;
use crate::core::health_stats::RecordingState;
use crate::core::settings::Quality;
use crate::platform::autostart;

/// Show the preferences window
pub fn show_preferences(ctx: &egui::Context, app: &mut DevCamApp) {
    let mut is_open = true;

    egui::Window::new("DevCam Preferences")
        .open(&mut is_open)
        .collapsible(false)
        .resizable(true)
        .default_size([550.0, 450.0])
        .show(ctx, |ui| {
            // Tab bar with styled buttons
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.preferences_tab, PreferencesTab::General, "⚙ General");
                ui.selectable_value(&mut app.preferences_tab, PreferencesTab::Recording, "🔴 Recording");
                ui.selectable_value(&mut app.preferences_tab, PreferencesTab::Clips, "📁 Clips");
                ui.selectable_value(&mut app.preferences_tab, PreferencesTab::Health, "💚 Health");
            });

            ui.separator();

            // Scrollable tab content
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    match app.preferences_tab {
                        PreferencesTab::General => show_general_tab(ui, app),
                        PreferencesTab::Recording => show_recording_tab(ui, app),
                        PreferencesTab::Clips => show_clips_tab(ui, app),
                        PreferencesTab::Health => show_health_tab(ui, app),
                    }
                });

            ui.separator();

            // Status message (if any)
            if let Some(msg) = app.get_status_message() {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(msg).color(egui::Color32::from_rgb(100, 149, 237)));
                });
                ui.separator();
            }

            // Bottom buttons
            ui.horizontal(|ui| {
                if ui.button("Save Settings").clicked() {
                    match app.settings().save() {
                        Ok(()) => {
                            info!("Settings saved");
                            app.set_status_message("Settings saved successfully");
                        }
                        Err(e) => {
                            debug!("Failed to save settings: {}", e);
                            app.set_status_message(format!("Failed to save: {}", e));
                        }
                    }
                }

                if ui.button("Reset to Defaults").clicked() {
                    *app.settings_mut() = crate::core::settings::Settings::default();
                    app.set_status_message("Settings reset to defaults");
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        app.close_preferences();
                    }
                });
            });
        });

    // Handle window close button
    if !is_open {
        app.close_preferences();
    }
}

/// General settings tab
fn show_general_tab(ui: &mut egui::Ui, app: &mut DevCamApp) {
    ui.heading("General Settings");
    ui.add_space(10.0);

    // Clips directory section
    ui.group(|ui| {
        ui.label(egui::RichText::new("Save Location").strong());
        ui.add_space(5.0);

        ui.horizontal(|ui| {
            ui.label("Clips directory:");
        });

        let settings = app.settings_mut();
        let mut path_str = settings.clips_directory.to_string_lossy().to_string();

        ui.horizontal(|ui| {
            let response = ui.add(
                egui::TextEdit::singleline(&mut path_str)
                    .desired_width(350.0)
                    .hint_text("Path to save clips...")
            );

            if response.changed() {
                settings.clips_directory = PathBuf::from(&path_str);
            }

            if ui.button("Browse...").clicked() {
                // Note: egui doesn't have a native file dialog
                // In a full implementation, you'd use rfd or native-dialog crate
                debug!("Browse button clicked - would open file dialog");
            }

            if ui.button("Open").clicked() {
                if let Err(e) = clips_browser::open_clips_directory(&settings.clips_directory) {
                    debug!("Failed to open clips directory: {}", e);
                }
            }
        });
    });

    ui.add_space(15.0);

    // Startup section
    ui.group(|ui| {
        ui.label(egui::RichText::new("Startup").strong());
        ui.add_space(5.0);

        let settings = app.settings_mut();

        let mut launch_at_login = settings.launch_at_login;
        if ui.checkbox(&mut launch_at_login, "Launch DevCam at login").changed() {
            settings.launch_at_login = launch_at_login;

            // Actually enable/disable autostart
            let result = if launch_at_login {
                autostart::enable()
            } else {
                autostart::disable()
            };

            if let Err(e) = result {
                debug!("Failed to update autostart: {}", e);
            } else {
                info!("Autostart {}", if launch_at_login { "enabled" } else { "disabled" });
            }
        }

        ui.add_space(5.0);

        ui.checkbox(
            &mut settings.start_recording_on_launch,
            "Start recording automatically on launch"
        );
    });

    ui.add_space(15.0);

    // Notifications section
    ui.group(|ui| {
        ui.label(egui::RichText::new("Notifications").strong());
        ui.add_space(5.0);

        let settings = app.settings_mut();

        ui.checkbox(
            &mut settings.notifications_enabled,
            "Show notification when clip is saved"
        );
    });

    ui.add_space(15.0);

    // Power management section
    ui.group(|ui| {
        ui.label(egui::RichText::new("Power Management").strong());
        ui.add_space(5.0);

        let settings = app.settings_mut();

        ui.checkbox(
            &mut settings.pause_on_low_battery,
            "Pause recording when battery is below 20%"
        );

        ui.add_space(5.0);

        ui.label(
            egui::RichText::new("When enabled, recording will automatically pause to conserve battery.")
                .small()
                .weak()
        );
    });
}

/// Recording settings tab
fn show_recording_tab(ui: &mut egui::Ui, app: &mut DevCamApp) {
    ui.heading("Recording Settings");
    ui.add_space(10.0);

    // Quality section
    ui.group(|ui| {
        ui.label(egui::RichText::new("Quality Preset").strong());
        ui.add_space(5.0);

        let settings = app.settings_mut();

        egui::ComboBox::from_id_source("quality_preset")
            .selected_text(quality_label(settings.quality))
            .width(300.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut settings.quality,
                    Quality::Low,
                    quality_label(Quality::Low)
                );
                ui.selectable_value(
                    &mut settings.quality,
                    Quality::Medium,
                    quality_label(Quality::Medium)
                );
                ui.selectable_value(
                    &mut settings.quality,
                    Quality::High,
                    quality_label(Quality::High)
                );
                ui.selectable_value(
                    &mut settings.quality,
                    Quality::Ultra,
                    quality_label(Quality::Ultra)
                );
            });

        ui.add_space(5.0);

        // Show quality details
        let (resolution, bitrate) = quality_details(settings.quality);
        ui.label(
            egui::RichText::new(format!("Resolution: {} | Bitrate: {}", resolution, bitrate))
                .small()
                .weak()
        );
    });

    ui.add_space(15.0);

    // Display section
    ui.group(|ui| {
        ui.label(egui::RichText::new("Display").strong());
        ui.add_space(5.0);

        let displays = app.available_displays.clone();
        let settings = app.settings_mut();

        let current_display = displays
            .iter()
            .find(|d| d.index == settings.display_index)
            .map(|d| d.label())
            .unwrap_or_else(|| format!("Display {}", settings.display_index));

        egui::ComboBox::from_id_source("display_select")
            .selected_text(current_display)
            .width(300.0)
            .show_ui(ui, |ui| {
                for display in &displays {
                    ui.selectable_value(
                        &mut settings.display_index,
                        display.index,
                        display.label()
                    );
                }
            });

        ui.add_space(5.0);
        ui.label(
            egui::RichText::new("Select which display to record. Changes take effect on next recording start.")
                .small()
                .weak()
        );
    });

    ui.add_space(15.0);

    // Buffer section
    ui.group(|ui| {
        ui.label(egui::RichText::new("Buffer Settings").strong());
        ui.add_space(5.0);

        let settings = app.settings_mut();

        ui.horizontal(|ui| {
            ui.label("Buffer duration:");

            let mut max_segments = settings.max_segments as i32;
            let slider = egui::Slider::new(&mut max_segments, 5..=30)
                .suffix(" minutes")
                .clamp_to_range(true);

            if ui.add(slider).changed() {
                settings.max_segments = max_segments as usize;
            }
        });

        ui.add_space(5.0);

        // Calculate approximate disk usage
        let approx_size_mb = settings.max_segments as u32 * settings.quality.bitrate_kbps() / 8 / 1000 * 60;
        ui.label(
            egui::RichText::new(format!(
                "Approximate buffer size: ~{} MB (at current quality)",
                approx_size_mb
            ))
            .small()
            .weak()
        );

        ui.add_space(10.0);

        ui.horizontal(|ui| {
            ui.label("Segment duration:");

            let mut segment_secs = settings.segment_duration_secs as i32;
            let slider = egui::Slider::new(&mut segment_secs, 30..=120)
                .suffix(" seconds")
                .clamp_to_range(true);

            if ui.add(slider).changed() {
                settings.segment_duration_secs = segment_secs as u64;
            }
        });

        ui.add_space(5.0);
        ui.label(
            egui::RichText::new("Shorter segments allow more precise clip saves but create more files.")
                .small()
                .weak()
        );
    });
}

/// Clips browser tab
fn show_clips_tab(ui: &mut egui::Ui, app: &mut DevCamApp) {
    ui.heading("Saved Clips");
    ui.add_space(10.0);

    let clips_dir = app.settings().clips_directory.clone();

    // Auto-refresh if needed
    if app.clips_browser.needs_refresh() {
        app.clips_browser.refresh(&clips_dir);
    }

    // Toolbar
    ui.horizontal(|ui| {
        if ui.button("🔄 Refresh").clicked() {
            app.clips_browser.refresh(&clips_dir);
        }

        if ui.button("📂 Open Folder").clicked() {
            if let Err(e) = clips_browser::open_clips_directory(&clips_dir) {
                debug!("Failed to open clips directory: {}", e);
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Show summary stats
            let count = app.clips_browser.clip_count();
            let total_size = clips_browser::format_size(app.clips_browser.total_size());
            ui.label(
                egui::RichText::new(format!("{} clips | {}", count, total_size))
                    .small()
                    .weak()
            );
        });
    });

    ui.separator();

    // Delete confirmation modal
    if let Some(pending_path) = app.clips_browser.pending_delete.clone() {
        let file_name = pending_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "this clip".to_string());

        egui::Window::new("Confirm Delete")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ui.ctx(), |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(10.0);
                    ui.label(format!("Delete \"{}\"?", file_name));
                    ui.add_space(5.0);
                    ui.label(
                        egui::RichText::new("This action cannot be undone.")
                            .small()
                            .weak()
                    );
                    ui.add_space(15.0);

                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            app.clips_browser.cancel_delete();
                        }

                        ui.add_space(20.0);

                        if ui.button(egui::RichText::new("Delete").color(egui::Color32::RED)).clicked() {
                            if let Err(e) = app.clips_browser.confirm_delete() {
                                debug!("Failed to delete clip: {}", e);
                                app.set_status_message(format!("Failed to delete: {}", e));
                            } else {
                                app.set_status_message("Clip deleted");
                            }
                        }
                    });

                    ui.add_space(10.0);
                });
            });
    }

    // List clips
    let clips = app.clips_browser.clips.clone();

    if clips.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(50.0);
            ui.label(egui::RichText::new("No clips saved yet").size(16.0).weak());
            ui.add_space(10.0);
            ui.label("Press Ctrl+Alt+5/6/7 to save clips");
        });
    } else {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for clip in clips {
                    let is_selected = app.clips_browser.selected_clip.as_ref() == Some(&clip.path);

                    let frame = egui::Frame::group(ui.style())
                        .fill(if is_selected {
                            egui::Color32::from_rgb(40, 60, 80)
                        } else {
                            ui.style().visuals.widgets.noninteractive.bg_fill
                        });

                    frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            // Clip icon
                            ui.label("🎬");

                            ui.vertical(|ui| {
                                // Clip name (clickable to select)
                                let name_response = ui.add(
                                    egui::Label::new(egui::RichText::new(&clip.name).strong())
                                        .sense(egui::Sense::click())
                                );
                                if name_response.clicked() {
                                    app.clips_browser.selected_clip = Some(clip.path.clone());
                                }

                                ui.horizontal(|ui| {
                                    // Duration (if available)
                                    let duration_str = clip.duration_secs
                                        .map(clips_browser::format_duration)
                                        .unwrap_or_else(|| "—:——".to_string());

                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} | {} | {}",
                                            duration_str,
                                            clips_browser::format_size(clip.size_bytes),
                                            clip.created.format("%Y-%m-%d %H:%M")
                                        ))
                                        .small()
                                        .weak()
                                    );
                                });
                            });

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                // Delete button (with confirmation)
                                if ui.button("🗑").on_hover_text("Delete clip").clicked() {
                                    app.clips_browser.request_delete(clip.path.clone());
                                }

                                // Play button
                                if ui.button("▶").on_hover_text("Play in default player").clicked() {
                                    if let Err(e) = clips_browser::open_clip(&clip) {
                                        debug!("Failed to open clip: {}", e);
                                        app.set_status_message(format!("Failed to open: {}", e));
                                    }
                                }
                            });
                        });
                    });

                    ui.add_space(5.0);
                }
            });
    }
}

/// Health statistics tab
fn show_health_tab(ui: &mut egui::Ui, app: &mut DevCamApp) {
    ui.heading("Health Statistics");
    ui.add_space(10.0);

    // Try to get live stats
    if let Some(health_stats) = app.health_stats() {
        // Use try_read to avoid blocking the UI
        if let Ok(stats) = health_stats.try_read() {
            show_live_stats(ui, &stats);
        } else {
            ui.label("Loading stats...");
        }
    } else {
        // Show placeholder stats when not connected to recording manager
        show_placeholder_stats(ui);
    }
}

/// Show live statistics from HealthStats
fn show_live_stats(ui: &mut egui::Ui, stats: &crate::core::health_stats::HealthStats) {
    // Status section
    ui.group(|ui| {
        ui.label(egui::RichText::new("Recording Status").strong());
        ui.add_space(5.0);

        ui.horizontal(|ui| {
            ui.label("Status:");
            let (state_text, state_color) = match stats.state() {
                RecordingState::Recording => ("● Recording", egui::Color32::GREEN),
                RecordingState::Paused => ("● Paused", egui::Color32::YELLOW),
                RecordingState::Stopped => ("○ Stopped", egui::Color32::GRAY),
                RecordingState::Recovering => ("● Recovering", egui::Color32::from_rgb(255, 165, 0)),
                RecordingState::Degraded => ("● Degraded", egui::Color32::from_rgb(255, 165, 0)),
            };
            ui.colored_label(state_color, state_text);
        });

        ui.horizontal(|ui| {
            ui.label("Uptime:");
            ui.label(stats.uptime_string());
        });
    });

    ui.add_space(10.0);

    // Frame statistics
    ui.group(|ui| {
        ui.label(egui::RichText::new("Frame Statistics").strong());
        ui.add_space(5.0);

        ui.horizontal(|ui| {
            ui.label("Frames captured:");
            ui.label(format!("{}", stats.frames_captured()));
        });

        ui.horizontal(|ui| {
            ui.label("Frames dropped:");
            let drop_rate = if stats.frames_captured() > 0 {
                (stats.frames_dropped() as f64 / stats.frames_captured() as f64) * 100.0
            } else {
                0.0
            };
            let color = if drop_rate > 5.0 {
                egui::Color32::RED
            } else if drop_rate > 1.0 {
                egui::Color32::YELLOW
            } else {
                egui::Color32::GREEN
            };
            ui.colored_label(color, format!("{} ({:.2}%)", stats.frames_dropped(), drop_rate));
        });

        ui.horizontal(|ui| {
            ui.label("Average FPS:");
            ui.label(format!("{:.1}", stats.average_fps()));
        });
    });

    ui.add_space(10.0);

    // Storage statistics
    ui.group(|ui| {
        ui.label(egui::RichText::new("Storage").strong());
        ui.add_space(5.0);

        ui.horizontal(|ui| {
            ui.label("Segments written:");
            ui.label(format!("{}", stats.segments_written()));
        });

        ui.horizontal(|ui| {
            ui.label("Data written:");
            ui.label(stats.bytes_written_string());
        });

        ui.horizontal(|ui| {
            ui.label("Disk space available:");
            ui.label(stats.disk_space_string());
        });
    });

    ui.add_space(10.0);

    // Error statistics
    ui.group(|ui| {
        ui.label(egui::RichText::new("Errors & Recovery").strong());
        ui.add_space(5.0);

        ui.horizontal(|ui| {
            ui.label("Recovery attempts:");
            let recoveries = stats.recovery_attempts();
            let color = if recoveries > 5 {
                egui::Color32::RED
            } else if recoveries > 0 {
                egui::Color32::YELLOW
            } else {
                egui::Color32::GREEN
            };
            ui.colored_label(color, format!("{}", recoveries));
        });

        ui.horizontal(|ui| {
            ui.label("Total errors:");
            let errors = stats.error_count();
            let color = if errors > 10 {
                egui::Color32::RED
            } else if errors > 0 {
                egui::Color32::YELLOW
            } else {
                egui::Color32::GREEN
            };
            ui.colored_label(color, format!("{}", errors));
        });

        // Show recent errors if any
        let recent_errors = stats.recent_errors(3);
        if !recent_errors.is_empty() {
            ui.add_space(5.0);
            ui.label(egui::RichText::new("Recent errors:").small());
            for error in recent_errors {
                ui.label(
                    egui::RichText::new(format!("  • {}", error.message))
                        .small()
                        .color(egui::Color32::from_rgb(255, 100, 100))
                );
            }
        }
    });
}

/// Show placeholder stats when no live data available
fn show_placeholder_stats(ui: &mut egui::Ui) {
    ui.group(|ui| {
        ui.label(egui::RichText::new("Recording Status").strong());
        ui.add_space(5.0);

        ui.horizontal(|ui| {
            ui.label("Status:");
            ui.colored_label(egui::Color32::GRAY, "○ Not connected");
        });

        ui.horizontal(|ui| {
            ui.label("Uptime:");
            ui.label("--:--:--");
        });
    });

    ui.add_space(10.0);

    ui.group(|ui| {
        ui.label(egui::RichText::new("Frame Statistics").strong());
        ui.add_space(5.0);

        ui.horizontal(|ui| {
            ui.label("Frames captured:");
            ui.label("--");
        });

        ui.horizontal(|ui| {
            ui.label("Frames dropped:");
            ui.label("--");
        });
    });

    ui.add_space(10.0);

    ui.label(
        egui::RichText::new("Connect to a recording session to see live statistics.")
            .weak()
            .italics()
    );
}

/// Get a human-readable label for quality preset
fn quality_label(quality: Quality) -> &'static str {
    match quality {
        Quality::Low => "Low - 1080p, 2 Mbps (smallest files)",
        Quality::Medium => "Medium - 1080p, 5 Mbps (balanced)",
        Quality::High => "High - Native, 10 Mbps (recommended)",
        Quality::Ultra => "Ultra - Native, 20 Mbps (best quality)",
    }
}

/// Get resolution and bitrate for a quality preset
fn quality_details(quality: Quality) -> (&'static str, &'static str) {
    match quality {
        Quality::Low => ("1920×1080 (scaled)", "2 Mbps"),
        Quality::Medium => ("1920×1080 (scaled)", "5 Mbps"),
        Quality::High => ("Native resolution", "10 Mbps"),
        Quality::Ultra => ("Native resolution", "20 Mbps"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quality_labels() {
        assert!(quality_label(Quality::Low).contains("Low"));
        assert!(quality_label(Quality::Medium).contains("Medium"));
        assert!(quality_label(Quality::High).contains("High"));
        assert!(quality_label(Quality::Ultra).contains("Ultra"));
    }

    #[test]
    fn test_quality_details() {
        let (res, bitrate) = quality_details(Quality::High);
        assert!(res.contains("Native"));
        assert!(bitrate.contains("10"));
    }
}
