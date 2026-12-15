#!/usr/bin/env bash
# SSH tunnel to the Postgres container on the VPS.
#
# The database listens on 127.0.0.1:5432 inside the VPS, so it is not reachable
# over the network. This forwards localhost:5432 to the VPS loopback port.
#
# Usage: scripts/db-tunnel.sh {start|stop|status|restart}
#
# Override with env vars:
#   DB_TUNNEL_HOST=vps-nano      SSH host alias from ~/.ssh/config
#   DB_TUNNEL_PORT=5432          local port to bind
#   DB_TUNNEL_REMOTE_PORT=5432   Postgres port on the VPS
set -euo pipefail

SSH_HOST="${DB_TUNNEL_HOST:-vps-nano}"
LOCAL_PORT="${DB_TUNNEL_PORT:-5432}"
REMOTE_PORT="${DB_TUNNEL_REMOTE_PORT:-5432}"

running_pids() {
  lsof -ti "tcp:${LOCAL_PORT}" -sTCP:LISTEN 2>/dev/null || true
}

start() {
  if [ -n "$(running_pids)" ]; then
    echo "tunnel already up on 127.0.0.1:${LOCAL_PORT}"
    return 0
  fi
  ssh -f -N \
    -o BatchMode=yes \
    -o ExitOnForwardFailure=yes \
    -o ServerAliveInterval=30 \
    -o ServerAliveCountMax=3 \
    -L "${LOCAL_PORT}:127.0.0.1:${REMOTE_PORT}" "${SSH_HOST}"
  sleep 1
  if [ -z "$(running_pids)" ]; then
    echo "failed to start tunnel to ${SSH_HOST}:${REMOTE_PORT}" >&2
    return 1
  fi
  echo "tunnel up: 127.0.0.1:${LOCAL_PORT} -> ${SSH_HOST}:127.0.0.1:${REMOTE_PORT}"
}

stop() {
  local pids
  pids="$(running_pids)"
  if [ -z "$pids" ]; then
    echo "no tunnel on 127.0.0.1:${LOCAL_PORT}"
    return 0
  fi
  # shellcheck disable=SC2086
  kill $pids
  echo "tunnel stopped"
}

status() {
  local pids
  pids="$(running_pids)"
  if [ -z "$pids" ]; then
    echo "down (nothing listening on 127.0.0.1:${LOCAL_PORT})"
    return 1
  fi
  echo "up on 127.0.0.1:${LOCAL_PORT} (pids: ${pids//$'\n'/ })"
}

case "${1:-}" in
  start) start ;;
  stop) stop ;;
  status) status ;;
  restart) stop; start ;;
  *)
    echo "usage: $0 {start|stop|status|restart}" >&2
    exit 2
    ;;
esac
