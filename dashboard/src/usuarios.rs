//! Usuarios del dashboard: quien ha entrado, su rol y si esta bloqueado. Dos roles: Operador (todo lo de
//! siempre) y Administrador (ademas, el panel /admin).
//!
//! Quien puede entrar lo decide Cloudflare Access; aqui solo se decide que puede hacer. Los correos de
//! `LABSETUP_ADMINS` son siempre administradores y no se pueden cambiar ni bloquear desde el panel: asi nadie
//! se queda afuera por error.

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::{ahora, Db};
use crate::historial;

/// Cada cuanto se anota el ultimo ingreso (las paginas se actualizan solas: no hace falta escribir cada vez).
const MINUTOS_INGRESO: i64 = 5;

/// Lo que se revisa en cada pagina.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Permiso {
    pub admin: bool,
    pub bloqueado: bool,
}

#[derive(Clone, Debug)]
pub struct Usuario {
    pub correo: String,
    pub nombre: String,
    pub admin: bool,
    pub bloqueado: bool,
    /// Esta en LABSETUP_ADMINS.
    pub fijo: bool,
    pub ultimo: String,
}

pub fn normalizar(correo: &str) -> String {
    correo.trim().to_lowercase()
}

fn rol(admin: bool) -> &'static str {
    if admin { "Administrador" } else { "Operador" }
}

/// Registra que `quien` esta usando las paginas y devuelve su permiso. La primera vez queda como Operador.
pub fn ingreso(db: &Db, fijos: &[String], quien: &str) -> rusqlite::Result<Permiso> {
    let quien = normalizar(quien);
    if quien.is_empty() {
        return Ok(Permiso::default());
    }
    let fijo = fijos.contains(&quien);
    let fila: Option<(bool, bool, String)> = db
        .con
        .prepare_cached("SELECT admin, bloqueado, ultimo FROM usuarios WHERE correo = ?1")?
        .query_row(params![quien], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)))
        .optional()?;
    let hoy = ahora();
    let Some((admin, bloqueado, ultimo)) = fila else {
        let t = db.con.unchecked_transaction()?;
        t.execute("INSERT INTO usuarios (correo, admin, bloqueado, primero, ultimo) VALUES (?1, 0, 0, ?2, ?2)", params![quien, hoy])?;
        historial::anotar(&t, &quien, historial::USUARIOS, &format!("Entró por primera vez, como {}", rol(fijo)))?;
        t.commit()?;
        return Ok(Permiso { admin: fijo, bloqueado: false });
    };
    let permiso = Permiso { admin: fijo || admin, bloqueado: bloqueado && !fijo };
    let limite = (chrono::Utc::now() - chrono::Duration::minutes(MINUTOS_INGRESO)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    if !permiso.bloqueado && ultimo.is_empty() {
        // La agregaron antes de que entrara
        let t = db.con.unchecked_transaction()?;
        t.execute("UPDATE usuarios SET primero = ?1, ultimo = ?1 WHERE correo = ?2", params![hoy, quien])?;
        historial::anotar(&t, &quien, historial::USUARIOS, &format!("Entró por primera vez, como {}", rol(permiso.admin)))?;
        t.commit()?;
    } else if !permiso.bloqueado && ultimo < limite {
        db.con.execute("UPDATE usuarios SET ultimo = ?1 WHERE correo = ?2", params![hoy, quien])?;
    }
    Ok(permiso)
}

/// Nombre de la persona: lo pone un administrador en Usuarios o ella al iniciar sesion en LabSetup.exe. Vacio si no tiene.
pub fn nombre(db: &Db, correo: &str) -> rusqlite::Result<String> {
    Ok(db.con.query_row("SELECT nombre FROM nombres WHERE correo = ?1", params![normalizar(correo)], |f| f.get(0)).optional()?.unwrap_or_default())
}

pub fn guardar_nombre(con: &Connection, correo: &str, nombre: &str) -> rusqlite::Result<()> {
    con.execute("INSERT INTO nombres (correo, nombre) VALUES (?1, ?2) ON CONFLICT (correo) DO UPDATE SET nombre = ?2", params![normalizar(correo), nombre])?;
    Ok(())
}

pub const MAX_NOMBRE: usize = 60;

