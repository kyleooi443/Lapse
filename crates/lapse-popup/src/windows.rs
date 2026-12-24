use crate::{Answer, Prompt};
use std::cell::Cell;
use std::ffi::c_void;
use std::path::Path;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW, NotifyWinEvent};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_RETURN};
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGetFileInfoW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

#[doc(hidden)]
pub const CLASS: PCWSTR = w!("LapsePopup");
/// The first button. Lower numbers have a meaning in Windows, such as 2 for Escape.
const FIRST_ID: usize = 100;
const TIMER: usize = 1;

/// Shows the popup and waits for an answer. Uses the calling thread for its messages.
pub fn ask(prompt: &Prompt) -> Answer {
    run(prompt, false)
}

/// `ask` with the popup off-screen, so tests do not disturb the user.
#[doc(hidden)]
pub fn ask_unseen(prompt: &Prompt) -> Answer {
    run(prompt, true)
}

struct State {
    answer: Cell<Option<Answer>>,
    /// The button that has the keyboard while the popup is active.
    focus: Cell<HWND>,
    escape: usize,
    colors: Colors,
    back: HBRUSH,
    /// Windows 10 draws no edge around the popup.
    edge: Cell<bool>,
    scale: f32,
}

impl State {
    /// The first answer counts.
    fn choose(&self, window: HWND, answer: Answer) {
        if self.answer.get().is_none() {
            self.answer.set(Some(answer));
        }
        // Wakes the loop in `wait`, which a press by a screen reader would not.
        // SAFETY: posts an empty message.
        let _ = unsafe { PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0)) };
    }
}

fn run(prompt: &Prompt, unseen: bool) -> Answer {
    // SAFETY: all windows, fonts and brushes are made, used and freed on this thread. `state`
    // outlives the window, which is destroyed before this returns.
    unsafe {
        // Fails if the program already chose, which is fine.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (area, scale) = screen();
        let colors = Colors::read();
        let state = State {
            answer: Cell::new(None),
            focus: Cell::default(),
            escape: prompt.escape,
            back: CreateSolidBrush(colors.back),
            colors,
            edge: Cell::new(false),
            scale,
        };
        let (normal, bold) = (font(scale, 400), font(scale, 600));
        let icon = prompt.file.and_then(file_icon);
        let answer = match build(prompt, &state, area, [normal, bold], icon, unseen) {
            Ok(window) => {
                let answer = wait(window, prompt, &state);
                let _ = DestroyWindow(window);
                answer
            }
            // Nobody could see the question, so nobody answered it.
            Err(_) => Answer::TimedOut,
        };
        for object in [normal.into(), bold.into(), HGDIOBJ::from(state.back)] {
            let _ = DeleteObject(object);
        }
        if let Some(icon) = icon {
            let _ = DestroyIcon(icon);
        }
        answer
    }
}

