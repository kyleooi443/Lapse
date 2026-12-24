use lapse_core::file::{Event, State};

pub fn state_name(state: State) -> &'static str {
    match state {
        State::Detected => "detected",
        State::Pending => "pending",
        State::Ignored => "ignored",
        State::Scheduled => "scheduled",
        State::ExpiringSoon => "expiring_soon",
        State::Due => "due",
        State::Deferred => "deferred",
        State::ReviewRequired => "review_required",
        State::Protected => "protected",
        State::Cancelled => "cancelled",
        State::MovingToTrash => "moving_to_trash",
        State::Trashed => "trashed",
        State::Failed => "failed",
        State::Restored => "restored",
        State::Missing => "missing",
    }
}

pub fn state_from_name(name: &str) -> Option<State> {
    Some(match name {
        "detected" => State::Detected,
        "pending" => State::Pending,
        "ignored" => State::Ignored,
        "scheduled" => State::Scheduled,
        "expiring_soon" => State::ExpiringSoon,
        "due" => State::Due,
        "deferred" => State::Deferred,
        "review_required" => State::ReviewRequired,
        "protected" => State::Protected,
        "cancelled" => State::Cancelled,
        "moving_to_trash" => State::MovingToTrash,
        "trashed" => State::Trashed,
        "failed" => State::Failed,
        "restored" => State::Restored,
        "missing" => State::Missing,
        _ => return None,
    })
}

pub fn event_name(event: Event) -> &'static str {
    match event {
        Event::Ready => "ready",
        Event::Ignore => "ignore",
        Event::Schedule(_) => "schedule",
        Event::Cancel => "cancel",
        Event::Protect => "protect",
        Event::Unprotect => "unprotect",
        Event::Reopen => "reopen",
        Event::Reminded => "reminded",
        Event::DeadlineReached => "deadline_reached",
        Event::Defer => "defer",
        Event::NeedsReview => "needs_review",
        Event::BeginRemoval => "begin_removal",
        Event::ConfirmRemoval => "confirm_removal",
        Event::TrashSucceeded => "trash_succeeded",
        Event::TrashFailed => "trash_failed",
        Event::Restore => "restore",
        Event::WentMissing => "went_missing",
    }
}
