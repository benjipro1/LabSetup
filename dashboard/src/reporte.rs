//! Validacion del reporte `labsetup.reporte/1` (docs/formato-datos.md). Se aceptan campos extra; los
//! obligatorios y sus valores se revisan aqui. El contenido se guarda canonico (claves ordenadas) para
//! comparar "el mismo reporte otra vez" con "mismo runId + revision con otro contenido".

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

pub const ESQUEMA: &str = "labsetup.reporte/1";
pub const MAX_BYTES: usize = 10 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct Sala {
    pub id: String,
    pub nombre: String,
    pub prefijo: String,
    pub cantidad: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Reporte {
    pub run_id: String,
    pub revision: i64,
    pub version: String,
    pub inicio: String,
    pub fin: String,
    pub equipo: String,
    pub equipo_anterior: String,
    pub serie: String,
    pub sala: Option<Sala>,
    pub tecnico: String,
    pub fase: String,
    pub tipo_equipo: String,
    pub resultado: String,
    pub errores: i64,
    pub avisos: i64,
    pub log_archivo: String,
    pub log_bytes: i64,
    pub log_sha256: String,
}

pub fn sha256_hex(datos: &[u8]) -> String {
    hex::encode(Sha256::digest(datos))
}

/// JSON canonico: serde_json (sin "preserve_order") ordena las claves de los objetos.
pub fn canonico(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

fn texto(o: &Map<String, Value>, campo: &str, problemas: &mut Vec<String>, obligatorio: bool) -> String {
    match o.get(campo) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Null) | None => {
            if obligatorio {
                problemas.push(format!("falta «{campo}»"));
            }
            String::new()
        }
        Some(Value::Number(n)) => n.to_string(),
        Some(_) => {
            problemas.push(format!("«{campo}» debe ser texto"));
            String::new()
        }
    }
}

fn entero(o: &Map<String, Value>, campo: &str, problemas: &mut Vec<String>, por_defecto: Option<i64>) -> i64 {
    match o.get(campo) {
        Some(Value::Number(n)) if n.as_i64().is_some() => n.as_i64().unwrap(),
        Some(Value::String(s)) if s.trim().parse::<i64>().is_ok() => s.trim().parse().unwrap(),
        Some(Value::Null) | None => match por_defecto {
            Some(d) => d,
            None => {
                problemas.push(format!("falta «{campo}»"));
                0
            }
        },
        Some(_) => {
            problemas.push(format!("«{campo}» debe ser un número entero"));
            0
        }
    }
}

fn id_valido(s: &str, max: usize, extra: &[char]) -> bool {
    !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || extra.contains(&c))
}

/// Revisa el reporte. Devuelve los datos que usa el dashboard o la lista de problemas (para el 422).
pub fn validar(v: &Value) -> Result<Reporte, String> {
    let o = match v.as_object() {
        Some(o) => o,
        None => return Err("el reporte debe ser un objeto JSON".into()),
    };
    let mut p = Vec::new();
    let esquema = texto(o, "esquema", &mut p, true);
    if !esquema.is_empty() && esquema != ESQUEMA {
        return Err(format!("esquema «{esquema}» desconocido (se espera «{ESQUEMA}»)"));
    }
    let mut r = Reporte {
        run_id: texto(o, "runId", &mut p, true),
        revision: entero(o, "revision", &mut p, None),
        version: texto(o, "versionLabSetup", &mut p, false),
        inicio: texto(o, "inicio", &mut p, false),
        fin: texto(o, "fin", &mut p, false),
        equipo: texto(o, "equipo", &mut p, true),
        equipo_anterior: texto(o, "equipoAnterior", &mut p, false),
        serie: texto(o, "serie", &mut p, false),
        tecnico: texto(o, "tecnico", &mut p, false),
        fase: texto(o, "fase", &mut p, false).to_uppercase(),
        tipo_equipo: texto(o, "tipoEquipo", &mut p, false).to_lowercase(),
        resultado: texto(o, "resultado", &mut p, true).to_lowercase(),
        errores: entero(o, "errores", &mut p, Some(0)),
        avisos: entero(o, "avisos", &mut p, Some(0)),
        ..Default::default()
    };
    if !r.run_id.is_empty() && !id_valido(&r.run_id, 64, &['_']) {
        p.push("«runId» solo admite letras, números, - y _ (máximo 64)".into());
    }
    if !(1..=1000).contains(&r.revision) {
        p.push("«revision» debe estar entre 1 y 1000".into());
    }
    if !r.equipo.is_empty() && !id_valido(&r.equipo, 63, &['_', '.']) {
        p.push(format!("«equipo» tiene caracteres no válidos ({})", r.equipo));
    }
    if !["ok", "errores", "cortado"].contains(&r.resultado.as_str()) && !r.resultado.is_empty() {
        p.push(format!("«resultado» debe ser ok, errores o cortado (es «{}»)", r.resultado));
    }
    let fase_ok = ["F1", "F2", "F3"].contains(&r.fase.as_str()) || (r.fase.is_empty() && r.resultado == "cortado");
    if !fase_ok {
        p.push(format!("«fase» debe ser F1, F2 o F3 (es «{}»)", r.fase));
    }
    if !["alumno", "profesor", ""].contains(&r.tipo_equipo.as_str()) {
        p.push(format!("«tipoEquipo» debe ser alumno o profesor (es «{}»)", r.tipo_equipo));
    }
    if r.errores < 0 || r.avisos < 0 {
        p.push("«errores» y «avisos» no pueden ser negativos".into());
    }
    match o.get("sala") {
        Some(Value::Object(s)) => {
            let sala = Sala {
                id: texto(s, "id", &mut p, true),
                nombre: texto(s, "nombre", &mut p, false),
                prefijo: texto(s, "prefijo", &mut p, false).to_uppercase(),
                cantidad: entero(s, "cantidadEquipos", &mut p, Some(0)),
            };
            if !sala.id.is_empty() && !id_valido(&sala.id, 32, &[]) {
                p.push(format!("«sala.id» solo admite letras, números y - (es «{}»)", sala.id));
            }
            if !(0..=999).contains(&sala.cantidad) {
                p.push("«sala.cantidadEquipos» debe estar entre 0 y 999".into());
            }
            r.sala = Some(sala);
        }
        Some(Value::Null) | None => {}
        Some(_) => p.push("«sala» debe ser un objeto o null".into()),
    }
    for campo in ["modulos", "programas"] {
        match o.get(campo) {
            Some(Value::Object(m)) => {
                if m.values().any(|x| !x.is_string()) {
                    p.push(format!("los estados de «{campo}» deben ser texto"));
                }
            }
            Some(Value::Null) | None => {}
            Some(Value::Array(a)) if a.is_empty() => {}
            Some(_) => p.push(format!("«{campo}» debe ser un objeto")),
        }
    }
    match o.get("pasos") {
        Some(Value::Array(_)) | Some(Value::Object(_)) | Some(Value::Null) | None => {}
        Some(_) => p.push("«pasos» debe ser una lista".into()),
    }
    match o.get("log") {
        Some(Value::Object(l)) => {
            r.log_archivo = texto(l, "archivo", &mut p, true);
            r.log_bytes = entero(l, "bytes", &mut p, Some(0));
            r.log_sha256 = texto(l, "sha256", &mut p, true).to_lowercase();
            if !r.log_sha256.is_empty() && (r.log_sha256.len() != 64 || !r.log_sha256.chars().all(|c| c.is_ascii_hexdigit())) {
                p.push("«log.sha256» debe tener 64 caracteres hexadecimales".into());
            }
        }
        _ => p.push("falta «log» (archivo, bytes y sha256 del registro)".into()),
    }
    if p.is_empty() { Ok(r) } else { Err(p.join("; ")) }
}

