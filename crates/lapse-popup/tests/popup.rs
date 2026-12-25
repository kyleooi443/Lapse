//! Runs on the main thread, one check after another. Popups stay invisible and unfocused.

#[cfg(not(any(target_os = "macos", windows)))]
fn main() {}

#[cfg(windows)]
fn main() {
    windows_tests::main();
}

#[cfg(target_os = "macos")]
fn main() {
    macos::main();
}

#[cfg(target_os = "macos")]
mod macos {
    use block2::RcBlock;
    use lapse_popup::{Answer, Prompt, ask_unseen as ask};
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::*;
    use objc2_foundation::*;
    use std::cell::RefCell;
    use std::path::Path;
    use std::ptr::NonNull;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    const CHOICES: [&str; 5] = ["1 day", "7 days", "30 days", "Never expire", "Not now"];

    fn prompt<'a>(title: &'a str, choices: &'a [&'a str]) -> Prompt<'a> {
        Prompt {
            title,
            detail: "It moves to the Trash after that.",
            file: Some(Path::new("/System/Library/CoreServices/Finder.app")),
            choices,
            escape: choices.len() - 1,
            timeout: Duration::from_secs(5),
        }
    }

    /// Runs `act` on the popup shortly after it appears.
    fn ask_and(prompt: &Prompt, act: impl Fn(&NSWindow) + 'static) -> Answer {
        let block = RcBlock::new(move |timer: NonNull<NSTimer>| {
            if let Some(window) = visible_windows().first() {
                // SAFETY: the run loop passes the live timer.
                unsafe { timer.as_ref() }.invalidate();
                act(window);
            }
        });
        // SAFETY: the timer runs on this thread, where the block was made.
        unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.1, true, &block) };
        ask(prompt)
    }

    fn app() -> Retained<NSApplication> {
        NSApplication::sharedApplication(MainThreadMarker::new().unwrap())
    }

    fn visible_windows() -> Vec<Retained<NSWindow>> {
        app().windows().iter().filter(|w| w.isVisible()).collect()
    }

    fn descendants<T: objc2::DowncastTarget>(view: &NSView) -> Vec<Retained<T>> {
        let mut found = Vec::new();
        for child in view.subviews() {
            found.extend(descendants(&child));
            found.extend(child.downcast::<T>().ok());
        }
        found
    }

    fn buttons(window: &NSWindow) -> Vec<Retained<NSButton>> {
        descendants(&window.contentView().unwrap())
    }

    fn click(window: &NSWindow, title: &str) {
        let all = buttons(window);
        let button = all.iter().find(|b| b.title().to_string() == title);
        // SAFETY: a button accepts any sender.
        unsafe { button.unwrap().performClick(None) };
    }

    fn press(window: &NSWindow, key: &str, code: u16) {
        let key = NSString::from_str(key);
        for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
            let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                kind, NSPoint::ZERO, NSEventModifierFlags::empty(), 0.0, window.windowNumber(),
                None, &key, &key, false, code,
            );
            // Straight to the popup, so the user's own typing is never touched.
            window.sendEvent(&event.unwrap());
        }
    }

    fn save_image(window: &NSWindow, appearance: &NSAppearanceName, file: &str) {
        window.setAppearance(NSAppearance::appearanceNamed(appearance).as_deref());
        window.layoutIfNeeded();
        // SAFETY: a window's frame view is a plain view.
        let view = unsafe { window.contentView().unwrap().superview() }.unwrap();
        let image = view
            .bitmapImageRepForCachingDisplayInRect(view.bounds())
            .unwrap();
        view.cacheDisplayInRect_toBitmapImageRep(view.bounds(), &image);
        // SAFETY: an empty property list has no values of the wrong type.
        let png = unsafe {
            image.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        };
        std::fs::write(file, png.unwrap().to_vec()).unwrap();
    }

    pub fn main() {
        let checks: [(&str, fn()); 8] = [
            // First, because only the first popup of a process could take focus.
            ("leaves_focus_alone", leaves_focus_alone),
            (
                "each_choice_returns_its_index",
                each_choice_returns_its_index,
            ),
            ("closes_after_the_timeout", closes_after_the_timeout),
            (
                "escape_picks_the_escape_choice",
                escape_picks_the_escape_choice,
            ),
            ("tab_reaches_every_choice", tab_reaches_every_choice),
            (
                "return_and_space_press_the_focused_choice",
                return_and_space_press_the_focused_choice,
            ),
            ("long_text_fits_on_screen", long_text_fits_on_screen),
            (
                "cancelling_the_folder_picker_picks_nothing",
                cancelling_the_folder_picker_picks_nothing,
            ),
        ];
        for (name, check) in checks {
            check();
            assert!(visible_windows().is_empty(), "{name} left a window open");
            println!("{name} ... ok");
        }
    }

    /// The sheet hangs on a window that is off-screen, and stays invisible. macOS lets only a
    /// person press its other button.
    fn cancelling_the_folder_picker_picks_nothing() {
        let mtm = MainThreadMarker::new().unwrap();
        // SAFETY: Rust owns the window, so closing must not free it.
        let window = unsafe {
            let window = NSWindow::new(mtm);
            window.setReleasedWhenClosed(false);
            window
        };
        window.setAlphaValue(0.0);
        window.setFrameOrigin(NSPoint::new(-20_000.0, -20_000.0));
        window.orderFrontRegardless();
        let picked = Rc::new(RefCell::new(None));
        let result = picked.clone();
        // SAFETY: the window lives until the end of this check.
        unsafe {
            lapse_popup::choose_folders(
                Retained::as_ptr(&window).cast_mut().cast(),
                move |paths| {
                    drop(result.replace(Some(paths)));
                },
            );
        }
        let give_up = Instant::now() + Duration::from_secs(10);
        let mut pressed = false;
        while picked.borrow().is_none() {
            assert!(Instant::now() < give_up, "the picker did not answer");
            if let Some(panel) = window.attachedSheet()
                && !pressed
            {
                panel.setAlphaValue(0.0);
                let panel = panel.downcast::<NSOpenPanel>().unwrap();
                assert!(panel.canChooseDirectories() && !panel.canChooseFiles());
                assert!(panel.allowsMultipleSelection());
                // SAFETY: it accepts any sender.
                unsafe { panel.cancel(None) };
                pressed = true;
            }
            let soon = NSDate::dateWithTimeIntervalSinceNow(0.02);
            NSRunLoop::currentRunLoop().runUntilDate(&soon);
        }
        window.close();
        assert_eq!(picked.take(), Some(vec![]));
    }

    fn each_choice_returns_its_index() {
        for (index, title) in CHOICES.into_iter().enumerate() {
            let answer = ask_and(&prompt("Click", &CHOICES), move |w| click(w, title));
            assert_eq!(answer, Answer::Choice(index));
        }
    }

    fn closes_after_the_timeout() {
        let start = Instant::now();
        let quick = Prompt {
            timeout: Duration::from_millis(400),
            ..prompt("Timeout", &CHOICES)
        };
        assert_eq!(ask(&quick), Answer::TimedOut);
        let took = start.elapsed();
        assert!(
            took >= Duration::from_millis(400) && took < Duration::from_secs(2),
            "{took:?}"
        );
    }

    fn front() -> Option<i32> {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        Some(app.processIdentifier())
    }

    fn leaves_focus_alone() {
        let before = front();
        ask_and(&prompt("Focus", &CHOICES), move |w| {
            let (key, active) = (w.isKeyWindow(), app().isActive());
            assert!(
                !key && !active,
                "key: {key}, active: {active}, front: {:?} was {before:?}",
                front()
            );
            assert_eq!(front(), before);
            click(w, "Not now");
        });
    }

    fn escape_picks_the_escape_choice() {
        let answer = ask_and(&prompt("Escape", &CHOICES), |w| press(w, "\u{1b}", 53));
        assert_eq!(answer, Answer::Choice(4));
    }

    fn tab_reaches_every_choice() {
        ask_and(&prompt("Tab", &CHOICES), |w| {
            let mut reached = Vec::new();
            for _ in CHOICES {
                reached.push(focused(w));
                // What Tab does in a focused window; focusing it here would disturb the user.
                w.selectNextKeyView(None);
            }
            assert_eq!(reached, CHOICES);
            assert_eq!(focused(w), CHOICES[0], "tab must wrap around");
            click(w, "Not now");
        });
    }

    fn focused(window: &NSWindow) -> String {
        let responder = window.firstResponder().unwrap();
        responder
            .downcast::<NSButton>()
            .unwrap()
            .title()
            .to_string()
    }

    fn return_and_space_press_the_focused_choice() {
        for (key, code) in [("\r", 36), (" ", 49)] {
            let answer = ask_and(&prompt("Keys", &CHOICES), move |w| {
                w.selectNextKeyView(None);
                press(w, key, code);
            });
            assert_eq!(answer, Answer::Choice(1), "{key:?}");
        }
    }

    fn long_text_fits_on_screen() {
        let name = "a-very-long-file-name-that-goes-on-".repeat(8);
        let title = format!("Keep “{name}.pdf” for how long?");
        let choices = [
            "5 minutes (test)",
            "Sixteen letters!",
            "Sixteen letters!",
            "Never expire",
            "Not now",
        ];
        ask_and(&prompt(&title, &choices), move |w| {
            assert!(w.frame().size.width <= 760.0, "{:?}", w.frame());
            for button in buttons(w) {
                let (has, needs) = (
                    button.frame().size.width,
                    button.intrinsicContentSize().width,
                );
                assert!(has >= needs, "{} is cut off", button.title());
            }
            if let Ok(dir) = std::env::var("LAPSE_POPUP_IMAGES") {
                save_image(
                    w,
                    unsafe { NSAppearanceNameAqua },
                    &format!("{dir}/long.png"),
                );
            }
            click(w, "Not now");
        });
        ask_and(
            &prompt("Keep “photo.jpg” for how long?", &CHOICES),
            |w| {
                if let Ok(dir) = std::env::var("LAPSE_POPUP_IMAGES") {
                    save_image(
                        w,
                        unsafe { NSAppearanceNameAqua },
                        &format!("{dir}/light.png"),
                    );
                    save_image(
                        w,
                        unsafe { NSAppearanceNameDarkAqua },
                        &format!("{dir}/dark.png"),
                    );
                }
                click(w, "Not now");
            },
        );
    }
}

