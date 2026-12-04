@echo off
chcp 65001 >nul
setlocal
title Relay Gateway

rem 窗口版：双击后开一个桌面窗口，关窗口即停止服务。
rem 配置按顺序找：命令行 --config > 当前目录 > exe 所在目录
set "GW_PORT=8788"
if not "%~1"=="" set "GW_PORT=%~1"

set "EXE=%~dp0relay-gateway.exe"
if not exist "%EXE%" set "EXE=%~dp0target\release\relay-gateway.exe"
if not exist "%EXE%" set "EXE=%~dp0target\debug\relay-gateway.exe"
if not exist "%EXE%" (
  echo 找不到 relay-gateway.exe
  echo 请先执行：cargo build --release
  pause
  exit /b 1
)

echo 正在启动 Relay Gateway（端口 %GW_PORT%）...
"%EXE%" --port %GW_PORT%
if errorlevel 1 pause
endlocal
