use crate::tray_icon::{render_tray_icon, TrayIconData};
use crate::types::UsageData;
use chrono::Utc;
use tauri::{
    image::Image,
    menu::{Menu, MenuEvent, MenuItemBuilder, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Runtime,
};
#[cfg(not(target_os = "macos"))]
use tauri::Manager;
#[cfg(not(target_os = "macos"))]
use tauri_plugin_positioner::{on_tray_event, Position, WindowExt};

/// Window durations used to compute elapsed fractions.
const FIVE_HOUR_SECS: f64 = 5.0 * 3600.0;
const SEVEN_DAY_SECS: f64 = 7.0 * 24.0 * 3600.0;

/// Format a pacing description for a usage period.
///
/// Returns a string like:
/// - `"5h: 42% used, 35% elapsed (ahead by 7%)"` — consumption > elapsed
/// - `"5h: 18% used, 22% elapsed (under by 4%)"` — consumption < elapsed
/// - `"5h: 50% used, 50% elapsed (on pace)"`     — within 1%
/// - `"5h: 42% used"`                             — no elapsed data available
fn format_pacing_line(
    label: &str,
    utilization: f64,
    elapsed: Option<f64>,
) -> String {
    let consumption_pct = (utilization).round() as i64;

    match elapsed {
        Some(elapsed_frac) => {
            let elapsed_pct = (elapsed_frac * 100.0).round() as i64;
            let diff = consumption_pct - elapsed_pct;

            let pacing = if diff.abs() <= 1 {
                "on pace".to_string()
            } else if diff > 0 {
                format!("ahead by {}%", diff)
            } else {
                format!("under by {}%", -diff)
            };

            format!("{label}: {consumption_pct}% used, {elapsed_pct}% elapsed ({pacing})")
        }
        None => {
            format!("{label}: {consumption_pct}% used")
        }
    }
}

pub fn update_tray_tooltip<R: Runtime>(app: &tauri::AppHandle<R>, usage: Option<&UsageData>) {
    if let Some(tray) = app.tray_by_id("main") {
        let tooltip = match usage {
            Some(data) => {
                let mut lines = Vec::new();

                if let Some(ref period) = data.five_hour {
                    let elapsed = period
                        .resets_at
                        .as_deref()
                        .and_then(|r| compute_elapsed(r, FIVE_HOUR_SECS));
                    lines.push(format_pacing_line("5h", period.utilization, elapsed));
                }

                if let Some(ref period) = data.seven_day {
                    let elapsed = period
                        .resets_at
                        .as_deref()
                        .and_then(|r| compute_elapsed(r, SEVEN_DAY_SECS));
                    lines.push(format_pacing_line("7d", period.utilization, elapsed));
                }

                if let Some(ref period) = data.seven_day_sonnet {
                    lines.push(format!("Sonnet: {:.0}%", period.utilization));
                }

                if let Some(ref period) = data.seven_day_opus {
                    lines.push(format!("Opus: {:.0}%", period.utilization));
                }

                if lines.is_empty() {
                    "Claude Monitor\nUsage data unavailable".to_string()
                } else {
                    format!("Claude Monitor\n{}", lines.join("\n"))
                }
            }
            None => "Claude Monitor".to_string(),
        };
        let _ = tray.set_tooltip(Some(&tooltip));
    }
}

/// Compute the elapsed fraction for a usage window.
///
/// Given a `resets_at` ISO timestamp and the total window duration in seconds,
/// computes what fraction of the window has elapsed: `1.0 - (time_remaining / window_duration)`.
fn compute_elapsed(resets_at: &str, window_secs: f64) -> Option<f64> {
    let reset_time = chrono::DateTime::parse_from_rfc3339(resets_at)
        .ok()?
        .with_timezone(&Utc);
    let now = Utc::now();
    let remaining_secs = (reset_time - now).num_milliseconds() as f64 / 1000.0;
    let elapsed: f64 = 1.0 - (remaining_secs / window_secs);
    Some(elapsed.clamp(0.0, 1.0))
}

/// Convert the app's `UsageData` into the renderer's `TrayIconData`.
///
/// - `utilization` (percentage 0–100) is mapped to 0.0–1.0
/// - Elapsed fractions are computed from `resets_at` timestamps
pub fn usage_to_tray_icon_data(usage: &UsageData) -> TrayIconData {
    TrayIconData {
        consumption_5h: usage.five_hour.as_ref().map(|p| p.utilization / 100.0),
        elapsed_5h: usage
            .five_hour
            .as_ref()
            .and_then(|p| p.resets_at.as_deref())
            .and_then(|r| compute_elapsed(r, FIVE_HOUR_SECS)),
        consumption_7d: usage.seven_day.as_ref().map(|p| p.utilization / 100.0),
        elapsed_7d: usage
            .seven_day
            .as_ref()
            .and_then(|p| p.resets_at.as_deref())
            .and_then(|r| compute_elapsed(r, SEVEN_DAY_SECS)),
    }
}

/// Update the tray icon image from fresh usage data.
pub fn update_tray_icon<R: Runtime>(app: &tauri::AppHandle<R>, usage: Option<&UsageData>) {
    if let Some(tray) = app.tray_by_id("main") {
        let icon_data = match usage {
            Some(data) => usage_to_tray_icon_data(data),
            None => TrayIconData {
                consumption_5h: None,
                elapsed_5h: None,
                consumption_7d: None,
                elapsed_7d: None,
            },
        };
        let rgba = render_tray_icon(&icon_data, 32);
        let image = Image::new_owned(rgba, 32, 32);
        let _ = tray.set_icon(Some(image));
        let _ = tray.set_icon_as_template(false);
    }
}

/// Set the initial fallback (gray) tray icon on startup.
pub fn set_initial_tray_icon<R: Runtime>(app: &tauri::AppHandle<R>) {
    update_tray_icon(app, None);
}

fn handle_menu_event<R: Runtime>(app: &tauri::AppHandle<R>, event: MenuEvent) {
    if event.id().as_ref() == "check_updates" {
        // Emit event to frontend to trigger update check
        let _ = app.emit("check-for-updates", ());
    }
}

pub fn create_tray<R: Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<()> {
    // Get app name and version
    let package_info = app.package_info();
    let app_label = format!("{} v{}", package_info.name, package_info.version);

    // Create menu items
    let app_info = MenuItemBuilder::with_id("app_info", &app_label)
        .enabled(false)
        .build(app)?;
    let check_updates = MenuItemBuilder::with_id("check_updates", "Check for Updates")
        .build(app)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_i = PredefinedMenuItem::quit(app, Some("Quit"))?;

    let menu = Menu::with_items(app, &[&app_info, &check_updates, &separator, &quit_i])?;

    let icon = app
        .default_window_icon()
        .ok_or_else(|| tauri::Error::AssetNotFound("default window icon".into()))?
        .clone();

    let _tray = TrayIconBuilder::with_id("main")
        .icon(icon)
        .icon_as_template(true)
        .tooltip("Claude Monitor")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(handle_menu_event)
        .on_tray_icon_event(|tray, event| {
            let app = tray.app_handle();

            #[cfg(target_os = "macos")]
            {
                use tauri_plugin_nspopover::AppExt;
                // Use NSPopover on macOS for proper fullscreen support
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    if app.is_popover_shown() {
                        let _ = app.hide_popover();
                    } else {
                        let _ = app.show_popover();
                    }
                }
            }

            #[cfg(not(target_os = "macos"))]
            {
                // Track tray position for positioner plugin on other platforms
                on_tray_event(app, &event);

                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    if let Some(window) = app.get_webview_window("main") {
                        if window.is_visible().unwrap_or(false) {
                            let _ = window.hide();
                        } else {
                            let _ = window.move_window(Position::TrayCenter);
                            let _ = window.set_always_on_top(true);
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                }
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::UsagePeriod;

    // ---- format_pacing_line ----

    #[test]
    fn ahead_by_shows_when_consumption_exceeds_elapsed() {
        let result = format_pacing_line("5h", 42.0, Some(0.35));
        assert_eq!(result, "5h: 42% used, 35% elapsed (ahead by 7%)");
    }

    #[test]
    fn under_by_shows_when_elapsed_exceeds_consumption() {
        let result = format_pacing_line("7d", 18.0, Some(0.22));
        assert_eq!(result, "7d: 18% used, 22% elapsed (under by 4%)");
    }

    #[test]
    fn on_pace_when_within_one_percent() {
        // Exactly equal
        let result = format_pacing_line("5h", 50.0, Some(0.50));
        assert_eq!(result, "5h: 50% used, 50% elapsed (on pace)");

        // 1% difference
        let result = format_pacing_line("5h", 51.0, Some(0.50));
        assert_eq!(result, "5h: 51% used, 50% elapsed (on pace)");

        // -1% difference
        let result = format_pacing_line("7d", 49.0, Some(0.50));
        assert_eq!(result, "7d: 49% used, 50% elapsed (on pace)");
    }

    #[test]
    fn no_elapsed_shows_used_only() {
        let result = format_pacing_line("5h", 42.0, None);
        assert_eq!(result, "5h: 42% used");
    }

    #[test]
    fn rounds_to_integer_percentages() {
        let result = format_pacing_line("5h", 42.6, Some(0.353));
        // 42.6 rounds to 43, 0.353*100=35.3 rounds to 35
        assert_eq!(result, "5h: 43% used, 35% elapsed (ahead by 8%)");
    }

    #[test]
    fn zero_values() {
        let result = format_pacing_line("5h", 0.0, Some(0.0));
        assert_eq!(result, "5h: 0% used, 0% elapsed (on pace)");
    }

    #[test]
    fn full_values() {
        let result = format_pacing_line("5h", 100.0, Some(1.0));
        assert_eq!(result, "5h: 100% used, 100% elapsed (on pace)");
    }

    // ---- compute_elapsed ----

    #[test]
    fn compute_elapsed_future_reset() {
        // Reset is 2.5 hours from now in a 5-hour window → 50% elapsed
        let reset_time = Utc::now() + chrono::Duration::hours(2) + chrono::Duration::minutes(30);
        let resets_at = reset_time.to_rfc3339();
        let elapsed = compute_elapsed(&resets_at, FIVE_HOUR_SECS).unwrap();
        assert!((elapsed - 0.5).abs() < 0.02, "Expected ~0.5, got {elapsed}");
    }

    #[test]
    fn compute_elapsed_past_reset() {
        // Reset already passed → should clamp to 1.0
        let reset_time = Utc::now() - chrono::Duration::hours(1);
        let resets_at = reset_time.to_rfc3339();
        let elapsed = compute_elapsed(&resets_at, FIVE_HOUR_SECS).unwrap();
        assert_eq!(elapsed, 1.0);
    }

    #[test]
    fn compute_elapsed_far_future() {
        // Reset is far in the future → should clamp to 0.0
        let reset_time = Utc::now() + chrono::Duration::hours(100);
        let resets_at = reset_time.to_rfc3339();
        let elapsed = compute_elapsed(&resets_at, FIVE_HOUR_SECS).unwrap();
        assert_eq!(elapsed, 0.0);
    }

    #[test]
    fn compute_elapsed_invalid_timestamp() {
        assert!(compute_elapsed("not-a-timestamp", FIVE_HOUR_SECS).is_none());
    }

    // ---- usage_to_tray_icon_data ----

    #[test]
    fn usage_to_icon_data_maps_utilization() {
        let usage = UsageData {
            five_hour: Some(UsagePeriod {
                utilization: 45.0,
                resets_at: None,
            }),
            seven_day: Some(UsagePeriod {
                utilization: 20.0,
                resets_at: None,
            }),
            seven_day_sonnet: None,
            seven_day_opus: None,
        };
        let data = usage_to_tray_icon_data(&usage);
        assert!((data.consumption_5h.unwrap() - 0.45).abs() < 1e-10);
        assert!((data.consumption_7d.unwrap() - 0.20).abs() < 1e-10);
        assert!(data.elapsed_5h.is_none()); // no resets_at
        assert!(data.elapsed_7d.is_none());
    }

    #[test]
    fn usage_to_icon_data_none_periods() {
        let usage = UsageData {
            five_hour: None,
            seven_day: None,
            seven_day_sonnet: None,
            seven_day_opus: None,
        };
        let data = usage_to_tray_icon_data(&usage);
        assert!(data.consumption_5h.is_none());
        assert!(data.consumption_7d.is_none());
        assert!(data.elapsed_5h.is_none());
        assert!(data.elapsed_7d.is_none());
    }
}
