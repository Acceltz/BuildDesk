# Licencias

Librerías que el proyecto usa directamente (revisado el 2026-12-14 con `cargo metadata` y al agregar cada una).
Todas permiten uso comercial sin publicar el código propio. **Ninguna es GPL ni AGPL** (se revisaron todas las del
`Cargo.lock`); las pocas con MPL o con GPL o LGPL como alternativa están anotadas abajo, cada una con por qué no
obliga a nada.

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| tokio | 1.54.2 | MIT | tareas en paralelo, esperas, señales de cierre |
| sqlx (con SQLite incluido) | 0.9.1 | MIT o Apache-2.0 | base de datos y migraciones |
| serde | 1.0.230 | MIT o Apache-2.0 | leer y escribir datos |
| toml | 1.2.3 | MIT o Apache-2.0 | config.toml |
| chrono | 0.4.46 | MIT o Apache-2.0 | fechas |
| ~~directories~~ | 6.0.0 | MIT o Apache-2.0 | quitada el 2026-12-14 (los datos van junto al programa) |
| windows | 0.101.0 | MIT o Apache-2.0 | DPAPI de Windows; con más funciones: abrir archivos con su programa (ShellExecute, paso 4), avisos de los chats vigilados (4.3b) y el espacio libre del disco (4.6a) |
| uuid | 1.29.3 | Apache-2.0 o MIT | identificadores |
| thiserror | 2.0.21 | MIT o Apache-2.0 | mensajes de error |
| anyhow | 1.0.105 | MIT o Apache-2.0 | errores del ejecutable |
| clap | 4.6.10 | MIT o Apache-2.0 | comandos (`builddesk-consola servicio`) |
| tracing, tracing-appender, tracing-subscriber | 0.1.44 / 0.2.5 / 0.3.23 | MIT | registro |
| tempfile (solo pruebas) | 3.27.0 | MIT o Apache-2.0 | carpetas temporales de prueba; desde la 0.4.1 solo la usa `crates/pruebas` (`::pruebas::carpeta()`) |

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

Agregadas en el paso 4.2 (motor propio de WhatsApp), revisado el 2026-12-14:

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| whatsapp-rust (y sus partes `wacore`, `wacore-noise`, `wacore-appstate`, `wacore-binary`, almacenamiento SQLite, transporte tokio, cliente ureq) | 0.8.0 (desde la versión 3.5, de git: ver abajo) | MIT | el motor: vincularse con QR y recibir mensajes (no oficial) |
| wacore-libsignal | 0.8.0 | MIT y BSD-3-Clause | el cifrado de extremo a extremo de WhatsApp |
| waproto | 0.8.0 | MIT y Apache-2.0 | la forma de los mensajes de WhatsApp |
| qrcode | 0.15.0 | MIT o Apache-2.0 | dibujar el QR para vincular |
| lettre (y sus partes `email-encoding`, `email_address` MIT o Apache-2.0, `quoted_printable` 0BSD) | 0.11.26 | MIT | armar y enviar correo por SMTP (paso 4.3d) |
| base64 | 0.22.1 | MIT o Apache-2.0 | el correo armado que se le pasa a Microsoft Graph |

Tauri trae indirectas con MPL-2.0 (`cssparser`, `selectors`, `dtoa-short`, sin modificar), BSD-3-Clause
(`brotli`) y CC0 (`dunce`); ninguna obliga a publicar el código de la app.

SQLite es de dominio público. Entre las dependencias indirectas hay licencias MIT, Apache-2.0, Zlib, Unicode-3.0
y una MPL-2.0 (`option-ext`, que trae `dirs-sys`, por `dirs` de Tauri): MPL solo obliga a publicar cambios hechos a ese mismo
archivo, y no se modifica. Dos indirectas ofrecen GPL o LGPL *como alternativa* (`self_cell`, `r-efi`): se
usan con su otra licencia (Apache-2.0 o MIT), que no obliga a nada.

