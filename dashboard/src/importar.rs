//! Panel > Importar: trae una carpeta `LabSetup` (un pendrive) o `LabSetup-datos` (del programa anterior). El navegador
//! lee la carpeta, sube los archivos como siempre (subidas.rs) y manda aqui los datos: claves, codigos, programas y salas.

use std::collections::BTreeMap;
use std::sync::Arc;

use askama::Template;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Html;
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::almacen::{self, Rechazo};
use crate::auth::Identidad;
use crate::cifrado::{Cifrador, Llave};
use crate::claves::{self, Tipo};
use crate::config_salas::{self, Escrito, Sala};
use crate::db::Db;
use crate::nomenclatura::{self, LISTAS};
use crate::programas::{self, Programa};
use crate::web::{comun, Comun, Pagina};
use crate::{con_db, Estado};

#[derive(Template)]
#[template(path = "admin_importar.html")]
struct PaginaImportar {
    comun: Comun,
    con_llave: bool,
    /// Rutas de los archivos del kit base, separadas por coma.
    piezas: String,
}

pub async fn pagina(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>) -> Pagina {
    let piezas = crate::kit::PIEZAS.iter().map(|p| p.ruta).collect::<Vec<_>>().join(",");
    Ok(Html(PaginaImportar { comun: comun(&st, &id, "admin"), con_llave: matches!(st.llave(), Llave::Lista(_)), piezas }.render()?))
}

