use crate::{hid, model::*, paint::*, shell::*, view::*};
use std::{
    cell::RefCell,
    collections::VecDeque,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::*, SystemInformation::*, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

const READY: u32 = WM_APP + 2;
const WAKE: u32 = WM_APP + 3;
const POLL: usize = 1;
const TIP: usize = 2;
const LEAVE: u32 = 0x02a3;
const CLASS: *const u16 = w!("Pulse.Tray.1");
struct Event(HWND, u32, usize, isize);
thread_local! {static EVENTS:RefCell<VecDeque<Event>>=const{RefCell::new(VecDeque::new())};}
// Window procedures may be re-entered during a synchronous Win32 call.
// Copy messages into the UI queue instead of aliasing a mutable App pointer.
unsafe extern "system" fn proc(w: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_ERASEBKGND => return 1,
        WAKE => return 0,
        WM_CLOSE | WM_LBUTTONUP | WM_LBUTTONDOWN | WM_RBUTTONUP | WM_KEYDOWN | WM_MOUSEMOVE
        | LEAVE | WM_TIMER | WM_ACTIVATE | WM_CAPTURECHANGED | WM_THEMECHANGED
        | WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_POWERBROADCAST | WM_DPICHANGED | READY
        | TRAY | 0x800b | 0x800c => {}
        0xc000..=0xffff => {}
        _ => return DefWindowProcW(w, m, a, b),
    }
    let first = EVENTS.with(|q| {
        let mut q = q.borrow_mut();
        // WM_DPICHANGED supplies a temporary RECT pointer. Re-read the window
        // geometry on dispatch rather than retaining the pointer.
        q.push_back(Event(w, m, a, if m == WM_DPICHANGED { 0 } else { b }));
        q.len() == 1
    });
    if first {
        PostMessageW(w, WAKE, 0, 0);
    }
    (m == WM_POWERBROADCAST) as isize
}
unsafe fn window(class: *const u16, icon: HICON, flags: u32) -> HWND {
    let instance = GetModuleHandleW(null());
    let wc = WNDCLASSW {
        lpszClassName: class,
        hInstance: instance,
        hIcon: icon,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpfnWndProc: Some(proc),
        ..zeroed()
    };
    if RegisterClassW(&wc) == 0 {
        return null_mut();
    }
    CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | flags,
        class,
        w!("Pulse"),
        WS_POPUP,
        0,
        0,
        1,
        1,
        null_mut(),
        null_mut(),
        instance,
        null(),
    )
}
unsafe fn cursor() -> POINT {
    let mut p = zeroed();
    GetCursorPos(&mut p);
    p
}
unsafe fn rect(w: HWND) -> RECT {
    let mut r = zeroed();
    GetWindowRect(w, &mut r);
    r
}
unsafe fn dpi(w: HWND) -> i32 {
    (GetDpiForWindow(w) as i32).clamp(96, 576)
}
unsafe fn monitor(p: POINT) -> MONITORINFO {
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..zeroed()
    };
    GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut mi);
    mi
}
unsafe fn fullscreen() -> bool {
    let f = GetForegroundWindow();
    if f.is_null() || f == GetShellWindow() || f == FindWindowW(w!("Shell_TrayWnd"), null()) {
        return false;
    }
    let mut class = [0; 64];
    let n = GetClassNameW(f, class.as_mut_ptr(), class.len() as i32);
    if matches!(
        String::from_utf16_lossy(&class[..n as usize]).as_str(),
        "Progman" | "WorkerW"
    ) {
        return false;
    }
    let r = rect(f);
    let s = monitor(POINT {
        x: (r.left + r.right) / 2,
        y: (r.top + r.bottom) / 2,
    })
    .rcMonitor;
    r.left <= s.left
        && r.top <= s.top
        && r.right >= s.right
        && r.bottom >= s.bottom
        && s.bottom > s.top
}
unsafe fn track(w: HWND) {
    let mut t = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: w,
        dwHoverTime: 0,
    };
    TrackMouseEvent(&mut t);
}
struct Hint {
    target: usize,
    anchor: POINT,
    due: Instant,
    shown: bool,
}
struct App {
    w: HWND,
    tip: HWND,
    strip: HWND,
    engine: Engine,
    view: View,
    icons: Icons,
    hint: Option<Hint>,
    drag: Option<(i32, i32, bool)>,
    strip_pos: Option<(i32, i32, i32)>,
    strip_ready: bool,
    pale: bool,
    closing: bool,
    restart: u32,
    job: Option<JoinHandle<[Reading; 2]>>,
    last: Instant,
}
impl App {
    unsafe fn panel(&self, reset: bool) {
        if !reset && IsWindowVisible(self.w) == 0 {
            return;
        }
        let p = cursor();
        if reset {
            SetWindowPos(
                self.w,
                null_mut(),
                p.x,
                p.y,
                1,
                1,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
        let old = rect(self.w);
        let work = monitor(if reset {
            p
        } else {
            POINT {
                x: (old.left + old.right) / 2,
                y: (old.top + old.bottom) / 2,
            }
        })
        .rcWork;
        let d = dpi(self.w);
        let Ok(mut frame) = self.view.panel(&self.engine, d, self.pale) else {
            return;
        };
        let gap = d / 8;
        let x = if reset { work.right - gap } else { old.right };
        let y = if reset { work.bottom - gap } else { old.bottom };
        let pos = POINT {
            x: x.min(work.right).saturating_sub(frame.w).max(work.left),
            y: y.min(work.bottom).saturating_sub(frame.h).max(work.top),
        };
        // Keep the desktop clickable through every empty, non-interactive
        // pixel. Only the handles and buttons need a continuous hit surface.
        frame.enable_controls(d, &self.view);
        if frame.present(self.w, pos, false) {
            SetWindowPos(
                self.w,
                HWND_TOPMOST,
                pos.x,
                pos.y,
                frame.w,
                frame.h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
    unsafe fn show(&mut self, settings: bool) {
        self.dismiss();
        self.view.settings = settings;
        self.view.hover = Action::None;
        self.panel(!self.view.pinned || IsWindowVisible(self.w) == 0);
        SetForegroundWindow(self.w);
    }
    unsafe fn dismiss(&mut self) {
        if self.hint.take().is_some() {
            KillTimer(self.w, TIP);
            ShowWindow(self.tip, SW_HIDE);
        }
    }
    unsafe fn hover(&mut self, id: usize, event: u32) {
        if event == NIN_POPUPCLOSE {
            if self.hint.as_ref().is_some_and(|h| h.target == id) {
                self.dismiss()
            }
            return;
        }
        if GetAsyncKeyState(1) < 0 {
            self.dismiss();
            return;
        }
        if self.hint.as_ref().is_none_or(|h| h.target != id) {
            self.dismiss();
            self.hint = Some(Hint {
                target: id,
                anchor: cursor(),
                shown: false,
                due: Instant::now() + Duration::from_millis(230),
            });
            SetTimer(self.w, TIP, 80, None);
        }
        if let Some(h) = &mut self.hint {
            h.anchor = cursor()
        }
        if event == NIN_POPUPOPEN {
            self.tooltip(true)
        }
    }
    unsafe fn tooltip(&mut self, force: bool) {
        let Some(h) = &mut self.hint else { return };
        let p = cursor();
        let limit = dpi(self.tip) / 9;
        if (p.x - h.anchor.x).abs() > limit
            || (p.y - h.anchor.y).abs() > limit
            || GetAsyncKeyState(1) < 0
        {
            self.dismiss();
            return;
        }
        if !force && (h.shown || Instant::now() < h.due) {
            return;
        }
        if !h.shown {
            SetWindowPos(
                self.tip,
                null_mut(),
                p.x,
                p.y,
                1,
                1,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
        let d = dpi(self.tip);
        let area = monitor(p).rcWork;
        let Ok(mut frame) = self.view.tip(&self.engine, d, h.target) else {
            return;
        };
        let x = (p.x - frame.w / 2)
            .min(area.right - frame.w - 5)
            .max(area.left + 5);
        let mut y = (p.y - frame.h - d / 4).min(area.bottom - frame.h - 5);
        if y < area.top + 5 {
            y = p.y + d / 4
        }
        SetWindowTextW(self.tip, wide(&self.view.tip_title(h.target)).as_ptr());
        if frame.present(self.tip, POINT { x, y }, false) {
            SetWindowPos(
                self.tip,
                HWND_TOPMOST,
                x,
                y,
                frame.w,
                frame.h,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
            h.shown = true;
        }
    }
    unsafe fn place_strip(&mut self, redraw: bool) -> bool {
        let bar = FindWindowW(w!("Shell_TrayWnd"), null());
        if bar.is_null() || self.view.opts.style != STRIP {
            return false;
        }
        let tray = FindWindowExW(bar, null_mut(), w!("TrayNotifyWnd"), null());
        if tray.is_null() {
            return false;
        }
        let b = rect(bar);
        let t = rect(tray);
        let d = dpi(bar);
        let w = (144 * d + 48) / 96;
        let h = (30 * d + 48) / 96;
        if b.bottom - b.top < h
            || b.bottom - b.top > b.right - b.left
            || t.left <= b.left + w + 16
            || t.left >= b.right
            || t.right <= t.left
        {
            return false;
        }
        let screen = monitor(POINT {
            x: b.left + 1,
            y: b.top + 1,
        })
        .rcMonitor;
        if IsWindowVisible(bar) == 0
            || b.top > screen.bottom - h
            || b.bottom < screen.top + h
            || fullscreen()
        {
            if self.strip_pos.take().is_some() {
                ShowWindow(self.strip, SW_HIDE);
            }
            return true;
        }
        let x = (t.left - w - ((self.view.opts.offset + 6) * d + 48) / 96).max(b.left + 6);
        let y = b.top + (b.bottom - b.top - h) / 2;
        if redraw || self.strip_pos != Some((x, y, d)) {
            let Ok(mut frame) = self.view.strip(&self.engine, d, self.pale) else {
                return false;
            };
            if !frame.present(self.strip, POINT { x, y }, true) {
                return false;
            }
            SetWindowPos(
                self.strip,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            self.strip_pos = Some((x, y, d));
        }
        true
    }
    unsafe fn sync(&mut self, force: bool, message: &str) {
        let ready = self.place_strip(force);
        if !ready && self.strip_pos.take().is_some() {
            ShowWindow(self.strip, SW_HIDE);
        }
        let missing = !self.icons.active[0]
            || (!ready
                && self.view.opts.style != HIDDEN
                && !self.icons.active[1..].iter().all(|x| *x));
        if force || ready != self.strip_ready || missing || !message.is_empty() {
            self.icons
                .update(self.w, &self.view, &self.engine, ready, self.pale, message);
        }
        self.strip_ready = ready;
    }
    unsafe fn refresh(&mut self, manual: bool) {
        if self.view.demo || self.job.is_some() || self.closing {
            return;
        }
        let id = self.w as usize;
        self.job = thread::Builder::new()
            .name("Pulse HID".into())
            .spawn(move || {
                let data = hid::scan(manual);
                PostMessageW(id as HWND, READY, 0, 0);
                data
            })
            .ok();
        self.view.busy = self.job.is_some();
        self.panel(false);
    }
    unsafe fn finish(&mut self) {
        let Some(job) = self.job.take() else { return };
        let result = job.join().unwrap_or_default();
        self.last = Instant::now();
        self.view.busy = false;
        if self.closing {
            return;
        }
        let mut t = zeroed();
        GetLocalTime(&mut t);
        self.view.stamp = format!("{:02}:{:02}", t.wHour, t.wMinute);
        let now = GetTickCount64() / 1000;
        let quiet = self.view.opts.quiet && fullscreen();
        let mut messages = Vec::new();
        for (i, r) in result.into_iter().enumerate() {
            let prev = self.view.readings[i];
            if r.status == Status::Manual && prev.pid == ACB && prev.valid() {
                continue;
            }
            self.view.readings[i] = r;
            if r.pid == ACB && r.valid() {
                self.view.manual = self.view.stamp.clone()
            }
            if self.view.history[i].record(r, now, self.view.opts.alerts, quiet) {
                messages.push(format!("{}   {}", NAMES[i], r.amount()));
            }
            if r.status == Status::RestoreFailed {
                messages.push("Переподключи приёмник G435.".into())
            }
        }
        self.sync(true, &messages.join("\n"));
        if self.hint.as_ref().is_some_and(|h| h.shown) {
            self.tooltip(true)
        }
        self.panel(false);
    }
    unsafe fn action(&mut self, id: Action) {
        use Action::*;
        self.view.hover = None;
        match id {
            None => return,
            Drag => {
                ReleaseCapture();
                SendMessageW(self.w, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                return;
            }
            Mini => {
                self.view.opts.mini = !self.view.mini();
                self.view.settings = false;
            }
            Pin => self.view.pinned = !self.view.pinned,
            Menu => self.view.settings = !self.view.settings,
            Refresh => {
                self.refresh(false);
                return;
            }
            Tone => self.view.opts.ink = (self.view.opts.ink + 1) % 3,
            Startup => {
                if !self.view.demo {
                    self.view.startup = startup(self.w, true)
                }
            }
            Alerts => self.view.opts.alerts = !self.view.opts.alerts,
            Quiet => self.view.opts.quiet = !self.view.opts.quiet,
            Interval => self.view.opts.slow = !self.view.opts.slow,
            Tray => {
                self.view.opts.style = (self.view.opts.style + 1) % 5;
                if self.view.opts.style == STRIP {
                    self.view.opts.offset = 0
                }
                self.dismiss();
                self.sync(true, "");
            }
            Taskbar => {
                ShellExecuteW(
                    self.w,
                    w!("open"),
                    w!("ms-settings:taskbar"),
                    null(),
                    null(),
                    SW_SHOW,
                );
            }
            Exit => {
                self.closing = true;
                self.dismiss();
                ShowWindow(self.w, SW_HIDE);
                return;
            }
            Headset => {
                if !self.view.busy && self.view.readings[0].pid == ACB {
                    let prompt = w!("Проверка 0ACB ненадолго отключит звук и микрофон. Не вынимай приёмник. Проверить один раз?");
                    let flags = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2;
                    if MessageBoxW(self.w, prompt, w!("Pulse · G435"), flags) == IDYES {
                        self.refresh(true)
                    }
                }
            }
        }
        if matches!(id, Mini | Tone | Alerts | Quiet | Interval | Tray) {
            save(&self.view)
        }
        self.panel(false);
    }
    unsafe fn strip_event(&mut self, m: u32, b: isize) {
        match m {
            WM_LBUTTONDOWN => {
                self.dismiss();
                self.drag = Some((cursor().x, self.view.opts.offset, false));
                SetCapture(self.strip);
            }
            WM_MOUSEMOVE => {
                if let Some((start, offset, moved)) = self.drag {
                    let dx = start - cursor().x;
                    if moved || dx.abs() > 4 {
                        self.drag = Some((start, offset, true));
                        self.view.opts.offset =
                            (offset + dx * 96 / dpi(self.strip)).clamp(0, 16384);
                        self.sync(false, "");
                    }
                } else {
                    track(self.strip);
                    self.hover(
                        if (b as i16 as i32) < 72 * dpi(self.strip) / 96 {
                            1
                        } else {
                            2
                        },
                        m,
                    );
                }
            }
            WM_LBUTTONUP => {
                if let Some((_, _, moved)) = self.drag.take() {
                    ReleaseCapture();
                    if moved {
                        save(&self.view)
                    } else {
                        self.show(false)
                    }
                }
            }
            WM_CAPTURECHANGED => self.drag = None,
            WM_RBUTTONUP => self.show(true),
            LEAVE => self.dismiss(),
            _ => {}
        }
    }
    unsafe fn dispatch(&mut self, Event(w, m, a, b): Event) {
        if m == READY && w == self.w {
            self.finish();
            return;
        }
        if self.closing {
            return;
        }
        if w == self.strip {
            self.strip_event(m, b);
            return;
        }
        if w != self.w {
            return;
        }
        if m == self.restart && m != 0 {
            self.icons.active = [false; 3];
            self.sync(true, "");
            return;
        }
        if let Some(id) = CALLBACKS.iter().position(|&v| v == m) {
            let ev = b as u32 & 65535;
            match ev {
                WM_MOUSEMOVE | NIN_POPUPOPEN | NIN_POPUPCLOSE => self.hover(id, ev),
                WM_LBUTTONUP | NIN_SELECT | 1025 => self.show(false),
                WM_RBUTTONUP | WM_CONTEXTMENU => self.show(true),
                _ => {}
            }
            return;
        }
        match m {
            WM_CLOSE => self.action(Action::Exit),
            WM_TIMER if a == TIP => self.tooltip(false),
            WM_TIMER if a == POLL => {
                self.sync(false, "");
                let pending = self.view.history[1].waiting()
                    || (self.view.readings[0].pid != ACB && self.view.history[0].waiting());
                if self.last.elapsed().as_secs() >= if self.view.opts.slow { 300 } else { 60 }
                    || (pending && (!self.view.opts.quiet || !fullscreen()))
                {
                    self.refresh(false)
                }
            }
            WM_POWERBROADCAST if a == 18 => self.refresh(false),
            WM_THEMECHANGED | WM_SETTINGCHANGE | WM_DISPLAYCHANGE => {
                self.pale = light();
                self.sync(true, "");
                self.panel(false)
            }
            WM_DPICHANGED => self.panel(false),
            WM_ACTIVATE if a & 65535 == 0 && !self.view.pinned && GetForegroundWindow() != w => {
                ShowWindow(w, SW_HIDE);
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN => {
                let d = dpi(w);
                let id = self.view.hit(
                    (b as i16 as i32) * 96 / d,
                    ((b >> 16) as i16 as i32) * 96 / d,
                );
                if m == WM_LBUTTONDOWN {
                    self.action(id)
                } else if self.view.hover != id {
                    track(w);
                    self.view.hover = id;
                    self.panel(false)
                }
            }
            LEAVE => {
                self.view.hover = Action::None;
                self.panel(false)
            }
            WM_RBUTTONUP => self.action(Action::Menu),
            WM_KEYDOWN if b & (1 << 30) == 0 => match a {
                27 if self.view.settings => self.action(Action::Menu),
                27 => {
                    ShowWindow(w, SW_HIDE);
                }
                116 => self.refresh(false),
                77 => self.action(Action::Mini),
                84 => self.action(Action::Tone),
                80 => self.action(Action::Pin),
                _ => {}
            },
            _ => {}
        }
    }
    unsafe fn run(&mut self, quiet: bool) {
        self.sync(true, "");
        self.refresh(false);
        if !quiet {
            self.show(false)
        }
        SetTimer(self.w, POLL, 1000, None);
        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            while let Some(event) = EVENTS.with(|q| q.borrow_mut().pop_front()) {
                self.dispatch(event)
            }
            if self.closing && self.job.is_none() {
                break;
            }
        }
        if let Some(job) = self.job.take() {
            let _ = job.join();
        }
        for i in 0..3 {
            self.icons.remove(self.w, i)
        }
        for w in [self.strip, self.tip, self.w] {
            DestroyWindow(w);
        }
    }
}
pub unsafe fn start() -> Result<(), String> {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let lock = CreateMutexW(null(), 0, w!("Local\\Pulse.Tray.1"));
    if lock.is_null() {
        return Err("Не удалось открыть Pulse.".into());
    }
    if GetLastError() == ERROR_ALREADY_EXISTS {
        let existing = FindWindowW(CLASS, null());
        if !existing.is_null() {
            PostMessageW(existing, TRAY, 0, WM_LBUTTONUP as isize);
        }
        CloseHandle(lock);
        return Ok(());
    }
    let engine = Engine::new().map_err(|e| format!("Direct2D · {e}"))?;
    let logo = LoadIconW(GetModuleHandleW(null()), 101usize as *const u16);
    let w = window(CLASS, logo, 0);
    let tip = window(
        w!("Pulse.ChargeHint"),
        logo,
        WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
    );
    let strip = window(w!("Pulse.TaskbarStrip"), logo, WS_EX_NOACTIVATE);
    if w.is_null() || strip.is_null() || tip.is_null() || logo.is_null() {
        return Err("Не удалось создать окно Pulse.".into());
    }
    let mut view = View::default();
    if std::env::args_os().any(|x| x == "--demo") {
        view.demo = true;
        view.readings = demo();
    } else {
        view.opts = load();
        view.startup = startup(w, false)
    }
    let mut app = App {
        w,
        tip,
        strip,
        engine,
        view,
        icons: Icons {
            logo,
            active: [false; 3],
        },
        hint: None,
        drag: None,
        strip_pos: None,
        strip_ready: false,
        pale: light(),
        closing: false,
        restart: RegisterWindowMessageW(w!("TaskbarCreated")),
        job: None,
        last: Instant::now(),
    };
    app.run(std::env::args_os().any(|x| x == "--tray"));
    CloseHandle(lock);
    Ok(())
}
