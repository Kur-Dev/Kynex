use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, GWL_STYLE, GWLP_WNDPROC, GetClientRect,
    GetWindowLongPtrW, HTTRANSPARENT, ICON_BIG, ICON_SMALL, LoadIconW, RegisterClassW, SW_HIDE,
    SW_SHOWNA, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOZORDER, SendMessageW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, WM_EXITSIZEMOVE, WM_NCHITTEST, WM_SETICON, WM_SIZE,
    WM_WINDOWPOSCHANGED, WNDCLASSW, WNDPROC, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
};

static SURFACE_HWND: AtomicIsize = AtomicIsize::new(0);
static PARENT_HWND: AtomicIsize = AtomicIsize::new(0);
static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);
static SURF_W: AtomicI32 = AtomicI32::new(1);
static SURF_H: AtomicI32 = AtomicI32::new(1);

fn resize_child(w: i32, h: i32) {
    let child = SURFACE_HWND.load(Ordering::Relaxed) as HWND;
    if child.is_null() {
        return;
    }

    let w = w.max(1);
    let h = h.max(1);
    if SURF_W.load(Ordering::Relaxed) == w && SURF_H.load(Ordering::Relaxed) == h {
        return;
    }

    SURF_W.store(w, Ordering::Relaxed);
    SURF_H.store(h, Ordering::Relaxed);

    unsafe {
        SetWindowPos(
            child,
            std::ptr::null_mut(),
            0,
            0,
            w,
            h,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOCOPYBITS,
        );
    }
}

fn sync_to_parent_rect(fallback_w: i32, fallback_h: i32) {
    let parent = PARENT_HWND.load(Ordering::Relaxed) as HWND;
    if !parent.is_null() {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe {
            if GetClientRect(parent, &mut rect) != 0 {
                let w = rect.right - rect.left;
                let h = rect.bottom - rect.top;
                if w > 0 && h > 0 {
                    resize_child(w, h);
                    return;
                }
            }
        }
    }
    if fallback_w > 0 && fallback_h > 0 {
        resize_child(fallback_w, fallback_h);
    }
}

unsafe extern "system" fn parent_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let orig_ptr = ORIG_WNDPROC.load(Ordering::Relaxed);

    let res = if orig_ptr != 0 {
        let orig: WNDPROC = unsafe { std::mem::transmute(orig_ptr) };
        unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) }
    } else {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    };

    if msg == WM_SIZE && wparam != 1 {
        let w = (lparam & 0xFFFF) as i32;
        let h = ((lparam >> 16) & 0xFFFF) as i32;
        sync_to_parent_rect(w, h);
    } else if msg == WM_EXITSIZEMOVE || msg == WM_WINDOWPOSCHANGED {
        sync_to_parent_rect(0, 0);
    }

    res
}

unsafe extern "system" fn surface_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub struct WinSurface {
    pub hwnd: isize,
}

impl WinSurface {
    pub fn new(window: &gpui::Window, width: i32, height: i32) -> Result<Self, String> {
        let handle = HasWindowHandle::window_handle(window)
            .map_err(|e| format!("Error obteniendo window_handle: {e}"))?;

        let parent_hwnd: HWND = match handle.as_raw() {
            RawWindowHandle::Win32(h) => h.hwnd.get() as HWND,
            _ => {
                return Err("Este lienzo solo funciona en Windows".into());
            }
        };

        unsafe {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let class_name: Vec<u16> = "KynexVideoSurface\0".encode_utf16().collect();

            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(surface_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: GetStockObject(BLACK_BRUSH) as _,
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };

            RegisterClassW(&wc);

            let style = GetWindowLongPtrW(parent_hwnd, GWL_STYLE);
            SetWindowLongPtrW(parent_hwnd, GWL_STYLE, style | WS_CLIPCHILDREN as isize);

            let child_hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                width.max(1),
                height.max(1),
                parent_hwnd,
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            );

            if child_hwnd.is_null() {
                return Err("Fallo CreateWindowExW al crear la superficie de video".into());
            }

            PARENT_HWND.store(parent_hwnd as isize, Ordering::Relaxed);
            SURFACE_HWND.store(child_hwnd as isize, Ordering::Relaxed);
            SURF_W.store(width.max(1), Ordering::Relaxed);
            SURF_H.store(height.max(1), Ordering::Relaxed);

            let prev_proc = SetWindowLongPtrW(
                parent_hwnd,
                GWLP_WNDPROC,
                parent_subclass_proc as *const () as isize,
            );

            ORIG_WNDPROC.store(prev_proc, Ordering::Relaxed);

            let icon = LoadIconW(hinstance, 1 as *const u16);

            if !icon.is_null() {
                SendMessageW(parent_hwnd, WM_SETICON, ICON_SMALL as usize, icon as isize);
                SendMessageW(parent_hwnd, WM_SETICON, ICON_BIG as usize, icon as isize);
            }

            sync_to_parent_rect(width, height);

            Ok(Self {
                hwnd: child_hwnd as isize,
            })
        }
    }

    pub fn set_visible(&self, show: bool) {
        unsafe {
            ShowWindow(self.hwnd as HWND, if show { SW_SHOWNA } else { SW_HIDE });
        }
    }
}
