#!/bin/bash
# The container's health check: GET /v1/health on the address the server listens on, no curl needed (the image has none).
# Exit 0 when the server answers 200, 1 otherwise. bash opens the connection itself (/dev/tcp); the timeout is the
# HEALTHCHECK's. It reads MELDFRAME_LISTEN, as the server does, and asks the loopback address when the server listens on
# every interface.
set -eu
listen=${MELDFRAME_LISTEN:-0.0.0.0:8080}
host=${listen%:*}
port=${listen##*:}
case "$host" in
  0.0.0.0 | '[::]') host=127.0.0.1 ;;
  '['*']') host=${host#[}; host=${host%]} ;;
esac
exec 3<>"/dev/tcp/$host/$port"
printf 'GET /v1/health HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n' >&3
IFS= read -r status <&3 || exit 1
case "$status" in
  'HTTP/1.'?' 200'*) exit 0 ;;
esac
exit 1
