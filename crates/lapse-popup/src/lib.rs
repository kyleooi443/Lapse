//! A small native popup that asks one question. macOS only so far; empty elsewhere.
//! Windows needs its own version in Windows 11 style, with the same `ask` contract.
#![cfg(target_os = "macos")]

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::Cell;
use std::path::Path;
use std::time::{Duration, Instant};

pub struct Prompt<'a> {
    pub title: &'a str,
    pub detail: &'a str,
    /// Shows this file's Finder icon.
    pub file: Option<&'a Path>,
    /// Button labels, in order.
    pub choices: &'a [&'a str],
    /// The choice that Escape picks.
    pub escape: usize,
    /// Closes by itself after this long.
    pub timeout: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Choice(usize),
    TimedOut,
}

/// Shows the popup and waits for an answer. Call on the main thread.
pub fn ask(prompt: &Prompt) -> Answer {
    run(prompt, place)
}

/// `ask` with the popup invisible and off-screen, so tests do not disturb the user.
#[doc(hidden)]
pub fn ask_unseen(prompt: &Prompt) -> Answer {
    run(prompt, |panel| {
        panel.setAlphaValue(0.0);
        panel.setFrameOrigin(NSPoint::new(-20_000.0, -20_000.0));
    })
}

fn run(prompt: &Prompt, place: impl Fn(&NSPanel)) -> Answer {
    let mtm = MainThreadMarker::new().expect("popups need the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    finish_launching(&app);

    let chosen = Chosen::new(mtm);
    let panel = build(prompt, &chosen, mtm);
    place(&panel);
    // Shows the popup without taking the keyboard from the app in use.
    panel.orderFrontRegardless();
    announce(&app, prompt);

    let deadline = NSDate::dateWithTimeIntervalSinceNow(prompt.timeout.as_secs_f64());
    let answer = loop {
        if let Some(index) = chosen.ivars().get() {
            break Answer::Choice(index);
        }
        match next_event(&app, &deadline) {
            Some(event) => app.sendEvent(&event),
            None if deadline.timeIntervalSinceNow() <= 0.0 => break Answer::TimedOut,
            None => {}
        }
    };

    panel.close();
    // Lets the window leave the screen before the caller moves on.
    while let Some(event) = next_event(&app, &NSDate::now()) {
        app.sendEvent(&event);
    }
    answer
}

/// A window shown before macOS has registered the app would take the keyboard focus.
fn finish_launching(app: &NSApplication) {
    app.finishLaunching();
    let me = NSRunningApplication::currentApplication();
    let give_up = Instant::now() + Duration::from_secs(1);
    while !me.isFinishedLaunching() && Instant::now() < give_up {
        if let Some(event) = next_event(app, &NSDate::dateWithTimeIntervalSinceNow(0.01)) {
            app.sendEvent(&event);
        }
    }
}

fn next_event(app: &NSApplication, until: &NSDate) -> Option<Retained<NSEvent>> {
    // SAFETY: reading a Foundation constant.
    let mode = unsafe { NSDefaultRunLoopMode };
    app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(until), mode, true)
}

define_class!(
    /// Remembers which button was pressed.
    // SAFETY: NSObject has no subclassing requirements.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<Option<usize>>]
    struct Chosen;

    impl Chosen {
        #[unsafe(method(choose:))]
        fn choose(&self, sender: &NSButton) {
            self.ivars().set(usize::try_from(sender.tag()).ok());
            // Wakes the loop in `ask`, which a press by VoiceOver would not.
            let app = NSApplication::sharedApplication(self.mtm());
            let wake = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
                NSEventType::ApplicationDefined, NSPoint::ZERO, NSEventModifierFlags::empty(), 0.0, 0, None, 0, 0, 0,
            );
            if let Some(wake) = wake {
                app.postEvent_atStart(&wake, false);
            }
        }
    }
);

