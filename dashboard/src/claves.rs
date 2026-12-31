//! Claves que van en el pendrive (redes, cuentas, Office, licencia de NetSupport y credencial de Cloudflare Access para
//! los PCs), cifradas en la base. Nunca salen en una pagina, un mensaje, el historial ni los registros del servidor:
//! solo se sabe que estan guardadas, y se pueden reemplazar o quitar.

use rusqlite::{params, OptionalExtension};

use crate::cifrado::Cifrador;
use crate::db::{ahora, Db};
use crate::historial;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Red,
    Cuenta,
    Office,
    Licencia,
    Acceso,
}

impl Tipo {
    fn texto(self) -> &'static str {
        match self {
            Tipo::Red => "red",
            Tipo::Cuenta => "cuenta",
            Tipo::Office => "office",
            Tipo::Licencia => "licencia",
            Tipo::Acceso => "acceso",
        }
    }
    fn leer(t: &str) -> Option<Tipo> {
        [Tipo::Red, Tipo::Cuenta, Tipo::Office, Tipo::Licencia, Tipo::Acceso].into_iter().find(|x| x.texto() == t)
    }
}

/// Lo que se puede mostrar de una clave: todo menos la clave.
#[derive(Clone, Debug)]
pub struct Guardada {
    pub id: i64,
    pub tipo: Tipo,
    /// Conjunto de Office (vacio en las demas).
    pub grupo: String,
    /// Red, usuario o producto.
    pub nombre: String,
    /// Sin clave: se pide en cada PC (solo cuentas).
    pub vacia: bool,
    pub editado: String,
    pub por: String,
}

/// Una clave por guardar.
pub struct Nueva {
    pub tipo: Tipo,
    pub grupo: String,
    pub nombre: String,
    pub valor: String,
}

fn lugar(tipo: Tipo, grupo: &str, nombre: &str) -> String {
    format!("clave\n{}\n{grupo}\n{nombre}", tipo.texto())
}

/// Como se nombra en los mensajes y en el historial.
pub fn describir(tipo: Tipo, grupo: &str, nombre: &str) -> String {
    match tipo {
        Tipo::Red => format!("la clave de la red {nombre}"),
        Tipo::Cuenta => format!("la clave de {nombre}"),
        Tipo::Office => format!("la clave de {nombre} ({grupo})"),
        Tipo::Licencia => "la licencia de NetSupport".into(),
        Tipo::Acceso => "la credencial de Cloudflare para los PCs".into(),
    }
}

// ------------------------------------------------------------------ validar

fn nombre_valido(que: &str, n: &str, max: usize) -> Result<String, String> {
    let n = n.trim();
    if n.is_empty() {
        return Err(format!("Falta {que}."));
    }
    if n.chars().count() > max || n.chars().any(char::is_control) {
        return Err(format!("Revisa {que}: es demasiado largo o tiene un carácter que no va."));
    }
    Ok(n.into())
}

fn sin_bordes(clave: &str) -> Result<(), String> {
    if clave.trim() != clave || clave.chars().any(char::is_control) {
        return Err("La contraseña tiene un espacio al comienzo o al final. Escríbela de nuevo.".into());
    }
    Ok(())
}

pub fn red(ssid: &str, clave: &str) -> Result<Nueva, String> {
    let nombre = nombre_valido("el nombre de la red", ssid, 32)?;
    sin_bordes(clave)?;
    if !(8..=63).contains(&clave.chars().count()) {
        return Err("La contraseña del Wi-Fi tiene entre 8 y 63 caracteres. Escríbela de nuevo.".into());
    }
    Ok(Nueva { tipo: Tipo::Red, grupo: String::new(), nombre, valor: clave.into() })
}

pub fn cuenta(usuario: &str, clave: &str) -> Result<Nueva, String> {
    let nombre = nombre_valido("el usuario", usuario, 100)?;
    match nombre.split_once('\\') {
        Some((d, u)) if !d.is_empty() && !u.is_empty() && !u.contains('\\') => {}
        _ => return Err(r"Escribe el usuario como DOMINIO\usuario, o .\usuario si es un usuario del propio PC.".into()),
    }
    sin_bordes(clave)?;
    Ok(Nueva { tipo: Tipo::Cuenta, grupo: String::new(), nombre, valor: clave.into() })
}

