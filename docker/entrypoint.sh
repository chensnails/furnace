#!/bin/sh
# 收集端进程监管：支持管理端一键更新替换 /data/furnace-server 后自动重启。
set -u

BIN=/data/furnace-server
MARK=/data/furnace-server.restart

if [ ! -x "$BIN" ]; then
  cp /usr/local/bin/furnace-server "$BIN"
  chmod 755 "$BIN"
fi

while :; do
  "$BIN" "$@" &
  pid=$!
  wait "$pid"
  code=$?
  if [ -f "$MARK" ]; then
    rm -f "$MARK"
    sleep 1
    continue
  fi
  exit "$code"
done
