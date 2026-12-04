@echo off
rem Klik dua kali: jalankan Djie Shell Dev dengan data dummy (lihat run-dev-demo.ps1)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0run-dev-demo.ps1" %*
if errorlevel 1 pause
