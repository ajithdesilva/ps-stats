// ps-stats -- process monitor for Linux
// simplified extended version of Oprs -- details monitor for Linux by Laurent Pelecq - https://github.com/lparcq/procmon-oprs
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

#![deny(clippy::mem_forget)]

#[cfg(unix)]
extern crate libc;

use argh::FromArgs;
use process::SystemConf;
use simplelog::{TermLogger, WriteLogger};
use std::{fs::File, panic, path::PathBuf};
mod application;
mod config;
mod matcher;
mod process;
mod sighdr;

use application::Application;

//
// Command-line options
//

#[derive(FromArgs, PartialEq, Debug)]
/// ps-stats Prometheus process exporter.
struct Opt {
    /// process Exporter YAML configuration.
    #[argh(option, long = "config-path")]
    configpath: PathBuf,

    /// prometheus web metrics listen address.
    #[argh(
        option,
        long = "web-listen-address",
        description = "web metrics listen address"
    )]
    web_listen_address: String,

    /// logging level: trace, debug, info, warn, or error.
    #[argh(
        option,
        long = "log-level",
        description = "log level",
        default = "\"info\".to_string()"
    )]
    log_level: String,

    /// optional log file. If omitted, logs are written to the console.
    #[argh(option, long = "log-file", description = "log file path")]
    log_file: Option<PathBuf>,
}

//
// Logging
//

fn convert_log_level(level: &str) -> anyhow::Result<simplelog::LevelFilter> {
    match level.to_ascii_lowercase().as_str() {
        "trace" => Ok(simplelog::LevelFilter::Trace),
        "debug" => Ok(simplelog::LevelFilter::Debug),
        "info" => Ok(simplelog::LevelFilter::Info),
        "warn" | "warning" => Ok(simplelog::LevelFilter::Warn),
        "error" => Ok(simplelog::LevelFilter::Error),
        _ => anyhow::bail!(
            "Invalid log level '{}'. Expected trace, debug, info, warn, or error.",
            level
        ),
    }
}

fn configure_logging(log_level: &str, log_file: Option<&PathBuf>) -> anyhow::Result<()> {
    let level = convert_log_level(log_level)?;

    let config = simplelog::ConfigBuilder::new()
        .set_time_offset_to_local()
        .unwrap_or_else(|config| config)
        .build();

    match log_file {
        Some(path) => {
            WriteLogger::init(level, config, File::create(path)?)?;
        }
        None => {
            TermLogger::init(
                level,
                config,
                simplelog::TerminalMode::Mixed,
                simplelog::ColorChoice::Auto,
            )?;
        }
    }

    Ok(())
}

//
// Main
//
use std::fmt::Write as FmtWrite;