pub fn office(conjunto: &str, producto: &str, clave: &str) -> Result<Nueva, String> {
    let (grupo, nombre) = (nombre_valido("el conjunto", conjunto, 40)?, nombre_valido("el producto", producto, 60)?);
    let clave = clave.trim().to_uppercase();
    let partes: Vec<&str> = clave.split('-').collect();
    if partes.len() != 5 || partes.iter().any(|p| p.len() != 5 || !p.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err("La clave de Office son cinco grupos de cinco letras o números, separados por guiones. Escríbela de nuevo.".into());
    }
    Ok(Nueva { tipo: Tipo::Office, grupo, nombre, valor: clave })
}

/// Los cuatro datos de la hoja de licencia. Se guardan juntos, con los nombres de `secretos.json`.
pub fn licencia(licenciatario: &str, serie: &str, max: &str, codigo: &str) -> Result<Nueva, String> {
    let max = nombre_valido("la cantidad máxima de equipos", max, 10)?;
    if !max.chars().all(|c| c.is_ascii_digit()) {
        return Err("La cantidad máxima de equipos es un número.".into());
    }
    let valor = serde_json::json!({
        "licenciatario": nombre_valido("a nombre de quién está la licencia", licenciatario, 100)?,
        "serie": nombre_valido("el número de serie", serie, 60)?,
        "maxClientes": max,
        "codigoAutorizacion": nombre_valido("el código de autorización", codigo, 100)?,
    });
    Ok(Nueva { tipo: Tipo::Licencia, grupo: String::new(), nombre: "NetSupport".into(), valor: valor.to_string() })
}

/// Token de servicio de Cloudflare Access. Se acepta pegado como lo muestra Cloudflare ("CF-Access-Client-Id: ...").
pub fn acceso(id: &str, secreto: &str) -> Result<Nueva, String> {
    let limpiar = |t: &str| t.rsplit(':').next().unwrap_or("").trim().to_string();
    let (id, secreto) = (limpiar(id), limpiar(secreto));
    if !id.ends_with(".access") || id.len() > 200 {
        return Err("El Client ID termina en «.access». Cópialo de nuevo desde Cloudflare.".into());
    }
    // Desde agosto de 2026 empieza con "cfast_" (54 caracteres en total); los anteriores son 64 hexadecimales y siguen sirviendo.
    let minimo = if secreto.starts_with("cfast_") { 54 } else { 20 };
    if secreto.len() < minimo || secreto.len() > 200 || !secreto.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err("El Client Secret no está completo. Cópialo de nuevo desde Cloudflare.".into());
    }
    let valor = serde_json::json!({ "cfAccessClientId": id, "cfAccessClientSecret": secreto });
    Ok(Nueva { tipo: Tipo::Acceso, grupo: String::new(), nombre: "Cloudflare".into(), valor: valor.to_string() })
}

// ------------------------------------------------------------------ guardar

pub fn lista(db: &Db) -> rusqlite::Result<Vec<Guardada>> {
    let mut st = db.con.prepare_cached(
        "SELECT id, tipo, grupo, c.nombre, vacia, editado, COALESCE(n.nombre, por) FROM claves c LEFT JOIN nombres n ON n.correo = por ORDER BY id",
    )?;
    let v = st
        .query_map([], |f| {
            let tipo = Tipo::leer(&f.get::<_, String>(1)?).ok_or(rusqlite::Error::InvalidQuery)?;
            Ok(Guardada { id: f.get(0)?, tipo, grupo: f.get(2)?, nombre: f.get(3)?, vacia: f.get(4)?, editado: f.get(5)?, por: f.get(6)? })
        })?
        .collect();
    v
}

/// Todas, con su valor descifrado. Solo para armar un pendrive.
pub fn leer_todas(db: &Db, c: &Cifrador) -> Result<Vec<(Guardada, String)>, String> {
    let mut v = Vec::new();
    for g in lista(db).map_err(|e| e.to_string())? {
        let x: Vec<u8> = db.con.query_row("SELECT valor FROM claves WHERE id = ?1", params![g.id], |f| f.get(0)).map_err(|e| e.to_string())?;
        let que = describir(g.tipo, &g.grupo, &g.nombre);
        let claro = c.descifrar(&x, &lugar(g.tipo, &g.grupo, &g.nombre)).ok().and_then(|x| String::from_utf8(x).ok()).ok_or_else(|| format!("No se pudo leer {que}: guárdala de nuevo en el kit base."))?;
        v.push((g, claro));
    }
    Ok(v)
}

