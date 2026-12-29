//! The bits of Windows that no library covers.

use lyra_engine::stage::Time;
use std::path::PathBuf;
use winit::window::Window;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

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
    use std::cell::Cell;
    use std::time::{Duration, Instant};
    use windows::core::{w, BOOL, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Power::*;
    use windows::Win32::System::Registry::*;
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::System::SystemInformation::GetLocalTime;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, ShellExecuteW, Shell_NotifyIconW, NIM_DELETE, NOTIFYICONDATAW, SIGDN_FILESYSPATH,
    };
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
    ///
    /// Whoever calls this puts the window in its place afterwards.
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
            let _ = SetWindowPos(h, None, 0, 0, 0, 0, STAY | SWP_NOZORDER | SWP_FRAMECHANGED);
        }
    }

    /// Changes only what is in front of what.
    const STAY: SET_WINDOW_POS_FLAGS =
        SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0 | SWP_NOOWNERZORDER.0);

    /// In front of every other window, without taking focus. The taskbar can stay in front of it.
    pub fn raise(w: &Window, behind_taskbar: bool) {
        let Some(h) = hwnd(w) else { return };
        let topmost = |h: HWND| unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
        // While a full-screen app is open the taskbar is an ordinary window.
        let bar = if behind_taskbar { taskbar_near(h).filter(|b| topmost(*b)) } else { None };
        unsafe {
            if let Some(bar) = bar {
                // One that is not among the topmost would land just beneath them all.
                if !topmost(h) {
                    let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, STAY);
                }
                // Already there; saying so again would make both flicker.
                if GetWindow(bar, GW_HWNDNEXT).ok() == Some(h) {
                    return;
                }
                if SetWindowPos(h, Some(bar), 0, 0, 0, 0, STAY).is_ok() {
                    return;
                }
            }
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, STAY);
        }
    }

    /// The taskbar on the same display as a window.
    fn taskbar_near(h: HWND) -> Option<HWND> {
        unsafe {
            let here = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
            let on = |b: &HWND| IsWindowVisible(*b).as_bool() && MonitorFromWindow(*b, MONITOR_DEFAULTTONEAREST) == here;
            if let Some(b) = FindWindowW(w!("Shell_TrayWnd"), None).ok().filter(on) {
                return Some(b);
            }
            let mut last = None;
            while let Ok(b) = FindWindowExW(None, last, w!("Shell_SecondaryTrayWnd"), None) {
                if on(&b) {
                    return Some(b);
                }
                last = Some(b);
            }
            None
        }
    }

    /// Just beneath one window, and still above all the others.
    pub fn tuck(w: &Window, under: &Window) {
        if let (Some(h), Some(u)) = (hwnd(w), hwnd(under)) {
            unsafe {
                // A window on top of all others cannot go under one that is not.
                let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, STAY);
                let _ = SetWindowPos(h, Some(u), 0, 0, 0, 0, STAY);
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

    /// Whether this is the window in use. Nothing while the Start menu, the window switcher
    /// or another passing part of Windows is.
    pub fn in_use(w: &Window) -> Option<bool> {
        const PASSING: [&str; 10] = [
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "Windows.UI.Core.CoreWindow",
            "XamlExplorerHostIslandWindow",
            "MultitaskingViewFrame",
            "TaskSwitcherWnd",
            "ForegroundStaging",
            "ControlCenterWindow",
            "TopLevelWindowForOverflowXamlIsland",
            "NotifyIconOverflowWindow",
        ];
        let front = unsafe { GetForegroundWindow() };
        if front.is_invalid() || PASSING.contains(&class(front).as_str()) {
            return None;
        }
        Some(hwnd(w) == Some(front))
    }

    fn class(h: HWND) -> String {
        let mut name = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut name) } as usize;
        String::from_utf16_lossy(&name[..n])
    }

    pub fn pointer() -> Option<(i32, i32)> {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p) }.ok().map(|_| (p.x, p.y))
    }

    /// Pixels taken by the taskbar on each side of the window's display: left, top, right, bottom.
    pub fn taskbar(w: &Window) -> [f32; 4] {
        let Some(m) = hwnd(w).and_then(monitor) else { return [0.0; 4] };
        let (all, free) = (m.rcMonitor, m.rcWork);
        [free.left - all.left, free.top - all.top, all.right - free.right, all.bottom - free.bottom].map(|v| v.max(0) as f32)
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
            if ["WorkerW", "Progman", "Shell_TrayWnd", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame", "ForegroundStaging"].contains(&class(h).as_str()) {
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

    pub fn now() -> Time {
        thread_local!(static HABITS: Cell<Option<(Instant, bool, bool)>> = const { Cell::new(None) });
        // How the listener writes times and dates, looked up again now and then.
        let known = HABITS.get().filter(|h| h.0.elapsed() < Duration::from_secs(10));
        let (_, twelve, month_first) = known.unwrap_or_else(|| {
            let read = |name| read_value(w!("Control Panel\\International"), name).unwrap_or_default();
            let (time, date) = (read(w!("sShortTime")), read(w!("sShortDate")));
            let new = (Instant::now(), !time.contains('H'), date.find('M') < date.find('d'));
            HABITS.set(Some(new));
            new
        });
        let t = unsafe { GetLocalTime() };
        Time {
            hour: t.wHour as u32,
            minute: t.wMinute as u32,
            second: t.wSecond as f32 + t.wMilliseconds as f32 / 1000.0,
            day: t.wDay as u32,
            month: t.wMonth as u32,
            weekday: t.wDayOfWeek as u32,
            twelve,
            month_first,
        }
    }

    /// Lets the listener choose a picture. The answer comes from another thread.
    pub fn choose_picture(owner: &Window, done: impl FnOnce(PathBuf) + Send + 'static) {
        let owner = hwnd(owner).map(|h| h.0 as usize);
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let ask = || -> windows::core::Result<PathBuf> {
                let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                let kinds = COMDLG_FILTERSPEC { pszName: w!("Pictures"), pszSpec: w!("*.jpg;*.jpeg;*.png;*.webp;*.bmp") };
                dialog.SetFileTypes(&[kinds])?;
                dialog.SetTitle(w!("A picture for the stage"))?;
                dialog.Show(owner.map(|h| HWND(h as _)))?;
                let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = String::from_utf16_lossy(name.as_wide());
                CoTaskMemFree(Some(name.0 as _));
                Ok(path.into())
            };
            let chosen = ask();
            CoUninitialize();
            if let Ok(path) = chosen {
                done(path);
            }
        });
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

    fn start_line(exe: &std::path::Path) -> String {
        format!("\"{}\" --tray", exe.display())
    }

    /// Starts Lyra with Windows, in the tray.
    pub fn start_with_windows(on: bool) -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        write_value(RUN, w!("Lyra"), on.then_some(start_line(&exe).as_str())) || !on
    }

    /// Windows still knows Lyra by the place and the version it had when these were turned on.
    pub fn catch_up(data: &std::path::Path) {
        let Ok(exe) = std::env::current_exe() else { return };
        if exe.extension().is_some_and(|x| x.eq_ignore_ascii_case("scr")) {
            return;
        }
        let line = start_line(&exe);
        if read_value(RUN, w!("Lyra")).is_some_and(|old| old != line) {
            write_value(RUN, w!("Lyra"), Some(&line));
        }
        // A copy keeps the time of the original.
        let about = |p: &std::path::Path| std::fs::metadata(p).ok().map(|m| (m.len(), m.modified().ok()));
        let scr = data.join("Lyra.scr");
        if is_screensaver() && about(&scr) != about(&exe) {
            let _ = std::fs::copy(&exe, &scr);
        }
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

    /// Set off to make the Lyra that is running show itself, or leave.
    const SHOW: PCWSTR = w!("Local\\LyraShow");
    const LEAVE: PCWSTR = w!("Local\\LyraLeave");

    /// Ours if this is the only Lyra. An older one makes way for it, and any other shows itself
    /// instead.
    pub fn first_instance(show: impl Fn() + Send + 'static, leave: impl Fn() + Send + 'static) -> bool {
        unsafe {
            let Ok(shown) = CreateEventW(None, false, false, SHOW) else { return true };
            if GetLastError() == ERROR_ALREADY_EXISTS && !replace_older() {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = SetEvent(shown);
                return false;
            }
            when(shown, show);
            if let Ok(asked) = CreateEventW(None, false, false, LEAVE) {
                when(asked, leave);
            }
        }
        true
    }

    /// Calls `f`, on a thread of its own, whenever `event` is set off.
    fn when(event: HANDLE, f: impl Fn() + Send + 'static) {
        let event = event.0 as usize;
        std::thread::spawn(move || {
            while unsafe { WaitForSingleObject(HANDLE(event as _), INFINITE) } == WAIT_OBJECT_0 {
                f();
            }
        });
    }

    /// Ends a Lyra that is older than this one. False if there is none.
    fn replace_older() -> bool {
        let ours: Vec<u16> = VERSION.split('.').map(|n| n.parse().unwrap_or(0)).collect();
        let may = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE;
        windows_of(w!("LyraWindow")).into_iter().any(|(_, id)| unsafe {
            let Ok(process) = OpenProcess(may, false, id) else { return false };
            let mut name = [0u16; 1024];
            let mut len = name.len() as u32;
            let named = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut len).is_ok();
            let path = String::from_utf16_lossy(&name[..len as usize]);
            // The screen saver is in nobody's way.
            let older = named && !path.to_lowercase().ends_with(".scr") && version_of(&path).is_some_and(|v| v[..] < ours[..]);
            if older {
                end(process, id);
            }
            let _ = CloseHandle(process);
            older
        })
    }

    /// Asks a Lyra to leave. One from before 0.4.1 does not know how to, and is ended.
    unsafe fn end(process: HANDLE, id: u32) {
        let asked = OpenEventW(EVENT_MODIFY_STATE, false, LEAVE).is_ok_and(|e| SetEvent(e).is_ok() & CloseHandle(e).is_ok());
        if asked && WaitForSingleObject(process, 4000) == WAIT_OBJECT_0 {
            return;
        }
        let icons: Vec<HWND> = windows_of(w!("tray_icon_app")).into_iter().filter(|w| w.1 == id).map(|w| w.0).collect();
        let _ = TerminateProcess(process, 1);
        WaitForSingleObject(process, 4000);
        // Windows would leave its icon next to the clock until the pointer comes by.
        for (window, icon) in icons.iter().flat_map(|w| (1..=4).map(move |i| (*w, i))) {
            let gone = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: icon, ..Default::default() };
            let _ = Shell_NotifyIconW(NIM_DELETE, &gone);
        }
    }

    /// Every window of a kind, and the process it belongs to.
    fn windows_of(class: PCWSTR) -> Vec<(HWND, u32)> {
        let mut list: Vec<(HWND, u32)> = Vec::new();
        while let Ok(next) = unsafe { FindWindowExW(None, list.last().map(|l| l.0), class, None) } {
            let mut id = 0;
            unsafe { GetWindowThreadProcessId(next, Some(&mut id)) };
            list.push((next, id));
        }
        list
    }

    /// The version that is written on a program.
    fn version_of(path: &str) -> Option<[u16; 3]> {
        let path = HSTRING::from(path);
        unsafe {
            let size = GetFileVersionInfoSizeW(&path, None);
            // Eight bytes at a time, so that what is in it can be read where it is.
            let mut all = vec![0u64; size.div_ceil(8) as usize];
            GetFileVersionInfoW(&path, None, size, all.as_mut_ptr() as _).ok()?;
            let (mut at, mut len) = (std::ptr::null_mut(), 0);
            if !VerQueryValueW(all.as_ptr() as _, w!("\\"), &mut at, &mut len).as_bool() {
                return None;
            }
            let v = (at as *const VS_FIXEDFILEINFO).as_ref()?;
            Some([(v.dwFileVersionMS >> 16) as u16, v.dwFileVersionMS as u16, (v.dwFileVersionLS >> 16) as u16])
        }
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
    pub fn make_overlay(w: &Window, through: bool) {
        let _ = w.set_cursor_hittest(!through);
    }
    pub fn raise(_: &Window, _: bool) {}
    pub fn tuck(_: &Window, _: &Window) {}
    pub fn show(w: &Window, on: bool) {
        w.set_visible(on);
    }
    pub fn focus(w: &Window) {
        w.focus_window();
    }
    pub fn in_use(_: &Window) -> Option<bool> {
        None
    }
    pub fn pointer() -> Option<(i32, i32)> {
        None
    }
    pub fn taskbar(_: &Window) -> [f32; 4] {
        [0.0; 4]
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
    /// Always the same day, and starting at the same time, so that pictures can be compared.
    pub fn now() -> Time {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let all = 32.0 * 60.0 + 20.0 + START.get_or_init(std::time::Instant::now).elapsed().as_secs_f32();
        let (minutes, second) = ((all / 60.0) as u32, all % 60.0);
        let hour = (13 + minutes / 60) % 24;
        Time { hour, minute: minutes % 60, second, day: 22, month: 12, weekday: 2, twelve: true, month_first: true }
    }
    pub fn choose_picture(_: &Window, _: impl FnOnce(PathBuf) + Send + 'static) {}
    pub fn start_with_windows(_: bool) -> bool {
        true
    }
    pub fn catch_up(_: &std::path::Path) {}
    pub fn set_screensaver(_: bool, _: &std::path::Path) -> Result<(), String> {
        Err("Screen savers are a Windows feature.".into())
    }
    pub fn is_screensaver() -> bool {
        false
    }
    pub fn saver_running() -> bool {
        false
    }
    pub fn first_instance(_: impl Fn() + Send + 'static, _: impl Fn() + Send + 'static) -> bool {
        true
    }
    pub fn dark_title(_: &Window) {}
    pub fn message(text: &str) {
        eprintln!("{text}");
    }
}
