//! Pruebas del visor de documentos. Los archivos de prueba se arman aquí mismo (zip con XML inventado); ninguno es
//! real.

use std::io::Write;

use super::*;

const PNG_1X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

fn png() -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(PNG_1X1)
        .unwrap()
}

fn zip_de(partes: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (nombre, datos) in partes {
        z.start_file(*nombre, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(datos).unwrap();
    }
    z.finish().unwrap().into_inner()
}

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#;

fn docx_con(cuerpo: &str) -> Vec<u8> {
    let documento = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document {W}><w:body>{cuerpo}</w:body></w:document>"#
    );
    let estilos = format!(
        r#"<w:styles {W}><w:style w:type="paragraph" w:styleId="Ttulo1"><w:name w:val="heading 1"/></w:style>
        <w:style w:type="paragraph" w:styleId="Vieta"><w:name w:val="List Bullet"/><w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr></w:style></w:styles>"#
    );
    let numeracion = format!(
        r#"<w:numbering {W}>
        <w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
          <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%1.%2)"/></w:lvl></w:abstractNum>
        <w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:lvlText w:val="o"/></w:lvl></w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#
    );
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        <Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>
        <Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="javascript:alert(1)" TargetMode="External"/>
        <Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="https://ejemplo.example/espia.png" TargetMode="External"/>
        </Relationships>"#;
    zip_de(&[
        ("word/document.xml", documento.as_bytes()),
        ("word/styles.xml", estilos.as_bytes()),
        ("word/numbering.xml", numeracion.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/image1.png", &png()),
    ])
}

fn p(texto: &str) -> String {
    format!("<w:p><w:r><w:t xml:space=\"preserve\">{texto}</w:t></w:r></w:p>")
}

fn docx_prueba() -> Vec<u8> {
    let cuerpo = [
        r#"<w:p><w:pPr><w:pStyle w:val="Ttulo1"/></w:pPr><w:r><w:t>Informe de interventoría</w:t></w:r></w:p>"#.to_string(),
        r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Negrita</w:t></w:r><w:r><w:t xml:space="preserve"> y </w:t></w:r><w:r><w:rPr><w:i/><w:u w:val="single"/></w:rPr><w:t>cursiva subrayada</w:t></w:r><w:r><w:rPr><w:b w:val="0"/></w:rPr><w:t xml:space="preserve"> normal</w:t></w:r></w:p>"#.to_string(),
        p("Señal en la vía: ñandú, pingüino, acción &amp; reacción"),
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Objeto</w:t></w:r></w:p>"#.to_string(),
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Alcance</w:t></w:r></w:p>"#.to_string(),
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Plazo</w:t></w:r></w:p>"#.to_string(),
        r#"<w:p><w:pPr><w:pStyle w:val="Vieta"/></w:pPr><w:r><w:t>Una viñeta</w:t></w:r></w:p>"#.to_string(),
        r#"<w:tbl><w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Ítem combinado</w:t></w:r></w:p></w:tc></w:tr>
           <w:tr><w:tc><w:p><w:r><w:t>Concreto 3000 psi</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>12,5 m³</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#.to_string(),
        r#"<w:p><w:r><w:drawing><a:graphic><a:graphicData><a:blip r:embed="rId5"/></a:graphicData></a:graphic></w:drawing></w:r><w:r><w:drawing><a:blip r:link="rId7"/></w:drawing></w:r></w:p>"#.to_string(),
        r#"<w:p><w:hyperlink r:id="rId6"><w:r><w:t>&lt;script&gt;alert(1)&lt;/script&gt; javascript:alert(1) &lt;img src=x onerror=alert(1)&gt;</w:t></w:r></w:hyperlink></w:p>"#.to_string(),
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>HYPERLINK "https://ejemplo.example"</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>texto del enlace</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#.to_string(),
        r#"<w:p><w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:t>caja nueva</w:t></mc:Choice><mc:Fallback><w:t>CAJA REPETIDA</w:t></mc:Fallback></mc:AlternateContent></w:r></w:p>"#.to_string(),
        r#"<w:p><w:r><w:t>antes</w:t><w:br w:type="page"/><w:t>después</w:t></w:r></w:p>"#.to_string(),
        r#"<w:p><w:del><w:r><w:delText>BORRADO</w:delText></w:r></w:del></w:p>"#.to_string(),
        r#"<w:sectPr><w:pgSz w:w="12240"/></w:sectPr>"#.to_string(),
    ]
    .concat();
    docx_con(&cuerpo)
}