/// Guarda o reemplaza. Devuelve el mensaje para la pagina.
pub fn guardar(db: &Db, c: &Cifrador, quien: &str, n: Nueva) -> rusqlite::Result<String> {
    // Windows no distingue mayusculas en los usuarios, y dos conjuntos o productos que solo cambian en eso son un error
    let igual = if n.tipo == Tipo::Red { "BINARY" } else { "NOCASE" };
    let previa: Option<(i64, String, String)> = db
        .con
        .query_row(
            &format!("SELECT id, grupo, nombre FROM claves WHERE tipo = ?1 AND grupo = ?2 COLLATE {igual} AND nombre = ?3 COLLATE {igual}"),
            params![n.tipo.texto(), n.grupo, n.nombre],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
        )
        .optional()?;
    let grupo = match (&previa, n.tipo) {
        (Some(p), _) => p.1.clone(),
        // Un producto nuevo en un conjunto que ya existe
        (None, Tipo::Office) => {
            db.con.query_row("SELECT grupo FROM claves WHERE tipo = 'office' AND grupo = ?1 COLLATE NOCASE", params![n.grupo], |f| f.get(0)).optional()?.unwrap_or(n.grupo)
        }
        _ => n.grupo,
    };
    let nombre = previa.as_ref().map(|p| p.2.clone()).unwrap_or(n.nombre);
    let valor = c.cifrar(n.valor.as_bytes(), &lugar(n.tipo, &grupo, &nombre));
    let que = describir(n.tipo, &grupo, &nombre);
    let t = db.con.unchecked_transaction()?;
    match &previa {
        Some(p) => t.execute("UPDATE claves SET valor = ?1, vacia = ?2, editado = ?3, por = ?4 WHERE id = ?5", params![valor, n.valor.is_empty(), ahora(), quien, p.0])?,
        None => t.execute(
            "INSERT INTO claves (tipo, grupo, nombre, valor, vacia, editado, por) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![n.tipo.texto(), grupo, nombre, valor, n.valor.is_empty(), ahora(), quien],
        )?,
    };
    let (hizo, listo) = if previa.is_some() { ("Reemplazó", "Se reemplazó") } else { ("Guardó", "Se guardó") };
    historial::anotar(&t, quien, historial::KIT, &format!("{hizo} {que}"))?;
    t.commit()?;
    Ok(format!("{listo} {que}."))
}

pub fn quitar(db: &Db, quien: &str, id: i64) -> rusqlite::Result<Option<String>> {
    let Some(g) = lista(db)?.into_iter().find(|g| g.id == id) else { return Ok(None) };
    let que = describir(g.tipo, &g.grupo, &g.nombre);
    let t = db.con.unchecked_transaction()?;
    t.execute("DELETE FROM claves WHERE id = ?1", params![id])?;
    historial::anotar(&t, quien, historial::KIT, &format!("Quitó {que}"))?;
    t.commit()?;
    Ok(Some(format!("Se quitó {que}.")))
}

#[cfg(test)]
pub mod pruebas {
    use super::*;
    use crate::almacen::pruebas::base;

    pub fn leer(db: &Db, c: &Cifrador, tipo: Tipo, grupo: &str, nombre: &str) -> Result<String, String> {
        let v: Vec<u8> = db
            .con
            .query_row("SELECT valor FROM claves WHERE tipo = ?1 AND grupo = ?2 AND nombre = ?3", params![tipo.texto(), grupo, nombre], |f| f.get(0))
            .map_err(|e| e.to_string())?;
        String::from_utf8(c.descifrar(&v, &lugar(tipo, grupo, nombre))?).map_err(|e| e.to_string())
    }

