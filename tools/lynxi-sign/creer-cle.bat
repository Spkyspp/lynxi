@echo off
rem Cree la cle privee qui signe les mises a jour de Lynxi (une seule fois).
cd /d "%~dp0"
cargo run --release --quiet -- creer-cle
pause
