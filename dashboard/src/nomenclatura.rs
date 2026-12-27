//! Listas de codigos con que se arman los nombres de los equipos (sede, torre, uso...), con su significado. Se guardan
//! con el mismo formato de `config/nomenclatura.json` (docs/formato-datos.md).

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::historial;

const AJUSTE: &str = "nomenclatura";
/// Tope por lista.
const MAX_CODIGOS: usize = 100;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Codigo {
    pub codigo: String,
    #[serde(default)]
    pub nombre: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Nomenclatura {
    version: i64,
    #[serde(default)]
    sedes: Vec<Codigo>,
    #[serde(default)]
    ambitos: Vec<Codigo>,
    #[serde(default)]
    tipos: Vec<Codigo>,
    #[serde(default)]
    torres: Vec<Codigo>,
    #[serde(default)]
    usos: Vec<Codigo>,
}

/// Clave de cada lista y como se llama en la pagina.
pub const LISTAS: [(&str, &str); 5] = [("sedes", "Sede"), ("ambitos", "Ámbito"), ("tipos", "Tipo de equipo"), ("torres", "Torre"), ("usos", "Uso de la sala")];

impl Default for Nomenclatura {
    /// Lo minimo para empezar, sin datos de ninguna institucion.
    fn default() -> Self {
        let c = |codigo: &str, nombre: &str| Codigo { codigo: codigo.into(), nombre: nombre.into() };
        Nomenclatura {
            version: 1,
            sedes: vec![],
            ambitos: vec![],
            tipos: vec![c("WS", "Estación de trabajo")],
            torres: ["A", "B", "C", "D"].iter().map(|t| c(t, &format!("Torre {t}"))).collect(),
            usos: vec![],
        }
    }
}

impl Nomenclatura {
    pub fn lista(&self, clave: &str) -> &[Codigo] {
        match clave {
            "sedes" => &self.sedes,
            "ambitos" => &self.ambitos,
            "tipos" => &self.tipos,
            "torres" => &self.torres,
            "usos" => &self.usos,
            _ => &[],
        }
    }
    fn lista_mut(&mut self, clave: &str) -> Option<&mut Vec<Codigo>> {
        Some(match clave {
            "sedes" => &mut self.sedes,
            "ambitos" => &mut self.ambitos,
            "tipos" => &mut self.tipos,
            "torres" => &mut self.torres,
            "usos" => &mut self.usos,
            _ => return None,
        })
    }
}

pub fn leer(db: &Db) -> rusqlite::Result<Nomenclatura> {
    let t: Option<String> = db.con.query_row("SELECT valor FROM ajustes WHERE clave = ?1", params![AJUSTE], |f| f.get(0)).optional()?;
    Ok(t.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

fn escribir(con: &Connection, n: &Nomenclatura) -> rusqlite::Result<()> {
    con.execute(
        "INSERT INTO ajustes (clave, valor) VALUES (?1, ?2) ON CONFLICT (clave) DO UPDATE SET valor = excluded.valor",
        params![AJUSTE, serde_json::to_string(n).unwrap_or_default()],
    )?;
    Ok(())
}

fn titulo(lista: &str) -> &'static str {
    LISTAS.iter().find(|l| l.0 == lista).map(|l| l.1).unwrap_or("")
}

/// Agrega un codigo o cambia su significado. Err = que corregir.
pub fn guardar(db: &Db, quien: &str, lista: &str, codigo: &str, nombre: &str) -> rusqlite::Result<Result<String, String>> {
    let codigo = codigo.trim().to_uppercase();
    let nombre = nombre.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut n = leer(db)?;
    let Some(l) = n.lista_mut(lista) else { return Ok(Err("Esa lista no existe.".into())) };
    if codigo.is_empty() || codigo.len() > 6 || !codigo.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
        return Ok(Err("El código va con letras sin tilde o números, hasta 6.".into()));
    }
    if nombre.is_empty() || nombre.chars().count() > 60 || nombre.chars().any(char::is_control) {
        return Ok(Err("Escribe qué significa el código, en menos de 60 letras.".into()));
    }
    match l.iter().position(|c| c.codigo == codigo) {
        Some(i) => l[i].nombre = nombre.clone(),
        None if l.len() >= MAX_CODIGOS => return Ok(Err("Esa lista ya tiene demasiados códigos.".into())),
        None => l.push(Codigo { codigo: codigo.clone(), nombre: nombre.clone() }),
    }
    let t = db.con.unchecked_transaction()?;
    escribir(&t, &n)?;
    historial::anotar(&t, quien, historial::KIT, &format!("Guardó el código {codigo} ({nombre}) en {}", titulo(lista)))?;
    t.commit()?;
    Ok(Ok(format!("Se guardó {codigo}, {nombre}.")))
}

pub fn quitar(db: &Db, quien: &str, lista: &str, codigo: &str) -> rusqlite::Result<Result<String, String>> {
    let mut n = leer(db)?;
    let Some(l) = n.lista_mut(lista) else { return Ok(Err("Esa lista no existe.".into())) };
    let antes = l.len();
    l.retain(|c| c.codigo != codigo);
    if l.len() == antes {
        return Ok(Err("Ese código ya no estaba.".into()));
    }
    let t = db.con.unchecked_transaction()?;
    escribir(&t, &n)?;
    historial::anotar(&t, quien, historial::KIT, &format!("Quitó el código {codigo} de {}", titulo(lista)))?;
    t.commit()?;
    Ok(Ok(format!("Se quitó {codigo}.")))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::almacen::pruebas::base;

    #[test]
    fn guarda_y_quita_codigos() {
        let (dir, db, _) = base("nomenclatura");
        assert_eq!(leer(&db).unwrap(), Nomenclatura::default());
        guardar(&db, "ana", "sedes", " se ", "Sede  de ejemplo").unwrap().unwrap();
        guardar(&db, "ana", "sedes", "SE", "Otra").unwrap().unwrap();
        assert_eq!(leer(&db).unwrap().sedes, [Codigo { codigo: "SE".into(), nombre: "Otra".into() }]);
        for (l, c, n) in [("sedes", "", "X"), ("sedes", "Ñ", "X"), ("sedes", "ABCDEFG", "X"), ("sedes", "AB", " "), ("otra", "AB", "X")] {
            assert!(guardar(&db, "ana", l, c, n).unwrap().is_err());
        }
        quitar(&db, "ana", "sedes", "SE").unwrap().unwrap();
        assert!(quitar(&db, "ana", "sedes", "SE").unwrap().is_err());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn mismo_formato_que_el_pendrive() {
        let n: Nomenclatura = serde_json::from_str(r#"{"version":1,"sedes":[{"codigo":"SE","nombre":"Sede de ejemplo"}],"usos":[]}"#).unwrap();
        assert_eq!(n.sedes[0].codigo, "SE");
        let v = serde_json::to_value(&n).unwrap();
        for (l, _) in LISTAS {
            assert!(v[l].is_array(), "{l}");
        }
    }
}
