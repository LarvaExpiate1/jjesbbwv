// Native shell boundary. Window handles and Direct2D stay on the UI thread.
use crate::{model::*, paint::*, view::View};
use std::{
    mem::{size_of, zeroed},
    os::windows::ffi::OsStrExt,
    ptr::null_mut,
};
use windows_sys::{
    core::{w, GUID},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Registry::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub const TRAY: u32 = 0x8001;
pub const CALLBACKS: [u32; 3] = [TRAY, TRAY + 10, TRAY + 11];
const KEY: *const u16 = w!("Software\\PulseTray");
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn copy(dest: &mut [u16], s: &str) {
    let n = dest.len() - 1;
    for (slot, c) in dest[..n].iter_mut().zip(s.encode_utf16()) {
        *slot = c
    }
}
unsafe fn dword(path: *const u16, key: *const u16) -> Option<u32> {
    let mut v = 0u32;
    (RegGetValueW(
        HKEY_CURRENT_USER,
        path,
        key,
        RRF_RT_REG_DWORD,
        null_mut(),
        (&mut v as *mut u32).cast(),
        &mut 4,
    ) == 0)
        .then_some(v)
}
pub unsafe fn light() -> bool {
    dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("SystemUsesLightTheme"),
    ) == Some(1)
}
pub unsafe fn load() -> Options {
    dword(KEY, w!("Options"))
        .map(Options::decode)
        .unwrap_or_default()
}
pub unsafe fn save(view: &View) {
    if view.demo {
        return;
    }
    let bits = view.opts.encode();
    RegSetKeyValueW(
        HKEY_CURRENT_USER,
        KEY,
        w!("Options"),
        REG_DWORD,
        (&bits as *const u32).cast(),
        4,
    );
}
pub unsafe fn startup(window: HWND, toggle: bool) -> bool {
    let Ok(path) = std::env::current_exe() else {
        return false;
    };
    let name = w!("PulseTray");
    let mut cmd = vec![34];
    cmd.extend(path.as_os_str().encode_wide());
    cmd.extend(wide("\" --tray"));
    let mut value = vec![0u16; 32768];
    let mut bytes = (value.len() * 2) as u32;
    let rc = RegGetValueW(
        HKEY_CURRENT_USER,
        RUN,
        name,
        RRF_RT_REG_SZ,
        null_mut(),
        value.as_mut_ptr().cast(),
        &mut bytes,
    );
    let active = rc == 0 && value.get(..bytes as usize / 2) == Some(&cmd);
    if !toggle {
        return active;
    }
    let status = if active {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, name)
    } else if rc == ERROR_FILE_NOT_FOUND {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            name,
            REG_SZ,
            cmd.as_ptr().cast(),
            (cmd.len() * 2) as u32,
        )
    } else {
        ERROR_ACCESS_DENIED
    };
    if status != 0 {
        MessageBoxW(
            window,
            w!("Проверь существующую запись автозапуска PulseTray."),
            w!("Pulse"),
            MB_ICONWARNING,
        );
        active
    } else {
        !active
    }
}

