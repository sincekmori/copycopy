//! zbus subscriber side of the GNOME Wayland backend.
//!
//! The Shell extension (see `extension.js`) broadcasts only a metadata
//! `CaptureReady(serial)` signal; the clipboard content itself is fetched
//! with a unicast `TakeCapture(serial)` call so it never rides the bus as a
//! broadcast any process could observe. Runs blocking on the listener thread.

use std::collections::HashMap;
use std::future::poll_fn;
use std::pin::Pin;
use std::thread;
use std::time::{Duration, Instant};

use futures_core::Stream;
use zbus::{Connection, OwnedVariant, Proxy, block_on};

use crate::CaptureHandler;
use crate::capture::{
    Foreground, build_event, html_is_meaningfully_rich, png_dimensions, should_skip,
};
use crate::config::Config;
use crate::event::{Captured, Rect, RichFormat, WindowPlacement};
use crate::gnome::installer::{self, InstallState};
use crate::listener::report_failed;

const BUS_NAME: &str = "org.gnome.Shell";
const OBJECT_PATH: &str = "/io/github/sincekmori/copycopy";
const INTERFACE: &str = "io.github.sincekmori.copycopy";

/// `TakeCapture` reply: (kind, mime, data, plain, app_name, wm_class, title, pid).
type TakeCaptureReply = (String, String, Vec<u8>, String, String, String, String, u32);

/// `GetWindowPlacement` reply: (window, desktop), (x, y, width, height) each.
type WindowPlacementReply = ((i32, i32, i32, i32), (i32, i32, i32, i32));

/// Blocking. Run this on a dedicated thread.
pub(crate) fn start_listener(
    config: Config,
    handler: CaptureHandler,
    status: crate::StatusHandler,
) {
    match installer::ensure_installed() {
        Ok(InstallState::Written) => {
            eprintln!(
                "[copycopy] installed the GNOME Shell extension ({})",
                installer::EXTENSION_UUID
            );
        }
        Ok(InstallState::UpToDate) => {}
        Err(e) => {
            report_failed(
                &status,
                format!("failed to install the GNOME Shell extension: {e}"),
            );
            return;
        }
    }

    let ended = match run(&config, &handler, &status) {
        Ok(()) => "the session bus closed the connection".to_string(),
        Err(e) => e.to_string(),
    };
    report_failed(
        &status,
        format!("GNOME Wayland D-Bus listener failed: {ended}"),
    );
}

fn run(
    config: &Config,
    handler: &CaptureHandler,
    status: &crate::StatusHandler,
) -> zbus::Result<()> {
    // One block_on per call rather than one around the loop: the handler has to
    // run outside of it. A handler that uses zbus itself would otherwise nest
    // its own block_on in ours, where zbus panics.
    let connection = block_on(Connection::session())?;
    let proxy = block_on(Proxy::new(&connection, BUS_NAME, OBJECT_PATH, INTERFACE))?;

    // Probe whether the extension is actually running; a fresh install (or an
    // upgrade) only takes effect at the next login.
    let embedded = installer::embedded_version();
    match running_version(&connection, &proxy, embedded) {
        Ok(loaded) if loaded < embedded => {
            eprintln!(
                "[copycopy] the GNOME Shell extension was updated (v{loaded} is loaded, \
                 v{embedded} is installed); log out and back in to activate the new version."
            );
            // The old version keeps capturing, so this is "listening, but".
            status(crate::TriggerStatus::GnomeExtensionOutdated { loaded, embedded });
        }
        Ok(_) => status(crate::TriggerStatus::Listening),
        Err(NotRunning::AwaitingLogin) => {
            eprintln!(
                "[copycopy] the GNOME Shell extension is installed and enabled but not \
                 loaded yet — GNOME Shell only loads new extensions at login. \
                 Log out and back in once, then restart this application."
            );
            status(crate::TriggerStatus::GnomeExtensionAwaitingLogin);
        }
        Err(NotRunning::Refused(reason)) => report_failed(
            status,
            format!("GNOME Shell does not run the copycopy extension: {reason}"),
        ),
    }

    let mut signals = block_on(proxy.receive_signal("CaptureReady"))?;
    while let Some(message) = block_on(poll_fn(|cx| Pin::new(&mut signals).poll_next(cx))) {
        let serial: u32 = match message.body().deserialize() {
            Ok(s) => s,
            Err(_) => continue,
        };
        // Before the capture is taken: the extension forgets it then.
        let placement = window_placement(block_on(proxy.call("GetWindowPlacement", &serial)));
        let reply: TakeCaptureReply = match block_on(proxy.call("TakeCapture", &serial)) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("[copycopy] TakeCapture({serial}) failed: {e}");
                continue;
            }
        };
        deliver(reply, placement, config, handler);
    }
    Ok(())
}