impl Chosen {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::new(None));
        // SAFETY: NSObject's plain initializer.
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    /// A standard button that Tab always reaches and that Space and Return press. By default
    /// macOS buttons ignore Return, and Tab skips them unless keyboard navigation is on.
    // SAFETY: only documented override points are used.
    #[unsafe(super(NSButton))]
    #[thread_kind = MainThreadOnly]
    struct ChoiceButton;

    impl ChoiceButton {
        #[unsafe(method(canBecomeKeyView))]
        fn can_become_key_view(&self) -> bool {
            true
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if event.characters().is_some_and(|keys| matches!(&*keys.to_string(), "\r" | " ")) {
                // SAFETY: a button accepts any sender.
                unsafe { self.performClick(None) };
            } else {
                // SAFETY: passes the event on unchanged.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }
    }
);

fn build(prompt: &Prompt, chosen: &Chosen, mtm: MainThreadMarker) -> Retained<NSPanel> {
    let title = NSTextField::labelWithString(&NSString::from_str(prompt.title), mtm);
    title.setFont(Some(
        &NSFont::boldSystemFontOfSize(NSFont::systemFontSize()),
    ));
    title.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
    title.setToolTip(Some(&NSString::from_str(prompt.title)));
    let detail = NSTextField::wrappingLabelWithString(&NSString::from_str(prompt.detail), mtm);
    detail.setSelectable(false);
    detail.setTextColor(Some(&NSColor::secondaryLabelColor()));
    // The buttons set the width; text wraps or shortens to fit.
    for label in [&title, &detail] {
        label.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
    }

    let text = stack(NSUserInterfaceLayoutOrientation::Vertical, 3.0, mtm);
    text.setAlignment(NSLayoutAttribute::Leading);
    text.addArrangedSubview(&title);
    text.addArrangedSubview(&detail);

    let header = stack(NSUserInterfaceLayoutOrientation::Horizontal, 12.0, mtm);
    if let Some(path) = prompt.file {
        let path = std::path::absolute(path).unwrap_or(path.into());
        let icon = NSWorkspace::sharedWorkspace()
            .iconForFile(&NSString::from_str(&path.to_string_lossy()));
        icon.setSize(NSSize::new(40.0, 40.0));
        let view = NSImageView::imageViewWithImage(&icon, mtm);
        // The title already names the file.
        view.setAccessibilityElement(false);
        header.addArrangedSubview(&view);
    }
    header.addArrangedSubview(&text);

    let row = stack(NSUserInterfaceLayoutOrientation::Horizontal, 8.0, mtm);
    let mut first = None;
    for (index, label) in prompt.choices.iter().enumerate() {
        let button = choice_button(label, index, chosen, mtm);
        if index == prompt.escape {
            button.setKeyEquivalent(ns_string!("\u{1b}"));
            button.setBordered(false);
            button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
            row.addView_inGravity(&button, NSStackViewGravity::Trailing);
        } else {
            row.addView_inGravity(&button, NSStackViewGravity::Leading);
        }
        first.get_or_insert(button);
    }

    let root = stack(NSUserInterfaceLayoutOrientation::Vertical, 14.0, mtm);
    root.setAlignment(NSLayoutAttribute::Leading);
    root.setEdgeInsets(NSEdgeInsets {
        top: 18.0,
        left: 18.0,
        bottom: 16.0,
        right: 18.0,
    });
    root.addArrangedSubview(&header);
    root.addArrangedSubview(&row);
    let full_width = |view: &NSView| {
        view.widthAnchor()
            .constraintEqualToAnchor_constant(&root.widthAnchor(), -36.0)
            .setActive(true);
    };
    full_width(&header);
    full_width(&row);
    root.widthAnchor()
        .constraintGreaterThanOrEqualToConstant(400.0)
        .setActive(true);

    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        NSRect::ZERO,
        NSWindowStyleMask::Titled
            | NSWindowStyleMask::FullSizeContentView
            | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    // SAFETY: `Retained` owns the panel, so closing must not release it.
    unsafe { panel.setReleasedWhenClosed(false) };
    // Hidden from view, read by VoiceOver.
    panel.setTitle(&NSString::from_str(prompt.title));
    panel.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    panel.setTitlebarAppearsTransparent(true);
    panel.setMovableByWindowBackground(true);
    panel.setHidesOnDeactivate(false);
    panel.setLevel(NSStatusWindowLevel);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    panel.setContentView(Some(&root));
    panel.setContentSize(root.fittingSize());
    panel.recalculateKeyViewLoop();
    if let Some(first) = &first {
        panel.setInitialFirstResponder(Some(first));
        panel.makeFirstResponder(Some(first));
    }
    panel
}

fn choice_button(
    label: &str,
    index: usize,
    chosen: &Chosen,
    mtm: MainThreadMarker,
) -> Retained<ChoiceButton> {
    // SAFETY: the plain view initializer; NSButton starts as a push button.
    let button: Retained<ChoiceButton> =
        unsafe { msg_send![ChoiceButton::alloc(mtm), initWithFrame: NSRect::ZERO] };
    button.setTitle(&NSString::from_str(label));
    button.setBezelStyle(NSBezelStyle::Push);
    button.setTag(index as isize);
    let target: &AnyObject = chosen;
    // SAFETY: `choose:` takes the button, and `ask` keeps `chosen` alive past the panel.
    unsafe {
        button.setTarget(Some(target));
        button.setAction(Some(sel!(choose:)));
    }
    button
}

fn stack(
    direction: NSUserInterfaceLayoutOrientation,
    spacing: f64,
    mtm: MainThreadMarker,
) -> Retained<NSStackView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(direction);
    stack.setSpacing(spacing);
    stack
}

/// Top right of the screen with the mouse, where macOS shows its own notifications.
fn place(panel: &NSPanel) {
    let mtm = panel.mtm();
    let mouse = NSEvent::mouseLocation();
    let screens = NSScreen::screens(mtm);
    let under_mouse = screens.iter().find(|screen| {
        let (origin, size) = (screen.frame().origin, screen.frame().size);
        (origin.x..=origin.x + size.width).contains(&mouse.x)
            && (origin.y..=origin.y + size.height).contains(&mouse.y)
    });
    if let Some(screen) = under_mouse.or_else(|| NSScreen::mainScreen(mtm)) {
        let area = screen.visibleFrame();
        panel.setFrameTopLeftPoint(NSPoint::new(
            area.origin.x + area.size.width - panel.frame().size.width - 14.0,
            area.origin.y + area.size.height - 14.0,
        ));
    }
}

/// VoiceOver does not notice a window that opens without focus.
fn announce(app: &NSApplication, prompt: &Prompt) {
    let text = NSString::from_str(&format!("{} {}", prompt.title, prompt.detail));
    let text: &AnyObject = &text;
    // SAFETY: the announcement key takes a string, which `text` is.
    unsafe {
        let info = NSDictionary::from_slices(&[NSAccessibilityAnnouncementKey], &[text]);
        let request = NSAccessibilityAnnouncementRequestedNotification;
        NSAccessibilityPostNotificationWithUserInfo(app, request, Some(&info));
    }
}
