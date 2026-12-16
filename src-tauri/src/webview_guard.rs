//! Linux: the web view's process ending on its own (WebKitGTK's `web-process-terminated`: a
//! crash, or the system taking its memory back) left a grey window that no longer answered. The
//! page is loaded again instead, twice at most; after that, a plain page says what happened and
//! where the log is. Each time is written in the startup log.

use std::sync::atomic::{AtomicU32, Ordering};

use webkit2gtk::{WebProcessTerminationReason, WebViewExt};

/// The page is loaded again this many times; then the error page stays.
pub const MAX_RELOADS: u32 = 2;

/// What to do after the `n`-th end of the web process (1 for the first).
#[derive(Debug, PartialEq)]
pub enum Action {
    Reload,
    ShowError,
}

pub fn action(n: u32) -> Action {
    if n <= MAX_RELOADS { Action::Reload } else { Action::ShowError }
}

fn reason_text(reason: WebProcessTerminationReason) -> &'static str {
    match reason {
        WebProcessTerminationReason::Crashed => "crashed",
        WebProcessTerminationReason::ExceededMemoryLimit => "exceeded its memory limit",
        _ => "ended",
    }
}

/// The page shown once the web process ended too often (no script: the page needs none).
fn error_page(log: &str) -> String {
    let log = log
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;");
    format!(
        "<!DOCTYPE html><html><body style=\"background:#0b1220;color:#e8eefc;font:15px sans-serif;padding:48px\">\
         <h2>The launcher's page stopped working</h2>\
         <p>Its web view ended several times in a row. Close the launcher and start it again.</p>\
         <p>If it keeps happening, please send this log with a bug report:<br><code>{log}</code></p>\
         </body></html>"
    )
}

/// Watches the web view of the launcher's window.
pub fn watch(webview: &webkit2gtk::WebView) {
    static ENDS: AtomicU32 = AtomicU32::new(0);
    webview.connect_web_process_terminated(|view, reason| {
        let n = ENDS.fetch_add(1, Ordering::SeqCst) + 1;
        let d = crate::dirs();
        let what = action(n);
        crate::paths::startup_log(
            &d,
            &format!("web view: its process {} ({n}); {}", reason_text(reason), if what == Action::Reload { "page loaded again" } else { "error page shown" }),
        );
        match what {
            Action::Reload => view.reload(),
            Action::ShowError => {
                let log = d.data.join("logs").join("startup.log");
                view.load_html(&error_page(&log.display().to_string()), None);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reloads_then_error() {
        assert_eq!(action(1), Action::Reload);
        assert_eq!(action(MAX_RELOADS), Action::Reload);
        assert_eq!(action(MAX_RELOADS + 1), Action::ShowError);
    }

    #[test]
    fn error_page_escapes_the_path() {
        let html = error_page("/a<b>&\"'c");
        assert!(html.contains("/a&lt;b&gt;&amp;&quot;&#39;c"));
    }
}
