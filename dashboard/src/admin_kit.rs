//! Panel > Kit base: archivos de NetSupport y Autologon, claves y nomenclatura. Las claves guardadas nunca se muestran:
//! tampoco se devuelven a la pagina si hubo un error al guardarlas.

use std::io::{Error, ErrorKind, Write};
use std::sync::Arc;

use askama::Template;
use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::{Extension, Form};
use serde::Deserialize;

use crate::almacen;
use crate::auth::Identidad;
use crate::cifrado::{self, Llave};
use crate::claves::{self, Guardada, Tipo};
use crate::deepfreeze::{self, Consola};
use crate::kit::{self, Pieza, PIEZAS};
use crate::nomenclatura::{self, Codigo, LISTAS};
use crate::respaldo;
use crate::vista::{self, tamano};
use crate::web::{comun, Comun, Falla, Pagina};
use crate::{con_db, historial, Estado};

struct PiezaVista {
    p: &'static Pieza,
    guardada: bool,
    /// Esta en la base pero su contenido no (se restauro un respaldo sin los instaladores).
    perdida: bool,
    /// "45,0 MB, subido hace 2 días, por Ana".
    detalle: String,
    /// Codigo y porcentaje de lo que quedo a medias.
    a_medias: Option<(String, i64)>,
}

struct ClaveVista {
    g: Guardada,
    /// "hace 2 días, por Ana".
    detalle: String,
}

struct ListaVista {
    clave: &'static str,
    titulo: &'static str,
    codigos: Vec<Codigo>,
}

/// Lo escrito que no es secreto, para no perderlo si hay un error.
#[derive(Default)]
struct Escrito {
    grupo: String,
    nombre: String,
    codigo: String,
}

struct Datos {
    /// "falta", "otra" o "lista".
    llave: &'static str,
    faltan: Vec<&'static str>,
    ocupado: String,
    libre: String,
    /// Porcentaje del disco en uso.
    lleno: i64,
    poco_espacio: bool,
    piezas: Vec<PiezaVista>,
    redes: Vec<ClaveVista>,
    cuentas: Vec<ClaveVista>,
    office: Vec<(String, Vec<ClaveVista>)>,
    licencia: Option<ClaveVista>,
    acceso: Option<ClaveVista>,
    listas: Vec<ListaVista>,
    consola: Consola,
    /// En que seccion va el mensaje.
    seccion: &'static str,
    mensaje: String,
    mal: bool,
    e: Escrito,
}

impl Datos {
    fn aviso(&self, seccion: &str) -> Option<&str> {
        (!self.mensaje.is_empty() && self.seccion == seccion).then_some(self.mensaje.as_str())
    }
    /// Hubo un error ahi: el formulario queda abierto.
    fn abierto(&self, seccion: &str) -> bool {
        self.mal && self.seccion == seccion
    }
}

#[derive(Template)]
#[template(path = "admin_kit.html")]
struct PaginaKit {
    comun: Comun,
    d: Datos,
}

#[derive(Template)]
#[template(path = "admin_kit_datos.html")]
struct KitDatos {
    d: Datos,
}

fn por(cuando: &str, quien: &str) -> String {
    if quien.is_empty() { vista::hace(cuando) } else { format!("{}, por {quien}", vista::hace(cuando)) }
}

async fn datos(st: &Arc<Estado>) -> Result<Datos, Falla> {
    let (archivos, a_medias, ocupado, guardadas, nom, consola) = con_db(st, |db| -> rusqlite::Result<_> {
        Ok((almacen::lista(db, "")?, almacen::a_medias(db)?, almacen::ocupado(db)?, claves::lista(db)?, nomenclatura::leer(db)?, deepfreeze::leer(db)?))
    })
    .await?;
    let faltan = kit::faltantes(&archivos, &guardadas);
    let piezas = PIEZAS
        .iter()
        .map(|p| {
            let a = archivos.iter().find(|a| a.ruta == p.ruta);
            PiezaVista {
                p,
                guardada: a.is_some_and(|a| a.presente),
                perdida: a.is_some_and(|a| !a.presente),
                detalle: a.map(|a| format!("{}, subido {}", tamano(a.bytes), por(&a.subido, &a.por))).unwrap_or_default(),
                a_medias: a_medias.iter().find(|s| s.ruta == p.ruta && s.recibidos > 0).map(|s| (s.id.clone(), s.porcentaje())),
            }
        })
        .collect();
    let de = |tipo: Tipo| guardadas.iter().filter(move |g| g.tipo == tipo).map(|g| ClaveVista { detalle: por(&g.editado, &g.por), g: g.clone() });
    let mut office: Vec<(String, Vec<ClaveVista>)> = Vec::new();
    for c in de(Tipo::Office) {
        match office.iter_mut().find(|o| o.0 == c.g.grupo) {
            Some(o) => o.1.push(c),
            None => office.push((c.g.grupo.clone(), vec![c])),
        }
    }
    let (libre, total) = almacen::espacio(&st.cfg.datos).unwrap_or((0, 0));
    let para_archivos = (libre - almacen::RESERVA).max(0);
    Ok(Datos {
        llave: match st.llave() {
            Llave::Falta => "falta",
            Llave::Otra => "otra",
            Llave::Lista(_) => "lista",
        },
        faltan,
        ocupado: tamano(ocupado),
        libre: tamano(para_archivos),
        lleno: if total > 0 { 100 - libre * 100 / total } else { 0 },
        poco_espacio: para_archivos < 2 * 1024 * 1024 * 1024,
        piezas,
        redes: de(Tipo::Red).collect(),
        cuentas: de(Tipo::Cuenta).collect(),
        licencia: de(Tipo::Licencia).next(),
        acceso: de(Tipo::Acceso).next(),
        office,
        listas: LISTAS.iter().map(|&(clave, titulo)| ListaVista { clave, titulo, codigos: nom.lista(clave).to_vec() }).collect(),
        consola,
        seccion: "",
        mensaje: String::new(),
        mal: false,
        e: Escrito::default(),
    })
}

