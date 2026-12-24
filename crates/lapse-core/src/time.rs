use chrono::{DateTime, LocalResult, NaiveDateTime, TimeDelta, TimeZone, Utc};

/// Allows for timer jitter. Any later and the deadline was missed, e.g. during sleep.
const ON_TIME_WINDOW: TimeDelta = TimeDelta::minutes(5);

/// How long to keep a file. "Never expire" is protection, not a lifespan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifespan {
    Day1,
    Days7,
    Days30,
    Days90,
    Until(DateTime<Utc>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeError {
    NotInFuture,
    /// The local time was skipped by a clock change.
    Nonexistent,
    /// The local time happens twice; the user must pick one.
    Ambiguous {
        earlier: DateTime<Utc>,
        later: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DueCheck {
    NotDue,
    OnTime,
    /// Too late: ask, do not remove.
    NeedsReview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    pub(crate) expires_at: DateTime<Utc>,
    pub(crate) remind_at: DateTime<Utc>,
    pub(crate) reminded_at: Option<DateTime<Utc>>,
}

impl Schedule {
    pub fn new(lifespan: Lifespan, now: DateTime<Utc>) -> Result<Self, TimeError> {
        let expires_at = match lifespan {
            Lifespan::Day1 => now + TimeDelta::hours(24),
            Lifespan::Days7 => now + TimeDelta::hours(7 * 24),
            Lifespan::Days30 => now + TimeDelta::hours(30 * 24),
            Lifespan::Days90 => now + TimeDelta::hours(90 * 24),
            Lifespan::Until(at) => at,
        };
        if expires_at <= now {
            return Err(TimeError::NotInFuture);
        }
        let length = expires_at - now;
        let notice = if length > TimeDelta::hours(24) {
            TimeDelta::hours(24)
        } else {
            TimeDelta::hours(2).min(length / 2)
        };
        Ok(Self {
            expires_at,
            remind_at: expires_at - notice,
            reminded_at: None,
        })
    }

    /// Rebuilds a stored schedule. `None` if the reminder is not before the deadline.
    pub fn restore(
        expires_at: DateTime<Utc>,
        remind_at: DateTime<Utc>,
        reminded_at: Option<DateTime<Utc>>,
    ) -> Option<Self> {
        (remind_at < expires_at).then_some(Self {
            expires_at,
            remind_at,
            reminded_at,
        })
    }

    pub fn expires_at(&self) -> DateTime<Utc> {
        self.expires_at
    }

    pub fn remind_at(&self) -> DateTime<Utc> {
        self.remind_at
    }

    pub fn reminded_at(&self) -> Option<DateTime<Utc>> {
        self.reminded_at
    }

    pub fn check_due(&self, now: DateTime<Utc>) -> DueCheck {
        if now < self.expires_at {
            return DueCheck::NotDue;
        }
        if now - self.expires_at <= ON_TIME_WINDOW {
            DueCheck::OnTime
        } else {
            DueCheck::NeedsReview
        }
    }
}

/// Turns a date the user picked in their timezone into an absolute time.
pub fn resolve_local<Tz: TimeZone>(
    local: NaiveDateTime,
    tz: &Tz,
) -> Result<DateTime<Utc>, TimeError> {
    match tz.from_local_datetime(&local) {
        LocalResult::Single(at) => Ok(at.to_utc()),
        LocalResult::Ambiguous(earlier, later) => Err(TimeError::Ambiguous {
            earlier: earlier.to_utc(),
            later: later.to_utc(),
        }),
        LocalResult::None => Err(TimeError::Nonexistent),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;
    use chrono_tz::{America::New_York, Asia::Manila};

    fn utc(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    fn start() -> DateTime<Utc> {
        utc("2026-12-24T10:00:00Z")
    }

    fn reminded(lifespan: Lifespan) -> Schedule {
        let mut s = Schedule::new(lifespan, start()).unwrap();
        s.reminded_at = Some(s.remind_at);
        s
    }

    #[test]
    fn presets_are_fixed_24_hour_days() {
        for (lifespan, hours) in [
            (Lifespan::Day1, 24),
            (Lifespan::Days7, 168),
            (Lifespan::Days30, 720),
            (Lifespan::Days90, 2160),
        ] {
            let s = Schedule::new(lifespan, start()).unwrap();
            assert_eq!(s.expires_at() - start(), TimeDelta::hours(hours));
        }
    }

    #[test]
    fn custom_deadline_must_be_in_the_future() {
        let past = Lifespan::Until(start() - TimeDelta::seconds(1));
        assert_eq!(Schedule::new(past, start()), Err(TimeError::NotInFuture));
        assert_eq!(
            Schedule::new(Lifespan::Until(start()), start()),
            Err(TimeError::NotInFuture)
        );
    }

    #[test]
    fn long_schedules_remind_a_day_before() {
        let s = Schedule::new(Lifespan::Days7, start()).unwrap();
        assert_eq!(s.expires_at() - s.remind_at(), TimeDelta::hours(24));
    }

    #[test]
    fn one_day_schedule_reminds_two_hours_before() {
        let s = Schedule::new(Lifespan::Day1, start()).unwrap();
        assert_eq!(s.expires_at() - s.remind_at(), TimeDelta::hours(2));
    }

    #[test]
    fn very_short_schedule_reminds_halfway() {
        let hour = Lifespan::Until(start() + TimeDelta::hours(1));
        let s = Schedule::new(hour, start()).unwrap();
        assert_eq!(s.remind_at() - start(), TimeDelta::minutes(30));
    }

    #[test]
    fn not_due_before_the_deadline() {
        let s = reminded(Lifespan::Day1);
        let before = s.expires_at() - TimeDelta::seconds(1);
        assert_eq!(s.check_due(before), DueCheck::NotDue);
    }

    #[test]
    fn on_time_from_deadline_through_tolerance() {
        let s = reminded(Lifespan::Day1);
        assert_eq!(s.check_due(s.expires_at()), DueCheck::OnTime);
        let edge = s.expires_at() + TimeDelta::minutes(5);
        assert_eq!(s.check_due(edge), DueCheck::OnTime);
    }

    #[test]
    fn missed_deadline_needs_review() {
        let s = reminded(Lifespan::Day1);
        let late = s.expires_at() + TimeDelta::minutes(5) + TimeDelta::seconds(1);
        assert_eq!(s.check_due(late), DueCheck::NeedsReview);
    }

    #[test]
    fn deadline_does_not_wait_for_a_reminder() {
        let s = Schedule::new(Lifespan::Day1, start()).unwrap();
        assert_eq!(s.check_due(s.expires_at()), DueCheck::OnTime);
    }

    #[test]
    fn local_time_resolves_to_utc() {
        let local = "2027-01-23T10:00:00".parse().unwrap();
        assert_eq!(
            resolve_local(local, &Manila),
            Ok(utc("2027-01-23T02:00:00Z"))
        );
    }

    #[test]
    fn skipped_local_time_is_rejected() {
        let local = "2027-03-14T02:30:00".parse().unwrap();
        assert_eq!(resolve_local(local, &New_York), Err(TimeError::Nonexistent));
    }

    #[test]
    fn repeated_local_time_returns_both_choices() {
        let local = "2027-11-07T01:30:00".parse().unwrap();
        assert_eq!(
            resolve_local(local, &New_York),
            Err(TimeError::Ambiguous {
                earlier: utc("2027-11-07T05:30:00Z"),
                later: utc("2027-11-07T06:30:00Z"),
            })
        );
    }

    #[test]
    fn stored_schedule_round_trips() {
        let s = reminded(Lifespan::Days7);
        assert_eq!(
            Schedule::restore(s.expires_at, s.remind_at, s.reminded_at),
            Some(s)
        );
    }

    #[test]
    fn stored_reminder_must_be_before_the_deadline() {
        assert_eq!(Schedule::restore(start(), start(), None), None);
    }
}