/// Que hay ya en el dashboard, para no reemplazarlo sin avisar.
pub async fn que_hay(State(st): State<Arc<Estado>>) -> Result<Json<Value>, Rechazo> {
    Ok(con_db(&st, |db| -> rusqlite::Result<_> {
        Ok(Json(json!({
            "salas": config_salas::lista(db)?.into_iter().map(|s| s.id).collect::<Vec<_>>(),
            "programas": programas::lista(db)?.into_iter().map(|p| p.id).collect::<Vec<_>>(),
            "kit": almacen::lista(db, "programas/")?.into_iter().filter(|a| a.presente).map(|a| a.ruta).collect::<Vec<_>>(),
            "claves": claves::lista(db)?.len(),
        })))
    })
    .await?)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Secretos {
    redes: BTreeMap<String, String>,
    cuentas: BTreeMap<String, String>,
    office: BTreeMap<String, Vec<ClaveOffice>>,
    netsupport: BTreeMap<String, String>,
    dashboard: BTreeMap<String, String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ClaveOffice {
    nombre: String,
    clave: String,
}

/// Un `programa.json` o `sala.json` y los archivos que venian con el, con su ruta completa en el pendrive.
#[derive(Deserialize)]
struct ConArchivos {
    datos: Value,
    archivos: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Carpeta {
    secretos: Option<Value>,
    nomenclatura: Option<Value>,
    programas: Vec<ConArchivos>,
    salas: Vec<ConArchivos>,
}

/// Lo que se trajo y lo que no. Los mensajes nunca llevan una clave.
#[derive(Default)]
struct Resultado {
    bien: Vec<String>,
    mal: Vec<String>,
}

fn importar_claves(db: &Db, c: &Cifrador, quien: &str, v: Value, r: &mut Resultado) -> rusqlite::Result<()> {
    let Ok(s) = serde_json::from_value::<Secretos>(v) else {
        r.mal.push("No se entiende el archivo de claves (config/secretos.json).".into());
        return Ok(());
    };
    let mut nuevas = Vec::new();
    for (n, k) in &s.redes {
        nuevas.push((claves::describir(Tipo::Red, "", n), claves::red(n, k)));
    }
    for (n, k) in &s.cuentas {
        nuevas.push((claves::describir(Tipo::Cuenta, "", n), claves::cuenta(n, k)));
    }
    for (g, l) in &s.office {
        for o in l {
            let nombre = if o.nombre.trim().is_empty() { "Office" } else { &o.nombre };
            nuevas.push((claves::describir(Tipo::Office, g, nombre), claves::office(g, nombre, &o.clave)));
        }
    }
    let t = |m: &BTreeMap<String, String>, k: &str| m.get(k).map(|x| x.trim().to_string()).unwrap_or_default();
    let n = &s.netsupport;
    if n.values().any(|x| !x.trim().is_empty()) {
        nuevas.push((claves::describir(Tipo::Licencia, "", ""), claves::licencia(&t(n, "licenciatario"), &t(n, "serie"), &t(n, "maxClientes"), &t(n, "codigoAutorizacion"))));
    }
    let (id, secreto) = (t(&s.dashboard, "cfAccessClientId"), t(&s.dashboard, "cfAccessClientSecret"));
    if !id.is_empty() {
        nuevas.push((claves::describir(Tipo::Acceso, "", ""), claves::acceso(&id, &secreto)));
    }
    let mut van = 0;
    for (que, x) in nuevas {
        match x {
            Ok(x) => {
                claves::guardar(db, c, quien, x)?;
                van += 1;
            }
            Err(m) => r.mal.push(format!("No se trajo {que}. {}", m.replace(" Escríbela de nuevo.", ""))),
        }
    }
    if van > 0 {
        r.bien.push(if van == 1 { "1 clave".into() } else { format!("{van} claves") });
    }
    Ok(())
}

fn importar_codigos(db: &Db, quien: &str, v: &Value, r: &mut Resultado) -> rusqlite::Result<()> {
    let mut van = 0;
    for (lista, _) in LISTAS {
        for x in v[lista].as_array().into_iter().flatten() {
            let (codigo, nombre) = (x["codigo"].as_str().unwrap_or(""), x["nombre"].as_str().unwrap_or(""));
            match nomenclatura::guardar(db, quien, lista, codigo, if nombre.trim().is_empty() { codigo } else { nombre })? {
                Ok(_) => van += 1,
                Err(m) => r.mal.push(format!("No se trajo el código «{codigo}». {m}")),
            }
        }
    }
    if van > 0 {
        r.bien.push(format!("{van} códigos para los nombres"));
    }
    Ok(())
}

fn importar_programa(db: &Db, quien: &str, x: ConArchivos, r: &mut Resultado) -> rusqlite::Result<()> {
    let Ok(mut p) = serde_json::from_value::<Programa>(x.datos) else {
        r.mal.push("Un programa tiene datos que no se entienden.".into());
        return Ok(());
    };
    p.version = 1;
    if !programas::id_valido(&p.id) || p.nombre.trim().is_empty() || !["msi", "exe-silencioso", "asistente", "copiar", "comando"].contains(&p.tipo.as_str()) {
        r.mal.push(format!("El programa «{}» tiene datos que no se entienden.", if p.nombre.is_empty() { &p.id } else { &p.nombre }));
        return Ok(());
    }
    if !(1..=240).contains(&p.tiempo_maximo_min) {
        p.tiempo_maximo_min = 20;
    }
    almacen::quitar_carpeta(db, &p.carpeta(), &x.archivos)?;
    programas::guardar(db, quien, &p, &format!("Importó el programa {}", p.nombre))?;
    if !p.completo(&almacen::lista(db, &p.carpeta())?) {
        r.mal.push(format!("{} quedó sin su instalador: súbelo en Configurar, Programas.", p.nombre));
    }
    r.bien.push(p.nombre);
    Ok(())
}

fn importar_sala(db: &Db, quien: &str, x: ConArchivos, r: &mut Resultado) -> rusqlite::Result<()> {
    let Ok(s) = serde_json::from_value::<Sala>(x.datos) else {
        r.mal.push("Una sala tiene datos que no se entienden.".into());
        return Ok(());
    };
    let existe = config_salas::una(db, &s.id)?.is_some();
    // Lo mismo que si se hubiera escrito en el asistente
    let e = Escrito { original: if existe { s.id.clone() } else { String::new() }, ..Escrito::de(&s) };
    match config_salas::guardar_como(db, quien, &s.configurada_por, &e, "Importó")? {
        Ok(s) => {
            almacen::quitar_carpeta(db, &s.carpeta(), &x.archivos)?;
            r.bien.push(s.nombre);
        }
        Err(m) => r.mal.push(format!("No se trajo {}. {}", if s.nombre.is_empty() { &s.id } else { &s.nombre }, m.1)),
    }
    Ok(())
}

pub async fn importar(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Json(f): Json<Carpeta>) -> Result<Json<Value>, Rechazo> {
    let Llave::Lista(c) = st.llave() else { return Err(Rechazo(StatusCode::SERVICE_UNAVAILABLE, "El kit base está desactivado: revisa la llave del dashboard.".into())) };
    let r = con_db(&st, move |db| -> rusqlite::Result<Resultado> {
        let mut r = Resultado::default();
        if let Some(v) = f.secretos {
            importar_claves(db, &c, &id.quien, v, &mut r)?;
        }
        if let Some(v) = f.nomenclatura {
            importar_codigos(db, &id.quien, &v, &mut r)?;
        }
        // Primero los programas: las salas solo se quedan con los que existen
        for x in f.programas {
            importar_programa(db, &id.quien, x, &mut r)?;
        }
        for x in f.salas {
            importar_sala(db, &id.quien, x, &mut r)?;
        }
        Ok(r)
    })
    .await?;
    Ok(Json(json!({ "bien": r.bien, "mal": r.mal })))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::almacen::pruebas::{base, subir};

    #[test]
    fn trae_el_pendrive_de_ejemplo() {
        let (dir, db, c) = base("importar");
        let mut r = Resultado::default();
        let leer = |t: &str| serde_json::from_str::<Value>(t).unwrap();
        importar_claves(&db, &c, "ana", leer(include_str!("../../ejemplos/LabSetup/config/secretos.ejemplo.json")), &mut r).unwrap();
        importar_codigos(&db, "ana", &leer(include_str!("../../ejemplos/LabSetup/config/nomenclatura.json")), &mut r).unwrap();
        assert_eq!((r.mal.len(), claves::lista(&db).unwrap().len()), (0, 6), "{:?}", r.mal);
        for (f, t) in [("7z2408-x64.exe", include_str!("../../ejemplos/LabSetup/programas/7zip/programa.json")), ("VisorEjemplo.msi", include_str!("../../ejemplos/LabSetup/programas/visor-ejemplo/programa.json"))] {
            let d = leer(t);
            let ruta = format!("programas/{}/{f}", d["id"].as_str().unwrap());
            subir(&db, &c, &ruta, b"MZ").unwrap();
            importar_programa(&db, "ana", ConArchivos { datos: d, archivos: vec![ruta] }, &mut r).unwrap();
        }
        for t in [include_str!("../../ejemplos/LabSetup/salas/Sala101/sala.json"), include_str!("../../ejemplos/LabSetup/salas/Sala102/sala.json")] {
            importar_sala(&db, "ana", ConArchivos { datos: leer(t), archivos: vec![] }, &mut r).unwrap();
        }
        assert_eq!(r.mal, Vec::<String>::new());
        let s = config_salas::una(&db, "101").unwrap().unwrap();
        assert_eq!((s.configurada_por.as_str(), s.programas.len(), s.modulos.office.productos_sin_clave.len()), ("Ana Pérez", 2, 1));
        assert_eq!(config_salas::una(&db, "102").unwrap().unwrap().nomenclatura.prefijo, "SEDWSB00LC02");
        // Otra vez: reemplaza, no duplica
        importar_sala(&db, "ana", ConArchivos { datos: leer(include_str!("../../ejemplos/LabSetup/salas/Sala101/sala.json")), archivos: vec![] }, &mut r).unwrap();
        assert_eq!((r.mal.len(), config_salas::lista(&db).unwrap().len()), (0, 2));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn explica_lo_que_no_trae_sin_mostrar_claves() {
        let (dir, db, c) = base("importar-mal");
        let mut r = Resultado::default();
        importar_claves(&db, &c, "ana", json!({ "redes": { "RED": "SECRETO" }, "cuentas": { "sin-dominio": "SECRETO" }, "office": { "o": [{ "nombre": "P", "clave": "SECRETO" }] }, "netsupport": { "serie": "SECRETO" } }), &mut r).unwrap();
        assert_eq!(r.mal.len(), 4);
        assert!(r.mal.iter().all(|m| !m.contains("SECRETO")), "{:?}", r.mal);
        importar_programa(&db, "ana", ConArchivos { datos: json!({ "id": "../x", "nombre": "X", "tipo": "msi" }), archivos: vec![] }, &mut r).unwrap();
        importar_sala(&db, "ana", ConArchivos { datos: json!({ "id": "1/2" }), archivos: vec![] }, &mut r).unwrap();
        assert_eq!((r.mal.len(), r.bien.len()), (6, 0));
        std::fs::remove_dir_all(dir).ok();
    }
}
