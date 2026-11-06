/// Dynamic tray icon renderer.
///
/// Produces an RGBA pixel buffer showing two pill-shaped horizontal progress bars
/// (5-hour and 7-day usage) with a single amber color scheme.
///
/// Supports 32x32 and 16x16 sizes with proportionally scaled layouts.
///
/// # Layout (32x32)
/// ```text
///   T oooooo========================oooooo T   <- 1px margin + 30px bar + 1px margin
///     oooooo========================oooooo     <- 15px top bar (5h), pill-shaped
///                                              <- 2px transparent gap
///     oooooo========================oooooo     <- 15px bottom bar (7d), pill-shaped
///   T oooooo========================oooooo T   <- 1px margin + 30px bar + 1px margin
/// ```
///
/// "T" = transparent margin, "oo" = rounded pill caps, "=" = bar fill area.
///
/// # Color scheme
/// - Filled portion: Claude amber #D97706
/// - Unfilled portion: Dark amber #3D2A0F
/// - Elapsed marker: 2px wide cyan #00D4E5
/// - Fallback (no data): #808080 filled, #404040 unfilled

// ============================================================================
// Input Data
// ============================================================================

/// Usage data needed to render the tray icon.
/// All values are fractions in 0.0..=1.0.
#[derive(Debug, Clone, Copy)]
pub struct TrayIconData {
    /// 5-hour usage consumption (0.0 = none, 1.0 = fully consumed)
    pub consumption_5h: Option<f64>,
    /// Fraction of the 5-hour window that has elapsed
    pub elapsed_5h: Option<f64>,
    /// 7-day usage consumption (0.0 = none, 1.0 = fully consumed)
    pub consumption_7d: Option<f64>,
    /// Fraction of the 7-day window that has elapsed
    pub elapsed_7d: Option<f64>,
}

// ============================================================================
// Layout
// ============================================================================

/// Resolved layout dimensions for a given icon size.
struct Layout {
    bar_height: u32,
    bar_width: u32,
    /// Horizontal offset: bars start at this x coordinate
    bar_x_offset: u32,
    top_bar_y: u32,
    gap_y: u32,
    bottom_bar_y: u32,
    /// Pill radius for rounded bar ends (half bar_height, floored)
    radius: u32,
}

impl Layout {
    fn for_size(size: u32) -> Self {
        let (bar_height, gap, bar_width, bar_x_offset, bottom_padding) = match size {
            // 16×16: 7+1+7+1=16 vertically, 1+14+1=16 horizontally
            16 => (7, 1, 14, 1, 1),
            // 32×32: 15+2+15=32 vertically, 1+30+1=32 horizontally
            _ => (15, 2, 30, 1, 0),
        };
        let top_bar_y = 0;
        let gap_y = top_bar_y + bar_height;
        let bottom_bar_y = gap_y + gap;
        let radius = bar_height / 2;

        // Validate: layout must fit exactly
        debug_assert_eq!(
            bottom_bar_y + bar_height + bottom_padding,
            size,
            "Vertical layout does not fit in {size}px"
        );
        debug_assert_eq!(
            bar_x_offset + bar_width + bar_x_offset,
            size,
            "Horizontal layout does not fit in {size}px"
        );

        Self {
            bar_height,
            bar_width,
            bar_x_offset,
            top_bar_y,
            gap_y,
            bottom_bar_y,
            radius,
        }
    }
}

// ============================================================================
// Colors
// ============================================================================

/// RGBA color
type Color = [u8; 4];

/// Fully transparent pixel
const TRANSPARENT: Color = [0, 0, 0, 0];

/// Elapsed-time marker: bright cyan (complement of amber, colorblind-friendly)
const MARKER_COLOR: Color = [0x00, 0xD4, 0xE5, 0xFF];

/// Claude amber for filled bar portion
const FILL_COLOR: Color = [0xD9, 0x77, 0x06, 0xFF];

/// Dark amber for unfilled bar portion
const UNFILL_COLOR: Color = [0x3D, 0x2A, 0x0F, 0xFF];

/// Fallback gray for filled portion when data is unavailable
const GRAY_FILL: Color = [0x80, 0x80, 0x80, 0xFF];