pub fn limpiar_nombre(nombre: &str) -> Result<String, &'static str> {
    let n = nombre.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() {
        Err("Escribe el nombre.")
    } else if n.chars().count() > MAX_NOMBRE || n.chars().any(char::is_control) {
        Err("El nombre puede tener hasta 60 caracteres.")
    } else {
        Ok(n)
    }
}

fn correo_valido(c: &str) -> bool {
    c.len() <= 200
        && !c.chars().any(|x| x.is_whitespace() || x.is_control() || "<>\"'".contains(x))
        && c.split_once('@').is_some_and(|(a, b)| !a.is_empty() && !b.contains('@') && b.contains('.') && !b.starts_with('.') && !b.ends_with('.'))
}

/// Un administrador pone o corrige el nombre de alguien de la lista.
pub fn nombrar(db: &Db, quien: &str, correo: &str, nuevo: &str) -> rusqlite::Result<Result<String, String>> {
    let (quien, correo) = (normalizar(quien), normalizar(correo));
    let nuevo = match limpiar_nombre(nuevo) {
        Ok(n) => n,
        Err(e) => return Ok(Err(e.into())),
    };
    if db.con.query_row("SELECT 1 FROM usuarios WHERE correo = ?1", params![correo], |_| Ok(())).optional()?.is_none() {
        return Ok(Err(format!("No existe el usuario {correo}.")));
    }
    if nombre(db, &correo)? != nuevo {
        let t = db.con.unchecked_transaction()?;
        guardar_nombre(&t, &correo, &nuevo)?;
        historial::anotar(&t, &quien, historial::USUARIOS, &format!("Puso el nombre {nuevo} a {correo}"))?;
        t.commit()?;
    }
    Ok(Ok(format!("{correo} aparece como {nuevo}.")))
}

/// Deja a alguien en la lista, con su nombre, antes de que entre. No le da acceso: eso lo decide Cloudflare.
pub fn agregar(db: &Db, quien: &str, correo: &str, nuevo: &str) -> rusqlite::Result<Result<String, String>> {
    let (quien, correo) = (normalizar(quien), normalizar(correo));
    let nuevo = match limpiar_nombre(nuevo) {
        Ok(n) => n,
        Err(e) => return Ok(Err(e.into())),
    };
    if !correo_valido(&correo) {
        return Ok(Err("Escribe el correo completo, el mismo con que entra.".into()));
    }
    let t = db.con.unchecked_transaction()?;
    if t.execute("INSERT INTO usuarios (correo, admin, bloqueado, primero, ultimo) VALUES (?1, 0, 0, '', '') ON CONFLICT DO NOTHING", params![correo])? == 0 {
        return Ok(Err(format!("{correo} ya está en la lista: cambia su nombre ahí.")));
    }
    guardar_nombre(&t, &correo, &nuevo)?;
    historial::anotar(&t, &quien, historial::USUARIOS, &format!("Agregó a {nuevo} ({correo})"))?;
    t.commit()?;
    Ok(Ok(format!("{nuevo} quedó en la lista. Para que pueda entrar, su correo también tiene que estar en Cloudflare.")))
}

