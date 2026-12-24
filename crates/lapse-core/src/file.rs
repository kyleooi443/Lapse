use crate::clock::Clock;
use crate::time::{DueCheck, Lifespan, Schedule, TimeError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Detected,
    Pending,
    Ignored,
    Scheduled,
    ExpiringSoon,
    Due,
    /// Removal was put off by a temporary problem, such as a locked file.
    Deferred,
    ReviewRequired,
    Protected,
    Cancelled,
    MovingToTrash,
    Trashed,
    Failed,
    Restored,
    Missing,
}

impl State {
    /// A schedule exists only while removal is still possible.
    fn has_schedule(self) -> bool {
        use State::*;
        matches!(
            self,
            Scheduled | ExpiringSoon | Due | Deferred | ReviewRequired | MovingToTrash
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The download looks finished and can be offered to the user.
    Ready,
    Ignore,
    /// Sets a new deadline. Also used to extend one.
    Schedule(Lifespan),
    Cancel,
    /// "Never expire".
    Protect,
    Unprotect,
    /// Takes back a decision, so the user can choose again.
    Reopen,
    /// The reminder was delivered to the user.
    Reminded,
    /// The timer fired. Leads to `Due`, or to `ReviewRequired` if removal is not safe.
    DeadlineReached,
    Defer,
    /// Identity, scope or outcome is uncertain.
    NeedsReview,
    /// Scheduler claims a due file.
    BeginRemoval,
    /// User approves removal of a file under review.
    ConfirmRemoval,
    TrashSucceeded,
    TrashFailed,
    Restore,
    WentMissing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionError {
    StaleRevision,
    NotAllowed(State),
    InvalidTime(TimeError),
    /// The reminder time or deadline has not arrived.
    NotYet,
    /// Too late; send `DeadlineReached` to move it to review.
    NeedsReview,
}

/// A tracked file's lifecycle. A rejected event changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRecord {
    state: State,
    schedule: Option<Schedule>,
    revision: u64,
}

impl FileRecord {
    pub fn detected() -> Self {
        Self {
            state: State::Detected,
            schedule: None,
            revision: 0,
        }
    }

    /// Rebuilds a stored record. `None` unless a schedule is present exactly
    /// when the state allows removal.
    pub fn restore(state: State, schedule: Option<Schedule>, revision: u64) -> Option<Self> {
        (schedule.is_some() == state.has_schedule()).then_some(Self {
            state,
            schedule,
            revision,
        })
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn schedule(&self) -> Option<&Schedule> {
        self.schedule.as_ref()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn apply(
        &mut self,
        event: Event,
        expected_revision: u64,
        clock: &impl Clock,
    ) -> Result<State, TransitionError> {
        use State::*;

        if expected_revision != self.revision {
            return Err(TransitionError::StaleRevision);
        }
        let now = clock.now();
        let not_allowed = TransitionError::NotAllowed(self.state);
        let mut schedule = self.schedule;

        let next = match (self.state, event) {
            (Detected, Event::Ready) => Pending,
            (Detected | Pending, Event::Ignore) => Ignored,
            (
                Pending | Ignored | Cancelled | Restored | Failed | Scheduled | ExpiringSoon | Due
                | Deferred | ReviewRequired,
                Event::Schedule(lifespan),
            ) => {
                let new = Schedule::new(lifespan, now).map_err(TransitionError::InvalidTime)?;
                schedule = Some(new);
                Scheduled
            }
            (Scheduled | ExpiringSoon | Due | Deferred | ReviewRequired, Event::Cancel) => {
                Cancelled
            }
            (Protected | MovingToTrash | Trashed | Missing, Event::Protect) => {
                return Err(not_allowed);
            }
            (_, Event::Protect) => Protected,
            (Protected, Event::Unprotect) => Pending,
            (Ignored | Cancelled | Scheduled | ExpiringSoon, Event::Reopen) => Pending,
            (Scheduled, Event::Reminded) => {
                let active = schedule.as_mut().ok_or(not_allowed)?;
                if now < active.remind_at {
                    return Err(TransitionError::NotYet);
                }
                active.reminded_at = Some(now);
                ExpiringSoon
            }
            (Scheduled | ExpiringSoon | Due | Deferred, Event::DeadlineReached) => {
                match schedule.ok_or(not_allowed)?.check_due(now) {
                    DueCheck::NotDue => return Err(TransitionError::NotYet),
                    DueCheck::OnTime => Due,
                    DueCheck::NeedsReview => ReviewRequired,
                }
            }
            (Due, Event::Defer) => Deferred,
            (Scheduled | ExpiringSoon | Due | Deferred | MovingToTrash, Event::NeedsReview) => {
                ReviewRequired
            }
            // Rechecked here because a `Due` record can outlive a crash or sleep.
            (Due, Event::BeginRemoval) => match schedule.ok_or(not_allowed)?.check_due(now) {
                DueCheck::NotDue => return Err(TransitionError::NotYet),
                DueCheck::OnTime => MovingToTrash,
                DueCheck::NeedsReview => return Err(TransitionError::NeedsReview),
            },
            (ReviewRequired, Event::ConfirmRemoval) => MovingToTrash,
            (MovingToTrash, Event::TrashSucceeded) => Trashed,
            (MovingToTrash, Event::TrashFailed) => Failed,
            (Trashed, Event::Restore) => Restored,
            // Protection survives a file that is only temporarily absent.
            (Protected | MovingToTrash | Trashed | Missing, Event::WentMissing) => {
                return Err(not_allowed);
            }
            (_, Event::WentMissing) => Missing,
            _ => return Err(not_allowed),
        };

        self.schedule = schedule.filter(|_| next.has_schedule());
        self.state = next;
        self.revision += 1;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FakeClock;
    use Event::*;
    use chrono::TimeDelta;

    const WEEK: Event = Schedule(Lifespan::Days7);

    const EVENTS: [Event; 17] = [
        Ready,
        Ignore,
        WEEK,
        Cancel,
        Protect,
        Unprotect,
        Reopen,
        Reminded,
        DeadlineReached,
        Defer,
        NeedsReview,
        BeginRemoval,
        ConfirmRemoval,
        TrashSucceeded,
        TrashFailed,
        Restore,
        WentMissing,
    ];

    fn clock() -> FakeClock {
        FakeClock::new("2026-12-24T10:00:00Z".parse().unwrap())
    }

    fn send(
        file: &mut FileRecord,
        event: Event,
        clock: &FakeClock,
    ) -> Result<State, TransitionError> {
        file.apply(event, file.revision(), clock)
    }

    /// Walks a new file through `events`, moving time to each reminder and deadline.
    fn after(events: &[Event], clock: &FakeClock) -> FileRecord {
        let mut file = FileRecord::detected();
        for &event in events {
            match event {
                Reminded => clock.set(file.schedule().unwrap().remind_at()),
                DeadlineReached => clock.set(file.schedule().unwrap().expires_at()),
                _ => {}
            }
            send(&mut file, event, clock).unwrap();
        }
        file
    }

    const DUE: [Event; 4] = [Ready, WEEK, Reminded, DeadlineReached];

    fn due_then(rest: &[Event], clock: &FakeClock) -> FileRecord {
        after(&[&DUE, rest].concat(), clock)
    }

    /// One file in every state, with the clock at the moment it got there.
    fn every_state() -> Vec<(FileRecord, FakeClock)> {
        let paths: [&[Event]; 15] = [
            &[],
            &[Ready],
            &[Ready, Ignore],
            &[Ready, WEEK],
            &[Ready, WEEK, Reminded],
            &DUE,
            &[Ready, WEEK, Reminded, DeadlineReached, Defer],
            &[Ready, WEEK, NeedsReview],
            &[Ready, Protect],
            &[Ready, WEEK, Cancel],
            &[Ready, WEEK, Reminded, DeadlineReached, BeginRemoval],
            &[
                Ready,
                WEEK,
                Reminded,
                DeadlineReached,
                BeginRemoval,
                TrashSucceeded,
            ],
            &[
                Ready,
                WEEK,
                Reminded,
                DeadlineReached,
                BeginRemoval,
                TrashFailed,
            ],
            &[
                Ready,
                WEEK,
                Reminded,
                DeadlineReached,
                BeginRemoval,
                TrashSucceeded,
                Restore,
            ],
            &[Ready, WentMissing],
        ];
        paths
            .iter()
            .map(|path| {
                let clock = clock();
                (after(path, &clock), clock)
            })
            .collect()
    }

    #[test]
    fn only_listed_transitions_are_allowed() {
        use State::*;
        for (file, clock) in every_state() {
            let allowed: &[Event] = match file.state() {
                Detected => &[Ready, Ignore, Protect, WentMissing],
                Pending => &[Ignore, WEEK, Protect, WentMissing],
                Ignored | Cancelled => &[WEEK, Protect, Reopen, WentMissing],
                Restored | Failed => &[WEEK, Protect, WentMissing],
                Scheduled => &[
                    WEEK,
                    Reopen,
                    Cancel,
                    Protect,
                    Reminded,
                    DeadlineReached,
                    Event::NeedsReview,
                    WentMissing,
                ],
                ExpiringSoon => &[
                    WEEK,
                    Reopen,
                    Cancel,
                    Protect,
                    DeadlineReached,
                    Event::NeedsReview,
                    WentMissing,
                ],
                Due => &[
                    WEEK,
                    Cancel,
                    Protect,
                    DeadlineReached,
                    Defer,
                    Event::NeedsReview,
                    BeginRemoval,
                    WentMissing,
                ],
                Deferred => &[
                    WEEK,
                    Cancel,
                    Protect,
                    DeadlineReached,
                    Event::NeedsReview,
                    WentMissing,
                ],
                ReviewRequired => &[WEEK, Cancel, Protect, ConfirmRemoval, WentMissing],
                Protected => &[Unprotect],
                MovingToTrash => &[TrashSucceeded, TrashFailed, Event::NeedsReview],
                Trashed => &[Restore],
                Missing => &[],
            };
            for event in EVENTS {
                let mut next = file.clone();
                let result = send(&mut next, event, &clock);
                let blocked = result == Err(TransitionError::NotAllowed(file.state()));
                assert_eq!(
                    !blocked,
                    allowed.contains(&event),
                    "{:?} + {event:?}",
                    file.state()
                );
            }
        }
    }

    #[test]
    fn schedule_exists_only_while_removal_is_possible() {
        use State::*;
        for (file, clock) in every_state() {
            for event in EVENTS {
                let mut next = file.clone();
                let _ = send(&mut next, event, &clock);
                let active = matches!(
                    next.state(),
                    Scheduled | ExpiringSoon | Due | Deferred | ReviewRequired | MovingToTrash
                );
                assert_eq!(
                    next.schedule().is_some(),
                    active,
                    "{:?} + {event:?}",
                    file.state()
                );
            }
        }
    }

    #[test]
    fn rejected_event_changes_nothing_and_accepted_event_bumps_revision() {
        for (file, clock) in every_state() {
            for event in EVENTS {
                let mut next = file.clone();
                match send(&mut next, event, &clock) {
                    Ok(state) => {
                        assert_eq!(state, next.state());
                        assert_eq!(next.revision(), file.revision() + 1);
                    }
                    Err(_) => assert_eq!(next, file),
                }
            }
        }
    }

    #[test]
    fn stale_revision_is_rejected() {
        let clock = clock();
        let mut file = after(&DUE, &clock);
        let seen_by_scheduler = file.revision();
        send(&mut file, Protect, &clock).unwrap();
        assert_eq!(
            file.apply(BeginRemoval, seen_by_scheduler, &clock),
            Err(TransitionError::StaleRevision)
        );
        assert_eq!(file.state(), State::Protected);
    }

    #[test]
    fn reminded_file_is_removed_on_time() {
        let clock = clock();
        let file = due_then(&[BeginRemoval, TrashSucceeded], &clock);
        assert_eq!(file.state(), State::Trashed);
    }

    #[test]
    fn missed_deadline_goes_to_review() {
        let clock = clock();
        let mut file = after(&[Ready, WEEK, Reminded], &clock);
        clock.advance(TimeDelta::days(3));
        assert_eq!(
            send(&mut file, DeadlineReached, &clock),
            Ok(State::ReviewRequired)
        );
    }

    #[test]
    fn deadline_needs_no_reminder() {
        let clock = clock();
        let file = after(&[Ready, WEEK, DeadlineReached], &clock);
        assert_eq!(file.state(), State::Due);
    }

    #[test]
    fn deadline_before_its_time_is_rejected() {
        let clock = clock();
        let mut file = after(&[Ready, WEEK, Reminded], &clock);
        assert_eq!(
            send(&mut file, DeadlineReached, &clock),
            Err(TransitionError::NotYet)
        );
    }

    #[test]
    fn reminder_before_its_time_is_rejected() {
        let clock = clock();
        let mut file = after(&[Ready, WEEK], &clock);
        assert_eq!(
            send(&mut file, Reminded, &clock),
            Err(TransitionError::NotYet)
        );
    }

    #[test]
    fn due_file_left_over_from_a_crash_is_not_removed() {
        let clock = clock();
        let mut file = after(&DUE, &clock);
        clock.advance(TimeDelta::hours(1));
        assert_eq!(
            send(&mut file, BeginRemoval, &clock),
            Err(TransitionError::NeedsReview)
        );
        assert_eq!(
            send(&mut file, DeadlineReached, &clock),
            Ok(State::ReviewRequired)
        );
    }

    #[test]
    fn clock_set_back_blocks_removal() {
        let clock = clock();
        let mut file = after(&DUE, &clock);
        clock.advance(TimeDelta::days(-1));
        assert_eq!(
            send(&mut file, BeginRemoval, &clock),
            Err(TransitionError::NotYet)
        );
    }

    #[test]
    fn deferred_file_retries_on_time_then_goes_to_review() {
        let clock = clock();
        let mut file = due_then(&[Defer], &clock);
        clock.advance(TimeDelta::minutes(1));
        assert_eq!(send(&mut file, DeadlineReached, &clock), Ok(State::Due));
        send(&mut file, Defer, &clock).unwrap();
        clock.advance(TimeDelta::minutes(10));
        assert_eq!(
            send(&mut file, DeadlineReached, &clock),
            Ok(State::ReviewRequired)
        );
    }

    #[test]
    fn user_can_confirm_removal_from_review() {
        let clock = clock();
        let mut file = after(&[Ready, WEEK, Event::NeedsReview], &clock);
        assert_eq!(
            send(&mut file, ConfirmRemoval, &clock),
            Ok(State::MovingToTrash)
        );
    }

    #[test]
    fn extending_resets_the_deadline_and_reminder() {
        let clock = clock();
        let file = due_then(&[WEEK], &clock);
        let schedule = file.schedule().unwrap();
        assert_eq!(file.state(), State::Scheduled);
        assert_eq!(schedule.expires_at() - clock.now(), TimeDelta::days(7));
        assert_eq!(schedule.reminded_at(), None);
    }

    #[test]
    fn past_custom_date_is_rejected() {
        let clock = clock();
        let mut file = after(&[Ready], &clock);
        assert_eq!(
            send(&mut file, Schedule(Lifespan::Until(clock.now())), &clock),
            Err(TransitionError::InvalidTime(TimeError::NotInFuture))
        );
    }

    #[test]
    fn stored_record_needs_a_schedule_exactly_when_removal_is_possible() {
        let any = *after(&DUE, &clock()).schedule().unwrap();
        for (file, _) in every_state() {
            let (state, revision) = (file.state(), file.revision());
            let restored = FileRecord::restore(state, file.schedule().copied(), revision);
            assert_eq!(restored.as_ref(), Some(&file));
            let flipped = file.schedule().is_none().then_some(any);
            assert_eq!(FileRecord::restore(state, flipped, revision), None);
        }
    }
}