/// # Safety
/// `state` must outlive the window.
unsafe fn build(
    prompt: &Prompt,
    state: &State,
    area: RECT,
    [normal, bold]: [HFONT; 2],
    icon: Option<HICON>,
    unseen: bool,
) -> windows::core::Result<HWND> {
    let px = |size: i32| (size as f32 * state.scale).round() as i32;
    // SAFETY: strings live through each call, and handles belong to this thread.
    unsafe {
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        // Fails the second time, when the class is already there.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: module,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            style: CS_DROPSHADOW,
            ..Default::default()
        });

        let labels = prompt.choices.iter().map(|text| {
            let width = measure(normal, text, 0).0 + px(24);
            (text, width.max(px(56)))
        });
        let labels: Vec<_> = labels.collect();
        let buttons: i32 = labels.iter().map(|(_, width)| width + px(8)).sum();
        let margin = px(16);
        let width = (buttons - px(8)).max(px(360)) + 2 * margin;
        let left = margin + icon.map_or(0, |_| px(32) + px(12));
        let text_width = width - left - margin;
        let title = shorten(prompt.title, |text| measure(bold, text, 0).0 <= text_width);
        let title_height = measure(bold, &title, 0).1;
        let detail_height = measure(normal, prompt.detail, text_width).1;
        let row = margin + (title_height + px(2) + detail_height).max(px(32)) + px(16);
        let height = row + px(32) + margin;

        // Bottom right, where Windows shows its own notifications.
        let (x, y) = if unseen {
            (-20_000, -20_000)
        } else {
            (area.right - width - px(12), area.bottom - height - px(12))
        };
        // The whole title is the window's name, so a screen reader reads all of it.
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_APPWINDOW,
            CLASS,
            &HSTRING::from(prompt.title),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(module),
            None,
        )?;
        SetWindowLongPtrW(window, GWLP_USERDATA, std::ptr::from_ref(state) as isize);
        let round = DWMWCP_ROUND;
        let rounded = DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const round).cast(),
            size_of_val(&round) as u32,
        );
        state.edge.set(rounded.is_err());

        let child = |class, text: &str, style: u32, id: usize, font: HFONT, at: [i32; 4]| {
            let child = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                &HSTRING::from(text),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                at[0],
                at[1],
                at[2],
                at[3],
                Some(window),
                Some(HMENU(id as *mut c_void)),
                Some(module),
                None,
            )?;
            SendMessageW(child, WM_SETFONT, Some(WPARAM(font.0 as usize)), None);
            windows::core::Result::Ok(child)
        };
        const SS_ICON: u32 = 3;
        const SS_NOPREFIX: u32 = 0x80;
        const SS_REALSIZECONTROL: u32 = 0x40;
        if let Some(icon) = icon {
            let at = [margin, margin, px(32), px(32)];
            let view = child(
                w!("STATIC"),
                "",
                SS_ICON | SS_REALSIZECONTROL,
                0,
                normal,
                at,
            )?;
            const STM_SETICON: u32 = 0x170;
            let icon = WPARAM(icon.0 as usize);
            SendMessageW(view, STM_SETICON, Some(icon), None);
            // In the taskbar and Alt+Tab.
            let icon = Some(LPARAM(icon.0 as isize));
            SendMessageW(window, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), icon);
        }
        let at = [left, margin, text_width, title_height];
        child(w!("STATIC"), &title, SS_NOPREFIX, 0, bold, at)?;
        let top = margin + title_height + px(2);
        let at = [left, top, text_width, detail_height];
        child(w!("STATIC"), prompt.detail, SS_NOPREFIX, 1, normal, at)?;

        let mut x = margin;
        for (index, (text, button)) in labels.iter().enumerate() {
            let at = if index == prompt.escape {
                width - margin - button
            } else {
                x += button + px(8);
                x - button - px(8)
            };
            let style = BS_OWNERDRAW as u32 | WS_TABSTOP.0;
            let id = FIRST_ID + index;
            let view = child(
                w!("BUTTON"),
                text,
                style,
                id,
                normal,
                [at, row, *button, px(32)],
            )?;
            SetWindowLongPtrW(view, GWLP_WNDPROC, on_button_message as *const () as isize);
            if index == 0 {
                state.focus.set(view);
            }
        }
        // Does not take the keyboard from the program in use.
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        // Screen readers do not notice a window that opens without focus.
        NotifyWinEvent(EVENT_SYSTEM_ALERT, window, OBJID_ALERT.0, 0);
        Ok(window)
    }
}

