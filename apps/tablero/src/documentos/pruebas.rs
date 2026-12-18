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
    docx_completo(cuerpo, NUMERACION, &png(), &[])
}

const NUMERACION: &str = r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
          <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%1.%2)"/></w:lvl></w:abstractNum>
        <w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:lvlText w:val="o"/></w:lvl></w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>"#;

/// Un .docx con su cuerpo, su numeración, la imagen de `rId5` y otras partes (`rId8` es un diagrama).
fn docx_completo(
    cuerpo: &str,
    numeracion: &str,
    imagen: &[u8],
    extra: &[(&str, &[u8])],
) -> Vec<u8> {
    let documento = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document {W}><w:body>{cuerpo}</w:body></w:document>"#
    );
    let estilos = format!(
        r#"<w:styles {W}><w:style w:type="paragraph" w:styleId="Ttulo1"><w:name w:val="heading 1"/></w:style>
        <w:style w:type="paragraph" w:styleId="Vieta"><w:name w:val="List Bullet"/><w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr></w:style></w:styles>"#
    );
    let numeracion = format!(r#"<w:numbering {W}>{numeracion}</w:numbering>"#);
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        <Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>
        <Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="javascript:alert(1)" TargetMode="External"/>
        <Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="https://ejemplo.example/espia.png" TargetMode="External"/>
        <Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="diagrams/data1.xml"/>
        </Relationships>"#;
    let mut partes: Vec<(&str, &[u8])> = vec![
        ("word/document.xml", documento.as_bytes()),
        ("word/styles.xml", estilos.as_bytes()),
        ("word/numbering.xml", numeracion.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/image1.png", imagen),
    ];
    partes.extend_from_slice(extra);
    zip_de(&partes)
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
    let Documento::Hojas { hojas, .. } = ver_bytes(&xlsx_prueba(), "cantidades.xlsx", false) else {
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

/// Un .pptx de una diapositiva con `cuerpo` dentro de `p:spTree`, las relaciones `rels` de la diapositiva y otras
/// partes.
fn pptx_con(cuerpo: &str, rels: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let pres = r#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst></p:presentation>"#;
    let rels_pres = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/></Relationships>"#;
    let d = format!(
        r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><p:cSld><p:spTree>{cuerpo}</p:spTree></p:cSld></p:sld>"#
    );
    let r = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
    );
    let mut partes: Vec<(&str, &[u8])> = vec![
        ("ppt/presentation.xml", pres.as_bytes()),
        ("ppt/_rels/presentation.xml.rels", rels_pres.as_bytes()),
        ("ppt/slides/slide1.xml", d.as_bytes()),
        ("ppt/slides/_rels/slide1.xml.rels", r.as_bytes()),
    ];
    partes.extend_from_slice(extra);
    zip_de(&partes)
}

fn diapositivas_de(bytes: &[u8]) -> (Vec<Diapositiva>, bool) {
    match ver_bytes(bytes, "a.pptx", false) {
        Documento::Diapositivas {
            diapositivas,
            recortado,
        } => (diapositivas, recortado),
        otro => panic!("se esperaban diapositivas: {otro:?}"),
    }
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

/// Versión 0.3.9 (n.º 180): un PDF de adentro de un .zip se saca a la carpeta que se le da (en la app,
/// `datos\temporal\visor-zip`) para verlo; lo sacado antes se borra; con topes contra un .zip armado para llenar el
/// disco y nombres que se salen del .zip.
#[test]
fn un_pdf_de_un_zip_se_saca_a_la_carpeta_temporal_con_topes() {
    let tmp = ::pruebas::carpeta();
    let carpeta = tmp.path().join("temporal").join("visor-zip");
    let zip_ruta = tmp.path().join("entrega.zip");
    let pdf = b"%PDF-1.4 acta de prueba";
    std::fs::write(
        &zip_ruta,
        zip_de(&[
            ("actas/Acta 7.pdf", pdf),
            ("video.mp4", b"video de mentira"),
            ("../fuera.pdf", b"%PDF-no"),
            ("notas.txt", b"se ve sin sacar"),
        ]),
    )
    .unwrap();
    // En la lista: el PDF y el video se sacan; el texto se ve desde la memoria; lo de afuera no sale.
    let Documento::Lista { archivos, .. } =
        ver_bytes(&std::fs::read(&zip_ruta).unwrap(), "entrega.zip", false)
    else {
        panic!("se esperaba la lista")
    };
    let lista: Vec<(&str, bool, bool)> = archivos
        .iter()
        .map(|a| (a.nombre.as_str(), a.se_ve, a.sacar))
        .collect();
    assert_eq!(
        lista,
        [
            ("actas/Acta 7.pdf", false, true),
            ("video.mp4", false, true),
            ("notas.txt", true, false)
        ]
    );

    let primero = sacar_de_zip(&zip_ruta, "actas/Acta 7.pdf", &carpeta).unwrap();
    assert!(primero.starts_with(&carpeta));
    assert_eq!(primero.file_name().unwrap(), "Acta 7.pdf");
    assert_eq!(std::fs::read(&primero).unwrap(), pdf);
    // Sacar otro borra lo de antes: no se acumula.
    let segundo = sacar_de_zip(&zip_ruta, "video.mp4", &carpeta).unwrap();
    assert!(segundo.is_file() && !primero.exists());
    assert_eq!(std::fs::read_dir(&carpeta).unwrap().count(), 1);

    for malo in [
        "../fuera.pdf",
        "no-esta.pdf",
        "notas.txt",
        "C:/Windows/acta.pdf",
        "/actas/Acta 7.pdf",
    ] {
        assert!(sacar_de_zip(&zip_ruta, malo, &carpeta).is_err(), "{malo}");
    }
    assert!(!tmp.path().join("fuera.pdf").exists());

    let topes = |archivo, entradas, total| Topes {
        archivo,
        entradas,
        total,
    };
    let carpeta2 = tmp.path().join("otra");
    // Un archivo más grande que el tope.
    let e = sacar_con(
        &zip_ruta,
        "actas/Acta 7.pdf",
        &carpeta2,
        topes(10, 100, 1000),
    )
    .unwrap_err();
    assert!(e.contains("muy grande"), "{e}");
    // Demasiados archivos adentro, o demasiado en total.
    let e = sacar_con(
        &zip_ruta,
        "actas/Acta 7.pdf",
        &carpeta2,
        topes(1000, 3, 1000),
    )
    .unwrap_err();
    assert!(e.contains("demasiados"), "{e}");
    let e = sacar_con(
        &zip_ruta,
        "actas/Acta 7.pdf",
        &carpeta2,
        topes(1000, 100, 40),
    )
    .unwrap_err();
    assert!(e.contains("demasiado grande"), "{e}");
    assert!(!carpeta2.exists(), "con un tope no se escribe nada");
    // Un .zip dañado.
    std::fs::write(tmp.path().join("roto.zip"), b"PK no es un zip").unwrap();
    assert!(sacar_de_zip(&tmp.path().join("roto.zip"), "a.pdf", &carpeta).is_err());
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
    // Avisa que de un .ppt viejo solo sale parte del texto.
    assert!(diapositivas[0].html.contains("Presentación antigua"));
    assert!(!diapositivas[1].html.contains("Presentación antigua"));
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
    // Varias seguidas: cada una suelta su cupo aunque se caiga (si no, después de dos ya no se abriría nada).
    for _ in 0..5 {
        let doc = en_hilo(|| panic!("archivo armado para tumbar el visor")).await;
        assert!(matches!(doc, Documento::NoSePuede { .. }));
    }
    match en_hilo(|| no_se_puede("bien")).await {
        Documento::NoSePuede { razon } => assert_eq!(razon, "bien"),
        otro => panic!("{otro:?}"),
    }
}

#[test]
fn pasado_el_tiempo_el_hilo_deja_de_trabajar_solo() {
    let mucho: String = (0..50_000).map(|i| p(&format!("Párrafo {i}"))).collect();
    let docx = docx_con(&mucho);
    {
        let _plazo = Plazo::poner(Duration::ZERO);
        assert!(vencido());
        let (h, _) = html(ver_bytes(&docx, "largo.docx", false));
        assert!(h.contains("Párrafo 0<") && !h.contains("Párrafo 49999"));
    }
    assert!(!vencido());
    let (h, _) = html(ver_bytes(&docx, "largo.docx", false));
    assert!(h.contains("Párrafo 49999"));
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

    // Un Excel con 5.000 filas y 100 columnas en la última: se ven 2.000 y 60, con aviso.
    let filas: String = (1..=5000)
        .map(|f| {
            format!(r#"<row r="{f}"><c r="A{f}"><v>{f}</v></c><c r="CV{f}"><v>1</v></c></row>"#)
        })
        .collect();
    let Documento::Hojas { hojas, .. } = ver_bytes(&xlsx_con(&filas, ""), "grande.xlsx", false)
    else {
        panic!()
    };
    assert!(hojas[0].recortado);
    assert_eq!(hojas[0].filas.len(), 2000);
    assert!(hojas[0].filas.iter().all(|f| f.len() == 1));
    // Una celda en A1 y otra en la última celda posible de Excel: no arma una tabla gigante.
    let lejos = r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="1048576"><c r="XFD1048576"><v>2</v></c></row>"#;
    let Documento::Hojas { hojas, .. } = ver_bytes(&xlsx_con(lejos, ""), "lejos.xlsx", false)
    else {
        panic!()
    };
    assert_eq!(hojas[0].filas, vec![vec!["1".to_string()]]);
    assert!(hojas[0].recortado);
}

/// Para probar la pantalla a mano: deja los archivos de prueba en la carpeta `MUESTRAS_DOCUMENTOS`.
/// `cargo test -p tablero muestras -- --ignored` con la variable puesta en una carpeta temporal.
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

/// Tablas metidas unas dentro de otras sin fin (un archivo armado para trabar): termina enseguida, con aviso.
#[test]
fn tablas_dentro_de_tablas_no_traban() {
    let abiertas = "<w:tbl>".repeat(100_000);
    let (h, recortado) = html(ver_bytes(&docx_con(&abiertas), "a.docx", false));
    assert!(recortado && h.len() < 10_000);
    let cerradas = format!(
        "{}{}{}",
        "<w:tbl><w:tr><w:tc>".repeat(10_000),
        p("adentro"),
        "</w:tc></w:tr></w:tbl>".repeat(10_000)
    );
    let (h, recortado) = html(ver_bytes(&docx_con(&cerradas), "a.docx", false));
    assert!(recortado && h.len() < 10_000);

    let (d, _) = diapositivas_de(&pptx_con(&"<a:tbl>".repeat(100_000), "", &[]));
    assert!(d[0].html.contains("Esta diapositiva sigue") && d[0].html.len() < 10_000);
}

/// Un informe con muchas fotos: las fotos cuentan solo contra su tope, no contra el del texto.
#[test]
fn un_word_con_fotos_se_ve_entero() {
    let mut jpg = vec![0xFF, 0xD8, 0xFF];
    jpg.resize(400 * 1024, 0);
    let foto = r#"<w:p><w:r><w:drawing><a:blip r:embed="rId5"/></w:drawing></w:r></w:p>"#;
    let cuerpo = |n: usize| {
        let mut c: String = (0..n)
            .map(|i| format!("{foto}{}", p(&format!("Foto {i}"))))
            .collect();
        c.push_str(&p("Fin del informe"));
        c
    };
    let (h, recortado) = html(ver_bytes(
        &docx_completo(&cuerpo(10), NUMERACION, &jpg, &[]),
        "fotos.docx",
        false,
    ));
    assert!(!recortado && h.contains("Fin del informe"));
    assert_eq!(h.matches("src=\"data:image/jpeg;base64,").count(), 10);
    // Pasado el tope de fotos: el texto sigue entero, las que no caben quedan marcadas y se avisa.
    let (h, recortado) = html(ver_bytes(
        &docx_completo(&cuerpo(70), NUMERACION, &jpg, &[]),
        "fotos.docx",
        false,
    ));
    assert!(recortado && h.contains("Fin del informe") && h.contains("[imagen]"));
    assert!(h.matches("src=\"data:image/jpeg;base64,").count() < 70);
}

#[test]
fn word_con_control_de_cambios_casillas_y_celdas_unidas() {
    let cuerpo = [
        // El estilo de antes del cambio no cuenta.
        r#"<w:p><w:pPr><w:pPrChange w:id="1" w:author="Residente"><w:pPr><w:pStyle w:val="Ttulo1"/></w:pPr></w:pPrChange></w:pPr><w:r><w:t>Ya no es título</w:t></w:r></w:p>"#.to_string(),
        r#"<w:p><w:r><w:rPr><w:rPrChange w:id="2" w:author="Residente"><w:rPr><w:i/></w:rPr></w:rPrChange></w:rPr><w:t>sin cursiva</w:t></w:r></w:p>"#.to_string(),
        // Casillas de una lista de chequeo: con símbolos y de formulario.
        r#"<w:p><w:r><w:t xml:space="preserve">Cumple </w:t></w:r><w:r><w:sym w:font="Wingdings" w:char="F0FE"/></w:r><w:r><w:t xml:space="preserve"> No cumple </w:t></w:r><w:r><w:sym w:font="Wingdings" w:char="F0A8"/></w:r><w:r><w:sym w:font="Symbol" w:char="F0B0"/></w:r></w:p>"#.to_string(),
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:checkBox><w:sizeAuto/><w:default w:val="0"/><w:checked/></w:checkBox></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMCHECKBOX </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t xml:space="preserve"> Marcada</w:t></w:r></w:p>"#.to_string(),
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:checkBox><w:default w:val="0"/></w:checkBox></w:ffData></w:fldChar></w:r><w:r><w:t xml:space="preserve"> Sin marcar</w:t></w:r></w:p>"#.to_string(),
        // Una celda unida hacia abajo.
        r#"<w:tbl><w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>CAPÍTULO 1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Descapote</w:t></w:r></w:p></w:tc></w:tr>
           <w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>Excavación</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#.to_string(),
    ]
    .concat();
    let (h, _) = html(ver_bytes(&docx_con(&cuerpo), "chequeo.docx", false));
    assert!(
        h.contains("<div class=\"doc-p\">Ya no es título</div>") && !h.contains("<h1"),
        "{h}"
    );
    assert!(h.contains("sin cursiva") && !h.contains("<i>"));
    assert!(h.contains("Cumple ☒ No cumple ☐</div>"), "{h}");
    assert!(h.contains("☒ Marcada") && h.contains("☐ Sin marcar"), "{h}");
    assert!(h.contains("<td class=\"doc-sigue\"></td>"));
    sin_peligro(&h);
}

#[test]
fn numeracion_que_sigue_y_que_empieza_en_otro_numero() {
    let numeracion = r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl></w:abstractNum>
        <w:abstractNum w:abstractNumId="4"><w:numStyleLink w:val="ListaEmpresa"/></w:abstractNum>
        <w:abstractNum w:abstractNumId="5"><w:styleLink w:val="ListaEmpresa"/><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperLetter"/><w:lvlText w:val="%1)"/></w:lvl></w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
        <w:num w:numId="3"><w:abstractNumId w:val="0"/></w:num>
        <w:num w:numId="7"><w:abstractNumId w:val="0"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="5"/></w:lvlOverride></w:num>
        <w:num w:numId="9"><w:abstractNumId w:val="4"/></w:num>"#;
    let item = |id: u32, t: &str| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="{id}"/></w:numPr></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#
        )
    };
    let cuerpo = [
        item(1, "Uno"),
        item(3, "Pegado"),
        item(7, "Cinco"),
        item(7, "Seis"),
        item(9, "Con estilo"),
    ]
    .concat();
    let (h, _) = html(ver_bytes(
        &docx_completo(&cuerpo, numeracion, &png(), &[]),
        "listas.docx",
        false,
    ));
    for (n, t) in [
        ("1.", "Uno"),
        ("2.", "Pegado"),
        ("5.", "Cinco"),
        ("6.", "Seis"),
        ("A)", "Con estilo"),
    ] {
        assert!(h.contains(&format!(">{n}</span>{t}")), "{n} {t}: {h}");
    }
}

#[test]
fn el_texto_de_los_diagramas_se_ve() {
    let datos = r#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst>
        <dgm:pt modelId="1"><dgm:t><a:bodyPr/><a:p><a:r><a:t>Director de obra</a:t></a:r></a:p></dgm:t></dgm:pt>
        <dgm:pt modelId="2"><dgm:t><a:p><a:r><a:t>&lt;script&gt;</a:t></a:r></a:p></dgm:t></dgm:pt>
        <dgm:pt modelId="3" type="parTrans"><dgm:t><a:p/></dgm:t></dgm:pt></dgm:ptLst></dgm:dataModel>"#;
    let dgm = r#"xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram""#;
    let cuerpo = format!(
        r#"<w:p><w:r><w:drawing><a:graphic><a:graphicData><dgm:relIds {dgm} r:dm="rId8"/></a:graphicData></a:graphic></w:drawing></w:r></w:p>
           <w:p><w:r><w:drawing><dgm:relIds {dgm} r:dm="rId99"/></w:drawing></w:r></w:p>"#
    );
    let (h, _) = html(ver_bytes(
        &docx_completo(
            &cuerpo,
            NUMERACION,
            &png(),
            &[("word/diagrams/data1.xml", datos.as_bytes())],
        ),
        "organigrama.docx",
        false,
    ));
    assert!(
        h.contains("<div class=\"doc-diagrama\"><div class=\"doc-p\">Director de obra</div><div class=\"doc-p\">&lt;script&gt;</div></div>"),
        "{h}"
    );
    assert!(h.contains("Diagrama: ábralo con Windows"));
    sin_peligro(&h);

    // En PowerPoint, igual; y una foto que no se puede mostrar (EMF) queda marcada.
    let rels = r#"<Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData" Target="../diagrams/data1.xml"/>
        <Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/plano.emf"/>"#;
    let cuerpo = r#"<p:graphicFrame><a:graphic><a:graphicData><dgm:relIds r:dm="rId8"/></a:graphicData></a:graphic></p:graphicFrame>
        <p:pic><p:blipFill><a:blip r:embed="rId9"/></p:blipFill></p:pic>"#;
    let (d, _) = diapositivas_de(&pptx_con(
        cuerpo,
        rels,
        &[
            ("ppt/diagrams/data1.xml", datos.as_bytes()),
            ("ppt/media/plano.emf", b"\x01\x00\x00\x00"),
        ],
    ));
    assert!(d[0].html.contains("Director de obra") && d[0].html.contains("[imagen]"));
    assert!(d[0].imagenes.is_empty());
    sin_peligro(&d[0].html);
}

#[test]
fn doc_viejo_con_campos_sin_fin_y_tablas() {
    // Un millón de campos abiertos y cerrados a medias, y luego mucho texto: termina enseguida.
    let raro = format!(
        "{}{}",
        "\u{13}\u{14}".repeat(1_000_000),
        "a".repeat(1_000_000)
    );
    assert_eq!(word::limpiar_doc(&raro).len(), 1_000_000);
    // Cada fila de una tabla en su renglón.
    assert_eq!(
        word::limpiar_doc("Ítem\u{07}Cant\u{07}\u{07}1\u{07}5\u{07}\u{07}"),
        "Ítem\tCant\t\n1\t5\t\n"
    );
}

#[test]
fn rtf_con_llaves_sin_fin_y_texto_unicode() {
    let rtf_ = format!("{{\\rtf1 {}hola", "{".repeat(2_000_000));
    let (h, _) = html(ver_bytes(rtf_.as_bytes(), "a.rtf", false));
    assert!(h.contains("hola"));

    // Un .txt en «Texto Unicode» (UTF-16 con su marca) dentro de un .zip.
    let mut utf16 = vec![0xFF, 0xFE];
    utf16.extend("Señal – 5 €".encode_utf16().flat_map(u16::to_le_bytes));
    let (h, _) = html(ver_bytes(&utf16, "notas.txt", true));
    assert!(h.contains("Señal – 5 €") && !h.contains('ÿ'), "{h}");
}

/// Un .xlsx de varias hojas: (nombre, si está oculta, filas de `sheetData`).
fn libro_xlsx(hojas: &[(&str, bool, String)], estilos: &str, cadenas: &str) -> Vec<u8> {
    const T: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let (mut lista, mut rels) = (String::new(), String::new());
    let mut xml_hojas = Vec::new();
    for (i, (nombre, oculta, filas)) in hojas.iter().enumerate() {
        let n = i + 1;
        let estado = if *oculta { r#" state="hidden""# } else { "" };
        lista.push_str(&format!(
            r#"<sheet name="{nombre}" sheetId="{n}"{estado} r:id="rId{n}"/>"#
        ));
        rels.push_str(&format!(
            r#"<Relationship Id="rId{n}" Type="{T}/worksheet" Target="worksheets/sheet{n}.xml"/>"#
        ));
        xml_hojas.push((
            format!("xl/worksheets/sheet{n}.xml"),
            format!(r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{filas}</sheetData></worksheet>"#),
        ));
    }
    let libro = format!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{T}"><sheets>{lista}</sheets></workbook>"#
    );
    let rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}<Relationship Id="rId1000" Type="{T}/styles" Target="styles.xml"/><Relationship Id="rId1001" Type="{T}/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#
    );
    let estilos = format!(
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{estilos}</styleSheet>"#
    );
    let cadenas = format!(
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{cadenas}</sst>"#
    );
    let paquete = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{T}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
    );
    let mut partes: Vec<(&str, &[u8])> = vec![
        ("_rels/.rels", paquete.as_bytes()),
        ("xl/workbook.xml", libro.as_bytes()),
        ("xl/_rels/workbook.xml.rels", rels.as_bytes()),
        ("xl/styles.xml", estilos.as_bytes()),
        ("xl/sharedStrings.xml", cadenas.as_bytes()),
    ];
    partes.extend(xml_hojas.iter().map(|(n, x)| (n.as_str(), x.as_bytes())));
    zip_de(&partes)
}