fn html(d: Documento) -> (String, bool) {
    match d {
        Documento::Html { html, recortado } => (html, recortado),
        otro => panic!("se esperaba HTML: {otro:?}"),
    }
}

/// Nada del documento entra como HTML que haga algo: cada etiqueta es una de las que arma el visor, con solo los
/// atributos que pone el visor, y las imágenes solo como `data:image/…`.
fn sin_peligro(h: &str) {
    let permitidas = [
        "div", "span", "b", "i", "u", "s", "h1", "h2", "h3", "h4", "h5", "h6", "table", "tr", "td",
        "th", "br", "hr", "img", "pre",
    ];
    for etiqueta in h.split('<').skip(1).map(|t| t.split('>').next().unwrap()) {
        let etiqueta = etiqueta.trim_start_matches('/');
        let mut partes = etiqueta.split(' ');
        let nombre = partes.next().unwrap();
        assert!(permitidas.contains(&nombre), "<{etiqueta}> en {h}");
        let atributos = partes.collect::<Vec<_>>().join(" ");
        let mut resto = atributos.as_str();
        while let Some((clave, despues)) = resto.split_once("=\"") {
            let (valor, sigue) = despues.split_once('"').unwrap();
            let clave = clave.trim();
            assert!(
                ["class", "style", "colspan", "alt", "src"].contains(&clave),
                "{clave} en <{etiqueta}>"
            );
            if clave == "src" {
                assert!(valor.starts_with("data:image/"), "{valor}");
            }
            resto = sigue;
        }
        assert!(resto.trim().is_empty(), "<{etiqueta}>");
    }
    assert!(!h.contains("ejemplo.example"));
}

#[test]
fn un_word_se_ve() {
    let (h, recortado) = html(ver_bytes(&docx_prueba(), "informe.docx", false));
    assert!(!recortado);
    assert!(
        h.contains("<h1 class=\"doc-t\">Informe de interventoría</h1>"),
        "{h}"
    );
    assert!(h.contains("doc-centro") && h.contains("<b>Negrita</b>"));
    assert!(h.contains("<i><u>cursiva subrayada</u></i>") && h.contains(" normal"));
    assert!(h.contains("Señal en la vía: ñandú, pingüino, acción &amp; reacción"));
    assert!(
        h.contains(">1.</span>Objeto")
            && h.contains(">1.a)</span>Alcance")
            && h.contains(">2.</span>Plazo"),
        "{h}"
    );
    assert!(h.contains(">•</span>Una viñeta"));
    assert!(h.contains("<td colspan=\"2\">") && h.contains("12,5 m³"));
    assert_eq!(
        h.matches("<img class=\"doc-img\" alt=\"\" src=\"data:image/png;base64,")
            .count(),
        1
    );
    assert!(h.contains("&lt;script&gt;alert(1)&lt;/script&gt; javascript:alert(1)"));
    assert!(h.contains("texto del enlace") && !h.contains("HYPERLINK"));
    assert!(h.contains("caja nueva") && !h.contains("CAJA REPETIDA"));
    assert!(h.contains("antes<hr class=\"doc-salto\">después"));
    assert!(!h.contains("BORRADO"));
    sin_peligro(&h);
}