/// Fallback gray for unfilled portion when data is unavailable
const GRAY_UNFILL: Color = [0x40, 0x40, 0x40, 0xFF];

// ============================================================================
// Pill Shape Geometry
// ============================================================================

/// Check whether a pixel (bar_x, bar_y) falls inside the pill (rounded rectangle) shape.
///
/// The pill is a rectangle of `bar_width x bar_height` with semicircular caps
/// of the given `radius` on left and right ends.
fn inside_pill(bar_x: u32, bar_y: u32, bar_width: u32, bar_height: u32, radius: u32) -> bool {
    // Use pixel centers (add 0.5) for smoother pill shape
    let px = bar_x as f64 + 0.5;
    let py = bar_y as f64 + 0.5;
    let cy = bar_height as f64 / 2.0;
    let r = radius as f64;

    // Left cap: circle centered at (radius, cy)
    if px < r {
        let dx = px - r;
        let dy = py - cy;
        return dx * dx + dy * dy <= r * r;
    }

    // Right cap: circle centered at (bar_width - radius, cy)
    let right_center_x = bar_width as f64 - r;
    if px > right_center_x {
        let dx = px - right_center_x;
        let dy = py - cy;
        return dx * dx + dy * dy <= r * r;
    }

    // Middle section: always inside
    true
}

// ============================================================================
// Pixel Buffer Rendering
// ============================================================================

/// Render a tray icon as an RGBA pixel buffer.
///
/// `size` should be 32 or 16. The layout scales proportionally:
/// - 32px: 1px margin, 30px wide × 15px tall bars, 7px pill radius
/// - 16px: 1px margin, 14px wide × 7px tall bars, 3px pill radius
///
/// Returns a `Vec<u8>` of length `size * size * 4` suitable for
/// `tauri::image::Image::new_owned(bytes, size, size)`.
pub fn render_tray_icon(data: &TrayIconData, size: u32) -> Vec<u8> {
    let layout = Layout::for_size(size);
    let mut buf = vec![0u8; (size * size * 4) as usize];

    for y in 0..size {
        for x in 0..size {
            let color = pixel_color(x, y, data, &layout);
            let offset = ((y * size + x) * 4) as usize;
            buf[offset..offset + 4].copy_from_slice(&color);
        }
    }

    buf
}

/// Determine the color of a single pixel.
fn pixel_color(x: u32, y: u32, data: &TrayIconData, layout: &Layout) -> Color {
    // Horizontal margins: transparent
    if x < layout.bar_x_offset || x >= layout.bar_x_offset + layout.bar_width {
        return TRANSPARENT;
    }

    // Gap between bars: transparent
    if y >= layout.gap_y && y < layout.bottom_bar_y {
        return TRANSPARENT;
    }

    // Which bar are we in?
    let (consumption, elapsed, bar_y_start) =
        if y >= layout.top_bar_y && y < layout.top_bar_y + layout.bar_height {
            // Top bar: 5-hour
            (data.consumption_5h, data.elapsed_5h, layout.top_bar_y)
        } else if y >= layout.bottom_bar_y && y < layout.bottom_bar_y + layout.bar_height {
            // Bottom bar: 7-day
            (data.consumption_7d, data.elapsed_7d, layout.bottom_bar_y)
        } else {
            return TRANSPARENT;
        };

    // x and y positions within the bar (0-based)
    let bar_x = x - layout.bar_x_offset;
    let bar_y = y - bar_y_start;

    // Check pill shape — pixels outside are transparent
    if !inside_pill(bar_x, bar_y, layout.bar_width, layout.bar_height, layout.radius) {
        return TRANSPARENT;
    }

    render_bar_pixel(bar_x, layout.bar_width, consumption, elapsed)
}

/// Compute the 2px marker start position within a bar.
///
/// Returns the left column of the 2px-wide marker. If the marker would
/// extend past the right edge, it is shifted left so both columns fit.
fn marker_start(elapsed: f64, bar_width: u32) -> u32 {
    let raw = (elapsed * (bar_width - 1) as f64).round() as u32;
    if raw + 1 >= bar_width {
        bar_width - 2
    } else {
        raw
    }
}