pub async fn pagina(State(st): State<Arc<Estado>>, id: Option<Extension<Identidad>>) -> Pagina {
    let d = datos(&st).await?;
    Ok(Html(PaginaKit { comun: comun(&st, &id, "admin"), d }.render()?))
}

async fn responder(st: &Arc<Estado>, seccion: &'static str, r: Result<String, String>, e: Escrito) -> Pagina {
    let mut d = datos(st).await?;
    d.seccion = seccion;
    d.mal = r.is_err();
    if d.mal {
        d.e = e;
    }
    d.mensaje = r.unwrap_or_else(|m| m);
    Ok(Html(KitDatos { d }.render()?))
}

fn seccion(tipo: Tipo) -> &'static str {
    match tipo {
        Tipo::Red => "redes",
        Tipo::Cuenta => "cuentas",
        Tipo::Office => "office",
        Tipo::Licencia => "licencia",
        Tipo::Acceso => "acceso",
    }
}

fn cifrador(st: &Estado) -> Result<cifrado::Cifrador, Falla> {
    match st.llave() {
        Llave::Lista(c) => Ok(c),
        _ => Err(Falla(StatusCode::SERVICE_UNAVAILABLE, "El kit base está desactivado: revisa la llave del dashboard.".into())),
    }
}

/// Un formulario por tipo de clave; cada uno llena lo suyo.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct FormClave {
    tipo: String,
    grupo: String,
    nombre: String,
    clave: String,
    licenciatario: String,
    serie: String,
    max: String,
    codigo: String,
    cliente: String,
    secreto: String,
}

pub async fn guardar_clave(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(f): Form<FormClave>) -> Pagina {
    let c = cifrador(&st)?;
    let (tipo, nueva) = match f.tipo.as_str() {
        "red" => (Tipo::Red, claves::red(&f.nombre, &f.clave)),
        "cuenta" => (Tipo::Cuenta, claves::cuenta(&f.nombre, &f.clave)),
        "office" => (Tipo::Office, claves::office(&f.grupo, &f.nombre, &f.clave)),
        "licencia" => (Tipo::Licencia, claves::licencia(&f.licenciatario, &f.serie, &f.max, &f.codigo)),
        "acceso" => (Tipo::Acceso, claves::acceso(&f.cliente, &f.secreto)),
        _ => return Err(Falla(StatusCode::UNPROCESSABLE_ENTITY, "Ese tipo de clave no existe.".into())),
    };
    let r = match nueva {
        Ok(n) => Ok(con_db(&st, move |db| claves::guardar(db, &c, &id.quien, n)).await?),
        Err(m) => Err(m),
    };
    responder(&st, seccion(tipo), r, Escrito { grupo: f.grupo, nombre: f.nombre, codigo: String::new() }).await
}

#[derive(Deserialize)]
pub struct Quitar {
    id: i64,
}

pub async fn quitar_clave(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(q): Form<Quitar>) -> Pagina {
    let (tipo, m) = con_db(&st, move |db| -> rusqlite::Result<_> {
        let tipo = claves::lista(db)?.into_iter().find(|g| g.id == q.id).map(|g| g.tipo);
        Ok((tipo, claves::quitar(db, &id.quien, q.id)?))
    })
    .await?;
    // Si otra persona ya la quito, la pagina solo se pone al dia
    responder(&st, tipo.map(seccion).unwrap_or(""), Ok(m.unwrap_or_default()), Escrito::default()).await
}

#[derive(Deserialize)]
pub struct FormCodigo {
    lista: String,
    codigo: String,
    #[serde(default)]
    nombre: String,
}

pub async fn guardar_codigo(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(f): Form<FormCodigo>) -> Pagina {
    let (l, c, n) = (f.lista.clone(), f.codigo.clone(), f.nombre.clone());
    let r = con_db(&st, move |db| nomenclatura::guardar(db, &id.quien, &l, &c, &n)).await?;
    responder(&st, "nomenclatura", r, Escrito { grupo: f.lista, nombre: f.nombre, codigo: f.codigo }).await
}

