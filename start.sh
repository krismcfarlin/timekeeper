#!/usr/bin/env bash
set -e

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

echo "==> Starting Timekeeper dev environment"
exec "$SCRIPT_DIR/dev.sh"
