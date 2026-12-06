@echo off
setlocal
cd /d "%~dp0..\pc"
if not exist logs mkdir logs
python -m uvicorn unified_server:app --host 127.0.0.1 --port 8101 > logs\pc_server.log 2>&1
