//! Exportar a CSV (";" y UTF-8 con BOM, para que Excel en espanol lo abra bien) y a Excel (.xlsx).
//! Estado actual de cada PC, todas las ejecuciones (ultima revision de cada una) y, en el Excel, lo que hizo cada persona.

use rust_xlsxwriter::{Format, Workbook};
use serde_json::Value;

use crate::db::Fila;
use crate::personas::{self, Persona};
use crate::vista::{self, PcVista};

const MODULOS: [(&str, &str); 4] = [("autologon", "Autologon"), ("netsupport", "NetSupport"), ("office", "Office"), ("deepfreeze", "Deep Freeze")];

fn estados(contenido: &str) -> (Vec<String>, String, String) {
    let v: Value = serde_json::from_str(contenido).unwrap_or(Value::Null);
    let m = v.get("modulos").and_then(|m| m.as_object());
    let fijos = MODULOS.iter().map(|(k, _)| m.and_then(|m| m.get(*k)).and_then(|e| e.as_str()).unwrap_or("").to_string()).collect();
    let otros = m
        .map(|m| m.iter().filter(|(k, _)| !MODULOS.iter().any(|(f, _)| f == k)).map(|(k, e)| format!("{k}: {}", e.as_str().unwrap_or(""))).collect::<Vec<_>>().join(", "))
        .unwrap_or_default();
    let programas = v
        .get("programas")
        .and_then(|p| p.as_object())
        .map(|p| p.iter().map(|(k, e)| format!("{k}: {}", e.as_str().unwrap_or(""))).collect::<Vec<_>>().join(", "))
        .unwrap_or_default();
    (fijos, otros, programas)
}

pub struct Tabla {
    pub encabezado: Vec<String>,
    pub filas: Vec<Vec<String>>,
}

pub fn tabla_equipos(pcs: &[(String, &PcVista)]) -> Tabla {
    let mut encabezado: Vec<String> =
        ["Sala", "Equipo", "Número", "Tipo", "Estado", "Última fase", "Resultado", "Errores", "Avisos", "Técnico", "Pendrive de", "Fecha", "Serie", "Equipo anterior"]
            .iter()
            .map(|s| s.to_string())
            .collect();
    encabezado.extend(MODULOS.iter().map(|(_, n)| n.to_string()));
    encabezado.extend(["Otros módulos".to_string(), "Programas".to_string()]);
    let filas = pcs
        .iter()
        .map(|(sala, p)| {
            let (m, otros, prog) = estados(&p.contenido_modulos);
            let mut f = vec![
                sala.clone(),
                p.equipo.clone(),
                p.numero.clone(),
                p.tipo.clone(),
                p.etiqueta.to_string(),
                p.fase.clone(),
                p.resultado.clone(),
                p.errores.to_string(),
                p.avisos.to_string(),
                p.tecnico.clone(),
                p.pendrive_de.clone(),
                p.cuando.clone(),
                p.serie.clone(),
                p.equipo_anterior.clone(),
            ];
            f.extend(m);
            f.extend([otros, prog]);
            f
        })
        .collect();
    Tabla { encabezado, filas }
}