fn xlsx_con(filas_hoja1: &str, extra: &str) -> Vec<u8> {
    let libro = r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Cantidades" sheetId="1" r:id="rId1"/><sheet name="Año 2026" sheetId="2" r:id="rId2"/></sheets></workbook>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
      <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>
      <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>
      <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
    let estilos = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="14" applyNumberFormat="1"/></cellXfs></styleSheet>"#;
    let cadenas = r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="2"><si><t>Ítem</t></si><si><t>&lt;script&gt;alert(1)&lt;/script&gt;</t></si></sst>"#;
    let hoja1 = format!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{filas_hoja1}</sheetData>{extra}</worksheet>"#
    );
    let hoja2 = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Señalización</t></is></c></row></sheetData></worksheet>"#;
    let paquete = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    zip_de(&[
        ("_rels/.rels", paquete.as_bytes()),
        ("xl/workbook.xml", libro.as_bytes()),
        ("xl/_rels/workbook.xml.rels", rels.as_bytes()),
        ("xl/styles.xml", estilos.as_bytes()),
        ("xl/sharedStrings.xml", cadenas.as_bytes()),
        ("xl/worksheets/sheet1.xml", hoja1.as_bytes()),
        ("xl/worksheets/sheet2.xml", hoja2.as_bytes()),
    ])
}

fn xlsx_prueba() -> Vec<u8> {
    xlsx_con(
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="inlineStr"><is><t>Cantidad</t></is></c></row>
           <row r="2"><c r="A2" t="s"><v>1</v></c><c r="B2"><v>1234.5</v></c><c r="C2"><f>B2*2</f><v>2469</v></c><c r="D2" s="1"><v>46371</v></c><c r="E2" t="b"><v>1</v></c></row>"#,
        r#"<mergeCells count="1"><mergeCell ref="A1:B1"/></mergeCells>"#,
    )
}

#[test]
fn un_excel_se_ve() {
    let Documento::Hojas { hojas } = ver_bytes(&xlsx_prueba(), "cantidades.xlsx", false) else {
        panic!("se esperaban hojas")
    };
    assert_eq!(hojas.len(), 2);
    let h = &hojas[0];
    assert_eq!(h.nombre, "Cantidades");
    assert_eq!(h.filas[0], ["Ítem", "", "Cantidad"]);
    assert_eq!(
        h.filas[1],
        [
            "<script>alert(1)</script>",
            "1234,5",
            "2469",
            "15/12/2026",
            "VERDADERO"
        ]
    );
    assert_eq!(h.combinadas, vec![[0, 0, 1, 2]]);
    assert!(!h.recortado);
    assert_eq!(hojas[1].nombre, "Año 2026");
    assert_eq!(hojas[1].filas, vec![vec!["Señalización".to_string()]]);
}

fn pptx_prueba() -> Vec<u8> {
    let pres = r#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId3"/></p:sldIdLst></p:presentation>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
      <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="/ppt/slides/slide2.xml"/></Relationships>"#;
    const P: &str = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let d1 = format!(
        r#"<p:sld {P}><p:cSld><p:spTree>
        <p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Avance de obra — señalización</a:t></a:r></a:p></p:txBody></p:sp>
        <p:sp><p:nvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:rPr b="1"/><a:t>Frente 1:</a:t></a:r><a:r><a:t> 45 % ejecutado</a:t></a:r></a:p><a:p><a:r><a:t>&lt;script&gt;x&lt;/script&gt;</a:t></a:r></a:p></p:txBody></p:sp>
        <p:pic><p:blipFill><a:blip r:embed="rId9"/></p:blipFill></p:pic></p:spTree></p:cSld></p:sld>"#
    );
    let d2 = format!(
        r#"<p:sld {P}><p:cSld><p:spTree><p:graphicFrame><a:graphic><a:graphicData><a:tbl>
        <a:tr><a:tc><a:txBody><a:p><a:r><a:t>Actividad</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>Avance</a:t></a:r></a:p></a:txBody></a:tc></a:tr>
        </a:tbl></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:cSld></p:sld>"#
    );
    let r1 = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/></Relationships>"#;
    zip_de(&[
        ("ppt/presentation.xml", pres.as_bytes()),
        ("ppt/_rels/presentation.xml.rels", rels.as_bytes()),
        ("ppt/slides/slide1.xml", d1.as_bytes()),
        ("ppt/slides/slide2.xml", d2.as_bytes()),
        ("ppt/slides/_rels/slide1.xml.rels", r1.as_bytes()),
        ("ppt/media/image1.png", &png()),
    ])
}

