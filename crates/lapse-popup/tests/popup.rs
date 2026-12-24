//! Runs on the main thread, one check after another. Popups stay invisible and unfocused.

#[cfg(not(target_os = "macos"))]
fn main() {}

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
    use std::path::Path;
    use std::ptr::NonNull;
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
        let checks: [(&str, fn()); 7] = [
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
        ];
        for (name, check) in checks {
            check();
            assert!(visible_windows().is_empty(), "{name} left a window open");
            println!("{name} ... ok");
        }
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