/// Why GNOME Shell is not running the extension.
#[derive(Debug, PartialEq)]
enum NotRunning {
    /// What is installed now was not there when the shell started.
    AwaitingLogin,
    /// The shell will not run it, and another login changes nothing about that.
    Refused(String),
}

/// How long the shell is given to get the extension running. It does that in
/// the background: some milliseconds after the extension was enabled, and for
/// an application started at login not before it has started up itself.
const ACTIVATION_PATIENCE: Duration = Duration::from_secs(5);

/// The version of the extension the shell is running, or why it runs none.
fn running_version(
    connection: &Connection,
    proxy: &Proxy<'_>,
    embedded: u64,
) -> Result<u64, NotRunning> {
    let started = Instant::now();
    loop {
        if let Ok(version) = block_on(proxy.call::<_, _, u32>("GetVersion", &())) {
            return Ok(version.into());
        }
        let given_time = started.elapsed() > ACTIVATION_PATIENCE;
        let verdict = match installer::extension_info(connection) {
            Err(_) if !given_time => None, // the shell itself is not up yet
            info => verdict(&info.unwrap_or_default(), embedded, given_time),
        };
        if let Some(verdict) = verdict {
            return verdict;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// What to make of an extension that does not answer, going by what the shell
/// says about it. `None` while the shell may still be about to run it, which
/// is no longer assumed once it has been `given_time`.
fn verdict(
    info: &HashMap<String, OwnedVariant>,
    embedded: u64,
    given_time: bool,
) -> Option<Result<u64, NotRunning>> {
    // One of the shell's `ExtensionState`s. It sends every number as a double.
    const OUT_OF_DATE: f64 = 4.0;

    let number = |key| info.get(key)?.downcast_ref::<f64>().ok();
    let text = |key| info.get(key)?.downcast_ref::<String>().ok();
    let is_set = |key| info.get(key)?.downcast_ref::<bool>().ok();

    let Some(version) = number("version").map(|version| version as u64) else {
        return Some(Err(NotRunning::AwaitingLogin));
    };
    // The text, not the state: the shell has an extension it is still loading
    // in the state of one that failed, only without an error.
    let failure = text("error").filter(|error| !error.is_empty());
    let unsupported = (number("state") == Some(OUT_OF_DATE)).then(|| {
        "it does not support this version of GNOME. A newer version of this application may."
            .to_string()
    });
    match failure.or(unsupported) {
        // Said of the version before the one that is installed by now.
        Some(_) if version < embedded => Some(Err(NotRunning::AwaitingLogin)),
        Some(reason) => Some(Err(NotRunning::Refused(reason))),
        None if !given_time => None,
        // It runs as soon as the shell lets it: extensions rest while the
        // screen is locked.
        None if is_set("enabled") == Some(true) => Some(Ok(version)),
        None => Some(Err(NotRunning::Refused(
            "extensions are switched off. Turn them on in the Extensions app, then restart \
             this application."
                .to_string(),
        ))),
    }
}

/// The placement in a `GetWindowPlacement` reply. An extension before version
/// 6, loaded until the next login, does not have the method: its captures have
/// no placement.
fn window_placement(reply: zbus::Result<WindowPlacementReply>) -> Option<WindowPlacement> {
    let rect = |(x, y, width, height)| Rect::from_bounds(x, y, width, height);
    let (window, desktop) = reply.ok()?;
    WindowPlacement::new(rect(window), rect(desktop))
}

/// Hands one `TakeCapture` reply to the handler, unless it has expired or its
/// app is denylisted.
fn deliver(
    reply: TakeCaptureReply,
    window_placement: Option<WindowPlacement>,
    config: &Config,
    handler: &CaptureHandler,
) {
    let (kind, mime, data, plain, app_name, wm_class, title, pid) = reply;
    if kind == "expired" {
        return; // someone raced us to it, or we were too slow
    }

    let fg = Foreground {
        app_name,
        exec_name: wm_class,
        exec_path: String::new(),
        window_title: title,
        window_placement,
        process_id: pid,
        url: None,
    };
    if should_skip(&fg, &config.denylist_exec_substrings) {
        return;
    }
    // The handler is called on the listener's own thread here, so a capture
    // that panics is stopped on the spot: it is lost, the listener is not.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let content = convert(&kind, &mime, data, plain, config.max_files);
        handler(build_event(fg, content));
    }));
}

