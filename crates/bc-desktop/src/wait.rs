//! Long work with the window alive (plan line B49): the work runs on a thread of its own, under the wait cursor for
//! its first two seconds, then with a progress window that names it and shows the time it has taken. There is no Cancel, as
//! the work cannot be left halfway.

use bc_core::ui_text::tr;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

use wxdragon::prelude::*;

use crate::app;

/// How long work goes on before its window shows.
const QUIET: Duration = Duration::from_secs(2);
/// The work's own thread has room for what the main one has, on every system.
const STACK: usize = 64 << 20;

/// Runs `work` and gives its answer. `title` and `text` are the progress window's.
pub fn run<T: Send>(title: &str, text: &str, work: impl FnOnce() -> T + Send) -> T {
    let _cursor = BusyCursor::new(None);
    let begun = Instant::now();
    std::thread::scope(|scope| {
        let (tx, rx) = channel::<()>();
        let thread = std::thread::Builder::new().name(crate::crash::WORK.into()).stack_size(STACK).spawn_scoped(scope, move || {
            // Dropped when the work ends, however it ends.
            let _tx = tx;
            work()
        });
        let thread = match thread {
            Ok(t) => t,
            Err(e) => panic!("no thread for the work: {e}"),
        };
        let mut window: Option<ProgressDialog> = None;
        let mut moved = Instant::now();
        while let Err(RecvTimeoutError::Timeout) = rx.recv_timeout(Duration::from_millis(5)) {
            if let Some(w) = &window {
                // What comes in is answered at once, not with the bar's next step: a screen reader asks for many things
                // one after the other to read the window.
                unsafe { wxdragon_sys::wxd_App_HandlePendingEvents() };
                if moved.elapsed() >= Duration::from_millis(100) {
                    w.pulse(None);
                    moved = Instant::now();
                }
            } else if begun.elapsed() >= QUIET {
                window = Some(
                    ProgressDialog::builder(&app::frame(), &tr(title), &tr(text), 100)
                        .with_style(ProgressDialogStyle::AppModal | ProgressDialogStyle::AutoHide | ProgressDialogStyle::ElapsedTime)
                        .build(),
                );
            }
        }
        if let Some(w) = window {
            close(w);
        }
        thread.join().unwrap_or_else(|stopped| crate::crash::work_stopped(stopped))
    })
}

/// Hides the window (at its maximum) and deletes it at once, before anything else shows: Destroy() would delete it only
/// at idle time, with the window still up behind a message box, and, for a file opened from the command line before the
/// main loop runs, under another event loop than its own, which wxWidgets asserts against (both seen with NVDA).
/// Deleting it sends wxEVT_DESTROY, which empties wxDragon's handle, so its Drop does nothing more.
pub fn close(window: ProgressDialog) {
    window.update(window.get_range(), None);
    // SAFETY: the window is live, and nothing uses it after this.
    unsafe { wxdragon_sys::wxd_ProgressDialog_DeleteNow(window.handle_ptr() as *mut wxdragon_sys::wxd_ProgressDialog_t) };
}
