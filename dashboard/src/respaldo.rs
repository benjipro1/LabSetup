//! Respaldo completo en un .zip: una copia consistente de la base, los registros y como restaurarlo. Se arma
//! mientras se descarga, asi que no ocupa espacio extra (salvo la copia de la base, que se borra al terminar).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::task::{Context, Poll};

use axum::body::Bytes;
use rusqlite::params;
use tokio::sync::mpsc;
use zip::write::SimpleFileOptions;

use crate::db::Db;

const TROZO: usize = 64 * 1024;

const LEEME: &str = "RESPALDO DEL DASHBOARD DE LABSETUP

Contiene:
  labsetup.db   reportes, salas, usuarios e historial (SQLite)
  logs/         registros de los equipos
  archivos/     instaladores del pendrive, cifrados (solo si se pidieron)

Las claves (Wi-Fi, cuentas, Office, licencia) van en labsetup.db, cifradas. Para usarlas hace falta la misma
LABSETUP_LLAVE con que se guardaron: NO viene en este respaldo. Guardala aparte.

Para restaurarlo sigue la guia, seccion \"Datos y respaldo\":
  https://github.com/benjipro1/LabSetup/blob/main/docs/dashboard.md
Al restaurar se reemplaza todo lo que haya en el dashboard.

Trae nombres de equipos, series y correos de usuarios: guardalo en un lugar seguro.
";

/// Copia la base a un archivo aparte (consistente aunque lleguen reportes mientras tanto).
pub fn copiar_base(db: &Db, carpeta: &Path) -> Result<PathBuf, String> {
    let copia = carpeta.join(format!("{COPIA}{:016x}.db", rand::random::<u64>()));
    db.con.execute("VACUUM INTO ?1", params![copia.to_string_lossy()]).map_err(|e| format!("No se pudo copiar la base de datos: {e}"))?;
    Ok(copia)
}

const COPIA: &str = "copia-para-respaldo-";

/// Al arrancar: borra copias que quedaron de un respaldo interrumpido.
pub fn limpiar_copias(carpeta: &Path) {
    for e in std::fs::read_dir(carpeta).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(COPIA) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Escribe el .zip en `salida`. `archivos`: contenido cifrado de los instaladores, si se pidieron.
pub fn escribir(salida: impl Write, base: &Path, dir_logs: &Path, archivos: &[PathBuf]) -> io::Result<()> {
    let mut z = zip::ZipWriter::new_stream(salida);
    let op = SimpleFileOptions::default().large_file(true);
    z.start_file("LEEME.txt", op)?;
    z.write_all(LEEME.as_bytes())?;
    z.start_file("labsetup.db", op)?;
    io::copy(&mut std::fs::File::open(base)?, &mut z)?;
    let nombre = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut carpetas: Vec<_> = std::fs::read_dir(dir_logs)?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    carpetas.sort();
    for c in carpetas {
        let mut logs: Vec<_> = std::fs::read_dir(&c)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "log")).collect();
        logs.sort();
        for l in logs {
            // Si justo se borro, se omite
            let Ok(mut f) = std::fs::File::open(&l) else { continue };
            z.start_file(format!("logs/{}/{}", nombre(&c), nombre(&l)), op)?;
            io::copy(&mut f, &mut z)?;
        }
    }
    // Lo cifrado no se comprime
    let tal_cual = op.compression_method(zip::CompressionMethod::Stored);
    for a in archivos {
        let Ok(mut f) = std::fs::File::open(a) else { continue };
        z.start_file(format!("archivos/{}", nombre(a)), tal_cual)?;
        io::copy(&mut f, &mut z)?;
    }
    z.finish()?.into_inner().flush()
}

/// Lado que escribe: junta trozos y los manda. Si el navegador corta la descarga, falla y se detiene.
pub struct Canal {
    tx: mpsc::Sender<io::Result<Bytes>>,
    junta: Vec<u8>,
}

/// Lado que lee: el cuerpo de la respuesta.
pub struct Cuerpo(mpsc::Receiver<io::Result<Bytes>>);

