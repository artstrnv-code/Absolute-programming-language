@echo off
setlocal
"%~dp0abs_core.exe" -1 "%~1" -2 "%~2" -3 "%~3" -4 "%~4" -5 "%~dp0apl.exe"
exit /b %ERRORLEVEL%
