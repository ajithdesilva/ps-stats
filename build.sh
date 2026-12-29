
#! /bin/bash

BUILD_DATE="$(date -u +'%Y-%m-%d %H:%M:%S UTC')" cargo build --release --bin ps-stats
