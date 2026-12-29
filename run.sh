#! /bin/bash


SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

exec "$SCRIPT_DIR/target/release/ps-stats" \
  --config-path "$SCRIPT_DIR/config/exporter.yaml" \
  --web-listen-address "${WEB_LISTEN_ADDRESS:-0.0.0.0:9256}" \
  --log-level "${LOG_LEVEL:-info}" \
  --log-file "${LOG_FILE:-$SCRIPT_DIR/logs/ps-stats.log}"