pub async fn quitar_codigo(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(f): Form<FormCodigo>) -> Pagina {
    let r = con_db(&st, move |db| nomenclatura::quitar(db, &id.quien, &f.lista, &f.codigo)).await?;
    responder(&st, "nomenclatura", Ok(r.unwrap_or_else(|m| m)), Escrito::default()).await
}

#[derive(Deserialize)]
pub struct FormDeepFreeze {
    politica: String,
    /// Uno por linea.
    grupos: String,
    patron: String,
    contacto: String,
}

pub async fn guardar_deepfreeze(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(f): Form<FormDeepFreeze>) -> Pagina {
    // Si algo esta mal, lo escrito vuelve a la pagina
    let escrito = Consola { politica: f.politica.clone(), grupos: f.grupos.lines().map(str::to_string).collect(), patron: f.patron.clone(), contacto: f.contacto.clone() };
    let r = con_db(&st, move |db| deepfreeze::guardar(db, &id.quien, &f.politica, &f.grupos, &f.patron, &f.contacto)).await?;
    let mut d = datos(&st).await?;
    d.seccion = "deepfreeze";
    d.mal = r.is_err();
    if d.mal {
        d.consola = escrito;
    }
    d.mensaje = r.unwrap_or_else(|m| m);
    Ok(Html(KitDatos { d }.render()?))
}

// ------------------------------------------------------------------ archivos

#[derive(Deserialize)]
pub struct Cual {
    ruta: String,
}

pub async fn quitar_archivo(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>, Form(c): Form<Cual>) -> Pagina {
    let que = kit::pieza(&c.ruta).map(|p| p.nombre.to_string()).unwrap_or_else(|| c.ruta.clone());
    let anotar = format!("Quitó {que}");
    con_db(&st, move |db| almacen::quitar(db, &id.quien, &c.ruta, &anotar)).await?;
    responder(&st, "archivos", Ok(format!("Se quitó {que}.")), Escrito::default()).await
}

/// Descarga un archivo guardado, descifrandolo mientras se envia. Si algo no calza, la descarga se corta.
pub async fn descargar(State(st): State<Arc<Estado>>, Query(q): Query<Cual>) -> Result<Response, Falla> {
    let c = cifrador(&st)?;
    let (a, donde) = con_db(&st, move |db| -> rusqlite::Result<_> { Ok(almacen::buscar(db, &q.ruta)?.map(|a| { let r = db.ruta_archivo(&a.id); (a, r) })) })
        .await?
        .filter(|(a, _)| a.presente)
        .ok_or_else(|| Falla(StatusCode::NOT_FOUND, "Ese archivo no está guardado.".into()))?;
    let nombre: String = a.ruta.rsplit('/').next().unwrap_or("archivo").chars().map(|c| if c.is_ascii() && c != '"' { c } else { '_' }).collect();
    let cabeceras = [
        (header::CONTENT_TYPE, "application/octet-stream".to_string()),
        (header::CONTENT_LENGTH, a.bytes.to_string()),
        (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{nombre}\"")),
    ];
    let (mut canal, cuerpo) = respaldo::canal();
    tokio::task::spawn_blocking(move || {
        let avisos = canal.avisos();
        let r = almacen::leer(&donde, &c, &a.id, &a.ruta, a.bytes, |b| canal.write_all(b)).and_then(|_| canal.flush());
        if let Err(e) = r {
            if e.kind() != ErrorKind::BrokenPipe {
                eprintln!("[archivos] {}: {e}", a.ruta);
            }
            let _ = avisos.blocking_send(Err(Error::other("incompleto")));
        }
    });
    Ok((cabeceras, axum::body::Body::from_stream(cuerpo)).into_response())
}

// ------------------------------------------------------------------ llave perdida

/// Borra lo cifrado con la llave anterior, que ya no se puede leer, y parte de nuevo con la actual.
pub async fn empezar(State(st): State<Arc<Estado>>, Extension(id): Extension<Identidad>) -> Pagina {
    if !matches!(st.llave(), Llave::Otra) {
        return Err(Falla(StatusCode::CONFLICT, "La llave está bien: no hay nada que borrar.".into()));
    }
    let st2 = st.clone();
    let nueva = con_db(&st, move |db| -> rusqlite::Result<Llave> {
        let t = db.con.unchecked_transaction()?;
        t.execute_batch("DELETE FROM claves; DELETE FROM archivos; DELETE FROM subidas;")?;
        cifrado::olvidar(&t)?;
        historial::anotar(&t, &id.quien, historial::KIT, "Borró las claves y los archivos guardados con la llave anterior")?;
        t.commit()?;
        almacen::ordenar(db)?;
        cifrado::revisar(db, st2.cfg.llave.as_ref())
    })
    .await?;
    *st.llave.write().unwrap_or_else(|e| e.into_inner()) = nueva;
    responder(&st, "estado", Ok("Listo. Carga de nuevo las claves y los archivos.".into()), Escrito::default()).await
}