fn hojas_de(bytes: &[u8], nombre: &str) -> (Vec<Hoja>, bool) {
    match ver_bytes(bytes, nombre, false) {
        Documento::Hojas { hojas, recortado } => (hojas, recortado),
        otro => panic!("se esperaban hojas: {otro:?}"),
    }
}

#[test]
fn excel_con_formatos_horas_y_hojas_ocultas() {
    let estilos = r#"<numFmts count="1"><numFmt numFmtId="164" formatCode="&quot;$&quot;\ #,##0"/></numFmts>
        <cellXfs count="4"><xf numFmtId="0"/><xf numFmtId="10" applyNumberFormat="1"/><xf numFmtId="164" applyNumberFormat="1"/><xf numFmtId="20" applyNumberFormat="1"/></cellXfs>"#;
    let filas = r#"<row r="1"><c r="A1" s="1"><v>0.8534</v></c><c r="B1" s="2"><v>1234567890.5</v></c><c r="C1" s="3"><v>0.2916666666666667</v></c><c r="D1"><v>0.5</v></c></row>"#;
    let (hojas, recortado) = hojas_de(
        &libro_xlsx(
            &[
                ("Listas", true, String::new()),
                ("Presupuesto", false, filas.to_string()),
            ],
            estilos,
            "",
        ),
        "acta.xlsx",
    );
    assert!(!recortado);
    // La visible primero, como en Excel; la oculta al final y marcada.
    assert_eq!(hojas[0].nombre, "Presupuesto");
    assert_eq!(hojas[1].nombre, "Listas (oculta)");
    assert_eq!(
        hojas[0].filas[0],
        ["85,34%", "$ 1.234.567.891", "07:00", "0,5"]
    );

    // Más de 60 hojas: se avisa que el libro sigue.
    let nombres: Vec<String> = (0..61).map(|i| format!("H{i}")).collect();
    let muchas: Vec<(&str, bool, String)> = nombres
        .iter()
        .map(|n| {
            (
                n.as_str(),
                false,
                r#"<row r="1"><c r="A1"><v>1</v></c></row>"#.to_string(),
            )
        })
        .collect();
    let (hojas, recortado) = hojas_de(&libro_xlsx(&muchas, "", ""), "apu.xlsx");
    assert!(recortado && hojas.len() == 60);
}

