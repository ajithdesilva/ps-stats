use std::collections::HashMap;
use std::{fs, path::Path};

use regex::Regex;

use crate::config::process_exporter::ProcessName;

/// Information about a Linux process.
///
/// This is the input expected from the OPRS process scanner.
#[derive(Debug)]
pub struct ProcessInfo {
    /// Linux process name from /proc/<pid>/stat.
    pub comm: String,
    /// Executable path from /proc/<pid>/exe.
    pub exe: Option<String>,
    /// Command-line arguments joined with spaces.
    pub cmdline: String,
}

/// Result of matching a process against the YAML configuration.
#[derive(Debug)]
#[allow(dead_code)] // Reserved for future Process Exporter compatibility.
pub struct ProcessMatch {
    /// Index into process_names in the YAML configuration.
    pub config_index: usize,

    /// Configured process group name, if supplied.
    pub name: Option<String>,

    /// Named regex captures from cmdline patterns.
    pub captures: HashMap<String, String>,
}

/// Compiled selectors for one process_names entry.
#[derive(Clone)]
struct CompiledProcessName {
    name: Option<String>,
    comm: Option<Vec<String>>,
    exe: Option<Vec<String>>,
    cmdline: Option<Vec<Regex>>,
}

/// Matches Linux processes against Process Exporter configuration.
#[derive(Clone)]
pub struct ProcessMatcher {
    groups: Vec<CompiledProcessName>,
}

impl ProcessMatcher {
    /// Compile the configured selectors.
    pub fn new(config: &[ProcessName]) -> Result<Self, regex::Error> {
        let mut groups = Vec::with_capacity(config.len());

        for entry in config {
            groups.push(CompiledProcessName {
                name: entry.name.clone(),
                comm: entry.comm.clone(),
                exe: entry.exe.clone(),
                cmdline: entry
                    .cmdline
                    .as_ref()
                    .map(|patterns| patterns.iter().map(|pattern| Regex::new(pattern)).collect())
                    .transpose()?,
            });
        }

        Ok(Self { groups })
    }

    /// Find the first matching process group.
    ///
    /// The first matching process_names entry wins.
    pub fn match_process(&self, process: &ProcessInfo) -> Option<ProcessMatch> {
        for (index, group) in self.groups.iter().enumerate() {
            if let Some(comm) = &group.comm
                && !comm.iter().any(|name| name == &process.comm)
            {
                continue;
            }

            if let Some(exe) = &group.exe {
                let Some(process_exe) = process.exe.as_deref() else {
                    continue;
                };
                let basename = Path::new(process_exe)
                    .file_name()
                    .and_then(|name| name.to_str());
                if !exe
                    .iter()
                    .any(|value| value == process_exe || Some(value.as_str()) == basename)
                {
                    continue;
                }
            }

            let captures = if let Some(patterns) = &group.cmdline {
                let Some((pattern, captures)) = patterns.iter().find_map(|pattern| {
                    pattern
                        .captures(&process.cmdline)
                        .map(|captures| (pattern, captures))
                }) else {
                    continue;
                };
                pattern
                    .capture_names()
                    .flatten()
                    .filter_map(|name| {
                        captures
                            .name(name)
                            .map(|value| (name.to_owned(), value.as_str().to_owned()))
                    })
                    .collect()
            } else {
                HashMap::new()
            };

            // All selectors matched.
            return Some(ProcessMatch {
                config_index: index,
                name: group.name.clone(),
                captures,
            });
        }

        None
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ProcessIoStats {
    pub rchar: u64,
    pub wchar: u64,
    pub syscr: u64,
    pub syscw: u64,
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub cancelled_write_bytes: u64,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ProcessMemoryStats {
    pub vm_size: u64,
    pub vm_rss: u64,
    pub vm_data: u64,
    pub vm_stk: u64,
}
/// Count currently open file descriptors.
pub fn read_process_open_fds(pid: i32) -> Option<u64> {
    let path = format!("/proc/{pid}/fd");

    fs::read_dir(path)
        .ok()
        .map(|entries| entries.filter_map(Result::ok).count() as u64)
}

/// Read the soft RLIMIT_NOFILE value from /proc/<pid>/limits.
/// Returns -1 when the limit is unlimited.
pub fn read_process_fd_limit(pid: i32) -> Option<i64> {
    let content = fs::read_to_string(format!("/proc/{pid}/limits")).ok()?;

    let line = content
        .lines()
        .find(|line| line.starts_with("Max open files"))?;

    let soft_limit = line.split_whitespace().nth(3)?;

    if soft_limit == "unlimited" {
        return Some(-1);
    }

    soft_limit.parse::<i64>().ok()
}

/// Read process I/O counters from /proc/<pid>/io.
pub fn read_process_io(pid: i32) -> Option<ProcessIoStats> {
    let content = fs::read_to_string(format!("/proc/{pid}/io")).ok()?;

    let mut stats = ProcessIoStats::default();

    for line in content.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };

        let Ok(value) = value.trim().parse::<u64>() else {
            continue;
        };

        match key {
            "rchar" => stats.rchar = value,
            "wchar" => stats.wchar = value,
            "syscr" => stats.syscr = value,
            "syscw" => stats.syscw = value,
            "read_bytes" => stats.read_bytes = value,
            "write_bytes" => stats.write_bytes = value,
            "cancelled_write_bytes" => stats.cancelled_write_bytes = value,
            _ => {}
        }
    }

    Some(stats)
}

pub fn read_process_memory(pid: i32) -> Option<ProcessMemoryStats> {
    let path = format!("/proc/{}/status", pid);
    let content = std::fs::read_to_string(path).ok()?;

    let mut stats = ProcessMemoryStats::default();

    for line in content.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };

