//! The payload handed to your capture handler.
//!
//! All types derive `serde::Serialize`/`Deserialize`, so a consumer can forward a
//! [`CaptureEvent`] straight to a webview (e.g. Tauri `emit`) or serialize it for
//! IPC, while Rust consumers can match on it directly.

use serde::{Deserialize, Serialize};

/// Rich-text markup flavor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RichFormat {
    /// HTML markup.
    Html,
    /// Rich Text Format (RTF) markup.
    Rtf,
}

/// The clipboard content captured on a trigger.
///
/// Serialized with an internal `"kind"` tag, e.g. `{ "kind": "text", "text": "..." }`.
///
/// - [`Captured::Image`] carries PNG-encoded bytes: the PNG the source app put
///   on the clipboard, as it is, or one encoded here from what the app put
///   there instead (a TIFF, a bitmap).
/// - [`Captured::Files`] carries normalized filesystem paths — read them in your
///   own code. Audio and video are not on the clipboard as media; they arrive here
///   as file references.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Captured {
    /// Plain UTF-8 text.
    Text {
        /// The copied text.
        text: String,
    },
    /// A bitmap image, PNG-encoded.
    Image {
        /// Image width in pixels.
        width: u32,
        /// Image height in pixels.
        height: u32,
        /// PNG-encoded image bytes. Where the clipboard held a PNG these are
        /// its bytes, untouched: the color type, the bit depth and any
        /// metadata are the source app's.
        png: Vec<u8>,
    },
    /// Formatted text carrying meaningful styling.
    RichText {
        /// Which markup language `markup` is written in.
        format: RichFormat,
        /// The rich markup (HTML or RTF).
        markup: String,
        /// The plain-text fallback, when the clipboard also offered one.
        plain: String,
    },
    /// One or more copied file references.
    Files {
        /// Normalized filesystem paths.
        paths: Vec<String>,
    },
    /// The clipboard was empty or could not be read.
    Empty,
}

/// A rectangle in the space a [`WindowPlacement`] is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge; `y` grows downwards on every platform.
    pub y: i32,
    /// Width, always above zero.
    pub width: i32,
    /// Height, always above zero.
    pub height: i32,
}

impl Rect {
    /// The rect with these bounds, or `None` when they enclose nothing: that
    /// is how both x-win and the GNOME Shell extension report a window that is
    /// not there or whose bounds cannot be read.
    pub(crate) fn from_bounds(x: i32, y: i32, width: i32, height: i32) -> Option<Self> {
        (width > 0 && height > 0).then_some(Self {
            x,
            y,
            width,
            height,
        })
    }
}

/// Where a window was, and the extent of the desktop it was on.
///
/// Both are in the space the OS lays its monitors out in:
///
/// | Platform | Origin: top-left corner of | Unit | Monitors in the same space |
/// |---|---|---|---|
/// | macOS | the main display | points | `CGDisplayBounds` (not `NSScreen`, which counts from the bottom) |
/// | Windows | the primary monitor | physical pixels if the process is per-monitor DPI aware, else scaled by Windows | `GetMonitorInfo` |
/// | Linux, X11 | the root window | pixels | RandR |
/// | Linux, GNOME on Wayland | the whole monitor layout | logical pixels, or physical ones where Mutter's layout mode is `physical` | `org.gnome.Mutter.DisplayConfig`, `xdg_output` |
///
/// On macOS and Windows a monitor left of the origin or above it has negative
/// coordinates, and so have the windows on it.
///
/// # In the unit of a GUI toolkit
///
/// A toolkit may count the same monitors in a unit of its own, and on GNOME
/// Wayland a setting decides which unit this one is. Where the center of the
/// window lies between the edges of the desktop does not depend on the unit,
/// so that is what tells the monitor. To bring the window into the unit of the
/// toolkit, take the rectangle that encloses all monitors there: its size
/// divided by the size of [`desktop`](Self::desktop) is the factor.
///
/// ```
/// use copycopy::{Rect, WindowPlacement};
///
/// /// The window's left, top, width and height in the unit of a toolkit,
/// /// `monitors` being those of the rectangle that encloses all monitors there.
/// fn in_toolkit_unit(at: WindowPlacement, monitors: [f64; 4]) -> [f64; 4] {
///     let [left, top, width, height] = monitors;
///     let across = width / f64::from(at.desktop.width);
///     let down = height / f64::from(at.desktop.height);
///     [
///         left + f64::from(at.window.x - at.desktop.x) * across,
///         top + f64::from(at.window.y - at.desktop.y) * down,
///         f64::from(at.window.width) * across,
///         f64::from(at.window.height) * down,
///     ]
/// }
///
/// // A monitor of 3840x2160 and one of 1920x1080 to its right, in physical
/// // pixels. GTK on X11 divides those by its scale factor, 2 here: there the
/// // second one starts at 1920, and the two together measure 2880x1080.
/// let placement = WindowPlacement {
///     window: Rect { x: 4000, y: 200, width: 800, height: 600 },
///     desktop: Rect { x: 0, y: 0, width: 5760, height: 2160 },
/// };
/// assert_eq!(
///     in_toolkit_unit(placement, [0.0, 0.0, 2880.0, 1080.0]),
///     [2000.0, 100.0, 400.0, 300.0],
/// );
/// ```
///
/// This holds for a toolkit that counts all monitors in one unit. Where it
/// multiplies each of them by that monitor's own scale factor, as Tauri does on
/// macOS, divide them by it first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPlacement {
    /// The window's frame.
    ///
    /// On Windows it includes the invisible borders a window is resized by; on
    /// X11 it leaves out the title bar and the borders the window manager
    /// draws. The monitor the window was on is the one that contains its
    /// center, or the nearest one when the center is off the desktop.
    pub window: Rect,
    /// The smallest rectangle that encloses all monitors.
    pub desktop: Rect,
}

