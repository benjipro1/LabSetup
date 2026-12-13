//! Arma lo que muestran las pantallas a partir de las ejecuciones: estado de cada PC y avance de cada sala.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Local, Utc};
use serde_json::Value;

use crate::db::Fila;

// ------------------------------------------------------------------ fechas

fn parse(t: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(t).ok().map(|d| d.with_timezone(&Utc))
}

/// "13-12-2026 11:58" en la zona del servidor (variable TZ).
pub fn fecha(t: &str) -> String {
    parse(t).map(|d| d.with_timezone(&Local).format("%d-%m-%Y %H:%M").to_string()).unwrap_or_else(|| t.to_string())
}

pub fn hace(t: &str) -> String {
    let Some(d) = parse(t) else { return String::new() };
    let s = (Utc::now() - d).num_seconds();
    match s {
        i64::MIN..=59 => "recién".into(),
        60..=3599 => format!("hace {} min", s / 60),
        3600..=86399 => format!("hace {} h", s / 3600),
        _ => match s / 86400 {
            1 => "hace 1 día".into(),
            n => format!("hace {n} días"),
        },
    }
}

pub fn duracion(inicio: &str, fin: &str) -> String {
    match (parse(inicio), parse(fin)) {
        (Some(a), Some(b)) if b >= a => {
            let s = (b - a).num_seconds();
            if s >= 3600 { format!("{} h {} min", s / 3600, (s % 3600) / 60) } else { format!("{} min {} s", s / 60, s % 60) }
        }
        _ => String::new(),
    }
}

pub fn tamano(b: i64) -> String {
    if b >= 1024 * 1024 { format!("{:.1} MB", b as f64 / 1048576.0) } else { format!("{} KB", (b + 1023) / 1024) }
}

// ------------------------------------------------------------------ estados

/// Clase CSS de un estado (ok, aviso, error, omitido, lanzado).
pub fn clase(estado: &str) -> &'static str {
    match estado {
        "ok" => "ok",
        "aviso" => "aviso",
        "error" | "errores" | "cortado" => "error",
        "lanzado" => "lanzado",
        _ => "omitido",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstadoPc {
    F1,
    F2,
    Verificado,
    Error,
}

impl EstadoPc {
    pub fn de(f: &Fila) -> EstadoPc {
        if f.resultado != "ok" {
            return EstadoPc::Error;
        }
        match f.fase.as_str() {
            "F1" => EstadoPc::F1,
            "F2" => EstadoPc::F2,
            _ => EstadoPc::Verificado,
        }
    }
    pub fn etiqueta(self) -> &'static str {
        match self {
            EstadoPc::F1 => "Fase 1 lista",
            EstadoPc::F2 => "Fase 2 lista",
            EstadoPc::Verificado => "Verificado",
            EstadoPc::Error => "Con error",
        }
    }
    pub fn clase(self) -> &'static str {
        match self {
            EstadoPc::F1 => "f1",
            EstadoPc::F2 => "f2",
            EstadoPc::Verificado => "ok",
            EstadoPc::Error => "error",
        }
    }
}

// ------------------------------------------------------------------ PCs y salas

pub struct PcVista {
    pub equipo: String,
    pub numero: String,
    pub tipo: String,
    pub estado: EstadoPc,
    pub etiqueta: &'static str,
    pub clase: &'static str,
    pub fase: String,
    pub resultado: String,
    pub errores: i64,
    pub avisos: i64,
    pub tecnico: String,
    pub cuando: String,
    pub hace: String,
    pub serie: String,
    pub equipo_anterior: String,
    pub sala_id: String,
    /// Ultima ejecucion que trae modulos (normalmente la F2), para exportar.
    pub contenido_modulos: String,
}

pub struct Barra {
    pub clase: &'static str,
    /// Ancho en % con punto decimal (para el estilo en linea).
    pub pct: String,
    pub titulo: String,
}

pub struct SalaVista {
    pub id: String,
    /// Para la URL: `_` es "sin sala".
    pub url_id: String,
    pub nombre: String,
    pub prefijo: String,
    pub cantidad: i64,
    pub tecnicos: String,
    pub ultima: String,
    pub hace: String,
    pub activa: bool,
    pub n_f1: usize,
    pub n_f2: usize,
    pub n_verif: usize,
    pub n_error: usize,
    pub n_sin_datos: usize,
    pub total: usize,
    pub barras: Vec<Barra>,
    pub pcs: Vec<PcVista>,
    pub faltan: String,
}

