//! Global hotkeys: keys that work while another app is in front. [`start`] picks the
//! system's way: `RegisterHotKey` on Windows; on Linux the GlobalShortcuts portal, else an X11
//! key grab. Where there is none, hotkeys work only while Clutch is in front (the app routes
//! its own key presses, see [`reach`]).

use estream_project::Chord;

/// A hotkey to register: the caller's id, the keys, and what it does (some systems show it
/// when asking the user to allow the hotkeys).
#[derive(Clone, Debug, PartialEq)]
pub struct Hotkey {
    pub id: u32,
    pub chord: Chord,
    pub label: String,
}

/// System-wide hotkeys.
pub trait GlobalHotkeys {
    /// Registers exactly these hotkeys, replacing the earlier ones.
    fn register(&self, hotkeys: Vec<Hotkey>);
    /// Ids that couldn't be registered (another program holds the keys, or the user or system
    /// refused). Some systems answer a little later, after asking the user.
    fn failed(&self) -> Vec<u32>;
    /// The next pressed hotkey's id, if any.
    fn try_press(&self) -> Option<u32>;
}

/// Starts this system's global hotkeys; `None` where it has none.
pub fn start() -> Option<Box<dyn GlobalHotkeys>> {
    #[cfg(windows)]
    return HotkeyListener::start().map(|l| Box::new(l) as Box<dyn GlobalHotkeys>);
    #[cfg(target_os = "linux")]
    return linux::start();
    #[allow(unreachable_code)]
    None
}

/// Why a hotkey couldn't be registered, for the user. Desktops that manage shortcuts
/// themselves (the GlobalShortcuts portal) may leave one unassigned until the user sets it.
pub fn unavailable_message(key: &str) -> String {
    #[cfg(target_os = "linux")]
    if MOUSE_BUTTONS.iter().any(|(n, _)| key.ends_with(n)) {
        return format!("{key} can't be a global shortcut here; pick a keyboard key");
    }
    #[cfg(target_os = "linux")]
    if linux::desktop_managed() {
        return format!(
            "{key} isn't set as a global shortcut: assign it to Clutch in your desktop's \
             shortcut settings, or pick another hotkey"
        );
    }
    format!("Another program already uses {key}; pick another hotkey")
}

/// How far hotkeys reach on this system, for the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// They work while other apps are in front.
    Global,
    /// They work only while Clutch is in front.
    InApp,
}

#[cfg(target_os = "linux")]
mod keysym;
#[cfg(target_os = "linux")]
mod linux;

/// Virtual-key code for a key name (see [`Chord`]).
pub fn key_vk(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    let bytes = upper.as_bytes();
    if bytes.len() == 1 && (bytes[0].is_ascii_uppercase() || bytes[0].is_ascii_digit()) {
        return Some(bytes[0] as u32);
    }
    if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u32>().ok())
        && (1..=24).contains(&n)
    {
        return Some(0x70 + n - 1);
    }
    if let Some(n) = upper
        .strip_prefix("NUM")
        .and_then(|n| n.parse::<u32>().ok())
        && n <= 9
    {
        return Some(0x60 + n);
    }
    Some(match upper.as_str() {
        "NUMMULTIPLY" => 0x6A,
        "NUMADD" => 0x6B,
        "NUMSUBTRACT" => 0x6D,
        "NUMDECIMAL" => 0x6E,
        "NUMDIVIDE" => 0x6F,
        "SPACE" => 0x20,
        "ENTER" => 0x0D,
        "TAB" => 0x09,
        "ESCAPE" => 0x1B,
        "BACKSPACE" => 0x08,
        "INSERT" => 0x2D,
        "DELETE" => 0x2E,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        "LEFT" => 0x25,
        "UP" => 0x26,
        "RIGHT" => 0x27,
        "DOWN" => 0x28,
        "PAUSE" => 0x13,
        "SCROLLLOCK" => 0x91,
        "PRINTSCREEN" => 0x2C,
        "MEDIAPLAYPAUSE" => 0xB3,
        "MEDIANEXT" => 0xB0,
        "MEDIAPREVIOUS" => 0xB1,
        "MEDIASTOP" => 0xB2,
        "VOLUMEMUTE" => 0xAD,
        "VOLUMEDOWN" => 0xAE,
        "VOLUMEUP" => 0xAF,
        // Mouse buttons: middle, back and forward (VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2).
        "MOUSE3" => 0x04,
        "MOUSE4" => 0x05,
        "MOUSE5" => 0x06,
        ";" => 0xBA,
        "=" => 0xBB,
        "," => 0xBC,
        "-" => 0xBD,
        "." => 0xBE,
        "/" => 0xBF,
        "`" => 0xC0,
        "[" => 0xDB,
        "\\" => 0xDC,
        "]" => 0xDD,
        "'" => 0xDE,
        _ => return None,
    })
}

