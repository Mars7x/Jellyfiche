//! Relative dates used by the desktop Recent views.
use super::Item;

/// The groups Recent's list falls into, by the local day an item was
/// opened: newest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Day {
    Today,
    Yesterday,
    /// Two to six days ago.
    PastWeek,
    Earlier,
}

impl Day {
    /// The group's heading.
    pub fn title(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Yesterday => "Yesterday",
            Self::PastWeek => "Past week",
            Self::Earlier => "Earlier",
        }
    }

    /// The group of something opened at `when`, as of `now`; seconds since
    /// 1970 either.
    pub fn of(when: i64, now: i64) -> Self {
        match (local_day(when), local_day(now)) {
            (Some(then), Some(today)) => match today - then {
                ..=0 => Self::Today,
                1 => Self::Yesterday,
                2..=6 => Self::PastWeek,
                _ => Self::Earlier,
            },
            _ => Self::Earlier,
        }
    }
}

/// The local calendar day of `t`, as days since 1 January 1970.
fn local_day(t: i64) -> Option<i64> {
    let date = crate::linux::local_date(t).ok()?;
    let mut fields = date.get(..10)?.split('-').map(|f| f.parse::<i64>().ok());
    let (y, m, d) = (fields.next()??, fields.next()??, fields.next()??);
    // Howard Hinnant's days_from_civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// When an item in Recent's list was opened, as its group's heading leaves
/// it to say: the time today and yesterday ("14:30"), the weekday and time
/// in the past week ("Mon 14:30"), the date before ("4 Nov").
pub fn list_time(when: i64, now: i64) -> String {
    let time = || {
        crate::linux::local_date(when)
            .ok()
            .and_then(|d| d.get(11..16).map(str::to_owned))
            .unwrap_or_default()
    };
    match Day::of(when, now) {
        Day::Today | Day::Yesterday => time(),
        Day::PastWeek => {
            const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
            // 1 January 1970 was a Thursday.
            let weekday = local_day(when).map_or(0, |d| (d + 4).rem_euclid(7) as usize);
            format!("{} {}", DAYS[weekday], time())
        }
        Day::Earlier => crate::properties::short_date(when, now),
    }
}

/// "Opened today at 14:05", "Opened yesterday", "Opened 3 Nov".
pub fn opened(item: &Item, now: i64) -> String {
    let verb = if item.captured {
        "Captured"
    } else if item.downloaded {
        "Downloaded"
    } else {
        "Opened"
    };
    let date = crate::properties::short_date(item.when, now);
    if date.contains(':') {
        format!("{verb} today at {date}")
    } else if date == "Yesterday" {
        format!("{verb} yesterday")
    } else {
        format!("{verb} {date}")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_list_groups_by_local_day_and_says_the_time_its_group_leaves_out() {
        let now = 1_795_339_800;
        let day = 86_400;
        assert_eq!(Day::of(now, now), Day::Today);
        assert_eq!(Day::of(now + 60, now), Day::Today, "a clock ahead is today");
        assert_eq!(Day::of(now - day, now), Day::Yesterday);
        assert_eq!(Day::of(now - 3 * day, now), Day::PastWeek);
        assert_eq!(Day::of(now - 6 * day, now), Day::PastWeek);
        assert_eq!(Day::of(now - 10 * day, now), Day::Earlier);
        let clock = |s: &str| {
            s.len() == 5
                && s.as_bytes()[2] == b':'
                && s.chars().filter(char::is_ascii_digit).count() == 4
        };
        assert!(clock(&list_time(now, now)));
        assert!(clock(&list_time(now - day, now)));
        let week = list_time(now - 3 * day, now);
        let (weekday, time) = week.split_once(' ').unwrap();
        assert!(
            ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].contains(&weekday),
            "{week}"
        );
        assert!(clock(time));
        // Consecutive days are consecutive weekdays.
        let next = list_time(now - 2 * day, now);
        let days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        let at = |w: &str| days.iter().position(|d| w.starts_with(d)).unwrap();
        assert_eq!((at(&week) + 1) % 7, at(&next));
        assert!(!list_time(now - 10 * day, now).contains(':'));
        // Noon on 1 January 1970 is day 0 from UTC-12 to UTC+11 (the
        // timezones within 12 hours of it). Further east it's already the
        // next day there.
        assert!(matches!(super::local_day(12 * 3600), Some(0 | 1)));
    }
}
