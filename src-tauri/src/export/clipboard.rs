use std::path::Path;
use std::process::Command;

use crate::export::ExportError;

/// Exact byte size of Win32 `DROPFILES` struct:
/// `pFiles (u32) + pt.x (i32) + pt.y (i32) + fNC (BOOL/i32) + fWide (BOOL/i32) = 20 bytes`.
pub const DROPFILES_HEADER_SIZE: usize = 20;

/// Strips Windows extended-length verbatim prefixes (`\\?\` and `\\?\UNC\`) returned by
/// `std::fs::canonicalize`, because apps like Discord, Slack, Chrome, and X reject
/// `CF_HDROP` clipboard payloads containing the `\\?\` prefix.
pub fn strip_verbatim_prefix(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(unc_tail) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc_tail}")
    } else if let Some(local_tail) = raw.strip_prefix(r"\\?\") {
        local_tail.to_string()
    } else {
        raw.into_owned()
    }
}

/// Builds a binary Windows `CF_HDROP` (`DROPFILES` + UTF-16LE NUL-separated paths + final NUL)
/// payload deterministically without touching the OS clipboard.
pub fn build_cf_hdrop_payload(paths: &[String]) -> Vec<u8> {
    let utf16_units: usize = paths
        .iter()
        .map(|p| p.encode_utf16().count() + 1)
        .sum::<usize>()
        + 1; // Final list-terminating NUL

    let mut buf = Vec::with_capacity(DROPFILES_HEADER_SIZE + utf16_units * 2);

    // DROPFILES header (little-endian, 20 bytes)
    buf.extend_from_slice(&(DROPFILES_HEADER_SIZE as u32).to_le_bytes()); // pFiles = 20
    buf.extend_from_slice(&0i32.to_le_bytes()); // pt.x = 0
    buf.extend_from_slice(&0i32.to_le_bytes()); // pt.y = 0
    buf.extend_from_slice(&0i32.to_le_bytes()); // fNC = FALSE
    buf.extend_from_slice(&1i32.to_le_bytes()); // fWide = TRUE (UTF-16LE)

    for p in paths {
        for unit in p.encode_utf16() {
            buf.extend_from_slice(&unit.to_le_bytes());
        }
        buf.extend_from_slice(&0u16.to_le_bytes()); // per-path NUL
    }
    buf.extend_from_slice(&0u16.to_le_bytes()); // double-NUL list terminator

    buf
}

/// Copies a local file to the Windows clipboard using `CF_HDROP` so users can immediately
/// `Ctrl+V` the exported MP4/GIF/WebP into X, Discord, Slack, or GitHub Issues.
pub fn copy_file_to_clipboard(path: &Path) -> Result<String, ExportError> {
    if !path.is_file() {
        return Err(ExportError::Clipboard(format!(
            "File does not exist: '{}'",
            path.display()
        )));
    }
    let canonical = std::fs::canonicalize(path)?;
    let clean_path = strip_verbatim_prefix(&canonical);
    let payload = build_cf_hdrop_payload(std::slice::from_ref(&clean_path));

    #[cfg(windows)]
    {
        win_clipboard::write_cf_hdrop(&payload)?;
        Ok(clean_path)
    }

    #[cfg(not(windows))]
    {
        let _ = payload;
        Err(ExportError::Clipboard(
            "CF_HDROP file clipboard is only supported on Windows".to_string(),
        ))
    }
}

/// Opens Windows File Explorer and highlights the specified file (`/select,<path>`).
pub fn reveal_in_explorer(path: &Path) -> Result<(), ExportError> {
    let clean = match std::fs::canonicalize(path) {
        Ok(c) => strip_verbatim_prefix(&c),
        Err(_) => strip_verbatim_prefix(path),
    };

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Pass `/select,"<path>"` as raw Win32 command-line arguments so Explorer handles
        // spaces and commas reliably.
        let mut cmd = Command::new("explorer.exe");
        cmd.raw_arg(format!("/select,\"{clean}\""));
        cmd.spawn()
            .map_err(|e| ExportError::Clipboard(format!("Failed to launch Explorer: {e}")))?;
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = clean;
        Err(ExportError::Clipboard(
            "Reveal in Explorer is only supported on Windows".to_string(),
        ))
    }
}

#[cfg(windows)]
mod win_clipboard {
    use super::*;

    use std::mem::size_of;
    use std::time::Duration;

    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
    };
    use windows::Win32::UI::Shell::DROPFILES;

    const CF_HDROP_FORMAT: u32 = 15;

    pub fn write_cf_hdrop(payload: &[u8]) -> Result<(), ExportError> {
        debug_assert_eq!(size_of::<DROPFILES>(), DROPFILES_HEADER_SIZE);

        // Retry briefly in case another Windows app momentarily holds the clipboard open
        let mut opened = false;
        for _ in 0..5 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if !opened {
            return Err(ExportError::Clipboard(
                "Could not open Windows clipboard (locked by another application)".to_string(),
            ));
        }

        let res = (|| -> Result<(), ExportError> {
            unsafe { EmptyClipboard() }
                .map_err(|e| ExportError::Clipboard(format!("EmptyClipboard failed: {e}")))?;

            let hglobal: HGLOBAL =
                unsafe { GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, payload.len()) }
                    .map_err(|e| ExportError::Clipboard(format!("GlobalAlloc failed: {e}")))?;

            let locked = unsafe { GlobalLock(hglobal) };
            if locked.is_null() {
                unsafe {
                    let _ = GlobalFree(Some(hglobal));
                }
                return Err(ExportError::Clipboard("GlobalLock returned null".to_string()));
            }

            unsafe {
                std::ptr::copy_nonoverlapping(payload.as_ptr(), locked as *mut u8, payload.len());
                let _ = GlobalUnlock(hglobal);
            }

            if let Err(e) =
                unsafe { SetClipboardData(CF_HDROP_FORMAT, Some(HANDLE(hglobal.0))) }
            {
                // On failure we still own HGLOBAL and must free it; on success Windows owns it
                unsafe {
                    let _ = GlobalFree(Some(hglobal));
                }
                return Err(ExportError::Clipboard(format!(
                    "SetClipboardData(CF_HDROP) failed: {e}"
                )));
            }

            Ok(())
        })();

        unsafe {
            let _ = CloseClipboard();
        }
        res
    }
}
