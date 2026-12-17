# BuildDesk

BuildDesk (antes «Tablero de obras») es una app de escritorio para Windows que junta en un solo lugar el **correo** y el **WhatsApp** de una obra o una
interventoría. Ordena los correos por contrato y prioridad, calcula plazos en días hábiles, marca los chats de
trabajo y deja que Claude (Claude Code del mismo PC) lea solo lo de trabajo y proponga respuestas.

Todo queda en el PC: una base SQLite en `programa\datos` junto al programa, sin nube. Nada se envía mientras el
interruptor de envío esté apagado (así viene).

## Carpetas

```
apps/
  escritorio/   la app BuildDesk.exe (Tauri 2): ventana, pantallas en ui/ (HTML, CSS y JS sin npm), comandos en src/
  tablero/      builddesk-consola.exe (consola y conector MCP) y librería compartida: servicio, envío, Claude (asistente)
crates/
  nucleo/       carpeta de datos, config.toml, claves (DPAPI), base y migraciones, respaldos, días hábiles,
                etiquetas, búsqueda, personas, chats propuestos
  correo/       IMAP (Gmail, hosting) y Microsoft Graph: leer, clasificar, guardar sin duplicados, enviar
  whatsapp/     motor propio (whatsapp-rust), chats y números, sincronización
docs/contexto/  cómo está armado, decisiones (08-decisiones.md) y licencias (09-licencias.md)
instalar.cmd    compila y deja la app en programa\
tools/          publicar.py: publica una versión (zip con los dos programas, sin rutas del PC) en GitHub
```

## Compilar e instalar

Requisitos: Windows 10/11, Rust (edición 2024), Visual Studio Build Tools con C++ y WebView2.

```powershell
.\instalar.cmd                 # con la app cerrada; deja programa\BuildDesk.exe y programa\builddesk-consola.exe
programa\BuildDesk.exe         # la app; la primera vez crea programa\datos
```

Pruebas (todas usan una carpeta temporal, nunca datos reales):

```powershell
cargo build --workspace --all-targets
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Privacidad

- `programa\` (base, claves, correos, chats, sesiones de WhatsApp) y `config.toml` nunca entran al repositorio.
- Las pruebas usan servidores de correo de mentira en 127.0.0.1, correos inventados (`.example`) y números
  inventados; ninguna prueba vincula un número real ni envía nada.
- Las notas propias de cada PC van en `CLAUDE.local.md`, que tampoco se sube.

Más detalle en `docs/contexto/00-LEEME-PRIMERO.md`.