#[test]
fn una_hoja_grande_pero_normal_se_abre() {
    // La hoja descomprimida pasa de 40 MB: se ve el principio.
    let filas = format!(
        r#"<row r="1"><c r="A1"><v>7</v></c></row>{}"#,
        " ".repeat(MAX_PARTE as usize + 10)
    );
    let (hojas, _) = hojas_de(
        &libro_xlsx(&[("Cantidades", false, filas)], "", ""),
        "grande.xlsx",
    );
    assert_eq!(hojas[0].filas, vec![vec!["7".to_string()]]);
    // Pero unas cadenas compartidas así no se leen (se leen enteras).
    let bomba = libro_xlsx(
        &[("Cantidades", false, String::new())],
        "",
        &" ".repeat(MAX_PARTE as usize + 10),
    );
    assert!(matches!(
        ver_bytes(&bomba, "bomba.xlsx", false),
        Documento::NoSePuede { .. }
    ));
}

/// Una hoja de LibreOffice (.ods) con el primer dato en C3, una fecha y una hora.
#[test]
fn una_hoja_de_libreoffice_se_ve_en_su_sitio() {
    let contenido = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet><table:table table:name="Bitácora">
        <table:table-row table:number-rows-repeated="2"><table:table-cell table:number-columns-repeated="3"/></table:table-row>
        <table:table-row><table:table-cell table:number-columns-repeated="2"/><table:table-cell office:value-type="string"><text:p>Frente 1</text:p></table:table-cell><table:table-cell office:value-type="date" office:date-value="2026-12-16"><text:p>16/12/2026</text:p></table:table-cell><table:table-cell office:value-type="time" office:time-value="PT07H00M00S"><text:p>07:00</text:p></table:table-cell></table:table-row>
        </table:table></office:spreadsheet></office:body></office:document-content>"#;
    let ods = zip_de(&[
        (
            "mimetype",
            b"application/vnd.oasis.opendocument.spreadsheet",
        ),
        ("content.xml", contenido.as_bytes()),
        (
            "META-INF/manifest.xml",
            br#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#,
        ),
    ]);
    let (hojas, _) = hojas_de(&ods, "bitacora.ods");
    let h = &hojas[0];
    assert_eq!(h.nombre, "Bitácora");
    assert!(
        h.filas[0].is_empty() && h.filas[1].is_empty(),
        "{:?}",
        h.filas
    );
    assert_eq!(h.filas[2], ["", "", "Frente 1", "16/12/2026", "07:00"]);
}