/// Map an extension payload onto [`Captured`], mirroring the priority and
/// richness semantics of the other platforms' clipboard reader.
fn convert(kind: &str, mime: &str, data: Vec<u8>, plain: String, max_files: usize) -> Captured {
    match kind {
        "text" => {
            let text = String::from_utf8_lossy(&data).into_owned();
            if text.is_empty() {
                Captured::Empty
            } else {
                Captured::Text { text }
            }
        }
        "rich" => {
            let markup = String::from_utf8_lossy(&data).into_owned();
            if !markup.trim().is_empty() && html_is_meaningfully_rich(&markup) {
                Captured::RichText {
                    format: RichFormat::Html,
                    markup,
                    plain,
                }
            } else if !plain.is_empty() {
                // A styled wrapper around plain content: deliver the plain text.
                Captured::Text { text: plain }
            } else {
                Captured::Empty
            }
        }
        "image" => {
            if data.is_empty() {
                Captured::Empty
            } else {
                // The extension hands over the PNG it read; nothing here
                // decodes it, so one whose header cannot be read has no size.
                let (width, height) = png_dimensions(&data).unwrap_or_default();
                Captured::Image {
                    width,
                    height,
                    png: data,
                }
            }
        }
        "files" => {
            let text = String::from_utf8_lossy(&data);
            let paths = parse_uri_list(&text, mime == "x-special/gnome-copied-files", max_files);
            if paths.is_empty() {
                Captured::Empty
            } else {
                Captured::Files { paths }
            }
        }
        _ => Captured::Empty,
    }
}