pub fn canal() -> (Canal, Cuerpo) {
    let (tx, rx) = mpsc::channel(8);
    (Canal { tx, junta: Vec::with_capacity(TROZO) }, Cuerpo(rx))
}

impl Canal {
    fn mandar(&mut self) -> io::Result<()> {
        if self.junta.is_empty() {
            return Ok(());
        }
        let datos = Bytes::from(std::mem::replace(&mut self.junta, Vec::with_capacity(TROZO)));
        self.tx.blocking_send(Ok(datos)).map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "se cortó la descarga"))
    }
    /// Para avisar un error a mitad de camino: corta la respuesta, asi el navegador no la da por buena.
    pub fn avisos(&self) -> mpsc::Sender<io::Result<Bytes>> {
        self.tx.clone()
    }
}

impl Write for Canal {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.junta.extend_from_slice(b);
        if self.junta.len() >= TROZO {
            self.mandar()?;
        }
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.mandar()
    }
}

impl futures_core::Stream for Cuerpo {
    type Item = io::Result<Bytes>;
    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::almacen::{self, pruebas::subir};
    use crate::cifrado::{pruebas::llave, Cifrador};
    use crate::claves;
    use crate::ingesta;
    use crate::reporte::sha256_hex;

    #[test]
    fn se_puede_restaurar() {
        let dir = std::env::temp_dir().join(format!("labsetup-respaldo-{}", rand::random::<u64>()));
        let db = Db::abrir(&dir.join("original")).unwrap();
        let log = "registro con tilde: configuración".repeat(5000);
        let mut v: serde_json::Value = serde_json::from_str(include_str!("../../ejemplos/reporte.ejemplo.json")).unwrap();
        v["log"]["sha256"] = sha256_hex(log.as_bytes()).into();
        v["log"]["bytes"] = log.len().into();
        ingesta::reporte(&db, &v, Some(log.as_bytes()), "api").unwrap();
        let c = Cifrador::nuevo(&llave("a"));
        let ruta = "programas/netsupport/Setup.exe";
        subir(&db, &c, ruta, b"MZ instalador").unwrap();
        claves::guardar(&db, &c, "ana", claves::red("LAB_WIFI", "clave-wifi").unwrap()).unwrap();
        let archivos = [db.ruta_archivo(&almacen::buscar(&db, ruta).unwrap().unwrap().id)];
        let base = copiar_base(&db, &dir).unwrap();
        let (mut datos, mut sin) = (Vec::new(), Vec::new());
        escribir(&mut datos, &base, &db.dir_logs, &archivos).unwrap();
        escribir(&mut sin, &base, &db.dir_logs, &[]).unwrap();
        limpiar_copias(&dir);
        assert!(!base.exists());
        // Restaurar = extraer en una carpeta vacia y abrir
        let otra = dir.join("restaurada");
        zip::ZipArchive::new(io::Cursor::new(datos)).unwrap().extract(&otra).unwrap();
        let db2 = Db::abrir(&otra).unwrap();
        assert_eq!(db2.ejecuciones().unwrap().len(), 1);
        assert_eq!(std::fs::read_to_string(db2.ruta_log(&sha256_hex(log.as_bytes()))).unwrap(), log);
        assert!(otra.join("LEEME.txt").exists());
        assert_eq!(claves::pruebas::leer(&db2, &c, claves::Tipo::Red, "", "LAB_WIFI").unwrap(), "clave-wifi");
        assert!(almacen::buscar(&db2, ruta).unwrap().unwrap().presente);
        // Sin los instaladores: se sabe cuales habia, y que faltan
        let tercera = dir.join("sin-instaladores");
        zip::ZipArchive::new(io::Cursor::new(sin)).unwrap().extract(&tercera).unwrap();
        assert!(!almacen::buscar(&Db::abrir(&tercera).unwrap(), ruta).unwrap().unwrap().presente);
        std::fs::remove_dir_all(dir).ok();
    }
}