/// # Safety
/// `window` must be the live popup that uses `state`.
unsafe fn wait(window: HWND, prompt: &Prompt, state: &State) -> Answer {
    let time = u32::try_from(prompt.timeout.as_millis()).unwrap_or(u32::MAX);
    let mut message = MSG::default();
    // SAFETY: the window belongs to this thread.
    unsafe {
        SetTimer(Some(window), TIMER, time, None);
        loop {
            if let Some(answer) = state.answer.get() {
                return answer;
            }
            if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                return Answer::TimedOut;
            }
            // Return would only press a default button, which this popup does not have.
            if message.message == WM_KEYDOWN && message.wParam.0 == usize::from(VK_RETURN.0) {
                SendMessageW(GetFocus(), BM_CLICK, None, None);
            } else if !IsDialogMessageW(window, &message).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

/// The system's own button can lose BM_CLICK, which screen readers send, while its window is not
/// active. This popup is not active when it opens, so it answers that message itself.
unsafe extern "system" fn on_button_message(
    button: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Windows calls this with a live button. Its class keeps the original procedure.
    unsafe {
        if message == BM_CLICK
            && let Ok(popup) = GetParent(button)
        {
            // The upper half stays 0, which is BN_CLICKED.
            let id = WPARAM(GetDlgCtrlID(button) as usize);
            return SendMessageW(popup, WM_COMMAND, Some(id), Some(LPARAM(button.0 as isize)));
        }
        let original = GetClassLongPtrW(button, GCLP_WNDPROC);
        CallWindowProcW(
            std::mem::transmute::<usize, WNDPROC>(original),
            button,
            message,
            wparam,
            lparam,
        )
    }
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: `build` stores a pointer to a state that outlives the window. Before that it is
    // null. For each message Windows passes the values that its documentation promises.
    unsafe {
        let pass = || DefWindowProcW(window, message, wparam, lparam);
        let state = GetWindowLongPtrW(window, GWLP_USERDATA) as *const State;
        let Some(state) = state.as_ref() else {
            return pass();
        };
        match message {
            WM_COMMAND => {
                let (id, notice) = (wparam.0 & 0xffff, wparam.0 >> 16 & 0xffff);
                if id == IDCANCEL.0 as usize {
                    state.choose(window, Answer::Choice(state.escape));
                } else if id >= FIRST_ID && notice == BN_CLICKED as usize {
                    state.choose(window, Answer::Choice(id - FIRST_ID));
                }
            }
            WM_CLOSE => state.choose(window, Answer::Choice(state.escape)),
            WM_TIMER => state.choose(window, Answer::TimedOut),
            WM_ACTIVATE if wparam.0 & 0xffff != 0 => {
                let _ = SetFocus(Some(state.focus.get()));
            }
            // Remembers the button for the next time the popup is active.
            WM_ACTIVATE => {
                let focus = GetFocus();
                if GetParent(focus).is_ok_and(|parent| parent == window) {
                    state.focus.set(focus);
                }
            }
            WM_ERASEBKGND => {
                let mut area = RECT::default();
                let _ = GetClientRect(window, &mut area);
                let canvas = HDC(wparam.0 as *mut c_void);
                FillRect(canvas, &area, state.back);
                if state.edge.get() {
                    let edge = CreateSolidBrush(state.colors.button);
                    FrameRect(canvas, &area, edge);
                    let _ = DeleteObject(edge.into());
                }
                return LRESULT(1);
            }
            WM_CTLCOLORSTATIC => {
                let canvas = HDC(wparam.0 as *mut c_void);
                let is_detail = GetDlgCtrlID(HWND(lparam.0 as *mut c_void)) == 1;
                let color = if is_detail {
                    state.colors.detail
                } else {
                    state.colors.text
                };
                SetTextColor(canvas, color);
                SetBkColor(canvas, state.colors.back);
                return LRESULT(state.back.0 as isize);
            }
            WM_DRAWITEM => {
                draw_button(&*(lparam.0 as *const DRAWITEMSTRUCT), state);
                return LRESULT(1);
            }
            _ => return pass(),
        }
        LRESULT(0)
    }
}

/// # Safety
/// `item` must come from a live WM_DRAWITEM message.
unsafe fn draw_button(item: &DRAWITEMSTRUCT, state: &State) {
    let is_escape = item.CtlID as usize == FIRST_ID + state.escape;
    let has = |flag: windows::Win32::UI::Controls::ODS_FLAGS| item.itemState.0 & flag.0 != 0;
    let (canvas, mut area) = (item.hDC, item.rcItem);
    let colors = &state.colors;
    // SAFETY: the canvas is valid during the message. Everything selected is put back.
    unsafe {
        FillRect(canvas, &area, state.back);
        let (fill, text) = if has(ODS_SELECTED) {
            (colors.pressed, colors.button_text)
        } else if is_escape {
            (colors.back, colors.detail)
        } else {
            (colors.button, colors.button_text)
        };
        let focused = has(ODS_FOCUS) && !has(ODS_NOFOCUSRECT);
        let edge = if focused || colors.contrast && !is_escape {
            colors.text
        } else {
            fill
        };
        let thickness = if focused { 2.0 * state.scale } else { 1.0 };
        let brush = CreateSolidBrush(fill);
        let pen = CreatePen(PS_INSIDEFRAME, thickness.round() as i32, edge);
        let old_brush = SelectObject(canvas, brush.into());
        let old_pen = SelectObject(canvas, pen.into());
        let round = (8.0 * state.scale) as i32;
        let _ = RoundRect(
            canvas,
            area.left,
            area.top,
            area.right,
            area.bottom,
            round,
            round,
        );
        SelectObject(canvas, old_pen);
        SelectObject(canvas, old_brush);
        let _ = DeleteObject(pen.into());
        let _ = DeleteObject(brush.into());

        let mut label = [0; 64];
        let length = GetWindowTextW(item.hwndItem, &mut label) as usize;
        SetBkMode(canvas, TRANSPARENT);
        SetTextColor(canvas, text);
        DrawTextW(
            canvas,
            &mut label[..length],
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }
}

struct Colors {
    back: COLORREF,
    text: COLORREF,
    detail: COLORREF,
    button: COLORREF,
    button_text: COLORREF,
    pressed: COLORREF,
    contrast: bool,
}

impl Colors {
    fn read() -> Self {
        let mut contrast = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        // SAFETY: the buffer is writable and states its own size.
        let known = unsafe {
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                contrast.cbSize,
                Some((&raw mut contrast).cast()),
                Default::default(),
            )
        };
        if known.is_ok() && contrast.dwFlags.contains(HCF_HIGHCONTRASTON) {
            // SAFETY: reads a color by a known index.
            let system = |index| COLORREF(unsafe { GetSysColor(index) });
            return Self {
                back: system(COLOR_WINDOW),
                text: system(COLOR_WINDOWTEXT),
                detail: system(COLOR_WINDOWTEXT),
                button: system(COLOR_BTNFACE),
                button_text: system(COLOR_BTNTEXT),
                pressed: system(COLOR_BTNFACE),
                contrast: true,
            };
        }
        let gray = |level: u32| COLORREF(level << 16 | level << 8 | level);
        let [back, text, detail, button, pressed] = if is_dark() {
            [0x2c, 0xff, 0xc4, 0x3d, 0x35]
        } else {
            [0xfb, 0x1a, 0x5c, 0xe9, 0xdd]
        }
        .map(gray);
        Self {
            back,
            text,
            detail,
            button,
            button_text: text,
            pressed,
            contrast: false,
        }
    }
}

fn is_dark() -> bool {
    let (mut light, mut size) = (1u32, 4u32);
    // SAFETY: the buffer holds the four bytes that `size` states.
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        )
    };
    found.is_ok() && light == 0
}

