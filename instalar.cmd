@echo off
rem Compila BuildDesk y lo deja en la carpeta "programa", con sus datos al lado (programa\datos).
rem Cierre BuildDesk antes de correrlo.
cd /d "%~dp0"
rem whisper.cpp (dentro del programa) se compila con CMake, que viene con Visual Studio Build Tools: si no esta en el
rem PATH, se busca donde lo deja Visual Studio.
where cmake >nul 2>nul || call :buscar_cmake
where cmake >nul 2>nul || (echo Falta CMake: instale Visual Studio Build Tools con "Desarrollo para el escritorio con C++" ^(trae CMake^) y vuelva a correr instalar.cmd & exit /b 1)
cargo build --release -p escritorio -p tablero || exit /b 1
if not exist programa mkdir programa
rem 0.4.3 instalador: los datos de esta instalacion van al lado (programa\datos), como siempre; sin esa carpeta
rem BuildDesk usaria la del usuario de Windows (C:\Users\<usuario>\BuildDesk), la de BuildDesk-instalar.exe.
if not exist programa\datos mkdir programa\datos
copy /y target\release\BuildDesk.exe programa\ >nul || (echo No se pudo copiar: la app sigue abierta? & exit /b 1)
copy /y target\release\builddesk-consola.exe programa\ >nul || (echo No se pudo copiar builddesk-consola.exe: cierre Claude Desktop y Claude Code, y vuelva a correrlo & exit /b 1)
rem Whisper (audios a texto, paso 4.5f): el programa ya lo trae por dentro; solo falta el modelo, que no va en el
rem repositorio por su tamano. Se copia de local\whisper si esta (y solo si cambio).
if exist "%~dp0local\whisper\ggml-*.bin" (
  if not exist programa\whisper mkdir programa\whisper
  xcopy /d /y /q "%~dp0local\whisper\ggml-*.bin" programa\whisper\ >nul || echo Aviso: no se pudo copiar el modelo de Whisper; los audios no se pasaran a texto
  rem Los modelos viejos, que ya no estan en local\whisper, se quitan: solo dentro de programa\whisper.
  for %%f in (programa\whisper\ggml-*.bin) do if not exist "%~dp0local\whisper\%%~nxf" del /q "%%f"
) else (
  echo Aviso: no esta el modelo de Whisper en local\whisper; BuildDesk funciona igual, pero sin pasar los audios a texto
)
echo Listo: %~dp0programa\BuildDesk.exe
goto :eof

:buscar_cmake
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if not exist "%VSWHERE%" exit /b 0
for /f "usebackq delims=" %%i in (`"%VSWHERE%" -latest -products * -property installationPath`) do set "PATH=%%i\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin;%PATH%"
exit /b 0