#[test]
fn un_powerpoint_se_ve() {
    let Documento::Diapositivas {
        diapositivas,
        recortado,
    } = ver_bytes(&pptx_prueba(), "avance.pptx", false)
    else {
        panic!("se esperaban diapositivas")
    };
    assert!(!recortado);
    assert_eq!(diapositivas.len(), 2);
    let h = &diapositivas[0].html;
    assert!(
        h.contains("<h3 class=\"doc-t\">Avance de obra — señalización</h3>"),
        "{h}"
    );
    assert!(h.contains("<b>Frente 1:</b> 45 % ejecutado"));
    assert!(h.contains("&lt;script&gt;x&lt;/script&gt;"));
    sin_peligro(h);
    assert_eq!(diapositivas[0].imagenes.len(), 1);
    assert!(diapositivas[0].imagenes[0].starts_with("data:image/png;base64,"));
    assert!(
        diapositivas[1].html.contains(
            "<table class=\"doc-tabla\"><tr><td><div class=\"doc-p\">Actividad</div></td>"
        )
    );
}

fn zip_prueba() -> Vec<u8> {
    zip_de(&[
        ("informe.docx", &docx_prueba()),
        ("fotos/frente 1.png", &png()),
        ("notas.txt", "Pendiente: revisión del andén".as_bytes()),
        ("../fuera.txt", b"no"),
        ("otro.zip", &zip_de(&[("a.txt", b"a")])),
        ("programa.exe", b"MZ"),
    ])
}

#[test]
fn un_zip_se_lista_y_se_abre_lo_de_adentro() {
    let bytes = zip_prueba();
    let Documento::Lista {
        archivos,
        recortado,
    } = ver_bytes(&bytes, "entrega.zip", false)
    else {
        panic!("se esperaba la lista")
    };
    assert!(!recortado);
    let nombres: Vec<(&str, bool)> = archivos
        .iter()
        .map(|a| (a.nombre.as_str(), a.se_ve))
        .collect();
    assert_eq!(
        nombres,
        [
            ("informe.docx", true),
            ("fotos/frente 1.png", true),
            ("notas.txt", true),
            ("otro.zip", false),
            ("programa.exe", false)
        ]
    );
    let (h, _) = html(abrir_de_zip(&bytes, "informe.docx"));
    assert!(h.contains("Informe de interventoría"));
    let (h, _) = html(abrir_de_zip(&bytes, "notas.txt"));
    assert!(h.contains("revisión del andén"));
    let (h, _) = html(abrir_de_zip(&bytes, "fotos/frente 1.png"));
    assert!(h.contains("src=\"data:image/png;base64,"));
    for malo in [
        "../fuera.txt",
        "otro.zip",
        "no-esta.txt",
        "C:/Windows/win.ini",
    ] {
        assert!(
            matches!(abrir_de_zip(&bytes, malo), Documento::NoSePuede { .. }),
            "{malo}"
        );
    }
}