/// Decodifica un log en texto: UTF-8 (con o sin BOM), UTF-16 con BOM o, si no, Windows-1252.
pub fn log_a_texto(b: &[u8]) -> String {
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&b[3..]).into_owned();
    }
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        let le = b[0] == 0xFF;
        let u: Vec<u16> = b[2..]
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        return String::from_utf16_lossy(&u);
    }
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|&c| cp1252(c)).collect(),
    }
}

fn cp1252(c: u8) -> char {
    const ALTOS: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“', '”',
        '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
    ];
    if (0x80..0xA0).contains(&c) { ALTOS[(c - 0x80) as usize] } else { c as char }
}

/// Quita el BOM UTF-8 si lo hay (los .json del pendrive pueden traerlo).
pub fn sin_bom(b: &[u8]) -> &[u8] {
    b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ejemplo() -> Value {
        serde_json::from_str(include_str!("../../ejemplos/reporte.ejemplo.json")).unwrap()
    }

    #[test]
    fn el_ejemplo_es_valido() {
        let r = validar(&ejemplo()).unwrap();
        assert_eq!(r.equipo, "SEDWSA01LC0105");
        assert_eq!(r.sala.unwrap().cantidad, 30);
        assert_eq!(r.fase, "F2");
    }

    #[test]
    fn rechaza_lo_que_no_cumple() {
        let mut v = ejemplo();
        v["esquema"] = "otro/1".into();
        assert!(validar(&v).is_err());
        let mut v = ejemplo();
        v["fase"] = "F9".into();
        v["log"]["sha256"] = "abc".into();
        let e = validar(&v).unwrap_err();
        assert!(e.contains("fase") && e.contains("sha256"), "{e}");
        let mut v = ejemplo();
        v.as_object_mut().unwrap().remove("runId");
        assert!(validar(&v).unwrap_err().contains("runId"));
    }

    #[test]
    fn cortado_sin_fase_ni_sala() {
        let mut v = ejemplo();
        v["resultado"] = "cortado".into();
        v["fase"] = "".into();
        v["sala"] = Value::Null;
        v["modulos"] = serde_json::json!({});
        assert!(validar(&v).is_ok());
    }

    #[test]
    fn canonico_ignora_el_orden() {
        let a: Value = serde_json::from_str(r#"{"b":1,"a":{"y":2,"x":3}}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"a":{"x":3,"y":2},"b":1}"#).unwrap();
        assert_eq!(canonico(&a), canonico(&b));
    }

    #[test]
    fn logs_en_varias_codificaciones() {
        assert_eq!(log_a_texto("árbol".as_bytes()), "árbol");
        assert_eq!(log_a_texto(&[0xEF, 0xBB, 0xBF, b'h', b'i']), "hi");
        assert_eq!(log_a_texto(&[0xE1, b'r']), "ár");
        assert_eq!(log_a_texto(&[0xFF, 0xFE, b'h', 0, b'i', 0]), "hi");
    }
}