Agregadas en la versión 2 y en la 3 (al final: la copia del celular, los stickers y las listas), revisado el 2026-12-16 al juntarlas:

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| ogg | 0.9.2 | BSD-3-Clause | separar los paquetes de las notas de voz de WhatsApp (Ogg) para pasarlas a texto (paso 4.5f) |
| opus-decoder (y `thiserror`, ya usada) | 0.1.1 | MIT o Apache-2.0 | decodificar el sonido Opus de las notas de voz, en Rust puro, sin código en C (paso 4.5f) |
| whisper-rs (y `whisper-rs-sys`, en copia corregida en `vendor/`; para compilar trae `cmake`, MIT o Apache-2.0, y `fs_extra`, MIT) | 0.16.0 (0.15.0) | Unlicense | Whisper dentro del programa: pasar los audios de trabajo a texto en el PC, sin internet (paso 4.5f) |
| static_vcruntime (solo para compilar `builddesk-consola.exe`, antes `tablero.exe`; la misma que ya usa tauri-build en la app) | 3.0.0 | MIT, Apache-2.0 o Zlib | que el programa lleve por dentro la biblioteca de C++ de Microsoft y no pida el Visual C++ Redistributable (paso 4.5f) |
| whisper.cpp y ggml (el código en C/C++ que trae `whisper-rs-sys` y queda dentro del programa; su licencia en `vendor/whisper-rs-sys/whisper.cpp/LICENSE`) | 1.8.3 | MIT | el motor de Whisper |
| pdf-writer | 0.16.0 | MIT o Apache-2.0 | escribir el PDF de evidencia de un chat (4.7a) |
| ttf-parser | 0.25.1 | MIT o Apache-2.0 | leer la letra Arial de Windows (qué letras tiene y su ancho) |
| subsetter | 0.2.6 | MIT o Apache-2.0 | recortar la letra a las que usa el PDF (pesa poco y se ve igual en cualquier PC) |
| image (solo JPEG, PNG, WebP y GIF) | 0.25.10 | MIT o Apache-2.0 | reducir las fotos que van dentro del PDF, y pasar a JPEG las fotos de iPhone en el visor |
| zune-jpeg, zune-core | 0.5.15 / 0.5.5 | MIT, Apache-2.0 o Zlib | leer JPEG (la trae image; zune-core también zune-heic) |
| image-webp | 0.2.5 | MIT o Apache-2.0 | leer WebP (la trae image) |
| moxcms, pxfm | 0.8.2 / 0.2.2 | BSD-3-Clause o Apache-2.0 | color de las imágenes (las trae image) |
| bytemuck, byteorder-lite, quick-error | 1.25.2 / 0.1.0 / 2.0.1 | MIT, Apache-2.0 o Unlicense | partes pequeñas que trae image |
| gif, weezl, color_quant (la parte GIF de image) | 0.14.2 / 0.1.12 / 1.1.0 | MIT o Apache-2.0 (color_quant: MIT) | paso 4.6e: leer un .gif propio para volverlo sticker animado |
| zip (con `deflate`, sobre `flate2` y `zlib-rs`, que ya estaban, y `deflate64`) | 9.9.0 | MIT | abrir dentro del programa el .zip que exporta WhatsApp (4.6c) y los .docx, .xlsx, .pptx y .zip del visor, sin sacarlos a disco |
| deflate64 | 0.1.12 | MIT | una forma de comprimir que usa Windows en algunos .zip (la trae zip) |
| typed-path, constant_time_eq, zeroize_derive, cfg_aliases | 0.13.0 / 0.6.2 / 1.5.0 / 0.2.2 | MIT o Apache-2.0; constant_time_eq además CC0 o MIT-0 | partes que trae `zip` (`nix`, MIT, también, pero solo se compila fuera de Windows) |
| calamine (y sus partes `atoi_simd` MIT o Apache-2.0, `codepage` Apache-2.0 o MIT) | 0.40.0 | MIT | leer Excel (.xlsx, .xlsb, .xls) y .ods para verlos |
| quick-xml | 0.42.0 | MIT | leer el XML de Word y PowerPoint (ya venía con Tauri) |
| cfb | 0.17.0 | MIT | el texto de los .doc y .ppt viejos |
| zune-heic (y `zune-isobmff` 0.5.0, `zune-inflate` 0.2.55) | 0.5.1 | MIT, Apache-2.0 o Zlib | leer las fotos de iPhone (.heic) |
| libsqlite3-sys (ya venía con sqlx; ahora se usa directo) | 0.40.0 | MIT | el respaldo en caliente con la función de copia de SQLite, sin `VACUUM INTO` (4.6a) |
| aes, ctr, ghash (y `polyval`) | 0.9.4 / 0.10.1 / 0.6.0 / 0.7.3 | MIT o Apache-2.0 | abrir la copia cifrada del celular (crypt15, AES-256-GCM) por partes, sin cargarla entera (4.6d; ya venían con whatsapp-rust) |
| hkdf (y `hmac`, que trae hkdf; usada directo solo en las pruebas) | 0.13.0 / 0.13.0 | MIT o Apache-2.0 | sacar la llave de la copia a partir de la clave de 64 dígitos (4.6d) |
| md-5 | 0.11.0 | MIT o Apache-2.0 | revisar la suma MD5 que WhatsApp pone al final de la copia (4.6d) |
| flate2 (con `zlib-rs`, ya estaba por zip) | 1.1.11 | MIT o Apache-2.0 | descomprimir la base que va dentro de la copia del celular (4.6d) y las fotos sin comprimir de un PDF escaneado de una lista (4.7d) |
| zeroize | 1.9.2 | Apache-2.0 o MIT | borrar de la memoria la clave de 64 dígitos apenas se usa (4.6d) |
| aes-gcm (solo en las pruebas) | 0.11.1 | Apache-2.0 o MIT | comprobar que el descifrado por partes da lo mismo que la librería de referencia (4.6d) |
| lopdf (sin sus partes por defecto) | 0.48.0 | MIT | sacar el texto de los PDF de una lista, y las fotos de las páginas de un PDF escaneado (4.7d) |
| rangemap, weezl, ecb | 1.9.0 / 0.2.1 / 0.2.1 | MIT o Apache-2.0 | partes pequeñas que trae lopdf |
| brotli-decompressor, alloc-no-stdlib, alloc-stdlib | 5.0.3 / 2.0.4 / 0.2.4 | BSD-3-Clause (brotli-decompressor también MIT) | descomprimir PDF con Brotli (lo trae lopdf; la parte BSD solo pide conservar su aviso de copyright) |

