@echo off
rem Compila el Tablero y lo deja en la carpeta "programa", con sus datos al lado (programa\datos).
rem Cierre la app del Tablero antes de correrlo.
cd /d "%~dp0"
cargo build --release -p escritorio -p tablero || exit /b 1
if not exist programa mkdir programa
copy /y target\release\tablero-app.exe programa\ >nul || (echo No se pudo copiar: la app sigue abierta? & exit /b 1)
copy /y target\release\tablero.exe programa\ >nul || (echo No se pudo copiar tablero.exe: cierre Claude Desktop y Claude Code, y vuelva a correrlo & exit /b 1)
rem Whisper (audios a texto, paso 4.5f): no va en el repositorio por su tamano; se copia de local\whisper si esta.
if exist "%~dp0local\whisper\bin\whisper-cli.exe" (
  xcopy /e /i /y /d /q "%~dp0local\whisper" programa\whisper >nul || echo Aviso: no se pudo copiar Whisper; los audios no se pasaran a texto
) else (
  echo Aviso: no esta Whisper en local\whisper; el Tablero funciona igual, pero sin pasar los audios a texto
)
echo Listo: %~dp0programa\tablero-app.exe
