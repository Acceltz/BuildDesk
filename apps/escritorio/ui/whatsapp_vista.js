// Versión 0.4.0: WhatsApp con el aspecto del prototipo del usuario. Cómo funciona no cambia (Chats, Listas y Personas
// siguen en app.js, listas.js y resumen.js); el aspecto está en correo.css. Aquí solo lo que el marco necesita saber.
"use strict";

// Chats respeta el filtro «Contrato» de arriba (verWhatsapp, en app.js, deja solo los chats de ese contrato). Listas
// y Personas no tienen contrato: la tira del marco dice que muestran todo.
vistasConContrato.add("whatsapp");
