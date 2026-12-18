//! Versión 0.4.3: las reglas de texto que antes estaban repetidas, en un solo lugar.
//!
//! - [`plano`] y [`simple`]: comparar sin mayúsculas ni tildes («Muñoz» = «Munoz», «José» = «Jose»). Antes había
//!   siete formas y no todas quitaban la «ñ», así que «Muñoz» y «Munoz» no se juntaban en una lista.
//! - [`invisible`] y [`de_direccion`]: los caracteres que no se ven. Antes había cinco listas.

/// Una letra minúscula sin su tilde (también «ñ» → «n» y «ç» → «c»). Para letras ya en minúscula: [`plano`] baja
/// primero las mayúsculas.
pub fn sin_tilde(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        otro => otro,
    }
}

/// Minúsculas y sin tildes, para comparar y buscar (como `remove_diacritics` del buscador). La única forma: personas,
/// listas, contactos, reglas, etiquetas y lo que Claude nombra.
pub fn plano(t: &str) -> String {
    t.to_lowercase().chars().map(sin_tilde).collect()
}

/// [`plano`] y con los espacios juntos («  José   Muñoz » → «jose munoz»), para comparar nombres.
pub fn simple(t: &str) -> String {
    plano(t).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Las marcas que voltean o aíslan el texto (U+200E, U+200F, U+202A-202E, U+2066-2069): «factura\u{202E}fdp.exe» se
/// ve como «factura exe.pdf». WhatsApp las mete en los nombres y en los números.
pub fn de_direccion(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Caracteres invisibles de formato (categoría Cf de Unicode, más las etiquetas U+E0000-E007F): las marcas de
/// dirección ([`de_direccion`]) y los que esconden letras (U+200B, U+FEFF…). Ojo: U+200D une emojis («👨‍👩‍👧»).
pub fn invisible(c: char) -> bool {
    de_direccion(c)
        || matches!(c,
            '\u{AD}' | '\u{600}'..='\u{605}' | '\u{61C}' | '\u{6DD}' | '\u{70F}' | '\u{890}'..='\u{891}'
            | '\u{8E2}' | '\u{180E}' | '\u{200B}'..='\u{200D}' | '\u{2060}'..='\u{2064}' | '\u{206A}'..='\u{206F}'
            | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}' | '\u{110BD}' | '\u{110CD}' | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}' | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{E007F}')
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn munoz_y_jose_se_juntan_con_o_sin_tilde() {
        assert_eq!(plano("Muñoz"), plano("MUNOZ"));
        assert_eq!(plano("José"), "jose");
        assert_eq!(plano("ÁÉÍÓÚ Üñ Ç âêîôû ãõ"), "aeiou un c aeiou ao");
        assert_eq!(simple("  José   Muñoz \n"), "jose munoz");
        assert_eq!(simple("Comité de OBRA"), simple("comite de obra"));
        // Lo demás no cambia: números, signos y emojis.
        assert_eq!(plano("Acta N.º 7 👍"), "acta n.º 7 👍");
    }

    #[test]
    fn invisibles_y_marcas_de_direccion() {
        for c in ['\u{202E}', '\u{2066}', '\u{200E}', '\u{200F}'] {
            assert!(de_direccion(c) && invisible(c));
        }
        for c in ['\u{200B}', '\u{FEFF}', '\u{2060}', '\u{AD}', '\u{E0041}'] {
            assert!(invisible(c) && !de_direccion(c));
        }
        for c in ['a', 'ñ', ' ', '👍', '\u{1F3FD}', '\u{FE0F}'] {
            assert!(!invisible(c));
        }
    }
}