/// Render a single pixel within a progress bar.
///
/// `bar_x` is the horizontal position within the bar (0..bar_width).
fn render_bar_pixel(
    bar_x: u32,
    bar_width: u32,
    consumption: Option<f64>,
    elapsed: Option<f64>,
) -> Color {
    match (consumption, elapsed) {
        (Some(consumption), Some(elapsed)) => {
            let consumption = consumption.clamp(0.0, 1.0);
            let elapsed = elapsed.clamp(0.0, 1.0);

            // Elapsed-time marker: 2px wide cyan
            let mx = marker_start(elapsed, bar_width);
            if bar_x == mx || bar_x == mx + 1 {
                return MARKER_COLOR;
            }

            // Filled vs unfilled
            let fill_end = (consumption * bar_width as f64).round() as u32;
            if bar_x < fill_end {
                FILL_COLOR
            } else {
                UNFILL_COLOR
            }
        }
        (Some(consumption), None) => {
            // Have consumption but no elapsed info — show gray bar without marker
            let consumption = consumption.clamp(0.0, 1.0);
            let fill_end = (consumption * bar_width as f64).round() as u32;
            if bar_x < fill_end {
                GRAY_FILL
            } else {
                GRAY_UNFILL
            }
        }
        _ => {
            // No data at all — solid gray
            GRAY_FILL
        }
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    // Helper: get pixel color from buffer at (x, y) for a given icon size
    fn get_pixel(buf: &[u8], x: u32, y: u32, size: u32) -> Color {
        let offset = ((y * size + x) * 4) as usize;
        [buf[offset], buf[offset + 1], buf[offset + 2], buf[offset + 3]]
    }

    // ---- Buffer size ----

    #[test]
    fn test_icon_size_32() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        assert_eq!(buf.len(), 32 * 32 * 4);
    }

    #[test]
    fn test_icon_size_16() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 16);
        assert_eq!(buf.len(), 16 * 16 * 4);
    }

    // ---- Color constants ----

    #[test]
    fn fill_color_is_claude_amber() {
        assert_eq!(FILL_COLOR, [0xD9, 0x77, 0x06, 0xFF]);
    }

    #[test]
    fn unfill_color_is_dark_amber() {
        assert_eq!(UNFILL_COLOR, [0x3D, 0x2A, 0x0F, 0xFF]);
    }

    #[test]
    fn marker_color_is_cyan() {
        assert_eq!(MARKER_COLOR, [0x00, 0xD4, 0xE5, 0xFF]);
    }

    #[test]
    fn gray_fill_is_neutral() {
        assert_eq!(GRAY_FILL, [0x80, 0x80, 0x80, 0xFF]);
    }

    #[test]
    fn gray_unfill_is_dark_neutral() {
        assert_eq!(GRAY_UNFILL, [0x40, 0x40, 0x40, 0xFF]);
    }

    // ---- Layout validation ----

    #[test]
    fn layout_32_constants() {
        let l = Layout::for_size(32);
        assert_eq!(l.bar_height, 15);
        assert_eq!(l.bar_width, 30);
        assert_eq!(l.bar_x_offset, 1);
        assert_eq!(l.top_bar_y, 0);
        assert_eq!(l.gap_y, 15);
        assert_eq!(l.bottom_bar_y, 17);
        assert_eq!(l.radius, 7);
        // Vertical: 15 + 2 + 15 = 32
        assert_eq!(l.bottom_bar_y + l.bar_height, 32);
        // Horizontal: 1 + 30 + 1 = 32
        assert_eq!(l.bar_x_offset + l.bar_width + l.bar_x_offset, 32);
    }

    #[test]
    fn layout_16_constants() {
        let l = Layout::for_size(16);
        assert_eq!(l.bar_height, 7);
        assert_eq!(l.bar_width, 14);
        assert_eq!(l.bar_x_offset, 1);
        assert_eq!(l.top_bar_y, 0);
        assert_eq!(l.gap_y, 7);
        assert_eq!(l.bottom_bar_y, 8);
        assert_eq!(l.radius, 3);
        // Vertical: 7 + 1 + 7 + 1(padding) = 16
        assert_eq!(l.bottom_bar_y + l.bar_height + 1, 16);
        // Horizontal: 1 + 14 + 1 = 16
        assert_eq!(l.bar_x_offset + l.bar_width + l.bar_x_offset, 16);
    }

    // ---- Filled pixels are amber ----

    #[test]
    fn filled_pixels_are_amber() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        // fill_end = round(0.5*30) = 15, so bar_x=1 is filled
        // marker_start = round(0.5*29) = round(14.5) = 15 (but shifted: 15+1=16>=30? no, 15+1=16<30, ok)
        // marker at bar_x=15,16. bar_x=1 is safe.
        // In pixel coords: x = bar_x + bar_x_offset = 1 + 1 = 2
        assert_eq!(get_pixel(&buf, 2, mid_y, 32), FILL_COLOR);
    }

    // ---- Unfilled pixels are dark amber ----

    #[test]
    fn unfilled_pixels_are_dark_amber() {
        let data = TrayIconData {
            consumption_5h: Some(0.3),
            consumption_7d: Some(0.3),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        // fill_end = round(0.3*30) = 9
        // marker_start = round(0.5*29) = 15, marker at bar_x=15,16
        // bar_x=20 is unfilled and not marker -> pixel x = 20+1 = 21
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        assert_eq!(get_pixel(&buf, 21, mid_y, 32), UNFILL_COLOR);
    }

    // ---- Elapsed marker ----

    #[test]
    fn test_elapsed_marker_cyan() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        let mx = marker_start(0.5, layout.bar_width);
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        // Both columns should be cyan
        assert_eq!(get_pixel(&buf, mx + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);
        assert_eq!(get_pixel(&buf, mx + 1 + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);
    }

    #[test]
    fn marker_is_2px_wide() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.3),
            elapsed_7d: Some(0.3),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        let mx = marker_start(0.3, layout.bar_width);
        let mid_y = layout.top_bar_y + layout.bar_height / 2;

        // Both marker columns are cyan
        assert_eq!(get_pixel(&buf, mx + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);
        assert_eq!(get_pixel(&buf, mx + 1 + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);

        // Column before marker (if exists) is not cyan
        if mx > 0 {
            assert_ne!(get_pixel(&buf, mx - 1 + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);
        }
        // Column after marker is not cyan
        if mx + 2 < layout.bar_width {
            assert_ne!(get_pixel(&buf, mx + 2 + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);
        }
    }

    #[test]
    fn elapsed_marker_at_zero() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.0),
            elapsed_7d: Some(0.0),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        // marker_start(0.0, 30) = 0, columns 0 and 1
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        assert_eq!(get_pixel(&buf, layout.bar_x_offset, mid_y, 32), MARKER_COLOR);
        assert_eq!(get_pixel(&buf, layout.bar_x_offset + 1, mid_y, 32), MARKER_COLOR);
    }

    #[test]
    fn elapsed_marker_at_one_shifts_left() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(1.0),
            elapsed_7d: Some(1.0),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        // marker_start(1.0, 30): raw = round(1.0*29) = 29, 29+1=30>=30, so shift to 28
        // columns 28 and 29 (rightmost 2 columns of bar)
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        let mx = marker_start(1.0, layout.bar_width);
        assert_eq!(mx, layout.bar_width - 2);
        assert_eq!(get_pixel(&buf, mx + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);
        assert_eq!(get_pixel(&buf, mx + 1 + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);
    }

    // ---- marker_start function ----

    #[test]
    fn marker_start_values() {
        // 30px wide bar
        assert_eq!(marker_start(0.0, 30), 0);
        assert_eq!(marker_start(0.5, 30), 15); // round(0.5*29)=15, 15+1=16<30 ok
        assert_eq!(marker_start(1.0, 30), 28); // raw=29, shifted to 28

        // 14px wide bar
        assert_eq!(marker_start(0.0, 14), 0);
        assert_eq!(marker_start(0.5, 14), 7); // round(0.5*13)=7, 7+1=8<14 ok
        assert_eq!(marker_start(1.0, 14), 12); // raw=13, shifted to 12
    }

    // ---- Fallback gray ----

    #[test]
    fn test_fallback_gray() {
        let data = TrayIconData {
            consumption_5h: None,
            consumption_7d: None,
            elapsed_5h: None,
            elapsed_7d: None,
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        let mid_x = layout.bar_x_offset + layout.bar_width / 2;
        assert_eq!(get_pixel(&buf, mid_x, mid_y, 32), GRAY_FILL);
    }

    #[test]
    fn fallback_gray_all_bar_pixels() {
        let data = TrayIconData {
            consumption_5h: None,
            consumption_7d: None,
            elapsed_5h: None,
            elapsed_7d: None,
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        for bar_y in 0..layout.bar_height {
            for bar_x in 0..layout.bar_width {
                let x = layout.bar_x_offset + bar_x;
                let y = layout.top_bar_y + bar_y;
                let pixel = get_pixel(&buf, x, y, 32);
                if inside_pill(bar_x, bar_y, layout.bar_width, layout.bar_height, layout.radius) {
                    assert_eq!(pixel, GRAY_FILL, "Fallback gray missing at ({x}, {y})");
                } else {
                    assert_eq!(pixel, TRANSPARENT, "Should be transparent outside pill at ({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn consumption_without_elapsed_shows_gray() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: None,
            elapsed_7d: None,
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        let mid_y = layout.top_bar_y + layout.bar_height / 2;

        // Filled portion: bar_x=1, pixel x=2
        assert_eq!(get_pixel(&buf, layout.bar_x_offset + 1, mid_y, 32), GRAY_FILL);

        // Unfilled portion: fill_end = round(0.5*30) = 15, bar_x=20 is past -> pixel x=21
        assert_eq!(get_pixel(&buf, layout.bar_x_offset + 20, mid_y, 32), GRAY_UNFILL);
    }

    // ---- Transparency ----

    #[test]
    fn corners_are_transparent() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);

        assert_eq!(get_pixel(&buf, 0, 0, 32), TRANSPARENT);
        assert_eq!(get_pixel(&buf, 31, 0, 32), TRANSPARENT);
        assert_eq!(get_pixel(&buf, 0, 31, 32), TRANSPARENT);
        assert_eq!(get_pixel(&buf, 31, 31, 32), TRANSPARENT);
    }

    #[test]
    fn horizontal_margins_are_transparent() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        // Left margin (x=0) and right margin (x=31) should be transparent for all bar rows
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        assert_eq!(get_pixel(&buf, 0, mid_y, 32), TRANSPARENT, "Left margin should be transparent");
        assert_eq!(get_pixel(&buf, 31, mid_y, 32), TRANSPARENT, "Right margin should be transparent");
    }

    #[test]
    fn gap_is_transparent_32() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        for y in layout.gap_y..layout.bottom_bar_y {
            for x in 0..32u32 {
                assert_eq!(
                    get_pixel(&buf, x, y, 32),
                    TRANSPARENT,
                    "Gap pixel at ({x}, {y}) should be transparent"
                );
            }
        }
    }

    // ---- Fill boundary ----

    #[test]
    fn zero_consumption_all_unfilled() {
        let data = TrayIconData {
            consumption_5h: Some(0.0),
            consumption_7d: Some(0.0),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        let mx = marker_start(0.5, layout.bar_width);
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        let bar_y = mid_y - layout.top_bar_y;

        for bar_x in 0..layout.bar_width {
            if bar_x == mx || bar_x == mx + 1 {
                continue; // skip marker
            }
            if !inside_pill(bar_x, bar_y, layout.bar_width, layout.bar_height, layout.radius) {
                continue;
            }
            assert_eq!(
                get_pixel(&buf, bar_x + layout.bar_x_offset, mid_y, 32),
                UNFILL_COLOR,
                "Expected unfilled at bar_x={bar_x}"
            );
        }
    }

    #[test]
    fn full_consumption_all_filled() {
        let data = TrayIconData {
            consumption_5h: Some(1.0),
            consumption_7d: Some(1.0),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        let mx = marker_start(0.5, layout.bar_width);
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        let bar_y = mid_y - layout.top_bar_y;

        for bar_x in 0..layout.bar_width {
            if bar_x == mx || bar_x == mx + 1 {
                continue; // skip marker
            }
            if !inside_pill(bar_x, bar_y, layout.bar_width, layout.bar_height, layout.radius) {
                continue;
            }
            assert_eq!(
                get_pixel(&buf, bar_x + layout.bar_x_offset, mid_y, 32),
                FILL_COLOR,
                "Expected filled at bar_x={bar_x}"
            );
        }
    }

    // ---- Clamping ----

    #[test]
    fn out_of_range_values_do_not_panic() {
        let data = TrayIconData {
            consumption_5h: Some(1.5),
            consumption_7d: Some(-0.5),
            elapsed_5h: Some(2.0),
            elapsed_7d: Some(-1.0),
        };
        let buf = render_tray_icon(&data, 32);
        assert_eq!(buf.len(), 32 * 32 * 4);
    }

    // ---- Independent bars ----

    #[test]
    fn bars_show_independent_fill_levels() {
        let data = TrayIconData {
            consumption_5h: Some(0.2),
            consumption_7d: Some(0.8),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        // fill_end_5h = round(0.2*30) = 6, fill_end_7d = round(0.8*30) = 24
        // marker at bar_x=15,16
        // bar_x=10 -> pixel x=11. Unfilled in top (10>=6), filled in bottom (10<24)
        let top_y = layout.top_bar_y + layout.bar_height / 2;
        let bot_y = layout.bottom_bar_y + layout.bar_height / 2;

        assert_eq!(get_pixel(&buf, 11, top_y, 32), UNFILL_COLOR, "bar_x=10 should be unfilled in top bar");
        assert_eq!(get_pixel(&buf, 11, bot_y, 32), FILL_COLOR, "bar_x=10 should be filled in bottom bar");
    }

    // ---- 16x16 rendering ----

    #[test]
    fn render_16_has_correct_structure() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 16);
        let layout = Layout::for_size(16);

        // Corners are transparent
        assert_eq!(get_pixel(&buf, 0, 0, 16), TRANSPARENT);
        assert_eq!(get_pixel(&buf, 15, 0, 16), TRANSPARENT);
        assert_eq!(get_pixel(&buf, 0, 15, 16), TRANSPARENT);
        assert_eq!(get_pixel(&buf, 15, 15, 16), TRANSPARENT);

        // Gap rows are transparent
        for x in 0..16u32 {
            for y in layout.gap_y..layout.bottom_bar_y {
                assert_eq!(
                    get_pixel(&buf, x, y, 16),
                    TRANSPARENT,
                    "Gap pixel at ({x}, {y}) should be transparent"
                );
            }
        }

        // Center bar pixel is not transparent
        let mid_x = layout.bar_x_offset + layout.bar_width / 2;
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        let bar_pixel = get_pixel(&buf, mid_x, mid_y, 16);
        assert_ne!(bar_pixel, TRANSPARENT);
    }

    #[test]
    fn render_16_bottom_padding_is_transparent() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 16);

        // y=15 (bottom row) should be all transparent (bottom padding)
        for x in 0..16u32 {
            assert_eq!(
                get_pixel(&buf, x, 15, 16),
                TRANSPARENT,
                "Bottom padding at ({x}, 15) should be transparent"
            );
        }
    }

    // ---- Edge cases: marker positioning ----

    #[test]
    fn zero_consumption_marker_advances_with_elapsed() {
        let data = TrayIconData {
            consumption_5h: Some(0.0),
            consumption_7d: Some(0.0),
            elapsed_5h: Some(0.8),
            elapsed_7d: Some(0.8),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        let mx = marker_start(0.8, layout.bar_width);
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        assert_eq!(get_pixel(&buf, mx + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);
        assert_eq!(get_pixel(&buf, mx + 1 + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);
    }

    #[test]
    fn full_consumption_marker_visible_over_fill() {
        let data = TrayIconData {
            consumption_5h: Some(1.0),
            consumption_7d: Some(1.0),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        let mx = marker_start(0.5, layout.bar_width);
        let mid_y = layout.top_bar_y + layout.bar_height / 2;

        assert_eq!(get_pixel(&buf, mx + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);
        assert_eq!(get_pixel(&buf, mx + 1 + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);

        // Adjacent pixel before marker is fill color
        if mx > 0 {
            assert_eq!(get_pixel(&buf, mx - 1 + layout.bar_x_offset, mid_y, 32), FILL_COLOR);
        }
    }

    #[test]
    fn full_consumption_at_end_of_window_is_amber() {
        let data = TrayIconData {
            consumption_5h: Some(1.0),
            consumption_7d: Some(1.0),
            elapsed_5h: Some(1.0),
            elapsed_7d: Some(1.0),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        // Marker shifted to bar_width-2, so bar_x=1 is safe amber
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        assert_eq!(get_pixel(&buf, layout.bar_x_offset + 1, mid_y, 32), FILL_COLOR);
    }

    // ---- Edge cases: gap separation ----

    #[test]
    fn gap_separates_bars() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);
        let mid_x = layout.bar_x_offset + layout.bar_width / 2;

        // Gap rows should be transparent
        assert_eq!(get_pixel(&buf, mid_x, 15, 32), TRANSPARENT);
        assert_eq!(get_pixel(&buf, mid_x, 16, 32), TRANSPARENT);

        // Row above gap is bar content
        assert_ne!(get_pixel(&buf, mid_x, 14, 32), TRANSPARENT);

        // Row below gap is bar content
        assert_ne!(get_pixel(&buf, mid_x, 17, 32), TRANSPARENT);
    }

    // ---- Edge cases: marker bleed ----

    #[test]
    fn elapsed_marker_does_not_bleed_into_gap() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.0),
            elapsed_7d: Some(0.0),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        assert_eq!(get_pixel(&buf, layout.bar_x_offset, mid_y, 32), MARKER_COLOR);

        // Gap row at same x should be transparent
        assert_eq!(
            get_pixel(&buf, layout.bar_x_offset, layout.gap_y, 32),
            TRANSPARENT,
            "Marker should not bleed into gap"
        );
    }

    #[test]
    fn elapsed_marker_at_rightmost_does_not_bleed() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(1.0),
            elapsed_7d: Some(1.0),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        let mx = marker_start(1.0, layout.bar_width);
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        assert_eq!(get_pixel(&buf, mx + 1 + layout.bar_x_offset, mid_y, 32), MARKER_COLOR);

        // Gap row at same x should be transparent
        assert_eq!(
            get_pixel(&buf, mx + 1 + layout.bar_x_offset, layout.gap_y, 32),
            TRANSPARENT,
            "Marker should not bleed into gap"
        );
    }

    // ---- Pill shape ----

    #[test]
    fn pixels_outside_pill_are_transparent() {
        let data = TrayIconData {
            consumption_5h: Some(0.5),
            consumption_7d: Some(0.5),
            elapsed_5h: Some(0.5),
            elapsed_7d: Some(0.5),
        };
        let buf = render_tray_icon(&data, 32);
        let layout = Layout::for_size(32);

        // Bar corners (in pixel coords) should be transparent (outside pill caps)
        let bx = layout.bar_x_offset;
        assert_eq!(get_pixel(&buf, bx, layout.top_bar_y, 32), TRANSPARENT);
        assert_eq!(get_pixel(&buf, bx + layout.bar_width - 1, layout.top_bar_y, 32), TRANSPARENT);
        assert_eq!(get_pixel(&buf, bx, layout.top_bar_y + layout.bar_height - 1, 32), TRANSPARENT);
        assert_eq!(get_pixel(&buf, bx + layout.bar_width - 1, layout.top_bar_y + layout.bar_height - 1, 32), TRANSPARENT);

        // Center of bar should NOT be transparent
        let mid_x = bx + layout.bar_width / 2;
        let mid_y = layout.top_bar_y + layout.bar_height / 2;
        assert_ne!(get_pixel(&buf, mid_x, mid_y, 32), TRANSPARENT);
    }

    #[test]
    fn pill_shape_geometry() {
        let w = 30u32;
        let h = 15u32;
        let r = 7u32;

        for bar_x in 0..w {
            assert!(inside_pill(bar_x, h / 2, w, h, r), "Center row bar_x={bar_x} should be inside");
        }

        assert!(!inside_pill(0, 0, w, h, r));
        assert!(!inside_pill(w - 1, 0, w, h, r));
        assert!(!inside_pill(0, h - 1, w, h, r));
        assert!(!inside_pill(w - 1, h - 1, w, h, r));

        assert!(inside_pill(r, h / 2, w, h, r));
        assert!(inside_pill(w - 1 - r, h / 2, w, h, r));
    }
}