/// Parse `text/uri-list` (or `x-special/gnome-copied-files`, whose first line
/// is the "copy"/"cut" verb) into normalized filesystem paths.
fn parse_uri_list(text: &str, gnome_copied_files: bool, max_files: usize) -> Vec<String> {
    text.lines()
        .skip(usize::from(gnome_copied_files))
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(crate::capture::normalize_file_path)
        .take(max_files)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::{Arc, Mutex};

    use crate::event::CaptureEvent;

    /// A `TakeCapture` reply of `kind`, from an app that is not this process.
    fn reply(kind: &str, data: &[u8]) -> TakeCaptureReply {
        (
            kind.to_string(),
            "text/plain;charset=utf-8".to_string(),
            data.to_vec(),
            String::new(),
            "App".to_string(),
            "app".to_string(),
            "Title".to_string(),
            0,
        )
    }

    /// A handler, and the captures it has been given.
    fn recording() -> (CaptureHandler, Arc<Mutex<Vec<CaptureEvent>>>) {
        let seen: Arc<Mutex<Vec<CaptureEvent>>> = Arc::default();
        let sink = Arc::clone(&seen);
        let handler: CaptureHandler = Arc::new(move |event: CaptureEvent| {
            sink.lock().unwrap().push(event);
        });
        (handler, seen)
    }

    #[test]
    fn a_reply_reaches_the_handler_unless_it_expired() {
        let (handler, seen) = recording();

        deliver(reply("expired", b""), None, &Config::default(), &handler);
        deliver(reply("text", b"hi"), None, &Config::default(), &handler);

        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].app_name, "App");
        assert!(matches!(&seen[0].content, Captured::Text { text } if text.as_str() == "hi"));
    }

    #[test]
    fn the_window_placement_reaches_the_handler() {
        let (handler, seen) = recording();
        let placement = window_placement(Ok(((1920, 32, 800, 600), (0, 0, 3840, 1080))));

        deliver(
            reply("text", b"hi"),
            placement,
            &Config::default(),
            &handler,
        );

        assert_eq!(
            seen.lock().unwrap()[0].window_placement,
            WindowPlacement::new(
                Rect::from_bounds(1920, 32, 800, 600),
                Rect::from_bounds(0, 0, 3840, 1080)
            )
        );
    }

    /// What the shell says about an extension of version 5.
    fn info(state: f64, enabled: bool, error: &str) -> HashMap<String, OwnedVariant> {
        HashMap::from([
            ("version".to_string(), 5.0.into()),
            ("state".to_string(), state.into()),
            ("enabled".to_string(), enabled.into()),
            ("error".to_string(), zbus::Str::from(error).into()),
        ])
    }

    #[test]
    fn an_extension_the_shell_has_not_read_awaits_a_login() {
        let verdict = verdict(&HashMap::new(), 5, false);
        assert_eq!(verdict, Some(Err(NotRunning::AwaitingLogin)));
    }

    #[test]
    fn an_update_awaits_a_login_when_the_version_before_it_does_not_run() {
        let verdict = verdict(&info(4.0, true, ""), 6, false);
        assert_eq!(verdict, Some(Err(NotRunning::AwaitingLogin)));
    }

    #[test]
    fn an_extension_that_failed_is_refused_with_its_error() {
        let verdict = verdict(&info(3.0, true, "boom"), 5, false);
        assert_eq!(verdict, Some(Err(NotRunning::Refused("boom".to_string()))));
    }

    #[test]
    fn an_unsupported_gnome_is_refused() {
        let verdict = verdict(&info(4.0, true, ""), 5, false);
        assert!(
            matches!(verdict, Some(Err(NotRunning::Refused(reason))) if reason.contains("GNOME"))
        );
    }

    #[test]
    fn an_extension_that_may_be_about_to_run_is_waited_for() {
        // Known and not enabled yet, then being loaded.
        assert_eq!(verdict(&info(6.0, false, ""), 5, false), None);
        assert_eq!(verdict(&info(3.0, true, ""), 5, false), None);
    }

    #[test]
    fn an_enabled_extension_at_rest_counts_as_running() {
        assert_eq!(verdict(&info(2.0, true, ""), 5, true), Some(Ok(5)));
    }

    #[test]
    fn switched_off_extensions_are_refused() {
        let verdict = verdict(&info(2.0, false, ""), 5, true);
        assert!(
            matches!(verdict, Some(Err(NotRunning::Refused(reason))) if reason.contains("off"))
        );
    }

    #[test]
    fn an_extension_without_the_method_gives_no_placement() {
        // Which error it is does not matter.
        assert_eq!(window_placement(Err(zbus::Error::Unsupported)), None);
    }

    #[test]
    fn a_handler_that_panics_does_not_end_the_listener() {
        fn panics(_: CaptureEvent) {
            // Unwinds as a panic does, without the panic hook's report in the
            // test output.
            std::panic::resume_unwind(Box::new("the handler panicked"));
        }
        let handler: CaptureHandler = Arc::new(panics);

        deliver(reply("text", b"hi"), None, &Config::default(), &handler);
        // Getting here is the assertion: the unwind stopped in `deliver`.
    }

    fn png_with(width: u32, height: u32) -> Vec<u8> {
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        png.extend_from_slice(&13u32.to_be_bytes()); // IHDR length
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&width.to_be_bytes());
        png.extend_from_slice(&height.to_be_bytes());
        png
    }

    #[test]
    fn uri_list_is_normalized() {
        let text = "file:///home/u/a%20b.txt\r\nfile:///home/u/c.png\r\n";
        assert_eq!(
            parse_uri_list(text, false, 50),
            vec!["/home/u/a b.txt", "/home/u/c.png"]
        );
    }

    #[test]
    fn uri_list_skips_comments_and_blank_lines() {
        let text = "# comment\n\nfile:///x\n";
        assert_eq!(parse_uri_list(text, false, 50), vec!["/x"]);
    }

    #[test]
    fn gnome_copied_files_strips_the_verb_line() {
        let text = "copy\nfile:///home/u/doc.pdf";
        assert_eq!(parse_uri_list(text, true, 50), vec!["/home/u/doc.pdf"]);
        let cut = "cut\nfile:///y";
        assert_eq!(parse_uri_list(cut, true, 50), vec!["/y"]);
    }

    #[test]
    fn uri_list_respects_max_files() {
        let text = "file:///a\nfile:///b\nfile:///c\n";
        assert_eq!(parse_uri_list(text, false, 2), vec!["/a", "/b"]);
    }

    #[test]
    fn convert_text() {
        assert!(matches!(
            convert("text", "text/plain;charset=utf-8", b"hi".to_vec(), String::new(), 50),
            Captured::Text { text } if text == "hi"
        ));
        assert!(matches!(
            convert(
                "text",
                "text/plain;charset=utf-8",
                Vec::new(),
                String::new(),
                50
            ),
            Captured::Empty
        ));
    }

    #[test]
    fn convert_rich_keeps_meaningful_html() {
        let html = b"<p>hi <b>bold</b></p>".to_vec();
        match convert("rich", "text/html", html, "hi bold".into(), 50) {
            Captured::RichText {
                format,
                markup,
                plain,
            } => {
                assert_eq!(format, RichFormat::Html);
                assert!(markup.contains("<b>"));
                assert_eq!(plain, "hi bold");
            }
            other => panic!("expected RichText, got {other:?}"),
        }
    }

    #[test]
    fn convert_rich_downgrades_styled_plain_to_text() {
        let html = br#"<span style="color:#000">plain</span>"#.to_vec();
        assert!(matches!(
            convert("rich", "text/html", html, "plain".into(), 50),
            Captured::Text { text } if text == "plain"
        ));
    }

    #[test]
    fn convert_rich_without_plain_fallback_is_empty() {
        let html = b"<span>plain</span>".to_vec();
        assert!(matches!(
            convert("rich", "text/html", html, String::new(), 50),
            Captured::Empty
        ));
    }

    #[test]
    fn convert_image_parses_dimensions() {
        let png = png_with(2, 3);
        match convert("image", "image/png", png.clone(), String::new(), 50) {
            Captured::Image {
                width,
                height,
                png: bytes,
            } => {
                assert_eq!((width, height), (2, 3));
                assert_eq!(bytes, png);
            }
            other => panic!("expected Image, got {other:?}"),
        }
        // An image whose header cannot be read is still delivered, without a
        // size.
        assert!(matches!(
            convert(
                "image",
                "image/png",
                b"not a png at all, definitely".to_vec(),
                String::new(),
                50
            ),
            Captured::Image {
                width: 0,
                height: 0,
                ..
            }
        ));
    }

    #[test]
    fn convert_files_and_empty_kinds() {
        assert!(matches!(
            convert("files", "text/uri-list", b"file:///a".to_vec(), String::new(), 50),
            Captured::Files { paths } if paths == ["/a"]
        ));
        assert!(matches!(
            convert(
                "files",
                "x-special/gnome-copied-files",
                b"copy\nfile:///a".to_vec(),
                String::new(),
                50
            ),
            Captured::Files { paths } if paths == ["/a"]
        ));
        assert!(matches!(
            convert("empty", "", Vec::new(), String::new(), 50),
            Captured::Empty
        ));
        assert!(matches!(
            convert("unknown-kind", "", b"x".to_vec(), String::new(), 50),
            Captured::Empty
        ));
    }
}
