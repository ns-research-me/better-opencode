@echo off
rem Better OpenCode (name undecided) — Windows build wrapper.
rem Builds locally only; uploads/publishes nothing. Installers are
rem unsigned (SmartScreen will warn). See docs\RELEASING.md.
rem Usage: scripts\build-windows.bat [-Dev] [-SkipTests] [-InstallTauriCli]
setlocal
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0build-windows.ps1" %*
exit /b %ERRORLEVEL%
