# ps-stats
**Linux Process metrics exporter**

![Grafana dashboard showing ps-stats process metrics](media/ps_stats-flow.png)

**ps-stats** is a lightweight Linux process metrics exporter for Prometheus. It scans Linux process information and exposes selected CPU, memory, I/O, thread, and file-descriptor metrics over HTTP. It is designed to be simple to run from the command line, with a low memory footprint and low CPU overhead.

Project repository: [github.com/ajithdesilva/ps-stats](https://github.com/ajithdesilva/ps-stats).

This project is a simplified exporter based on [procmon-ps-stats](https://github.com/lparcq/procmon-ps-stats), created by **Laurent Pelecq**.
See [Credits](#Credits)

## Features

- Select processes by name (`comm`), executable (`exe`), or command-line regular expression (`cmdline`).
- Configure collection interval and metric families in YAML.
- Expose metrics in Prometheus text format at `/metrics`.
- Build and run using the included shell scripts.
- Optional local Prometheus and Grafana stack with a provisioned dashboard.

## Requirements

- Linux
- Rust 1.85 or newer (for building from source)
- Docker Engine with the Docker Compose plugin (optional, for the local monitoring stack)

## Build and run

From the project root:

```bash
./build.sh && ./run.sh
```

`build.sh` creates an optimized release binary at `target/release/ps-stats`. `run.sh` starts it with `config/exporter.yaml`, listens on `0.0.0.0:9256`, and writes logs to `logs/ps-stats.log`. The scripts locate project files relative to themselves, so they do not depend on a particular checkout location.

### Prebuilt binaries

Run `./build_all.sh` to build the binaries for the supported Linux targets. The script places them in `dist/`:

| Platform | Architecture | Target | Binary |
| --- | --- | --- | --- |
| Linux | x86_64 (AMD64) | `x86_64-unknown-linux-gnu` | [`ps-stats-linux-amd64`](dist/ps-stats-linux-amd64) |
| Linux | ARMv7 hard-float (ARM32) | `armv7-unknown-linux-gnueabihf` | [`ps-stats-linux-arm32`](dist/ps-stats-linux-arm32) |
| Linux | AArch64 (ARM64) | `aarch64-unknown-linux-gnu` | [`ps-stats-linux-arm64`](dist/ps-stats-linux-arm64) |

The default listener accepts connections on all interfaces. Restrict access with your firewall, or use `WEB_LISTEN_ADDRESS=127.0.0.1:9256 ./run.sh` when only local access is needed. The run script also accepts `LOG_LEVEL` and `LOG_FILE` environment variables.

To run the binary with explicit options:

```bash
./<PATH>/ps-stats \
  --config-path <PATH>/config/exporter.yaml \
  --web-listen-address 0.0.0.0:9256 \
  --log-level info \
  --log-file <PATH>/logs/ps-stats.log
```
* `<PATH>` = ps-stats base path
  
Available options:

| Option | Description |
| --- | --- |
| `--config-path` | Required YAML configuration path |
| `--web-listen-address` | Required HTTP listen address, for example `127.0.0.1:9256` |
| `--log-level` | `trace`, `debug`, `info`, `warn`, or `error` (default: `info`) |
| `--log-file` | Optional log file; logs go to the console when omitted |


Check that the exporter is responding:

```bash
curl http://localhost:9256/metrics
```

## Configuration
parameters:

| Selector | Source | Matching |
| --- | --- |--- |
| `comm` | /proc/pid/stat | Exact match |
| `exe` | /proc/pid/exe |	Exact path or executable basename
| `cmdline` | /proc/pid/cmdline |	Regex match

* When multiple selectors are specified in one process group, use OR semantics:
* When multiple patterns exist within a selector, any matching pattern is sufficient.

Edit [`config/exporter.yaml`](config/exporter.yaml) to choose which processes to monitor, how often to collect data, and which metric families to expose. The checked-in example matches `snapd` and `ps-stats` and collects metrics every five seconds.

```yaml
process_names:
  - name: "snapd"
    comm:
      - snapd
  - name: "process-exporter"
    exe:
      - ps-stats

collector:
  interval: 5s

metrics:
  cpu: true
  memory: true
  io: true
  threads: true
  file_descriptors: true
```


Each `process_names` entry needs at least one selector. You can use one or more of `comm`, `exe`, and `cmdline`; when an entry contains multiple selectors, all specified selectors must match. `cmdline` values are regular expressions. The optional `name` gives matched processes a readable group name in the exported metrics.

## Local Prometheus and Grafana

The repository includes Docker Compose files, Prometheus configuration, Grafana provisioning, and a default dashboard under [`monitoring/`](monitoring/).

1. Build:

   ```bash
   ./build.sh
   ```

2. Start the exporter from the project root:

   ```bash
   ./run.sh
   ```

3. In a separate terminal, start Prometheus and Grafana:

   ```bash
   cd ./monitoring
   ./start_monitor.sh
   ```

   Prometheus is available at [http://localhost:9090](http://localhost:9090) and Grafana at [http://localhost:3000](http://localhost:3000). The default local Grafana login is `admin` / `123321`; change it before using Grafana in any shared or exposed environment.

4. In Grafana, open **Dashboards → ps-stats → Linux Process Monitor**. The dashboard and Prometheus data source are provisioned automatically.

Prometheus is configured to scrape `host.docker.internal:9256`; the Compose configuration maps this name to the Docker host. If your Docker setup does not support the `host-gateway` mapping, change the target in [`monitoring/prometheus/prometheus.yml`](monitoring/prometheus/prometheus.yml) to an address reachable from the Prometheus container.

To stop the local stack:

```bash
cd ./monitoring
./stop_monitor.sh
```

The monitoring Compose files publish Prometheus and Grafana on all host interfaces by default. Keep these services local or secure them appropriately before exposing them to a network.

## Dashboard and captures

The provisioned dashboard definition is [`dashboard.json`](monitoring/grafana/dashboards/dashboard.json). It includes host and process CPU, memory, uptime, thread, and file-descriptor panels.

**Process exporter dashboard**

![Grafana dashboard showing ps-stats process metrics](media/captures/Screenshot1.png)

**Additional process examples**

asterisk
![Grafana dashboard showing snapd process metrics](media/captures/ps-stats_asterisk.png)
snapd
![Grafana dashboard showing snapd process metrics](media/captures/Screenshot2.png)

[Watch the Grafana monitoring walkthrough](media/captures/Screencast.mp4).
<video src="media/captures/Screencast.mp4" width="1000%" height="480" controls></video>


# Credits
**Author:** Ajjith de Silva — [ajithdesilva@gmail.com](mailto:ajithdesilva@gmail.com)  
**Project:** [ajithdesilva/ps-stats](https://github.com/ajithdesilva/ps-stats)

This simplified project is derived from [procmon-ps-stats](https://github.com/lparcq/procmon-ps-stats) by **Laurent Pelecq**. 
The original project provided the foundation and inspiration for this exporter; please see its repository for the upstream project and its history.
</a>


This project is distributed under the [GNU General Public License v3.0 or later](LICENSE).