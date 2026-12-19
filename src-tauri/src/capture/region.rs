use serde::{Deserialize, Serialize};

use crate::capture::{CaptureBounds, CaptureError, CaptureTargetRequest, DisplayTarget};

pub const REGION_SELECTED_EVENT: &str = "silq://region-selected";
pub const REGION_CANCELLED_EVENT: &str = "silq://region-cancelled";

/// Minimum physical pixel width/height accepted for a capture region.
pub const MIN_REGION_SIZE: u32 = 32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MappedRegionTarget {
    pub target: CaptureTargetRequest,
    pub bounds: CaptureBounds,
    pub crop_offset_x: u32,
    pub crop_offset_y: u32,
    pub display_name: String,
    pub dpi_scale: f64,
    pub label: String,
}

/// Returns the combined physical virtual desktop bounds across all connected monitors
/// (`SM_XVIRTUALSCREEN`, `SM_YVIRTUALSCREEN`, `SM_CXVIRTUALSCREEN`, `SM_CYVIRTUALSCREEN`).
pub fn get_virtual_screen_bounds() -> CaptureBounds {
    #[cfg(windows)]
    {
        use crate::capture::wgc::ensure_per_monitor_dpi_aware;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
        };

        ensure_per_monitor_dpi_aware();
        unsafe {
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            if w > 0 && h > 0 {
                return CaptureBounds::new(x, y, w as u32, h as u32);
            }
        }
    }

    CaptureBounds::new(0, 0, 1920, 1080)
}

/// Clamps a physical virtual-desktop rectangle cleanly inside a monitor's physical bounds
/// and enforces even dimensions (`>= MIN_REGION_SIZE`) required by H.264 `yuv420p`,
/// returning `(clamped_virtual_bounds, crop_offset_x, crop_offset_y)`.
pub fn clamp_region_to_monitor(
    rect: CaptureBounds,
    monitor: CaptureBounds,
) -> Option<(CaptureBounds, u32, u32)> {
    let r_left = rect.x as i64;
    let r_top = rect.y as i64;
    let r_right = r_left + rect.width as i64;
    let r_bottom = r_top + rect.height as i64;

    let m_left = monitor.x as i64;
    let m_top = monitor.y as i64;
    let m_right = m_left + monitor.width as i64;
    let m_bottom = m_top + monitor.height as i64;

    let ix0 = r_left.max(m_left);
    let iy0 = r_top.max(m_top);
    let ix1 = r_right.min(m_right);
    let iy1 = r_bottom.min(m_bottom);

    let raw_w = ix1 - ix0;
    let raw_h = iy1 - iy0;
    if raw_w < MIN_REGION_SIZE as i64 || raw_h < MIN_REGION_SIZE as i64 {
        return None;
    }

    // Round odd dimensions to even without ever overflowing the monitor bounds
    let even_w = if raw_w % 2 == 0 {
        raw_w
    } else if ix0 + raw_w + 1 <= m_right {
        raw_w + 1
    } else {
        raw_w - 1
    };

    let even_h = if raw_h % 2 == 0 {
        raw_h
    } else if iy0 + raw_h + 1 <= m_bottom {
        raw_h + 1
    } else {
        raw_h - 1
    };

    if even_w < MIN_REGION_SIZE as i64 || even_h < MIN_REGION_SIZE as i64 {
        return None;
    }

    let off_x = (ix0 - m_left) as u32;
    let off_y = (iy0 - m_top) as u32;
    let clamped = CaptureBounds::new(ix0 as i32, iy0 as i32, even_w as u32, even_h as u32);
    Some((clamped, off_x, off_y))
}

/// Maps a physical virtual-desktop rectangle selected by the user onto the display
/// with the largest overlapping area, clamping cleanly to monitor bounds with even dimensions.
pub fn map_region_to_display(
    rect: CaptureBounds,
    displays: &[DisplayTarget],
) -> Result<MappedRegionTarget, CaptureError> {
    if displays.is_empty() {
        return Err(CaptureError::InvalidTarget(
            "No displays available to host capture region".to_string(),
        ));
    }
    if rect.width < MIN_REGION_SIZE || rect.height < MIN_REGION_SIZE {
        return Err(CaptureError::InvalidTarget(format!(
            "Selected region must be at least {MIN_REGION_SIZE}×{MIN_REGION_SIZE} pixels"
        )));
    }

    let r_left = rect.x as i64;
    let r_top = rect.y as i64;
    let r_right = r_left + rect.width as i64;
    let r_bottom = r_top + rect.height as i64;

    let mut best: Option<(&DisplayTarget, i64)> = None;
    for d in displays {
        let m_left = d.bounds.x as i64;
        let m_top = d.bounds.y as i64;
        let m_right = m_left + d.bounds.width as i64;
        let m_bottom = m_top + d.bounds.height as i64;

        let ow = (r_right.min(m_right) - r_left.max(m_left)).max(0);
        let oh = (r_bottom.min(m_bottom) - r_top.max(m_top)).max(0);
        let area = ow * oh;
        if area > 0 && best.map(|(_, a)| area > a).unwrap_or(true) {
            best = Some((d, area));
        }
    }

    let (display, _) = best.ok_or_else(|| {
        CaptureError::InvalidTarget(
            "Selected region does not intersect any active display".to_string(),
        )
    })?;

    let (clamped, crop_offset_x, crop_offset_y) = clamp_region_to_monitor(rect, display.bounds)
        .ok_or_else(|| {
            CaptureError::InvalidTarget(format!(
                "Clamped region on {} is smaller than {MIN_REGION_SIZE}×{MIN_REGION_SIZE}",
                display.name
            ))
        })?;

    let short_display = display
        .name
        .split(" · ")
        .next()
        .unwrap_or(&display.name)
        .to_string();

    Ok(MappedRegionTarget {
        target: CaptureTargetRequest::Region {
            hmonitor: display.hmonitor,
            x: clamped.x,
            y: clamped.y,
            width: clamped.width,
            height: clamped.height,
        },
        bounds: clamped,
        crop_offset_x,
        crop_offset_y,
        display_name: short_display.clone(),
        dpi_scale: display.dpi_scale,
        label: format!("Region {}×{} · {}", clamped.width, clamped.height, short_display),
    })
}
