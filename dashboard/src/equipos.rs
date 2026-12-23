//! Equipos vistos por un administrador: los que se ocultaron y las alertas de nombres y series repetidas.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rusqlite::params;

use crate::db::{ahora, Db, Fila};
use crate::historial;
use crate::vista;

// ------------------------------------------------------------------ ocultos

/// Un equipo oculto no cuenta en las salas ni en lo exportado. Sus reportes se conservan.
pub fn ocultar(db: &Db, quien: &str, equipo: &str, ocultar: bool) -> rusqlite::Result<Result<String, String>> {
    let equipo = equipo.trim().to_uppercase();
    let existe: bool = db.con.query_row("SELECT EXISTS (SELECT 1 FROM reportes WHERE equipo = ?1)", params![equipo], |f| f.get(0))?;
    if !existe {
        return Ok(Err(format!("No existe el equipo {equipo}.")));
    }
    let t = db.con.unchecked_transaction()?;
    let (cambios, que, mensaje) = if ocultar {
        (
            t.execute("INSERT OR IGNORE INTO ocultos (equipo, cuando, por) VALUES (?1, ?2, ?3)", params![equipo, ahora(), quien])?,
            format!("Ocultó {equipo}"),
            format!("{equipo} ya no cuenta en su sala. Sus reportes se conservan."),
        )
    } else {
        (t.execute("DELETE FROM ocultos WHERE equipo = ?1", params![equipo])?, format!("Volvió a mostrar {equipo}"), format!("{equipo} vuelve a contar en su sala."))
    };
    if cambios > 0 {
        historial::anotar(&t, quien, historial::EQUIPOS, &que)?;
    }
    t.commit()?;
    Ok(Ok(mensaje))
}

pub fn ocultos(db: &Db) -> rusqlite::Result<BTreeSet<String>> {
    let mut st = db.con.prepare_cached("SELECT equipo FROM ocultos")?;
    let v = st.query_map([], |f| f.get(0))?.collect();
    v
}

// ------------------------------------------------------------------ alertas

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alerta {
    /// Identifica la combinacion exacta: si aparece otra serie u otro nombre, es una alerta nueva.
    pub clave: String,
    pub titulo: String,
    pub detalle: String,
    /// Que buscar en la lista para ver los equipos.
    pub buscar: String,
    /// Equipo que conviene ocultar (el nombre mas antiguo de un PC con dos nombres).
    pub ocultar: Option<String>,
}

/// La serie de la BIOS, si sirve para distinguir equipos. Muchos traen una de relleno, y cuando no hay ninguna
/// el motor pone el nombre del equipo (`Get-Serie` en motor/modulos/Comun.ps1).
fn serie_util(f: &Fila) -> Option<String> {
    let s = f.serie.trim().to_uppercase();
    if [&f.equipo, &f.equipo_anterior].iter().any(|n| n.trim().to_uppercase() == s) {
        return None;
    }
    let relleno = ["O.E.M", "OEM", "DEFAULT", "SERIAL", "NONE", "INVALID", "UNKNOWN", "NOTSPEC", "NOTAPPL", "NOTAVAIL", "NOT ", "N/A", "123456"];
    let distintos = s.chars().filter(|c| c.is_alphanumeric()).collect::<BTreeSet<_>>().len();
    (s.len() >= 4 && distintos >= 3 && !relleno.iter().any(|r| s.contains(r))).then_some(s)
}

/// `filas`: ejecuciones de la mas reciente a la mas antigua.
/// - Dos PCs con el mismo nombre: dos series cuyo reporte mas reciente usa ese nombre.
/// - Un PC con dos nombres: dos nombres cuyo reporte mas reciente viene de la misma serie.
///
/// Un PC que solo cambio de nombre no alerta por el primero, porque su serie ya aparece con el nombre nuevo.
pub fn alertas(filas: &[Fila]) -> Vec<Alerta> {
    let mut por_serie: HashMap<String, &Fila> = HashMap::new();
    let mut por_nombre: HashMap<&str, &Fila> = HashMap::new();
    for f in filas {
        if let Some(s) = serie_util(f) {
            por_serie.entry(s).or_insert(f);
        }
        por_nombre.entry(&f.equipo).or_insert(f);
    }
    // El mas reciente primero en cada grupo
    let mut series_de: BTreeMap<&str, Vec<(&str, &String)>> = BTreeMap::new();
    for (s, f) in &por_serie {
        series_de.entry(&f.equipo).or_default().push((&f.momento, s));
    }
    let mut nombres_de: BTreeMap<String, Vec<(&str, &str)>> = BTreeMap::new();
    for (n, f) in &por_nombre {
        if let Some(s) = serie_util(f) {
            nombres_de.entry(s).or_default().push((&f.momento, n));
        }
    }
    let mut v = Vec::new();
    for (nombre, mut series) in series_de.into_iter().filter(|(_, s)| s.len() > 1) {
        series.sort_by(|a, b| b.cmp(a));
        let mut orden: Vec<&str> = series.iter().map(|s| s.1.as_str()).collect();
        let lista = series.iter().map(|(m, s)| format!("{s} ({})", vista::hace(m))).collect::<Vec<_>>().join(" y ");
        orden.sort_unstable();
        v.push(Alerta {
            clave: format!("nombre|{nombre}|{}", orden.join("|")),
            titulo: if series.len() == 2 { format!("Dos PCs usan el nombre {nombre}") } else { format!("{} PCs usan el nombre {nombre}", series.len()) },
            detalle: format!("Series {lista}. Puede que uno tenga el número equivocado, o que hayan cambiado el PC."),
            buscar: nombre.to_string(),
            ocultar: None,
        });
    }
    for (serie, mut nombres) in nombres_de.into_iter().filter(|(_, n)| n.len() > 1) {
        nombres.sort_by(|a, b| b.cmp(a));
        let mut orden: Vec<&str> = nombres.iter().map(|n| n.1).collect();
        let (actual, viejo) = (nombres[0].1, nombres[nombres.len() - 1].1);
        let lista = orden.join(" y ");
        orden.sort_unstable();
        v.push(Alerta {
            clave: format!("serie|{serie}|{}", orden.join("|")),
            titulo: "Un mismo PC aparece con dos nombres".replace("dos", if nombres.len() == 2 { "dos" } else { "varios" }),
            detalle: format!("Serie {serie}: {lista}. El más reciente es {actual}."),
            buscar: serie,
            ocultar: Some(viejo.to_string()),
        });
    }
    v
}

