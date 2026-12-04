@echo off
chcp 65001 >nul
setlocal
title Relay Gateway Console

rem 控制台版：适合当服务跑、看实时日志。
set "GW_PORT=8789"
if not "%~1"=="" set "GW_PORT=%~1"

set "EXE=%~dp0gw-cli.exe"
if not exist "%EXE%" set "EXE=%~dp0target\release\gw-cli.exe"
if not exist "%EXE%" set "EXE=%~dp0target\debug\gw-cli.exe"
if not exist "%EXE%" (
  echo 找不到 gw-cli.exe
  echo 请先执行：cargo build --release
  pause
  exit /b 1
)

set "RUST_LOG=info,gw_api=info,gw_runtime=info,hyper=warn,reqwest=warn"
echo 正在启动 Relay Gateway（控制台，端口 %GW_PORT%）...
echo 面板：http://127.0.0.1:%GW_PORT%/
"%EXE%" serve --listen 127.0.0.1:%GW_PORT%
if errorlevel 1 pause
endlocal
