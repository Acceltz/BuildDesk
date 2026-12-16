# Cuentas de Microsoft 365: registrar la app (una sola vez)

Para leer cuentas de Microsoft 365 (Outlook de empresa) la app necesita un **identificador de aplicación**
(«client_id») que se saca registrando la app en Microsoft Entra. Se hace una vez y sirve para todas las
cuentas de la organización. No tiene costo. Sin esto, `tablero correo agregar` con tipo Microsoft dice que
falta el client_id; Gmail y hosting funcionan sin esto.

Quien lo hace: un administrador del Microsoft 365 de la empresa (o el usuario, si lo es).

## Pasos

1. Entrar a <https://entra.microsoft.com> con la cuenta de administrador.
2. **Aplicaciones → Registros de aplicaciones → Nuevo registro.**
   - Nombre: `Tablero de obras` (cualquiera; es lo que verá cada persona al iniciar sesión).
   - Tipos de cuenta: **«Solo cuentas de este directorio organizativo»** (una sola empresa). Si las cuentas
     son de varias empresas, escoger «Cuentas de cualquier directorio organizativo».
   - URI de redirección: dejarla vacía.
   - Registrar.
3. En la página de la app, copiar el **Id. de aplicación (cliente)**: es el `client_id`. Copiar también el
   **Id. de directorio (inquilino)** si se escogió «solo este directorio».
4. **Autenticación → Configuración avanzada → Permitir flujos de clientes públicos: Sí.** Guardar.
   (Es lo que permite iniciar sesión con un código desde la consola, sin guardar ninguna contraseña.)
5. **Permisos de API → Agregar un permiso → Microsoft Graph → Permisos delegados**, y marcar:
   - `Mail.Read` (leer el correo; **no** permite enviar ni borrar),
   - `User.Read` (saber con qué cuenta se inició sesión),
   - `offline_access` (seguir leyendo sin volver a iniciar sesión cada hora).
   - `Mail.Send` (enviar, paso 4.3d: solo se usa si el usuario prende el envío en Configuración → Envío; una
     cuenta lo da, una vez, con «Autorizar envío» en esa misma pantalla).

   Luego **«Conceder consentimiento de administrador»** para que cada persona no tenga que aceptarlo.
6. Abrir `config.toml` (en la carpeta de datos) y llenar:

   ```toml
   [correo.microsoft]
   client_id = "el Id. de aplicación del paso 3"
   inquilino = "el Id. de directorio del paso 3"   # o "organizations" si son varias empresas
   ```

## Agregar una cuenta

Con el servicio cerrado:

```powershell
tablero correo agregar --direccion persona@empresa.com --tipo microsoft
```

La consola muestra una dirección (`https://microsoft.com/devicelogin`) y un código. Se abre esa dirección en
cualquier navegador, se escribe el código y se inicia sesión **con esa misma cuenta**. La app revisa que la
cuenta sea la correcta y guarda, cifrado con DPAPI en `claves\`, solo el permiso para seguir leyendo (nunca la
contraseña).

## Si deja de funcionar

`tablero correo cuentas` muestra el error. «Microsoft no renovó el acceso … hay que volver a agregar la cuenta» pasa si cambiaron la
contraseña de la cuenta, si un administrador revocó el acceso o si la cuenta lleva unos 90 días sin leerse
(la app cerrada todo ese tiempo). Se arregla borrando la cuenta y volviendo a agregarla (en el paso 4 habrá un
botón para esto; por ahora, pedírselo a Claude).
