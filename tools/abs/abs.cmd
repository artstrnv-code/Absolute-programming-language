@echo off
setlocal
set "abs_root=%~dp0"
set "abs_command=%~1"
set "abs_first=%~2"
set "abs_second=%~3"
set "abs_tail=%~4"
if "%~4"=="" goto abs_run
set "abs_raw=%*"
set "abs_prefix=%1 %2 %3 "
call set "abs_tail=%%abs_raw:*%abs_prefix%=%%"
:abs_run
"%abs_root%abs_core.exe" -1 "%abs_command%" -2 "%abs_first%" -3 "%abs_second%" -4 "%abs_tail%" -5 "%abs_root%apl.exe"
exit /b %ERRORLEVEL%
