//! The Windows window's host: the runtime thread `windows_rune` starts in
//! this process, which owns the listener, model preparation, and updates.
//! Shortcut capture stays in the window: it polls the keyboard
//! state, because a modifier-only chord such as Ctrl+Win never reaches the
//! window as a key event.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use color_eyre::Result;

use super::settings::Chord;
use super::{HostState, ServiceView};
use crate::app_settings::HotkeyBinding;
use crate::desktop::i18n::tr;
use crate::windows::input::{ChordCapture, ChordPoll, NumpadWatch, WindowsHotkey};
use crate::windows::rune::RuntimeHandle;
pub(super) use crate::windows::rune::{Request, ShortcutTarget};

/// The window saves a recorded shortcut; the runtime restarts the listener.
pub(super) const HOST_SAVES_SHORTCUTS: bool = false;
pub(super) const RECORDS_KEY_EVENTS: bool = false;
/// Windows' Terminal paste (Ctrl+Shift+V) is a Labs feature, not a row in
/// General.
pub(super) const TERMINAL_PASTE: bool = false;
/// The window offers Quit Hex beside the tray's.
pub(super) const QUIT_IN_WINDOW: bool = true;

/// How often shortcut capture samples the keyboard.
const CHORD_POLL: Duration = Duration::from_millis(16);

/// Waits for either a queued thread message (so `NumpadWatch`'s global
/// `WH_KEYBOARD_LL` hook dispatches immediately without 15-31 ms input stalls)
/// or `timeout` before the next chord sample.
fn wait_chord_message(timeout: Duration) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjects, QS_ALLINPUT};
    let ms = timeout.as_millis().min(u32::MAX as u128) as u32;
    // SAFETY: zero wait handles with `QS_ALLINPUT` waits only on this thread's message queue.
    unsafe {
        MsgWaitForMultipleObjects(0, std::ptr::null(), 0, ms, QS_ALLINPUT);
    }
}

/// The runtime is found through its own module; nothing is handed over.
#[derive(Default)]
pub(crate) struct Connect {
    _nothing: (),
}

pub(super) struct Backend {
    runtime: Option<RuntimeHandle>,
    wake: Arc<dyn Fn() + Send + Sync>,
    chords: Option<ChordWatch>,
}

impl Backend {
    pub(super) fn connect(_: Connect, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let runtime = crate::windows::rune::runtime();
        if let Some(runtime) = &runtime {
            runtime.subscribe(wake.clone());
        }
        Self {
            runtime,
            wake,
            chords: None,
        }
    }

    pub(super) fn send(&mut self, request: Request) -> Result<()> {
        match request {
            Request::CaptureShortcutFor(target) => {
                self.chords = Some(ChordWatch::start(self.wake.clone(), target)?);
                Ok(())
            }
            Request::CancelShortcut => {
                self.chords = None;
                Ok(())
            }
            request => match &self.runtime {
                Some(runtime) => runtime.send(request),
                None => Err(color_eyre::eyre::eyre!("Hex's runtime is not running")),
            },
        }
    }

    /// Saves `settings.json`, then asks the runtime to reload it.
    pub(super) fn save(
        &mut self,
        base: &crate::app_settings::AppSettings,
        settings: &crate::app_settings::AppSettings,
    ) -> Result<crate::app_settings::AppSettings> {
        let saved = base.update(settings)?;
        if let Err(error) = self.send(Request::ReloadSettings) {
            tracing::warn!(%error, "settings saved but runtime reload could not be queued");
        }
        Ok(saved)
    }

    /// Asks the runtime to stop the listener and end the app, as the
    /// tray's Quit Hex does.
    pub(super) fn quit(&mut self) {
        if let Err(error) = self.send(Request::Quit) {
            tracing::warn!(%error, "could not quit Hex");
        }
    }

    /// Rune hides the window (`keep_running`) and the runtime keeps
    /// listening; without a tray Rune ends the app instead.
    pub(super) fn closed(&mut self) {
        if let Some(runtime) = &self.runtime {
            runtime.set_window_open(false);
        }
    }

    /// The runtime publishes into shared memory; nothing to pull.
    pub(super) fn refresh(&mut self) {}

    pub(super) fn error(&self) -> Option<String> {
        self.runtime
            .is_none()
            .then(|| "Hex's runtime is not running".into())
    }

    pub(super) fn state(&self) -> Option<HostState> {
        let published = self.runtime.as_ref()?.published()?;
        Some(HostState {
            view: ServiceView {
                listener: published.listener.clone(),
                operation_error: published.operation_error.clone(),
                transcription: published.transcription.clone(),
                update_status: published.update_status.clone(),
                update_notes: published.update_notes.clone(),
                update_blocked: published.update_blocked,
                editing: false,
            },
            settings: published.settings.clone(),
        })
    }

    pub(super) fn take_chord(&mut self) -> Option<Chord> {
        let chord = self.chords.as_ref()?.results.try_recv().ok();
        if matches!(chord, Some(Chord::Cancelled)) {
            self.chords = None;
        }
        chord
    }

    pub(super) fn shortcut_cancel_rect(&self, rect: [f32; 4]) {
        if let Some(chords) = &self.chords {
            chords.cancel.lock().unwrap_or_else(|e| e.into_inner()).rect = Some(rect);
        }
    }

    pub(super) fn shortcut_cancel_focus(&self, focused: bool) {
        if let Some(chords) = &self.chords {
            chords
                .cancel
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .focused = focused;
        }
    }
}

#[derive(Clone, Copy)]
struct RecorderCancel {
    rect: Option<[f32; 4]>,
    focused: bool,
}

