use std::{
    borrow::Cow,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering as AtomicOrdering},
    },
    thread,
    time::Duration,
};

use crate::{
    config::process_exporter::{MetricsConfig, ProcessExporterConfig},
    matcher::process::{
        self, ProcessIoStats, ProcessMemoryStats, read_process_fd_limit, read_process_io,
        read_process_memory, read_process_open_fds, read_process_threads,
    },
    process::ProcessIdentity,
    process::{
        Aggregation, Collector, ForestProcessManager, FormattedMetric, MetricDataType,
        MetricNamesParser, ProcessManager, ProcessResult,
    },
    sighdr::SignalHandler,
};
use log::info;

use strum::{EnumMessage, IntoEnumIterator};
// ======================================================
// State
// ======================================================

use std::process::Command;

struct State<'a> {
    collector: Collector<'a>,
    manager: Box<dyn ProcessManager>,
}

impl<'a> State<'a> {
    fn new(
        metrics: &'a [FormattedMetric],
        matcher: &process::ProcessMatcher,
    ) -> anyhow::Result<Self> {
        let manager: Box<dyn ProcessManager> =
            Box::new(ForestProcessManager::with_matcher(matcher.clone()));

        Ok(Self {
            collector: Collector::new(Cow::Borrowed(metrics)),
            manager,
        })
    }

    fn current_datetime(&mut self) -> String {
        Command::new("date")
            .arg("+%Y-%m-%d %H:%M:%S")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
            .unwrap_or_else(|| "unknown".to_string())
    }

    fn refresh_metrics(&mut self) -> ProcessResult<bool> {
        info!(
            "metrics collection refreshed at : {}",
            self.current_datetime()
        );
        self.manager.refresh(&mut self.collector)
    }
}

// ======================================================
// Application
// ======================================================

pub struct Application {
    every: Duration,
    metrics: Vec<FormattedMetric>,
    metrics_config: MetricsConfig,
    process_matcher: process::ProcessMatcher,
}

impl Application {
    // --------------------------------------------------
    // Create Application
    // --------------------------------------------------

    pub fn new(process_exporter_config: &ProcessExporterConfig) -> anyhow::Result<Self> {
        // Initialize process matcher from YAML.
        let process_matcher = process::ProcessMatcher::new(&process_exporter_config.process_names)?;

        // Collector refresh interval.
        let every = process_exporter_config.collector.interval;

        // Metric configuration.
        let metrics_config = process_exporter_config.metrics;

        // Original  metric definitions.
        let metric_names = ["time:cpu-raw+ratio", "mem:vm", "time:elapsed"];

        // Parse  metrics.
        let mut parser = MetricNamesParser::new();
        let metrics = parser.parse(&metric_names)?;

        Ok(Self {
            every,
            metrics,
            metrics_config,
            process_matcher,
        })
    }

    // --------------------------------------------------
    // Prometheus Web Server
    // --------------------------------------------------

    pub fn run_web(&self, address: &str) -> anyhow::Result<()> {
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;

        let mut state = State::new(&self.metrics, &self.process_matcher)?;

        // Initial metrics collection.
        state.refresh_metrics()?;

        // Initial Prometheus snapshot.
        let metrics = Arc::new(RwLock::new(render_prometheus(
            &state.collector,
            &self.metrics_config,
        )));

        let shutdown = Arc::new(AtomicBool::new(false));
        let signal_handler = SignalHandler::new()?;

        // Start HTTP server thread.
        let server_metrics = Arc::clone(&metrics);
        let server_shutdown = Arc::clone(&shutdown);
        println!("Starting Prometheus exporter on {address}");
        let server_thread = thread::spawn(move || {
            run_http_server(listener, server_metrics, server_shutdown);
        });

        // Periodically refresh process metrics.
        let run_result = (|| -> anyhow::Result<()> {
            while !signal_handler.caught() {
                let deadline = std::time::Instant::now() + self.every;

                while !signal_handler.caught() {
                    let remaining = deadline.saturating_duration_since(std::time::Instant::now());

                    if remaining.is_zero() {
                        break;
                    }

                    thread::sleep(remaining.min(Duration::from_millis(100)));
                }

                if signal_handler.caught() {
                    println!("Termination signal received. \nInitiating shutdown...");
                    info!("Termination signal received. Initiating shutdown...");

                    break;
                }

                state.refresh_metrics()?;

                let snapshot = render_prometheus(&state.collector, &self.metrics_config);

                *metrics.write().unwrap_or_else(|e| e.into_inner()) = snapshot;
            }

            Ok(())
        })();

        info!("Shutting down HTTP server...");
        println!("Shutting down HTTP server...");
        shutdown.store(true, AtomicOrdering::Relaxed); // Stop HTTP server.

        if server_thread.join().is_err() {
            log::error!("HTTP server thread panicked");
            println!("HTTP server thread panicked");
        }
        println!("HTTP server stopped.\nPrometheus exporter stopped successfully");
        info!("HTTP server thread panicked");
        info!("Prometheus exporter stopped successfully");

        run_result
    }
}

