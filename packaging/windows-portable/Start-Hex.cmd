@echo off
setlocal
set "APPDATA=%~dp0Profile"
set "LOCALAPPDATA=%~dp0Profile"
set "USERPROFILE=%~dp0Profile"
set "TEMP=%~dp0Temp"
set "TMP=%~dp0Temp"
start "" /d "%~dp0." "%~dp0hex.exe" %*
