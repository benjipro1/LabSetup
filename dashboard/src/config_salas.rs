//! Salas configuradas desde el dashboard: el `sala.json` del pendrive (docs/formato-datos.md), lo que se escribe en el
//! asistente y la revision de que no falte nada antes de ir a la sala.

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::almacen::{self, Archivo};
use crate::claves::{self, Guardada, Tipo};
use crate::db::{ahora, Db};
use crate::programas::{self, Programa};
use crate::salas::MAX_EQUIPOS;
use crate::{historial, kit};

/// Windows no acepta nombres de equipo mas largos.
pub const MAX_NOMBRE: usize = 15;

fn vacio(t: &String) -> bool {
    t.is_empty()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Sala {
    pub version: i64,
    pub id: String,
    pub nombre: String,
    pub configurada_por: String,
    pub actualizada: String,
    pub nomenclatura: Nombres,
    pub red: Red,
    pub dominio: Dominio,
    pub autologon: Autologon,
    pub modulos: Modulos,
    pub programas: Vec<ProgramaSala>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Nombres {
    pub sede: String,
    pub ambito: String,
    pub tipo: String,
    pub torre: String,
    pub piso: String,
    pub uso: String,
    pub codigo_sala: String,
    pub prefijo: String,
    pub digitos_equipo: i64,
    pub numero_profesor: String,
    pub cantidad_equipos: i64,
}

impl Default for Nombres {
    fn default() -> Self {
        let v = String::new;
        Nombres { sede: v(), ambito: v(), tipo: v(), torre: v(), piso: v(), uso: v(), codigo_sala: v(), prefijo: v(), digitos_equipo: 2, numero_profesor: v(), cantidad_equipos: 30 }
    }
}

impl Nombres {
    pub fn calculado(&self) -> String {
        [&self.sede, &self.ambito, &self.tipo, &self.torre, &self.piso, &self.uso, &self.codigo_sala].iter().map(|p| p.trim()).collect::<String>().to_uppercase()
    }
    pub fn prefijo_efectivo(&self) -> String {
        if self.prefijo.trim().is_empty() { self.calculado() } else { self.prefijo.trim().to_uppercase() }
    }
    pub fn equipo(&self, n: i64) -> String {
        format!("{}{n:0ancho$}", self.prefijo_efectivo(), ancho = self.digitos_equipo.clamp(1, 4) as usize)
    }
    /// Nombre del PC del profesor (None = no hay).
    pub fn profesor(&self) -> Option<String> {
        self.numero_profesor.trim().parse().ok().map(|n| self.equipo(n))
    }
    pub fn largo(&self) -> usize {
        self.prefijo_efectivo().len() + self.digitos_equipo.clamp(1, 4) as usize
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Red {
    pub tipo: String,
    #[serde(skip_serializing_if = "vacio")]
    pub ssid: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Dominio {
    pub unir: bool,
    #[serde(skip_serializing_if = "vacio")]
    pub fqdn: String,
    #[serde(skip_serializing_if = "vacio")]
    pub netbios: String,
    #[serde(skip_serializing_if = "vacio")]
    pub ou: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Autologon {
    #[serde(skip_serializing_if = "vacio")]
    pub alumno: String,
    #[serde(skip_serializing_if = "vacio")]
    pub profesor: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Modulos {
    pub netsupport: NetSupport,
    pub office: Office,
    pub deepfreeze: DeepFreeze,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct NetSupport {
    pub activo: bool,
    #[serde(skip_serializing_if = "vacio")]
    pub room_spec: String,
    pub tutor_en_profesor: bool,
}

impl Default for NetSupport {
    fn default() -> Self {
        NetSupport { activo: false, room_spec: String::new(), tutor_en_profesor: true }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Office {
    pub activo: bool,
    #[serde(skip_serializing_if = "vacio")]
    pub claves: String,
    pub productos_sin_clave: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct DeepFreeze {
    pub activo: bool,
    #[serde(skip_serializing_if = "vacio")]
    pub instalador: String,
    pub en_profesor: bool,
    /// Grupo de la sala en Deep Freeze Cloud, si no es el que le toca por su numero (ver deepfreeze.rs).
    #[serde(skip_serializing_if = "vacio")]
    pub grupo: String,
    /// De que grupo depende.
    #[serde(skip_serializing_if = "vacio")]
    pub grupo_padre: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProgramaSala {
    pub id: String,
    #[serde(default = "todos")]
    pub aplica_a: String,
}

fn todos() -> String {
    "todos".into()
}

impl Sala {
    pub fn carpeta(&self) -> String {
        carpeta(&self.id)
    }
    /// Le pusieron un nombre distinto de "Sala 101".
    pub fn tiene_nombre(&self) -> bool {
        self.nombre != format!("Sala {}", self.id)
    }
    pub fn archivo_deepfreeze(&self) -> &str {
        self.modulos.deepfreeze.instalador.rsplit('/').next().unwrap_or("")
    }
}

pub fn carpeta(id: &str) -> String {
    format!("salas/Sala{id}/")
}

fn simple(t: &str, max: usize) -> bool {
    !t.is_empty() && t.len() <= max && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Numero de sala segun el piso y su codigo: piso 02 y codigo 11 = 211.
fn id_calculado(n: &Nombres) -> String {
    let piso = n.piso.trim();
    format!("{}{}", piso.parse::<i64>().map(|p| p.to_string()).unwrap_or(piso.into()), n.codigo_sala.trim())
}

// ------------------------------------------------------------------ asistente

/// Lo escrito en el asistente. `original`: id de la sala que se edita (vacio = nueva).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Escrito {
    pub original: String,
    pub sede: String,
    pub ambito: String,
    pub tipo: String,
    pub torre: String,
    pub piso: String,
    pub uso: String,
    pub codigo: String,
    pub nombre: String,
    /// Solo si la sala no sigue la regla normal.
    pub id: String,
    pub prefijo: String,
    pub digitos: String,
    pub cantidad: String,
    pub profesor: bool,
    pub numero_profesor: String,
    /// "wifi" o "cable".
    pub red: String,
    pub ssid: String,
    /// "si" o "no".
    pub dominio: String,
    pub fqdn: String,
    pub netbios: String,
    pub ou: String,
    pub alumno: String,
    pub cuenta_profesor: String,
    pub netsupport: bool,
    pub room: String,
    pub tutor: bool,
    pub office: bool,
    pub conjunto: String,
    pub sin_clave: String,
    pub deepfreeze: bool,
    /// Nombre del archivo elegido.
    pub instalador: String,
    pub deepfreeze_profesor: bool,
    pub grupo: String,
    pub grupo_padre: String,
    pub programas: Vec<ProgramaSala>,
}

impl Escrito {
    /// Lo mismo, desde una sala guardada, para editarla.
    pub fn de(s: &Sala) -> Escrito {
        let n = &s.nomenclatura;
        let m = &s.modulos;
        Escrito {
            original: s.id.clone(),
            sede: n.sede.clone(),
            ambito: n.ambito.clone(),
            tipo: n.tipo.clone(),
            torre: n.torre.clone(),
            piso: n.piso.clone(),
            uso: n.uso.clone(),
            codigo: n.codigo_sala.clone(),
            nombre: if s.tiene_nombre() { s.nombre.clone() } else { String::new() },
            id: if s.id == id_calculado(n) { String::new() } else { s.id.clone() },
            prefijo: if n.prefijo_efectivo() == n.calculado() { String::new() } else { n.prefijo_efectivo() },
            digitos: n.digitos_equipo.to_string(),
            cantidad: n.cantidad_equipos.to_string(),
            profesor: !n.numero_profesor.is_empty(),
            numero_profesor: if n.numero_profesor.is_empty() { "00".into() } else { n.numero_profesor.clone() },
            red: if s.red.tipo == "cable" { "cable".into() } else { "wifi".into() },
            ssid: s.red.ssid.clone(),
            dominio: if s.dominio.unir { "si".into() } else { "no".into() },
            fqdn: s.dominio.fqdn.clone(),
            netbios: s.dominio.netbios.clone(),
            ou: s.dominio.ou.clone(),
            alumno: s.autologon.alumno.clone(),
            cuenta_profesor: s.autologon.profesor.clone(),
            netsupport: m.netsupport.activo,
            room: if m.netsupport.room_spec == room(&s.id) { String::new() } else { m.netsupport.room_spec.clone() },
            tutor: m.netsupport.tutor_en_profesor,
            office: m.office.activo,
            conjunto: m.office.claves.clone(),
            sin_clave: m.office.productos_sin_clave.join(", "),
            deepfreeze: m.deepfreeze.activo,
            instalador: s.archivo_deepfreeze().into(),
            deepfreeze_profesor: m.deepfreeze.en_profesor,
            grupo: m.deepfreeze.grupo.clone(),
            grupo_padre: m.deepfreeze.grupo_padre.clone(),
            programas: s.programas.clone(),
        }
    }

    /// Para una sala nueva parecida a otra: lo propio de esa sala va en blanco.
    pub fn parecida(s: &Sala) -> Escrito {
        Escrito { original: String::new(), codigo: String::new(), nombre: String::new(), id: String::new(), prefijo: String::new(), room: String::new(), instalador: String::new(), grupo: String::new(), ..Escrito::de(s) }
    }

    pub fn en_blanco() -> Escrito {
        Escrito { digitos: "2".into(), cantidad: "30".into(), profesor: true, numero_profesor: "00".into(), red: "wifi".into(), dominio: String::new(), tutor: true, ..Default::default() }
    }

    pub fn sala(&self) -> Sala {
        let t = |x: &str| x.trim().to_string();
        let mayus = |x: &str| x.trim().to_uppercase();
        let mut n = Nombres {
            sede: mayus(&self.sede),
            ambito: mayus(&self.ambito),
            tipo: mayus(&self.tipo),
            torre: mayus(&self.torre),
            piso: mayus(&self.piso),
            uso: mayus(&self.uso),
            codigo_sala: mayus(&self.codigo),
            prefijo: mayus(&self.prefijo),
            digitos_equipo: self.digitos.trim().parse().unwrap_or(0),
            numero_profesor: String::new(),
            cantidad_equipos: self.cantidad.trim().parse().unwrap_or(0),
        };
        n.prefijo = n.prefijo_efectivo();
        if self.profesor {
            let p = t(&self.numero_profesor);
            n.numero_profesor = format!("{p:0>ancho$}", ancho = n.digitos_equipo.clamp(1, 4) as usize);
        }
        let id = if self.id.trim().is_empty() { id_calculado(&n) } else { t(&self.id) };
        let nombre = self.nombre.split_whitespace().collect::<Vec<_>>().join(" ");
        let unir = self.dominio == "si";
        let si = |x: bool, t: String| if x { t } else { String::new() };
        let instalador = t(&self.instalador);
        let junto = |x: &str| x.split_whitespace().collect::<Vec<_>>().join(" ");
        Sala {
            version: 1,
            nombre: if nombre.is_empty() { format!("Sala {id}") } else { nombre },
            red: if self.red == "cable" { Red { tipo: "cable".into(), ssid: String::new() } } else { Red { tipo: "wifi".into(), ssid: t(&self.ssid) } },
            dominio: Dominio { unir, fqdn: si(unir, t(&self.fqdn).to_lowercase()), netbios: si(unir, mayus(&self.netbios)), ou: si(unir, t(&self.ou)) },
            autologon: Autologon { alumno: t(&self.alumno), profesor: si(self.profesor, t(&self.cuenta_profesor)) },
            modulos: Modulos {
                netsupport: NetSupport {
                    activo: self.netsupport,
                    room_spec: si(self.netsupport, if self.room.trim().is_empty() { room(&id) } else { mayus(&self.room) }),
                    tutor_en_profesor: self.tutor,
                },
                office: Office {
                    activo: self.office,
                    claves: si(self.office, t(&self.conjunto)),
                    productos_sin_clave: self.sin_clave.split([',', ' ']).filter(|p| !p.is_empty()).map(str::to_string).collect(),
                },
                deepfreeze: DeepFreeze {
                    activo: self.deepfreeze,
                    instalador: if self.deepfreeze && !instalador.is_empty() { format!("archivos/deepfreeze/{instalador}") } else { String::new() },
                    en_profesor: self.deepfreeze_profesor,
                    grupo: si(self.deepfreeze, junto(&self.grupo)),
                    grupo_padre: si(self.deepfreeze, junto(&self.grupo_padre)),
                },
            },
            programas: self.programas.clone(),
            nomenclatura: n,
            id,
            configurada_por: String::new(),
            actualizada: String::new(),
        }
    }
}

/// Sala de NetSupport que corresponde a un numero de sala.
fn room(id: &str) -> String {
    format!("LAB{}", id.to_uppercase())
}

/// Algo que corregir antes de seguir: en que paso (desde 0) y que hacer.
#[derive(Debug, PartialEq, Eq)]
pub struct Corregir(pub usize, pub String);

/// Revisa lo escrito hasta `paso`. `otras`: las demas salas configuradas.
pub fn validar(s: &Sala, original: &str, otras: &[Sala], paso: usize) -> Result<(), Corregir> {
    let n = &s.nomenclatura;
    let mal = |p: usize, m: &str| Err(Corregir(p, m.to_string()));
    let prefijo = &n.prefijo;
    // Sin numero de sala solo se puede si se escribio a mano
    if prefijo.is_empty() || n.codigo_sala.is_empty() && s.id == id_calculado(n) {
        return mal(0, "Completa la ubicación y el número de sala.");
    }
    if !simple(&s.id, 40) {
        return mal(0, "El número de sala solo puede tener letras, números y guiones.");
    }
    if s.nombre.chars().count() > 60 || s.nombre.chars().any(char::is_control) {
        return mal(0, "El nombre de la sala va hasta 60 letras.");
    }
    if !(1..=4).contains(&n.digitos_equipo) {
        return mal(0, "Los dígitos del número de equipo van de 1 a 4.");
    }
    if !simple(prefijo, 40) {
        return mal(0, "Los códigos solo pueden tener letras sin tilde, números y guiones.");
    }
    if n.largo() > MAX_NOMBRE {
        return Err(Corregir(0, format!("El nombre de los equipos tendría {} letras y Windows acepta {MAX_NOMBRE}. Usa algún código más corto.", n.largo())));
    }
    if !original.is_empty() && !original.eq_ignore_ascii_case(&s.id) {
        return Err(Corregir(0, format!("Con esos datos sería la sala {}. El número de una sala no se cambia: crea otra con Duplicar y elimina esta.", s.id)));
    }
    for o in otras.iter().filter(|o| !o.id.eq_ignore_ascii_case(original)) {
        if o.id.eq_ignore_ascii_case(&s.id) {
            return Err(Corregir(0, format!("Ya existe la sala {}.", o.id)));
        }
        // Misma regla del motor: si no, no se sabria de que sala es un equipo
        let p = o.nomenclatura.prefijo_efectivo();
        if p.starts_with(prefijo.as_str()) || prefijo.starts_with(&p) {
            return Err(Corregir(0, format!("Sus equipos se llamarían casi igual que los de {} ({p}…). Revisa la ubicación.", o.nombre)));
        }
    }
    if paso >= 1 {
        let max = MAX_EQUIPOS.min(10i64.pow(n.digitos_equipo as u32) - 1);
        if !(1..=max).contains(&n.cantidad_equipos) {
            return Err(Corregir(1, format!("La cantidad de equipos va de 1 a {max}.")));
        }
        if !n.numero_profesor.is_empty() {
            let num = n.numero_profesor.parse::<i64>().ok().filter(|_| n.numero_profesor.len() == n.digitos_equipo as usize && n.numero_profesor.chars().all(|c| c.is_ascii_digit()));
            match num {
                None => return Err(Corregir(1, format!("El número del PC del profesor va con {} dígitos, por ejemplo {:0ancho$}.", n.digitos_equipo, 0, ancho = n.digitos_equipo as usize))),
                Some(x) if (1..=n.cantidad_equipos).contains(&x) => return mal(1, "El número del PC del profesor ya lo usa un PC de alumnos."),
                _ => {}
            }
        }
    }
    if paso >= 2 {
        if s.red.tipo == "wifi" && (s.red.ssid.is_empty() || s.red.ssid.chars().count() > 32) {
            return mal(2, "Elige la red Wi-Fi.");
        }
        let d = &s.dominio;
        if d.unir && (!d.fqdn.contains('.') || !d.fqdn.split('.').all(|p| simple(p, 63))) {
            return mal(2, "Escribe el nombre completo del dominio, por ejemplo ejemplo.local.");
        }
        if d.unir && !simple(&d.netbios, 15) {
            return mal(2, "Escribe el nombre corto del dominio, por ejemplo EJEMPLO.");
        }
        if d.ou.chars().count() > 300 || d.ou.chars().any(char::is_control) {
            return mal(2, "La unidad organizativa no es válida.");
        }
        for c in [&s.autologon.alumno, &s.autologon.profesor] {
            if !c.is_empty() {
                claves::cuenta(c, "").map_err(|m| Corregir(2, m))?;
            }
        }
    }
    if paso >= 3 {
        let m = &s.modulos;
        if m.netsupport.activo && !simple(&m.netsupport.room_spec, 30) {
            return mal(3, "El nombre de la sala en NetSupport solo puede tener letras, números y guiones.");
        }
        if !m.deepfreeze.instalador.is_empty() {
            almacen::ruta_valida(&format!("{}{}", s.carpeta(), m.deepfreeze.instalador)).map_err(|m| Corregir(3, m))?;
        }
        if [&m.deepfreeze.grupo, &m.deepfreeze.grupo_padre].iter().any(|g| g.chars().count() > 80 || g.chars().any(char::is_control)) {
            return mal(3, "El grupo de Deep Freeze puede tener hasta 80 letras.");
        }
        if s.programas.iter().any(|p| !["todos", "alumnos", "profesor"].contains(&p.aplica_a.as_str())) {
            return mal(3, "Elige en qué PCs se instala cada programa.");
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ base de datos

pub fn lista(db: &Db) -> rusqlite::Result<Vec<Sala>> {
    let mut st = db.con.prepare_cached("SELECT datos FROM config_salas ORDER BY id")?;
    let v = st.query_map([], |f| f.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v.iter().filter_map(|d| serde_json::from_str(d).ok()).collect())
}

pub fn una(db: &Db, id: &str) -> rusqlite::Result<Option<Sala>> {
    let d: Option<String> = db.con.query_row("SELECT datos FROM config_salas WHERE id = ?1", params![id], |f| f.get(0)).optional()?;
    Ok(d.and_then(|d| serde_json::from_str(&d).ok()))
}

/// La ultima que configuro una persona: de ahi salen los valores con que parte una sala nueva.
pub fn ultima_de(db: &Db, quien: &str) -> rusqlite::Result<Option<Sala>> {
    let d: Option<String> =
        db.con.query_row("SELECT datos FROM config_salas WHERE por = ?1 ORDER BY editado DESC, rowid DESC LIMIT 1", params![quien], |f| f.get(0)).optional()?;
    Ok(d.and_then(|d| serde_json::from_str(&d).ok()))
}

/// Revisa y guarda. `nombre`: el de la persona, que va en la sala.
pub fn guardar(db: &Db, quien: &str, nombre: &str, e: &Escrito) -> rusqlite::Result<Result<Sala, Corregir>> {
    guardar_como(db, quien, nombre, e, if e.original.is_empty() { "Creó" } else { "Editó" })
}

/// Igual, diciendo en el historial como llego: "Creó", "Editó" o "Importó".
pub fn guardar_como(db: &Db, quien: &str, nombre: &str, e: &Escrito, hizo: &str) -> rusqlite::Result<Result<Sala, Corregir>> {
    let mut s = e.sala();
    let otras = lista(db)?;
    let existe = otras.iter().find(|o| !e.original.is_empty() && o.id.eq_ignore_ascii_case(&e.original));
    if existe.is_none() && !e.original.is_empty() {
        return Ok(Err(Corregir(0, "Alguien eliminó esta sala mientras la editabas.".into())));
    }
    if let Err(c) = validar(&s, &e.original, &otras, 4) {
        return Ok(Err(c));
    }
    // Un programa eliminado mientras se editaba no se guarda
    let hay: Vec<String> = programas::lista(db)?.into_iter().map(|p| p.id).collect();
    s.programas.retain(|p| hay.contains(&p.id));
    if let Some(o) = existe {
        s.id = o.id.clone();
    }
    s.configurada_por = nombre.into();
    s.actualizada = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
    let t = db.con.unchecked_transaction()?;
    t.execute(
        "INSERT INTO config_salas (id, datos, editado, por) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (id) DO UPDATE SET datos = excluded.datos, editado = excluded.editado, por = excluded.por",
        params![s.id, serde_json::to_string(&s).unwrap_or_default(), ahora(), quien],
    )?;
    // Si se habia agregado a mano para verla en 0%, ahora manda esta
    t.execute("DELETE FROM salas_manuales WHERE id = ?1 COLLATE NOCASE", params![s.id])?;
    historial::anotar(&t, quien, historial::SALAS, &format!("{hizo} la sala {}, {} equipos", s.nombre, s.nomenclatura.cantidad_equipos))?;
    t.commit()?;
    let df = format!("{}archivos/deepfreeze/", s.carpeta());
    almacen::quitar_carpeta(db, &df, &[format!("{}{}", s.carpeta(), s.modulos.deepfreeze.instalador)])?;
    Ok(Ok(s))
}

/// Elimina la configuracion y sus archivos. Los reportes se conservan. Devuelve su nombre.
pub fn eliminar(db: &Db, quien: &str, id: &str) -> rusqlite::Result<Option<String>> {
    let Some(s) = una(db, id)? else { return Ok(None) };
    let t = db.con.unchecked_transaction()?;
    t.execute("DELETE FROM config_salas WHERE id = ?1", params![s.id])?;
    t.execute("DELETE FROM distribuciones WHERE sala_id = ?1 AND sala_id NOT IN (SELECT sala_id FROM reportes)", params![s.id])?;
    historial::anotar(&t, quien, historial::SALAS, &format!("Eliminó la configuración de {}", s.nombre))?;
    t.commit()?;
    almacen::quitar_carpeta(db, &s.carpeta(), &[])?;
    Ok(Some(s.nombre))
}

// ------------------------------------------------------------------ que falta

/// Todo lo que se necesita para saber si una sala esta lista.
pub struct Todo {
    pub archivos: Vec<Archivo>,
    pub claves: Vec<Guardada>,
    pub programas: Vec<Programa>,
    pub salas: Vec<Sala>,
}

impl Todo {
    pub fn leer(db: &Db) -> rusqlite::Result<Todo> {
        Ok(Todo { archivos: almacen::lista(db, "")?, claves: claves::lista(db)?, programas: programas::lista(db)?, salas: lista(db)? })
    }
    fn esta(&self, ruta: &str) -> bool {
        self.archivos.iter().any(|a| a.presente && a.ruta == ruta)
    }
}

/// Algo que falta en una sala. Los avisos no impiden configurarla.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Falta {
    pub grave: bool,
    pub texto: String,
}

/// Mismas reglas que COMPROBAR.bat, para enterarse antes de ir a la sala.
pub fn faltas(t: &Todo, s: &Sala) -> Vec<Falta> {
    let mut v = Vec::new();
    let mut anotar = |grave: bool, texto: String| v.push(Falta { grave, texto });
    let guardada = |tipo: Tipo, n: &str| t.claves.iter().find(|c| c.tipo == tipo && if tipo == Tipo::Red { c.nombre == n } else { c.nombre.eq_ignore_ascii_case(n) });
    let del_kit = kit::faltantes(&t.archivos, &t.claves);
    if s.red.tipo == "wifi" && guardada(Tipo::Red, &s.red.ssid).is_none() {
        anotar(true, format!("Falta la contraseña del Wi-Fi {}. Un administrador la guarda en el kit base.", s.red.ssid));
    }
    let cuentas: Vec<&String> = [&s.autologon.alumno, &s.autologon.profesor].into_iter().filter(|c| !c.is_empty()).collect();
    if !cuentas.is_empty() && del_kit.contains(&"Autologon64.exe") {
        anotar(true, "Falta Autologon64.exe en el kit base: sin él los PCs no inician sesión solos.".into());
    }
    for (i, c) in cuentas.iter().enumerate() {
        if !cuentas[..i].contains(c) && guardada(Tipo::Cuenta, c).is_none_or(|g| g.vacia) {
            anotar(false, format!("La contraseña de {c} no está guardada: se pedirá en cada PC."));
        }
    }
    if s.modulos.netsupport.activo {
        let f: Vec<&str> = del_kit.iter().copied().filter(|f| !["Autologon64.exe", "Claves de Office"].contains(f)).collect();
        if !f.is_empty() {
            anotar(true, format!("Para NetSupport falta en el kit base: {}.", f.join(", ")));
        }
    }
    let conjunto = &s.modulos.office.claves;
    if s.modulos.office.activo && !t.claves.iter().any(|c| c.tipo == Tipo::Office && c.grupo.eq_ignore_ascii_case(conjunto)) {
        anotar(true, "Falta guardar las claves de Office en el kit base.".into());
    }
    let df = &s.modulos.deepfreeze;
    if df.activo && (df.instalador.is_empty() || !t.esta(&format!("{}{}", s.carpeta(), df.instalador))) {
        anotar(true, "Falta el instalador de Deep Freeze de esta sala. Se le pide a un administrador de Deep Freeze Cloud.".into());
    }
    // El archivo no dice de que grupo es, y todos bajan con el mismo nombre: que sea el de otra sala es lo unico que se nota
    if df.activo {
        let suyo = |s: &Sala| t.archivos.iter().find(|a| a.presente && !s.modulos.deepfreeze.instalador.is_empty() && a.ruta == format!("{}{}", s.carpeta(), s.modulos.deepfreeze.instalador)).map(|a| a.sha256.as_str());
        let iguales: Vec<&str> = t.salas.iter().filter(|o| !o.id.eq_ignore_ascii_case(&s.id) && o.modulos.deepfreeze.activo && suyo(s).is_some() && suyo(o) == suyo(s)).map(|o| o.id.as_str()).collect();
        if !iguales.is_empty() {
            anotar(false, format!("Su instalador de Deep Freeze es el mismo de la sala {}: revisa que esté hecho con el grupo de esta sala.", iguales.join(", ")));
        }
    }
    for ps in &s.programas {
        let Some(p) = t.programas.iter().find(|p| p.id == ps.id) else {
            anotar(true, format!("Usa un programa que ya no existe ({}).", ps.id));
            continue;
        };
        if !p.completo(&t.archivos) {
            anotar(true, format!("Falta subir de nuevo {}.", p.nombre));
        }
        for a in p.archivos_por_sala() {
            if !t.esta(&format!("{}archivos/{}/{a}", s.carpeta(), p.id)) {
                anotar(true, format!("{} necesita el archivo {a} de esta sala.", p.nombre));
            }
        }
    }
    v
}

#[cfg(test)]
pub mod pruebas {
    use super::*;
    use crate::almacen::pruebas::{base, subir};

    pub fn escrito(codigo: &str) -> Escrito {
        Escrito {
            sede: "se".into(), ambito: "D".into(), tipo: "WS".into(), torre: "A".into(), piso: "01".into(), uso: "LC".into(), codigo: codigo.into(),
            ssid: "LAB_WIFI".into(), dominio: "si".into(), fqdn: "Ejemplo.local".into(), netbios: "ejemplo".into(), alumno: r"EJEMPLO\lab-alumno".into(),
            ..Escrito::en_blanco()
        }
    }

    #[test]
    fn mismo_formato_que_el_pendrive() {
        for t in [include_str!("../../ejemplos/LabSetup/salas/Sala101/sala.json"), include_str!("../../ejemplos/LabSetup/salas/Sala102/sala.json")] {
            let v: serde_json::Value = serde_json::from_str(t).unwrap();
            let s: Sala = serde_json::from_str(t).unwrap();
            let mut hecho = serde_json::to_value(&s).unwrap();
            // Los opcionales vacios se omiten
            if v["dominio"]["ou"] == "" {
                hecho["dominio"]["ou"] = "".into();
            }
            for m in ["netsupport", "office", "deepfreeze"] {
                if v["modulos"][m].is_null() {
                    hecho["modulos"].as_object_mut().unwrap().remove(m);
                }
            }
            for (k, x) in v.as_object().unwrap() {
                if k != "modulos" && k != "autologon" { assert_eq!(&hecho[k], x, "{k}"); }
            }
            // Editar sin cambiar nada deja la sala igual
            let mut otra = Escrito::de(&s).sala();
            (otra.configurada_por, otra.actualizada) = (s.configurada_por.clone(), s.actualizada.clone());
            assert_eq!(otra, s);
        }
    }

    #[test]
    fn arma_los_nombres() {
        let s = escrito("01").sala();
        assert_eq!((s.id.as_str(), s.nombre.as_str(), s.nomenclatura.prefijo.as_str()), ("101", "Sala 101", "SEDWSA01LC01"));
        assert_eq!((s.nomenclatura.equipo(5), s.nomenclatura.profesor()), ("SEDWSA01LC0105".into(), Some("SEDWSA01LC0100".into())));
        assert_eq!((s.dominio.fqdn.as_str(), s.dominio.netbios.as_str()), ("ejemplo.local", "EJEMPLO"));
        validar(&s, "", &[], 4).unwrap();
        let s = Escrito { profesor: false, netsupport: true, id: "Taller-1".into(), ..escrito("01") }.sala();
        assert_eq!((s.nomenclatura.profesor(), s.modulos.netsupport.room_spec.as_str()), (None, "LABTALLER-1"));
        validar(&s, "", &[], 4).unwrap();
    }

    #[test]
    fn explica_que_corregir() {
        let otras = [escrito("01").sala()];
        let v = |e: Escrito, paso| validar(&e.sala(), &e.original, &otras, paso);
        let paso = |e: Escrito| v(e, 4).unwrap_err().0;
        assert!(v(escrito("01"), 0).unwrap_err().1.contains("Ya existe la sala 101"));
        assert!(v(Escrito { id: "200".into(), ..escrito("01") }, 0).unwrap_err().1.contains("casi igual"));
        assert!(v(Escrito { original: "101".into(), ..escrito("01") }, 4).is_ok());
        assert!(v(Escrito { original: "101".into(), ..escrito("02") }, 0).unwrap_err().1.contains("Duplicar"));
        assert!(v(Escrito { uso: "LCXYZ".into(), ..escrito("02") }, 0).unwrap_err().1.contains("17 letras"));
        assert_eq!(paso(Escrito { sede: "SÉ".into(), ..escrito("02") }), 0);
        assert_eq!(paso(escrito("")), 0);
        assert!(v(Escrito { id: "Taller".into(), prefijo: "TALLER".into(), ..escrito("") }, 4).is_ok());
        for e in [Escrito { cantidad: "0".into(), ..escrito("02") }, Escrito { cantidad: "100".into(), ..escrito("02") }, Escrito { numero_profesor: "05".into(), ..escrito("02") }, Escrito { numero_profesor: "x".into(), ..escrito("02") }] {
            assert!(v(e.clone(), 0).is_ok());
            assert_eq!(paso(e), 1);
        }
        for e in [Escrito { ssid: "".into(), ..escrito("02") }, Escrito { fqdn: "ejemplo".into(), ..escrito("02") }, Escrito { netbios: "".into(), ..escrito("02") }, Escrito { alumno: "alumno".into(), ..escrito("02") }] {
            assert_eq!(paso(e), 2);
        }
        assert_eq!(paso(Escrito { deepfreeze: true, instalador: "../x.exe".into(), ..escrito("02") }), 3);
    }

    #[test]
    fn guarda_edita_y_elimina() {
        let (dir, db, c) = base("config-salas");
        db.con.execute("INSERT INTO salas_manuales VALUES ('101', 'A mano', 'X', 5, '', '')", []).unwrap();
        let s = guardar(&db, "ana", "Ana", &escrito("01")).unwrap().unwrap();
        assert_eq!(s.configurada_por, "Ana");
        let conocidas = crate::salas::conocidas(&db).unwrap();
        assert_eq!((conocidas.len(), conocidas[0].nombre.as_str(), conocidas[0].cantidad, conocidas[0].manual), (1, "Sala 101", 30, false));
        assert_eq!(ultima_de(&db, "ana").unwrap().unwrap().id, "101");
        assert!(ultima_de(&db, "beto").unwrap().is_none());
        // Al cambiar el instalador de Deep Freeze se va el anterior
        for f in ["viejo.exe", "nuevo.exe"] {
            subir(&db, &c, &format!("salas/Sala101/archivos/deepfreeze/{f}"), b"MZ").unwrap();
        }
        let e = Escrito { original: "101".into(), deepfreeze: true, instalador: "nuevo.exe".into(), nombre: "Laboratorio 101".into(), ..escrito("01") };
        let s = guardar(&db, "ana", "Ana", &e).unwrap().unwrap();
        assert_eq!(almacen::lista(&db, "salas/").unwrap().len(), 1);
        assert_eq!(una(&db, "101").unwrap().unwrap(), s);
        assert!(guardar(&db, "ana", "Ana", &Escrito { original: "999".into(), ..escrito("02") }).unwrap().is_err());
        assert_eq!(eliminar(&db, "ana", "101").unwrap().as_deref(), Some("Laboratorio 101"));
        assert!(lista(&db).unwrap().is_empty() && almacen::lista(&db, "").unwrap().is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn avisa_si_dos_salas_tienen_el_mismo_instalador() {
        let (dir, db, c) = base("mismo-df");
        for (codigo, datos) in [("01", b"MZ uno"), ("02", b"MZ uno"), ("03", b"MZ dos")] {
            let e = Escrito { deepfreeze: true, instalador: format!("DeepFreeze_Sala-1{codigo}.exe"), grupo_padre: " INFORMATICA ".into(), ..escrito(codigo) };
            guardar(&db, "ana", "Ana", &e).unwrap().unwrap();
            subir(&db, &c, &format!("salas/Sala1{codigo}/archivos/deepfreeze/DeepFreeze_Sala-1{codigo}.exe"), datos).unwrap();
        }
        let t = Todo::leer(&db).unwrap();
        let mismo = |id: &str| faltas(&t, t.salas.iter().find(|s| s.id == id).unwrap()).into_iter().find(|f| f.texto.contains("es el mismo de la sala"));
        assert!(mismo("101").is_some_and(|f| !f.grave && f.texto.contains("sala 102:")) && mismo("102").is_some() && mismo("103").is_none());
        // El area se repite al duplicar; el nombre del grupo no
        let s = Sala { modulos: Modulos { deepfreeze: DeepFreeze { grupo: "101".into(), ..t.salas[0].modulos.deepfreeze.clone() }, ..t.salas[0].modulos.clone() }, ..t.salas[0].clone() };
        let p = Escrito::parecida(&s);
        assert_eq!((p.grupo_padre.as_str(), p.grupo.as_str(), p.instalador.as_str()), ("INFORMATICA", "", ""));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn dice_que_falta_en_la_sala() {
        let (dir, db, c) = base("faltas");
        let e = Escrito { netsupport: true, office: true, conjunto: "office-2024".into(), deepfreeze: true, programas: vec![ProgramaSala { id: "visor-ejemplo".into(), aplica_a: "todos".into() }], ..escrito("01") };
        let p: Programa = serde_json::from_str(include_str!("../../ejemplos/LabSetup/programas/visor-ejemplo/programa.json")).unwrap();
        programas::guardar(&db, "ana", &p, "x").unwrap();
        let s = guardar(&db, "ana", "Ana", &e).unwrap().unwrap();
        let f = faltas(&Todo::leer(&db).unwrap(), &s);
        assert_eq!(f.iter().filter(|f| f.grave).count(), 7, "{f:?}");
        assert_eq!(f.iter().filter(|f| !f.grave).count(), 1);
        // Con todo cargado
        for p in &kit::PIEZAS {
            subir(&db, &c, p.ruta, b"MZ").unwrap();
        }
        for r in ["salas/Sala101/archivos/deepfreeze/DF.exe", "salas/Sala101/archivos/visor-ejemplo/config.ini", "programas/visor-ejemplo/VisorEjemplo.msi"] {
            subir(&db, &c, r, b"MZ").unwrap();
        }
        for n in [claves::red("LAB_WIFI", "clave-wifi"), claves::cuenta(r"ejemplo\lab-alumno", "x"), claves::office("office-2024", "ProPlus", "XXXXX-XXXXX-XXXXX-XXXXX-XXXXX"), claves::licencia("E", "N", "1", "X")] {
            claves::guardar(&db, &c, "ana", n.unwrap()).unwrap();
        }
        let s = guardar(&db, "ana", "Ana", &Escrito { original: "101".into(), instalador: "DF.exe".into(), ..e }).unwrap().unwrap();
        assert_eq!(faltas(&Todo::leer(&db).unwrap(), &s), []);
        // Un cable y nada mas no necesita nada
        let s = Escrito { red: "cable".into(), alumno: "".into(), ..escrito("02") }.sala();
        assert_eq!(faltas(&Todo { archivos: vec![], claves: vec![], programas: vec![], salas: vec![] }, &s), []);
        std::fs::remove_dir_all(dir).ok();
    }
}
