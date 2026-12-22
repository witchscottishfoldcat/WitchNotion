@echo off
setlocal EnableDelayedExpansion
set "args="
:next
if "%~1"=="" goto run
set "arg=%~1"
if not "!arg:~0,9!"=="--target=" set args=!args! "%~1"
shift
goto next
:run
zig cc -target x86_64-windows-gnu !args!