        let value = value.trim();

        let Some(value) = value.split_whitespace().next() else {
            continue;
        };

        let Ok(value) = value.parse::<u64>() else {
            continue;
        };

        match key {
            "VmSize" => stats.vm_size = value * 1024,
            "VmRSS" => stats.vm_rss = value * 1024,
            "VmData" => stats.vm_data = value * 1024,
            "VmStk" => stats.vm_stk = value * 1024,
            _ => {}
        }
    }

    Some(stats)
}

pub fn read_process_threads(pid: i32) -> Option<u64> {
    // PID 0 is the synthetic system entry, not a normal process.
    if pid <= 0 {
        return None;
    }

    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;

    status
        .lines()
        .find_map(|line| line.strip_prefix("Threads:")?.trim().parse::<u64>().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(comm: &str, exe: Option<&str>, cmdline: &str) -> ProcessInfo {
        ProcessInfo {
            comm: comm.to_string(),
            exe: exe.map(str::to_string),
            cmdline: cmdline.to_string(),
        }
    }

    fn process_name(
        name: Option<&str>,
        comm: Option<Vec<&str>>,
        exe: Option<Vec<&str>>,
        cmdline: Option<Vec<&str>>,
    ) -> ProcessName {
        ProcessName {
            name: name.map(str::to_string),
            comm: comm.map(|values| values.into_iter().map(str::to_string).collect()),
            exe: exe.map(|values| values.into_iter().map(str::to_string).collect()),
            cmdline: cmdline.map(|values| values.into_iter().map(str::to_string).collect()),
        }
    }

    fn matcher(groups: Vec<ProcessName>) -> ProcessMatcher {
        ProcessMatcher::new(&groups).unwrap()
    }

    #[test]
    fn matches_comm() {
        let matcher = matcher(vec![process_name(
            Some("ps-stats"),
            Some(vec!["ps-stats"]),
            None,
            None,
        )]);

        assert!(
            matcher
                .match_process(&process("ps-stats", None, ""))
                .is_some()
        );
    }

    #[test]
    fn matches_executable_path_and_basename() {
        for selector in ["/usr/bin/ps-stats", "ps-stats"] {
            let matcher = matcher(vec![process_name(None, None, Some(vec![selector]), None)]);
            assert!(
                matcher
                    .match_process(&process("ps-stats", Some("/usr/bin/ps-stats"), ""))
                    .is_some()
            );
        }
    }

    #[test]
    fn matches_cmdline_regex_and_captures() {
        let matcher = matcher(vec![process_name(
            None,
            None,
            None,
            Some(vec![r"^/usr/bin/ps-stats\s+--config\s+(?P<config>.*)$"]),
        )]);

        let result = matcher
            .match_process(&process(
                "ps-stats",
                None,
                "/usr/bin/ps-stats --config /etc/ps-stats/config.json",
            ))
            .unwrap();

        assert_eq!(
            result.captures.get("config").map(String::as_str),
            Some("/etc/ps-stats/config.json")
        );
    }

    #[test]
    fn selectors_are_combined_with_and_semantics() {
        let matcher = matcher(vec![process_name(
            None,
            Some(vec!["ps-stats"]),
            Some(vec!["/usr/bin/ps-stats"]),
            Some(vec![r"^/usr/bin/ps-stats\s+--config\s+.*$"]),
        )]);

        assert!(
            matcher
                .match_process(&process(
                    "ps-stats",
                    Some("/usr/bin/ps-stats"),
                    "/usr/bin/ps-stats --config /etc/ps-stats/config.json"
                ))
                .is_some()
        );
        assert!(
            matcher
                .match_process(&process(
                    "ps-stats",
                    Some("/usr/bin/ps-stats"),
                    "/usr/bin/ps-stats --version"
                ))
                .is_none()
        );
    }

    #[test]
    fn only_first_matching_group_is_returned() {
        let matcher = matcher(vec![
            process_name(Some("first"), Some(vec!["ps-stats"]), None, None),
            process_name(Some("second"), Some(vec!["ps-stats"]), None, None),
        ]);
        let result = matcher
            .match_process(&process("ps-stats", None, ""))
            .unwrap();

        assert_eq!(result.config_index, 0);
        assert_eq!(result.name.as_deref(), Some("first"));
    }

    #[test]
    fn missing_executable_does_not_match_exe_selector() {
        let matcher = matcher(vec![process_name(None, None, Some(vec!["ps-stats"]), None)]);

        assert!(
            matcher
                .match_process(&process("ps-stats", None, ""))
                .is_none()
        );
    }
}