fn numero(equipo: &str, prefijo: &str) -> String {
    match equipo.strip_prefix(prefijo) {
        Some(n) if !prefijo.is_empty() && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => n.to_string(),
        _ => String::new(),
    }
}

/// Estado actual de cada PC (su ejecucion mas reciente). `filas` viene ordenado del mas reciente al mas viejo.
pub fn pcs(filas: &[Fila]) -> Vec<PcVista> {
    let mut vistos: HashMap<&str, usize> = HashMap::new();
    let mut v: Vec<PcVista> = Vec::new();
    for f in filas {
        if let Some(&i) = vistos.get(f.equipo.as_str()) {
            // Completa con datos de ejecuciones anteriores del mismo PC
            let pc = &mut v[i];
            if pc.sala_id.is_empty() && !f.sala_id.is_empty() {
                pc.sala_id = f.sala_id.clone();
            }
            if pc.tipo.is_empty() {
                pc.tipo = f.tipo_equipo.clone();
            }
            if pc.contenido_modulos.is_empty() && tiene_modulos(&f.contenido) {
                pc.contenido_modulos = f.contenido.clone();
            }
            continue;
        }
        vistos.insert(&f.equipo, v.len());
        let e = EstadoPc::de(f);
        v.push(PcVista {
            equipo: f.equipo.clone(),
            numero: String::new(),
            tipo: f.tipo_equipo.clone(),
            estado: e,
            etiqueta: if f.resultado == "cortado" { "Cortado" } else { e.etiqueta() },
            clase: e.clase(),
            fase: f.fase.clone(),
            resultado: f.resultado.clone(),
            errores: f.errores,
            avisos: f.avisos,
            tecnico: f.tecnico.clone(),
            cuando: fecha(&f.momento),
            hace: hace(&f.momento),
            serie: f.serie.clone(),
            equipo_anterior: f.equipo_anterior.clone(),
            sala_id: f.sala_id.clone(),
            contenido_modulos: if tiene_modulos(&f.contenido) { f.contenido.clone() } else { String::new() },
        });
    }
    v
}

fn tiene_modulos(contenido: &str) -> bool {
    serde_json::from_str::<Value>(contenido)
        .ok()
        .and_then(|v| v.get("modulos").and_then(|m| m.as_object().map(|o| !o.is_empty())))
        .unwrap_or(false)
}

