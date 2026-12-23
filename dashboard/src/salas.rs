//! Salas que el dashboard conoce sin depender de los reportes: las agregadas a mano (para verlas en 0% antes de
//! empezar) y las rondas. Una ronda nueva deja la sala en cero: los reportes anteriores se conservan, pero ya no
//! cuentan (ver `Db::visibles`).

use std::collections::HashMap;

use rusqlite::{params, OptionalExtension};

use crate::db::{ahora, Db};
use crate::historial;

/// Tope del mapa (ver distribucion.rs).
pub const MAX_EQUIPOS: i64 = 400;
/// Un reporte cuya hora (la del PC) es muy anterior a la ronda es de la ronda pasada, aunque se suba despues. El
/// margen es para los PCs con el reloj atrasado o en otra zona horaria.
const MARGEN_HORAS: i64 = 12;

/// Datos de una sala que no tiene reportes vigentes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conocida {
    pub id: String,
    pub nombre: String,
    pub prefijo: String,
    pub cantidad: i64,
    /// Agregada a mano y todavia sin ningun reporte.
    pub manual: bool,
}

#[derive(Clone, Debug)]
pub struct Ronda {
    pub desde: String,
    /// 1 = la primera ronda que se inicio (la sala va en su segunda vuelta).
    pub numero: i64,
}

/// Las agregadas a mano y las que tuvieron reportes antes de su ronda actual. Si una sala ya tiene reportes, mandan
/// los datos del mas reciente.
pub fn conocidas(db: &Db) -> rusqlite::Result<Vec<Conocida>> {
    let leer = |sql: &str, manual: bool| -> rusqlite::Result<Vec<Conocida>> {
        let mut st = db.con.prepare_cached(sql)?;
        let v = st
            .query_map([], |f| Ok(Conocida { id: f.get(0)?, nombre: f.get(1)?, prefijo: f.get(2)?, cantidad: f.get(3)?, manual }))?
            .collect();
        v
    };
    let mut v = leer(
        "SELECT sala_id, sala_nombre, sala_prefijo, sala_cantidad FROM reportes
         WHERE id IN (SELECT MAX(id) FROM reportes WHERE equipo NOT IN (SELECT equipo FROM ocultos) GROUP BY sala_id)
           AND sala_id IN (SELECT sala_id FROM rondas)",
        false,
    )?;
    v.extend(leer("SELECT id, nombre, prefijo, cantidad FROM salas_manuales WHERE id NOT IN (SELECT sala_id FROM reportes)", true)?);
    Ok(v)
}

/// Ronda vigente de cada sala (solo las que tienen alguna).
pub fn rondas(db: &Db) -> rusqlite::Result<HashMap<String, Ronda>> {
    let mut st = db.con.prepare_cached("SELECT sala_id, MAX(desde), COUNT(*) FROM rondas GROUP BY sala_id")?;
    let v = st.query_map([], |f| Ok((f.get(0)?, Ronda { desde: f.get(1)?, numero: f.get(2)? })))?.collect();
    v
}

/// Fecha del primer reporte de cada sala.
pub fn primeros(db: &Db) -> rusqlite::Result<HashMap<String, String>> {
    let mut st = db.con.prepare_cached("SELECT sala_id, MIN(momento) FROM reportes GROUP BY sala_id")?;
    let v = st.query_map([], |f| Ok((f.get(0)?, f.get(1)?)))?.collect();
    v
}