fn print_startup_banner(opt: &Opt, config: &config::process_exporter::ProcessExporterConfig) {
    let version = env!("CARGO_PKG_VERSION");
    let app_name = "ps-stats - Process Metrics Exporter";
    let author = "Ajith de Silva | ajithdesilva@gmail.com";
    let credits = "Laurent Pelecq | https://github.com/lparcq/procmon-oprs";
    let build_date = option_env!("BUILD_DATE").unwrap_or("not embedded");

    let log_destination = opt
        .log_file
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "console".to_string());

    let metrics = &config.metrics;

    let mut enabled_metrics = Vec::new();

    if metrics.cpu {
        enabled_metrics.push("CPU");
    }
    if metrics.memory {
        enabled_metrics.push("Memory");
    }
    if metrics.io {
        enabled_metrics.push("I/O");
    }
    if metrics.threads {
        enabled_metrics.push("Threads");
    }
    if metrics.file_descriptors {
        enabled_metrics.push("File Descriptors");
    }

    let enabled_metrics = if enabled_metrics.is_empty() {
        "None".to_string()
    } else {
        enabled_metrics.join(", ")
    };

    let mut banner = String::new();

    writeln!(banner).unwrap();
    writeln!(
        banner,
        "  +--------------------------------------------------------------+"
    )
    .unwrap();
    writeln!(
        banner,
        "  |             Process Metrics Prometheus Exporter               |"
    )
    .unwrap();
    writeln!(
        banner,
        "  +--------------------------------------------------------------+"
    )
    .unwrap();
    writeln!(banner, "  Application : {app_name}").unwrap();
    writeln!(banner, "  Version     : {version}").unwrap();
    writeln!(banner, "  Author      : {author}").unwrap();
    writeln!(banner, "  Credits     : {credits}").unwrap();
    writeln!(banner, "  Build Date  : {build_date}").unwrap();
    writeln!(
        banner,
        "  Platform    : {} / {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    )
    .unwrap();

    writeln!(banner).unwrap();
    writeln!(banner, "  RUNTIME CONFIGURATION").unwrap();
    writeln!(
        banner,
        "  --------------------------------------------------------------"
    )
    .unwrap();
    writeln!(banner, "  Config File : {}", opt.configpath.display()).unwrap();
    writeln!(banner, "  Web Address : {}", opt.web_listen_address).unwrap();
    writeln!(
        banner,
        "  Metrics URL : http://{}/metrics",
        opt.web_listen_address
    )
    .unwrap();
    writeln!(banner, "  Log Level   : {}", opt.log_level).unwrap();
    writeln!(banner, "  Log Output  : {log_destination}").unwrap();
    writeln!(banner, "  Processes   : {}", config.process_names.len()).unwrap();
    writeln!(banner, "  Interval    : {:?}", config.collector.interval).unwrap();
    writeln!(banner, "  Metrics     : {enabled_metrics}").unwrap();
    writeln!(banner).unwrap();
    writeln!(
        banner,
        "  --------------------------------------------------------------"
    )
    .unwrap();
    writeln!(banner, "  ps-stats is starting...").unwrap();
    writeln!(banner).unwrap();

    print!("{banner}");
}

fn start(opt: Opt) -> anyhow::Result<()> {
    // --------------------------------------------------
    // 1. Initialize logging
    // --------------------------------------------------

    configure_logging(&opt.log_level, opt.log_file.as_ref())?;

    // --------------------------------------------------
    // 2. Load Process Exporter YAML configuration
    // --------------------------------------------------

    let process_exporter_config =
        config::process_exporter::ProcessExporterConfig::from_file(&opt.configpath)?;

    print_startup_banner(&opt, &process_exporter_config);

    log::info!("Initializing process exporter");

    log::info!(
        "Loaded Process Exporter configuration from {}",
        opt.configpath.display()
    );

    log::info!(
        "Starting Prometheus web exporter on {}",
        opt.web_listen_address
    );

    // --------------------------------------------------
    // 3. Configure panic handling
    // --------------------------------------------------

    panic::set_hook(Box::new(|panic_info| {
        if let Some(s) = panic_info.payload().downcast_ref::<&str>() {
            log::error!("panic occurred: {s:?}");
        } else if let Some(s) = panic_info.payload().downcast_ref::<String>() {
            log::error!("panic occurred: {s:?}");
        } else if let Some(location) = panic_info.location() {
            log::error!(
                "panic occurred in file '{}' at line {}",
                location.file(),
                location.line(),
            );
        } else {
            log::error!("panic occurred but can't get location information...");
        }

        let backtrace = std::backtrace::Backtrace::force_capture();
        log::error!("{backtrace}");
    }));

    SystemConf::initialize()?; // Initialize system information

    let app = Application::new(&process_exporter_config)?; //Create application

    app.run_web(&opt.web_listen_address)?; //Start Prometheus web exporter
    println!("Process Exporter terminated.");
    Ok(())
}

fn main() {
    #[cfg(all(debug_assertions, target_os = "linux"))]
    unsafe {
        // Allow debugger to attach.
        libc::prctl(libc::PR_SET_PTRACER, -1, 0, 0, 0);
    }

    let opt: Opt = argh::from_env();

    if let Err(err) = start(opt) {
        eprintln!("{err:#}");
        std::process::exit(1);
    }
}
