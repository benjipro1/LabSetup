//! Registros (.log) guardados: buscarlos, descargarlos juntos, borrarlos y decidir cuanto se guardan.
//! Borrar un registro quita el archivo y deja la marca: el reporte y el estado del equipo no cambian.

use std::collections::HashSet;
use std::io::{Cursor, Write};
use std::path::PathBuf;

use rusqlite::{params, OptionalExtension};

use crate::db::Db;
use crate::historial;

/// Largo del codigo con que la pagina nombra a cada registro (comienzo de su sha256).
const LARGO_ID: usize = 16;
/// Cuantos se pueden elegir de una vez.
pub const MAX_ELEGIDOS: usize = 300;
/// Tope de lo que se descarga junto (se arma en memoria).
pub const MAX_ZIP: i64 = 200 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Registro {
    pub sha: String,
    pub bytes: i64,
    pub recibido: String,
    pub archivo: String,
    pub equipo: String,
    pub sala_id: String,
    pub sala: String,
    pub fase: String,
    pub origen: String,
}

impl Registro {
    pub fn id(&self) -> &str {
        &self.sha[..LARGO_ID]
    }
}

/// Registros guardados, del mas reciente al mas antiguo.
pub fn lista(db: &Db) -> rusqlite::Result<Vec<Registro>> {
    let mut st = db.con.prepare_cached(
        "SELECT l.sha256, l.bytes, l.recibido, r.log_archivo, r.equipo, r.sala_id, r.sala_nombre, r.fase, r.origen
         FROM logs l JOIN reportes r ON r.id = (SELECT MAX(id) FROM reportes WHERE log_sha256 = l.sha256)
         WHERE l.borrado IS NULL ORDER BY l.recibido DESC, r.id DESC",
    )?;
    let v = st
        .query_map([], |f| {
            Ok(Registro {
                sha: f.get(0)?,
                bytes: f.get(1)?,
                recibido: f.get(2)?,
                archivo: f.get(3)?,
                equipo: f.get(4)?,
                sala_id: f.get(5)?,
                sala: f.get(6)?,
                fase: f.get(7)?,
                origen: f.get(8)?,
            })
        })?
        .collect();
    v
}

/// Lee "a1b2..,c3d4.." (lo que manda la pagina).
pub fn leer_ids(s: &str) -> Result<HashSet<String>, String> {
    let ids: HashSet<String> = s.split(',').map(|i| i.trim().to_lowercase()).filter(|i| !i.is_empty()).collect();
    if ids.is_empty() {
        return Err("No elegiste ningún registro.".into());
    }
    if ids.len() > MAX_ELEGIDOS {
        return Err(format!("Se pueden elegir hasta {MAX_ELEGIDOS} registros a la vez."));
    }
    if ids.iter().any(|i| i.len() != LARGO_ID || !i.chars().all(|c| c.is_ascii_hexdigit())) {
        return Err("La selección no es válida. Vuelve a elegir los registros.".into());
    }
    Ok(ids)
}

pub fn elegidos(db: &Db, ids: &HashSet<String>) -> rusqlite::Result<Vec<Registro>> {
    Ok(lista(db)?.into_iter().filter(|r| ids.contains(r.id())).collect())
}

/// Borra los registros elegidos. Devuelve cuantos.
pub fn borrar(db: &Db, quien: &str, ids: &HashSet<String>) -> rusqlite::Result<usize> {
    let regs = elegidos(db, ids)?;
    if regs.is_empty() {
        return Ok(0);
    }
    let que = match regs.as_slice() {
        [r] => format!("Borró el registro {}", r.archivo),
        _ => {
            let salas: HashSet<&str> = regs.iter().map(|r| r.sala.as_str()).collect();
            let de = if salas.len() == 1 && !regs[0].sala.is_empty() { format!(" de {}", regs[0].sala) } else { String::new() };
            format!("Borró {} registros{de}", regs.len())
        }
    };
    let shas: Vec<String> = regs.into_iter().map(|r| r.sha).collect();
    db.borrar_logs(&shas, Some((quien, &que)))?;
    Ok(shas.len())
}

