//! Historial de cambios: quien hizo que. Solo se agrega; el dashboard no tiene como editarlo ni borrarlo.

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::{ahora, Db};

pub const USUARIOS: &str = "Usuarios";
pub const SALAS: &str = "Salas";
pub const ARCHIVOS: &str = "Archivos";
pub const EQUIPOS: &str = "Equipos";
pub const SECCIONES: [&str; 4] = [USUARIOS, EQUIPOS, SALAS, ARCHIVOS];

pub struct Anotacion {
    pub cuando: String,
    pub quien: String,
    pub seccion: String,
    pub que: String,
}

pub fn anotar(con: &Connection, quien: &str, seccion: &str, que: &str) -> rusqlite::Result<()> {
    con.execute("INSERT INTO historial (cuando, quien, seccion, que) VALUES (?1, ?2, ?3, ?4)", params![ahora(), quien, seccion, que])?;
    Ok(())
}

/// Lo mas reciente primero. Filtros vacios = todo.
pub fn lista(db: &Db, quien: &str, seccion: &str, limite: i64) -> rusqlite::Result<Vec<Anotacion>> {
    let mut st = db.con.prepare_cached(
        "SELECT cuando, quien, seccion, que FROM historial
         WHERE (?1 = '' OR quien = ?1) AND (?2 = '' OR seccion = ?2) ORDER BY id DESC LIMIT ?3",
    )?;
    let v = st.query_map(params![quien, seccion, limite], |f| Ok(Anotacion { cuando: f.get(0)?, quien: f.get(1)?, seccion: f.get(2)?, que: f.get(3)? }))?.collect();
    v
}

/// La vez mas reciente que se hizo algo.
pub fn ultimo(db: &Db, que: &str) -> rusqlite::Result<Option<Anotacion>> {
    db.con
        .query_row("SELECT cuando, quien, seccion, que FROM historial WHERE que = ?1 ORDER BY id DESC LIMIT 1", params![que], |f| {
            Ok(Anotacion { cuando: f.get(0)?, quien: f.get(1)?, seccion: f.get(2)?, que: f.get(3)? })
        })
        .optional()
}

pub fn personas(db: &Db) -> rusqlite::Result<Vec<String>> {
    let mut st = db.con.prepare_cached("SELECT DISTINCT quien FROM historial WHERE quien <> '' ORDER BY quien")?;
    let v = st.query_map([], |f| f.get(0))?.collect();
    v
}
