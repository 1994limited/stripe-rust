#!/usr/bin/env bash
# Runs the test suite against stripe-mock, starting it if needed.
# Install stripe-mock with: go install github.com/stripe/stripe-mock@latest
set -euo pipefail

PORT="${STRIPE_MOCK_PORT:-12111}"
HOST="${STRIPE_MOCK_HOST:-localhost}"

if ! curl -s -o /dev/null "http://${HOST}:${PORT}/"; then
    MOCK="$(command -v stripe-mock || echo "${HOME}/go/bin/stripe-mock")"
    echo "starting stripe-mock on port ${PORT}"
    "${MOCK}" -http-port "${PORT}" >/dev/null 2>&1 &
    trap 'kill $! 2>/dev/null || true' EXIT
    for _ in $(seq 1 50); do
        curl -s -o /dev/null "http://${HOST}:${PORT}/" && break
        sleep 0.1
    done
fi

cargo test "$@"