/// Avance de todas las salas (o de una) a partir de las ejecuciones.
pub fn salas(filas: &[Fila], activa_min: i64) -> Vec<SalaVista> {
    // Datos de cada sala desde su reporte mas reciente
    let mut info: BTreeMap<String, (String, String, i64)> = BTreeMap::new();
    let mut tecnicos: HashMap<String, Vec<String>> = HashMap::new();
    let mut ultima: HashMap<String, String> = HashMap::new();
    for f in filas {
        info.entry(f.sala_id.clone()).or_insert_with(|| (f.sala_nombre.clone(), f.sala_prefijo.clone(), f.sala_cantidad));
        ultima.entry(f.sala_id.clone()).or_insert_with(|| f.momento.clone());
        let t = tecnicos.entry(f.sala_id.clone()).or_default();
        if !f.tecnico.is_empty() && !t.contains(&f.tecnico) && t.len() < 3 {
            t.push(f.tecnico.clone());
        }
    }
    let mut por_sala: BTreeMap<String, Vec<PcVista>> = BTreeMap::new();
    for pc in pcs(filas) {
        por_sala.entry(pc.sala_id.clone()).or_default().push(pc);
    }
    let ahora = Utc::now();
    let mut v = Vec::new();
    for (id, (nombre, prefijo, cantidad)) in info {
        let mut lista = por_sala.remove(&id).unwrap_or_default();
        if lista.is_empty() {
            continue;
        }
        for pc in lista.iter_mut() {
            pc.numero = numero(&pc.equipo, &prefijo);
        }
        lista.sort_by(|a, b| (a.numero.is_empty(), a.numero.parse::<i64>().unwrap_or(0), &a.equipo).cmp(&(
            b.numero.is_empty(),
            b.numero.parse::<i64>().unwrap_or(0),
            &b.equipo,
        )));
        let contar = |e: EstadoPc| lista.iter().filter(|p| p.estado == e).count();
        let (n_f1, n_f2, n_verif, n_error) = (contar(EstadoPc::F1), contar(EstadoPc::F2), contar(EstadoPc::Verificado), contar(EstadoPc::Error));
        // Alumnos esperados (1..cantidad) que todavia no reportan
        let digitos = lista.iter().filter(|p| !p.numero.is_empty() && p.tipo != "profesor").map(|p| p.numero.len()).max().unwrap_or(2);
        let con_datos: HashSet<i64> = lista.iter().filter(|p| p.tipo != "profesor").filter_map(|p| p.numero.parse().ok()).collect();
        let faltan: Vec<String> = (1..=cantidad).filter(|n| !con_datos.contains(n)).map(|n| format!("{n:0digitos$}")).collect();
        let total = lista.len() + faltan.len();
        let pct = |n: usize| if total == 0 { 0.0 } else { n as f64 * 100.0 / total as f64 };
        let barras = [
            ("ok", n_verif, "verificados"),
            ("f2", n_f2, "con la fase 2 lista"),
            ("f1", n_f1, "con la fase 1 lista"),
            ("error", n_error, "con error"),
            ("sin", faltan.len(), "sin datos"),
        ]
        .into_iter()
        .filter(|b| b.1 > 0)
        .map(|(c, n, t)| Barra { clase: c, pct: format!("{:.2}", pct(n)), titulo: format!("{n} {t}") })
        .collect();
        let u = ultima.get(&id).cloned().unwrap_or_default();
        let activa = parse(&u).map(|d| (ahora - d).num_minutes() < activa_min).unwrap_or(false);
        v.push(SalaVista {
            url_id: if id.is_empty() { "_".into() } else { id.clone() },
            nombre: if id.is_empty() { "Sin sala".into() } else if nombre.is_empty() { format!("Sala {id}") } else { nombre },
            prefijo,
            cantidad,
            tecnicos: tecnicos.remove(&id).unwrap_or_default().join(", "),
            ultima: fecha(&u),
            hace: hace(&u),
            activa,
            n_f1,
            n_f2,
            n_verif,
            n_error,
            n_sin_datos: faltan.len(),
            total,
            barras,
            pcs: lista,
            faltan: faltan.join(", "),
            id,
        });
    }
    // Salas con actividad reciente primero; despues por id
    v.sort_by(|a, b| (!a.activa, a.id.is_empty(), &a.id).cmp(&(!b.activa, b.id.is_empty(), &b.id)));
    v
}

// ------------------------------------------------------------------ detalle de una ejecucion

pub struct Item {
    pub nombre: String,
    pub estado: String,
    pub clase: &'static str,
}

pub struct PasoVista {
    pub paso: String,
    pub estado: String,
    pub clase: &'static str,
    pub mensajes: Vec<String>,
}

fn items(v: &Value, campo: &str) -> Vec<Item> {
    v.get(campo)
        .and_then(|m| m.as_object())
        .map(|o| {
            o.iter()
                .map(|(k, e)| {
                    let e = e.as_str().unwrap_or("").to_string();
                    Item { nombre: k.clone(), clase: clase(&e), estado: e }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn textos(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string())).collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => vec![],
    }
}

pub fn modulos(contenido: &str) -> Vec<Item> {
    serde_json::from_str::<Value>(contenido).map(|v| items(&v, "modulos")).unwrap_or_default()
}

pub fn programas(contenido: &str) -> Vec<Item> {
    serde_json::from_str::<Value>(contenido).map(|v| items(&v, "programas")).unwrap_or_default()
}

pub fn pasos(contenido: &str) -> Vec<PasoVista> {
    let Ok(v) = serde_json::from_str::<Value>(contenido) else { return vec![] };
    let lista = match v.get("pasos") {
        Some(Value::Array(a)) => a.clone(),
        Some(o @ Value::Object(_)) => vec![o.clone()],
        _ => vec![],
    };
    lista
        .iter()
        .map(|p| {
            let estado = p.get("estado").and_then(|e| e.as_str()).unwrap_or("").to_string();
            PasoVista {
                paso: p.get("paso").and_then(|e| e.as_str()).unwrap_or("").to_string(),
                clase: clase(&estado),
                estado,
                mensajes: textos(p.get("mensajes")),
            }
        })
        .collect()
}