/// Junta los registros en un .zip, una carpeta por sala.
pub fn comprimir(regs: &[(Registro, PathBuf)]) -> Result<Vec<u8>, String> {
    let limpio = |s: &str| s.chars().map(|c| if c.is_alphanumeric() || " ._-()".contains(c) { c } else { '_' }).collect::<String>().trim_matches(['.', ' ']).to_string();
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let op = zip::write::SimpleFileOptions::default();
    let mut usados = HashSet::new();
    for (r, ruta) in regs {
        // Si justo se borro, se omite
        let Ok(datos) = std::fs::read(ruta) else { continue };
        let carpeta = if r.sala.is_empty() { "Sin sala".to_string() } else { limpio(&r.sala) };
        let archivo = limpio(&r.archivo);
        let mut nombre = format!("{carpeta}/{}", if archivo.is_empty() { format!("{}.log", r.id()) } else { archivo.clone() });
        if !usados.insert(nombre.to_lowercase()) {
            nombre = format!("{carpeta}/{}_{archivo}", r.id());
            usados.insert(nombre.to_lowercase());
        }
        z.start_file(nombre, op).and_then(|_| z.write_all(&datos).map_err(Into::into)).map_err(|e| format!("No se pudo armar el .zip: {e}"))?;
    }
    z.finish().map(|c| c.into_inner()).map_err(|e| format!("No se pudo armar el .zip: {e}"))
}

// ------------------------------------------------------------------ cuanto se guardan

const RETENCION: &str = "retencion_dias";
pub const PLAZOS: [(u32, &str); 4] = [(0, "Para siempre"), (365, "1 año"), (180, "6 meses"), (90, "90 días")];

pub fn plazo(dias: u32) -> String {
    PLAZOS.iter().find(|p| p.0 == dias).map(|p| p.1.to_string()).unwrap_or_else(|| format!("{dias} días"))
}

/// Dias que se guardan: lo elegido en el panel o, si nunca se eligio, `LABSETUP_RETENCION_DIAS`.
pub fn retencion(db: &Db, por_defecto: u32) -> rusqlite::Result<u32> {
    let v: Option<String> = db.con.query_row("SELECT valor FROM ajustes WHERE clave = ?1", params![RETENCION], |f| f.get(0)).optional()?;
    Ok(v.and_then(|v| v.parse().ok()).unwrap_or(por_defecto))
}