/// Una tercera lectura mientras van dos se rechaza con el aviso (con su propia cuenta, para no cruzarse con las
/// otras pruebas).
#[tokio::test]
async fn una_tercera_lectura_a_la_vez_espera() {
    static EN_PRUEBA: AtomicUsize = AtomicUsize::new(0);
    let mut seguir = Vec::new();
    let mut tareas = Vec::new();
    for _ in 0..2 {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        seguir.push(tx);
        tareas.push(tokio::spawn(en_hilo_con(&EN_PRUEBA, move || {
            let _ = rx.recv();
            no_se_puede("lista")
        })));
    }
    while EN_PRUEBA.load(Ordering::Acquire) < 2 {
        tokio::task::yield_now().await;
    }
    match en_hilo_con(&EN_PRUEBA, || no_se_puede("no debía leerse")).await {
        Documento::NoSePuede { razon } => {
            assert!(razon.contains("Todavía se están abriendo"), "{razon}")
        }
        otro => panic!("{otro:?}"),
    }
    drop(seguir);
    for t in tareas {
        assert!(matches!(t.await.unwrap(), Documento::NoSePuede { razon } if razon == "lista"));
    }
    // Ya terminaron: hay cupo otra vez.
    assert_eq!(EN_PRUEBA.load(Ordering::Acquire), 0);
    match en_hilo_con(&EN_PRUEBA, || no_se_puede("bien")).await {
        Documento::NoSePuede { razon } => assert_eq!(razon, "bien"),
        otro => panic!("{otro:?}"),
    }
}