/// Mouse buttons that can be bound, by name, with the key text the window gives their presses
/// (in the range Slint keeps for special keys, so text fields never type them).
pub const MOUSE_BUTTONS: [(&str, char); 3] = [
    ("Mouse3", '\u{F7E3}'),
    ("Mouse4", '\u{F7E4}'),
    ("Mouse5", '\u{F7E5}'),
];

/// The key names a mouse button (see [`MOUSE_BUTTONS`]).
pub fn is_mouse(name: &str) -> bool {
    MOUSE_BUTTONS
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case(name))
}

#[cfg(windows)]
pub use imp::HotkeyListener;

#[cfg(windows)]
impl GlobalHotkeys for HotkeyListener {
    fn register(&self, hotkeys: Vec<Hotkey>) {
        let failed = self.set(hotkeys.into_iter().map(|h| (h.id, h.chord)).collect());
        *self.failed.lock().unwrap_or_else(|e| e.into_inner()) = failed;
    }

    fn failed(&self) -> Vec<u32> {
        self.failed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn try_press(&self) -> Option<u32> {
        self.presses.try_recv().ok()
    }
}

#[cfg(windows)]
mod imp {
    use super::{is_mouse, key_vk};
    use crossbeam_channel::{Receiver, Sender};
    use estream_project::Chord;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
        MOD_WIN, RegisterHotKey, UnregisterHotKey, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, KillTimer, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetTimer,
        WM_APP, WM_HOTKEY, WM_QUIT, WM_TIMER, WM_USER,
    };

    enum Cmd {
        /// Replace all registrations; reply with the ids that couldn't be registered.
        Set(Vec<(u32, Chord)>, Sender<Vec<u32>>),
    }

    /// Owns the registrations on a dedicated thread (hotkeys belong to the registering thread).
    pub struct HotkeyListener {
        commands: Sender<Cmd>,
        thread_id: u32,
        thread: Option<std::thread::JoinHandle<()>>,
        /// Ids of pressed hotkeys.
        pub presses: Receiver<u32>,
        /// What the last registration couldn't register.
        pub(super) failed: std::sync::Mutex<Vec<u32>>,
    }

    const WM_COMMANDS: u32 = WM_APP + 1;

    impl HotkeyListener {
        pub fn start() -> Option<Self> {
            let (commands, rx) = crossbeam_channel::unbounded::<Cmd>();
            let (press_tx, presses) = crossbeam_channel::unbounded();
            let (ready_tx, ready_rx) = crossbeam_channel::bounded(1);
            let thread = std::thread::Builder::new()
                .name("estream-hotkeys".into())
                .spawn(move || run(rx, press_tx, ready_tx))
                .ok()?;
            let thread_id = ready_rx.recv().ok()?;
            Some(Self {
                commands,
                thread_id,
                thread: Some(thread),
                presses,
                failed: Default::default(),
            })
        }