    #[test]
    fn guarda_reemplaza_y_quita() {
        let (dir, db, c) = base("claves");
        assert_eq!(guardar(&db, &c, "ana", red("LAB_WIFI", "clave-uno").unwrap()).unwrap(), "Se guardó la clave de la red LAB_WIFI.");
        assert_eq!(guardar(&db, &c, "ana", red("LAB_WIFI", "clave-dos").unwrap()).unwrap(), "Se reemplazó la clave de la red LAB_WIFI.");
        assert_eq!(leer(&db, &c, Tipo::Red, "", "LAB_WIFI").unwrap(), "clave-dos");
        guardar(&db, &c, "ana", red("lab_wifi", "clave-tres").unwrap()).unwrap();
        guardar(&db, &c, "ana", cuenta(r"EJEMPLO\lab-docente", "").unwrap()).unwrap();
        guardar(&db, &c, "ana", cuenta(r"ejemplo\LAB-docente", "algo").unwrap()).unwrap();
        guardar(&db, &c, "ana", office("office-2024", "ProPlus", "xxxxx-xxxxx-xxxxx-xxxxx-xxxxx").unwrap()).unwrap();
        guardar(&db, &c, "ana", office("Office-2024", "Project", "XXXXX-XXXXX-XXXXX-XXXXX-XXXXX").unwrap()).unwrap();
        let l = lista(&db).unwrap();
        assert_eq!(l.len(), 5);
        assert_eq!(leer(&db, &c, Tipo::Cuenta, "", r"EJEMPLO\lab-docente").unwrap(), "algo");
        assert!(l.iter().filter(|g| g.tipo == Tipo::Office).all(|g| g.grupo == "office-2024"));
        assert_eq!(leer(&db, &c, Tipo::Office, "office-2024", "ProPlus").unwrap(), "XXXXX-XXXXX-XXXXX-XXXXX-XXXXX");
        assert!(quitar(&db, "ana", l[0].id).unwrap().is_some());
        assert!(quitar(&db, "ana", l[0].id).unwrap().is_none());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn nada_queda_a_la_vista() {
        let (dir, db, c) = base("a-la-vista");
        guardar(&db, &c, "ana", red("LAB_WIFI", "SECRETO-uno").unwrap()).unwrap();
        guardar(&db, &c, "ana", licencia("EJEMPLO", "SECRETO-serie", "100", "SECRETO-codigo").unwrap()).unwrap();
        guardar(&db, &c, "ana", acceso("SECRETO0.access", "SECRETO0123456789012345").unwrap()).unwrap();
        let copia = crate::respaldo::copiar_base(&db, &dir).unwrap();
        let bytes = std::fs::read(copia).unwrap();
        assert!(!bytes.windows(7).any(|w| w == b"SECRETO"), "la copia de la base no las trae legibles");
        assert!(historial::lista(&db, "", "", 50).unwrap().iter().all(|a| !a.que.contains("SECRETO")));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn una_no_se_puede_poner_en_el_lugar_de_otra() {
        let (dir, db, c) = base("lugar");
        guardar(&db, &c, "ana", red("A", "clave-de-a").unwrap()).unwrap();
        guardar(&db, &c, "ana", red("B", "clave-de-b").unwrap()).unwrap();
        db.con.execute("UPDATE claves SET valor = (SELECT valor FROM claves WHERE nombre = 'A') WHERE nombre = 'B'", []).unwrap();
        assert!(leer(&db, &c, Tipo::Red, "", "A").is_ok());
        assert!(leer(&db, &c, Tipo::Red, "", "B").is_err());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn valida_lo_que_se_escribe() {
        assert!(red("", "12345678").is_err());
        assert!(red("X", "1234567").is_err());
        assert!(red("X", " 12345678").is_err());
        for u in ["alumno", r"\alumno", r"EJEMPLO\", r"A\B\C", ""] {
            assert!(cuenta(u, "x").is_err(), "{u}");
        }
        assert!(cuenta(r".\alumno", "").is_ok());
        for k in ["", "XXXXX-XXXXX-XXXXX-XXXXX", "XXXXX-XXXXX-XXXXX-XXXXX-XXXX", "XXXXX-XXXXX-XXXXX-XXXXX-XXXÑ"] {
            assert!(office("a", "b", k).is_err(), "{k}");
        }
        assert!(licencia("EJEMPLO", "NSS0", "cien", "X").is_err());
        assert!(licencia("EJEMPLO", "NSS0", "100", "").is_err());
        assert!(acceso("abc", "0123456789012345678901").is_err());
        let a = acceso("CF-Access-Client-Id: abc.access", "CF-Access-Client-Secret: 0123456789012345678901").unwrap();
        assert!(a.valor.contains(r#""abc.access""#) && a.valor.contains(r#""0123456789012345678901""#));
        // El formato nuevo de Cloudflare. Se arma aqui para que ningun buscador de claves lo confunda con uno real.
        let nuevo = format!("cfast_{}", "a1B2".repeat(12));
        assert!(acceso("abc.access", &format!(" CF-Access-Client-Secret: {nuevo}\n")).unwrap().valor.contains(&nuevo));
        assert!(acceso("abc.access", &nuevo[..nuevo.len() - 1]).is_err());
        assert!(acceso("abc.access", &"0a".repeat(32)).is_ok());
        assert!(acceso("abc.access", "0123456789 0123456789012").is_err());
    }
}