Indirectas de estas: `fast-float2`, `debug_unsafe`, `multiversion_no_op` y `core_detect` (MIT o Apache-2.0, las
trae calamine), `zopfli` (Apache-2.0; la trae calamine con la parte `deflate` de zip) y `encoding_rs` ((Apache-2.0 o
MIT) y BSD-3-Clause, sin modificar: como con `brotli`, la parte BSD solo pide conservar su aviso de copyright).

La letra del PDF no va en el programa: se lee de `Windows\Fonts` (Arial; si falta, Segoe UI) al armar cada PDF y se
mete recortada en él. Las dos permiten meterse en documentos para verlos e imprimirlos.

Lo que no va en el repositorio (lo copia `instalar.cmd` desde `local\whisper`):

| Archivo | Licencia | Para qué |
|---|---|---|
| Modelo `ggml-large-v3-turbo-q5_0.bin` (Whisper large-v3-turbo de OpenAI, cuantizado para whisper.cpp) | MIT | el modelo que usa Whisper |

El crate `heic`, que también lee HEIC, es AGPL: no se usa.

Agregadas en la versión 3, paso 4.6d (el celular por cable), revisado el 2026-12-16:

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| rsadb | 0.1.1 | MIT o Apache-2.0 | hablar ADB con el celular Android por USB dentro del programa (sin adb.exe, sin libusb, sin C) |

Indirectas de rsadb, todas MIT o Apache-2.0 (algunas también BSD-2-Clause como alternativa): `nusb` (USB en Rust puro: en Windows usa WinUSB, que viene con Windows), `rsa`, `pkcs1`, `pkcs8`, `spki`, `der`, `pem-rfc7468`, `base64ct`, `const-oid`, `signature`, `sha1`, `digest`, `block-buffer`, `crypto-common`, `cpufeatures`, `num-bigint-dig`, `num-integer`, `num-iter`, `libm` (MIT), `rand`, `rand_chacha`, `rand_core`, `ppv-lite86`, `zerocopy`, `zerocopy-derive`, y solo para Mac `io-kit-sys` y `mach2`. (Se descartó `adb_client`: su USB usa libusb, que es LGPL y va metida dentro del programa.)

