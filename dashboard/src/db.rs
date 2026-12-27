//! Base de datos SQLite (`<datos>/labsetup.db`) y logs en disco (`<datos>/logs/ab/<sha256>.log`).
//! Los reportes solo se insertan: nada se sobrescribe. La retencion borra el archivo del log y lo marca como
//! borrado. Se editan la distribucion de cada sala, los usuarios y lo que va en el pendrive (claves.rs, almacen.rs).

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

use crate::distribucion::Distribucion;
use crate::historial;
use crate::reporte::Reporte;

pub struct Db {
    pub con: Connection,
    pub dir_logs: PathBuf,
    /// Contenido cifrado de los archivos del pendrive (ver almacen.rs).
    pub dir_archivos: PathBuf,
}

/// Una fila de `reportes` (una revision de una ejecucion).
#[derive(Clone, Debug)]
pub struct Fila {
    pub run_id: String,
    pub revision: i64,
    pub contenido: String,
    pub recibido: String,
    pub origen: String,
    pub equipo: String,
    pub equipo_anterior: String,
    pub serie: String,
    pub sala_id: String,
    pub sala_nombre: String,
    pub sala_prefijo: String,
    pub sala_cantidad: i64,
    pub tecnico: String,
    pub fase: String,
    pub tipo_equipo: String,
    pub resultado: String,
    pub errores: i64,
    pub avisos: i64,
    pub inicio: String,
    pub fin: String,
    pub momento: String,
    pub version: String,
    pub log_archivo: String,
    pub log_bytes: i64,
    pub log_sha256: String,
    /// Estado del log: None = no se ha recibido; Some(None) = guardado; Some(Some(fecha)) = borrado por retencion.
    pub log_estado: Option<Option<String>>,
    /// Revisiones recibidas de esta ejecucion.
    pub revisiones: i64,
}

