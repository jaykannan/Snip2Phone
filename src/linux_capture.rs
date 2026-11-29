use crate::screen_capture::{self, CaptureRect};
use std::process::Command;

fn parse_xwininfo_geometry(text: &str) -> Result<CaptureRect, String> {
    fn value(text: &str, key: &str) -> Result<i32, String> {
        text.lines()
            .find_map(|line| line.trim().strip_prefix(key))
            .ok_or_else(|| format!("xwininfo did not report {key}"))?
            .trim()
            .parse::<i32>()
            .map_err(|_| format!("xwininfo returned an invalid {key}"))
    }
    let left = value(text, "Absolute upper-left X:")?;
    let top = value(text, "Absolute upper-left Y:")?;
    let width = value(text, "Width:")?;
    let height = value(text, "Height:")?;
    if width <= 0 || height <= 0 {
        return Err("The selected window has no drawable area".into());
    }
    let right = left
        .checked_add(width)
        .ok_or("Selected window bounds overflow")?;
    let bottom = top
        .checked_add(height)
        .ok_or("Selected window bounds overflow")?;
    Ok(CaptureRect {
        left,
        top,
        right,
        bottom,
    })
}

fn encode_rectangle(rect: CaptureRect) -> Result<Vec<u8>, String> {
    use image::{DynamicImage, ImageFormat};
    use std::io::Cursor;
    let image = screen_capture::capture_rectangle(rect)?;
    let mut output = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(image)
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|error| format!("Could not encode the selected area: {error}"))?;
    Ok(output.into_inner())
}

fn desktop_capture(args: &[&str]) -> Result<Option<Vec<u8>>, String> {
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    let output = directory.path().join("selection.png");
    let status = Command::new("gnome-screenshot")
        .args(args)
        .arg("--file")
        .arg(&output)
        .status()
        .map_err(|error| format!("Could not start GNOME Screenshot: {error}"))?;
    if !status.success() {
        return Err("GNOME Screenshot could not complete the selection. Check desktop screenshot permissions and try again.".into());
    }
    if !output.is_file() {
        return Ok(None);
    }
    std::fs::read(&output)
        .map(Some)
        .map_err(|error| format!("Could not read the selected screenshot: {error}"))
}

fn capture_window() -> Result<Option<Vec<u8>>, String> {
    let selected = Command::new("xwininfo").arg("-frame").output();
    if let Ok(output) = selected {
        if output.status.success() {
            let geometry = String::from_utf8_lossy(&output.stdout);
            let rect = parse_xwininfo_geometry(&geometry)?;
            return encode_rectangle(rect).map(Some);
        }
        if !output.stderr.is_empty() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
    }
    desktop_capture(&["--window"])
}

pub(crate) fn capture(mode: crate::ui::CaptureMode) -> Result<Option<Vec<u8>>, String> {
    match mode {
        crate::ui::CaptureMode::Rectangle => desktop_capture(&["--area"]),
        crate::ui::CaptureMode::Window => capture_window(),
        crate::ui::CaptureMode::Screen => {
            Err("Use the native monitor capture path for screen mode".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_window_bounds_with_negative_monitor_origins() {
        let text = "Absolute upper-left X:  -1200\nAbsolute upper-left Y:  80\nWidth:  640\nHeight:  480\n";
        assert_eq!(
            parse_xwininfo_geometry(text).unwrap(),
            CaptureRect {
                left: -1200,
                top: 80,
                right: -560,
                bottom: 560
            }
        );
    }

    #[test]
    fn rejects_incomplete_or_empty_window_geometry() {
        assert!(parse_xwininfo_geometry("Width: 0\n").is_err());
        assert!(
            parse_xwininfo_geometry(
                "Absolute upper-left X: 0\nAbsolute upper-left Y: 0\nWidth: 0\nHeight: 4\n"
            )
            .is_err()
        );
    }
}
