//! Archivos que van en el pendrive (instaladores y plantillas), cifrados en `<datos>/archivos/`. La base guarda su ruta
//! en el pendrive, tamano y sha256; el contenido va por bloques de 1 MB, cada uno atado a su archivo, ruta y numero.
//!
//! Se suben por trozos de 16 MB (Cloudflare limita cada envio a 100 MB, no el archivo). Lo recibido queda guardado: si
//! se corta, se sigue desde ahi. Al terminar se vuelve a leer del disco y se compara el sha256 con el del original.

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use axum::http::StatusCode;
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};

use crate::cifrado::{Cifrador, EXTRA};
use crate::db::{ahora, Db};
use crate::{config_salas, historial, programas};
use crate::vista::tamano;

pub const BLOQUE: usize = 1024 * 1024;
/// Lo que manda el navegador en cada envio.
pub const TROZO: usize = 16 * BLOQUE;
/// Espacio que siempre queda libre para la base y los registros.
pub const RESERVA: i64 = 500 * 1024 * 1024;
/// Tope por archivo (100 GB): solo evita numeros absurdos.
const MAX_BYTES: i64 = 100 * 1024 * 1024 * 1024;
/// Dias que se guarda una subida que quedo a medias.
const DIAS_A_MEDIAS: i64 = 7;

/// Por que no se acepto algo: va como JSON a la pagina.
#[derive(Debug)]
pub struct Rechazo(pub StatusCode, pub String);

impl From<rusqlite::Error> for Rechazo {
    fn from(e: rusqlite::Error) -> Rechazo {
        Rechazo(StatusCode::INTERNAL_SERVER_ERROR, format!("Error de la base de datos: {e}"))
    }
}

fn mal(m: impl Into<String>) -> Rechazo {
    Rechazo(StatusCode::UNPROCESSABLE_ENTITY, m.into())
}

fn disco(e: io::Error) -> Rechazo {
    if e.kind() == io::ErrorKind::StorageFull {
        return Rechazo(StatusCode::INSUFFICIENT_STORAGE, "El servidor se quedó sin espacio.".into());
    }
    Rechazo(StatusCode::INTERNAL_SERVER_ERROR, format!("No se pudo guardar en el servidor: {e}"))
}

#[derive(Clone, Debug)]
pub struct Archivo {
    pub ruta: String,
    /// Nombre de su contenido en `<datos>/archivos/`.
    pub id: String,
    pub bytes: i64,
    pub sha256: String,
    pub subido: String,
    /// Nombre de quien lo subio o, si no tiene, su correo.
    pub por: String,
    /// El contenido esta en el disco (falta si se restauro un respaldo sin los instaladores).
    pub presente: bool,
}

#[derive(Clone, Debug)]
pub struct Subida {
    pub id: String,
    pub ruta: String,
    pub bytes: i64,
    /// Trozos ya guardados, desde el primero.
    pub recibidos: i64,
    /// Ya estaba guardado ese mismo archivo: no hay que subirlo.
    pub lista: bool,
}

impl Subida {
    pub fn trozos(&self) -> i64 {
        (self.bytes + TROZO as i64 - 1) / TROZO as i64
    }
    pub fn porcentaje(&self) -> i64 {
        if self.trozos() == 0 { 0 } else { self.recibidos * 100 / self.trozos() }
    }
}

/// Lo que ocupa cifrado.
pub fn en_disco(bytes: i64) -> i64 {
    bytes + (bytes + BLOQUE as i64 - 1) / BLOQUE as i64 * EXTRA as i64
}

/// Ruta en el pendrive, con `/`. Solo lo que Windows acepta como nombre y siempre dentro de `programas/` o `salas/`.
pub fn ruta_valida(ruta: &str) -> Result<(), String> {
    let no = |m: &str| Err(format!("No se puede guardar «{ruta}»: {m}."));
    if ruta.chars().count() > 200 {
        return no("la ruta es demasiado larga");
    }
    let partes: Vec<&str> = ruta.split('/').collect();
    // sala.json y programa.json los escribe el dashboard: no se suben
    let bien = match partes[..] {
        ["programas", _, x, ..] => !x.eq_ignore_ascii_case("programa.json"),
        ["salas", s, "archivos", _, ..] => s.starts_with("Sala"),
        _ => false,
    };
    if !bien {
        return no("no va en ninguna carpeta del pendrive");
    }
    for p in partes {
        if p.is_empty() || p == "." || p == ".." {
            return no("la ruta no es válida");
        }
        if p.chars().any(|c| c.is_control() || r#"<>:"|?*\"#.contains(c)) || p.ends_with(['.', ' ']) || p.starts_with(' ') {
            return no("Windows no acepta ese nombre");
        }
        let base = p.split('.').next().unwrap_or("").to_uppercase();
        let numerado = |x: &str| base.len() == 4 && base.starts_with(x) && base.ends_with(|c: char| c.is_ascii_digit());
        if ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || numerado("COM") || numerado("LPT") {
            return no("Windows no acepta ese nombre");
        }
    }
    Ok(())
}

