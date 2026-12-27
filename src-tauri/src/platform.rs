//! What Windows can tell any ordinary program: which window is in front, which program owns
//! it, and how long since the last input.
//!
//! Read-only calls, the same ones Task Manager relies on. This file must never gain hooks,
//! injection, memory reads, window titles, key contents, screenshots or admin rights.

use std::sync::atomic::{AtomicBool, Ordering};

/// The program that owns the window in front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foreground {
    /// Full exe path, or just the exe name when Windows would not give the path.
    pub path: String,
    /// Exe file name.
    pub exe: String,
    /// The window covers exactly one whole monitor.
    pub fullscreen: bool,
    /// It plays a video with sound, also when that does not fill the screen.
    pub playing: bool,
    /// Only when this app's own window is in front: the path of the app used before it, if
    /// that still has a window open.
    pub behind: Option<String>,
}

/// Window edges in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edges {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Whether a window fills its monitor. A maximized window reaches about 8 px past the
/// monitor on every side, so only near-exact matches count as fullscreen.
pub fn fills_monitor(window: Edges, monitor: Edges) -> bool {
    let close = |a: i32, b: i32| (a - b).abs() <= 2;
    close(window.left, monitor.left)
        && close(window.top, monitor.top)
        && close(window.right, monitor.right)
        && close(window.bottom, monitor.bottom)
}

/// Parts of Windows itself that take the foreground without being an app in use.
pub fn is_shell_exe(exe: &str) -> bool {
    [
        "lockapp.exe",
        "logonui.exe",
        "startmenuexperiencehost.exe",
        "searchhost.exe",
        "shellexperiencehost.exe",
    ]
    .contains(&exe.to_lowercase().as_str())
}

/// Whether a window of explorer.exe shows files. Its other windows are parts of Windows, such as
/// the taskbar, the menu of hidden icons next to the clock and the Alt+Tab view.
#[cfg_attr(not(windows), allow(dead_code))]
fn shows_files(class: &str) -> bool {
    ["CabinetWClass", "ExploreWClass", "OperationStatusWindow", "#32770"].contains(&class)
}

/// Kept up to date by `watch_screen`.
static SCREEN_ON: AtomicBool = AtomicBool::new(true);

/// Whether the screen is on (or dimmed), as far as Windows knows.
pub fn screen_on() -> bool {
    SCREEN_ON.load(Ordering::Relaxed)
}

/// Width and height of the icons from `file_icon`.
pub const ICON_SIZE: i32 = 48;

/// Turns the pixels of a Windows icon into what a web page draws: red before blue. Old icons
/// have no transparency of their own, only a mask that is white where nothing is drawn.
#[cfg_attr(not(windows), allow(dead_code))]
fn icon_to_rgba(mut pixels: Vec<u8>, mask: &[u8]) -> Vec<u8> {
    let has_alpha = pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    for (i, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        p.swap(0, 2);
        if !has_alpha {
            p[3] = if mask.get(i * 4).is_some_and(|&m| m != 0) { 0 } else { 255 };
        }
    }
    pixels
}

/// File name part of a Windows path.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

#[cfg(windows)]
pub use win::{
    Input, Player, Watcher, colour_title_bar, file_description, file_icon, running_exes,
    watch_screen,
};

