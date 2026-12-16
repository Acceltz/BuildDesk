@echo off
rem Compila el Tablero y lo deja en la carpeta "programa", con sus datos al lado (programa\datos).
rem Cierre la app del Tablero antes de correrlo.
cd /d "%~dp0"
cargo build --release -p escritorio -p tablero || exit /b 1
if not exist programa mkdir programa
copy /y target\release\tablero-app.exe programa\ >nul || (echo No se pudo copiar: la app sigue abierta? & exit /b 1)
copy /y target\release\tablero.exe programa\ >nul || (echo No se pudo copiar tablero.exe: cierre Claude Desktop y Claude Code, y vuelva a correrlo & exit /b 1)
echo Listo: %~dp0programa\tablero-app.exe