/// Miles de imágenes que no se pueden mostrar, o diagramas con mucho texto: el aviso y el texto cuentan contra el
/// tope de texto.
#[test]
fn avisos_de_imagen_y_diagramas_respetan_el_tope() {
    let fotos = format!(
        "<w:p>{}</w:p>{}",
        r#"<w:r><w:drawing><a:blip r:embed="rId5"/></w:drawing></w:r>"#.repeat(82_000),
        p("después")
    );
    let (h, recortado) = html(ver_bytes(
        &docx_completo(&fotos, NUMERACION, b"no es imagen", &[]),
        "fotos.docx",
        false,
    ));
    assert!(recortado && h.len() < MAX_HTML + 64 * 1024 && !h.contains("después"));

    let puntos: String = (0..40_000)
        .map(|i| format!("<dgm:pt><dgm:t><a:p><a:r><a:t>Cargo número {i} {}</a:t></a:r></a:p></dgm:t></dgm:pt>", "x".repeat(80)))
        .collect();
    let datos = format!(
        r#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst>{puntos}</dgm:ptLst></dgm:dataModel>"#
    );
    let diagrama = r#"<w:p><w:r><w:drawing><dgm:relIds xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" r:dm="rId8"/></w:drawing></w:r></w:p>"#;
    let cuerpo = format!("{}{}", p(&"relleno ".repeat(100_000)), diagrama.repeat(10));
    let (h, recortado) = html(ver_bytes(
        &docx_completo(
            &cuerpo,
            NUMERACION,
            &png(),
            &[("word/diagrams/data1.xml", datos.as_bytes())],
        ),
        "organigrama.docx",
        false,
    ));
    assert!(recortado && h.len() < MAX_HTML + 64 * 1024, "{}", h.len());
    assert_eq!(h.matches("doc-diagrama").count(), 1);
}