/// Bytes libres y totales del disco donde estan los datos.
pub fn espacio(datos: &Path) -> Option<(i64, i64)> {
    let e = rustix::fs::statvfs(datos).ok()?;
    let en = |bloques: u64| i64::try_from(bloques.saturating_mul(e.f_frsize)).unwrap_or(i64::MAX);
    Some((en(e.f_bavail), en(e.f_blocks)))
}

// ------------------------------------------------------------------ contenido en el disco

fn lugar(id: &str, ruta: &str, n: u64) -> String {
    format!("archivo\n{id}\n{ruta}\n{n}")
}

/// Guarda el trozo `n` en su lugar del archivo.
fn escribir_trozo(donde: &Path, c: &Cifrador, id: &str, ruta: &str, n: i64, datos: &[u8]) -> io::Result<()> {
    let primero = n as u64 * (TROZO / BLOQUE) as u64;
    let mut f = OpenOptions::new().write(true).open(donde)?;
    f.seek(SeekFrom::Start(primero * (BLOQUE + EXTRA) as u64))?;
    for (i, b) in datos.chunks(BLOQUE).enumerate() {
        f.write_all(&c.cifrar(b, &lugar(id, ruta, primero + i as u64)))?;
    }
    f.sync_data()
}

/// Lee un archivo guardado, descifrando de a un bloque. Se puede saltar a cualquier parte.
pub struct Lector {
    f: File,
    c: Cifrador,
    id: String,
    ruta: String,
    bytes: u64,
    pos: u64,
    /// Numero y contenido del ultimo bloque leido.
    bloque: (u64, Vec<u8>),
}

impl Lector {
    pub fn abrir(donde: &Path, c: &Cifrador, id: &str, ruta: &str, bytes: i64) -> io::Result<Lector> {
        Ok(Lector { f: File::open(donde)?, c: c.clone(), id: id.into(), ruta: ruta.into(), bytes: bytes as u64, pos: 0, bloque: (u64::MAX, vec![]) })
    }
    fn cargar(&mut self, n: u64) -> io::Result<()> {
        if self.bloque.0 != n {
            let largo = (self.bytes - n * BLOQUE as u64).min(BLOQUE as u64) as usize;
            let mut b = vec![0u8; largo + EXTRA];
            self.f.seek(SeekFrom::Start(n * (BLOQUE + EXTRA) as u64))?;
            self.f.read_exact(&mut b)?;
            let claro = self.c.descifrar(&b, &lugar(&self.id, &self.ruta, n)).map_err(|m| io::Error::new(io::ErrorKind::InvalidData, m))?;
            self.bloque = (n, claro);
        }
        Ok(())
    }
}