Versión 3.5 (decisión 398), revisado el 2026-12-17: **whatsapp-rust se toma de git en un commit fijo**, no de
crates.io. Los 11 paquetes de la familia (`whatsapp-rust`, `wacore`, `wacore-appstate`, `wacore-binary`,
`wacore-derive`, `wacore-libsignal`, `wacore-noise`, `waproto`, `whatsapp-rust-sqlite-storage`,
`whatsapp-rust-tokio-transport`, `whatsapp-rust-ureq-http-client`) salen de `https://github.com/oxidezap/whatsapp-rust`
en el commit `f793a8999f6b2009151d0db0ed047890c9864583` (2026-12-14), con `[patch.crates-io]` en el `Cargo.toml` del
workspace. **Misma licencia que la 0.8.0** (MIT; `wacore-libsignal` MIT y BSD-3-Clause; `waproto` MIT y Apache-2.0).
Por qué: ese commit arregla el «error 400» al enviar a algunos grupos, y todavía no está publicado. Se vuelve a
crates.io (quitando el `[patch]`) cuando salga la 0.8.1 o la 0.9 (revisado el 2026-12-17: en crates.io la última
sigue siendo la 0.8.0).

Entran con ella (el cifrado post-cuántico Kyber / ML-KEM que ahora usa WhatsApp):

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| libcrux-ml-kem, libcrux-sha3, libcrux-intrinsics, libcrux-platform, libcrux-secrets, libcrux-traits | 0.0.12 / 0.0.12 / 0.0.10 / 0.0.4 / 0.0.8 / 0.0.10 | Apache-2.0 | ML-KEM (Kyber) verificado, de Cryspen |
| ml-kem, kem, module-lattice | 0.3.7 / 0.3.0 / 0.2.7 | Apache-2.0 o MIT | ML-KEM de RustCrypto |
| sha3, keccak, shake, sponge-cursor | 0.12.0 / 0.2.4 / 0.1.0 / 0.1.0 | MIT o Apache-2.0 | las funciones SHA-3 y SHAKE que pide ML-KEM |
| sha1_smol | 1.0.1 | BSD-3-Clause | SHA-1 para abrir la conexión por websocket (lo trae `tokio-websockets`; la parte BSD solo pide conservar su aviso de copyright) |

En el `Cargo.lock` aparecen también `hax-lib` (0.3.7 y 0.4.2, con sus macros), `core-models`, `pastey`,
`proc-macro-error2`, `num-bigint`, `nom` 7, `minimal-lexical`, `cexpr`, `bindgen`, `clang-sys`, `libloading` y
`crabgrind`, pero **no se compilan en Windows** (son para
verificar el código o para otros sistemas): no entran al programa. Salen del lock `aws-lc-rs`, `aws-lc-sys`,
`jobserver` y versiones viejas de `foldhash` y `hashbrown`.

Versión 3.7 (el correo con formato, 08-decisiones n.º 458-460), revisado el 2026-12-17:

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| ammonia | 4.2.6 | MIT o Apache-2.0 | limpiar el HTML de los correos antes de mostrarlo (sin scripts, formularios ni marcos) |
| maplit | 1.0.2 | MIT o Apache-2.0 | macros pequeñas que trae `ammonia` |

`ammonia` usa `html5ever` (MIT o Apache-2.0), que ya estaba en el `Cargo.lock`. `reqwest` (ya estaba) baja las
imágenes de internet de un correo solo cuando el usuario las permite.

Versión 0.4.2 (paso 4.8, la clave para abrir BuildDesk): la huella de la clave con argon2id y sal, de RustCrypto.
`windows` (ya estaba) además con Windows Hello (`Security_Credentials_UI`, `Win32_System_WinRT`) y el cuadro de la
clave de Windows (`Win32_Security`, `Win32_Security_Credentials`), puestas solo en `apps/escritorio/Cargo.toml`.

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| argon2 | 0.6.0 | MIT o Apache-2.0 | la huella de la clave para abrir (argon2id con sal; nunca se guarda la clave) |
| password-hash | 0.6.1 | MIT o Apache-2.0 | el formato de la huella (PHC) y la sal al azar; la trae `argon2` |
| phc | 0.6.1 | MIT o Apache-2.0 | leer y escribir el formato PHC; la trae `password-hash` |
| blake2 | 0.11.0 | MIT o Apache-2.0 | la función que usa argon2 por dentro; la trae `argon2` |