impl WindowPlacement {
    /// The placement of a window, or `None` unless both could be read: one
    /// says little without the other.
    pub(crate) fn new(window: Option<Rect>, desktop: Option<Rect>) -> Option<Self> {
        Some(Self {
            window: window?,
            desktop: desktop?,
        })
    }
}

/// One capture: the foreground app context plus the clipboard [`Captured`] content.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureEvent {
    /// Unix epoch milliseconds when the event was built.
    pub timestamp_ms: u64,
    /// Human-readable application name (may be empty if unavailable).
    pub app_name: String,
    /// Executable file name.
    pub exec_name: String,
    /// Full executable path.
    pub exec_path: String,
    /// Foreground window title (empty if unavailable / lacking permission).
    pub window_title: String,
    /// Where the foreground window was at the trigger, along with the extent of
    /// the desktop. `None` when there was no window or the bounds could not be
    /// read, and on GNOME Wayland while an extension older than version 6 is
    /// loaded (see
    /// [`TriggerStatus::GnomeExtensionOutdated`](crate::TriggerStatus::GnomeExtensionOutdated)).
    pub window_placement: Option<WindowPlacement>,
    /// Browser URL when the foreground app is a supported chromium browser
    /// (Windows and macOS; always `None` on Linux).
    pub url: Option<String>,
    /// Foreground process id.
    pub process_id: u32,
    /// The captured clipboard content.
    pub content: Captured,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{Foreground, build_event};

    #[test]
    fn bounds_that_enclose_nothing_are_no_rect() {
        assert_eq!(Rect::from_bounds(10, 20, 0, 600), None);
        assert_eq!(Rect::from_bounds(10, 20, 800, 0), None);
    }

    #[test]
    fn a_placement_takes_both_the_window_and_the_desktop() {
        let rect = Rect::from_bounds(0, 0, 1920, 1080);
        assert!(WindowPlacement::new(rect, rect).is_some());
        assert_eq!(WindowPlacement::new(rect, None), None);
        assert_eq!(WindowPlacement::new(None, rect), None);
    }

    // The event is part of the host's IPC contract (forwarded to webviews), so
    // the serialized shape is load-bearing.
    #[test]
    fn the_window_placement_is_serialized_with_the_event() {
        let fg = Foreground {
            window_placement: WindowPlacement::new(
                Rect::from_bounds(-1440, 25, 800, 600),
                Rect::from_bounds(-1440, 0, 3360, 1080),
            ),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(build_event(fg, Captured::Empty)).unwrap()["window_placement"],
            serde_json::json!({
                "window": { "x": -1440, "y": 25, "width": 800, "height": 600 },
                "desktop": { "x": -1440, "y": 0, "width": 3360, "height": 1080 }
            })
        );
    }
}
