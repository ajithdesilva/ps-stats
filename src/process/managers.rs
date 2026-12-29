// Oprs -- process monitor for Linux
// Copyright (C) 2024-2025 Laurent Pelecq
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.

use libc::pid_t;

use crate::matcher::process::{ProcessInfo as MatcherProcessInfo, ProcessMatcher};

use super::{
    Collector, Forest, ProcessInfo, SystemStat,
    forest::{ProcessClassifier, ProcessResult},
    format,
};

/// A process manager must define which processes must be followed.
pub trait ProcessManager {
    fn refresh(&mut self, collector: &mut Collector) -> ProcessResult<bool>;
}

// -----------------------------------------------------------------------------
// Process classifiers
// -----------------------------------------------------------------------------

/// Convert the OPRS process identity into the matcher input.
///
/// These fields are cached by OPRS when the process is discovered.
/// No additional procfs reads are required here.
fn matcher_process_info(pinfo: &ProcessInfo) -> MatcherProcessInfo {
    MatcherProcessInfo {
        comm: pinfo.cmd().clone(),
        exe: pinfo.executable().clone(),
        cmdline: pinfo.command_line().join(" "),
    }
}

/// Accept only processes matching the Process Exporter YAML configuration.
struct ProcessExporterClassifier<'a> {
    matcher: &'a ProcessMatcher,
}

impl ProcessClassifier for ProcessExporterClassifier<'_> {
    fn accept(&self, pi: &ProcessInfo) -> bool {
        self.matcher
            .match_process(&matcher_process_info(pi))
            .is_some()
    }
}

// -----------------------------------------------------------------------------
// Forest process manager
// -----------------------------------------------------------------------------

/// A process manager that monitors processes in the process tree.
pub struct ForestProcessManager {
    forest: Forest,
    matcher: ProcessMatcher,
}

impl ForestProcessManager {
    /// Create a forest manager that selects processes using
    /// Process Exporter YAML configuration.
    pub fn with_matcher(matcher: ProcessMatcher) -> Self {
        Self {
            forest: Forest::new(),
            matcher,
        }
    }

    /// Collect process metrics from the selected descendants.
    fn collect_descendants(
        &mut self,
        collector: &mut Collector,
        root_pids: &[pid_t],
    ) -> ProcessResult<()> {
        for root_pid in root_pids {
            for pinfo in self
                .forest
                .descendants(*root_pid)?
                .filter(|pinfo| !pinfo.hidden())
            {
                // Use the YAML group name when configured.
                // Otherwise preserve the original OPRS process name.
                let target_name = self
                    .matcher
                    .match_process(&matcher_process_info(pinfo))
                    .and_then(|matched| matched.name)
                    .unwrap_or_else(|| pinfo.name().to_owned());

                collector.collect(&target_name, pinfo);
            }
        }

        Ok(())
    }
}

impl ProcessManager for ForestProcessManager {
    fn refresh(&mut self, collector: &mut Collector) -> ProcessResult<bool> {
        // ---------------------------------------------------------------------
        // 1. Collect system metrics.
        // ---------------------------------------------------------------------

        let mut system = SystemStat::new();

        let system_info = format!(
            "[{} cores -- {}]",
            SystemStat::num_cores().unwrap_or(0),
            SystemStat::mem_total()
                .map(format::size)
                .unwrap_or("?".to_string())
        );

        collector.rewind();
        collector.collect_system(&mut system);

        collector.record(
            &system_info,
            None,
            &system.extract_metrics(collector.metrics()),
        );

        // Refresh the process forest.
        let changed = self.forest.refresh_if(&ProcessExporterClassifier {
            matcher: &self.matcher,
        })?;

        let root_pids = self.forest.root_pids();
        self.collect_descendants(collector, &root_pids)?;

        collector.finish();

        Ok(changed)
    }
}