Versión 0.4.2, actualizarse solo desde GitHub (paso 4.9; decisiones 733-748 de `08-decisiones.md`), revisado el
2026-12-18:

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| ed25519-dalek | 2.2.0 | BSD-3-Clause | revisar la firma Ed25519 de cada versión que BuildDesk se baja (solo verificar; la firma la hace `tools/llave_actualizar.py`) |
| ed25519 | 2.2.3 | Apache-2.0 o MIT | el tipo de la firma que usa `ed25519-dalek` |
| curve25519-dalek, curve25519-dalek-derive | 4.1.3 / 0.1.1 | BSD-3-Clause / MIT o Apache-2.0 | la curva de Ed25519 |
| fiat-crypto | 0.2.9 | MIT, Apache-2.0 o BSD-1-Clause | la aritmética verificada que usa `curve25519-dalek` |
| sha2 | 0.10.9 | MIT o Apache-2.0 | la versión de SHA-512 que pide `ed25519-dalek` (BuildDesk sigue usando la 0.11 para lo suyo) |

Las licencias BSD solo piden conservar el aviso de copyright. `wiremock` (ya estaba) se usa también en las pruebas de
las actualizaciones (un GitHub de mentira en 127.0.0.1). La firma en `tools/` es Ed25519 en Python puro (la
implementación de referencia del RFC 8032, sección 6, con la licencia BSD simplificada que el IETF Trust da al
código de los RFC: se conserva el aviso en el archivo), sin librerías de afuera.

## 0.4.3 — instalador

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| embed-resource | 3.0.12 | MIT | poner el ícono de BuildDesk, el manifiesto (sin pedir administrador) y los datos del archivo dentro de `BuildDesk-instalar.exe` (ya la usaba `tauri-build` por dentro; ahora también directo) |

El modelo de voz que la app baja sola es el mismo de antes (`ggml-large-v3-turbo-q5_0.bin`, MIT, arriba). WebView2, que
el instalador baja de Microsoft solo si falta, es un componente de Windows con su propia licencia de Microsoft: no va
dentro de BuildDesk.

## 0.4.4 — voz de Claude

Para que Claude mande una nota de voz de WhatsApp cuando el usuario se lo pide (`apps/tablero/src/voz_claude.rs`;
decisiones n.º 953-963 de `08-decisiones.md`), revisado el 2026-12-18:

| Librería | Versión | Licencia | Para qué |
|---|---|---|---|
| opus | 0.3.1 | MIT o Apache-2.0 | codificar la nota en Opus (dentro del programa) |
| audiopus_sys | 0.2.2 | ISC | compila libopus dentro del programa (estático, con cmake) |
| libopus (dentro de audiopus_sys) | la que trae audiopus_sys (serie 1.3) | BSD-3-Clause | el codificador Opus de Xiph.Org |
| libloading | 0.9.1 | ISC | cargar las DLL de la voz solo al usarla (ya estaba en el árbol por otra librería) |
| tar | 0.4.47 | MIT o Apache-2.0 | sacar los archivos de los paquetes .tar.bz2 de la voz (sin funciones extra) |
| filetime | 0.2.30 | MIT o Apache-2.0 | la usa `tar` |
| bzip2 | 0.6.1 | MIT o Apache-2.0 | descomprimir los .tar.bz2 |
| libbz2-rs-sys | 0.2.8 | bzip2-1.0.6 (permisiva, tipo BSD) | bzip2 escrito en Rust (sin C) |

**Lo que BuildDesk baja, no va dentro del programa** (solo cuando el usuario toca «Bajar la voz» o pide el primer
audio; fuente fija en GitHub, con su tamaño y su sha256):

| Qué | Versión | Licencia | Para qué |
|---|---|---|---|
| sherpa-onnx (`sherpa-onnx-c-api.dll`, versión «MT»: no pide el Visual C++ Redistributable) | 2.0.4 | Apache-2.0 | el motor de texto a voz |
| ONNX Runtime (`onnxruntime.dll`, dentro del mismo paquete) | la de sherpa-onnx 2.0.4 | MIT | corre el modelo |
| Supertonic 3 (Supertone), int8, en el paquete de sherpa-onnx | 2026-05-11 | BigScience OpenRAIL-M (el código del paquete, MIT) | la voz: 10 voces, español |

OpenRAIL-M permite el uso comercial, pero prohíbe ciertos usos (entre otros, engañar o hacerse pasar por otra
persona). Sistema › Claude lo dice en palabras sencillas, con el enlace a la licencia; cada nota sale solo cuando el
usuario la pide y pasa «Por salir» para escucharla antes.
