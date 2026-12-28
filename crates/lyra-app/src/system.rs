//! The bits of Windows that no library covers.

use std::path::PathBuf;
use winit::window::Window;

/// Settings and lyrics live here.
pub fn data_dir() -> PathBuf {
    let base = if cfg!(windows) { std::env::var_os("APPDATA") } else { std::env::var_os("XDG_CONFIG_HOME") };
    base.map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(std::env::temp_dir)
        .join("Lyra")
}

#[cfg(windows)]
pub use win::*;
#[cfg(not(windows))]
pub use other::*;

#[cfg(windows)]
mod win {
    use super::*;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::core::{w, BOOL, HSTRING, PCWSTR};
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::Power::*;
    use windows::Win32::System::Registry::*;
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::System::SystemInformation::GetLocalTime;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::*;

    fn hwnd(w: &Window) -> Option<HWND> {
        match w.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
            _ => None,
        }
    }

    /// Makes a window something that floats over the desktop: never focused, never
    /// in Alt+Tab, not mistaken for a full-screen app, clicks falling through.
    ///
    /// Overlays keep away from winit's own `set_visible` and `set_cursor_hittest`:
    /// either one rewrites the whole style, and would undo what is done here.
    pub fn make_overlay(w: &Window, through: bool) {
        let Some(h) = hwnd(w) else { return };
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let float = (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST).0 as isize;
            let pass = (WS_EX_TRANSPARENT | WS_EX_LAYERED).0 as isize;
            let quiet = WS_EX_NOACTIVATE.0 as isize;
            let ex = if through { ex | float | pass } else { (ex | float) & !pass & !quiet };
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex);
            if through {
                let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
            } else {
                let _ = RemovePropW(h, w!("NonRudeHWND"));
            }
        }
        raise(w);
    }

    /// Back on top, without taking focus.
    pub fn raise(w: &Window) {
        if let Some(h) = hwnd(w) {
            unsafe {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
        }
    }

    /// Just beneath one window, and still above all the others.
    pub fn tuck(w: &Window, under: &Window) {
        if let (Some(h), Some(u)) = (hwnd(w), hwnd(under)) {
            unsafe {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
                // A window on top of all others cannot go under one that is not.
                let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
                let _ = SetWindowPos(h, Some(u), 0, 0, 0, 0, flags);
            }
        }
    }

    /// Shows or hides without touching focus.
    pub fn show(w: &Window, on: bool) {
        if let Some(h) = hwnd(w) {
            unsafe {
                let _ = ShowWindow(h, if on { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }

    /// Takes the keyboard, for the stage.
    pub fn focus(w: &Window) {
        if let Some(h) = hwnd(w) {
            unsafe {
                let _ = SetForegroundWindow(h);
            }
        }
    }

    pub fn pointer() -> Option<(i32, i32)> {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p) }.ok().map(|_| (p.x, p.y))
    }

    /// Pixels at the bottom of the window's screen taken by the taskbar.
    pub fn taskbar(w: &Window) -> f32 {
        let Some(h) = hwnd(w) else { return 0.0 };
        monitor(h).map_or(0.0, |m| (m.rcMonitor.bottom - m.rcWork.bottom) as f32)
    }

    fn monitor(h: HWND) -> Option<MONITORINFO> {
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m) }.as_bool().then_some(m)
    }

    /// The screen covered by a game, film or slideshow, as its top left corner.
    pub fn fullscreen_at() -> Option<(i32, i32)> {
        unsafe {
            let h = GetForegroundWindow();
            if h.is_invalid() || h == GetShellWindow() || h == GetDesktopWindow() {
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == std::process::id() {
                return None;
            }
            let mut name = [0u16; 64];
            let n = GetClassNameW(h, &mut name) as usize;
            let class = String::from_utf16_lossy(&name[..n]);
            if ["WorkerW", "Progman", "Shell_TrayWnd", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame", "ForegroundStaging"].contains(&class.as_str()) {
                return None;
            }
            // A maximised window with a title bar is not full screen.
            if GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 {
                return None;
            }
            let mut r = RECT::default();
            GetWindowRect(h, &mut r).ok()?;
            let m = monitor(h)?.rcMonitor;
            (r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom).then_some((m.left, m.top))
        }
    }

    pub fn keep_awake(on: bool) {
        let f = if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
        unsafe { SetThreadExecutionState(f) };
    }

    pub fn on_battery() -> bool {
        let mut s = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.ACLineStatus == 0
    }

    pub fn lock() {
        unsafe {
            let _ = LockWorkStation();
        }
    }

    /// Opens a folder, a link or an app. False when nothing could.
    pub fn open(what: &str) -> bool {
        let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) };
        r.0 as usize > 32
    }

    pub fn open_saver_settings() {
        unsafe {
            ShellExecuteW(None, w!("open"), w!("control.exe"), w!("desk.cpl,,@screensaver"), None, SW_SHOWNORMAL);
        }
    }

    pub struct Now {
        pub hour: u32,
        pub minute: u32,
        pub day: u32,
        pub month: u32,
        pub weekday: u32,
        pub half_day: bool,
    }

    pub fn now() -> Now {
        let t = unsafe { GetLocalTime() };
        let time = read_value(w!("Control Panel\\International"), w!("sShortTime")).unwrap_or_default();
        Now {
            hour: t.wHour as u32,
            minute: t.wMinute as u32,
            day: t.wDay as u32,
            month: t.wMonth as u32,
            weekday: t.wDayOfWeek as u32,
            half_day: !time.contains('H'),
        }
    }

    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const DESKTOP: PCWSTR = w!("Control Panel\\Desktop");

    fn read_value(key: PCWSTR, name: PCWSTR) -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut len)) };
        r.is_ok().then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
    }

    fn write_value(key: PCWSTR, name: PCWSTR, value: Option<&str>) -> bool {
        unsafe {
            match value {
                Some(v) => {
                    let wide: Vec<u16> = v.encode_utf16().chain([0]).collect();
                    RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(wide.as_ptr() as _), (wide.len() * 2) as u32).is_ok()
                }
                None => RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name).is_ok(),
            }
        }
    }

    /// Starts Lyra with Windows, in the tray.
    pub fn start_with_windows(on: bool) -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        let line = format!("\"{}\" --tray", exe.display());
        write_value(RUN, w!("Lyra"), on.then_some(line.as_str())) || !on
    }

    /// Windows runs screen savers from a .scr file, which is this program renamed.
    pub fn set_screensaver(on: bool, data: &std::path::Path) -> Result<(), String> {
        let scr = data.join("Lyra.scr");
        // Whatever was set before is put back when this is turned off.
        let old = data.join("previous-screensaver.txt");
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
            std::fs::copy(exe, &scr).map_err(|e| e.to_string())?;
            if !is_screensaver() {
                let _ = std::fs::write(&old, read_value(DESKTOP, w!("SCRNSAVE.EXE")).unwrap_or_default());
            }
            write_value(DESKTOP, w!("SCRNSAVE.EXE"), Some(&scr.to_string_lossy()));
        } else {
            let before = std::fs::read_to_string(&old).ok().filter(|s| !s.trim().is_empty());
            write_value(DESKTOP, w!("SCRNSAVE.EXE"), before.as_deref());
            let _ = std::fs::remove_file(&old);
        }
        let active = is_screensaver() || read_value(DESKTOP, w!("SCRNSAVE.EXE")).is_some();
        unsafe {
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, active as u32, None, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
        }
        Ok(())
    }

    pub fn saver_running() -> bool {
        let mut on = BOOL(0);
        let ask = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        unsafe { SystemParametersInfoW(SPI_GETSCREENSAVERRUNNING, 0, Some(&mut on as *mut _ as _), ask) }.is_ok() && on.as_bool()
    }

    pub fn is_screensaver() -> bool {
        read_value(DESKTOP, w!("SCRNSAVE.EXE")).is_some_and(|v| v.ends_with("Lyra.scr"))
    }

    /// Ours if this is the first Lyra. A second one asks the first to show itself.
    pub fn first_instance(show: impl Fn() + Send + 'static) -> bool {
        unsafe {
            let Ok(event) = CreateEventW(None, false, false, w!("Local\\LyraShow")) else { return true };
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = SetEvent(event);
                return false;
            }
            let event = event.0 as usize;
            std::thread::spawn(move || {
                while WaitForSingleObject(HANDLE(event as _), INFINITE) == WAIT_OBJECT_0 {
                    show();
                }
            });
        }
        true
    }

    /// Keeps the title bar dark, whatever the system theme.
    pub fn dark_title(w: &Window) {
        use windows::Win32::Graphics::Dwm::*;
        let Some(h) = hwnd(w) else { return };
        let on = BOOL(1);
        let black = COLORREF(0x000b_0a0a);
        unsafe {
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &black as *const _ as _, 4);
        }
    }

    pub fn message(text: &str) {
        unsafe {
            MessageBoxW(None, &HSTRING::from(text), w!("Lyra"), MB_OK | MB_ICONINFORMATION);
        }
    }
}