/// Si se acaba el tiempo, las hojas que siguen no se leen y se avisa.
#[test]
fn sin_tiempo_no_se_leen_mas_hojas() {
    let fila = r#"<row r="1"><c r="A1"><v>1</v></c></row>"#.to_string();
    let libro = libro_xlsx(
        &[
            ("Uno", false, fila.clone()),
            ("Dos", false, fila.clone()),
            ("Tres", false, fila),
        ],
        "",
        "",
    );
    let (hojas, recortado) = hojas_de(&libro, "a.xlsx");
    assert!(!recortado && hojas.len() == 3);
    let _plazo = Plazo::poner(Duration::ZERO);
    let (hojas, recortado) = hojas_de(&libro, "a.xlsx");
    assert!(recortado && hojas.len() == 1);
}

/// Ceros con RunLengthDecode: cada 2 bytes, 128 ceros.
fn ceros_run_length(cuantos: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(cuantos / 64 + 2);
    for _ in 0..cuantos.div_ceil(128) {
        v.extend_from_slice(&[129, 0]);
    }
    v.push(128);
    v
}

/// Un PDF de una página con su contenido y, si se da, una parte de objetos (`ObjStm`), las dos con
/// RunLengthDecode; con la tabla de referencias bien hecha.
fn pdf_run_length(contenido: &[u8], objetos: Option<&[u8]>) -> Vec<u8> {
    let mut pdf = b"%PDF-1.5\n".to_vec();
    let mut donde = Vec::new();
    let mut obj = |pdf: &mut Vec<u8>, cuerpo: &[u8]| {
        donde.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", donde.len()).as_bytes());
        pdf.extend_from_slice(cuerpo);
        pdf.extend_from_slice(b"\nendobj\n");
    };
    obj(&mut pdf, b"<< /Type /Catalog /Pages 2 0 R >>");
    obj(&mut pdf, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    obj(
        &mut pdf,
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] /Contents 4 0 R >>",
    );
    let stream = |dic: &str, datos: &[u8]| {
        let mut v = format!(
            "<< {dic} /Length {} /Filter /RunLengthDecode >>\nstream\n",
            datos.len()
        )
        .into_bytes();
        v.extend_from_slice(datos);
        v.extend_from_slice(b"\nendstream");
        v
    };
    obj(&mut pdf, &stream("", contenido));
    if let Some(o) = objetos {
        obj(&mut pdf, &stream("/Type /ObjStm /N 1 /First 4", o));
    }
    let xref = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", donde.len() + 1).as_bytes());
    for d in &donde {
        pdf.extend_from_slice(format!("{d:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            donde.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

/// Versión 3.8, segunda revisión (n.º 559): el tope lo pone lopdf, con cualquier compresión. Un PDF chico con
/// RunLengthDecode (que antes pasaba sin contarse) cuya parte de objetos se infla a 70 MB no se abre; si lo que se
/// infla es el contenido de una página (40 MB), se abre pero esa página no da texto. Uno normal, sí.
#[test]
fn un_pdf_que_se_infla_no_se_abre() {
    let normal = pdf_run_length(&ceros_run_length(1000), None);
    let doc = leer::cargar_pdf(&normal).unwrap();
    assert!(leer::texto_de_pagina(&doc, 1).is_ok());

    let pagina = pdf_run_length(&ceros_run_length(40 * 1024 * 1024), None);
    assert!(pagina.len() < 1024 * 1024);
    let doc = leer::cargar_pdf(&pagina).unwrap();
    assert!(leer::texto_de_pagina(&doc, 1).is_err());

    let objetos = ceros_run_length(70 * 1024 * 1024);
    let bomba = pdf_run_length(&ceros_run_length(10), Some(&objetos));
    assert!(bomba.len() < 2 * 1024 * 1024);
    let e = leer::cargar_pdf(&bomba).unwrap_err();
    assert!(e.contains("enorme"), "{e}");
}
