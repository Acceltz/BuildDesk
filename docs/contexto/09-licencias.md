# Licencias

Librerías que el proyecto usa directamente (revisado el 2026-12-14 con `cargo metadata`). Todas permiten uso
comercial sin publicar el código propio.

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| tokio | 1.54.2 | MIT | tareas en paralelo, esperas, señales de cierre |
| sqlx (con SQLite incluido) | 0.9.1 | MIT o Apache-2.0 | base de datos y migraciones |
| serde | 1.0.230 | MIT o Apache-2.0 | leer y escribir datos |
| toml | 1.2.3 | MIT o Apache-2.0 | config.toml |
| chrono | 0.4.46 | MIT o Apache-2.0 | fechas |
| ~~directories~~ | 6.0.0 | MIT o Apache-2.0 | quitada el 2026-12-14 (los datos van junto al programa) |
| windows | 0.101.0 | MIT o Apache-2.0 | DPAPI de Windows |
| uuid | 1.29.3 | Apache-2.0 o MIT | identificadores |
| thiserror | 2.0.21 | MIT o Apache-2.0 | mensajes de error |
| anyhow | 1.0.105 | MIT o Apache-2.0 | errores del ejecutable |
| clap | 4.6.10 | MIT o Apache-2.0 | comandos (`tablero servicio`) |
| tracing, tracing-appender, tracing-subscriber | 0.1.44 / 0.2.5 / 0.3.23 | MIT | registro |
| tempfile (solo pruebas) | 3.27.0 | MIT o Apache-2.0 | carpetas temporales de prueba |

Agregadas en el paso 2 (correo), revisado el 2026-12-14:

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| async-imap | 0.12.0 | MIT o Apache-2.0 | leer Gmail y hosting por IMAP |
| async-native-tls / native-tls | 0.6.0 / 0.2.18 | MIT o Apache-2.0 | conexión cifrada (usa la de Windows) |
| mail-parser | 1.0.5 | Apache-2.0 o MIT | abrir el correo original (MIME) |
| reqwest | 0.13.5 | MIT o Apache-2.0 | Microsoft 365 (Graph y el inicio de sesión) |
| regex | 1.13.2 | MIT o Apache-2.0 | encontrar plazos en el texto |
| sha2, hex | 0.11.3 / 0.4.3 | MIT o Apache-2.0 | huella de cada adjunto y correo |
| percent-encoding | 2.3.2 | MIT o Apache-2.0 | enlaces de Gmail y Microsoft |
| serde_json | 1.0.157 | MIT o Apache-2.0 | respuestas de Microsoft |
| futures | 0.3.34 | MIT o Apache-2.0 | leer los correos que llegan por IMAP |
| rpassword | 7.5.5 | Apache-2.0 | escribir la contraseña sin que se vea |
| wiremock (solo pruebas) | 0.6.5 | MIT o Apache-2.0 | Microsoft de mentira en las pruebas |

Agregadas en el paso 4 (la app), revisado el 2026-12-14:

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| tauri, tauri-build | 2.13.1 / 2.8.1 | Apache-2.0 o MIT | la ventana de la app (usa WebView2 de Windows) |
| windows (más funciones) | 0.101.0 | MIT o Apache-2.0 | abrir archivos con su programa (ShellExecute) |
| windows (más funciones: UI_Notifications, Data_Xml_Dom, Foundation, Win32_System_Registry) | 0.101.0 | MIT o Apache-2.0 | avisos de Windows de los chats vigilados (paso 4.3b); no es librería nueva |

Agregadas en el paso 4.2 (motor propio de WhatsApp), revisado el 2026-12-14:

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| whatsapp-rust (y sus partes `wacore`, `wacore-noise`, `wacore-appstate`, `wacore-binary`, almacenamiento SQLite, transporte tokio, cliente ureq) | 0.8.0 | MIT | el motor: vincularse con QR y recibir mensajes (no oficial) |
| wacore-libsignal | 0.8.0 | MIT y BSD-3-Clause | el cifrado de extremo a extremo de WhatsApp |
| waproto | 0.8.0 | MIT y Apache-2.0 | la forma de los mensajes de WhatsApp |
| qrcode | 0.15.0 | MIT o Apache-2.0 | dibujar el QR para vincular |
| lettre (y sus partes `email-encoding`, `email_address` MIT o Apache-2.0, `quoted_printable` 0BSD) | 0.11.26 | MIT | armar y enviar correo por SMTP (paso 4.3d) |
| base64 | 0.22.1 | MIT o Apache-2.0 | el correo armado que se le pasa a Microsoft Graph |

Ninguna es GPL ni AGPL (se revisaron todas las del `Cargo.lock`; las únicas con MPL o GPL como alternativa son las
de Tauri y las ya anotadas abajo).

Tauri trae indirectas con MPL-2.0 (`cssparser`, `selectors`, `dtoa-short`, sin modificar), BSD-3-Clause
(`brotli`) y CC0 (`dunce`); ninguna obliga a publicar el código de la app.

SQLite es de dominio público. Entre las dependencias indirectas hay licencias MIT, Apache-2.0, Zlib, Unicode-3.0
y una MPL-2.0 (`option-ext`, que trae `directories`): MPL solo obliga a publicar cambios hechos a ese mismo
archivo, y no se modifica. Dos indirectas ofrecen GPL o LGPL *como alternativa* (`self_cell`, `r-efi`): se
usan con su otra licencia (Apache-2.0 o MIT), que no obliga a nada.

Agregadas en la versión 2 (visor de documentos de oficina), revisado el 2026-12-15:

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| calamine (y sus partes `atoi_simd` MIT o Apache-2.0, `codepage` Apache-2.0 o MIT) | 0.40.0 | MIT | leer Excel (.xlsx, .xlsb, .xls) y .ods para verlos |
| zip (con `deflate64`, MIT) | 9.9.0 | MIT | abrir los .docx, .xlsx, .pptx y .zip sin sacarlos a disco |
| quick-xml | 0.42.0 | MIT | leer el XML de Word y PowerPoint (ya venía con Tauri) |
| cfb | 0.17.0 | MIT | el texto de los .doc y .ppt viejos |
| zune-heic (y `zune-core`, `zune-isobmff`, `zune-inflate`) | 0.5.1 | MIT o Apache-2.0 o Zlib | ver fotos de iPhone (.heic) |
| jpeg-encoder | 0.7.1 | (MIT o Apache-2.0) e IJG | pasar la foto .heic a JPEG para mostrarla. La licencia IJG pide decir: «this software is based in part on the work of the Independent JPEG Group» |

Estas traen indirectas: `fast-float2`, `typed-path`, `debug_unsafe`, `multiversion_no_op`, `zeroize_derive` y
`core_detect` (MIT o Apache-2.0), `cfg_aliases` y `nix` (MIT; `nix` solo se compila en Linux y Mac, no entra en el
programa de Windows), `zopfli` (Apache-2.0), `constant_time_eq` (CC0, MIT-0 o Apache-2.0) y `encoding_rs`
((Apache-2.0 o MIT) y BSD-3-Clause, sin modificar: como con `brotli`, la parte BSD solo pide conservar su aviso de
copyright).

Ninguna es GPL ni AGPL. (El crate `heic`, que también lee HEIC, es AGPL: no se usa.)