/// Un .doc de Word 97 armado a mano: el flujo WordDocument con su FIB y el texto, y la tabla de pedazos en 0Table.
fn doc_prueba(texto: &str) -> Vec<u8> {
    let bytes: Vec<u8> = texto.chars().map(|c| c as u32 as u8).collect();
    let mut wd = vec![0u8; 0x400];
    wd[0..2].copy_from_slice(&0xA5ECu16.to_le_bytes());
    wd[0x4C..0x50].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    wd[0x1A6..0x1AA].copy_from_slice(&21u32.to_le_bytes());
    wd.extend_from_slice(&bytes);
    let mut clx = vec![0x02];
    clx.extend_from_slice(&16u32.to_le_bytes());
    clx.extend_from_slice(&0u32.to_le_bytes());
    clx.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    clx.extend_from_slice(&[0, 0]);
    clx.extend_from_slice(&((0x400u32 * 2) | 0x4000_0000).to_le_bytes());
    clx.extend_from_slice(&[0, 0]);
    let mut c = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    c.create_stream("WordDocument")
        .unwrap()
        .write_all(&wd)
        .unwrap();
    c.create_stream("0Table").unwrap().write_all(&clx).unwrap();
    c.flush().unwrap();
    c.into_inner().into_inner()
}

#[test]
fn un_doc_viejo_muestra_su_texto() {
    let (h, _) = html(ver_bytes(
        &doc_prueba("Acta de vecindad\rCalle 5 \u{13} HYPERLINK x \u{14}enlace\u{15} <b>\r"),
        "acta.doc",
        false,
    ));
    assert!(
        h.contains("<div class=\"doc-p\">Acta de vecindad</div>"),
        "{h}"
    );
    assert!(h.contains("Calle 5 enlace &lt;b&gt;") && !h.contains("HYPERLINK"));
}

fn ppt_prueba() -> Vec<u8> {
    let registro = |ver_inst: u16, tipo: u16, cuerpo: &[u8]| {
        let mut r = ver_inst.to_le_bytes().to_vec();
        r.extend_from_slice(&tipo.to_le_bytes());
        r.extend_from_slice(&(cuerpo.len() as u32).to_le_bytes());
        r.extend_from_slice(cuerpo);
        r
    };
    let utf16 = |t: &str| {
        t.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<u8>>()
    };
    let mut lista = registro(0, 0x03F3, &[0; 20]);
    lista.extend(registro(0, 0x0FA0, &utf16("Comité de obra")));
    lista.extend(registro(0, 0x0FA8, b"Compromisos"));
    lista.extend(registro(0, 0x03F3, &[0; 20]));
    lista.extend(registro(0, 0x0FA0, &utf16("Segunda")));
    // La lista de las diapositivas maestras (instancia 1) no se muestra.
    let mut maestras = registro(0, 0x03F3, &[0; 20]);
    maestras.extend(registro(0, 0x0FA0, &utf16("Haga clic para modificar")));
    let mut doc = registro(0x001F, 0x0FF0, &maestras);
    doc.extend(registro(0x000F, 0x0FF0, &lista));
    let flujo = registro(0x000F, 0x03E8, &doc);
    let mut c = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    c.create_stream("PowerPoint Document")
        .unwrap()
        .write_all(&flujo)
        .unwrap();
    c.flush().unwrap();
    c.into_inner().into_inner()
}

#[test]
fn un_ppt_viejo_muestra_su_texto() {
    let Documento::Diapositivas { diapositivas, .. } =
        ver_bytes(&ppt_prueba(), "comite.ppt", false)
    else {
        panic!("se esperaban diapositivas")
    };
    assert_eq!(diapositivas.len(), 2);
    assert!(
        diapositivas[0]
            .html
            .contains("<h3 class=\"doc-t\">Comité de obra</h3>")
    );
    assert!(diapositivas[0].html.contains("Compromisos"));
    assert!(diapositivas[1].html.contains("Segunda"));
    assert!(!diapositivas.iter().any(|d| d.html.contains("Haga clic")));
}

