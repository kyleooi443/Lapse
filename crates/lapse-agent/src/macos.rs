//! macOS side: launchd starts Lapse for new files and deadlines.

use chrono::{DateTime, Datelike, Local, TimeDelta, Timelike, Utc};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

pub const NO_ACCESS: &str = "macOS does not let Lapse see this folder. Allow it in System \
    Settings, under Privacy & Security, Files & Folders.";
pub const MOVE_FIRST: &str = "Quit Lapse, drag it to your Applications folder in Finder, then \
    open it from there.";

/// Shows a file in Finder.
pub fn reveal(path: &Path) -> io::Result<()> {
    Command::new("/usr/bin/open").arg("-R").arg(path).status()?;
    Ok(())
}

/// The launchd jobs. One starts Lapse, the other only touches a file that the first one watches,
/// so Lapse can change its own next start without stopping itself.
pub struct Jobs {
    pub label: String,
    /// Where the job files live.
    pub agents: PathBuf,
    pub data: PathBuf,
}

impl Jobs {
    pub fn locate(home: &Path, test_home: Option<&Path>) -> Self {
        match test_home {
            Some(dir) => Self {
                label: "dev.lapse.test".into(),
                agents: dir.join("agents"),
                data: dir.into(),
            },
            None => Self {
                label: "dev.lapse.agent".into(),
                agents: home.join("Library/LaunchAgents"),
                data: home.join("Library/Application Support/Lapse"),
            },
        }
    }

    fn plist(&self, label: &str) -> PathBuf {
        self.agents.join(format!("{label}.plist"))
    }

    fn timer(&self) -> String {
        format!("{}.timer", self.label)
    }

    /// Whether macOS starts Lapse for new files.
    pub fn is_on(&self) -> bool {
        self.plist(&self.label).exists()
    }

    fn wake_file(&self) -> PathBuf {
        self.data.join("wake")
    }

    /// Starts Lapse whenever one of `folders` changes, at login, and right now.
    pub fn install(&self, program: &[&str], folders: &[&Path]) -> io::Result<()> {
        fs::create_dir_all(&self.agents)?;
        fs::write(self.wake_file(), "")?;
        let log = self.data.join("lapse.log");
        let wake = self.wake_file();
        let mut watched = vec![text(&wake)?];
        for folder in folders {
            watched.push(text(folder)?);
        }
        let body = format!(
            "<key>ProgramArguments</key>{}\
             <key>WatchPaths</key>{}\
             <key>RunAtLoad</key><true/>\
             <key>ThrottleInterval</key><integer>2</integer>\
             <key>ProcessType</key><string>Interactive</string>\
             <key>StandardErrorPath</key><string>{}</string>",
            array(program),
            array(&watched),
            escape(text(&log)?),
        );
        self.load(&self.label, &body)
    }

    /// Replaces the next timed start. `None` clears it.
    pub fn wake_at(&self, at: Option<DateTime<Utc>>) -> io::Result<()> {
        let label = self.timer();
        let Some(at) = at else {
            return self.unload(&label);
        };
        let at = next_minute(at, Utc::now()).with_timezone(&Local);
        let body = format!(
            "<key>ProgramArguments</key>{}\
             <key>StartCalendarInterval</key><dict>\
             <key>Month</key><integer>{}</integer>\
             <key>Day</key><integer>{}</integer>\
             <key>Hour</key><integer>{}</integer>\
             <key>Minute</key><integer>{}</integer></dict>",
            array(&["/usr/bin/touch", text(&self.wake_file())?]),
            at.month(),
            at.day(),
            at.hour(),
            at.minute(),
        );
        self.load(&label, &body)
    }

    pub fn uninstall(&self) -> io::Result<()> {
        self.unload(&self.timer())?;
        self.unload(&self.label)
    }

    fn load(&self, label: &str, body: &str) -> io::Result<()> {
        self.unload(label)?;
        let path = self.plist(label);
        fs::write(
            &path,
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
                 \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\"><dict><key>Label</key><string>{}</string>{body}</dict></plist>\n",
                escape(label)
            ),
        )?;
        let output = Command::new("/bin/launchctl")
            .args(["bootstrap", &domain()?, text(&path)?])
            .output()?;
        if output.status.success() {
            return Ok(());
        }
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(io::Error::other(format!("launchctl: {message}")))
    }

    fn unload(&self, label: &str) -> io::Result<()> {
        // Fails when the job is not loaded, which is fine.
        Command::new("/bin/launchctl")
            .args(["bootout", &format!("{}/{label}", domain()?)])
            .output()?;
        match fs::remove_file(self.plist(label)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// launchd works in whole minutes. Rounds up, and never returns a minute that already began.
fn next_minute(at: DateTime<Utc>, now: DateTime<Utc>) -> DateTime<Utc> {
    let at = at.max(now + TimeDelta::seconds(1));
    let whole = at.timestamp() + i64::from(at.timestamp_subsec_nanos() > 0);
    DateTime::from_timestamp((whole + 59).div_euclid(60) * 60, 0).unwrap_or(at)
}

/// The launchd domain of the signed-in user.
fn domain() -> io::Result<String> {
    use std::os::unix::fs::MetadataExt;
    let home = std::env::home_dir().ok_or(io::ErrorKind::NotFound)?;
    Ok(format!("gui/{}", fs::metadata(home)?.uid()))
}

fn text(path: &Path) -> io::Result<&str> {
    path.to_str()
        .ok_or_else(|| io::Error::other("path is not valid UTF-8"))
}

fn array(items: &[&str]) -> String {
    let items: String = items
        .iter()
        .map(|item| format!("<string>{}</string>", escape(item)))
        .collect();
    format!("<array>{items}</array>")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(time: &str) -> DateTime<Utc> {
        time.parse().unwrap()
    }

    #[test]
    fn timed_start_rounds_up_to_a_minute_that_is_still_ahead() {
        let now = at("2026-12-24T10:00:30Z");
        for (wanted, start) in [
            ("2026-12-24T10:05:00Z", "2026-12-24T10:05:00Z"),
            ("2026-12-24T10:05:00.5Z", "2026-12-24T10:06:00Z"),
            ("2026-12-24T10:05:01Z", "2026-12-24T10:06:00Z"),
            ("2026-12-24T09:00:00Z", "2026-12-24T10:01:00Z"),
        ] {
            assert_eq!(next_minute(at(wanted), now), at(start), "{wanted}");
        }
    }
}