fn limite(dias: u32) -> String {
    (chrono::Utc::now() - chrono::Duration::days(dias as i64)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Cuantos registros ya estarian vencidos con ese plazo.
pub fn vencidos(db: &Db, dias: u32) -> rusqlite::Result<i64> {
    if dias == 0 {
        return Ok(0);
    }
    db.con.query_row("SELECT COUNT(*) FROM logs WHERE borrado IS NULL AND recibido < ?1", params![limite(dias)], |f| f.get(0))
}

/// Borra los vencidos segun el plazo vigente. Devuelve cuantos.
pub fn limpiar(db: &Db, por_defecto: u32) -> rusqlite::Result<usize> {
    match retencion(db, por_defecto)? {
        0 => Ok(0),
        dias => db.aplicar_retencion(&limite(dias)),
    }
}

pub fn cambiar_retencion(db: &Db, quien: &str, por_defecto: u32, dias: u32) -> rusqlite::Result<()> {
    if retencion(db, por_defecto)? == dias {
        return Ok(());
    }
    let t = db.con.unchecked_transaction()?;
    t.execute(
        "INSERT INTO ajustes (clave, valor) VALUES (?1, ?2) ON CONFLICT (clave) DO UPDATE SET valor = excluded.valor",
        params![RETENCION, dias.to_string()],
    )?;
    historial::anotar(&t, quien, historial::ARCHIVOS, &format!("Cambió cuánto se guardan los registros: {}", plazo(dias).to_lowercase()))?;
    t.commit()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::ingesta;
    use crate::reporte::sha256_hex;
    use serde_json::Value;

    fn con_registros(n: usize) -> (Db, PathBuf) {
        let dir = std::env::temp_dir().join(format!("labsetup-archivos-{}", rand::random::<u64>()));
        let db = Db::abrir(&dir).unwrap();
        for i in 0..n {
            let log = format!("registro {i}");
            let mut v: Value = serde_json::from_str(include_str!("../../ejemplos/reporte.ejemplo.json")).unwrap();
            v["runId"] = format!("prueba-{i}").into();
            v["log"]["sha256"] = sha256_hex(log.as_bytes()).into();
            v["log"]["bytes"] = log.len().into();
            ingesta::reporte(&db, &v, Some(log.as_bytes()), "api").unwrap();
        }
        (db, dir)
    }

    #[test]
    fn borrar_deja_el_reporte() {
        let (db, dir) = con_registros(3);
        let regs = lista(&db).unwrap();
        assert_eq!(regs.len(), 3);
        let ids = leer_ids(&format!("{},{}", regs[0].id(), regs[1].id())).unwrap();
        assert_eq!(borrar(&db, "ana", &ids).unwrap(), 2);
        assert_eq!((lista(&db).unwrap().len(), db.ejecuciones().unwrap().len()), (1, 3));
        assert!(!db.ruta_log(&regs[0].sha).exists() && db.ruta_log(&regs[2].sha).exists());
        // Borrar lo mismo otra vez no hace nada ni llena el historial
        assert_eq!(borrar(&db, "ana", &ids).unwrap(), 0);
        let h = historial::lista(&db, "", "", 9).unwrap();
        assert_eq!((h.len(), h[0].que.as_str()), (1, "Borró 2 registros de Laboratorio 101"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn seleccion_valida() {
        assert!(leer_ids("").is_err());
        assert!(leer_ids("../../etc/passwd").is_err());
        assert!(leer_ids("%").is_err());
        assert_eq!(leer_ids("0123456789abcdef, 0123456789ABCDEF").unwrap().len(), 1);
        let muchos = (0..=MAX_ELEGIDOS).map(|i| format!("{i:016x}")).collect::<Vec<_>>().join(",");
        assert!(leer_ids(&muchos).is_err());
    }

    #[test]
    fn zip_sin_nombres_repetidos() {
        let (db, dir) = con_registros(3);
        let regs: Vec<_> = lista(&db).unwrap().into_iter().map(|r| (r.clone(), db.ruta_log(&r.sha))).collect();
        let z = zip::ZipArchive::new(Cursor::new(comprimir(&regs).unwrap())).unwrap();
        assert_eq!(z.len(), 3);
        assert!(z.file_names().all(|n| n.unwrap().starts_with("Laboratorio 101/")));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn plazo_del_panel_manda() {
        let (db, dir) = con_registros(2);
        assert_eq!((retencion(&db, 30).unwrap(), vencidos(&db, 90).unwrap()), (30, 0));
        db.con.execute("UPDATE logs SET recibido = '2020-01-01T00:00:00Z' WHERE rowid = 1", []).unwrap();
        assert_eq!((vencidos(&db, 90).unwrap(), vencidos(&db, 0).unwrap()), (1, 0));
        cambiar_retencion(&db, "ana", 30, 0).unwrap();
        assert_eq!(limpiar(&db, 30).unwrap(), 0);
        cambiar_retencion(&db, "ana", 30, 90).unwrap();
        assert_eq!((limpiar(&db, 0).unwrap(), lista(&db).unwrap().len()), (1, 1));
        std::fs::remove_dir_all(dir).ok();
    }
}