impl Read for Lector {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.bytes || b.is_empty() {
            return Ok(0);
        }
        self.cargar(self.pos / BLOQUE as u64)?;
        let desde = &self.bloque.1[(self.pos % BLOQUE as u64) as usize..];
        let n = desde.len().min(b.len());
        b[..n].copy_from_slice(&desde[..n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Lector {
    fn seek(&mut self, a: SeekFrom) -> io::Result<u64> {
        let p = match a {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.bytes.checked_add_signed(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
        };
        self.pos = p.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.pos)
    }
}

/// Lee todo el contenido, bloque por bloque.
pub fn leer(donde: &Path, c: &Cifrador, id: &str, ruta: &str, bytes: i64, mut con: impl FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
    let mut l = Lector::abrir(donde, c, id, ruta, bytes)?;
    for n in 0..(bytes as u64).div_ceil(BLOQUE as u64) {
        l.cargar(n)?;
        con(&l.bloque.1)?;
    }
    Ok(())
}

/// Una subida se atiende de a un envio a la vez. Se libera sola.
struct Turno(String);
static OCUPADAS: Mutex<Option<HashSet<String>>> = Mutex::new(None);

impl Turno {
    fn tomar(id: &str) -> Result<Turno, Rechazo> {
        let mut o = OCUPADAS.lock().unwrap_or_else(|e| e.into_inner());
        if o.get_or_insert_default().insert(id.to_string()) {
            Ok(Turno(id.to_string()))
        } else {
            Err(Rechazo(StatusCode::CONFLICT, "Ese archivo se está guardando. Espera un momento.".into()))
        }
    }
}

impl Drop for Turno {
    fn drop(&mut self) {
        if let Some(o) = OCUPADAS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            o.remove(&self.0);
        }
    }
}

// ------------------------------------------------------------------ base de datos

impl Db {
    pub fn ruta_archivo(&self, id: &str) -> PathBuf {
        self.dir_archivos.join(id)
    }

    fn borrar_contenido(&self, id: &str) {
        let _ = std::fs::remove_file(self.ruta_archivo(id));
    }
}

/// Archivos guardados cuya ruta empieza con `prefijo`, por ruta.
pub fn lista(db: &Db, prefijo: &str) -> rusqlite::Result<Vec<Archivo>> {
    let mut st = db.con.prepare_cached(
        "SELECT ruta, id, bytes, sha256, subido, COALESCE(n.nombre, por) FROM archivos LEFT JOIN nombres n ON n.correo = por
         WHERE substr(ruta, 1, length(?1)) = ?1 ORDER BY ruta",
    )?;
    let v = st
        .query_map(params![prefijo], |f| {
            let (id, bytes): (String, i64) = (f.get(1)?, f.get(2)?);
            let presente = std::fs::metadata(db.ruta_archivo(&id)).is_ok_and(|m| m.len() == en_disco(bytes) as u64);
            Ok(Archivo { ruta: f.get(0)?, id, bytes, sha256: f.get(3)?, subido: f.get(4)?, por: f.get(5)?, presente })
        })?
        .collect();
    v
}

pub fn buscar(db: &Db, ruta: &str) -> rusqlite::Result<Option<Archivo>> {
    Ok(lista(db, ruta)?.into_iter().find(|a| a.ruta == ruta))
}

/// Lo que quedo a medias.
pub fn a_medias(db: &Db) -> rusqlite::Result<Vec<Subida>> {
    let mut st = db.con.prepare_cached("SELECT id, ruta, bytes, recibidos FROM subidas ORDER BY ruta")?;
    let v = st.query_map([], |f| Ok(Subida { id: f.get(0)?, ruta: f.get(1)?, bytes: f.get(2)?, recibidos: f.get(3)?, lista: false }))?.collect();
    v
}

/// Una subida en curso. Si ya no esta, se explica.
pub fn subida(db: &Db, id: &str) -> Result<Subida, Rechazo> {
    a_medias(db)?.into_iter().find(|s| s.id == id).ok_or_else(|| Rechazo(StatusCode::NOT_FOUND, "Esa subida ya no existe. Elige el archivo de nuevo.".into()))
}

/// A que ruta va una subida, en curso o recien terminada.
pub fn ruta_de(db: &Db, id: &str) -> rusqlite::Result<Option<String>> {
    db.con.query_row("SELECT ruta FROM subidas WHERE id = ?1 UNION ALL SELECT ruta FROM archivos WHERE id = ?1", params![id], |f| f.get(0)).optional()
}

/// Lo que ocupan los archivos en el servidor.
pub fn ocupado(db: &Db) -> rusqlite::Result<i64> {
    Ok(lista(db, "")?.iter().filter(|a| a.presente).map(|a| en_disco(a.bytes)).sum::<i64>()
        + a_medias(db)?.iter().map(|s| en_disco((s.recibidos * TROZO as i64).min(s.bytes))).sum::<i64>())
}

/// Parte una subida o sigue la que quedo a medias, si es el mismo archivo. `huella`: como lo reconoce el navegador.
/// `libre`: espacio del disco (None = no se sabe).
pub fn iniciar(db: &Db, quien: &str, ruta: &str, bytes: i64, huella: &str, libre: Option<i64>) -> Result<Subida, Rechazo> {
    ruta_valida(ruta).map_err(mal)?;
    if !(0..=MAX_BYTES).contains(&bytes) {
        return Err(mal("El tamaño del archivo no es válido."));
    }
    // En una carpeta que se corto a la mitad, los que ya llegaron no se repiten
    let ya: Option<String> =
        db.con.query_row("SELECT id FROM archivos WHERE ruta = ?1 COLLATE BINARY AND bytes = ?2 AND huella = ?3", params![ruta, bytes, huella], |f| f.get(0)).optional()?;
    if let Some(id) = ya {
        if std::fs::metadata(db.ruta_archivo(&id)).is_ok_and(|m| m.len() == en_disco(bytes) as u64) {
            let s = Subida { id, ruta: ruta.into(), bytes, recibidos: 0, lista: true };
            return Ok(Subida { recibidos: s.trozos(), ..s });
        }
    }
    let previa: Option<(String, i64, String, i64)> = db
        .con
        .query_row("SELECT id, bytes, huella, recibidos FROM subidas WHERE ruta = ?1", params![ruta], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?)))
        .optional()?;
    if let Some((id, b, h, recibidos)) = previa {
        if b == bytes && h == huella && db.ruta_archivo(&id).exists() {
            return Ok(Subida { id, ruta: ruta.into(), bytes, recibidos, lista: false });
        }
        descartar(db, &id)?;
    }
    if let Some(libre) = libre {
        // Lo que falta por llegar de las otras subidas tambien va a ocupar espacio
        let comprometido: i64 = a_medias(db)?.iter().map(|s| en_disco(s.bytes) - en_disco((s.recibidos * TROZO as i64).min(s.bytes))).sum();
        let queda = (libre - RESERVA - comprometido).max(0);
        if en_disco(bytes) > queda {
            return Err(Rechazo(StatusCode::INSUFFICIENT_STORAGE, format!("No cabe: pesa {} y en el servidor quedan {} para archivos.", tamano(bytes), tamano(queda))));
        }
    }
    let id = hex::encode(rand::random::<[u8; 16]>());
    File::create(db.ruta_archivo(&id)).map_err(disco)?;
    let hoy = ahora();
    db.con.execute(
        "INSERT INTO subidas (id, ruta, bytes, huella, recibidos, ultimo, por) VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)",
        params![id, ruta, bytes, huella, hoy, quien],
    )?;
    Ok(Subida { id, ruta: ruta.into(), bytes, recibidos: 0, lista: false })
}

