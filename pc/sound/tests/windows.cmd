@echo off
rem End to end on Windows, in the person's session: windows.cmd EXAMPLES_FOLDER
rem Only commands the test player (pinned in the script); the other players are just read.
setlocal
set APPDATA=%TEMP%\discko-sound
del "%~1\player.log" 2>nul
start "" /b "%~1\player.exe" 12 playing
"%~1\listen.exe" < "%~dp0windows.txt"
echo ------- what the player received
type "%~1\player.log"
rmdir /s /q "%APPDATA%"