#[cfg(windows)]
mod windows_tests {
    use lapse_popup::{Answer, CLASS, Prompt, ask_unseen as ask};
    use std::path::Path;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::HSTRING;

    const CHOICES: [&str; 5] = ["1 day", "7 days", "30 days", "Never expire", "Not now"];

    fn prompt<'a>(title: &'a str, choices: &'a [&'a str]) -> Prompt<'a> {
        Prompt {
            title,
            detail: "It moves to Recycle Bin after that.",
            file: Some(Path::new(r"C:\Windows\explorer.exe")),
            choices,
            escape: choices.len() - 1,
            timeout: Duration::from_secs(5),
        }
    }

    /// Runs `act` on the popup from another thread, as another program would.
    fn ask_and(prompt: &Prompt, act: impl FnOnce(HWND) + Send) -> Answer {
        std::thread::scope(|scope| {
            scope.spawn(|| act(popup()));
            ask(prompt)
        })
    }

    fn popup() -> HWND {
        let give_up = Instant::now() + Duration::from_secs(4);
        loop {
            // SAFETY: the class name is a constant.
            if let Ok(window) = unsafe { FindWindowW(CLASS, None) }
                && unsafe { IsWindowVisible(window) }.as_bool()
            {
                return window;
            }
            assert!(Instant::now() < give_up, "no popup");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn button(window: HWND, label: &str) -> HWND {
        // SAFETY: the window is alive while the popup waits.
        unsafe { FindWindowExW(Some(window), None, None, &HSTRING::from(label)) }.unwrap()
    }

    fn key(target: HWND, key: u16) {
        // SAFETY: posts a plain message.
        unsafe { PostMessageW(Some(target), WM_KEYDOWN, WPARAM(key.into()), LPARAM(0)) }.unwrap();
    }

    fn each_choice_returns_its_index() {
        for (index, label) in CHOICES.iter().enumerate() {
            let answer = ask_and(&prompt("Keep it?", &CHOICES), |window| {
                // SAFETY: the button is alive while the popup waits.
                unsafe { SendMessageW(button(window, label), BM_CLICK, None, None) };
            });
            assert_eq!(answer, Answer::Choice(index), "{label}");
        }
    }

    fn escape_and_closing_pick_the_escape_choice() {
        let answer = ask_and(&prompt("Keep it?", &CHOICES), |window| {
            key(button(window, "7 days"), VK_ESCAPE.0);
        });
        assert_eq!(answer, Answer::Choice(4));
        let answer = ask_and(&prompt("Keep it?", &CHOICES), |window| {
            // SAFETY: posts a plain message.
            unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        });
        assert_eq!(answer, Answer::Choice(4));
    }

    fn return_presses_the_focused_choice() {
        let answer = ask_and(&prompt("Keep it?", &CHOICES), |window| {
            // The popup sets the focus to its first button when it becomes active.
            // SAFETY: a plain message to a live window.
            unsafe { SendMessageW(window, WM_ACTIVATE, Some(WPARAM(1)), None) };
            key(button(window, "1 day"), VK_RETURN.0);
        });
        assert_eq!(answer, Answer::Choice(0));
    }

    fn closes_after_the_timeout() {
        let mut prompt = prompt("Keep it?", &CHOICES);
        prompt.timeout = Duration::from_millis(300);
        let start = Instant::now();
        assert_eq!(ask(&prompt), Answer::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(3));
        // SAFETY: the class name is a constant.
        assert!(unsafe { FindWindowW(CLASS, None) }.is_err());
    }

    fn leaves_focus_alone() {
        // SAFETY: reads which window is in front.
        let before = unsafe { GetForegroundWindow() };
        ask_and(&prompt("Keep it?", &CHOICES), |window| {
            std::thread::sleep(Duration::from_millis(200));
            // SAFETY: as above.
            assert_ne!(unsafe { GetForegroundWindow() }, window);
            key(button(window, "1 day"), VK_ESCAPE.0);
        });
        // SAFETY: as above.
        assert_eq!(unsafe { GetForegroundWindow() }, before);
    }

    fn long_text_stays_inside_the_popup() {
        let title = format!(
            "Keep \u{201c}{}.png\u{201d} for how long?",
            "long name ".repeat(40)
        );
        ask_and(&prompt(&title, &CHOICES), |window| {
            let area = |window| {
                let mut area = RECT::default();
                // SAFETY: the buffer is writable.
                unsafe { GetWindowRect(window, &mut area) }.unwrap();
                area
            };
            let outer = area(window);
            let mut child = None;
            // SAFETY: walks through the children of a live window.
            while let Ok(next) = unsafe { FindWindowExW(Some(window), child, None, None) } {
                let inner = area(next);
                assert!(inner.left >= outer.left && inner.right <= outer.right);
                assert!(inner.top >= outer.top && inner.bottom <= outer.bottom);
                child = Some(next);
            }
            assert!(child.is_some());
            key(button(window, "1 day"), VK_ESCAPE.0);
        });
    }

    fn closing_the_folder_picker_picks_nothing() {
        let picker = std::thread::spawn(|| lapse_popup::choose_folders(None));
        let give_up = Instant::now() + Duration::from_secs(15);
        let title = HSTRING::from("Choose folders for Lapse to watch");
        while !picker.is_finished() {
            assert!(Instant::now() < give_up, "the picker did not close");
            // SAFETY: the title is NUL-terminated, and it posts a plain message.
            unsafe {
                if let Ok(window) = FindWindowW(None, &title)
                    && IsWindowVisible(window).as_bool()
                {
                    let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(picker.join().unwrap().unwrap().is_empty());
    }

    pub fn main() {
        macro_rules! run {
            ($($test:ident),*) => { [$((stringify!($test), std::panic::catch_unwind($test).is_ok())),*] };
        }
        // All of them run, because each look at a real Windows takes a whole build.
        let results = run!(
            each_choice_returns_its_index,
            escape_and_closing_pick_the_escape_choice,
            return_presses_the_focused_choice,
            closes_after_the_timeout,
            leaves_focus_alone,
            long_text_stays_inside_the_popup,
            closing_the_folder_picker_picks_nothing
        );
        for (name, passed) in results {
            println!("{name} ... {}", if passed { "ok" } else { "FAILED" });
        }
        assert!(results.iter().all(|(_, passed)| *passed));
    }
}