/// Los .exe parten con "MZ": detecta un archivo equivocado con el primer trozo, antes de subirlo entero.
fn revisar_comienzo(ruta: &str, datos: &[u8]) -> Result<(), Rechazo> {
    if ruta.to_lowercase().ends_with(".exe") && !datos.starts_with(b"MZ") {
        return Err(mal("Ese archivo no es un programa de Windows (.exe). Revisa cuál elegiste."));
    }
    Ok(())
}

/// Guarda un trozo. Devuelve cuantos van. Repetir uno ya recibido no hace dano. `con_base` toma la base solo un momento:
/// el disco se escribe con la base libre.
pub fn recibir<B: std::ops::Deref<Target = Db>>(con_base: impl Fn() -> B, id: &str, c: &Cifrador, n: i64, datos: &[u8]) -> Result<i64, Rechazo> {
    let _turno = Turno::tomar(id)?;
    let (s, donde) = {
        let db = con_base();
        (subida(&db, id)?, db.ruta_archivo(id))
    };
    if n < 0 || n >= s.trozos() || n > s.recibidos {
        return Err(Rechazo(StatusCode::CONFLICT, "Falta una parte anterior del archivo.".into()));
    }
    if datos.len() as i64 != (s.bytes - n * TROZO as i64).min(TROZO as i64) {
        return Err(mal("Llegó incompleto."));
    }
    if n == 0 {
        if let Err(e) = revisar_comienzo(&s.ruta, datos) {
            descartar(&con_base(), id)?;
            return Err(e);
        }
    }
    escribir_trozo(&donde, c, id, &s.ruta, n, datos).map_err(disco)?;
    let van = s.recibidos.max(n + 1);
    con_base().con.execute("UPDATE subidas SET recibidos = ?1, ultimo = ?2 WHERE id = ?3", params![van, ahora(), id])?;
    Ok(van)
}