        /// Registers exactly these hotkeys (ids are the caller's). Returns the ids another
        /// program already holds (or that name an unknown key).
        pub fn set(&self, hotkeys: Vec<(u32, Chord)>) -> Vec<u32> {
            let (reply, result) = crossbeam_channel::bounded(1);
            if self.commands.send(Cmd::Set(hotkeys, reply)).is_err() {
                return Vec::new();
            }
            // SAFETY: wakes the listener thread's message loop.
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_COMMANDS, WPARAM(0), LPARAM(0));
            }
            result
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap_or_default()
        }
    }

    impl Drop for HotkeyListener {
        fn drop(&mut self) {
            // SAFETY: asks the listener thread to leave its message loop.
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    fn modifiers(chord: &Chord) -> HOT_KEY_MODIFIERS {
        let mut m = MOD_NOREPEAT;
        if chord.ctrl {
            m |= MOD_CONTROL;
        }
        if chord.alt {
            m |= MOD_ALT;
        }
        if chord.shift {
            m |= MOD_SHIFT;
        }
        if chord.win {
            m |= MOD_WIN;
        }
        m
    }

    /// A hotkey on a mouse button. `RegisterHotKey` takes keyboard keys only, so these are
    /// watched by the button's state, which also leaves the click to the game.
    struct MouseHotkey {
        id: u32,
        chord: Chord,
        vk: i32,
        /// The button was down at the last look (a press fires once, when it goes down).
        down: bool,
    }

    /// How often mouse-button hotkeys are looked at, in milliseconds.
    const MOUSE_POLL_MS: u32 = 8;

    fn held(vk: i32) -> bool {
        // SAFETY: reads a key's state; no pointers involved.
        unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
    }

    /// Sends the mouse-button hotkeys that were just pressed with exactly their modifiers.
    fn poll_mouse(hotkeys: &mut [MouseHotkey], presses: &Sender<u32>) {
        let ctrl = held(VK_CONTROL.0 as i32);
        let alt = held(VK_MENU.0 as i32);
        let shift = held(VK_SHIFT.0 as i32);
        let win = held(VK_LWIN.0 as i32) || held(VK_RWIN.0 as i32);
        for h in hotkeys {
            let down = held(h.vk);
            let c = &h.chord;
            if down && !h.down && (c.ctrl, c.alt, c.shift, c.win) == (ctrl, alt, shift, win) {
                let _ = presses.send(h.id);
            }
            h.down = down;
        }
    }

    fn run(commands: Receiver<Cmd>, presses: Sender<u32>, ready: Sender<u32>) {
        let mut msg = MSG::default();
        // SAFETY: creates this thread's message queue before anyone posts to it.
        unsafe {
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
            let _ = ready.send(GetCurrentThreadId());
        }
        let mut registered: Vec<i32> = Vec::new();
        let mut mouse: Vec<MouseHotkey> = Vec::new();
        // The thread timer that wakes the loop to look at mouse buttons (0 = none).
        let mut timer = 0usize;
        // SAFETY: standard message loop on our own queue.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            match msg.message {
                WM_HOTKEY => {
                    let _ = presses.send(msg.wParam.0 as u32);
                }
                WM_TIMER => poll_mouse(&mut mouse, &presses),
                WM_COMMANDS => {
                    while let Ok(Cmd::Set(list, reply)) = commands.try_recv() {
                        for id in registered.drain(..) {
                            // SAFETY: releases a hotkey this thread registered.
                            unsafe {
                                let _ = UnregisterHotKey(None, id);
                            }
                        }
                        mouse.clear();
                        let mut failed = Vec::new();
                        for (id, chord) in list {
                            if is_mouse(&chord.key)
                                && let Some(vk) = key_vk(&chord.key)
                            {
                                let vk = vk as i32;
                                let down = held(vk);
                                mouse.push(MouseHotkey {
                                    id,
                                    chord,
                                    vk,
                                    down,
                                });
                                continue;
                            }
                            let ok = key_vk(&chord.key).is_some_and(|vk| {
                                // SAFETY: registers for this thread (no window).
                                unsafe { RegisterHotKey(None, id as i32, modifiers(&chord), vk) }
                                    .is_ok()
                            });
                            if ok {
                                registered.push(id as i32);
                            } else {
                                failed.push(id);
                            }
                        }
                        // SAFETY: a thread timer (no window): WM_TIMER comes to this queue.
                        unsafe {
                            if mouse.is_empty() && timer != 0 {
                                let _ = KillTimer(None, timer);
                                timer = 0;
                            } else if !mouse.is_empty() && timer == 0 {
                                timer = SetTimer(None, 0, MOUSE_POLL_MS, None);
                            }
                        }
                        let _ = reply.send(failed);
                    }
                }
                _ => {}
            }
        }
        for id in registered {
            // SAFETY: releases our hotkeys on the way out.
            unsafe {
                let _ = UnregisterHotKey(None, id);
            }
        }
    }
}