pub fn descartadas(db: &Db) -> rusqlite::Result<BTreeSet<String>> {
    let mut st = db.con.prepare_cached("SELECT clave FROM alertas_descartadas")?;
    let v = st.query_map([], |f| f.get(0))?.collect();
    v
}

pub fn descartar(db: &Db, quien: &str, a: &Alerta) -> rusqlite::Result<()> {
    let t = db.con.unchecked_transaction()?;
    if t.execute("INSERT OR IGNORE INTO alertas_descartadas (clave, cuando, por) VALUES (?1, ?2, ?3)", params![a.clave, ahora(), quien])? > 0 {
        historial::anotar(&t, quien, historial::EQUIPOS, &format!("Descartó la alerta «{}» ({})", a.titulo, a.buscar))?;
    }
    t.commit()
}

/// "1.10.0" > "1.9.2": compara por numeros.
pub fn version(v: &str) -> Vec<u32> {
    v.trim().trim_start_matches('v').split(['.', '-']).map_while(|p| p.parse().ok()).collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::vista::pruebas::fila;

    fn f(equipo: &str, serie: &str, minutos: i64) -> Fila {
        Fila { serie: serie.into(), ..fila(equipo, "alumno", "F2", "ok", minutos) }
    }

    #[test]
    fn dos_pcs_con_el_mismo_nombre() {
        let a = alertas(&[f("LC12", "ABC111", 1), f("LC12", "XYZ222", 5), f("LC13", "QWE333", 6)]);
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].titulo.as_str(), a[0].clave.as_str()), ("Dos PCs usan el nombre LC12", "nombre|LC12|ABC111|XYZ222"));
        // Al corregir el nombre de uno, la alerta desaparece sola
        assert!(alertas(&[f("LC14", "XYZ222", 0), f("LC12", "ABC111", 1), f("LC12", "XYZ222", 5)]).is_empty());
    }

    #[test]
    fn un_pc_con_dos_nombres() {
        let a = alertas(&[f("LC18", "ABC111", 1), f("PLANTILLA", "ABC111", 50)]);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].ocultar.as_deref(), Some("PLANTILLA"));
        assert!(a[0].detalle.contains("El más reciente es LC18"));
        // Otro PC tomo despues el nombre antiguo: ya no hay duda
        assert!(alertas(&[f("PLANTILLA", "ZZZ999", 0), f("LC18", "ABC111", 1), f("PLANTILLA", "ABC111", 50)]).is_empty());
    }

    #[test]
    fn series_de_relleno_no_alertan() {
        for s in ["", "To be filled by O.E.M.", "TobefilledbyOEM", "Defaultstring", "SystemSerialNumber", "0000000", "None", "NotSpecified", "123456789"] {
            assert!(alertas(&[f("LC1", s, 1), f("LC2", s, 2)]).is_empty(), "{s}");
        }
        assert_eq!(alertas(&[f("LC1", " abc111 ", 1), f("LC2", "ABC111", 2)]).len(), 1);
        // Sin serie, el motor pone el nombre del equipo: todos los clones traerian el de la imagen
        let clon = |n: &str, m| Fila { equipo_anterior: "PLANTILLA-PC".into(), ..f(n, "PLANTILLA-PC", m) };
        assert!(alertas(&[clon("LC1", 1), clon("LC2", 2), f("LC1", "LC1", 3)]).is_empty());
    }

    #[test]
    fn versiones() {
        assert!(version("1.10.0") > version("1.9.2"));
        assert!(version("v1.2.0") == version("1.2.0") && version("") < version("1.0.0"));
    }

    #[test]
    fn ocultar_y_mostrar() {
        let dir = std::env::temp_dir().join(format!("labsetup-equipos-{}", rand::random::<u64>()));
        let db = Db::abrir(&dir).unwrap();
        let v: serde_json::Value = serde_json::from_str(include_str!("../../ejemplos/reporte.ejemplo.json")).unwrap();
        crate::ingesta::reporte(&db, &v, None, "api").unwrap();
        let equipo = v["equipo"].as_str().unwrap();
        assert!(ocultar(&db, "ana", "NOEXISTE", true).unwrap().is_err());
        assert!(ocultar(&db, "ana", equipo, true).unwrap().is_ok());
        assert_eq!((db.visibles().unwrap().len(), db.ejecuciones().unwrap().len()), (0, 1));
        assert!(ocultar(&db, "ana", equipo, true).unwrap().is_ok());
        assert_eq!(historial::lista(&db, "", historial::EQUIPOS, 9).unwrap().len(), 1);
        assert!(ocultar(&db, "ana", equipo, false).unwrap().is_ok());
        assert_eq!(db.visibles().unwrap().len(), 1);
        std::fs::remove_dir_all(dir).ok();
    }
}
