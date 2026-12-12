//! The machine's available memory, read for the window's drawing ahead of
//! a ride's crossing (since W2d; `crate::play`'s `DRAW_AHEAD_FREE_MIB`).
//! Read without platform calls (the repository forbids `unsafe`): the
//! system's own report, `/proc/meminfo` on Linux, `vm_stat` on macOS and
//! the operating system's CIM class through PowerShell on Windows (about a
//! second there, on the play data thread, once per ride; started with no
//! console window, so none flashes over the window or takes its focus). A
//! report command that has not answered within [`REPORT_SECONDS`] is
//! stopped and read as `None`. `None` when it cannot be read: the caller
//! then does as before (the cell loads at its crossing).

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The longest a report command may take before it is stopped and the
/// memory read as unknown.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub const REPORT_SECONDS: f64 = 5.0;

/// `CREATE_NO_WINDOW`: a console program started by the window gets no
/// console window of its own.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Mebibytes of memory the machine has available now, when read.
pub fn available_mib() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        meminfo_mib(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }
    #[cfg(target_os = "macos")]
    {
        vm_stat_mib(&report(Command::new("vm_stat"), REPORT_SECONDS)?)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("powershell.exe");
        c.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory",
        ])
        .creation_flags(CREATE_NO_WINDOW);
        cim_free_mib(&report(c, REPORT_SECONDS)?)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        None
    }
}

/// A report command's standard output, if it exits with success within
/// `seconds`; else the command is stopped (its own child handle, never by
/// name) and `None`. The reports are a few lines, well within a pipe's
/// buffer, so the command never waits on its output while polled.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub fn report(mut c: Command, seconds: f64) -> Option<String> {
    let mut child = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let began = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut out = String::new();
                std::io::Read::read_to_string(child.stdout.as_mut()?, &mut out).ok()?;
                return Some(out);
            }
            Ok(None) if began.elapsed().as_secs_f64() < seconds => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// `MemAvailable` of `/proc/meminfo` (kibibytes) in mebibytes.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn meminfo_mib(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib / 1024)
}

/// `vm_stat`'s free, inactive, speculative and purgeable pages, times its
/// page size, in mebibytes (what the system can give a process without
/// paging out what is in use).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn vm_stat_mib(text: &str) -> Option<u64> {
    let page: u64 = text
        .lines()
        .next()?
        .split("page size of ")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let pages = |name: &str| -> Option<u64> {
        let l = text.lines().find(|l| l.starts_with(name))?;
        l.split(':')
            .nth(1)?
            .trim()
            .trim_end_matches('.')
            .parse()
            .ok()
    };
    let free = pages("Pages free")?;
    let more: u64 = ["Pages inactive", "Pages speculative", "Pages purgeable"]
        .iter()
        .filter_map(|n| pages(n))
        .sum();
    Some((free + more) * page / (1 << 20))
}

/// `Win32_OperatingSystem.FreePhysicalMemory` (kibibytes, the memory
/// available, as the session's checks read it) in mebibytes.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn cim_free_mib(text: &str) -> Option<u64> {
    let kib: u64 = text.trim().parse().ok()?;
    Some(kib / 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_systems_report_reads_as_mebibytes() {
        assert_eq!(
            meminfo_mib("MemTotal:       16384000 kB\nMemAvailable:    2097152 kB\n"),
            Some(2048)
        );
        assert_eq!(meminfo_mib("MemTotal: 1 kB\n"), None);
        let vm = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:                               45320.\nPages active:                             354694.\nPages inactive:                           344805.\nPages speculative:                         10470.\nPages purgeable:                            1000.\n";
        assert_eq!(
            vm_stat_mib(vm),
            Some((45320 + 344805 + 10470 + 1000) * 16384 / (1 << 20))
        );
        assert_eq!(vm_stat_mib("Pages free: 1.\n"), None);
        assert_eq!(cim_free_mib("1940480\r\n"), Some(1895));
        assert_eq!(cim_free_mib(""), None);
        // A report that does not answer in time is stopped and unread; one
        // that fails is unread.
        #[cfg(unix)]
        {
            let mut slow = Command::new("sleep");
            slow.arg("10");
            let began = Instant::now();
            assert_eq!(report(slow, 0.2), None);
            assert!(began.elapsed().as_secs_f64() < 5.0);
            assert_eq!(report(Command::new("false"), 5.0), None);
            let mut said = Command::new("echo");
            said.arg("12");
            assert_eq!(report(said, 5.0).as_deref(), Some("12\n"));
        }
        // This machine's own report, where it has one.
        if cfg!(any(target_os = "linux", target_os = "macos")) {
            assert!(available_mib().is_some_and(|m| m > 0));
        }
    }
}
