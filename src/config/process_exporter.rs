// ps-ttats -- process monitor for Linux
// Copyright (C) 2020-2026  Ajith de Silva
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Deserializer};
use std::fs;
use std::path::Path;
use std::time::Duration;

/// Root Process Exporter configuration.
#[derive(Debug, Deserialize)]
pub struct ProcessExporterConfig {
    pub process_names: Vec<ProcessName>,

    #[serde(default)]
    pub collector: CollectorConfig,

    #[serde(default)]
    pub metrics: MetricsConfig,
}

/// Collector configuration.
#[derive(Debug, Deserialize)]
pub struct CollectorConfig {    
    #[serde(
        default = "default_interval",
        deserialize_with = "deserialize_duration"
    )]
    pub interval: Duration,
}

/// Metrics export configuration.
#[derive(Debug, Deserialize, Clone, Copy)]
pub struct MetricsConfig {
    #[serde(default = "default_true")]
    pub cpu: bool,

    #[serde(default = "default_true")]
    pub memory: bool,

    #[serde(default = "default_true")]
    pub io: bool,

    #[serde(default = "default_true")]
    pub threads: bool,

    #[serde(default = "default_true")]
    pub file_descriptors: bool,
}
fn default_interval() -> Duration {
    Duration::from_secs(5)
}

fn deserialize_duration<'de, D>(deserializer: D) -> Result<Duration, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;

    humantime::parse_duration(&value).map_err(serde::de::Error::custom)
}

fn default_true() -> bool {
    true
}

/// A single process matching configuration.
#[derive(Debug, Deserialize)]
pub struct ProcessName {
    /// Optional process group name.
    pub name: Option<String>,

    /// Linux process comm selectors.
    pub comm: Option<Vec<String>>,

    /// Executable path or basename selectors.
    pub exe: Option<Vec<String>>,

    /// Regular expressions matched against the joined command line.
    pub cmdline: Option<Vec<String>>,
}

impl Default for CollectorConfig {
    fn default() -> Self {
        Self {
            interval: default_interval(),
        }
    }
}

impl Default for MetricsConfig {
    fn default() -> Self {
        Self {
            cpu: true,
            memory: true,
            io: true,
            threads: true,
            file_descriptors: true,
        }
    }
}

impl ProcessExporterConfig {
    /// Load configuration from a YAML file.
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref();

        let contents = fs::read_to_string(path).with_context(|| {
            format!(
                "Unable to read Process Exporter configuration: {}",
                path.display()
            )
        })?;

        let config: Self = yaml_serde::from_str(&contents).with_context(|| {
            format!(
                "Invalid Process Exporter YAML configuration: {}",
                path.display()
            )
        })?;

        config.validate()?;

        Ok(config)
    }

    /// Validate the configuration.
    pub fn validate(&self) -> Result<()> {
        if self.process_names.is_empty() {
            bail!("process_names must contain at least one entry");
        }

        if self.collector.interval.is_zero() {
            bail!("collector.interval must be greater than zero");
        }

        for (index, process) in self.process_names.iter().enumerate() {
            let has_selector =
                process.comm.is_some() || process.exe.is_some() || process.cmdline.is_some();

            if !has_selector {
                bail!(
                    "process_names[{}]: at least one selector is required",
                    index
                );
            }

            Self::validate_selector(index, "comm", process.comm.as_ref())?;
            Self::validate_selector(index, "exe", process.exe.as_ref())?;
            Self::validate_selector(index, "cmdline", process.cmdline.as_ref())?;

            if let Some(patterns) = &process.cmdline {
                for (pattern_index, pattern) in patterns.iter().enumerate() {
                    regex::Regex::new(pattern).with_context(|| {
                        format!(
                            "process_names[{}].cmdline[{}] is not a valid regular expression",
                            index, pattern_index
                        )
                    })?;
                }
            }

            if let Some(name) = &process.name {
                if name.trim().is_empty() {
                    bail!("process_names[{}]: name cannot be empty", index);
                }
            }
        }

        Ok(())
    }

    /// Validate an optional selector list.
    fn validate_selector(index: usize, selector: &str, values: Option<&Vec<String>>) -> Result<()> {
        if let Some(values) = values {
            if values.is_empty() {
                bail!(
                    "process_names[{}]: {} cannot be an empty list",
                    index,
                    selector
                );
            }

            for (value_index, value) in values.iter().enumerate() {
                if value.trim().is_empty() {
                    bail!(
                        "process_names[{}]: {}[{}] cannot be empty",
                        index,
                        selector,
                        value_index
                    );
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_config_deserializes_all_process_selectors() {
        let config: ProcessExporterConfig =
            yaml_serde::from_str(include_str!("../../config/exporter.yaml")).unwrap();
        config.validate().unwrap();

        assert_eq!(config.process_names.len(), 2);
        assert_eq!(
            config.process_names[0].comm.as_deref(),
            Some(&["snapd".to_string()][..])
        );
        assert_eq!(
            config.process_names[0].exe.as_deref(),
            Some(&["/usr/lib/snapd/snapd".to_string()][..])
        );
        assert_eq!(
            config.process_names[0].cmdline.as_deref(),
            Some(&[r"^/usr/lib/snapd/snapd\s+--config\s+.*$".to_string()][..])
        );
        assert_eq!(config.collector.interval, Duration::from_secs(5));
        assert!(config.metrics.cpu);
        assert!(config.metrics.memory);
        assert!(config.metrics.io);
        assert!(config.metrics.threads);
        assert!(config.metrics.file_descriptors);
    }
}