#[test]
fn rtf_y_correo_se_leen_escapados() {
    let rtf_ = br"{\rtf1\ansi{\fonttbl{\f0 Arial;}}{\*\generator Prueba;}Interventor\'eda: se\'f1al \u241?and\'fa\par <script>alert(1)</script>\tab javascript:x}";
    let (h, _) = html(ver_bytes(rtf_, "carta.rtf", false));
    assert!(h.contains("Interventoría: señal ñandú"), "{h}");
    assert!(h.contains("&lt;script&gt;alert(1)&lt;/script&gt;&emsp;javascript:x"));
    assert!(!h.contains("Arial") && !h.contains("Prueba"));
    sin_peligro(&h);

    let eml = "From: Residente <residente@obra.example>\r\nTo: interventoria@obra.example\r\nSubject: Acta <b>n.º 4</b>\r\nDate: Tue, 15 Dec 2026 15:00:00 +0000\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>Buenos días<script>alert(1)</script></p><a href=\"javascript:alert(1)\">clic</a>";
    let (h, _) = html(ver_bytes(eml.as_bytes(), "acta.eml", false));
    assert!(
        h.contains("Residente &lt;residente@obra.example&gt;"),
        "{h}"
    );
    assert!(h.contains("Acta &lt;b&gt;n.º 4&lt;/b&gt;") && h.contains("15/12/2026 10:00"));
    assert!(h.contains("Buenos días"));
    let bajo = h.to_lowercase();
    assert!(!bajo.contains("<script") && !bajo.contains("href") && !bajo.contains("<a "));
}