fn cursor_hits_cancel([x, y, width, height]: [f32; 4]) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow};

    let mut point = POINT::default();
    // SAFETY: the foreground HWND is valid only for this check, and both
    // coordinate functions receive a writable POINT on the stack.
    let dpi = unsafe {
        let window = GetForegroundWindow();
        if window.is_null()
            || GetCursorPos(&mut point) == 0
            || ScreenToClient(window, &mut point) == 0
        {
            return false;
        }
        GetDpiForWindow(window)
    };
    if dpi == 0 {
        return false;
    }
    let scale = dpi as f32 / 96.0;
    let (left, top) = (point.x as f32 / scale, point.y as f32 / scale);
    (x..x + width).contains(&left) && (y..y + height).contains(&top)
}

/// Samples the keyboard on its own thread while the window records a
/// shortcut, with the listener's hook suspended so the current binding
/// can be recorded again.
struct ChordWatch {
    results: Receiver<Chord>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    cancel: Arc<Mutex<RecorderCancel>>,
}

impl ChordWatch {
    fn start(wake: Arc<dyn Fn() + Send + Sync>, target: ShortcutTarget) -> Result<Self> {
        crate::windows::input::set_capture_inhibited(true);
        let (sender, results) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let bind_escape = target == ShortcutTarget::Dictation;
        let cancel = Arc::new(Mutex::new(RecorderCancel {
            rect: None,
            focused: bind_escape,
        }));
        let worker_cancel = Arc::clone(&cancel);
        let worker = std::thread::Builder::new()
            .name("hex-chord-capture".into())
            .spawn(move || {
                let mut capture = ChordCapture::default();
                let numpad = NumpadWatch::install();
                // The modifiers last shown while the chord is in progress.
                let mut shown = capture.held();
                let mut last_sample = std::time::Instant::now();
                while !worker_stop.load(Ordering::Relaxed) {
                    let remaining = CHORD_POLL.saturating_sub(last_sample.elapsed());
                    wait_chord_message(remaining);
                    if let Some(numpad) = &numpad {
                        numpad.pump();
                    }
                    if last_sample.elapsed() < CHORD_POLL {
                        continue;
                    }
                    last_sample = std::time::Instant::now();
                    // Keys typed into another application never rebind a
                    // shortcut.
                    if !crate::windows::input::app_is_foreground() {
                        continue;
                    }
                    let cancel = *worker_cancel.lock().unwrap_or_else(|e| e.into_inner());
                    let chord = match capture.poll(
                        bind_escape,
                        || cancel.rect.is_some_and(cursor_hits_cancel),
                        cancel.focused,
                    ) {
                        ChordPoll::Pending if capture.held() == shown => continue,
                        ChordPoll::Pending => {
                            shown = capture.held();
                            Chord::Held(HotkeyBinding::from(&shown).modifiers)
                        }
                        ChordPoll::Cancelled => Chord::Cancelled,
                        ChordPoll::Unsupported => {
                            shown = capture.held();
                            Chord::Captured(Err(tr("Unsupported key")))
                        }
                        ChordPoll::Captured(hotkey) => {
                            // A rejected chord: record the next one from
                            // scratch.
                            capture = ChordCapture::default();
                            shown = capture.held();
                            Chord::Captured(Ok(HotkeyBinding::from(&hotkey)))
                        }
                    };
                    let cancelled = matches!(chord, Chord::Cancelled);
                    if sender.send(chord).is_err() {
                        return;
                    }
                    wake();
                    if cancelled {
                        return;
                    }
                }
            });
        match worker {
            Ok(worker) => Ok(Self {
                results,
                stop,
                worker: Some(worker),
                cancel,
            }),
            Err(error) => {
                crate::windows::input::set_capture_inhibited(false);
                Err(error.into())
            }
        }
    }
}

impl Drop for ChordWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        crate::windows::input::set_capture_inhibited(false);
    }
}

/// Dictation accepts a lone key or a chord. Other actions keep their own rules.
pub(super) fn validate_hotkey(
    target: ShortcutTarget,
    binding: &HotkeyBinding,
) -> Result<(), &'static str> {
    if target != ShortcutTarget::Dictation && binding.key.is_none() {
        return Err(tr("Add a key"));
    }
    // Hex takes the cancel key only while a recording runs, so a key alone,
    // such as Escape, never keeps it from other apps.
    if target == ShortcutTarget::Cancel {
        return WindowsHotkey::from(binding)
            .key
            .as_deref()
            .map_or(Ok(0), crate::windows::input::virtual_key)
            .map(|_| ())
            .map_err(|_| tr("Unsupported key"));
    }
    let hotkey = WindowsHotkey::from(binding);
    if target == ShortcutTarget::Dictation {
        return hotkey
            .validate_dictation()
            .map_err(|_| tr("Unsupported key"));
    }
    hotkey.validate().map_err(|_| tr("Add a modifier"))
}

/// The listener's retained history, shared with the window.
pub(super) fn history(
    _: &Connect,
    retention: crate::history::HistoryRetention,
) -> Option<crate::history::History> {
    match crate::windows::rune::runtime() {
        Some(runtime) => runtime.history(),
        None => crate::history::History::open_default(retention)
            .inspect_err(|error| tracing::warn!(%error, "could not open retained history"))
            .ok(),
    }
}

/// UI Automation reports the foreground application.
pub(super) fn focused_application_known() -> bool {
    true
}

/// The current-user Run key is the source of truth, never `settings.json`.
pub(super) fn launch_at_login() -> Option<Result<bool, String>> {
    Some(crate::windows::login_item::is_enabled().map_err(|error| format!("{error:#}")))
}

pub(super) fn set_launch_at_login(enabled: bool) -> Result<bool, String> {
    crate::windows::login_item::set_enabled(enabled).map_err(|error| format!("{error:#}"))?;
    crate::windows::login_item::is_enabled().map_err(|error| format!("{error:#}"))
}