/// Enough of the same to run the app on other systems while working on it.
#[cfg(not(windows))]
mod other {
    use super::*;
    pub struct Now {
        pub hour: u32,
        pub minute: u32,
        pub day: u32,
        pub month: u32,
        pub weekday: u32,
        pub half_day: bool,
    }
    pub fn make_overlay(w: &Window, through: bool) {
        let _ = w.set_cursor_hittest(!through);
    }
    pub fn raise(_: &Window) {}
    pub fn tuck(_: &Window, _: &Window) {}
    pub fn show(w: &Window, on: bool) {
        w.set_visible(on);
    }
    pub fn focus(w: &Window) {
        w.focus_window();
    }
    pub fn pointer() -> Option<(i32, i32)> {
        None
    }
    pub fn taskbar(_: &Window) -> f32 {
        0.0
    }
    pub fn fullscreen_at() -> Option<(i32, i32)> {
        None
    }
    pub fn keep_awake(_: bool) {}
    pub fn on_battery() -> bool {
        false
    }
    pub fn lock() {}
    pub fn open(_: &str) -> bool {
        false
    }
    pub fn open_saver_settings() {}
    pub fn now() -> Now {
        Now { hour: 13, minute: 32, day: 22, month: 12, weekday: 2, half_day: true }
    }
    pub fn start_with_windows(_: bool) -> bool {
        true
    }
    pub fn set_screensaver(_: bool, _: &std::path::Path) -> Result<(), String> {
        Err("Screen savers are a Windows feature.".into())
    }
    pub fn is_screensaver() -> bool {
        false
    }
    pub fn saver_running() -> bool {
        false
    }
    pub fn first_instance(_: impl Fn() + Send + 'static) -> bool {
        true
    }
    pub fn dark_title(_: &Window) {}
    pub fn message(text: &str) {
        eprintln!("{text}");
    }
}

/// "1:32" and "Tue Dec 22".
pub fn clock() -> (String, String) {
    let n = now();
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let hour = if n.half_day { (n.hour + 11) % 12 + 1 } else { n.hour };
    let month = MONTHS[(n.month as usize + 11) % 12];
    (format!("{hour}:{:02}", n.minute), format!("{} {month} {}", DAYS[n.weekday as usize % 7], n.day))
}