/// Vuelve a leer del disco lo recibido y compara su sha256 con el del original.
pub fn comprobar(s: &Subida, donde: &Path, c: &Cifrador, sha: &str) -> Result<(), Rechazo> {
    let _turno = Turno::tomar(&s.id)?;
    if s.recibidos != s.trozos() {
        return Err(Rechazo(StatusCode::CONFLICT, "Todavía falta una parte del archivo.".into()));
    }
    let mut h = Sha256::new();
    leer(donde, c, &s.id, &s.ruta, s.bytes, |b| {
        h.update(b);
        Ok(())
    })
    .map_err(disco)?;
    if hex::encode(h.finalize()) != sha {
        return Err(mal("El archivo llegó distinto al original. Súbelo de nuevo."));
    }
    Ok(())
}

/// Deja el archivo en su ruta y borra el que habia. `anotar`: que se escribe en el historial.
pub fn publicar(db: &Db, quien: &str, s: &Subida, sha: &str, anotar: Option<&str>) -> rusqlite::Result<()> {
    let t = db.con.unchecked_transaction()?;
    let viejo: Option<String> = t.query_row("SELECT id FROM archivos WHERE ruta = ?1", params![s.ruta], |f| f.get(0)).optional()?;
    let huella: Option<String> = t.query_row("SELECT huella FROM subidas WHERE id = ?1", params![s.id], |f| f.get(0)).optional()?;
    let Some(huella) = huella else { return Ok(()) }; // otra vez el mismo aviso de termino
    t.execute("DELETE FROM subidas WHERE id = ?1", params![s.id])?;
    t.execute("DELETE FROM archivos WHERE ruta = ?1", params![s.ruta])?;
    t.execute(
        "INSERT INTO archivos (ruta, id, bytes, sha256, huella, subido, por) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![s.ruta, s.id, s.bytes, sha, huella, ahora(), quien],
    )?;
    if let Some(que) = anotar {
        historial::anotar(&t, quien, historial::KIT, que)?;
    }
    t.commit()?;
    if let Some(v) = viejo {
        db.borrar_contenido(&v);
    }
    Ok(())
}

/// Bota una subida a medias.
pub fn descartar(db: &Db, id: &str) -> rusqlite::Result<()> {
    if db.con.execute("DELETE FROM subidas WHERE id = ?1", params![id])? > 0 {
        db.borrar_contenido(id);
    }
    Ok(())
}

/// Quita un archivo. Falso si no estaba.
pub fn quitar(db: &Db, quien: &str, ruta: &str, anotar: &str) -> rusqlite::Result<bool> {
    let Some(a) = buscar(db, ruta)? else { return Ok(false) };
    let t = db.con.unchecked_transaction()?;
    t.execute("DELETE FROM archivos WHERE id = ?1", params![a.id])?;
    historial::anotar(&t, quien, historial::KIT, anotar)?;
    t.commit()?;
    db.borrar_contenido(&a.id);
    Ok(true)
}

fn borrar(db: &Db, a: &Archivo) -> rusqlite::Result<()> {
    db.con.execute("DELETE FROM archivos WHERE id = ?1", params![a.id])?;
    db.borrar_contenido(&a.id);
    Ok(())
}

/// Quita los archivos de una carpeta, salvo `menos` (rutas completas). Tambien lo que quedo a medias ahi.
pub fn quitar_carpeta(db: &Db, carpeta: &str, menos: &[String]) -> rusqlite::Result<()> {
    for a in lista(db, carpeta)?.into_iter().filter(|a| !menos.contains(&a.ruta)) {
        borrar(db, &a)?;
    }
    for s in a_medias(db)?.into_iter().filter(|s| s.ruta.starts_with(carpeta) && !menos.contains(&s.ruta)) {
        descartar(db, &s.id)?;
    }
    Ok(())
}

/// Archivos de programas o salas que nunca se terminaron de guardar (se subieron y se cerro la pagina).
fn sin_dueno(db: &Db, limite: &str) -> rusqlite::Result<Vec<Archivo>> {
    let programas: HashSet<String> = programas::lista(db)?.into_iter().map(|p| p.id).collect();
    let salas: HashSet<String> = config_salas::lista(db)?.into_iter().map(|s| s.id.to_lowercase()).collect();
    Ok(lista(db, "")?
        .into_iter()
        .filter(|a| a.subido.as_str() < limite)
        .filter(|a| match a.ruta.split('/').collect::<Vec<_>>()[..] {
            ["programas", id, ..] => !programas::RESERVADOS.contains(&id) && !programas.contains(id),
            ["salas", c, ..] => !salas.contains(&c.trim_start_matches("Sala").to_lowercase()),
            _ => false,
        })
        .collect())
}

