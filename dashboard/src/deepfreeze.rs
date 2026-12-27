//! Deep Freeze Cloud: cada sala usa un instalador propio, hecho en la consola con el grupo de esa sala. No todos tienen
//! acceso a la consola, asi que el asistente arma lo que hay que pedirle a un administrador de ella. Aqui van los datos de
//! la consola que se repiten (politica, grupos padre), que escribe un administrador del dashboard en el kit base.

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::config_salas::Sala;
use crate::db::Db;
use crate::historial;

const AJUSTE: &str = "deepfreeze";
const PATRON: &str = "LAB {sala}";
const MAX_GRUPOS: usize = 60;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Consola {
    pub politica: String,
    /// Grupos de los que puede depender el de una sala (Parent Group).
    pub grupos: Vec<String>,
    /// Como se llama el grupo de cada sala. Vacio = `LAB {sala}`.
    pub patron: String,
    /// A quien pedirle el instalador.
    pub contacto: String,
}

fn limpio(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Consola {
    pub fn patron(&self) -> &str {
        if self.patron.is_empty() { PATRON } else { &self.patron }
    }

    /// El grupo de una sala: el que le pusieron o el que le toca por su numero.
    pub fn grupo(&self, s: &Sala) -> String {
        let g = &s.modulos.deepfreeze.grupo;
        if g.is_empty() { self.patron().replace("{sala}", &s.id) } else { g.clone() }
    }

    /// Lo que hay que enviarle al administrador de la consola.
    pub fn solicitud(&self, s: &Sala) -> String {
        let mut v = vec![
            format!("Hola. Necesito el instalador de Deep Freeze Cloud para la sala {}{}.", s.id, if s.tiene_nombre() { format!(" ({})", s.nombre) } else { String::new() }),
            String::new(),
            format!("Grupo (Group Name): {}", self.grupo(s)),
        ];
        let padre = &s.modulos.deepfreeze.grupo_padre;
        if !padre.is_empty() {
            v.push(format!("Depende de (Parent Group): {padre}"));
        }
        if !self.politica.is_empty() {
            v.push(format!("Política (Enforced Policy): {}", self.politica));
        }
        v.push("Descarga (Download Agent): Windows, «Download the installer to install on any computer»".into());
        v.extend([String::new(), "Si el grupo todavía no existe, hay que crearlo antes. Gracias.".into()]);
        v.join("\n")
    }
}

pub fn leer(db: &Db) -> rusqlite::Result<Consola> {
    let t: Option<String> = db.con.query_row("SELECT valor FROM ajustes WHERE clave = ?1", params![AJUSTE], |f| f.get(0)).optional()?;
    Ok(t.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

/// Lo escrito en el kit base: `grupos` trae uno por linea. Err = que corregir.
pub fn guardar(db: &Db, quien: &str, politica: &str, grupos: &str, patron: &str, contacto: &str) -> rusqlite::Result<Result<String, String>> {
    let mut c = Consola { politica: limpio(politica), grupos: vec![], patron: limpio(patron), contacto: limpio(contacto) };
    for g in grupos.lines().map(limpio).filter(|g| !g.is_empty()) {
        if !c.grupos.iter().any(|x| x.eq_ignore_ascii_case(&g)) {
            c.grupos.push(g);
        }
    }
    if c.patron == PATRON {
        c.patron.clear();
    }
    if !c.patron.is_empty() && !c.patron.contains("{sala}") {
        return Ok(Err("El nombre del grupo tiene que llevar {sala}, que se cambia por el número. Por ejemplo LAB {sala}.".into()));
    }
    if c.grupos.len() > MAX_GRUPOS {
        return Ok(Err(format!("Son demasiados grupos: hasta {MAX_GRUPOS}.")));
    }
    if [&c.politica, &c.patron, &c.contacto].into_iter().chain(&c.grupos).any(|t| t.chars().count() > 80 || t.chars().any(char::is_control)) {
        return Ok(Err("Cada dato puede tener hasta 80 letras.".into()));
    }
    let t = db.con.unchecked_transaction()?;
    t.execute(
        "INSERT INTO ajustes (clave, valor) VALUES (?1, ?2) ON CONFLICT (clave) DO UPDATE SET valor = excluded.valor",
        params![AJUSTE, serde_json::to_string(&c).unwrap_or_default()],
    )?;
    historial::anotar(&t, quien, historial::KIT, "Guardó los datos de Deep Freeze Cloud")?;
    t.commit()?;
    Ok(Ok("Se guardaron los datos de Deep Freeze Cloud.".into()))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::almacen::pruebas::base;
    use crate::config_salas::pruebas::escrito;
    use crate::config_salas::Escrito;

    #[test]
    fn que_pedir_para_una_sala() {
        let (dir, db, _) = base("deepfreeze");
        let e = Escrito { deepfreeze: true, nombre: "Redes".into(), ..escrito("11") };
        // Sin datos de la consola igual se puede pedir
        let t = leer(&db).unwrap().solicitud(&e.sala());
        assert!(t.contains("sala 111 (Redes).") && t.contains("Group Name): LAB 111") && !t.contains("Parent") && !t.contains("Policy"), "{t}");
        guardar(&db, "ana", " Politica  Ejemplo ", "INFORMATICA\n\nredes \nREDES\n", "Sala {sala}", "Ana").unwrap().unwrap();
        let c = leer(&db).unwrap();
        assert_eq!((c.politica.as_str(), c.grupos.len(), c.contacto.as_str()), ("Politica Ejemplo", 2, "Ana"));
        let t = c.solicitud(&Escrito { grupo_padre: "INFORMATICA".into(), ..e.clone() }.sala());
        assert!(t.contains("Group Name): Sala 111") && t.contains("Parent Group): INFORMATICA") && t.contains("Policy): Politica Ejemplo"), "{t}");
        assert_eq!(c.grupo(&Escrito { grupo: " 111 ".into(), ..e }.sala()), "111");
        assert!(guardar(&db, "ana", "", "", "LAB", "").unwrap().is_err() && guardar(&db, "ana", &"x".repeat(81), "", "", "").unwrap().is_err());
        std::fs::remove_dir_all(dir).ok();
    }
}
