#!/bin/sh
# 收集端进程监管：支持管理端一键更新替换 /data/furnace-server 后自动重启。
set -u

BIN=/data/furnace-server
MARK=/data/furnace-server.restart

# 每次容器启动都以镜像内置二进制为准,否则重建镜像后仍会跑数据卷里的旧版本。
# 管理端一键更新替换的是 $BIN,只在本容器内重启进程;容器重启后回到镜像版本。
cp /usr/local/bin/furnace-server "$BIN"
chmod 755 "$BIN"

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