const ESQUEMA: &str = r#"
CREATE TABLE IF NOT EXISTS reportes (
    id              INTEGER PRIMARY KEY,
    run_id          TEXT NOT NULL,
    revision        INTEGER NOT NULL,
    contenido       TEXT NOT NULL,
    hash_contenido  TEXT NOT NULL,
    recibido        TEXT NOT NULL,
    origen          TEXT NOT NULL,
    equipo          TEXT NOT NULL,
    equipo_anterior TEXT NOT NULL,
    serie           TEXT NOT NULL,
    sala_id         TEXT NOT NULL,
    sala_nombre     TEXT NOT NULL,
    sala_prefijo    TEXT NOT NULL,
    sala_cantidad   INTEGER NOT NULL,
    tecnico         TEXT NOT NULL,
    fase            TEXT NOT NULL,
    tipo_equipo     TEXT NOT NULL,
    resultado       TEXT NOT NULL,
    errores         INTEGER NOT NULL,
    avisos          INTEGER NOT NULL,
    inicio          TEXT NOT NULL,
    fin             TEXT NOT NULL,
    momento         TEXT NOT NULL,
    version         TEXT NOT NULL,
    log_archivo     TEXT NOT NULL,
    log_bytes       INTEGER NOT NULL,
    log_sha256      TEXT NOT NULL,
    UNIQUE (run_id, revision)
);
CREATE INDEX IF NOT EXISTS ix_reportes_equipo ON reportes (equipo);
CREATE INDEX IF NOT EXISTS ix_reportes_log ON reportes (log_sha256);
CREATE TABLE IF NOT EXISTS logs (
    sha256   TEXT PRIMARY KEY,
    bytes    INTEGER NOT NULL,
    recibido TEXT NOT NULL,
    borrado  TEXT
);
CREATE TABLE IF NOT EXISTS distribuciones (
    sala_id TEXT PRIMARY KEY,
    datos   TEXT NOT NULL,
    editado TEXT NOT NULL,
    por     TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS usuarios (
    correo    TEXT PRIMARY KEY,
    admin     INTEGER NOT NULL,
    bloqueado INTEGER NOT NULL,
    primero   TEXT NOT NULL,
    ultimo    TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS nombres (
    correo TEXT PRIMARY KEY,
    nombre TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS ocultos (
    equipo TEXT PRIMARY KEY,
    cuando TEXT NOT NULL,
    por    TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS alertas_descartadas (
    clave  TEXT PRIMARY KEY,
    cuando TEXT NOT NULL,
    por    TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS ajustes (
    clave TEXT PRIMARY KEY,
    valor TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS salas_manuales (
    id       TEXT PRIMARY KEY,
    nombre   TEXT NOT NULL,
    prefijo  TEXT NOT NULL,
    cantidad INTEGER NOT NULL,
    creada   TEXT NOT NULL,
    por      TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS rondas (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    sala_id TEXT NOT NULL,
    desde   TEXT NOT NULL,
    limite  TEXT NOT NULL,
    por     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_rondas_sala ON rondas (sala_id);
CREATE TABLE IF NOT EXISTS historial (
    id      INTEGER PRIMARY KEY,
    cuando  TEXT NOT NULL,
    quien   TEXT NOT NULL,
    seccion TEXT NOT NULL,
    que     TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS claves (
    id      INTEGER PRIMARY KEY,
    tipo    TEXT NOT NULL,
    grupo   TEXT NOT NULL,
    nombre  TEXT NOT NULL,
    valor   BLOB NOT NULL,
    vacia   INTEGER NOT NULL,
    editado TEXT NOT NULL,
    por     TEXT NOT NULL,
    UNIQUE (tipo, grupo, nombre)
);
CREATE TABLE IF NOT EXISTS archivos (
    ruta   TEXT PRIMARY KEY COLLATE NOCASE,
    id     TEXT NOT NULL UNIQUE,
    bytes  INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    huella TEXT NOT NULL,
    subido TEXT NOT NULL,
    por    TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS config_salas (
    id      TEXT PRIMARY KEY COLLATE NOCASE,
    datos   TEXT NOT NULL,
    editado TEXT NOT NULL,
    por     TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS config_programas (
    id      TEXT PRIMARY KEY,
    datos   TEXT NOT NULL,
    editado TEXT NOT NULL,
    por     TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS subidas (
    id        TEXT PRIMARY KEY,
    ruta      TEXT NOT NULL UNIQUE COLLATE NOCASE,
    bytes     INTEGER NOT NULL,
    huella    TEXT NOT NULL,
    recibidos INTEGER NOT NULL,
    ultimo    TEXT NOT NULL,
    por       TEXT NOT NULL
);
"#;

/// Ultima revision de cada ejecucion, con el estado de su log y cuantas revisiones tiene.
const SELECT_EJECUCIONES: &str = r#"
SELECT r.run_id, r.revision, r.contenido, r.recibido, r.origen, r.equipo, r.equipo_anterior, r.serie,
       r.sala_id, r.sala_nombre, r.sala_prefijo, r.sala_cantidad, r.tecnico, r.fase, r.tipo_equipo,
       r.resultado, r.errores, r.avisos, r.inicio, r.fin, r.momento, r.version,
       r.log_archivo, r.log_bytes, r.log_sha256,
       l.sha256 IS NOT NULL, l.borrado,
       (SELECT COUNT(*) FROM reportes x WHERE x.run_id = r.run_id)
FROM reportes r
LEFT JOIN logs l ON l.sha256 = r.log_sha256
WHERE r.revision = (SELECT MAX(revision) FROM reportes x WHERE x.run_id = r.run_id)
"#;

const SIN_OCULTOS: &str = "AND r.equipo NOT IN (SELECT equipo FROM ocultos)";

/// Fuera lo que llego por primera vez antes de la ronda (las revisiones siguen a su ejecucion) y lo que corrio
/// mucho antes aunque se haya subido despues.
const RONDA_ACTUAL: &str = "AND NOT EXISTS (SELECT 1 FROM rondas d WHERE d.sala_id = r.sala_id
    AND (r.momento < d.limite OR (SELECT MIN(x.recibido) FROM reportes x WHERE x.run_id = r.run_id) < d.desde))";

fn fila(f: &rusqlite::Row) -> rusqlite::Result<Fila> {
    let tiene_log: bool = f.get(25)?;
    let borrado: Option<String> = f.get(26)?;
    Ok(Fila {
        run_id: f.get(0)?,
        revision: f.get(1)?,
        contenido: f.get(2)?,
        recibido: f.get(3)?,
        origen: f.get(4)?,
        equipo: f.get(5)?,
        equipo_anterior: f.get(6)?,
        serie: f.get(7)?,
        sala_id: f.get(8)?,
        sala_nombre: f.get(9)?,
        sala_prefijo: f.get(10)?,
        sala_cantidad: f.get(11)?,
        tecnico: f.get(12)?,
        fase: f.get(13)?,
        tipo_equipo: f.get(14)?,
        resultado: f.get(15)?,
        errores: f.get(16)?,
        avisos: f.get(17)?,
        inicio: f.get(18)?,
        fin: f.get(19)?,
        momento: f.get(20)?,
        version: f.get(21)?,
        log_archivo: f.get(22)?,
        log_bytes: f.get(23)?,
        log_sha256: f.get(24)?,
        log_estado: if tiene_log { Some(borrado) } else { None },
        revisiones: f.get(27)?,
    })
}

pub fn ahora() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Momento para ordenar las ejecuciones: el fin, si no el inicio, si no la recepcion (todo en UTC).
fn momento(r: &Reporte, recibido: &str) -> String {
    for t in [&r.fin, &r.inicio] {
        if let Ok(d) = chrono::DateTime::parse_from_rfc3339(t) {
            return d.with_timezone(&chrono::Utc).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        }
    }
    recibido.to_string()
}

impl Db {
    pub fn abrir(datos: &Path) -> Result<Db, String> {
        let dir_logs = datos.join("logs");
        let dir_archivos = datos.join("archivos");
        for d in [&dir_logs, &dir_archivos] {
            std::fs::create_dir_all(d).map_err(|e| format!("No se pudo crear {}: {e}", d.display()))?;
        }
        let ruta = datos.join("labsetup.db");
        let con = Connection::open(&ruta).map_err(|e| format!("No se pudo abrir {}: {e}", ruta.display()))?;
        con.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")
            .and_then(|_| con.execute_batch(ESQUEMA))
            .map_err(|e| format!("No se pudo preparar la base de datos: {e}"))?;
        Ok(Db { con, dir_logs, dir_archivos })
    }

    pub fn ruta_log(&self, sha: &str) -> PathBuf {
        self.dir_logs.join(&sha[..2]).join(format!("{sha}.log"))
    }

    /// Hash del contenido de un reporte ya recibido (runId + revision).
    pub fn hash_reporte(&self, run_id: &str, revision: i64) -> rusqlite::Result<Option<String>> {
        self.con
            .query_row("SELECT hash_contenido FROM reportes WHERE run_id = ?1 AND revision = ?2", params![run_id, revision], |f| f.get(0))
            .optional()
    }

    pub fn insertar_reporte(&self, r: &Reporte, contenido: &str, hash: &str, origen: &str) -> rusqlite::Result<()> {
        let recibido = ahora();
        let (sid, snombre, sprefijo, scant) = match &r.sala {
            Some(s) => (s.id.as_str(), s.nombre.as_str(), s.prefijo.as_str(), s.cantidad),
            None => ("", "", "", 0),
        };
        self.con.execute(
            "INSERT INTO reportes (run_id, revision, contenido, hash_contenido, recibido, origen, equipo, equipo_anterior,
                serie, sala_id, sala_nombre, sala_prefijo, sala_cantidad, tecnico, fase, tipo_equipo, resultado, errores,
                avisos, inicio, fin, momento, version, log_archivo, log_bytes, log_sha256)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)",
            params![
                r.run_id, r.revision, contenido, hash, recibido, origen, r.equipo.to_uppercase(), r.equipo_anterior, r.serie,
                sid, snombre, sprefijo, scant, r.tecnico, r.fase, r.tipo_equipo, r.resultado, r.errores, r.avisos,
                r.inicio, r.fin, momento(r, &recibido), r.version, r.log_archivo, r.log_bytes, r.log_sha256
            ],
        )?;
        Ok(())
    }

    /// None = no se ha recibido; Some(None) = guardado; Some(Some(fecha)) = borrado por retencion.
    pub fn estado_log(&self, sha: &str) -> rusqlite::Result<Option<Option<String>>> {
        self.con.query_row("SELECT borrado FROM logs WHERE sha256 = ?1", params![sha], |f| f.get(0)).optional()
    }

    /// Guarda el log en disco (si no estaba) y lo registra.
    pub fn guardar_log(&self, sha: &str, datos: &[u8]) -> Result<(), String> {
        let ruta = self.ruta_log(sha);
        if !ruta.exists() {
            let dir = ruta.parent().unwrap();
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            let tmp = dir.join(format!("{sha}.tmp"));
            std::fs::write(&tmp, datos).and_then(|_| std::fs::rename(&tmp, &ruta)).map_err(|e| format!("No se pudo guardar el log: {e}"))?;
        }
        self.con
            .execute("INSERT OR IGNORE INTO logs (sha256, bytes, recibido) VALUES (?1, ?2, ?3)", params![sha, datos.len() as i64, ahora()])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Ejecucion (ultima revision) que usa este log, para saber si un .log suelto corresponde a algo.
    pub fn ejecucion_de_log(&self, sha: &str) -> rusqlite::Result<Option<(String, String)>> {
        self.con
            .query_row("SELECT equipo, fase FROM reportes WHERE log_sha256 = ?1 ORDER BY id DESC LIMIT 1", params![sha], |f| {
                Ok((f.get(0)?, f.get(1)?))
            })
            .optional()
    }

    pub fn ejecuciones(&self) -> rusqlite::Result<Vec<Fila>> {
        let mut st = self.con.prepare_cached(&format!("{SELECT_EJECUCIONES} ORDER BY r.momento DESC, r.id DESC"))?;
        let v = st.query_map([], fila)?.collect();
        v
    }

    /// Las ejecuciones de los equipos que no estan ocultos, de todas las rondas.
    pub fn sin_ocultos(&self) -> rusqlite::Result<Vec<Fila>> {
        let mut st = self.con.prepare_cached(&format!("{SELECT_EJECUCIONES} {SIN_OCULTOS} ORDER BY r.momento DESC, r.id DESC"))?;
        let v = st.query_map([], fila)?.collect();
        v
    }

    /// Lo que cuenta en las salas: sin los equipos ocultos y solo de la ronda actual de cada sala.
    pub fn visibles(&self) -> rusqlite::Result<Vec<Fila>> {
        let mut st = self.con.prepare_cached(&format!("{SELECT_EJECUCIONES} {SIN_OCULTOS} {RONDA_ACTUAL} ORDER BY r.momento DESC, r.id DESC"))?;
        let v = st.query_map([], fila)?.collect();
        v
    }

    pub fn ejecuciones_de_equipo(&self, equipo: &str) -> rusqlite::Result<Vec<Fila>> {
        let mut st = self.con.prepare_cached(&format!("{SELECT_EJECUCIONES} AND r.equipo = ?1 ORDER BY r.momento DESC, r.id DESC"))?;
        let v = st.query_map(params![equipo], fila)?.collect();
        v
    }

    /// Todas las revisiones de una ejecucion (para ver las anteriores).
    pub fn revisiones(&self, run_id: &str) -> rusqlite::Result<Vec<(i64, String, String)>> {
        let mut st = self.con.prepare_cached("SELECT revision, recibido, resultado FROM reportes WHERE run_id = ?1 ORDER BY revision")?;
        let v = st.query_map(params![run_id], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)))?.collect();
        v
    }

    /// Nombre de archivo con que se descarga un log.
    pub fn nombre_log(&self, sha: &str) -> rusqlite::Result<Option<String>> {
        self.con
            .query_row("SELECT log_archivo FROM reportes WHERE log_sha256 = ?1 ORDER BY id DESC LIMIT 1", params![sha], |f| f.get(0))
            .optional()
    }

    /// Distribucion guardada de una sala. Si lo guardado no se entiende, es como si no hubiera.
    pub fn distribucion(&self, sala_id: &str) -> rusqlite::Result<Option<Distribucion>> {
        let datos: Option<String> =
            self.con.query_row("SELECT datos FROM distribuciones WHERE sala_id = ?1", params![sala_id], |f| f.get(0)).optional()?;
        Ok(datos.and_then(|d| serde_json::from_str(&d).ok()))
    }

    /// Todas las distribuciones guardadas, por sala.
    pub fn distribuciones(&self) -> rusqlite::Result<std::collections::HashMap<String, Distribucion>> {
        let mut st = self.con.prepare_cached("SELECT sala_id, datos FROM distribuciones")?;
        let v = st.query_map([], |f| Ok((f.get::<_, String>(0)?, f.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v.into_iter().filter_map(|(s, d)| Some((s, serde_json::from_str(&d).ok()?))).collect())
    }

    pub fn guardar_distribucion(&self, sala_id: &str, sala: &str, d: &Distribucion, por: &str) -> rusqlite::Result<()> {
        let t = self.con.unchecked_transaction()?;
        t.execute(
            "INSERT INTO distribuciones (sala_id, datos, editado, por) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (sala_id) DO UPDATE SET datos = excluded.datos, editado = excluded.editado, por = excluded.por",
            params![sala_id, serde_json::to_string(d).unwrap_or_default(), ahora(), por],
        )?;
        historial::anotar(&t, por, historial::SALAS, &format!("Editó la distribución de {sala}: {}", d.resumen()))?;
        t.commit()
    }

    /// Borra del disco los logs recibidos antes de `limite` y los marca como borrados. Devuelve cuantos.
    pub fn aplicar_retencion(&self, limite: &str) -> rusqlite::Result<usize> {
        let viejos: Vec<String> = {
            let mut st = self.con.prepare("SELECT sha256 FROM logs WHERE borrado IS NULL AND recibido < ?1")?;
            let v = st.query_map(params![limite], |f| f.get(0))?.collect::<Result<_, _>>()?;
            v
        };
        self.borrar_logs(&viejos, None)?;
        Ok(viejos.len())
    }

    /// Marca los logs como borrados y quita sus archivos. `anotar`: quien y que, para el historial.
    pub fn borrar_logs(&self, shas: &[String], anotar: Option<(&str, &str)>) -> rusqlite::Result<()> {
        let hoy = ahora();
        let t = self.con.unchecked_transaction()?;
        for sha in shas {
            t.execute("UPDATE logs SET borrado = ?1 WHERE sha256 = ?2", params![hoy, sha])?;
        }
        if let Some((quien, que)) = anotar {
            historial::anotar(&t, quien, historial::ARCHIVOS, que)?;
        }
        t.commit()?;
        for sha in shas {
            let _ = std::fs::remove_file(self.ruta_log(sha));
        }
        Ok(())
    }
}