#[test]
fn un_archivo_danado_no_rompe_nada() {
    let basura: Vec<u8> = (0..5000u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
        .collect();
    let docx = docx_prueba();
    let cortado = &docx[..docx.len() / 2];
    for nombre in [
        "a.docx", "a.doc", "a.xlsx", "a.xls", "a.ods", "a.pptx", "a.ppt", "a.zip", "a.rtf",
        "a.heic", "a.eml",
    ] {
        for bytes in [&basura[..], &[][..], cortado, b"PK\x03\x04"] {
            // Que no se caiga; lo que muestre da igual (un aviso o lo que se pudo leer).
            let _ = ver_bytes(bytes, nombre, false);
        }
    }
    assert!(matches!(
        ver_bytes(&basura, "a.docx", false),
        Documento::NoSePuede { .. }
    ));
    assert!(matches!(
        ver_bytes(&basura, "a.heic", false),
        Documento::NoSePuede { .. }
    ));
    // Un document.xml que se corta a la mitad: se ve lo que alcanzó, con el aviso.
    let roto = docx_con(&format!("{}<w:p><w:r><w:t>sin cerrar", p("Primero")));
    let (h, _) = html(ver_bytes(&roto, "roto.docx", false));
    assert!(h.contains("Primero") && h.contains("doc-aviso"), "{h}");
    // Un .exe no se abre aquí.
    assert!(matches!(
        ver_bytes(b"MZ", "programa.exe", false),
        Documento::NoSePuede { .. }
    ));
}

#[tokio::test]
async fn si_se_cae_por_dentro_la_app_sigue() {
    let doc = en_hilo(|| panic!("archivo armado para tumbar el visor")).await;
    assert!(matches!(doc, Documento::NoSePuede { .. }));
}

#[test]
fn lo_enorme_se_corta_con_aviso() {
    // Un Word con mucho texto: se muestra el principio y avisa que sigue.
    let mucho: String = (0..120_000)
        .map(|i| p(&format!("Párrafo de relleno número {i}")))
        .collect();
    let (h, recortado) = html(ver_bytes(&docx_con(&mucho), "largo.docx", false));
    assert!(recortado && h.len() < MAX_HTML + 64 * 1024 && h.contains("número 0<"));

    // Un zip-bomba: unos KB que descomprimidos pasan del tope. No se lee.
    let bomba = docx_con(&" ".repeat(MAX_PARTE as usize + 10));
    assert!(bomba.len() < 1024 * 1024);
    match ver_bytes(&bomba, "bomba.docx", false) {
        Documento::NoSePuede { razon } => assert!(razon.contains("muy grande"), "{razon}"),
        otro => panic!("{otro:?}"),
    }
    let bomba = xlsx_con(&" ".repeat(MAX_PARTE as usize + 10), "");
    assert!(matches!(
        ver_bytes(&bomba, "bomba.xlsx", false),
        Documento::NoSePuede { .. }
    ));

    // Un Excel con 5.000 filas y 100 columnas en la última: se ven 2.000 y 60, con aviso.
    let filas: String = (1..=5000)
        .map(|f| {
            format!(r#"<row r="{f}"><c r="A{f}"><v>{f}</v></c><c r="CV{f}"><v>1</v></c></row>"#)
        })
        .collect();
    let Documento::Hojas { hojas } = ver_bytes(&xlsx_con(&filas, ""), "grande.xlsx", false) else {
        panic!()
    };
    assert!(hojas[0].recortado);
    assert_eq!(hojas[0].filas.len(), 2000);
    assert!(hojas[0].filas.iter().all(|f| f.len() == 1));
    // Una celda en A1 y otra en la última celda posible de Excel: no arma una tabla gigante.
    let lejos = r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="1048576"><c r="XFD1048576"><v>2</v></c></row>"#;
    let Documento::Hojas { hojas } = ver_bytes(&xlsx_con(lejos, ""), "lejos.xlsx", false) else {
        panic!()
    };
    assert_eq!(hojas[0].filas, vec![vec!["1".to_string()]]);
    assert!(hojas[0].recortado);
}

// ---------------------------------------------------------------- con la carpeta de datos

async fn datos(tmp: &tempfile::TempDir) -> Datos {
    let carpeta = nucleo::carpeta::Carpeta::en(tmp.path()).unwrap();
    let config = nucleo::config::Config::de_fabrica();
    let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
    Datos {
        carpeta,
        config,
        pool,
    }
}

#[tokio::test]
async fn solo_se_abren_adjuntos_y_archivos_de_whatsapp() {
    let tmp = tempfile::tempdir().unwrap();
    let d = datos(&tmp).await;
    let raiz = d.carpeta.raiz().to_path_buf();
    std::fs::create_dir_all(raiz.join("adjuntos/2026")).unwrap();
    std::fs::create_dir_all(raiz.join("whatsapp/medios")).unwrap();
    std::fs::write(raiz.join("adjuntos/2026/informe.docx"), docx_prueba()).unwrap();
    std::fs::write(
        raiz.join("whatsapp/medios/ab12cd34_avance.pptx"),
        pptx_prueba(),
    )
    .unwrap();
    std::fs::write(raiz.join("entrega.zip"), zip_prueba()).unwrap();
    std::fs::write(
        tmp.path().join("..").join("fuera-visor.docx"),
        docx_prueba(),
    )
    .ok();

    let (h, _) = html(
        ver_documento(&d, "adjuntos/2026/informe.docx")
            .await
            .unwrap(),
    );
    assert!(h.contains("Informe de interventoría"));
    assert!(matches!(
        ver_documento(&d, "whatsapp\\medios\\ab12cd34_avance.pptx")
            .await
            .unwrap(),
        Documento::Diapositivas { .. }
    ));
    for malo in [
        "../fuera-visor.docx",
        "adjuntos/../../fuera-visor.docx",
        "entrega.zip",
        "config.toml",
        "adjuntos",
        "adjuntos/no-existe.docx",
        "C:/Windows/win.ini",
    ] {
        assert!(ver_documento(&d, malo).await.is_err(), "{malo}");
        assert!(
            ver_en_zip(&d, malo, "informe.docx").await.is_err(),
            "{malo}"
        );
    }
    let _ = std::fs::remove_file(tmp.path().join("..").join("fuera-visor.docx"));

    // Un .zip guardado: la lista y un archivo de adentro, sin sacarlo a disco.
    std::fs::rename(raiz.join("entrega.zip"), raiz.join("adjuntos/entrega.zip")).unwrap();
    assert!(matches!(
        ver_documento(&d, "adjuntos/entrega.zip").await.unwrap(),
        Documento::Lista { .. }
    ));
    let (h, _) = html(
        ver_en_zip(&d, "adjuntos/entrega.zip", "notas.txt")
            .await
            .unwrap(),
    );
    assert!(h.contains("revisión del andén"));
    assert!(!raiz.join("adjuntos/notas.txt").exists());

    // Más de 60 MB: no se lee.
    let grande = std::fs::File::create(raiz.join("adjuntos/enorme.docx")).unwrap();
    grande.set_len(MAX_ARCHIVO + 1).unwrap();
    drop(grande);
    match ver_documento(&d, "adjuntos/enorme.docx").await.unwrap() {
        Documento::NoSePuede { razon } => assert!(razon.contains("muy grande"), "{razon}"),
        otro => panic!("{otro:?}"),
    }
}

/// Para probar la pantalla a mano: deja los archivos de prueba en la carpeta `MUESTRAS_DOCUMENTOS`.
/// `cargo test -p escritorio muestras -- --ignored` con la variable puesta en una carpeta temporal.
#[test]
#[ignore]
fn muestras() {
    let carpeta = std::path::PathBuf::from(
        std::env::var("MUESTRAS_DOCUMENTOS").expect("falta MUESTRAS_DOCUMENTOS"),
    );
    std::fs::create_dir_all(&carpeta).unwrap();
    for (nombre, bytes) in [
        ("informe.docx", docx_prueba()),
        ("cantidades.xlsx", xlsx_prueba()),
        ("avance.pptx", pptx_prueba()),
        ("entrega.zip", zip_prueba()),
        (
            "acta.doc",
            doc_prueba("Acta de vecindad\rCalle 5 n.º 10-20\r"),
        ),
        ("comite.ppt", ppt_prueba()),
    ] {
        std::fs::write(carpeta.join(nombre), bytes).unwrap();
    }
}

/// Un archivo disfrazado (un «.docx», «.pdf» o «.png» que por dentro es una página web con código): no se abre, y
/// lo que manda es el contenido, no el nombre.
#[test]
fn la_extension_no_manda_el_contenido_si() {
    let pagina = b"<html><body><script>alert(1)</script><img src=x onerror=alert(1)></body></html>";
    for nombre in [
        "a.docx", "a.doc", "a.xlsx", "a.xls", "a.pptx", "a.ppt", "a.rtf", "a.zip", "a.heic",
        "a.png", "a.jpg",
    ] {
        match ver_bytes(pagina, nombre, false) {
            Documento::NoSePuede { razon } => {
                assert!(razon.contains("otra cosa"), "{nombre}: {razon}")
            }
            otro => panic!("{nombre}: {otro:?}"),
        }
    }
    // Un .txt o .eml con HTML se ve como letras.
    let (h, _) = html(ver_bytes(pagina, "a.txt", true));
    assert!(h.contains("&lt;script&gt;") && !h.contains("<script"));

    // Un Word guardado como .doc (o al revés) se ve igual: manda lo que es.
    let (h, _) = html(ver_bytes(&docx_prueba(), "renombrado.doc", false));
    assert!(h.contains("Informe de interventoría"));
    // Una foto con otra extensión sale con su tipo real.
    let (h, _) = html(ver_bytes(&png(), "foto.jpg", true));
    assert!(h.contains("src=\"data:image/png;base64,"));

    // Dentro de un Word, una «imagen» que es SVG (o HTML) con nombre de PNG no se muestra.
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"/>"#;
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let docx = docx_prueba();
    let mut original = zip::ZipArchive::new(Cursor::new(&docx[..])).unwrap();
    for i in 0..original.len() {
        let mut e = original.by_index(i).unwrap();
        let nombre = e.name().unwrap().to_string();
        let mut datos = Vec::new();
        e.read_to_end(&mut datos).unwrap();
        if nombre.ends_with(".png") {
            datos = svg.to_vec();
        }
        z.start_file(nombre, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(&datos).unwrap();
    }
    let falsa = z.finish().unwrap().into_inner();
    let (h, _) = html(ver_bytes(&falsa, "informe.docx", false));
    assert!(!h.contains("<img") && h.contains("[imagen]") && !h.contains("onload"));
    sin_peligro(&h);
}
