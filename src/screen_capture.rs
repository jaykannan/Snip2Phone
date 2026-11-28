#[cfg(feature = "native-capture")]
use image::RgbaImage;

pub(crate) fn cursor_position() -> Option<(i32, i32)> {
    #[cfg(windows)]
    {
        let mut point = windows::Win32::Foundation::POINT::default();
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetPhysicalCursorPos(&mut point) }
            .ok()
            .map(|_| (point.x, point.y))
    }
    #[cfg(not(windows))]
    None
}

#[cfg(all(windows, feature = "native-capture"))]
pub(crate) struct PhysicalPixels(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT);

#[cfg(all(windows, feature = "native-capture"))]
impl PhysicalPixels {
    pub fn new() -> Self {
        use windows::Win32::UI::HiDpi::*;
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

#[cfg(all(windows, feature = "native-capture"))]
impl Drop for PhysicalPixels {
    fn drop(&mut self) {
        unsafe {
            windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(self.0);
        }
    }
}

#[cfg(feature = "native-capture")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CaptureRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[cfg(feature = "native-capture")]
impl CaptureRect {
    fn width(self) -> u32 {
        (self.right - self.left) as u32
    }
    fn height(self) -> u32 {
        (self.bottom - self.top) as u32
    }
    fn contains(self, (x, y): (i32, i32)) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
    fn intersection(self, other: Self) -> Option<Self> {
        let rect = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
    }
}

#[cfg(feature = "native-capture")]
struct Display {
    monitor: xcap::Monitor,
    bounds: CaptureRect,
}

#[cfg(feature = "native-capture")]
fn displays() -> Result<Vec<Display>, String> {
    let monitors = xcap::Monitor::all().map_err(|error| error.to_string())?;
    monitors
        .into_iter()
        .map(|monitor| {
            let x = monitor.x().map_err(|error| error.to_string())?;
            let y = monitor.y().map_err(|error| error.to_string())?;
            let bounds = CaptureRect {
                left: x,
                top: y,
                right: x + monitor.width().map_err(|error| error.to_string())? as i32,
                bottom: y + monitor.height().map_err(|error| error.to_string())? as i32,
            };
            Ok(Display { monitor, bounds })
        })
        .collect()
}

#[cfg(feature = "native-capture")]
fn desktop_bounds(rects: impl Iterator<Item = CaptureRect>) -> Result<CaptureRect, String> {
    rects
        .reduce(|a, b| CaptureRect {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        })
        .ok_or_else(|| "No display monitors found".into())
}

#[cfg(feature = "native-capture")]
fn place_region(
    image: &mut RgbaImage,
    desktop: CaptureRect,
    region: CaptureRect,
    pixels: &RgbaImage,
) {
    image::imageops::replace(
        image,
        pixels,
        i64::from(region.left - desktop.left),
        i64::from(region.top - desktop.top),
    );
}

#[cfg(feature = "native-capture")]
fn capture_regions(rect: CaptureRect, displays: &[Display]) -> Result<RgbaImage, String> {
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return Err("The capture area is empty".into());
    }
    let mut image = RgbaImage::new(rect.width(), rect.height());
    let mut captured = false;
    for display in displays {
        if let Some(region) = rect.intersection(display.bounds) {
            let pixels = display
                .monitor
                .capture_region(
                    (region.left - display.bounds.left) as u32,
                    (region.top - display.bounds.top) as u32,
                    region.width(),
                    region.height(),
                )
                .map_err(|error| format!("Screen capture failed: {error}"))?;
            place_region(&mut image, rect, region, &pixels);
            captured = true;
        }
    }
    if !captured {
        return Err("The capture area does not overlap a connected monitor".into());
    }
    Ok(image)
}

#[cfg(feature = "native-capture")]
pub(crate) fn capture_rectangle(rect: CaptureRect) -> Result<RgbaImage, String> {
    capture_regions(rect, &displays()?)
}

#[cfg(feature = "native-capture")]
pub(crate) fn capture_screen(
    position: Option<(i32, i32)>,
    all_screens: bool,
) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    let _physical = PhysicalPixels::new();
    let displays = displays()?;
    let image = if all_screens {
        capture_regions(
            desktop_bounds(displays.iter().map(|display| display.bounds))?,
            &displays,
        )?
    } else {
        let position = position
            .ok_or("Could not locate the mouse. Move it to the screen to capture and try again.")?;
        let display = displays.iter().find(|display| display.bounds.contains(position))
            .ok_or("The monitor under the mouse is no longer available. Move the mouse to a connected monitor and try again.")?;
        display
            .monitor
            .capture_image()
            .map_err(|error| error.to_string())?
    };
    let mut png = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    Ok(png.into_inner())
}

#[cfg(all(test, feature = "native-capture"))]
mod tests {
    use super::*;

    #[test]
    fn desktop_layout_preserves_negative_origins_and_monitor_boundaries() {
        let left = CaptureRect {
            left: -4,
            top: 0,
            right: 0,
            bottom: 3,
        };
        let primary = CaptureRect {
            left: 0,
            top: 0,
            right: 6,
            bottom: 4,
        };
        let above = CaptureRect {
            left: 1,
            top: -2,
            right: 4,
            bottom: 0,
        };
        let desktop = desktop_bounds([left, primary, above].into_iter()).unwrap();
        assert_eq!(
            desktop,
            CaptureRect {
                left: -4,
                top: -2,
                right: 6,
                bottom: 4
            }
        );
        assert!(left.contains((-1, 1)));
        assert!(!left.contains((0, 1)));
        assert!(primary.contains((0, 1)));
        assert!(above.contains((2, -1)));
        let mut image = RgbaImage::new(desktop.width(), desktop.height());
        place_region(
            &mut image,
            desktop,
            left,
            &RgbaImage::from_pixel(4, 3, image::Rgba([255, 0, 0, 255])),
        );
        place_region(
            &mut image,
            desktop,
            primary,
            &RgbaImage::from_pixel(6, 4, image::Rgba([0, 255, 0, 255])),
        );
        place_region(
            &mut image,
            desktop,
            above,
            &RgbaImage::from_pixel(3, 2, image::Rgba([0, 0, 255, 255])),
        );
        assert_eq!(image.dimensions(), (10, 6));
        assert_eq!(image.get_pixel(0, 2).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(4, 2).0, [0, 255, 0, 255]);
        assert_eq!(image.get_pixel(5, 0).0, [0, 0, 255, 255]);
        assert_eq!(image.get_pixel(0, 0).0, [0, 0, 0, 0]);
    }

    #[test]
    fn rectangular_selection_intersects_each_display_at_the_seam() {
        let left = CaptureRect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let right = CaptureRect {
            left: 0,
            top: -200,
            right: 2560,
            bottom: 1240,
        };
        let selection = CaptureRect {
            left: -100,
            top: 40,
            right: 180,
            bottom: 200,
        };
        assert_eq!(
            selection.intersection(left),
            Some(CaptureRect {
                left: -100,
                top: 40,
                right: 0,
                bottom: 200
            })
        );
        assert_eq!(
            selection.intersection(right),
            Some(CaptureRect {
                left: 0,
                top: 40,
                right: 180,
                bottom: 200
            })
        );
        assert!(desktop_bounds(std::iter::empty()).is_err());
    }
}