/// Bota las subidas abandonadas y los archivos que nadie usa.
pub fn limpiar(db: &Db) -> rusqlite::Result<usize> {
    let limite = (chrono::Utc::now() - chrono::Duration::days(DIAS_A_MEDIAS)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let ids: Vec<String> = {
        let mut st = db.con.prepare("SELECT id FROM subidas WHERE ultimo < ?1")?;
        let v = st.query_map(params![limite], |f| f.get(0))?.collect::<Result<_, _>>()?;
        v
    };
    for id in &ids {
        descartar(db, id)?;
    }
    let sueltos = sin_dueno(db, &limite)?;
    for a in &sueltos {
        borrar(db, a)?;
    }
    Ok(ids.len() + sueltos.len())
}

/// Al arrancar: borra contenido que ya nadie usa (quedo de un corte entre dos pasos) y registros de subidas sin contenido.
pub fn ordenar(db: &Db) -> rusqlite::Result<()> {
    let mut usados: HashSet<String> = lista(db, "")?.into_iter().map(|a| a.id).collect();
    for s in a_medias(db)? {
        if db.ruta_archivo(&s.id).exists() {
            usados.insert(s.id);
        } else {
            descartar(db, &s.id)?;
        }
    }
    for e in std::fs::read_dir(&db.dir_archivos).into_iter().flatten().flatten() {
        if !usados.contains(e.file_name().to_string_lossy().as_ref()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    Ok(())
}

#[cfg(test)]
pub mod pruebas {
    use super::*;
    use crate::cifrado::pruebas::llave;
    use crate::reporte::sha256_hex;

    pub fn base(nombre: &str) -> (PathBuf, Db, Cifrador) {
        let dir = std::env::temp_dir().join(format!("labsetup-{nombre}-{}", rand::random::<u64>()));
        let db = Db::abrir(&dir).unwrap();
        (dir, db, Cifrador::nuevo(&llave("a")))
    }

    fn mandar(db: &Db, c: &Cifrador, s: &Subida, n: i64, datos: &[u8]) -> Result<i64, Rechazo> {
        recibir(|| db, &s.id, c, n, datos)
    }

    pub fn subir(db: &Db, c: &Cifrador, ruta: &str, datos: &[u8]) -> Result<(), Rechazo> {
        let s = iniciar(db, "ana@ejemplo.local", ruta, datos.len() as i64, "h", None)?;
        for (n, t) in datos.chunks(TROZO).enumerate().skip(s.recibidos as usize) {
            mandar(db, c, &s, n as i64, t)?;
        }
        let s = subida(db, &s.id)?;
        comprobar(&s, &db.ruta_archivo(&s.id), c, &sha256_hex(datos))?;
        publicar(db, "ana@ejemplo.local", &s, &sha256_hex(datos), None)?;
        Ok(())
    }

    fn bajar(db: &Db, c: &Cifrador, ruta: &str) -> io::Result<Vec<u8>> {
        let a = buscar(db, ruta).unwrap().unwrap();
        let mut v = Vec::new();
        leer(&db.ruta_archivo(&a.id), c, &a.id, &a.ruta, a.bytes, |b| {
            v.extend_from_slice(b);
            Ok(())
        })?;
        Ok(v)
    }

    fn datos(largo: usize) -> Vec<u8> {
        let mut v: Vec<u8> = (0..largo).map(|i| (i * 31 / 7 + i / 4096) as u8).collect();
        v[..2].copy_from_slice(b"MZ");
        v
    }

    #[test]
    fn sube_baja_y_reemplaza() {
        let (dir, db, c) = base("almacen");
        let ruta = "programas/netsupport/Setup.exe";
        for largo in [2, BLOQUE - 1, BLOQUE, BLOQUE + 1, TROZO, TROZO + BLOQUE + 5] {
            let d = datos(largo);
            subir(&db, &c, ruta, &d).unwrap();
            assert!(bajar(&db, &c, ruta).unwrap() == d, "{largo}");
            assert_eq!(std::fs::read_dir(&db.dir_archivos).unwrap().count(), 1, "el anterior se borra");
            let a = buscar(&db, ruta).unwrap().unwrap();
            assert!(a.presente);
            assert!(std::fs::read(db.ruta_archivo(&a.id)).unwrap().windows(2).take(40).all(|w| w != b"MZ"), "va cifrado");
        }
        subir(&db, &c, "programas/visor/vacio.txt", b"").unwrap();
        assert_eq!(bajar(&db, &c, "programas/visor/vacio.txt").unwrap(), b"");
        // Saltando a cualquier parte
        let d = datos(2 * BLOQUE + 10);
        subir(&db, &c, "programas/visor/v.exe", &d).unwrap();
        let a = buscar(&db, "programas/visor/v.exe").unwrap().unwrap();
        let mut l = Lector::abrir(&db.ruta_archivo(&a.id), &c, &a.id, &a.ruta, a.bytes).unwrap();
        for (desde, largo) in [(BLOQUE - 3, 6), (0, 4), (2 * BLOQUE + 5, 5), (BLOQUE, BLOQUE + 10)] {
            let mut b = vec![0; largo];
            l.seek(SeekFrom::Start(desde as u64)).unwrap();
            l.read_exact(&mut b).unwrap();
            assert!(b == d[desde..desde + largo]);
        }
        quitar_carpeta(&db, "programas/visor/", &["programas/visor/vacio.txt".into()]).unwrap();
        assert_eq!(lista(&db, "programas/visor/").unwrap().len(), 1);
        // El mismo otra vez ya esta: no se sube
        assert!(iniciar(&db, "ana", "programas/visor/vacio.txt", 0, "h", None).unwrap().lista);
        assert!(!iniciar(&db, "ana", "programas/visor/vacio.txt", 0, "otra", None).unwrap().lista);
        // Lo que se subio y nunca se uso se bota a los dias
        db.con.execute("UPDATE archivos SET subido = '2020-01-01T00:00:00Z'", []).unwrap();
        limpiar(&db).unwrap();
        assert!(buscar(&db, "programas/visor/vacio.txt").unwrap().is_none());
        assert!(buscar(&db, ruta).unwrap().is_some(), "el kit base se queda");
        // Otra llave no sirve
        assert!(bajar(&db, &Cifrador::nuevo(&llave("b")), ruta).is_err());
        assert!(quitar(&db, "ana", ruta, "Quitó").unwrap());
        assert!(!quitar(&db, "ana", ruta, "Quitó").unwrap());
        assert_eq!(std::fs::read_dir(&db.dir_archivos).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn sigue_donde_quedo() {
        let (dir, db, c) = base("reanudar");
        let ruta = "programas/netsupport/Setup.exe";
        let d = datos(2 * TROZO + 100);
        let s = iniciar(&db, "ana", ruta, d.len() as i64, "h1", None).unwrap();
        assert_eq!(s.trozos(), 3);
        assert_eq!(mandar(&db, &c, &s, 1, &d[TROZO..2 * TROZO]).unwrap_err().0, StatusCode::CONFLICT, "no se salta trozos");
        assert_eq!(mandar(&db, &c, &s, 0, &d[..TROZO]).unwrap(), 1);
        assert_eq!(mandar(&db, &c, &s, 0, &d[..TROZO]).unwrap(), 1, "repetir no molesta");
        assert_eq!(mandar(&db, &c, &s, 1, &d[..10]).unwrap_err().0, StatusCode::UNPROCESSABLE_ENTITY, "incompleto");
        let otra = iniciar(&db, "ana", ruta, d.len() as i64, "h1", None).unwrap();
        assert_eq!((otra.id.as_str(), otra.recibidos), (s.id.as_str(), 1));
        let x = subida(&db, &s.id).unwrap();
        assert_eq!(comprobar(&x, &db.ruta_archivo(&s.id), &c, "x").unwrap_err().0, StatusCode::CONFLICT, "falta una parte");
        // Al reiniciar el servidor se conserva
        ordenar(&db).unwrap();
        assert_eq!(limpiar(&db).unwrap(), 0);
        assert_eq!(mandar(&db, &c, &s, 1, &d[TROZO..2 * TROZO]).unwrap(), 2);
        assert_eq!(mandar(&db, &c, &s, 2, &d[2 * TROZO..]).unwrap(), 3);
        let x = subida(&db, &s.id).unwrap();
        assert!(comprobar(&x, &db.ruta_archivo(&s.id), &c, &sha256_hex(b"otro")).unwrap_err().1.contains("distinto"));
        comprobar(&x, &db.ruta_archivo(&s.id), &c, &sha256_hex(&d)).unwrap();
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn otro_archivo_parte_de_cero() {
        let (dir, db, c) = base("otro");
        let ruta = "programas/netsupport/Setup.exe";
        let d = datos(TROZO + 1);
        let s = iniciar(&db, "ana", ruta, d.len() as i64, "h1", None).unwrap();
        mandar(&db, &c, &s, 0, &d[..TROZO]).unwrap();
        let s2 = iniciar(&db, "ana", ruta, d.len() as i64, "h2", None).unwrap();
        assert_ne!(s.id, s2.id);
        assert_eq!(s2.recibidos, 0);
        assert!(!db.ruta_archivo(&s.id).exists());
        assert_eq!(mandar(&db, &c, &s, 1, &d[TROZO..]).unwrap_err().0, StatusCode::NOT_FOUND);
        // Un .exe que no lo es se rechaza con el primer trozo
        let falso = vec![b'x'; TROZO];
        assert!(mandar(&db, &c, &s2, 0, &falso).unwrap_err().1.contains("no es un programa"));
        assert!(a_medias(&db).unwrap().is_empty(), "y no queda a medias");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn detecta_un_contenido_alterado() {
        let (dir, db, c) = base("alterado");
        let ruta = "programas/netsupport/Setup.exe";
        let d = datos(3 * BLOQUE);
        subir(&db, &c, ruta, &d).unwrap();
        let a = buscar(&db, ruta).unwrap().unwrap();
        let donde = db.ruta_archivo(&a.id);
        let bueno = std::fs::read(&donde).unwrap();
        let paso = BLOQUE + EXTRA;
        // Un byte cambiado
        let mut x = bueno.clone();
        x[paso + 500] ^= 1;
        std::fs::write(&donde, &x).unwrap();
        assert!(bajar(&db, &c, ruta).is_err());
        // Dos bloques cambiados de lugar
        let x = [&bueno[paso..2 * paso], &bueno[..paso], &bueno[2 * paso..]].concat();
        std::fs::write(&donde, x).unwrap();
        assert!(bajar(&db, &c, ruta).is_err());
        // Cortado: se nota sin leerlo
        std::fs::write(&donde, &bueno[..paso]).unwrap();
        assert!(!buscar(&db, ruta).unwrap().unwrap().presente);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn no_acepta_lo_que_no_cabe() {
        let (dir, db, _) = base("espacio");
        let gb = 1024 * 1024 * 1024;
        let e = iniciar(&db, "ana", "programas/a/a.msi", 2 * gb, "h", Some(2 * gb)).unwrap_err();
        assert_eq!(e.0, StatusCode::INSUFFICIENT_STORAGE);
        assert!(e.1.contains("2,0 GB") && e.1.contains("1,5 GB"), "{}", e.1);
        iniciar(&db, "ana", "programas/a/a.msi", gb, "h", Some(2 * gb)).unwrap();
        // Lo que falta de la otra ya esta comprometido
        assert_eq!(iniciar(&db, "ana", "programas/b/b.msi", gb, "h", Some(2 * gb)).unwrap_err().0, StatusCode::INSUFFICIENT_STORAGE);
        assert!(espacio(&dir).unwrap().0 > 0);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn rutas() {
        for si in ["programas/netsupport/Setup.exe", "programas/visor/datos/Año 1.txt", "salas/Sala101/archivos/deepfreeze/DF.exe"] {
            ruta_valida(si).unwrap();
        }
        for no in ["", "Setup.exe", "config/secretos.json", "motor/modulos/x.ps1", "programas/x", "programas/x/programa.json", "salas/Sala101/sala.json", "salas/x/archivos/a", "programas/../motor/x.ps1", "programas//x.exe", "/programas/a/x",
            "programas/a/x.exe/", r"programas/a\b/x.exe", "programas/a/x:y", "programas/a/nul.txt", "programas/a/COM1", "programas/a/x. ", "programas/a/x.", "programas/a/\u{0}x"] {
            assert!(ruta_valida(no).is_err(), "{no}");
        }
    }
}