fn render_prometheus(collector: &Collector<'_>, config: &MetricsConfig) -> String {
    use std::fmt::Write;

    let mut output = String::new();

    let processes: Vec<_> = collector.lines().collect();

    // --------------------------------------------------
    // 1. Read Linux process information once per process
    // --------------------------------------------------

    let linux_processes: Vec<_> = processes
        .iter()
        .map(|process| {
            let pid = process.pid();

            (
                process.name().to_owned(),
                pid,
                // File descriptors
                if config.file_descriptors {
                    read_process_open_fds(pid)
                } else {
                    None
                },
                if config.file_descriptors {
                    read_process_fd_limit(pid)
                } else {
                    None
                },
                // I/O
                if config.io {
                    read_process_io(pid)
                } else {
                    None
                },
                // Memory
                if config.memory {
                    read_process_memory(pid)
                } else {
                    None
                },
                // Threads
                if config.threads {
                    read_process_threads(pid)
                } else {
                    None
                },
            )
        })
        .collect();

    // --------------------------------------------------
    // 2. Export Linux process metrics
    // --------------------------------------------------

    macro_rules! export_linux_metric {
        ($name:expr, $help:expr, $metric_type:expr, $extract:expr) => {{
            writeln!(&mut output, "# HELP {} {}", $name, $help).unwrap();
            writeln!(&mut output, "# TYPE {} {}", $name, $metric_type).unwrap();

            for (name, pid, open_fds, fd_limit, io, memory, threads) in &linux_processes {
                if let Some(value) = $extract(*open_fds, *fd_limit, *io, *memory, *threads) {
                    writeln!(
                        &mut output,
                        "{}{{process=\"{}\",pid=\"{}\"}} {}",
                        $name,
                        escape_label_value(name),
                        pid,
                        value
                    )
                    .unwrap();
                }
            }
        }};
    }

    // Threads
    if config.threads {
        export_linux_metric!(
            "threads",
            "Number of threads in the process.",
            "gauge",
            |_, _, _, _, threads: Option<u64>| { threads.map(|v| v.to_string()) }
        );
    }

    // File descriptors
    if config.file_descriptors {
        export_linux_metric!(
            "open_fds",
            "Open file descriptors.",
            "gauge",
            |fds: Option<u64>, _, _, _, _| { fds.map(|v| v.to_string()) }
        );

        export_linux_metric!(
            "fd_limit",
            "Maximum soft limit of open file descriptors. -1=unlimited.",
            "gauge",
            |_, limit: Option<i64>, _, _, _| { limit.map(|v| v.to_string()) }
        );
    }

    // Process I/O statistics
    if config.io {
        export_linux_metric!(
            "wchar",
            "Bytes passed to write-related system calls.",
            "counter",
            |_, _, io: Option<ProcessIoStats>, _, _| { io.map(|v| v.wchar.to_string()) }
        );

        export_linux_metric!(
            "syscr",
            "Number of read-related system calls.",
            "counter",
            |_, _, io: Option<ProcessIoStats>, _, _| { io.map(|v| v.syscr.to_string()) }
        );

        export_linux_metric!(
            "syscw",
            "Number of write-related system calls.",
            "counter",
            |_, _, io: Option<ProcessIoStats>, _, _| { io.map(|v| v.syscw.to_string()) }
        );

        export_linux_metric!(
            "read_bytes",
            "Bytes read from storage.",
            "counter",
            |_, _, io: Option<ProcessIoStats>, _, _| { io.map(|v| v.read_bytes.to_string()) }
        );

        export_linux_metric!(
            "write_bytes",
            "Bytes written to storage.",
            "counter",
            |_, _, io: Option<ProcessIoStats>, _, _| { io.map(|v| v.write_bytes.to_string()) }
        );

        export_linux_metric!(
            "cancelled_write_bytes",
            "Bytes cancelled from storage write operations.",
            "counter",
            |_, _, io: Option<ProcessIoStats>, _, _| {
                io.map(|v| v.cancelled_write_bytes.to_string())
            }
        );
    }

    // Process memory statistics
    if config.memory {
        export_linux_metric!(
            "memory_virtual_bytes",
            "Virtual memory size in bytes.",
            "gauge",
            |_, _, _, memory: Option<ProcessMemoryStats>, _| {
                memory.map(|v| v.vm_size.to_string())
            }
        );

        export_linux_metric!(
            "memory_rss_bytes",
            "Resident memory size in bytes.",
            "gauge",
            |_, _, _, memory: Option<ProcessMemoryStats>, _| {
                memory.map(|v| v.vm_rss.to_string())
            }
        );

        export_linux_metric!(
            "memory_data_bytes",
            "Data segment and heap memory in bytes.",
            "gauge",
            |_, _, _, memory: Option<ProcessMemoryStats>, _| {
                memory.map(|v| v.vm_data.to_string())
            }
        );

        export_linux_metric!(
            "memory_stack_bytes",
            "Stack memory in bytes.",
            "gauge",
            |_, _, _, memory: Option<ProcessMemoryStats>, _| {
                memory.map(|v| v.vm_stk.to_string())
            }
        );
    }

    // --------------------------------------------------
    // 3. Export existing metrics
    // --------------------------------------------------

    for (metric_index, metric) in collector.metrics().enumerate() {
        let metric_id = metric.id.as_str();

        // CPU metrics
        if !config.cpu && metric_id.contains("cpu") {
            continue;
        }

        //  memory metrics, e.g. mem_vm
        if !config.memory && (metric_id.starts_with("mem_") || metric_id.contains("memory")) {
            continue;
        }

        let mut value_index = 0;

        if !metric.aggregations.has(Aggregation::None) {
            value_index += 1;
        }

        for aggregation in Aggregation::iter() {
            if !metric.aggregations.has(aggregation) {
                continue;
            }

            let metric_name = format!(
                "{}{}",
                sanitize_metric_name(metric.id.as_str()),
                aggregation_suffix(aggregation)
            );

            let metric_type = match aggregation {
                Aggregation::None => match metric.id.data_type() {
                    MetricDataType::Counter => "counter",
                    MetricDataType::Gauge => "gauge",
                },
                Aggregation::Min | Aggregation::Max | Aggregation::Ratio => "gauge",
            };

            let description = escape_help_text(metric.id.get_message().unwrap_or("process metric"));

            writeln!(
                &mut output,
                "# HELP {metric_name} {description} ({aggregation:?})"
            )
            .unwrap();

            writeln!(&mut output, "# TYPE {metric_name} {metric_type}").unwrap();

            for process in &processes {
                let Some(sample) = process.samples_as_slice().get(metric_index) else {
                    continue;
                };

                let Some(value) = sample.values().nth(value_index) else {
                    continue;
                };

                let prometheus_value = match aggregation {
                    Aggregation::Ratio => {
                        format!("{:.3}", *value as f64 / 1000.0)
                    }
                    _ => value.to_string(),
                };

                writeln!(
                    &mut output,
                    "{metric_name}{{process=\"{}\",pid=\"{}\"}} {}",
                    escape_label_value(process.name()),
                    process.pid(),
                    prometheus_value
                )
                .unwrap();
            }

            value_index += 1;
        }
    }

    output
}