#[cfg(windows)]
mod win {
    use std::collections::HashSet;
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT};
    use windows::Win32::Graphics::Dwm::{
        DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DwmSetWindowAttribute,
    };
    use windows::Win32::Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
        GetMonitorInfoW, HBITMAP, HDC, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow,
        ReleaseDC,
    };
    use windows::Win32::Media::Audio::{
        AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
        IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
    };
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Power::{
        CallNtPowerInformation, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, ES_DISPLAY_REQUIRED,
        POWERBROADCAST_SETTING, PowerSettingRegisterNotification, SystemExecutionState,
    };
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::Input::XboxController::{XINPUT_GAMEPAD, XINPUT_STATE, XInputGetState};
    use windows::Win32::UI::Shell::SHDefExtractIconW;
    use windows::Win32::UI::WindowsAndMessaging::{
        DEVICE_NOTIFY_CALLBACK, DestroyIcon, FindWindowExW, GetClassNameW, GetForegroundWindow,
        GetIconInfo, GetWindowRect, GetWindowThreadProcessId, HICON, ICONINFO, IsWindowVisible,
    };
    use windows::core::{HSTRING, Interface, PWSTR, w};

    use crate::categories::OWN_EXE;

    use super::{
        Edges, Foreground, ICON_SIZE, file_name, fills_monitor, icon_to_rgba, is_shell_exe,
        shows_files,
    };

    /// Remembers the program behind the window in front, so a program is only asked about
    /// when the window changes, not every second.
    #[derive(Default)]
    pub struct Watcher {
        last: Option<(isize, u32, String)>,
        /// The last few windows in use, newest last.
        pub(super) used: Vec<(isize, u32, String)>,
    }

    /// How many windows are remembered as used before.
    const USED: usize = 8;

    impl Watcher {
        /// The app in front, or `None` on the lock screen, the bare desktop or the taskbar.
        pub fn foreground(&mut self) -> Option<Foreground> {
            // SAFETY: takes no arguments; a null result is handled below.
            let hwnd = unsafe { GetForegroundWindow() };
            if hwnd.0.is_null() {
                return None;
            }
            let window = hwnd.0 as isize;
            let pid = window_pid(hwnd)?;
            let path = match &self.last {
                Some((w, p, path)) if (*w, *p) == (window, pid) => path.clone(),
                _ => {
                    let (path, keep) = app_path(hwnd, pid)?;
                    if keep {
                        self.last = Some((window, pid, path.clone()));
                    }
                    path
                }
            };
            let mut seen = describe(hwnd, path)?;
            if seen.exe.eq_ignore_ascii_case(OWN_EXE) {
                seen.behind = self.behind();
            } else if self.used.last().is_none_or(|u| u.0 != window || u.2 != seen.path) {
                self.used.retain(|u| u.0 != window);
                if self.used.len() == USED {
                    self.used.remove(0);
                }
                self.used.push((window, pid, seen.path.clone()));
            }
            Some(seen)
        }

        /// The app used last that still has its window, minimized or not.
        pub(super) fn behind(&mut self) -> Option<String> {
            self.used.retain(|(window, pid, _)| {
                let hwnd = HWND(*window as *mut c_void);
                // SAFETY: only asks about a handle, which may be of a window long gone.
                unsafe { IsWindowVisible(hwnd) }.as_bool() && window_pid(hwnd) == Some(*pid)
            });
            self.used.last().map(|u| u.2.clone())
        }
    }

    /// Exe path of the app that owns a window, and whether it can be remembered.
    fn app_path(hwnd: HWND, pid: u32) -> Option<(String, bool)> {
        let path = process_path(pid)?;
        if file_name(&path).eq_ignore_ascii_case("explorer.exe") && !shows_files(&class_name(hwnd))
        {
            return None;
        }
        if file_name(&path).eq_ignore_ascii_case("ApplicationFrameHost.exe") {
            // Store apps are drawn inside a shared host window; the real app owns the child,
            // which can change while the host window stays.
            return Some((process_path(hosted_pid(hwnd)?)?, false));
        }
        Some((path, true))
    }

    fn describe(hwnd: HWND, path: String) -> Option<Foreground> {
        let exe = file_name(&path).to_string();
        if is_shell_exe(&exe) {
            return None;
        }
        Some(Foreground {
            exe,
            path,
            fullscreen: is_fullscreen(hwnd),
            playing: false,
            behind: None,
        })
    }

    fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        // SAFETY: the buffer outlives the call and its length is passed with the slice.
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        String::from_utf16_lossy(&buf[..len.max(0) as usize])
    }

    fn window_pid(hwnd: HWND) -> Option<u32> {
        let mut pid = 0u32;
        // SAFETY: `pid` is a valid out pointer for the duration of the call.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        (pid != 0).then_some(pid)
    }

    fn hosted_pid(frame: HWND) -> Option<u32> {
        // SAFETY: looks up a child window by class; no memory is shared.
        let child =
            unsafe { FindWindowExW(Some(frame), None, w!("Windows.UI.Core.CoreWindow"), None) };
        window_pid(child.ok()?)
    }

    /// Exe path of a process; only the exe name when Windows denies the path.
    fn process_path(pid: u32) -> Option<String> {
        query_path(pid).or_else(|| snapshot_exe(pid))
    }

    fn query_path(pid: u32) -> Option<String> {
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        // SAFETY: the weakest access right there is; the handle is closed right after use and
        // `len` carries the buffer size.
        let result = unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let result = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(process);
            result
        };
        result.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }

    fn snapshot_exe(pid: u32) -> Option<String> {
        each_process(|id, exe| (id == pid).then_some(exe))
    }

    /// Ask Windows to say when the screen turns on or off, starting with how it is now. If
    /// Windows refuses, the screen counts as on.
    pub fn watch_screen() {
        // Windows may use these for as long as the app runs, so they are never freed.
        let request = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(screen_changed),
            Context: std::ptr::null_mut(),
        }));
        let mut registration = std::ptr::null_mut();
        // SAFETY: the request lives forever, and the callback only touches an atomic.
        let _ = unsafe {
            PowerSettingRegisterNotification(
                &GUID_CONSOLE_DISPLAY_STATE,
                DEVICE_NOTIFY_CALLBACK,
                HANDLE((&raw mut *request).cast()),
                &mut registration,
            )
        };
    }

    unsafe extern "system" fn screen_changed(
        _context: *const c_void,
        _kind: u32,
        setting: *const c_void,
    ) -> u32 {
        if !setting.is_null() {
            // SAFETY: Windows passes a POWERBROADCAST_SETTING for the setting registered above,
            // whose data is a number: 0 is off, 1 on, 2 dimmed. Little-endian, so its first
            // byte is enough.
            let state =
                unsafe { (&raw const (*setting.cast::<POWERBROADCAST_SETTING>()).Data[0]).read() };
            super::SCREEN_ON.store(state != 0, std::sync::atomic::Ordering::Relaxed);
        }
        0
    }

    /// Colour the title bar of our own window (`0xRRGGBB`). Windows 10 cannot do this and
    /// keeps its normal title bar.
    pub fn colour_title_bar(hwnd: *mut c_void, bar: u32, ink: u32) {
        for (what, rgb) in [(DWMWA_CAPTION_COLOR, bar), (DWMWA_TEXT_COLOR, ink)] {
            // Windows wants 0xBBGGRR.
            let colour = rgb.swap_bytes() >> 8;
            // SAFETY: the attribute is a u32 that lives through the call, with its true size.
            let _ =
                unsafe { DwmSetWindowAttribute(HWND(hwnd), what, (&raw const colour).cast(), 4) };
        }
    }

    /// Lower-case exe names of everything that runs, from the public process list. No program
    /// is opened for this.
    pub fn running_exes() -> HashSet<String> {
        let mut names = HashSet::new();
        each_process(|_, exe| {
            names.insert(exe.to_lowercase());
            None::<()>
        });
        names
    }

    /// Go through the public process list until `look` returns something.
    fn each_process<T>(mut look: impl FnMut(u32, String) -> Option<T>) -> Option<T> {
        let mut entry =
            PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        // SAFETY: `entry` has its size set as required and the snapshot handle is closed.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
            let mut found = None;
            let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
            while more && found.is_none() {
                let name = entry.szExeFile;
                let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                found = look(entry.th32ProcessID, String::from_utf16_lossy(&name[..len]));
                more = Process32NextW(snapshot, &mut entry).is_ok();
            }
            let _ = CloseHandle(snapshot);
            found
        }
    }

    fn is_fullscreen(hwnd: HWND) -> bool {
        let edges = |r: RECT| Edges { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
        let mut window = RECT::default();
        let mut info =
            MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: valid out pointers; `cbSize` is set as required.
        unsafe {
            if GetWindowRect(hwnd, &mut window).is_err() {
                return false;
            }
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return false;
            }
        }
        fills_monitor(edges(window), edges(info.rcMonitor))
    }

    /// The program's own display name ("Google Chrome") from its file details.
    pub fn file_description(path: &str) -> Option<String> {
        let file = HSTRING::from(path);
        // SAFETY: the buffer has the size Windows asked for and outlives every pointer that
        // VerQueryValueW returns into it.
        unsafe {
            let size = GetFileVersionInfoSizeW(&file, None);
            if size == 0 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).ok()?;

            let mut languages = Vec::new();
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let mut len = 0u32;
            let table = w!("\\VarFileInfo\\Translation");
            if VerQueryValueW(data.as_ptr().cast(), table, &mut ptr, &mut len).as_bool() && len >= 4
            {
                let pair = ptr.cast::<u16>();
                languages.push((pair.read_unaligned(), pair.add(1).read_unaligned()));
            }
            languages.extend([(0x0409, 0x04B0), (0x0409, 0x04E4), (0, 0x04B0)]);

            for (lang, codepage) in languages {
                let query = HSTRING::from(format!(
                    "\\StringFileInfo\\{lang:04x}{codepage:04x}\\FileDescription"
                ));
                if VerQueryValueW(data.as_ptr().cast(), &query, &mut ptr, &mut len).as_bool()
                    && len > 0
                {
                    let text = std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize);
                    let text = String::from_utf16_lossy(text);
                    let text = text.trim_matches(['\0', ' ']);
                    if !text.is_empty() {
                        return Some(text.to_string());
                    }
                }
            }
            None
        }
    }

    /// A program's icon as `ICON_SIZE` squared RGBA pixels, read from its file on disk like
    /// File Explorer does. The running program is not involved.
    pub fn file_icon(path: &str) -> Option<Vec<u8>> {
        // Without a folder Windows would go looking for any file with this name.
        if !path.contains('\\') {
            return None;
        }
        let mut icon = HICON::default();
        let mut info = ICONINFO::default();
        // SAFETY: valid out pointers; the icon, both bitmaps and the screen handle are
        // released on every path after they were obtained.
        unsafe {
            let size = ICON_SIZE as u32;
            let _ = SHDefExtractIconW(&HSTRING::from(path), 0, 0, Some(&mut icon), None, size);
            if icon.is_invalid() {
                return None;
            }
            let read = GetIconInfo(icon, &mut info);
            let _ = DestroyIcon(icon);
            read.ok()?;
            let screen = GetDC(None);
            let pixels = bitmap_pixels(screen, info.hbmColor);
            let mask = bitmap_pixels(screen, info.hbmMask);
            ReleaseDC(None, screen);
            let _ = DeleteObject(info.hbmColor.into());
            let _ = DeleteObject(info.hbmMask.into());
            Some(icon_to_rgba(pixels?, &mask?))
        }
    }

    /// Pixels of a bitmap, top row first, 4 bytes each (blue, green, red, transparency).
    fn bitmap_pixels(screen: HDC, bitmap: HBITMAP) -> Option<Vec<u8>> {
        if bitmap.is_invalid() {
            return None;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: ICON_SIZE,
                biHeight: -ICON_SIZE, // negative: top row first
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (ICON_SIZE * ICON_SIZE * 4) as usize];
        // SAFETY: the buffer holds exactly the size and format described in `info`.
        let rows = unsafe {
            GetDIBits(
                screen,
                bitmap,
                0,
                ICON_SIZE as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            )
        };
        (rows == ICON_SIZE).then_some(pixels)
    }

    /// Notices a video playing in the app in front, so watching one is not taken for being away.
    /// It never learns what is playing.
    #[derive(Default)]
    pub struct Player {
        com: bool,
        checked: Option<(Instant, String, bool)>,
    }

    impl Player {
        /// Whether `exe` plays a video. Only looks once there was no input for a while, and
        /// then every few seconds.
        pub fn playing(&mut self, exe: &str, idle_secs: u64) -> bool {
            if idle_secs < 20 {
                self.checked = None;
                return false;
            }
            if let Some((at, of, playing)) = &self.checked
                && of == exe
                && at.elapsed() < Duration::from_secs(5)
            {
                return *playing;
            }
            // Players ask Windows to keep the screen on during a video, but not for music.
            let playing = screen_kept_on() && self.has_sound(exe).unwrap_or(false);
            self.checked = Some((Instant::now(), exe.to_string(), playing));
            playing
        }

        /// Whether a program with this exe name is playing sound, as in the volume mixer.
        fn has_sound(&mut self, exe: &str) -> Option<bool> {
            let mut pids = HashSet::new();
            // SAFETY: COM is started on this thread before its first use, and the interfaces
            // free themselves. Nothing is recorded or changed.
            unsafe {
                if !self.com {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    self.com = true;
                }
                let devices: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
                let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).ok()?;
                for i in 0..devices.GetCount().ok()? {
                    let device = devices.Item(i).ok()?;
                    let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                    else {
                        continue;
                    };
                    let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
                    for j in 0..sessions.GetCount().unwrap_or(0) {
                        let Ok(session) = sessions.GetSession(j) else { continue };
                        if session.GetState() == Ok(AudioSessionStateActive)
                            && let Ok(session) = session.cast::<IAudioSessionControl2>()
                            && let Ok(pid) = session.GetProcessId()
                        {
                            pids.insert(pid);
                        }
                    }
                }
            }
            // Browsers play sound from a helper process with the same exe name.
            let found = each_process(|pid, name| {
                (pids.contains(&pid) && name.eq_ignore_ascii_case(exe)).then_some(())
            });
            Some(found.is_some())
        }
    }

    /// Whether any program asked Windows to keep the screen on.
    fn screen_kept_on() -> bool {
        let mut state = 0u32;
        // SAFETY: the out buffer is a u32 passed with its true size.
        let status = unsafe {
            CallNtPowerInformation(
                SystemExecutionState,
                None,
                0,
                Some((&raw mut state).cast()),
                size_of::<u32>() as u32,
            )
        };
        status.is_ok() && state & ES_DISPLAY_REQUIRED.0 != 0
    }

    /// Time since the last keyboard, mouse or controller use. Only "when", never "what".
    pub struct Input {
        pads: [Pad; 4],
        last_pad_input: Option<Instant>,
    }

    #[derive(Default, Clone, Copy)]
    struct Pad {
        packet: Option<u32>,
        retry_at: Option<Instant>,
    }

    impl Input {
        pub fn new() -> Self {
            Self { pads: [Pad::default(); 4], last_pad_input: None }
        }

        /// Seconds since the last input of any kind.
        pub fn idle_secs(&mut self) -> u64 {
            self.poll_pads();
            let keyboard_mouse = last_input_secs();
            match self.last_pad_input {
                Some(at) => keyboard_mouse.min(at.elapsed().as_secs()),
                None => keyboard_mouse,
            }
        }

        fn poll_pads(&mut self) {
            let now = Instant::now();
            for (slot, pad) in self.pads.iter_mut().enumerate() {
                // Asking about an empty slot is slow, so those are only retried now and then.
                if pad.retry_at.is_some_and(|at| now < at) {
                    continue;
                }
                let mut state = XINPUT_STATE::default();
                // SAFETY: `state` is a valid out pointer; slot is 0..=3.
                if unsafe { XInputGetState(slot as u32, &mut state) } != 0 {
                    *pad = Pad { packet: None, retry_at: Some(now + Duration::from_secs(10)) };
                    continue;
                }
                let changed = pad.packet.is_some_and(|p| p != state.dwPacketNumber);
                if changed && in_use(&state.Gamepad) {
                    self.last_pad_input = Some(now);
                }
                *pad = Pad { packet: Some(state.dwPacketNumber), retry_at: None };
            }
        }
    }

    /// Ignores stick drift, which would otherwise keep an unused controller "active" forever.
    fn in_use(pad: &XINPUT_GAMEPAD) -> bool {
        let stick = |v: i16| v.unsigned_abs() > 8000;
        pad.wButtons.0 != 0
            || pad.bLeftTrigger > 30
            || pad.bRightTrigger > 30
            || [pad.sThumbLX, pad.sThumbLY, pad.sThumbRX, pad.sThumbRY].into_iter().any(stick)
    }

    fn last_input_secs() -> u64 {
        let mut info =
            LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
        // SAFETY: `cbSize` is set as required. Both values are 32-bit tick counts, so a
        // wrapping subtraction stays right across the 49-day rollover.
        unsafe {
            if !GetLastInputInfo(&mut info).as_bool() {
                return 0;
            }
            u64::from(GetTickCount().wrapping_sub(info.dwTime)) / 1000
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn reads_a_windows_programs_name_and_path() {
            let name = file_description("C:\\Windows\\System32\\notepad.exe");
            assert!(name.is_some_and(|n| !n.is_empty()));
            assert_eq!(file_description("C:\\no\\such\\file.exe"), None);

            let pid = std::process::id();
            let path = query_path(pid).unwrap();
            assert!(path.to_lowercase().ends_with(".exe"));
            // The fallback must agree with the main route.
            assert_eq!(snapshot_exe(pid).unwrap(), file_name(&path));
            assert!(running_exes().contains(&file_name(&path).to_lowercase()));
        }

        #[test]
        fn reads_a_programs_icon_from_its_file() {
            let icon = file_icon("C:\\Windows\\explorer.exe").unwrap();
            assert_eq!(icon.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
            assert!(icon.as_chunks::<4>().0.iter().any(|p| p[3] == 255), "something is drawn");
            assert!(icon.as_chunks::<4>().0.iter().any(|p| p[3] == 0), "corners are see-through");
            assert_eq!(file_icon("C:\\no\\such\\file.exe"), None);
            assert_eq!(file_icon("explorer.exe"), None);
        }

        #[test]
        fn a_drifting_stick_is_not_input() {
            let mut pad = XINPUT_GAMEPAD { sThumbLX: 1500, ..Default::default() };
            assert!(!in_use(&pad));
            pad.sThumbLX = i16::MIN;
            assert!(in_use(&pad));
        }
    }
}

#[cfg(not(windows))]
mod stub {
    /// No app is ever seen outside Windows.
    #[derive(Default)]
    pub struct Watcher;

    impl Watcher {
        pub fn foreground(&mut self) -> Option<super::Foreground> {
            None
        }
    }

    pub fn file_description(_path: &str) -> Option<String> {
        None
    }

    pub fn file_icon(_path: &str) -> Option<Vec<u8>> {
        None
    }

    pub fn watch_screen() {}

    pub fn running_exes() -> std::collections::HashSet<String> {
        Default::default()
    }

    #[derive(Default)]
    pub struct Player;

    impl Player {
        pub fn playing(&mut self, _exe: &str, _idle_secs: u64) -> bool {
            false
        }
    }

    pub struct Input;

    impl Input {
        pub fn new() -> Self {
            Self
        }

        pub fn idle_secs(&mut self) -> u64 {
            0
        }
    }
}

#[cfg(not(windows))]
pub use stub::{Input, Player, Watcher, file_description, file_icon, running_exes, watch_screen};

impl Default for Input {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a real screen that is on, so it is run by hand: `cargo test -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs a screen"]
    fn windows_reports_whether_the_screen_is_on() {
        SCREEN_ON.store(false, Ordering::Relaxed);
        watch_screen();
        std::thread::sleep(std::time::Duration::from_secs(2));
        assert!(screen_on());
    }

    /// Needs a sound device, so it is run by hand: `cargo test -- --ignored`. Another program
    /// plays silence and keeps the screen on, as a video player does.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs a sound device"]
    fn a_program_that_plays_a_video_is_noticed() {
        use std::os::windows::process::CommandExt;
        let script = r#"
            Add-Type 'using System.Runtime.InteropServices; public class P {
                [DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint f); }'
            $m = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $m; $n = 160000
            $w.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $w.Write([int](36 + $n))
            $w.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt ')); $w.Write([int]16)
            $w.Write([int16]1); $w.Write([int16]1); $w.Write([int]8000); $w.Write([int]16000)
            $w.Write([int16]2); $w.Write([int16]16)
            $w.Write([Text.Encoding]::ASCII.GetBytes('data')); $w.Write([int]$n)
            $w.Write((New-Object byte[] $n)); $m.Position = 0
            if ($env:VIDEO) { [void][P]::SetThreadExecutionState([uint32]'0x80000002') }
            $s = New-Object Media.SoundPlayer $m; $s.PlaySync()"#;
        let watched = |video: bool| {
            let mut player = std::process::Command::new("powershell.exe");
            player.args(["-NoProfile", "-Command", script]).creation_flags(0x0800_0000);
            if video {
                player.env("VIDEO", "1");
            }
            let mut player = player.spawn().unwrap();
            let seen = (0..12).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(500));
                Player::default().playing("PowerShell.exe", 60)
            });
            let other = Player::default().playing("other.exe", 60);
            let _ = player.kill();
            let _ = player.wait();
            (seen, other)
        };
        assert_eq!(watched(true), (true, false));
        // Only sound is music, not a video.
        assert_eq!(watched(false), (false, false));
    }

    /// Needs an app in front, so it is run by hand: `cargo test -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs an app in front"]
    fn the_app_used_before_is_remembered_while_its_window_is_open() {
        let mut watcher = Watcher::default();
        let seen = watcher.foreground().expect("an app in front");
        assert_eq!(watcher.behind(), Some(seen.path));
        watcher.used.push((1, 1, "gone.exe".into()));
        assert_ne!(watcher.behind(), Some("gone.exe".into()));
    }

    #[test]
    fn parts_of_windows_are_not_file_windows() {
        assert!(shows_files("CabinetWClass"));
        for part in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "TopLevelWindowForOverflowXamlIsland",
            "XamlExplorerHostIslandWindow",
        ] {
            assert!(!shows_files(part));
        }
    }

    #[test]
    fn fullscreen_is_not_the_same_as_maximized() {
        let e = |left, top, right, bottom| Edges { left, top, right, bottom };
        let monitor = e(0, 0, 1920, 1080);
        assert!(fills_monitor(monitor, monitor));
        assert!(!fills_monitor(e(-8, -8, 1928, 1088), monitor)); // maximized, hidden taskbar
        assert!(!fills_monitor(e(-8, -8, 1928, 1040), monitor)); // maximized
        assert!(fills_monitor(e(1920, 0, 3840, 1080), e(1920, 0, 3840, 1080))); // 2nd monitor
    }

    #[test]
    fn icon_pixels_become_rgba() {
        // With its own transparency the mask is ignored.
        assert_eq!(icon_to_rgba(vec![1, 2, 3, 128], &[255; 4]), [3, 2, 1, 128]);
        // Without, the mask decides: white is see-through.
        let old = vec![1, 2, 3, 0, 4, 5, 6, 0];
        assert_eq!(icon_to_rgba(old, &[255, 255, 255, 0, 0, 0, 0, 0]), [3, 2, 1, 0, 6, 5, 4, 255]);
    }

    #[test]
    fn shell_parts_are_not_apps() {
        assert!(is_shell_exe("LockApp.exe"));
        assert!(!is_shell_exe("explorer.exe")); // File Explorer windows do count
        assert_eq!(file_name("C:\\a\\b.exe"), "b.exe");
    }
}