pub fn lista(db: &Db, fijos: &[String]) -> rusqlite::Result<Vec<Usuario>> {
    let mut st = db.con.prepare_cached("SELECT u.correo, admin, bloqueado, ultimo, COALESCE(n.nombre, '') FROM usuarios u LEFT JOIN nombres n ON n.correo = u.correo ORDER BY u.correo")?;
    let mut v = st
        .query_map([], |f| {
            let correo: String = f.get(0)?;
            let fijo = fijos.contains(&correo);
            Ok(Usuario { admin: fijo || f.get(1)?, bloqueado: !fijo && f.get::<_, bool>(2)?, fijo, ultimo: f.get(3)?, nombre: f.get(4)?, correo })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    v.sort_by_key(|u| (!u.admin, u.bloqueado));
    Ok(v)
}

/// Administradores que pueden entrar, sin contar a `menos`.
pub fn otros_admins(usuarios: &[Usuario], menos: &str) -> usize {
    usuarios.iter().filter(|u| u.admin && !u.bloqueado && u.correo != menos).count()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cambio {
    Rol { admin: bool },
    Bloqueo { bloquear: bool },
}

/// Cambia el rol o bloquea. `Ok(Err(motivo))` si no corresponde: siempre queda un administrador.
pub fn cambiar(db: &Db, fijos: &[String], quien: &str, correo: &str, cambio: Cambio) -> rusqlite::Result<Result<String, String>> {
    let (quien, correo) = (normalizar(quien), normalizar(correo));
    let todos = lista(db, fijos)?;
    let Some(u) = todos.iter().find(|u| u.correo == correo) else { return Ok(Err(format!("No existe el usuario {correo}."))) };
    if u.fijo {
        return Ok(Err(format!("{correo} es administrador por la configuración del servidor (LABSETUP_ADMINS): se cambia allá.")));
    }
    let deja_de_ser = match cambio {
        Cambio::Rol { admin } => u.admin && !admin,
        Cambio::Bloqueo { bloquear } => u.admin && bloquear,
    };
    if deja_de_ser && !u.bloqueado && otros_admins(&todos, &correo) == 0 {
        return Ok(Err("Tiene que quedar al menos un administrador.".into()));
    }
    if cambio == (Cambio::Bloqueo { bloquear: true }) && correo == quien {
        return Ok(Err("No puedes bloquearte a ti.".into()));
    }
    let t = db.con.unchecked_transaction()?;
    let (sin_cambio, que, mensaje) = match cambio {
        Cambio::Rol { admin } => {
            t.execute("UPDATE usuarios SET admin = ?1 WHERE correo = ?2", params![admin, correo])?;
            (u.admin == admin, format!("Cambió a {} a {correo}", rol(admin)), format!("{correo} ahora es {}.", rol(admin)))
        }
        Cambio::Bloqueo { bloquear } => {
            t.execute("UPDATE usuarios SET bloqueado = ?1 WHERE correo = ?2", params![bloquear, correo])?;
            if bloquear {
                (u.bloqueado, format!("Bloqueó a {correo}"), format!("{correo} quedó bloqueado."))
            } else {
                (!u.bloqueado, format!("Desbloqueó a {correo}"), format!("{correo} puede entrar otra vez."))
            }
        }
    };
    if !sin_cambio {
        historial::anotar(&t, &quien, historial::USUARIOS, &que)?;
    }
    t.commit()?;
    Ok(Ok(mensaje))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn db() -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("labsetup-usuarios-{}", rand::random::<u64>()));
        (Db::abrir(&dir).unwrap(), dir)
    }
    const ADMIN: Cambio = Cambio::Rol { admin: true };
    const OPERADOR: Cambio = Cambio::Rol { admin: false };
    const BLOQUEAR: Cambio = Cambio::Bloqueo { bloquear: true };

    #[test]
    fn entran_como_operador() {
        let (db, dir) = db();
        let fijos = vec!["jefe@ejemplo.local".to_string()];
        assert_eq!(ingreso(&db, &fijos, " Jefe@ejemplo.local ").unwrap(), Permiso { admin: true, bloqueado: false });
        assert_eq!(ingreso(&db, &fijos, "ana@ejemplo.local").unwrap(), Permiso::default());
        assert_eq!(ingreso(&db, &fijos, "ANA@ejemplo.local").unwrap(), Permiso::default());
        assert_eq!(ingreso(&db, &fijos, "").unwrap(), Permiso::default());
        assert_eq!(lista(&db, &fijos).unwrap().len(), 2);
        // Solo el primer ingreso queda en el historial
        assert_eq!(historial::lista(&db, "", "", 10).unwrap().len(), 2);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn nombres() {
        let (db, dir) = db();
        let q = "jefe@ejemplo.local";
        assert!(agregar(&db, q, " Ana@ejemplo.local ", "  Ana   Pérez ").unwrap().is_ok());
        assert_eq!(nombre(&db, "ANA@ejemplo.local").unwrap(), "Ana Pérez");
        assert!(agregar(&db, q, "ana@ejemplo.local", "Otra").unwrap().is_err());
        for malo in ["ana", "ana@", "@ejemplo.local", "a b@ejemplo.local", "ana@ejemplo"] {
            assert!(agregar(&db, q, malo, "Ana").unwrap().is_err(), "{malo}");
        }
        assert!(agregar(&db, q, "beto@ejemplo.local", "  ").unwrap().is_err());
        // Al entrar conserva el nombre y queda anotado una vez
        assert_eq!(ingreso(&db, &[], "ana@ejemplo.local").unwrap(), Permiso::default());
        ingreso(&db, &[], "ana@ejemplo.local").unwrap();
        let u = lista(&db, &[]).unwrap();
        assert!(u.len() == 1 && u[0].nombre == "Ana Pérez" && !u[0].ultimo.is_empty());
        assert!(nombrar(&db, q, "ana@ejemplo.local", "Ana Soto").unwrap().is_ok());
        assert!(nombrar(&db, q, "ana@ejemplo.local", "Ana Soto").unwrap().is_ok());
        assert!(nombrar(&db, q, "nadie@ejemplo.local", "Nadie").unwrap().is_err());
        assert!(nombrar(&db, q, "ana@ejemplo.local", &"a".repeat(61)).unwrap().is_err());
        // Agregar, entrar por primera vez y un solo cambio de nombre
        assert_eq!(historial::lista(&db, "", "", 10).unwrap().len(), 3);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn el_fijo_no_se_toca() {
        let (db, dir) = db();
        let fijos = vec!["jefe@ejemplo.local".to_string()];
        ingreso(&db, &fijos, "jefe@ejemplo.local").unwrap();
        ingreso(&db, &fijos, "ana@ejemplo.local").unwrap();
        assert!(cambiar(&db, &fijos, "ana@ejemplo.local", "jefe@ejemplo.local", OPERADOR).unwrap().is_err());
        assert!(cambiar(&db, &fijos, "ana@ejemplo.local", "jefe@ejemplo.local", BLOQUEAR).unwrap().is_err());
        // Aunque en la base este bloqueado, manda la configuracion
        db.con.execute("UPDATE usuarios SET bloqueado = 1", []).unwrap();
        assert_eq!(ingreso(&db, &fijos, "jefe@ejemplo.local").unwrap(), Permiso { admin: true, bloqueado: false });
        assert!(ingreso(&db, &fijos, "ana@ejemplo.local").unwrap().bloqueado);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn siempre_queda_un_admin() {
        let (db, dir) = db();
        for u in ["ana@ejemplo.local", "beto@ejemplo.local"] {
            ingreso(&db, &[], u).unwrap();
        }
        db.con.execute("UPDATE usuarios SET admin = 1 WHERE correo = 'ana@ejemplo.local'", []).unwrap();
        let c = |a: &str, b: &str, x| cambiar(&db, &[], a, b, x).unwrap();
        assert!(c("ana@ejemplo.local", "ana@ejemplo.local", OPERADOR).unwrap_err().contains("al menos un"));
        assert!(c("ana@ejemplo.local", "ana@ejemplo.local", BLOQUEAR).is_err());
        assert!(c("ana@ejemplo.local", "nadie@ejemplo.local", ADMIN).is_err());
        assert!(c("ana@ejemplo.local", "beto@ejemplo.local", ADMIN).is_ok());
        assert!(c("ana@ejemplo.local", "ana@ejemplo.local", BLOQUEAR).unwrap_err().contains("bloquearte"));
        // Un administrador bloqueado no cuenta
        assert!(c("ana@ejemplo.local", "beto@ejemplo.local", BLOQUEAR).is_ok());
        assert!(c("ana@ejemplo.local", "ana@ejemplo.local", OPERADOR).is_err());
        assert!(c("ana@ejemplo.local", "beto@ejemplo.local", Cambio::Bloqueo { bloquear: false }).is_ok());
        assert!(c("ana@ejemplo.local", "ana@ejemplo.local", OPERADOR).is_ok());
        // Repetir el mismo cambio no llena el historial
        let antes = historial::lista(&db, "", "", 100).unwrap().len();
        assert!(c("beto@ejemplo.local", "ana@ejemplo.local", OPERADOR).is_ok());
        assert_eq!(historial::lista(&db, "", "", 100).unwrap().len(), antes);
        std::fs::remove_dir_all(dir).ok();
    }
}