pub fn tabla_ejecuciones(filas: &[Fila]) -> Tabla {
    let mut encabezado: Vec<String> = [
        "Sala", "Nombre sala", "Equipo", "Equipo anterior", "Serie", "Tipo", "Fase", "Resultado", "Errores", "Avisos", "Técnico", "Pendrive de", "Inicio", "Fin",
        "Duración",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    encabezado.extend(MODULOS.iter().map(|(_, n)| n.to_string()));
    encabezado.extend(
        ["Otros módulos", "Programas", "Revisión", "Versión LabSetup", "Log", "Log recibido", "RunId", "Recibido", "Origen"].iter().map(|s| s.to_string()),
    );
    let filas = filas
        .iter()
        .map(|r| {
            let (m, otros, prog) = estados(&r.contenido);
            let mut f = vec![
                r.sala_id.clone(),
                r.sala_nombre.clone(),
                r.equipo.clone(),
                r.equipo_anterior.clone(),
                r.serie.clone(),
                r.tipo_equipo.clone(),
                r.fase.clone(),
                r.resultado.clone(),
                r.errores.to_string(),
                r.avisos.to_string(),
                r.tecnico.clone(),
                personas::pendrive_de(&r.contenido),
                vista::fecha(&r.inicio),
                vista::fecha(&r.fin),
                vista::duracion(&r.inicio, &r.fin),
            ];
            f.extend(m);
            f.extend([
                otros,
                prog,
                r.revision.to_string(),
                r.version.clone(),
                r.log_archivo.clone(),
                match &r.log_estado {
                    None => "no".into(),
                    Some(None) => "sí".into(),
                    Some(Some(_)) => "borrado".into(),
                },
                r.run_id.clone(),
                vista::fecha(&r.recibido),
                r.origen.clone(),
            ]);
            f
        })
        .collect();
    Tabla { encabezado, filas }
}

/// Cuantos equipos hizo cada persona, con lo de todas las rondas.
pub fn tabla_personas(v: &[Persona]) -> Tabla {
    let encabezado = ["Persona", "Equipos", "Fase 1 lista", "Fase 2 lista", "Verificados", "Con error", "Salas", "Último"].map(String::from).to_vec();
    let filas = v
        .iter()
        .map(|p| {
            let n = [p.equipos, p.fases[0], p.fases[1], p.fases[2], p.errores].map(|n| n.to_string());
            std::iter::once(p.nombre.clone()).chain(n).chain([p.salas.clone(), p.ultimo.clone()]).collect()
        })
        .collect();
    Tabla { encabezado, filas }
}

fn celda_csv(s: &str) -> String {
    // Evita que Excel interprete una celda como formula
    let s = if s.starts_with(['=', '+', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
    if s.contains([';', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}

pub fn csv(t: &Tabla) -> Vec<u8> {
    let mut out = String::from("\u{FEFF}");
    for fila in std::iter::once(&t.encabezado).chain(t.filas.iter()) {
        out.push_str(&fila.iter().map(|c| celda_csv(c)).collect::<Vec<_>>().join(";"));
        out.push_str("\r\n");
    }
    out.into_bytes()
}

pub fn xlsx(hojas: &[(&str, &Tabla)]) -> Result<Vec<u8>, String> {
    let mut libro = Workbook::new();
    let negrita = Format::new().set_bold().set_background_color("#DDE7F0");
    for (nombre, t) in hojas {
        let h = libro.add_worksheet();
        h.set_name(*nombre).map_err(|e| e.to_string())?;
        for (c, titulo) in t.encabezado.iter().enumerate() {
            h.write_string_with_format(0, c as u16, titulo, &negrita).map_err(|e| e.to_string())?;
        }
        for (f, fila) in t.filas.iter().enumerate() {
            for (c, valor) in fila.iter().enumerate() {
                let (f, c) = (f as u32 + 1, c as u16);
                // Numeros como numeros (errores, avisos, revision...), salvo los que tienen ceros a la izquierda
                match valor.parse::<i64>() {
                    Ok(n) if !(valor.len() > 1 && valor.starts_with('0')) && valor.len() < 12 => h.write_number(f, c, n as f64),
                    _ => h.write_string(f, c, valor),
                }
                .map_err(|e| e.to_string())?;
            }
        }
        if !t.encabezado.is_empty() {
            h.set_freeze_panes(1, 0).map_err(|e| e.to_string())?;
            h.autofilter(0, 0, t.filas.len() as u32, t.encabezado.len() as u16 - 1).map_err(|e| e.to_string())?;
            h.autofit();
        }
    }
    libro.save_to_buffer().map_err(|e| e.to_string())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn csv_para_excel() {
        let t = Tabla { encabezado: vec!["A".into(), "B".into()], filas: vec![vec!["x;y".into(), "=1+1".into()]] };
        let s = String::from_utf8(csv(&t)).unwrap();
        assert_eq!(s, "\u{FEFF}A;B\r\n\"x;y\";'=1+1\r\n");
        assert!(xlsx(&[("Hoja", &t)]).unwrap().starts_with(b"PK"));
    }
}