/// Empieza una ronda nueva en una sala que tiene reportes vigentes. Devuelve su id, para poder deshacerla.
pub fn nueva_ronda(db: &Db, quien: &str, sala_id: &str, nombre: &str) -> rusqlite::Result<i64> {
    let desde = ahora();
    let limite = (chrono::Utc::now() - chrono::Duration::hours(MARGEN_HORAS)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let t = db.con.unchecked_transaction()?;
    t.execute("INSERT INTO rondas (sala_id, desde, limite, por) VALUES (?1, ?2, ?3, ?4)", params![sala_id, desde, limite, quien])?;
    let id = t.last_insert_rowid();
    historial::anotar(&t, quien, historial::SALAS, &format!("Inició una ronda nueva en {nombre}"))?;
    t.commit()?;
    Ok(id)
}

/// Deshace una ronda, solo si es la ultima de su sala.
pub fn deshacer_ronda(db: &Db, quien: &str, id: i64) -> rusqlite::Result<Result<String, String>> {
    let sala: Option<String> = db
        .con
        .query_row("SELECT sala_id FROM rondas r WHERE id = ?1 AND id = (SELECT MAX(id) FROM rondas x WHERE x.sala_id = r.sala_id)", params![id], |f| f.get(0))
        .optional()?;
    let Some(sala) = sala else { return Ok(Err("Esa ronda ya no se puede deshacer.".into())) };
    let nombre: String = db
        .con
        .query_row("SELECT sala_nombre FROM reportes WHERE sala_id = ?1 AND sala_nombre <> '' ORDER BY id DESC LIMIT 1", params![sala], |f| f.get(0))
        .optional()?
        .unwrap_or_else(|| format!("la sala {sala}"));
    let t = db.con.unchecked_transaction()?;
    t.execute("DELETE FROM rondas WHERE id = ?1", params![id])?;
    historial::anotar(&t, quien, historial::SALAS, &format!("Deshizo la ronda nueva de {nombre}"))?;
    t.commit()?;
    Ok(Ok(format!("{nombre} volvió a la ronda anterior.")))
}

/// Revisa los datos de una sala nueva. `otras`: (id, nombre, prefijo) de las que ya existen.
pub fn validar(mut c: Conocida, otras: &[(String, String, String)]) -> Result<Conocida, String> {
    c.id = c.id.trim().to_string();
    c.nombre = c.nombre.split_whitespace().collect::<Vec<_>>().join(" ");
    c.prefijo = c.prefijo.trim().to_uppercase();
    let simple = |s: &str, max: usize| !s.is_empty() && s.len() <= max && s.chars().all(|x| x.is_ascii_alphanumeric() || x == '-');
    if c.nombre.is_empty() || c.nombre.chars().count() > 60 {
        return Err("Escribe el nombre de la sala (hasta 60 letras).".into());
    }
    if !simple(&c.id, 40) {
        return Err("El número de sala solo puede tener letras, números y guiones.".into());
    }
    if !simple(&c.prefijo, 15) {
        return Err("El prefijo solo puede tener letras, números y guiones (hasta 15).".into());
    }
    if !(1..=MAX_EQUIPOS).contains(&c.cantidad) {
        return Err(format!("La cantidad de equipos debe ser entre 1 y {MAX_EQUIPOS}."));
    }
    for (id, nombre, prefijo) in otras {
        if id.eq_ignore_ascii_case(&c.id) {
            return Err(format!("Ya existe la sala {id} ({nombre})."));
        }
        // Misma regla del configurador: si no, no se sabria de que sala es un equipo
        let p = prefijo.to_uppercase();
        if !p.is_empty() && (p.starts_with(&c.prefijo) || c.prefijo.starts_with(&p)) {
            return Err(format!("El prefijo se confunde con el de {nombre} ({prefijo})."));
        }
    }
    Ok(c)
}

pub fn agregar(db: &Db, quien: &str, c: &Conocida) -> rusqlite::Result<()> {
    let t = db.con.unchecked_transaction()?;
    t.execute(
        "INSERT INTO salas_manuales (id, nombre, prefijo, cantidad, creada, por) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![c.id, c.nombre, c.prefijo, c.cantidad, ahora(), quien],
    )?;
    historial::anotar(&t, quien, historial::SALAS, &format!("Agregó la sala {}, {} equipos", c.nombre, c.cantidad))?;
    t.commit()
}

/// Quita una sala agregada a mano que todavia no tiene reportes. Devuelve su nombre.
pub fn quitar(db: &Db, quien: &str, id: &str) -> rusqlite::Result<Option<String>> {
    let Some(c) = conocidas(db)?.into_iter().find(|c| c.manual && c.id == id) else { return Ok(None) };
    let t = db.con.unchecked_transaction()?;
    t.execute("DELETE FROM salas_manuales WHERE id = ?1", params![id])?;
    t.execute("DELETE FROM distribuciones WHERE sala_id = ?1", params![id])?;
    historial::anotar(&t, quien, historial::SALAS, &format!("Quitó la sala {}", c.nombre))?;
    t.commit()?;
    Ok(Some(c.nombre))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{ingesta, vista};
    use serde_json::Value;

    fn db() -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("labsetup-salas-{}", rand::random::<u64>()));
        (Db::abrir(&dir).unwrap(), dir)
    }

    fn reporte(db: &Db, run: &str, revision: i64, equipo: &str, hace_min: i64) {
        let mut v: Value = serde_json::from_str(include_str!("../../ejemplos/reporte.ejemplo.json")).unwrap();
        v["runId"] = run.into();
        v["revision"] = revision.into();
        v["equipo"] = equipo.into();
        v["fin"] = (chrono::Utc::now() - chrono::Duration::minutes(hace_min)).to_rfc3339().into();
        ingesta::reporte(db, &v, None, "api").unwrap();
    }

    /// Hace como si todo lo recibido hasta ahora hubiera llegado hace una hora.
    fn envejecer(db: &Db) {
        let t = (chrono::Utc::now() - chrono::Duration::hours(1)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        db.con.execute("UPDATE reportes SET recibido = ?1", params![t]).unwrap();
    }

    fn sala(db: &Db) -> vista::SalaVista {
        let v = vista::salas(&db.visibles().unwrap(), &conocidas(db).unwrap(), 120);
        v.into_iter().find(|s| s.id == "101").unwrap()
    }

    #[test]
    fn ronda_nueva_deja_la_sala_en_cero() {
        let (db, dir) = db();
        reporte(&db, "a", 1, "SEDWSA01LC0105", 60);
        reporte(&db, "b", 1, "SEDWSA01LC0106", 60);
        envejecer(&db);
        assert_eq!((sala(&db).total, sala(&db).n_sin_datos), (30, 28));
        let id = nueva_ronda(&db, "ana", "101", "Laboratorio 101").unwrap();
        let s = sala(&db);
        assert_eq!((s.total, s.n_sin_datos, s.situacion, s.nombre.as_str()), (30, 30, "Sin empezar", "Laboratorio 101"));
        assert_eq!(db.ejecuciones().unwrap().len(), 2);
        // Una revision que llega despues, de una ejecucion de antes, sigue siendo de la ronda anterior
        reporte(&db, "a", 2, "SEDWSA01LC0105", 60);
        assert_eq!(sala(&db).n_sin_datos, 30);
        // Un registro viejo subido despues tampoco cuenta; uno nuevo si, aunque el reloj del PC este atrasado
        reporte(&db, "c", 1, "SEDWSA01LC0107", 60 * 24 * 3);
        assert_eq!(sala(&db).n_sin_datos, 30);
        reporte(&db, "d", 1, "SEDWSA01LC0105", 60 * 3);
        assert_eq!((sala(&db).n_sin_datos, sala(&db).pcs.len()), (29, 1));
        assert!(deshacer_ronda(&db, "ana", id).unwrap().is_ok());
        assert_eq!(sala(&db).pcs.len(), 3);
        assert!(deshacer_ronda(&db, "ana", id).unwrap().is_err());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn sala_agregada_a_mano() {
        let (db, dir) = db();
        let c = |id: &str, prefijo: &str| Conocida { id: id.into(), nombre: " Laboratorio  102 ".into(), prefijo: prefijo.into(), cantidad: 20, manual: true };
        let nueva = validar(c("102", "sedwsa01lc02"), &[]).unwrap();
        assert_eq!((nueva.nombre.as_str(), nueva.prefijo.as_str()), ("Laboratorio 102", "SEDWSA01LC02"));
        agregar(&db, "ana", &nueva).unwrap();
        let v = vista::salas(&[], &conocidas(&db).unwrap(), 120);
        assert_eq!((v[0].total, v[0].pct, v[0].situacion, v[0].mapa), (20, 0, "Sin empezar", 20));
        // Con el primer reporte mandan los datos del reporte, y ya no se puede quitar
        reporte(&db, "a", 1, "SEDWSA01LC0105", 1);
        db.con.execute("UPDATE reportes SET sala_id = '102'", []).unwrap();
        let v = vista::salas(&db.visibles().unwrap(), &conocidas(&db).unwrap(), 120);
        assert_eq!((v.len(), v[0].total), (1, 30));
        assert!(quitar(&db, "ana", "102").unwrap().is_none());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn quitar_sala_sin_reportes() {
        let (db, dir) = db();
        let c = Conocida { id: "103".into(), nombre: "Lab".into(), prefijo: "XLC03".into(), cantidad: 5, manual: true };
        agregar(&db, "ana", &c).unwrap();
        assert_eq!(quitar(&db, "ana", "103").unwrap().as_deref(), Some("Lab"));
        assert!(conocidas(&db).unwrap().is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn datos_no_validos() {
        let c = |id: &str, prefijo: &str, cantidad| Conocida { id: id.into(), nombre: "Lab".into(), prefijo: prefijo.into(), cantidad, manual: true };
        let otras = vec![("101".to_string(), "Lab 101".to_string(), "SEDWSA01LC01".to_string())];
        assert!(validar(c("101", "OTRO", 5), &otras).unwrap_err().contains("Ya existe"));
        assert!(validar(c("102", "SEDWSA01LC0", 5), &otras).unwrap_err().contains("se confunde"));
        assert!(validar(c("102", "SEDWSA01LC01A", 5), &otras).is_err());
        assert!(validar(c("10 2", "SEDWSA01LC02", 5), &otras).is_err());
        assert!(validar(c("102", "SEDWSA01LC02", 0), &otras).is_err() && validar(c("102", "SEDWSA01LC02", 401), &otras).is_err());
        assert!(validar(c("102", "SEDWSA01LC02", 400), &otras).is_ok());
    }
}