struct Bitmap(HBITMAP);
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}
impl Frame {
    unsafe fn bitmap(&self) -> Option<Bitmap> {
        let mut bi: BITMAPINFO = zeroed();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = self.w;
        bi.bmiHeader.biHeight = -self.h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut dst = null_mut();
        let bmp = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut dst, null_mut(), 0);
        if bmp.is_null() {
            return None;
        }
        let guard = Bitmap(bmp);
        if dst.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(self.data.as_ptr(), dst.cast(), self.data.len());
        Some(guard)
    }
    pub unsafe fn present(&mut self, w: HWND, pos: POINT, interactive: bool) -> bool {
        // Win32 passes clicks through zero-alpha pixels. One unit of alpha
        // keeps the widget draggable, including gaps between text glyphs.
        if interactive {
            for p in self.data.chunks_exact_mut(4) {
                p[3] = p[3].max(1)
            }
        }
        let Some(bmp) = self.bitmap() else {
            return false;
        };
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return false;
        }
        let old = SelectObject(dc, bmp.0);
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        let ok = UpdateLayeredWindow(
            w,
            null_mut(),
            &pos,
            &SIZE {
                cx: self.w,
                cy: self.h,
            },
            dc,
            &POINT { x: 0, y: 0 },
            0,
            &blend,
            ULW_ALPHA,
        );
        SelectObject(dc, old);
        DeleteDC(dc);
        ok != 0
    }
    unsafe fn icon(&self) -> HICON {
        let Some(bmp) = self.bitmap() else {
            return null_mut();
        };
        let stride = ((self.w + 15) / 16 * 2) as usize;
        let mut bits = vec![0u8; stride * self.h as usize];
        for (i, p) in self.data.chunks_exact(4).enumerate() {
            let (x, y) = (i % self.w as usize, i / self.w as usize);
            if p[3] == 0 {
                bits[y * stride + x / 8] |= 128 >> (x % 8)
            }
        }
        let mask = Bitmap(CreateBitmap(self.w, self.h, 1, 1, bits.as_ptr().cast()));
        if mask.0.is_null() {
            return null_mut();
        }
        CreateIconIndirect(&ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmColor: bmp.0,
            hbmMask: mask.0,
        })
    }
}

unsafe fn note(w: HWND, id: usize) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = w;
    n.uID = id as u32 + 1;
    n.uCallbackMessage = CALLBACKS[id];
    n.uFlags = NIF_MESSAGE | NIF_TIP | NIF_ICON;
    if id > 0 {
        n.uFlags |= NIF_GUID;
        let mut guid = GUID::from_u128(0x87721aa2_f9be_4b81_ad5c_eb8b2ab6d361);
        if let Ok(path) = std::env::current_exe() {
            for mut ch in path.as_os_str().encode_wide() {
                if (65..=90).contains(&ch) {
                    ch += 32
                }
                guid.data1 = (guid.data1 ^ ch as u32).wrapping_mul(16777619);
            }
        }
        guid.data4[7] += id as u8 - 1;
        n.guidItem = guid;
    }
    n
}
pub struct Icons {
    pub logo: HICON,
    pub active: [bool; 3],
}
impl Icons {
    pub unsafe fn remove(&mut self, w: HWND, id: usize) {
        if self.active[id] {
            Shell_NotifyIconW(NIM_DELETE, &note(w, id));
            self.active[id] = false
        }
    }
    pub unsafe fn update(
        &mut self,
        w: HWND,
        view: &View,
        e: &Engine,
        strip: bool,
        pale: bool,
        message: &str,
    ) {
        for id in 0..3 {
            if id > 0 && (strip || view.opts.style == HIDDEN) {
                self.remove(w, id);
                continue;
            }
            let mut n = note(w, id);
            if id == 0 {
                n.hIcon = self.logo;
                copy(
                    &mut n.szTip,
                    &format!("Pulse\n{}\n{}", view.tip_title(1), view.tip_title(2)),
                );
                if !message.is_empty() {
                    n.uFlags |= NIF_INFO;
                    copy(&mut n.szInfoTitle, "Pulse  ·  Заряд");
                    copy(&mut n.szInfo, message);
                    n.dwInfoFlags = NIIF_INFO;
                }
            } else {
                let size = GetSystemMetrics(SM_CXSMICON).clamp(16, 128);
                let Ok(tile) = view.tile(e, id - 1, pale, size) else {
                    continue;
                };
                n.hIcon = tile.icon();
                if n.hIcon.is_null() {
                    continue;
                }
                copy(&mut n.szTip, &view.tip_title(id));
            }
            if !self.active[id] || Shell_NotifyIconW(NIM_MODIFY, &n) == 0 {
                self.active[id] = Shell_NotifyIconW(NIM_ADD, &n) != 0;
                if self.active[id] {
                    n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                    Shell_NotifyIconW(NIM_SETVERSION, &n);
                }
            }
            if id > 0 {
                DestroyIcon(n.hIcon);
            }
        }
    }
}
