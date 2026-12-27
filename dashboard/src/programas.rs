//! Programas extra que pueden instalar las salas. Cada uno es el `programa.json` del pendrive (docs/formato-datos.md) y
//! sus archivos estan en `programas/<id>/` (almacen.rs).

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::almacen::{self, Archivo};
use crate::db::{ahora, Db};
use crate::detector::{self, Detectado};
use crate::historial;

/// Carpetas de `programas/` que no son programas extra: son del kit base.
pub const RESERVADOS: [&str; 2] = ["netsupport", "autologon"];
/// Donde quedan los archivos de un programa que solo se copia.
pub const CARPETA_COPIAR: &str = "archivos";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Verificar {
    pub tipo: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub valor: String,
}

impl Default for Verificar {
    fn default() -> Self {
        Verificar { tipo: "ninguno".into(), valor: String::new() }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AccesoDirecto {
    pub nombre: String,
    pub ejecutable: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Programa {
    pub version: i64,
    pub id: String,
    pub nombre: String,
    pub tipo: String,
    pub instalador: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub argumentos: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub codigos_ok: Vec<i64>,
    pub tiempo_maximo_min: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub destino: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acceso_directo: Option<AccesoDirecto>,
    pub verificar: Verificar,
    /// Pasos despues de instalar. Se conservan tal cual.
    pub acciones: Vec<Value>,
}

impl Programa {
    pub fn carpeta(&self) -> String {
        format!("programas/{}/", self.id)
    }
    pub fn ruta_instalador(&self) -> String {
        self.carpeta() + &self.instalador
    }
    /// Archivos distintos para cada sala que pide este programa.
    pub fn archivos_por_sala(&self) -> Vec<String> {
        self.acciones.iter().filter(|a| a["tipo"] == "copiar-por-sala").filter_map(|a| a["archivo"].as_str()).filter(|a| !a.is_empty()).map(str::to_string).collect()
    }
    /// Lo que necesita para instalarse esta guardado.
    pub fn completo(&self, archivos: &[Archivo]) -> bool {
        let ruta = self.ruta_instalador();
        let carpeta = format!("{ruta}/");
        let mut suyos = archivos.iter().filter(|a| a.ruta.starts_with(&self.carpeta())).peekable();
        suyos.peek().is_some() && suyos.all(|a| a.presente) && archivos.iter().any(|a| a.ruta == ruta || (self.tipo == "copiar" && a.ruta.starts_with(&carpeta)))
    }
    /// Como se instala, dicho para una persona.
    pub fn como(&self) -> &'static str {
        match self.tipo.as_str() {
            "msi" | "exe-silencioso" => "Se instala solo",
            "copiar" => "Se copia al PC",
            "comando" => "Se ejecuta en cada PC",
            _ => "Con su asistente, a mano en cada PC",
        }
    }
}

pub fn id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 50 && !id.starts_with('-') && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !RESERVADOS.contains(&id)
}

/// "Visor de Año 3" -> "visor-de-ano-3".
fn como_id(t: &str) -> String {
    let plano = |c: char| match c {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        c => c,
    };
    let t: String = t.to_lowercase().chars().map(plano).map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let t = t.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    let t: String = t.chars().take(40).collect();
    if t.is_empty() { "programa".into() } else { t.trim_end_matches('-').into() }
}

/// Id para un programa nuevo segun el archivo o carpeta elegido. Si ese archivo quedo a medias, sale el mismo id: asi
/// se sigue donde quedo.
pub fn id_nuevo(db: &Db, elegido: &str) -> rusqlite::Result<String> {
    let base = como_id(&detector::nombre_desde_archivo(elegido));
    let usados: Vec<String> = lista(db)?.into_iter().map(|p| p.id).collect();
    let libre = |id: &String| id_valido(id) && !usados.contains(id);
    Ok(std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}-{n}"))).find(libre).unwrap_or(base))
}

pub fn lista(db: &Db) -> rusqlite::Result<Vec<Programa>> {
    let mut st = db.con.prepare_cached("SELECT datos FROM config_programas")?;
    let v = st.query_map([], |f| f.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut v: Vec<Programa> = v.iter().filter_map(|d| serde_json::from_str(d).ok()).collect();
    v.sort_by_key(|p| p.nombre.to_lowercase());
    Ok(v)
}

pub fn uno(db: &Db, id: &str) -> rusqlite::Result<Option<Programa>> {
    let d: Option<String> = db.con.query_row("SELECT datos FROM config_programas WHERE id = ?1", params![id], |f| f.get(0)).optional()?;
    Ok(d.and_then(|d| serde_json::from_str(&d).ok()))
}

pub fn guardar(db: &Db, quien: &str, p: &Programa, que: &str) -> rusqlite::Result<()> {
    let t = db.con.unchecked_transaction()?;
    t.execute(
        "INSERT INTO config_programas (id, datos, editado, por) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (id) DO UPDATE SET datos = excluded.datos, editado = excluded.editado, por = excluded.por",
        params![p.id, serde_json::to_string(p).unwrap_or_default(), ahora(), quien],
    )?;
    historial::anotar(&t, quien, historial::PROGRAMAS, que)?;
    t.commit()
}

/// Arma un programa nuevo con lo que se detecto en su instalador.
pub fn desde_instalador(id: &str, instalador: &str, d: Detectado) -> Programa {
    let con_version = d.version.is_empty() || d.nombre.chars().any(|c| c.is_ascii_digit());
    Programa {
        version: 1,
        id: id.into(),
        nombre: if con_version { d.nombre } else { format!("{} {}", d.nombre, d.version) },
        tipo: d.tipo.into(),
        instalador: instalador.into(),
        argumentos: d.argumentos.into(),
        tiempo_maximo_min: 20,
        verificar: d.verificar,
        ..Default::default()
    }
}

/// Uno que solo se copia a los PCs.
pub fn para_copiar(id: &str, nombre: &str) -> Programa {
    let destino = format!("%ProgramFiles%\\{}", nombre.replace(|c: char| r#"<>:"/\|?*"#.contains(c), " ").trim());
    Programa {
        version: 1,
        id: id.into(),
        nombre: nombre.into(),
        tipo: "copiar".into(),
        instalador: CARPETA_COPIAR.into(),
        tiempo_maximo_min: 20,
        verificar: Verificar { tipo: "archivo".into(), valor: destino.clone() },
        destino,
        ..Default::default()
    }
}

/// Lo que se puede cambiar en la pagina de un programa.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Cambios {
    pub nombre: String,
    pub tipo: String,
    pub argumentos: String,
    pub codigos: String,
    pub minutos: String,
    pub destino: String,
    pub acceso: String,
    pub ver_tipo: String,
    pub ver_valor: String,
}

impl Programa {
    /// Tipos que sirven para su archivo, con su nombre para la pagina.
    pub fn tipos(&self) -> Vec<(&'static str, &'static str)> {
        let asistente = ("asistente", "Con su asistente, a mano en cada PC");
        if self.tipo == "copiar" {
            vec![("copiar", "Se copia al PC")]
        } else if self.instalador.to_lowercase().ends_with(".msi") {
            vec![("msi", "Solo, sin ventanas"), asistente]
        } else {
            vec![("exe-silencioso", "Solo, sin ventanas"), asistente, ("comando", "Ejecutarlo oculto, tal cual")]
        }
    }

    pub fn cambiar(&self, c: &Cambios) -> Result<Programa, String> {
        let mut p = self.clone();
        p.nombre = c.nombre.split_whitespace().collect::<Vec<_>>().join(" ");
        if p.nombre.is_empty() || p.nombre.chars().count() > 80 {
            return Err("Escribe el nombre del programa (hasta 80 letras).".into());
        }
        if !p.tipos().iter().any(|t| t.0 == c.tipo) {
            return Err("Elige cómo se instala.".into());
        }
        p.tipo = c.tipo.clone();
        p.argumentos = c.argumentos.trim().into();
        if p.tipo == "exe-silencioso" && p.argumentos.is_empty() {
            return Err("Para que se instale solo hay que indicar sus opciones de instalación (en Opciones avanzadas). Si no las conoces, elige «Con su asistente».".into());
        }
        p.codigos_ok = c.codigos.split([',', ' ', ';']).filter(|x| !x.is_empty()).map(|x| x.parse().map_err(|_| "Los códigos de salida son números separados por comas.".to_string())).collect::<Result<_, _>>()?;
        p.tiempo_maximo_min = c.minutos.trim().parse().ok().filter(|m| (1..=240).contains(m)).ok_or("El tiempo máximo va entre 1 y 240 minutos.")?;
        p.verificar = match (c.ver_tipo.as_str(), c.ver_valor.trim()) {
            ("ninguno", _) => Verificar::default(),
            ("archivo" | "desinstalar", "") => return Err("Escribe qué buscar para saber si quedó instalado.".into()),
            (t @ ("archivo" | "desinstalar"), v) => Verificar { tipo: t.into(), valor: v.into() },
            _ => return Err("Elige cómo se comprueba.".into()),
        };
        if p.tipo == "copiar" {
            p.destino = c.destino.trim().into();
            if p.destino.is_empty() {
                return Err("Escribe en qué carpeta del PC se copia.".into());
            }
            let ejecutable = c.acceso.trim().replace('/', "\\");
            p.acceso_directo = (!ejecutable.is_empty()).then(|| AccesoDirecto { nombre: p.nombre.clone(), ejecutable });
        }
        if [&p.argumentos, &p.destino, &p.verificar.valor].iter().any(|t| t.chars().count() > 500 || t.chars().any(char::is_control)) {
            return Err("Hay un texto demasiado largo o con caracteres que no van.".into());
        }
        Ok(p)
    }
}

/// Elimina un programa y sus archivos. Err = salas que lo usan.
pub fn eliminar(db: &Db, quien: &str, p: &Programa, usan: &[String]) -> rusqlite::Result<Result<(), String>> {
    if !usan.is_empty() {
        return Ok(Err(format!("No se puede eliminar: lo {} {}. Quítalo de ahí primero.", if usan.len() == 1 { "usa" } else { "usan" }, usan.join(", "))));
    }
    let t = db.con.unchecked_transaction()?;
    t.execute("DELETE FROM config_programas WHERE id = ?1", params![p.id])?;
    historial::anotar(&t, quien, historial::PROGRAMAS, &format!("Eliminó el programa {}", p.nombre))?;
    t.commit()?;
    almacen::quitar_carpeta(db, &p.carpeta(), &[])?;
    Ok(Ok(()))
}

#[cfg(test)]
pub mod pruebas {
    use super::*;
    use crate::almacen::pruebas::{base, subir};

    #[test]
    fn mismo_formato_que_el_pendrive() {
        for t in [include_str!("../../ejemplos/LabSetup/programas/7zip/programa.json"), include_str!("../../ejemplos/LabSetup/programas/visor-ejemplo/programa.json")] {
            let v: Value = serde_json::from_str(t).unwrap();
            let p: Programa = serde_json::from_str(t).unwrap();
            assert_eq!(serde_json::to_value(&p).unwrap(), v);
        }
        let p: Programa = serde_json::from_str(include_str!("../../ejemplos/LabSetup/programas/visor-ejemplo/programa.json")).unwrap();
        assert_eq!(p.archivos_por_sala(), ["config.ini"]);
    }

    #[test]
    fn ids() {
        let (dir, db, _) = base("ids");
        assert_eq!(id_nuevo(&db, "vlc-3.0.24-win64.exe").unwrap(), "vlc");
        assert_eq!(id_nuevo(&db, "NetSupport.exe").unwrap(), "netsupport-2");
        assert_eq!(id_nuevo(&db, "Año Ñandú").unwrap(), "ano-nandu");
        assert_eq!(id_nuevo(&db, "¿?").unwrap(), "programa");
        guardar(&db, "ana", &para_copiar("vlc", "VLC"), "x").unwrap();
        assert_eq!(id_nuevo(&db, "vlc-3.0.24-win64.exe").unwrap(), "vlc-2");
        for no in ["", "netsupport", "Vlc", "a b", "../x", "-x"] {
            assert!(!id_valido(no), "{no}");
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn cambia_y_elimina() {
        let (dir, db, c) = base("programas");
        let d = Detectado { tipo: "asistente", argumentos: "", nombre: "Visor".into(), version: "3.1".into(), verificar: Verificar::default() };
        let p = desde_instalador("visor", "visor.exe", d);
        assert_eq!(p.nombre, "Visor 3.1");
        subir(&db, &c, "programas/visor/visor.exe", b"MZ").unwrap();
        guardar(&db, "ana", &p, "Agregó").unwrap();
        assert!(p.completo(&almacen::lista(&db, "").unwrap()));
        let bien = || Cambios { nombre: " Visor  3 ".into(), tipo: "exe-silencioso".into(), argumentos: "/S".into(), minutos: "10".into(), ver_tipo: "ninguno".into(), ..Default::default() };
        let q = p.cambiar(&bien()).unwrap();
        assert_eq!((q.nombre.as_str(), q.tiempo_maximo_min), ("Visor 3", 10));
        assert!(p.cambiar(&Cambios { argumentos: "".into(), ..bien() }).unwrap_err().contains("Opciones avanzadas"));
        assert!(p.cambiar(&Cambios { tipo: "msi".into(), ..bien() }).is_err());
        assert!(p.cambiar(&Cambios { minutos: "0".into(), ..bien() }).is_err());
        assert!(p.cambiar(&Cambios { codigos: "0, x".into(), ..bien() }).is_err());
        assert!(eliminar(&db, "ana", &p, &["Laboratorio 101".into()]).unwrap().is_err());
        eliminar(&db, "ana", &p, &[]).unwrap().unwrap();
        assert!(lista(&db).unwrap().is_empty() && almacen::lista(&db, "").unwrap().is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn copiar_una_carpeta() {
        let (dir, db, c) = base("copiar");
        let p = para_copiar("editor", "Editor: portátil");
        assert_eq!(p.destino, "%ProgramFiles%\\Editor  portátil");
        assert!(!p.completo(&almacen::lista(&db, "").unwrap()));
        subir(&db, &c, "programas/editor/archivos/bin/editor.exe", b"MZ").unwrap();
        assert!(p.completo(&almacen::lista(&db, "").unwrap()));
        std::fs::remove_dir_all(dir).ok();
    }
}
