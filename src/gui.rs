#[cfg(windows)]
mod imp {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::ptr;
    use std::sync::Arc;

    use windows_sys::Win32::Foundation::{
        COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush,
        DeleteDC, DeleteObject, DrawTextW, FillRect, GetMonitorInfoW, MonitorFromWindow,
        SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        COLOR_BTNFACE, DIB_RGB_COLORS, DT_CENTER, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, HFONT,
        HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST, TRANSPARENT,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows_sys::Win32::UI::Shell::{
        IsUserAnAdmin, SetCurrentProcessExplicitAppUserModelID, ShellExecuteW, Shell_NotifyIconW,
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW,
        DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos,
        GetMessageW, GetSystemMetrics, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
        IsWindowVisible, LoadCursorW, LoadImageW, MessageBoxW, PostMessageW, PostQuitMessage,
        RegisterClassW, RegisterWindowMessageW, SendMessageW, SetClassLongPtrW,
        SetForegroundWindow, SetWindowPos, SetWindowTextW, ShowWindow, TrackPopupMenu,
        TranslateMessage, BM_GETCHECK, BM_SETCHECK, BM_SETIMAGE, BS_AUTOCHECKBOX,
        BS_AUTORADIOBUTTON, BS_GROUPBOX, BS_ICON, CW_USEDEFAULT, ES_AUTOHSCROLL, ES_AUTOVSCROLL,
        ES_MULTILINE, ES_NUMBER, ES_READONLY, GCLP_HICON, GCLP_HICONSM, HICON, ICONINFO, ICON_BIG,
        ICON_SMALL, IDC_ARROW, IDI_QUESTION, IDYES, IMAGE_ICON, LR_SHARED, MB_ICONERROR,
        MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, MF_CHECKED, MF_SEPARATOR, MF_STRING,
        MSG, SM_CXICON, SM_CXSMICON, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SW_HIDE, SW_RESTORE,
        SW_SHOW, SW_SHOWNORMAL, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE,
        WM_COMMAND, WM_CTLCOLORSTATIC, WM_DESTROY, WM_ENDSESSION, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
        WM_QUERYENDSESSION, WM_RBUTTONUP, WM_SETFONT, WM_SETICON, WNDCLASSW, WS_CAPTION, WS_CHILD,
        WS_EX_CLIENTEDGE, WS_GROUP, WS_MINIMIZEBOX, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
    };

    use crate::autostart::{
        disable_autostart, enable_autostart, query_autostart_status, AutostartStatus,
    };
    use crate::config::{AppConfig, DisplaySourceMode, UiLanguage};
    use crate::controller::{ControllerCommand, ControllerStatus, DisplayController};
    use crate::i18n::{
        autostart_button_label, autostart_status_label, format_endpoint_hint, format_hid_status,
        format_source_label, mode_label, startup_shortcut_button_label, strings,
    };
    use crate::protocol::RiseModeAa88Encoder;

    const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
    const REPO_URL: &str = env!("CARGO_PKG_REPOSITORY");

    const WM_TRAY_ICON: u32 = WM_APP + 1;
    const WM_STATUS_UPDATE: u32 = WM_APP + 2;
    const TRAY_ICON_ID: u32 = 1;
    const STATIC_ICON_VALUE: u8 = 42;

    // Dimensões lógicas da área cliente da janela principal
    const MAIN_CLIENT_W: i32 = 504;
    const MAIN_CLIENT_H_BASE: i32 = 408;
    const BANNER_H: i32 = 44;

    // Constantes numéricas Win32
    const BST_UNCHECKED_USIZE: usize = 0;
    const BST_CHECKED_USIZE: usize = 1;
    const FW_NORMAL_I32: i32 = 400;
    const FW_BOLD_I32: i32 = 700;
    const DEFAULT_CHARSET_U32: u32 = 1;
    const CLEARTYPE_QUALITY_U32: u32 = 5;
    const SS_CENTER_I32: i32 = 0x0001;
    const SS_CENTERIMAGE_I32: i32 = 0x0200;
    const SS_LEFT_I32: i32 = 0x0000;
    const BS_DEFPUSHBUTTON_I32: i32 = 0x0001;

    // IDs de controles da janela principal
    const IDC_RADIO_CPU_TEMP: usize = 101;
    const IDC_RADIO_GPU_TEMP: usize = 102;
    const IDC_RADIO_CPU_USAGE: usize = 103;
    const IDC_RADIO_GPU_USAGE: usize = 104;
    const IDC_RADIO_RAM_USAGE: usize = 108;
    const IDC_RADIO_MANUAL: usize = 105;
    const IDC_RADIO_URL: usize = 106;
    const IDC_RADIO_ENDPOINT: usize = 107;
    const IDC_EDIT_MANUAL: usize = 201;
    const IDC_BTN_APPLY: usize = 301;
    const IDC_BTN_HIDE: usize = 302;
    const IDC_BTN_QUIT: usize = 303;
    const IDC_BTN_HELP: usize = 304;
    const IDC_BTN_SETTINGS: usize = 305;
    const IDC_BTN_RESTART_ADMIN: usize = 306;

    // IDs da janela de Configurações
    const IDC_EDIT_URL: usize = 601;
    const IDC_EDIT_URL_SECS: usize = 602;
    const IDC_CHECK_ENDPOINT: usize = 603;
    const IDC_EDIT_ENDPOINT_PORT: usize = 604;
    const IDC_EDIT_POLL_MS: usize = 605;
    const IDC_CHECK_STATIC_ICON: usize = 606;
    const IDC_SETTINGS_APPLY: usize = 607;
    const IDC_SETTINGS_CLOSE: usize = 608;
    const IDC_SETTINGS_AUTOSTART: usize = 609;
    const IDC_SETTINGS_STARTUP_APPS: usize = 610;
    const IDC_RADIO_LANG_PTBR: usize = 611;
    const IDC_RADIO_LANG_EN: usize = 612;

    // IDs da janela de Ajuda / README
    const IDC_HELP_OPEN_README: usize = 501;
    const IDC_HELP_CLOSE: usize = 502;

    // IDs do menu da bandeja
    const IDM_SHOW: usize = 400;
    const IDM_CPU_TEMP: usize = 401;
    const IDM_GPU_TEMP: usize = 402;
    const IDM_CPU_USAGE: usize = 403;
    const IDM_GPU_USAGE: usize = 404;
    const IDM_RAM_USAGE: usize = 408;
    const IDM_MANUAL: usize = 405;
    const IDM_URL: usize = 406;
    const IDM_ENDPOINT: usize = 407;
    const IDM_SETTINGS: usize = 410;
    const IDM_HELP: usize = 409;
    const IDM_EXIT: usize = 499;

    struct SettingsControls {
        grp_url: HWND,
        lbl_url: HWND,
        edit_url: HWND,
        lbl_url_every: HWND,
        edit_url_secs: HWND,
        grp_endpoint: HWND,
        check_endpoint: HWND,
        lbl_port: HWND,
        edit_endpoint_port: HWND,
        lbl_endpoint_hint: HWND,
        grp_perf: HWND,
        lbl_poll: HWND,
        edit_poll_ms: HWND,
        lbl_language: HWND,
        radio_lang_ptbr: HWND,
        radio_lang_en: HWND,
        check_static_icon: HWND,
        grp_startup: HWND,
        btn_autostart: HWND,
        btn_startup_apps: HWND,
        lbl_autostart_status: HWND,
        btn_apply: HWND,
        btn_close: HWND,
    }

    struct HelpControls {
        edit_help: HWND,
        btn_open_repo: HWND,
        btn_close: HWND,
    }

    struct GuiState {
        hwnd: HWND,
        banner_hwnd: HWND,
        lbl_admin_warn: HWND,
        btn_restart_admin: HWND,
        warn_bg_brush: HBRUSH,
        banner_visible: bool,
        body_layout: Vec<(HWND, i32, i32, i32, i32)>,

        settings_hwnd: HWND,
        settings_ctrls: Option<SettingsControls>,
        help_hwnd: HWND,
        help_ctrls: Option<HelpControls>,

        config: AppConfig,
        config_path: PathBuf,
        controller: DisplayController,
        taskbar_created_msg: u32,
        current_icon: HICON,
        current_big_icon: HICON,
        gear_icon: HICON,
        icons_are_static: bool,
        is_admin: bool,
        exiting: bool,

        // Handles da janela principal
        grp_status: HWND,
        lbl_big_value: HWND,
        lbl_source: HWND,
        lbl_hid: HWND,
        lbl_error: HWND,

        grp_source: HWND,
        radio_cpu_temp: HWND,
        radio_gpu_temp: HWND,
        radio_cpu_usage: HWND,
        radio_gpu_usage: HWND,
        radio_ram_usage: HWND,
        radio_manual: HWND,
        radio_url: HWND,
        radio_endpoint: HWND,
        edit_manual: HWND,

        btn_apply: HWND,
        btn_hide: HWND,
        btn_quit: HWND,

        font_ui: HFONT,
        font_bold: HFONT,
        font_big: HFONT,
    }

    thread_local! {
        static APP_STATE: RefCell<Option<GuiState>> = const { RefCell::new(None) };
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
        (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
    }

    fn current_lang() -> UiLanguage {
        APP_STATE.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|g| g.as_ref().map(|st| st.config.display.language))
                .unwrap_or(UiLanguage::PtBr)
        })
    }

    fn create_font(height: i32, weight: i32, face: &str) -> HFONT {
        let face_w = wide(face);
        unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET_U32,
                0,
                0,
                CLEARTYPE_QUALITY_U32,
                0,
                face_w.as_ptr(),
            )
        }
    }

    fn outer_window_size(style: u32, client_w: i32, client_h: i32) -> (i32, i32) {
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: client_w,
            bottom: client_h,
        };
        unsafe {
            AdjustWindowRectEx(&mut rc, style, 0, 0);
        }
        (rc.right - rc.left, rc.bottom - rc.top)
    }

    fn centered_popup_pos(owner: HWND, popup_w: i32, popup_h: i32) -> (i32, i32) {
        unsafe {
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let hmon = MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST);
            let has_work = !hmon.is_null() && GetMonitorInfoW(hmon, &mut mi) != 0;

            let mut owner_rc = RECT::default();
            let owner_visible = !owner.is_null()
                && IsWindowVisible(owner) != 0
                && GetWindowRect(owner, &mut owner_rc) != 0
                && owner_rc.left > -10_000
                && owner_rc.top > -10_000
                && owner_rc.right > owner_rc.left
                && owner_rc.bottom > owner_rc.top;

            let (mut x, mut y) = if owner_visible {
                (
                    owner_rc.left + ((owner_rc.right - owner_rc.left) - popup_w) / 2,
                    owner_rc.top + ((owner_rc.bottom - owner_rc.top) - popup_h) / 2,
                )
            } else if has_work {
                let w = mi.rcWork;
                (
                    w.left + ((w.right - w.left) - popup_w) / 2,
                    w.top + ((w.bottom - w.top) - popup_h) / 2,
                )
            } else {
                return (CW_USEDEFAULT, CW_USEDEFAULT);
            };

            if has_work {
                let w = mi.rcWork;
                let max_x = (w.right - popup_w).max(w.left);
                let max_y = (w.bottom - popup_h).max(w.top);
                x = x.clamp(w.left, max_x);
                y = y.clamp(w.top, max_y);
            }

            (x, y)
        }
    }

    fn create_numeric_icon(value: Option<u8>, connected: bool, size: i32) -> HICON {
        let (bg, border) = if !connected {
            (rgb(127, 29, 29), rgb(248, 113, 113))
        } else if value.unwrap_or(0) >= 80 {
            (rgb(154, 52, 18), rgb(251, 146, 60))
        } else if value.unwrap_or(0) >= 65 {
            (rgb(146, 64, 14), rgb(251, 191, 36))
        } else {
            (rgb(15, 118, 110), rgb(45, 212, 191))
        };

        let label = match value {
            Some(v) => format!("{:02}", v.min(RiseModeAa88Encoder::MAX_DISPLAY_VALUE)),
            None => "--".to_string(),
        };

        unsafe {
            let hdc_screen = windows_sys::Win32::Graphics::Gdi::GetDC(ptr::null_mut());
            let hdc_mem = CreateCompatibleDC(hdc_screen);

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size,
                    biHeight: -size,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                bmiColors: [Default::default(); 1],
            };

            let mut bits: *mut core::ffi::c_void = ptr::null_mut();
            let hbm_color =
                CreateDIBSection(hdc_mem, &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            let mask_stride = ((size + 15) / 16) * 2;
            let mask_bits = vec![0u8; (mask_stride * size) as usize];
            let hbm_mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr() as *const _);
            if hdc_mem.is_null() || hbm_color.is_null() || hbm_mask.is_null() {
                if !hbm_color.is_null() {
                    DeleteObject(hbm_color as HGDIOBJ);
                }
                if !hbm_mask.is_null() {
                    DeleteObject(hbm_mask as HGDIOBJ);
                }
                if !hdc_mem.is_null() {
                    DeleteDC(hdc_mem);
                }
                if !hdc_screen.is_null() {
                    windows_sys::Win32::Graphics::Gdi::ReleaseDC(ptr::null_mut(), hdc_screen);
                }
                return ptr::null_mut();
            }

            let old_bm: HGDIOBJ = SelectObject(hdc_mem, hbm_color as HGDIOBJ);
            let rc_outer = RECT {
                left: 0,
                top: 0,
                right: size,
                bottom: size,
            };
            let border_px = (size / 16).max(1);
            let brush_border = CreateSolidBrush(border);
            FillRect(hdc_mem, &rc_outer, brush_border);
            DeleteObject(brush_border as HGDIOBJ);

            let rc_inner = RECT {
                left: border_px,
                top: border_px,
                right: size - border_px,
                bottom: size - border_px,
            };
            let brush_bg = CreateSolidBrush(bg);
            FillRect(hdc_mem, &rc_inner, brush_bg);
            DeleteObject(brush_bg as HGDIOBJ);

            let font_h = -((size * 62) / 100);
            let font = create_font(font_h, FW_BOLD_I32, "Segoe UI");
            let old_font = SelectObject(hdc_mem, font as HGDIOBJ);
            SetBkMode(hdc_mem, TRANSPARENT as i32);
            SetTextColor(hdc_mem, rgb(255, 255, 255));
            let label_w = wide(&label);
            let mut rc_text = rc_outer;
            DrawTextW(
                hdc_mem,
                label_w.as_ptr(),
                (label_w.len() - 1) as i32,
                &mut rc_text,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );

            if !bits.is_null() {
                let s = size as usize;
                let px = std::slice::from_raw_parts_mut(bits as *mut u32, s * s);
                let corner = (size / 6).max(1) as usize;
                for y in 0..s {
                    for x in 0..s {
                        let idx = y * s + x;
                        let in_tl = x < corner
                            && y < corner
                            && (corner - x - 1) + (corner - y - 1) >= corner;
                        let in_tr = x >= s - corner
                            && y < corner
                            && (x - (s - corner)) + (corner - y - 1) >= corner;
                        let in_bl = x < corner
                            && y >= s - corner
                            && (corner - x - 1) + (y - (s - corner)) >= corner;
                        let in_br = x >= s - corner
                            && y >= s - corner
                            && (x - (s - corner)) + (y - (s - corner)) >= corner;
                        if in_tl || in_tr || in_bl || in_br {
                            px[idx] = 0x0000_0000;
                        } else {
                            px[idx] |= 0xFF00_0000;
                        }
                    }
                }
            }

            SelectObject(hdc_mem, old_font);
            DeleteObject(font as HGDIOBJ);
            SelectObject(hdc_mem, old_bm);
            DeleteDC(hdc_mem);
            windows_sys::Win32::Graphics::Gdi::ReleaseDC(ptr::null_mut(), hdc_screen);

            let info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: hbm_mask,
                hbmColor: hbm_color,
            };
            let icon = CreateIconIndirect(&info);
            DeleteObject(hbm_color as HGDIOBJ);
            DeleteObject(hbm_mask as HGDIOBJ);
            icon
        }
    }

    fn create_gear_icon(size: i32) -> HICON {
        unsafe {
            let hdc_screen = windows_sys::Win32::Graphics::Gdi::GetDC(ptr::null_mut());
            let hdc_mem = CreateCompatibleDC(hdc_screen);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size,
                    biHeight: -size,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                bmiColors: [Default::default(); 1],
            };
            let mut bits: *mut core::ffi::c_void = ptr::null_mut();
            let hbm_color =
                CreateDIBSection(hdc_mem, &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            let mask_stride = ((size + 15) / 16) * 2;
            let mask_bits = vec![0u8; (mask_stride * size) as usize];
            let hbm_mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr() as *const _);
            if hdc_mem.is_null() || hbm_color.is_null() || hbm_mask.is_null() || bits.is_null() {
                if !hbm_color.is_null() {
                    DeleteObject(hbm_color as HGDIOBJ);
                }
                if !hbm_mask.is_null() {
                    DeleteObject(hbm_mask as HGDIOBJ);
                }
                if !hdc_mem.is_null() {
                    DeleteDC(hdc_mem);
                }
                if !hdc_screen.is_null() {
                    windows_sys::Win32::Graphics::Gdi::ReleaseDC(ptr::null_mut(), hdc_screen);
                }
                return ptr::null_mut();
            }

            let s = size as usize;
            let px = std::slice::from_raw_parts_mut(bits as *mut u32, s * s);
            let half = size as f32 * 0.5;
            let scale = size as f32;
            let r_inner = 0.145 * scale;
            let r_ring = 0.315 * scale;
            let r_tooth = 0.445 * scale;
            let samples = 4usize;

            for y in 0..s {
                for x in 0..s {
                    let mut hits = 0u32;
                    for sy in 0..samples {
                        for sx in 0..samples {
                            let fx = x as f32 + (sx as f32 + 0.5) / samples as f32 - half;
                            let fy = y as f32 + (sy as f32 + 0.5) / samples as f32 - half;
                            let r = (fx * fx + fy * fy).sqrt();
                            if r < r_inner {
                                continue;
                            }
                            let angle = fy.atan2(fx);
                            let tooth_wave = (angle * 8.0).cos();
                            let outer = if tooth_wave > 0.25 {
                                r_tooth
                            } else if tooth_wave > -0.25 {
                                r_ring + (r_tooth - r_ring) * ((tooth_wave + 0.25) / 0.5)
                            } else {
                                r_ring
                            };
                            if r <= outer {
                                hits += 1;
                            }
                        }
                    }

                    let cov = hits as f32 / (samples * samples) as f32;
                    if cov > 0.0 {
                        let a = (cov * 255.0).round() as u32;
                        let r_c = ((0x33u32 * a) / 255) & 0xFF;
                        let g_c = ((0x41u32 * a) / 255) & 0xFF;
                        let b_c = ((0x55u32 * a) / 255) & 0xFF;
                        px[y * s + x] = (a << 24) | (r_c << 16) | (g_c << 8) | b_c;
                    } else {
                        px[y * s + x] = 0;
                    }
                }
            }

            DeleteDC(hdc_mem);
            windows_sys::Win32::Graphics::Gdi::ReleaseDC(ptr::null_mut(), hdc_screen);

            let info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: hbm_mask,
                hbmColor: hbm_color,
            };
            let icon = CreateIconIndirect(&info);
            DeleteObject(hbm_color as HGDIOBJ);
            DeleteObject(hbm_mask as HGDIOBJ);
            icon
        }
    }

    fn fill_tip(buf: &mut [u16; 128], text: &str) {
        buf.fill(0);
        for (i, ch) in text.encode_utf16().take(127).enumerate() {
            buf[i] = ch;
        }
    }

    fn tray_add(hwnd: HWND, icon: HICON, tip: &str) {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: icon,
            ..Default::default()
        };
        fill_tip(&mut data.szTip, tip);
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &data);
        }
    }

    fn tray_modify(hwnd: HWND, icon: HICON, tip: &str) {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_ICON | NIF_TIP,
            hIcon: icon,
            ..Default::default()
        };
        fill_tip(&mut data.szTip, tip);
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }

    fn tray_delete(hwnd: HWND) {
        let data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            ..Default::default()
        };
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &data);
        }
    }

    fn set_text(hwnd: HWND, text: &str) {
        let w = wide(text);
        unsafe {
            SetWindowTextW(hwnd, w.as_ptr());
        }
    }

    fn get_text(hwnd: HWND) -> String {
        unsafe {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (len as usize) + 1];
            let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if copied <= 0 {
                return String::new();
            }
            String::from_utf16_lossy(&buf[..(copied as usize).min(buf.len())])
        }
    }

    fn set_checked(hwnd: HWND, checked: bool) {
        let v = if checked {
            BST_CHECKED_USIZE
        } else {
            BST_UNCHECKED_USIZE
        };
        unsafe {
            SendMessageW(hwnd, BM_SETCHECK, v, 0);
        }
    }

    fn is_checked(hwnd: HWND) -> bool {
        unsafe { SendMessageW(hwnd, BM_GETCHECK, 0, 0) as usize == BST_CHECKED_USIZE }
    }

    fn create_ctrl(
        class: &str,
        text: &str,
        style: u32,
        ex_style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        id: usize,
        hinst: HINSTANCE,
        font: HFONT,
    ) -> HWND {
        let class_w = wide(class);
        let text_w = wide(text);
        unsafe {
            let hwnd = CreateWindowExW(
                ex_style,
                class_w.as_ptr(),
                text_w.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                x,
                y,
                w,
                h,
                parent,
                id as _,
                hinst,
                ptr::null(),
            );
            if !font.is_null() {
                SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
            }
            hwnd
        }
    }

    fn is_process_admin() -> bool {
        unsafe { IsUserAnAdmin() != 0 }
    }

    fn quote_windows_arg(arg: &str) -> String {
        if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
            return arg.to_string();
        }
        let mut out = String::from("\"");
        let mut backslashes = 0usize;
        for ch in arg.chars() {
            match ch {
                '\\' => backslashes += 1,
                '"' => {
                    for _ in 0..(backslashes * 2 + 1) {
                        out.push('\\');
                    }
                    out.push('"');
                    backslashes = 0;
                }
                _ => {
                    for _ in 0..backslashes {
                        out.push('\\');
                    }
                    backslashes = 0;
                    out.push(ch);
                }
            }
        }
        for _ in 0..(backslashes * 2) {
            out.push('\\');
        }
        out.push('"');
        out
    }

    fn restart_as_admin(hwnd: HWND) {
        let tr = strings(current_lang());
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(err) => {
                show_error(hwnd, &format!("{}: {err}", tr.err_locate_exe));
                return;
            }
        };

        let params: String = std::env::args()
            .skip(1)
            .map(|a| quote_windows_arg(&a))
            .collect::<Vec<_>>()
            .join(" ");
        let cwd = std::env::current_dir().ok();

        let verb_w = wide("runas");
        let exe_w = wide(&exe.to_string_lossy());
        let params_w = if params.is_empty() {
            None
        } else {
            Some(wide(&params))
        };
        let cwd_w = cwd.as_ref().map(|p| wide(&p.to_string_lossy()));

        let res = unsafe {
            ShellExecuteW(
                hwnd,
                verb_w.as_ptr(),
                exe_w.as_ptr(),
                params_w.as_ref().map_or(ptr::null(), |v| v.as_ptr()),
                cwd_w.as_ref().map_or(ptr::null(), |v| v.as_ptr()),
                SW_SHOWNORMAL,
            ) as isize
        };

        if res > 32 {
            APP_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        st.exiting = true;
                    }
                }
            });
            unsafe {
                DestroyWindow(hwnd);
            }
        } else if res != 5 {
            show_error(hwnd, &format!("{}: {res}).", tr.err_restart_admin));
        }
    }

    fn sync_admin_banner(st: &mut GuiState, mode: DisplaySourceMode, force: bool) {
        let should_show = !st.is_admin && mode == DisplaySourceMode::CpuTemp;
        if !force && st.banner_visible == should_show {
            return;
        }
        st.banner_visible = should_show;

        let y_off = if should_show { BANNER_H } else { 0 };
        unsafe {
            ShowWindow(st.banner_hwnd, if should_show { SW_SHOW } else { SW_HIDE });
            for &(ctrl, x, base_y, w, h) in &st.body_layout {
                SetWindowPos(
                    ctrl,
                    ptr::null_mut(),
                    x,
                    base_y + y_off,
                    w,
                    h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            let (outer_w, outer_h) =
                outer_window_size(style, MAIN_CLIENT_W, MAIN_CLIENT_H_BASE + y_off);
            SetWindowPos(
                st.hwnd,
                ptr::null_mut(),
                0,
                0,
                outer_w,
                outer_h,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    fn open_repo_url(parent: HWND) {
        let tr = strings(current_lang());
        let op = wide("open");
        let url = wide(REPO_URL);
        let rc = unsafe {
            ShellExecuteW(
                parent,
                op.as_ptr(),
                url.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            ) as isize
        };
        if rc <= 32 {
            show_error(
                parent,
                &format!("{} {REPO_URL} ({rc}).", tr.err_open_browser),
            );
        }
    }

    fn open_autostart_manager(parent: HWND) {
        let tr = strings(current_lang());
        let status = query_autostart_status();
        let (target, err_prefix) = match status {
            AutostartStatus::AdminTask | AutostartStatus::Both => {
                ("taskschd.msc", tr.err_open_task_scheduler)
            }
            AutostartStatus::Disabled | AutostartStatus::NormalUser => {
                ("ms-settings:startupapps", tr.err_open_startup_apps)
            }
        };
        let op = wide("open");
        let uri = wide(target);
        let rc = unsafe {
            ShellExecuteW(
                parent,
                op.as_ptr(),
                uri.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            ) as isize
        };
        if rc <= 32 {
            show_error(parent, &format!("{err_prefix} {rc})."));
        }
    }

    fn sync_autostart_ui(sc: &SettingsControls, is_admin: bool, lang: UiLanguage) {
        let tr = strings(lang);
        let status = query_autostart_status();
        set_text(sc.btn_autostart, autostart_button_label(lang, status, is_admin));
        set_text(
            sc.btn_startup_apps,
            startup_shortcut_button_label(lang, status),
        );
        set_text(
            sc.lbl_autostart_status,
            &format!("{} {}", tr.lbl_status_prefix, autostart_status_label(lang, status)),
        );
    }

    /// Atualiza ao vivo todos os textos visíveis (janela principal, banner, Configurações e Ajuda)
    /// para o idioma selecionado sem precisar reiniciar o aplicativo.
    fn apply_language_to_ui(st: &mut GuiState) {
        let lang = st.config.display.language;
        let tr = strings(lang);

        set_text(st.hwnd, tr.main_title);
        set_text(st.lbl_admin_warn, tr.admin_banner_text);
        set_text(st.btn_restart_admin, tr.btn_restart_admin);

        set_text(st.grp_status, tr.grp_status);
        set_text(st.grp_source, tr.grp_source);
        set_text(st.radio_cpu_temp, tr.radio_cpu_temp);
        set_text(st.radio_gpu_temp, tr.radio_gpu_temp);
        set_text(st.radio_cpu_usage, tr.radio_cpu_usage);
        set_text(st.radio_gpu_usage, tr.radio_gpu_usage);
        set_text(st.radio_ram_usage, tr.radio_ram_usage);
        set_text(st.radio_url, tr.radio_url);
        set_text(st.radio_endpoint, tr.radio_endpoint);
        set_text(st.radio_manual, tr.radio_manual);

        set_text(st.btn_apply, tr.btn_apply);
        set_text(st.btn_hide, tr.btn_hide);
        set_text(st.btn_quit, tr.btn_quit);

        if !st.settings_hwnd.is_null() {
            set_text(st.settings_hwnd, tr.settings_title);
            if let Some(sc) = st.settings_ctrls.as_ref() {
                set_text(sc.grp_url, tr.grp_url);
                set_text(sc.lbl_url, tr.lbl_url);
                set_text(sc.lbl_url_every, tr.lbl_url_every);
                set_text(sc.grp_endpoint, tr.grp_endpoint);
                set_text(sc.check_endpoint, tr.check_endpoint);
                set_text(sc.lbl_port, tr.lbl_port);
                set_text(
                    sc.lbl_endpoint_hint,
                    &format_endpoint_hint(lang, st.config.display.endpoint_port),
                );
                set_text(sc.grp_perf, tr.grp_perf);
                set_text(sc.lbl_poll, tr.lbl_poll);
                set_text(sc.lbl_language, tr.lbl_language);
                set_text(sc.check_static_icon, tr.check_static_icon);
                set_text(sc.grp_startup, tr.grp_startup);
                set_text(sc.btn_apply, tr.btn_apply);
                set_text(sc.btn_close, tr.btn_close);
                sync_autostart_ui(sc, st.is_admin, lang);
            }
        }

        if !st.help_hwnd.is_null() {
            set_text(
                st.help_hwnd,
                &format!("{} v{APP_VERSION}", tr.help_title_prefix),
            );
            if let Some(hc) = st.help_ctrls.as_ref() {
                set_text(hc.edit_help, tr.help_text);
                set_text(hc.btn_open_repo, tr.btn_open_repo);
                set_text(hc.btn_close, tr.btn_close);
            }
        }

        let snap = st.controller.snapshot();
        refresh_view(st, &snap);
    }

    fn handle_autostart_click(settings_hwnd: HWND) {
        let ctx = APP_STATE.with(|cell| {
            let Ok(guard) = cell.try_borrow() else {
                return None;
            };
            let st = guard.as_ref()?;
            Some((st.is_admin, st.config_path.clone(), st.config.display.language))
        });
        let Some((is_admin, config_path, lang)) = ctx else {
            return;
        };
        let tr = strings(lang);

        let status = query_autostart_status();
        let should_disable = matches!(
            (status, is_admin),
            (AutostartStatus::AdminTask, true)
                | (AutostartStatus::NormalUser, false)
                | (AutostartStatus::Both, _)
        );

        if should_disable {
            match disable_autostart() {
                Ok(()) => show_info(settings_hwnd, tr.autostart_dialog_title, tr.autostart_removed_msg),
                Err(err) => show_error(settings_hwnd, &err),
            }
        } else {
            if !is_admin {
                let title_w = wide(tr.autostart_non_admin_title);
                let msg_w = wide(tr.autostart_non_admin_warning);
                let answer = unsafe {
                    MessageBoxW(
                        settings_hwnd,
                        msg_w.as_ptr(),
                        title_w.as_ptr(),
                        MB_YESNO | MB_ICONWARNING,
                    )
                };
                if answer != IDYES {
                    return;
                }
            }

            match enable_autostart(is_admin, Some(&config_path)) {
                Ok(detail) => {
                    let msg = if lang == UiLanguage::PtBr {
                        detail
                    } else if is_admin {
                        format!(
                            "{}\n\nNote: elevated scheduled tasks can be managed here or via Task Scheduler (taskschd.msc).",
                            tr.autostart_enabled_admin_title_prefix
                        )
                    } else {
                        format!(
                            "{}\n\nYou can disable it here or in \"Windows Startup Apps...\".",
                            tr.autostart_enabled_normal_title_prefix
                        )
                    };
                    show_info(settings_hwnd, tr.autostart_dialog_title, &msg);
                }
                Err(err) => show_error(settings_hwnd, &err),
            }
        }

        APP_STATE.with(|cell| {
            if let Ok(guard) = cell.try_borrow() {
                if let Some(st) = guard.as_ref() {
                    if let Some(sc) = st.settings_ctrls.as_ref() {
                        sync_autostart_ui(sc, st.is_admin, st.config.display.language);
                    }
                }
            }
        });
    }

    unsafe extern "system" fn banner_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_CTLCOLORSTATIC => {
                let target = lparam as HWND;
                let hdc = wparam as HDC;
                let brush = APP_STATE.with(|cell| {
                    cell.try_borrow().ok().and_then(|g| {
                        let st = g.as_ref()?;
                        if st.lbl_admin_warn == target {
                            Some(st.warn_bg_brush)
                        } else {
                            None
                        }
                    })
                });
                if let Some(br) = brush {
                    SetTextColor(hdc, rgb(153, 27, 27));
                    SetBkMode(hdc, TRANSPARENT as i32);
                    return br as LRESULT;
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_COMMAND => {
                let id = wparam & 0xFFFF;
                if id == IDC_BTN_RESTART_ADMIN {
                    let main_hwnd = APP_STATE.with(|cell| {
                        cell.try_borrow()
                            .ok()
                            .and_then(|g| g.as_ref().map(|st| st.hwnd))
                            .unwrap_or(ptr::null_mut())
                    });
                    if !main_hwnd.is_null() {
                        restart_as_admin(main_hwnd);
                    }
                    return 0;
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn apply_settings_from_dialog(settings_hwnd: HWND) {
        let form = APP_STATE.with(|cell| {
            let Ok(guard) = cell.try_borrow() else {
                return None;
            };
            let st = guard.as_ref()?;
            let sc = st.settings_ctrls.as_ref()?;
            let chosen_lang = if is_checked(sc.radio_lang_en) {
                UiLanguage::En
            } else {
                UiLanguage::PtBr
            };
            Some((
                st.config.clone(),
                get_text(sc.edit_url),
                get_text(sc.edit_url_secs),
                is_checked(sc.check_endpoint),
                get_text(sc.edit_endpoint_port),
                get_text(sc.edit_poll_ms),
                is_checked(sc.check_static_icon),
                chosen_lang,
            ))
        });

        let Some((
            mut new_cfg,
            url_raw,
            url_secs_raw,
            endpoint_enabled,
            endpoint_port_raw,
            poll_ms_raw,
            static_icon,
            chosen_lang,
        )) = form
        else {
            return;
        };

        let tr = strings(chosen_lang);
        let url = url_raw.trim().to_string();
        let url_secs: u64 = match url_secs_raw.trim().parse::<u64>() {
            Ok(v) if v >= 1 => v,
            _ => {
                show_error(settings_hwnd, tr.err_invalid_url_secs);
                return;
            }
        };

        let endpoint_port: u16 = match endpoint_port_raw.trim().parse::<u16>() {
            Ok(v) if v >= 1 => v,
            _ => {
                show_error(settings_hwnd, tr.err_invalid_port);
                return;
            }
        };

        let poll_ms: u64 = match poll_ms_raw.trim().parse::<u64>() {
            Ok(v) if v >= 100 => v,
            _ => {
                show_error(settings_hwnd, tr.err_invalid_poll_ms);
                return;
            }
        };

        new_cfg.display.url = url;
        new_cfg.display.url_interval_secs = url_secs;
        new_cfg.display.endpoint_enabled = endpoint_enabled;
        new_cfg.display.endpoint_port = endpoint_port;
        new_cfg.display.poll_interval_ms = poll_ms;
        new_cfg.display.static_icon = static_icon;
        new_cfg.display.language = chosen_lang;

        if let Err(err) = new_cfg.validate(false) {
            show_error(settings_hwnd, &err.to_string());
            return;
        }

        APP_STATE.with(|cell| {
            let Ok(mut guard) = cell.try_borrow_mut() else {
                return;
            };
            if let Some(st) = guard.as_mut() {
                let icon_mode_changed = st.config.display.static_icon != static_icon;
                let lang_changed = st.config.display.language != chosen_lang;
                st.config = new_cfg.clone();

                if let Some(sc) = st.settings_ctrls.as_ref() {
                    set_checked(sc.check_endpoint, endpoint_enabled);
                    set_checked(sc.check_static_icon, static_icon);
                    set_checked(sc.radio_lang_ptbr, chosen_lang == UiLanguage::PtBr);
                    set_checked(sc.radio_lang_en, chosen_lang == UiLanguage::En);
                    set_text(
                        sc.lbl_endpoint_hint,
                        &format_endpoint_hint(chosen_lang, endpoint_port),
                    );
                }
                if lang_changed {
                    apply_language_to_ui(st);
                } else if icon_mode_changed {
                    let snap = st.controller.snapshot();
                    refresh_icons(st, &snap);
                }
                st.controller.send(ControllerCommand::ApplyConfig(new_cfg));
            }
        });
    }

    unsafe extern "system" fn settings_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_COMMAND => {
                let id = wparam & 0xFFFF;
                match id {
                    IDC_SETTINGS_APPLY => apply_settings_from_dialog(hwnd),
                    IDC_SETTINGS_AUTOSTART => handle_autostart_click(hwnd),
                    IDC_SETTINGS_STARTUP_APPS => open_autostart_manager(hwnd),
                    IDC_SETTINGS_CLOSE => {
                        DestroyWindow(hwnd);
                    }
                    _ => {}
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                APP_STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(st) = guard.as_mut() {
                            if st.settings_hwnd == hwnd {
                                st.settings_hwnd = ptr::null_mut();
                                st.settings_ctrls = None;
                            }
                        }
                    }
                });
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn open_settings_window(owner: HWND) {
        let info = APP_STATE.with(|cell| {
            let Ok(guard) = cell.try_borrow() else {
                return None;
            };
            let st = guard.as_ref()?;
            Some((
                st.settings_hwnd,
                st.config.clone(),
                st.is_admin,
                st.font_ui,
                st.font_bold,
                st.current_icon,
            ))
        });
        let Some((existing, cfg, is_admin, font_ui, font_bold, icon)) = info else {
            return;
        };

        if !existing.is_null() {
            unsafe {
                ShowWindow(existing, SW_SHOW);
                ShowWindow(existing, SW_RESTORE);
                SetForegroundWindow(existing);
            }
            return;
        }

        let lang = cfg.display.language;
        let tr = strings(lang);

        let hinst: HINSTANCE = unsafe { GetModuleHandleW(ptr::null()) };
        let class_name = wide("RustyModeWcSettingsWindowClass");
        static REGISTER_ONCE: std::sync::Once = std::sync::Once::new();
        REGISTER_ONCE.call_once(|| {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(settings_wnd_proc),
                hInstance: hinst,
                hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
                hbrBackground: (COLOR_BTNFACE + 1) as _,
                lpszClassName: class_name.as_ptr(),
                ..Default::default()
            };
            unsafe {
                RegisterClassW(&wc);
            }
        });

        let style = WS_CAPTION | WS_SYSMENU | WS_VISIBLE;
        let (outer_w, outer_h) = outer_window_size(style, 484, 484);
        let (pos_x, pos_y) = centered_popup_pos(owner, outer_w, outer_h);
        let title = wide(tr.settings_title);
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                style,
                pos_x,
                pos_y,
                outer_w,
                outer_h,
                owner,
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return;
        }

        if !icon.is_null() {
            unsafe {
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, icon as LPARAM);
            }
        }

        let grp_url = create_ctrl(
            "BUTTON",
            tr.grp_url,
            BS_GROUPBOX as u32,
            0,
            14,
            12,
            456,
            80,
            hwnd,
            0,
            hinst,
            font_bold,
        );
        let lbl_url = create_ctrl(
            "STATIC",
            tr.lbl_url,
            SS_LEFT_I32 as u32,
            0,
            28,
            34,
            260,
            20,
            hwnd,
            0,
            hinst,
            font_ui,
        );
        let edit_url = create_ctrl(
            "EDIT",
            &cfg.display.url,
            (ES_AUTOHSCROLL | WS_TABSTOP as i32) as u32,
            WS_EX_CLIENTEDGE,
            28,
            56,
            300,
            25,
            hwnd,
            IDC_EDIT_URL,
            hinst,
            font_ui,
        );
        let lbl_url_every = create_ctrl(
            "STATIC",
            tr.lbl_url_every,
            SS_LEFT_I32 as u32,
            0,
            336,
            60,
            42,
            20,
            hwnd,
            0,
            hinst,
            font_ui,
        );
        let edit_url_secs = create_ctrl(
            "EDIT",
            &cfg.display.url_interval_secs.to_string(),
            (ES_NUMBER | WS_TABSTOP as i32) as u32,
            WS_EX_CLIENTEDGE,
            380,
            56,
            48,
            25,
            hwnd,
            IDC_EDIT_URL_SECS,
            hinst,
            font_ui,
        );
        let _lbl_url_s = create_ctrl(
            "STATIC",
            "s",
            SS_LEFT_I32 as u32,
            0,
            434,
            60,
            18,
            20,
            hwnd,
            0,
            hinst,
            font_ui,
        );

        let grp_endpoint = create_ctrl(
            "BUTTON",
            tr.grp_endpoint,
            BS_GROUPBOX as u32,
            0,
            14,
            102,
            456,
            96,
            hwnd,
            0,
            hinst,
            font_bold,
        );
        let check_endpoint = create_ctrl(
            "BUTTON",
            tr.check_endpoint,
            (BS_AUTOCHECKBOX | WS_TABSTOP as i32) as u32,
            0,
            28,
            128,
            195,
            24,
            hwnd,
            IDC_CHECK_ENDPOINT,
            hinst,
            font_ui,
        );
        set_checked(check_endpoint, cfg.display.endpoint_enabled);
        let lbl_port = create_ctrl(
            "STATIC",
            tr.lbl_port,
            SS_LEFT_I32 as u32,
            0,
            320,
            131,
            44,
            20,
            hwnd,
            0,
            hinst,
            font_ui,
        );
        let edit_endpoint_port = create_ctrl(
            "EDIT",
            &cfg.display.endpoint_port.to_string(),
            (ES_NUMBER | WS_TABSTOP as i32) as u32,
            WS_EX_CLIENTEDGE,
            368,
            128,
            78,
            25,
            hwnd,
            IDC_EDIT_ENDPOINT_PORT,
            hinst,
            font_ui,
        );
        let lbl_endpoint_hint = create_ctrl(
            "STATIC",
            &format_endpoint_hint(lang, cfg.display.endpoint_port),
            SS_LEFT_I32 as u32,
            0,
            28,
            160,
            428,
            28,
            hwnd,
            0,
            hinst,
            font_ui,
        );

        let grp_perf = create_ctrl(
            "BUTTON",
            tr.grp_perf,
            BS_GROUPBOX as u32,
            0,
            14,
            208,
            456,
            116,
            hwnd,
            0,
            hinst,
            font_bold,
        );
        let lbl_poll = create_ctrl(
            "STATIC",
            tr.lbl_poll,
            SS_LEFT_I32 as u32,
            0,
            28,
            234,
            248,
            20,
            hwnd,
            0,
            hinst,
            font_ui,
        );
        let edit_poll_ms = create_ctrl(
            "EDIT",
            &cfg.display.poll_interval_ms.to_string(),
            (ES_NUMBER | WS_TABSTOP as i32) as u32,
            WS_EX_CLIENTEDGE,
            282,
            230,
            88,
            25,
            hwnd,
            IDC_EDIT_POLL_MS,
            hinst,
            font_ui,
        );
        let lbl_language = create_ctrl(
            "STATIC",
            tr.lbl_language,
            SS_LEFT_I32 as u32,
            0,
            28,
            264,
            130,
            20,
            hwnd,
            0,
            hinst,
            font_ui,
        );
        let radio_lang_ptbr = create_ctrl(
            "BUTTON",
            "Português (BR)",
            (BS_AUTORADIOBUTTON | WS_GROUP as i32 | WS_TABSTOP as i32) as u32,
            0,
            164,
            262,
            135,
            24,
            hwnd,
            IDC_RADIO_LANG_PTBR,
            hinst,
            font_ui,
        );
        let radio_lang_en = create_ctrl(
            "BUTTON",
            "English",
            (BS_AUTORADIOBUTTON | WS_TABSTOP as i32) as u32,
            0,
            306,
            262,
            120,
            24,
            hwnd,
            IDC_RADIO_LANG_EN,
            hinst,
            font_ui,
        );
        set_checked(radio_lang_ptbr, lang == UiLanguage::PtBr);
        set_checked(radio_lang_en, lang == UiLanguage::En);

        let check_static_icon = create_ctrl(
            "BUTTON",
            tr.check_static_icon,
            (BS_AUTOCHECKBOX | WS_GROUP as i32 | WS_TABSTOP as i32) as u32,
            0,
            28,
            292,
            220,
            24,
            hwnd,
            IDC_CHECK_STATIC_ICON,
            hinst,
            font_ui,
        );
        set_checked(check_static_icon, cfg.display.static_icon);

        let grp_startup = create_ctrl(
            "BUTTON",
            tr.grp_startup,
            BS_GROUPBOX as u32,
            0,
            14,
            334,
            456,
            94,
            hwnd,
            0,
            hinst,
            font_bold,
        );
        let btn_autostart = create_ctrl(
            "BUTTON",
            tr.autostart_btn_add_normal,
            WS_TABSTOP,
            0,
            28,
            358,
            210,
            28,
            hwnd,
            IDC_SETTINGS_AUTOSTART,
            hinst,
            font_ui,
        );
        let btn_startup_apps = create_ctrl(
            "BUTTON",
            tr.btn_startup_apps,
            WS_TABSTOP,
            0,
            246,
            358,
            210,
            28,
            hwnd,
            IDC_SETTINGS_STARTUP_APPS,
            hinst,
            font_ui,
        );
        let lbl_autostart_status = create_ctrl(
            "STATIC",
            "",
            SS_LEFT_I32 as u32,
            0,
            28,
            394,
            428,
            26,
            hwnd,
            0,
            hinst,
            font_ui,
        );

        let btn_apply = create_ctrl(
            "BUTTON",
            tr.btn_apply,
            (BS_DEFPUSHBUTTON_I32 | WS_TABSTOP as i32) as u32,
            0,
            14,
            440,
            160,
            32,
            hwnd,
            IDC_SETTINGS_APPLY,
            hinst,
            font_bold,
        );
        let btn_close = create_ctrl(
            "BUTTON",
            tr.btn_close,
            WS_TABSTOP,
            0,
            350,
            440,
            120,
            32,
            hwnd,
            IDC_SETTINGS_CLOSE,
            hinst,
            font_ui,
        );

        let ctrls = SettingsControls {
            grp_url,
            lbl_url,
            edit_url,
            lbl_url_every,
            edit_url_secs,
            grp_endpoint,
            check_endpoint,
            lbl_port,
            edit_endpoint_port,
            lbl_endpoint_hint,
            grp_perf,
            lbl_poll,
            edit_poll_ms,
            lbl_language,
            radio_lang_ptbr,
            radio_lang_en,
            check_static_icon,
            grp_startup,
            btn_autostart,
            btn_startup_apps,
            lbl_autostart_status,
            btn_apply,
            btn_close,
        };
        sync_autostart_ui(&ctrls, is_admin, lang);

        APP_STATE.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(st) = guard.as_mut() {
                    st.settings_hwnd = hwnd;
                    st.settings_ctrls = Some(ctrls);
                }
            }
        });
    }

    unsafe extern "system" fn help_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_COMMAND => {
                let id = wparam & 0xFFFF;
                match id {
                    IDC_HELP_OPEN_README => open_repo_url(hwnd),
                    IDC_HELP_CLOSE => {
                        DestroyWindow(hwnd);
                    }
                    _ => {}
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                APP_STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(st) = guard.as_mut() {
                            if st.help_hwnd == hwnd {
                                st.help_hwnd = ptr::null_mut();
                                st.help_ctrls = None;
                            }
                        }
                    }
                });
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn open_help_window(owner: HWND) {
        let info = APP_STATE.with(|cell| {
            let Ok(guard) = cell.try_borrow() else {
                return None;
            };
            let st = guard.as_ref()?;
            Some((
                st.help_hwnd,
                st.config.display.language,
                st.font_ui,
                st.font_bold,
                st.current_icon,
            ))
        });
        let Some((existing, lang, font_ui, font_bold, icon)) = info else {
            return;
        };

        if !existing.is_null() {
            unsafe {
                ShowWindow(existing, SW_SHOW);
                ShowWindow(existing, SW_RESTORE);
                SetForegroundWindow(existing);
            }
            return;
        }

        let tr = strings(lang);
        let hinst: HINSTANCE = unsafe { GetModuleHandleW(ptr::null()) };
        let class_name = wide("RustyModeWcHelpWindowClass");
        static REGISTER_ONCE: std::sync::Once = std::sync::Once::new();
        REGISTER_ONCE.call_once(|| {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(help_wnd_proc),
                hInstance: hinst,
                hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
                hbrBackground: (COLOR_BTNFACE + 1) as _,
                lpszClassName: class_name.as_ptr(),
                ..Default::default()
            };
            unsafe {
                RegisterClassW(&wc);
            }
        });

        let style = WS_CAPTION | WS_SYSMENU | WS_VISIBLE;
        let (outer_w, outer_h) = outer_window_size(style, 664, 526);
        let (pos_x, pos_y) = centered_popup_pos(owner, outer_w, outer_h);
        let title = wide(&format!("{} v{APP_VERSION}", tr.help_title_prefix));
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                style,
                pos_x,
                pos_y,
                outer_w,
                outer_h,
                owner,
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return;
        }

        if !icon.is_null() {
            unsafe {
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, icon as LPARAM);
            }
        }

        let edit_help = create_ctrl(
            "EDIT",
            tr.help_text,
            ((ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32) | WS_VSCROLL | (WS_TABSTOP as u32),
            WS_EX_CLIENTEDGE,
            14,
            14,
            636,
            458,
            hwnd,
            0,
            hinst,
            font_ui,
        );

        let btn_open_repo = create_ctrl(
            "BUTTON",
            tr.btn_open_repo,
            WS_TABSTOP,
            0,
            14,
            482,
            210,
            30,
            hwnd,
            IDC_HELP_OPEN_README,
            hinst,
            font_ui,
        );

        let btn_close = create_ctrl(
            "BUTTON",
            tr.btn_close,
            (BS_DEFPUSHBUTTON_I32 | WS_TABSTOP as i32) as u32,
            0,
            530,
            482,
            120,
            30,
            hwnd,
            IDC_HELP_CLOSE,
            hinst,
            font_bold,
        );

        APP_STATE.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(st) = guard.as_mut() {
                    st.help_hwnd = hwnd;
                    st.help_ctrls = Some(HelpControls {
                        edit_help,
                        btn_open_repo,
                        btn_close,
                    });
                }
            }
        });
    }

    fn show_error(parent: HWND, msg: &str) {
        let tr = strings(current_lang());
        let title_w = wide(tr.dialog_config_error_title);
        let msg_w = wide(msg);
        unsafe {
            MessageBoxW(parent, msg_w.as_ptr(), title_w.as_ptr(), MB_OK | MB_ICONERROR);
        }
    }

    fn show_info(parent: HWND, title: &str, msg: &str) {
        let title_w = wide(title);
        let msg_w = wide(msg);
        unsafe {
            MessageBoxW(
                parent,
                msg_w.as_ptr(),
                title_w.as_ptr(),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }

    fn sync_mode_radios(st: &GuiState, mode: DisplaySourceMode) {
        set_checked(st.radio_cpu_temp, mode == DisplaySourceMode::CpuTemp);
        set_checked(st.radio_gpu_temp, mode == DisplaySourceMode::GpuTemp);
        set_checked(st.radio_cpu_usage, mode == DisplaySourceMode::CpuUsage);
        set_checked(st.radio_gpu_usage, mode == DisplaySourceMode::GpuUsage);
        set_checked(st.radio_ram_usage, mode == DisplaySourceMode::RamUsage);
        set_checked(st.radio_manual, mode == DisplaySourceMode::Manual);
        set_checked(st.radio_url, mode == DisplaySourceMode::Url);
        set_checked(st.radio_endpoint, mode == DisplaySourceMode::Endpoint);
    }

    fn selected_mode_from_ui(st: &GuiState) -> DisplaySourceMode {
        if is_checked(st.radio_gpu_temp) {
            DisplaySourceMode::GpuTemp
        } else if is_checked(st.radio_cpu_usage) {
            DisplaySourceMode::CpuUsage
        } else if is_checked(st.radio_gpu_usage) {
            DisplaySourceMode::GpuUsage
        } else if is_checked(st.radio_ram_usage) {
            DisplaySourceMode::RamUsage
        } else if is_checked(st.radio_manual) {
            DisplaySourceMode::Manual
        } else if is_checked(st.radio_url) {
            DisplaySourceMode::Url
        } else if is_checked(st.radio_endpoint) {
            DisplaySourceMode::Endpoint
        } else {
            DisplaySourceMode::CpuTemp
        }
    }

    fn collect_and_apply_main_ui(hwnd: HWND) {
        let form = APP_STATE.with(|cell| {
            let Ok(guard) = cell.try_borrow() else {
                return None;
            };
            let st = guard.as_ref()?;
            Some((
                st.config.clone(),
                selected_mode_from_ui(st),
                get_text(st.edit_manual),
            ))
        });

        let Some((mut new_cfg, mode, manual_raw)) = form else {
            return;
        };
        let tr = strings(new_cfg.display.language);

        let manual_val: u8 = match manual_raw.trim().parse::<u32>() {
            Ok(v) => v.min(RiseModeAa88Encoder::MAX_DISPLAY_VALUE as u32) as u8,
            Err(_) => {
                show_error(hwnd, tr.err_invalid_manual);
                return;
            }
        };

        new_cfg.display.set_active_mode(mode);
        new_cfg.display.manual_value = manual_val;
        if mode == DisplaySourceMode::Endpoint {
            new_cfg.display.endpoint_enabled = true;
        }

        if let Err(err) = new_cfg.validate(false) {
            show_error(hwnd, &err.to_string());
            return;
        }

        APP_STATE.with(|cell| {
            let Ok(mut guard) = cell.try_borrow_mut() else {
                return;
            };
            if let Some(st) = guard.as_mut() {
                set_text(st.edit_manual, &manual_val.to_string());
                if mode == DisplaySourceMode::Endpoint {
                    if let Some(sc) = st.settings_ctrls.as_ref() {
                        set_checked(sc.check_endpoint, true);
                    }
                }
                st.config = new_cfg.clone();
                sync_admin_banner(st, mode, false);
                st.controller.send(ControllerCommand::ApplyConfig(new_cfg));
            }
        });
    }

    fn icon_sizes() -> (i32, i32) {
        let small = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 32);
        let big = unsafe { GetSystemMetrics(SM_CXICON) }.clamp(32, 64);
        (small.max(32), big)
    }

    fn apply_window_icons(hwnd: HWND, small: HICON, big: HICON) {
        unsafe {
            if !small.is_null() {
                SetClassLongPtrW(hwnd, GCLP_HICONSM, small as isize);
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, small as LPARAM);
            }
            if !big.is_null() {
                SetClassLongPtrW(hwnd, GCLP_HICON, big as isize);
                SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, big as LPARAM);
            }
        }
    }

    fn refresh_icons(st: &mut GuiState, snapshot: &ControllerStatus) {
        let lang = st.config.display.language;
        let (small_sz, big_sz) = icon_sizes();
        if st.config.display.static_icon {
            if st.icons_are_static {
                return;
            }
            let new_small = create_numeric_icon(Some(STATIC_ICON_VALUE), true, small_sz);
            let new_big = create_numeric_icon(Some(STATIC_ICON_VALUE), true, big_sz);
            let tip = format!("Rise Mode Display ({STATIC_ICON_VALUE})");
            if !new_small.is_null() {
                tray_modify(st.hwnd, new_small, &tip);
            }
            apply_window_icons(st.hwnd, new_small, new_big);
            if !new_small.is_null() {
                if !st.current_icon.is_null() {
                    unsafe {
                        DestroyIcon(st.current_icon);
                    }
                }
                st.current_icon = new_small;
            }
            if !new_big.is_null() {
                if !st.current_big_icon.is_null() {
                    unsafe {
                        DestroyIcon(st.current_big_icon);
                    }
                }
                st.current_big_icon = new_big;
            }
            st.icons_are_static = true;
            return;
        }

        let big = match snapshot.display_value {
            Some(v) => format!("{v:02}"),
            None => "--".to_string(),
        };
        let new_small_icon =
            create_numeric_icon(snapshot.display_value, snapshot.hid_connected, small_sz);
        let new_big_icon =
            create_numeric_icon(snapshot.display_value, snapshot.hid_connected, big_sz);
        let tip = format!(
            "Rise Mode: {} ({})",
            big,
            mode_label(lang, snapshot.active_mode)
        );
        if !new_small_icon.is_null() {
            tray_modify(st.hwnd, new_small_icon, &tip);
        }
        apply_window_icons(st.hwnd, new_small_icon, new_big_icon);
        if !new_small_icon.is_null() {
            if !st.current_icon.is_null() {
                unsafe {
                    DestroyIcon(st.current_icon);
                }
            }
            st.current_icon = new_small_icon;
        }
        if !new_big_icon.is_null() {
            if !st.current_big_icon.is_null() {
                unsafe {
                    DestroyIcon(st.current_big_icon);
                }
            }
            st.current_big_icon = new_big_icon;
        }
        st.icons_are_static = false;
    }

    fn refresh_view(st: &mut GuiState, snapshot: &ControllerStatus) {
        let lang = st.config.display.language;
        let tr = strings(lang);

        let big = match snapshot.display_value {
            Some(v) => format!("{v:02}"),
            None => "--".to_string(),
        };
        set_text(st.lbl_big_value, &big);
        set_text(
            st.lbl_source,
            &format!(
                "{}  ·  {}",
                mode_label(lang, snapshot.active_mode),
                format_source_label(lang, &snapshot.source_label)
            ),
        );
        let hid_text = format_hid_status(
            lang,
            snapshot.hid_connected,
            st.config.device.vendor_id,
            st.config.device.product_id,
            &snapshot.hid_message,
        );
        set_text(st.lbl_hid, &hid_text);

        let err_line = if let Some(err) = &snapshot.last_error {
            format!(
                "{}\r\n{}",
                tr.status_warning_prefix,
                err.replace(" | ", "\r\n• ")
                    .replace('\n', "\r\n")
                    .replace("\r\r\n", "\r\n")
            )
        } else if snapshot.endpoint_running {
            format!(
                "{} {}/value",
                tr.status_endpoint_active_prefix, snapshot.endpoint_addr
            )
        } else {
            tr.status_ok.to_string()
        };
        set_text(st.lbl_error, &err_line);
        sync_admin_banner(st, snapshot.active_mode, false);

        refresh_icons(st, snapshot);
    }

    fn show_window_front(hwnd: HWND) {
        let icons = APP_STATE.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|g| g.as_ref().map(|st| (st.current_icon, st.current_big_icon)))
        });
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
        if let Some((small, big)) = icons {
            apply_window_icons(hwnd, small, big);
        }
    }

    fn show_tray_menu(hwnd: HWND) {
        let (mode, lang) = APP_STATE.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|g| {
                    g.as_ref()
                        .map(|st| (st.controller.snapshot().active_mode, st.config.display.language))
                })
                .unwrap_or((DisplaySourceMode::CpuTemp, UiLanguage::PtBr))
        });
        let tr = strings(lang);

        let menu_flag = |m: DisplaySourceMode| -> u32 {
            if mode == m {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            }
        };

        let cmd = unsafe {
            let menu = CreatePopupMenu();
            let add = |id: usize, flags: u32, label: &str| {
                let w = wide(label);
                AppendMenuW(menu, flags, id, w.as_ptr());
            };

            add(IDM_SHOW, MF_STRING, tr.tray_open_window);
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            add(
                IDM_CPU_TEMP,
                menu_flag(DisplaySourceMode::CpuTemp),
                mode_label(lang, DisplaySourceMode::CpuTemp),
            );
            add(
                IDM_GPU_TEMP,
                menu_flag(DisplaySourceMode::GpuTemp),
                mode_label(lang, DisplaySourceMode::GpuTemp),
            );
            add(
                IDM_CPU_USAGE,
                menu_flag(DisplaySourceMode::CpuUsage),
                mode_label(lang, DisplaySourceMode::CpuUsage),
            );
            add(
                IDM_GPU_USAGE,
                menu_flag(DisplaySourceMode::GpuUsage),
                mode_label(lang, DisplaySourceMode::GpuUsage),
            );
            add(
                IDM_RAM_USAGE,
                menu_flag(DisplaySourceMode::RamUsage),
                mode_label(lang, DisplaySourceMode::RamUsage),
            );
            add(
                IDM_MANUAL,
                menu_flag(DisplaySourceMode::Manual),
                mode_label(lang, DisplaySourceMode::Manual),
            );
            add(
                IDM_URL,
                menu_flag(DisplaySourceMode::Url),
                mode_label(lang, DisplaySourceMode::Url),
            );
            add(
                IDM_ENDPOINT,
                menu_flag(DisplaySourceMode::Endpoint),
                mode_label(lang, DisplaySourceMode::Endpoint),
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            add(IDM_SETTINGS, MF_STRING, tr.tray_settings);
            add(IDM_HELP, MF_STRING, tr.tray_help);
            add(IDM_EXIT, MF_STRING, tr.tray_exit);

            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            let picked = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                hwnd,
                ptr::null(),
            );
            DestroyMenu(menu);
            picked as usize
        };

        let switch_mode = |new_mode: DisplaySourceMode| {
            APP_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        st.config.display.set_active_mode(new_mode);
                        if new_mode == DisplaySourceMode::Endpoint {
                            st.config.display.endpoint_enabled = true;
                            if let Some(sc) = st.settings_ctrls.as_ref() {
                                set_checked(sc.check_endpoint, true);
                            }
                        }
                        sync_mode_radios(st, new_mode);
                        sync_admin_banner(st, new_mode, false);
                        st.controller.send(ControllerCommand::SetMode(new_mode));
                    }
                }
            });
        };

        match cmd {
            IDM_SHOW => show_window_front(hwnd),
            IDM_CPU_TEMP => switch_mode(DisplaySourceMode::CpuTemp),
            IDM_GPU_TEMP => switch_mode(DisplaySourceMode::GpuTemp),
            IDM_CPU_USAGE => switch_mode(DisplaySourceMode::CpuUsage),
            IDM_GPU_USAGE => switch_mode(DisplaySourceMode::GpuUsage),
            IDM_RAM_USAGE => switch_mode(DisplaySourceMode::RamUsage),
            IDM_MANUAL => switch_mode(DisplaySourceMode::Manual),
            IDM_URL => switch_mode(DisplaySourceMode::Url),
            IDM_ENDPOINT => switch_mode(DisplaySourceMode::Endpoint),
            IDM_SETTINGS => open_settings_window(hwnd),
            IDM_HELP => open_help_window(hwnd),
            IDM_EXIT => {
                APP_STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(st) = guard.as_mut() {
                            st.exiting = true;
                        }
                    }
                });
                unsafe {
                    DestroyWindow(hwnd);
                }
            }
            _ => {}
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let mut taskbar_msg = 0u32;
        APP_STATE.with(|cell| {
            if let Ok(guard) = cell.try_borrow() {
                if let Some(st) = guard.as_ref() {
                    taskbar_msg = st.taskbar_created_msg;
                }
            }
        });

        if taskbar_msg != 0 && msg == taskbar_msg {
            APP_STATE.with(|cell| {
                if let Ok(guard) = cell.try_borrow() {
                    if let Some(st) = guard.as_ref() {
                        let tip = if st.config.display.static_icon {
                            format!("Rise Mode Display ({STATIC_ICON_VALUE})")
                        } else {
                            let snap = st.controller.snapshot();
                            let big = snap
                                .display_value
                                .map(|v| format!("{v:02}"))
                                .unwrap_or_else(|| "--".to_string());
                            format!(
                                "Rise Mode: {} ({})",
                                big,
                                mode_label(st.config.display.language, snap.active_mode)
                            )
                        };
                        tray_add(st.hwnd, st.current_icon, &tip);
                    }
                }
            });
            return 0;
        }

        match msg {
            WM_STATUS_UPDATE => {
                APP_STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(st) = guard.as_mut() {
                            let snap = st.controller.snapshot();
                            refresh_view(st, &snap);
                        }
                    }
                });
                0
            }
            WM_TRAY_ICON => {
                let ev = (lparam & 0xFFFF) as u32;
                if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                    show_window_front(hwnd);
                } else if ev == WM_RBUTTONUP {
                    show_tray_menu(hwnd);
                }
                0
            }
            WM_COMMAND => {
                let id = wparam & 0xFFFF;
                match id {
                    IDC_BTN_APPLY => collect_and_apply_main_ui(hwnd),
                    IDC_BTN_SETTINGS => open_settings_window(hwnd),
                    IDC_BTN_HELP => open_help_window(hwnd),
                    IDC_BTN_HIDE => {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                    IDC_BTN_QUIT => {
                        APP_STATE.with(|cell| {
                            if let Ok(mut guard) = cell.try_borrow_mut() {
                                if let Some(st) = guard.as_mut() {
                                    st.exiting = true;
                                }
                            }
                        });
                        DestroyWindow(hwnd);
                    }
                    IDC_RADIO_CPU_TEMP
                    | IDC_RADIO_GPU_TEMP
                    | IDC_RADIO_CPU_USAGE
                    | IDC_RADIO_GPU_USAGE
                    | IDC_RADIO_RAM_USAGE => {
                        APP_STATE.with(|cell| {
                            if let Ok(mut guard) = cell.try_borrow_mut() {
                                if let Some(st) = guard.as_mut() {
                                    let mode = selected_mode_from_ui(st);
                                    st.config.display.set_active_mode(mode);
                                    sync_admin_banner(st, mode, false);
                                    st.controller.send(ControllerCommand::SetMode(mode));
                                }
                            }
                        });
                    }
                    IDC_RADIO_MANUAL | IDC_RADIO_URL | IDC_RADIO_ENDPOINT => {
                        APP_STATE.with(|cell| {
                            if let Ok(mut guard) = cell.try_borrow_mut() {
                                if let Some(st) = guard.as_mut() {
                                    let mode = selected_mode_from_ui(st);
                                    sync_admin_banner(st, mode, false);
                                }
                            }
                        });
                    }
                    _ => {}
                }
                0
            }
            WM_QUERYENDSESSION => 1,
            WM_ENDSESSION => {
                if wparam != 0 {
                    APP_STATE.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(st) = guard.as_mut() {
                                st.exiting = true;
                            }
                        }
                    });
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_CLOSE => {
                let exiting = APP_STATE.with(|cell| {
                    cell.try_borrow()
                        .ok()
                        .and_then(|g| g.as_ref().map(|s| s.exiting))
                        .unwrap_or(true)
                });
                if exiting {
                    DestroyWindow(hwnd);
                } else {
                    ShowWindow(hwnd, SW_HIDE);
                }
                0
            }
            WM_DESTROY => {
                tray_delete(hwnd);
                SetClassLongPtrW(hwnd, GCLP_HICON, 0);
                SetClassLongPtrW(hwnd, GCLP_HICONSM, 0);
                let taken = APP_STATE.with(|cell| {
                    cell.try_borrow_mut().ok().and_then(|mut g| g.take())
                });
                if let Some(st) = taken {
                    if !st.current_icon.is_null() {
                        DestroyIcon(st.current_icon);
                    }
                    if !st.current_big_icon.is_null() {
                        DestroyIcon(st.current_big_icon);
                    }
                    if !st.gear_icon.is_null() {
                        DestroyIcon(st.gear_icon);
                    }
                    if !st.warn_bg_brush.is_null() {
                        DeleteObject(st.warn_bg_brush as HGDIOBJ);
                    }
                    DeleteObject(st.font_ui as HGDIOBJ);
                    DeleteObject(st.font_bold as HGDIOBJ);
                    DeleteObject(st.font_big as HGDIOBJ);
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn run_gui(cfg: AppConfig, config_path: PathBuf, start_hidden: bool) -> Result<(), String> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            // Define um AppUserModelID explícito antes de criar a janela para que a barra de
            // tarefas do Windows 10/11 exiba o ícone dinâmico (WM_SETICON) em vez de travar no
            // ícone estático em cache do atalho .lnk do Menu Iniciar.
            let aumid = wide("RustyModeWc.LiveDisplay");
            let _ = SetCurrentProcessExplicitAppUserModelID(aumid.as_ptr());
        }

        let lang = cfg.display.language;
        let tr = strings(lang);

        let hinst: HINSTANCE = unsafe { GetModuleHandleW(ptr::null()) };
        let class_name = wide("RustyModeWcWindowClass");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
            hbrBackground: (COLOR_BTNFACE + 1) as _,
            lpszClassName: class_name.as_ptr(),
            ..Default::default()
        };

        let atom = unsafe { RegisterClassW(&wc) };
        if atom == 0 {
            return Err("falha ao registrar classe de janela Win32".to_string());
        }

        let is_admin = is_process_admin();
        let initial_banner = !is_admin && cfg.display.active_mode() == DisplaySourceMode::CpuTemp;
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let (outer_w, outer_h) = outer_window_size(
            style,
            MAIN_CLIENT_W,
            MAIN_CLIENT_H_BASE + if initial_banner { BANNER_H } else { 0 },
        );

        let title = wide(tr.main_title);
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                outer_w,
                outer_h,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };

        if hwnd.is_null() {
            return Err("falha ao criar janela principal".to_string());
        }

        let font_ui = create_font(-14, FW_NORMAL_I32, "Segoe UI");
        let font_bold = create_font(-14, FW_BOLD_I32, "Segoe UI");
        let font_big = create_font(-44, FW_BOLD_I32, "Segoe UI");

        let warn_bg_brush = unsafe { CreateSolidBrush(rgb(254, 226, 226)) };
        let banner_class = wide("RustyModeWcBannerClass");
        let banner_wc = WNDCLASSW {
            lpfnWndProc: Some(banner_wnd_proc),
            hInstance: hinst,
            hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
            hbrBackground: warn_bg_brush,
            lpszClassName: banner_class.as_ptr(),
            ..Default::default()
        };
        unsafe {
            RegisterClassW(&banner_wc);
        }
        let banner_hwnd = unsafe {
            CreateWindowExW(
                0,
                banner_class.as_ptr(),
                wide("").as_ptr(),
                WS_CHILD,
                0,
                0,
                MAIN_CLIENT_W,
                BANNER_H,
                hwnd,
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        let lbl_admin_warn = create_ctrl(
            "STATIC",
            tr.admin_banner_text,
            (SS_LEFT_I32 | SS_CENTERIMAGE_I32) as u32,
            0,
            14,
            6,
            320,
            32,
            banner_hwnd,
            0,
            hinst,
            font_bold,
        );
        let btn_restart_admin = create_ctrl(
            "BUTTON",
            tr.btn_restart_admin,
            WS_TABSTOP,
            0,
            342,
            8,
            148,
            28,
            banner_hwnd,
            IDC_BTN_RESTART_ADMIN,
            hinst,
            font_ui,
        );

        let mut body_layout = Vec::with_capacity(20);
        let mut add_body = |ctrl: HWND, x: i32, y: i32, w: i32, h: i32| {
            body_layout.push((ctrl, x, y, w, h));
            ctrl
        };

        let grp_status = add_body(
            create_ctrl(
                "BUTTON",
                tr.grp_status,
                BS_GROUPBOX as u32,
                0,
                14,
                12,
                476,
                186,
                hwnd,
                0,
                hinst,
                font_bold,
            ),
            14,
            12,
            476,
            186,
        );

        let lbl_big_value = add_body(
            create_ctrl(
                "STATIC",
                "--",
                (SS_CENTER_I32 | SS_CENTERIMAGE_I32) as u32,
                0,
                26,
                34,
                88,
                66,
                hwnd,
                0,
                hinst,
                font_big,
            ),
            26,
            34,
            88,
            66,
        );
        let lbl_source = add_body(
            create_ctrl(
                "STATIC",
                tr.status_initializing,
                SS_LEFT_I32 as u32,
                0,
                122,
                40,
                274,
                22,
                hwnd,
                0,
                hinst,
                font_bold,
            ),
            122,
            40,
            274,
            22,
        );
        let lbl_hid = add_body(
            create_ctrl(
                "STATIC",
                tr.status_connecting_hid,
                SS_LEFT_I32 as u32,
                0,
                122,
                66,
                274,
                26,
                hwnd,
                0,
                hinst,
                font_ui,
            ),
            122,
            66,
            274,
            26,
        );

        let gear_icon = create_gear_icon(20);
        let btn_settings = if !gear_icon.is_null() {
            let b = create_ctrl(
                "BUTTON",
                "",
                (BS_ICON | WS_TABSTOP as i32) as u32,
                0,
                404,
                34,
                34,
                34,
                hwnd,
                IDC_BTN_SETTINGS,
                hinst,
                font_ui,
            );
            unsafe {
                SendMessageW(b, BM_SETIMAGE, IMAGE_ICON as WPARAM, gear_icon as LPARAM);
            }
            b
        } else {
            create_ctrl(
                "BUTTON",
                "⚙",
                WS_TABSTOP,
                0,
                404,
                34,
                34,
                34,
                hwnd,
                IDC_BTN_SETTINGS,
                hinst,
                font_bold,
            )
        };
        add_body(btn_settings, 404, 34, 34, 34);

        let help_icon: HICON = unsafe {
            LoadImageW(ptr::null_mut(), IDI_QUESTION, IMAGE_ICON, 20, 20, LR_SHARED) as HICON
        };
        let btn_help = if !help_icon.is_null() {
            let b = create_ctrl(
                "BUTTON",
                "",
                (BS_ICON | WS_TABSTOP as i32) as u32,
                0,
                442,
                34,
                34,
                34,
                hwnd,
                IDC_BTN_HELP,
                hinst,
                font_ui,
            );
            unsafe {
                SendMessageW(b, BM_SETIMAGE, IMAGE_ICON as WPARAM, help_icon as LPARAM);
            }
            b
        } else {
            create_ctrl(
                "BUTTON",
                "?",
                WS_TABSTOP,
                0,
                442,
                34,
                34,
                34,
                hwnd,
                IDC_BTN_HELP,
                hinst,
                font_bold,
            )
        };
        add_body(btn_help, 442, 34, 34, 34);

        let lbl_error = add_body(
            create_ctrl(
                "EDIT",
                "",
                ((ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32)
                    | WS_VSCROLL
                    | (WS_TABSTOP as u32),
                WS_EX_CLIENTEDGE,
                26,
                106,
                452,
                78,
                hwnd,
                0,
                hinst,
                font_ui,
            ),
            26,
            106,
            452,
            78,
        );

        let grp_source = add_body(
            create_ctrl(
                "BUTTON",
                tr.grp_source,
                BS_GROUPBOX as u32,
                0,
                14,
                208,
                476,
                144,
                hwnd,
                0,
                hinst,
                font_bold,
            ),
            14,
            208,
            476,
            144,
        );

        let radio_cpu_temp = add_body(
            create_ctrl(
                "BUTTON",
                tr.radio_cpu_temp,
                (BS_AUTORADIOBUTTON | WS_GROUP as i32) as u32,
                0,
                28,
                234,
                215,
                24,
                hwnd,
                IDC_RADIO_CPU_TEMP,
                hinst,
                font_ui,
            ),
            28,
            234,
            215,
            24,
        );
        let radio_gpu_temp = add_body(
            create_ctrl(
                "BUTTON",
                tr.radio_gpu_temp,
                BS_AUTORADIOBUTTON as u32,
                0,
                260,
                234,
                215,
                24,
                hwnd,
                IDC_RADIO_GPU_TEMP,
                hinst,
                font_ui,
            ),
            260,
            234,
            215,
            24,
        );
        let radio_cpu_usage = add_body(
            create_ctrl(
                "BUTTON",
                tr.radio_cpu_usage,
                BS_AUTORADIOBUTTON as u32,
                0,
                28,
                262,
                215,
                24,
                hwnd,
                IDC_RADIO_CPU_USAGE,
                hinst,
                font_ui,
            ),
            28,
            262,
            215,
            24,
        );
        let radio_gpu_usage = add_body(
            create_ctrl(
                "BUTTON",
                tr.radio_gpu_usage,
                BS_AUTORADIOBUTTON as u32,
                0,
                260,
                262,
                215,
                24,
                hwnd,
                IDC_RADIO_GPU_USAGE,
                hinst,
                font_ui,
            ),
            260,
            262,
            215,
            24,
        );
        let radio_ram_usage = add_body(
            create_ctrl(
                "BUTTON",
                tr.radio_ram_usage,
                BS_AUTORADIOBUTTON as u32,
                0,
                28,
                290,
                215,
                24,
                hwnd,
                IDC_RADIO_RAM_USAGE,
                hinst,
                font_ui,
            ),
            28,
            290,
            215,
            24,
        );
        let radio_url = add_body(
            create_ctrl(
                "BUTTON",
                tr.radio_url,
                BS_AUTORADIOBUTTON as u32,
                0,
                260,
                290,
                215,
                24,
                hwnd,
                IDC_RADIO_URL,
                hinst,
                font_ui,
            ),
            260,
            290,
            215,
            24,
        );
        let radio_endpoint = add_body(
            create_ctrl(
                "BUTTON",
                tr.radio_endpoint,
                BS_AUTORADIOBUTTON as u32,
                0,
                28,
                318,
                215,
                24,
                hwnd,
                IDC_RADIO_ENDPOINT,
                hinst,
                font_ui,
            ),
            28,
            318,
            215,
            24,
        );
        let radio_manual = add_body(
            create_ctrl(
                "BUTTON",
                tr.radio_manual,
                BS_AUTORADIOBUTTON as u32,
                0,
                260,
                318,
                125,
                24,
                hwnd,
                IDC_RADIO_MANUAL,
                hinst,
                font_ui,
            ),
            260,
            318,
            125,
            24,
        );
        let edit_manual = add_body(
            create_ctrl(
                "EDIT",
                &cfg.display.manual_value.min(99).to_string(),
                (ES_NUMBER | WS_TABSTOP as i32) as u32,
                WS_EX_CLIENTEDGE,
                390,
                317,
                64,
                25,
                hwnd,
                IDC_EDIT_MANUAL,
                hinst,
                font_ui,
            ),
            390,
            317,
            64,
            25,
        );

        let btn_apply = add_body(
            create_ctrl(
                "BUTTON",
                tr.btn_apply,
                (BS_DEFPUSHBUTTON_I32 | WS_TABSTOP as i32) as u32,
                0,
                14,
                364,
                160,
                32,
                hwnd,
                IDC_BTN_APPLY,
                hinst,
                font_bold,
            ),
            14,
            364,
            160,
            32,
        );
        let btn_hide = add_body(
            create_ctrl(
                "BUTTON",
                tr.btn_hide,
                WS_TABSTOP,
                0,
                184,
                364,
                166,
                32,
                hwnd,
                IDC_BTN_HIDE,
                hinst,
                font_ui,
            ),
            184,
            364,
            166,
            32,
        );
        let btn_quit = add_body(
            create_ctrl(
                "BUTTON",
                tr.btn_quit,
                WS_TABSTOP,
                0,
                360,
                364,
                130,
                32,
                hwnd,
                IDC_BTN_QUIT,
                hinst,
                font_ui,
            ),
            360,
            364,
            130,
            32,
        );

        let hwnd_addr = hwnd as usize;
        let on_update = Arc::new(move || unsafe {
            PostMessageW(hwnd_addr as HWND, WM_STATUS_UPDATE, 0, 0);
        });

        let controller = DisplayController::start(cfg.clone(), config_path.clone(), Some(on_update));
        let initial_static = cfg.display.static_icon;
        let (small_sz, big_sz) = icon_sizes();
        let (initial_icon, initial_big_icon, initial_tip) = if initial_static {
            (
                create_numeric_icon(Some(STATIC_ICON_VALUE), true, small_sz),
                create_numeric_icon(Some(STATIC_ICON_VALUE), true, big_sz),
                format!("Rise Mode Display ({STATIC_ICON_VALUE})"),
            )
        } else {
            (
                create_numeric_icon(None, false, small_sz),
                create_numeric_icon(None, false, big_sz),
                tr.tray_initializing_tip.to_string(),
            )
        };
        let taskbar_msg_name = wide("TaskbarCreated");
        let taskbar_created_msg = unsafe { RegisterWindowMessageW(taskbar_msg_name.as_ptr()) };

        apply_window_icons(hwnd, initial_icon, initial_big_icon);
        tray_add(hwnd, initial_icon, &initial_tip);

        let mut state = GuiState {
            hwnd,
            banner_hwnd,
            lbl_admin_warn,
            btn_restart_admin,
            warn_bg_brush,
            banner_visible: false,
            body_layout,
            settings_hwnd: ptr::null_mut(),
            settings_ctrls: None,
            help_hwnd: ptr::null_mut(),
            help_ctrls: None,
            config: cfg.clone(),
            config_path,
            controller,
            taskbar_created_msg,
            current_icon: initial_icon,
            current_big_icon: initial_big_icon,
            gear_icon,
            icons_are_static: initial_static,
            is_admin,
            exiting: false,
            grp_status,
            lbl_big_value,
            lbl_source,
            lbl_hid,
            lbl_error,
            grp_source,
            radio_cpu_temp,
            radio_gpu_temp,
            radio_cpu_usage,
            radio_gpu_usage,
            radio_ram_usage,
            radio_manual,
            radio_url,
            radio_endpoint,
            edit_manual,
            btn_apply,
            btn_hide,
            btn_quit,
            font_ui,
            font_bold,
            font_big,
        };
        sync_mode_radios(&state, cfg.display.active_mode());
        sync_admin_banner(&mut state, cfg.display.active_mode(), true);

        APP_STATE.with(|cell| {
            *cell.borrow_mut() = Some(state);
        });

        if !start_hidden {
            unsafe {
                ShowWindow(hwnd, SW_SHOW);
            }
        }

        let mut msg = MSG::default();
        unsafe {
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;
    use crate::config::AppConfig;

    pub fn run_gui(
        _cfg: AppConfig,
        _config_path: PathBuf,
        _start_hidden: bool,
    ) -> Result<(), String> {
        Err("interface gráfica Win32 disponível apenas no Windows".to_string())
    }
}

pub use imp::run_gui;