/// Key name for a Slint key event's text (`None` for modifier keys and unknown keys).
pub fn key_name_from_slint(text: &str) -> Option<String> {
    let c = text.chars().next()?;
    if text.chars().count() != 1 {
        return None;
    }
    // Mouse buttons, as the app passes their presses on (see [`MOUSE_BUTTONS`]).
    if let Some((name, _)) = MOUSE_BUTTONS.iter().find(|(_, t)| *t == c) {
        return Some((*name).into());
    }
    let name = match c as u32 {
        0xF704..=0xF71B => format!("F{}", c as u32 - 0xF704 + 1), // F1–F24
        0x0020 => "Space".into(),
        0x000A | 0x000D => "Enter".into(),
        0x0009 => "Tab".into(),
        0x0008 => "Backspace".into(),
        0x007F => "Delete".into(),
        0xF727 => "Insert".into(),
        0xF729 => "Home".into(),
        0xF72B => "End".into(),
        0xF72C => "PageUp".into(),
        0xF72D => "PageDown".into(),
        0xF700 => "Up".into(),
        0xF701 => "Down".into(),
        0xF702 => "Left".into(),
        0xF703 => "Right".into(),
        0xF730 => "Pause".into(),
        0xF72F => "ScrollLock".into(),
        // Modifiers, Escape and other control keys aren't bindable keys.
        0x0010..=0x0018 | 0x001B | 0xF700..=0xF8FF => return None,
        _ if c.is_ascii_alphanumeric() => c.to_ascii_uppercase().to_string(),
        _ if ";=,-./`[\\]'".contains(c) => c.to_string(),
        _ => return None,
    };
    key_vk(&name).map(|_| name)
}

/// The chord for a key press, if it names a bindable key.
pub fn chord_from_slint(
    text: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
) -> Option<Chord> {
    // Slint reports modifier keys pressed on their own as U+0010–U+0018 (Shift, Control,
    // Alt, AltGr, CapsLock, right Shift/Control, Meta): not a chord yet.
    let mut chars = text.chars();
    let first = chars.clone().next();
    if text.chars().count() == 1 && first.is_some_and(|c| (0x10..=0x18).contains(&(c as u32))) {
        return None;
    }
    // With Ctrl held, letters can arrive as control characters (Ctrl+A = U+0001).
    let key = match (chars.next(), chars.next()) {
        (Some(c), None) if ctrl && (1..=26).contains(&(c as u32)) => {
            ((b'A' + c as u8 - 1) as char).to_string()
        }
        _ => key_name_from_slint(text)?,
    };
    Some(Chord {
        ctrl,
        alt,
        shift,
        win,
        key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_map_to_virtual_keys() {
        assert_eq!(key_vk("A"), Some(0x41));
        assert_eq!(key_vk("a"), Some(0x41));
        assert_eq!(key_vk("7"), Some(0x37));
        assert_eq!(key_vk("F1"), Some(0x70));
        assert_eq!(key_vk("F24"), Some(0x87));
        assert_eq!(key_vk("F25"), None);
        assert_eq!(key_vk("Num5"), Some(0x65));
        assert_eq!(key_vk("PageDown"), Some(0x22));
        assert_eq!(key_vk("MediaPlayPause"), Some(0xB3));
        assert_eq!(key_vk("["), Some(0xDB));
        assert_eq!(key_vk("Nope"), None);
        assert_eq!(key_vk("Mouse4"), Some(0x05));
        assert!(is_mouse("mouse5") && !is_mouse("M"));
    }

    #[test]
    fn slint_keys_become_names() {
        assert_eq!(key_name_from_slint("a").as_deref(), Some("A"));
        assert_eq!(key_name_from_slint("\u{F70C}").as_deref(), Some("F9"));
        assert_eq!(key_name_from_slint(" ").as_deref(), Some("Space"));
        assert_eq!(key_name_from_slint("\u{F72C}").as_deref(), Some("PageUp"));
        assert_eq!(key_name_from_slint("\u{0010}"), None, "shift alone");
        assert_eq!(key_name_from_slint("\u{001B}"), None, "escape cancels");
        assert_eq!(key_name_from_slint("\u{F7E4}").as_deref(), Some("Mouse4"));
        assert_eq!(
            chord_from_slint("\u{F7E5}", false, false, true, false).map(|c| c.to_string()),
            Some("Shift+Mouse5".into())
        );
        let chord = chord_from_slint("\u{F70C}", true, false, true, false).unwrap();
        assert_eq!(chord.to_string(), "Ctrl+Shift+F9");
        // Holding Ctrl alone arrives as U+0011: not a chord (it used to read as Ctrl+Q).
        assert_eq!(chord_from_slint("\u{11}", true, false, false, false), None);
        assert_eq!(
            chord_from_slint("q", true, false, false, false).map(|c| c.to_string()),
            Some("Ctrl+Q".into())
        );
        assert_eq!(
            chord_from_slint("\u{b}", true, false, false, false).map(|c| c.to_string()),
            Some("Ctrl+K".into())
        );
    }
}
