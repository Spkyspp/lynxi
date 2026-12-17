@echo off
rem Signe Lynxi-Setup.exe (par defaut dans Telechargements) et cree Lynxi-Setup.exe.sig a cote.
rem On peut aussi glisser Lynxi-Setup.exe sur ce fichier.
cd /d "%~dp0"
cargo run --release --quiet -- signer %1
pause