/// The free area of the screen with the mouse, and its scale.
fn screen() -> (RECT, f32) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut mouse, mut dpi, mut same) = (POINT::default(), 96, 96);
    // SAFETY: all buffers are writable, and `info` states its own size.
    unsafe {
        let _ = GetCursorPos(&mut mouse);
        let screen = MonitorFromPoint(mouse, MONITOR_DEFAULTTOPRIMARY);
        let _ = GetMonitorInfoW(screen, &mut info);
        let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    }
    (info.rcWork, dpi as f32 / 96.0)
}

fn font(scale: f32, weight: i32) -> HFONT {
    // SAFETY: the name is a NUL-terminated constant.
    unsafe {
        CreateFontW(
            -(14.0 * scale).round() as i32,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

/// The size of `text`, wrapped to `width` unless that is 0.
fn measure(font: HFONT, text: &str, width: i32) -> (i32, i32) {
    let mut text: Vec<u16> = text.encode_utf16().collect();
    let mut area = RECT {
        right: width,
        ..Default::default()
    };
    let wrap = if width == 0 {
        DT_SINGLELINE
    } else {
        DT_WORDBREAK
    };
    // SAFETY: the screen canvas is given back, and with DT_CALCRECT nothing is drawn.
    unsafe {
        let canvas = GetDC(None);
        let old = SelectObject(canvas, font.into());
        DrawTextW(
            canvas,
            &mut text,
            &mut area,
            DT_CALCRECT | DT_NOPREFIX | wrap,
        );
        SelectObject(canvas, old);
        ReleaseDC(None, canvas);
    }
    (area.right, area.bottom)
}

/// Takes letters out of the middle until the text fits, so the end of the question stays.
fn shorten(text: &str, fits: impl Fn(&str) -> bool) -> String {
    let letters: Vec<char> = text.chars().collect();
    let mut keep = letters.len();
    let mut short = text.to_owned();
    while !fits(&short) && keep > 2 {
        keep -= 1;
        let start = keep / 2;
        let end = letters.len() - (keep - start);
        short = letters[..start]
            .iter()
            .chain(['…'].iter())
            .chain(&letters[end..])
            .collect();
    }
    short
}

fn file_icon(path: &Path) -> Option<HICON> {
    let mut info = SHFILEINFOW::default();
    // SAFETY: the path is NUL-terminated and the buffer has the stated size.
    let found = unsafe {
        SHGetFileInfoW(
            &HSTRING::from(path),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON,
        )
    };
    (found != 0 && !info.hIcon.is_invalid()).then_some(info.hIcon)
}

#[cfg(test)]
mod tests {
    use super::shorten;

    #[test]
    fn long_title_keeps_both_ends() {
        let fits = |text: &str| text.chars().count() <= 9;
        assert_eq!(shorten("short", fits), "short");
        assert_eq!(shorten("abcdefghijklmnop", fits), "abcd…mnop");
    }
}