fn sanitize_metric_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn escape_label_value(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn aggregation_suffix(aggregation: Aggregation) -> &'static str {
    match aggregation {
        Aggregation::None => "",
        Aggregation::Min => "_min",
        Aggregation::Max => "_max",
        Aggregation::Ratio => "_ratio",
    }
}

fn handle_http_connection(
    mut stream: TcpStream,
    metrics: &Arc<RwLock<String>>,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;

    let request_line = {
        let mut reader = BufReader::new(&mut stream);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        line
    };

    let (status, content_type, body) = if request_line.starts_with("GET /metrics ") {
        let body = metrics.read().unwrap_or_else(|e| e.into_inner()).clone();

        ("200 OK", "text/plain; version=0.0.4; charset=utf-8", body)
    } else if request_line.starts_with("GET /health ") {
        ("200 OK", "text/plain; charset=utf-8", "ok\n".to_string())
    } else {
        (
            "404 Not Found",
            "text/plain; charset=utf-8",
            "not found\n".to_string(),
        )
    };

    write!(
        stream,
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         \r\n",
        body.len()
    )?;

    stream.write_all(body.as_bytes())?;
    stream.flush()?;

    Ok(())
}

fn run_http_server(listener: TcpListener, metrics: Arc<RwLock<String>>, shutdown: Arc<AtomicBool>) {
    while !shutdown.load(AtomicOrdering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Err(err) = handle_http_connection(stream, &metrics) {
                    log::debug!("HTTP connection error: {err}");
                }
            }

            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25));
            }

            Err(err) => {
                log::error!("HTTP server error: {err}");
                break;
            }
        }
    }

    log::info!("HTTP server stopped");
}

fn escape_help_text(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\n', "\\n")
}
