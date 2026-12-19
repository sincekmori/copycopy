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

/// Where a window is on the desktop: the top-left corner of its frame and the
/// frame's size.
///
/// The numbers are in the space the OS lays its monitors out in, so the monitor
/// a window is on is the one whose rectangle contains the center of the frame.
///
/// | Platform | Origin: top-left corner of | Unit | Monitors in the same space |
/// |---|---|---|---|
/// | macOS | the main display | points | `CGDisplayBounds` (not `NSScreen`, which counts from the bottom) |
/// | Windows | the primary monitor | physical pixels if the process is per-monitor DPI aware, else scaled by Windows | `GetMonitorInfo` |
/// | Linux, X11 | the root window | pixels | RandR |
/// | Linux, GNOME on Wayland | the whole monitor layout | logical pixels, or physical ones where Mutter's layout mode is `physical` | `org.gnome.Mutter.DisplayConfig`, `xdg_output` |
///
/// On macOS and Windows a monitor left of the origin or above it has negative
/// coordinates, and so have the windows on it. A GUI toolkit may convert its
/// list of monitors to a unit of its own; compare in the unit above.
///
/// On Windows the frame includes the invisible borders a window is resized by;
/// on X11 it leaves out the title bar and the borders the window manager draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowRect {
    /// Left edge.
    pub x: i32,
    /// Top edge; `y` grows downwards on every platform.
    pub y: i32,
    /// Width, always above zero.
    pub width: i32,
    /// Height, always above zero.
    pub height: i32,
}

impl WindowRect {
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
    /// Where the foreground window was at the trigger, in the coordinates
    /// [`WindowRect`] describes. `None` when there was no window or its bounds
    /// could not be read, and on GNOME Wayland while an extension older than
    /// version 5 is loaded (see
    /// [`TriggerStatus::GnomeExtensionOutdated`](crate::TriggerStatus::GnomeExtensionOutdated)).
    pub window_rect: Option<WindowRect>,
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
        assert_eq!(WindowRect::from_bounds(10, 20, 0, 600), None);
        assert_eq!(WindowRect::from_bounds(10, 20, 800, 0), None);
    }

    // The event is part of the host's IPC contract (forwarded to webviews), so
    // the serialized shape is load-bearing.
    #[test]
    fn the_window_rect_is_serialized_with_the_event() {
        let fg = Foreground {
            window_rect: WindowRect::from_bounds(-1440, 25, 800, 600),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(build_event(fg, Captured::Empty)).unwrap()["window_rect"],
            serde_json::json!({ "x": -1440, "y": 25, "width": 800, "height": 600 })
        );
    }
}
