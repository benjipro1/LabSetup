//! Configuracion por variables de entorno. Los tres modos (solo pendrive, red interna, tunel de Cloudflare)
//! se eligen aqui, sin recompilar. Ver docs/dashboard.md.

use std::path::PathBuf;

use crate::cifrado::{Secreto, MIN_LLAVE};

/// Como se trata Cloudflare Access (la cabecera `Cf-Access-Jwt-Assertion`).
#[derive(Clone, Debug, PartialEq)]
pub enum Acceso {
    /// Sin Cloudflare Access (pendrive o red interna).
    No,
    /// Exige la cabecera pero no la verifica (solo si el puerto no esta publicado: todo llega por el tunel).
    Confiar,
    /// Verifica la firma del JWT con las claves publicas del equipo de Cloudflare Zero Trust.
    Validar { equipo: String, aud: String },
}

#[derive(Clone, Debug)]
pub struct Config {
    pub puerto: u16,
    pub datos: PathBuf,
    /// Token Bearer de la API. Vacio = API desactivada (solo se suben registros a mano).
    pub token: Option<String>,
    /// Usuario y contrasena de las paginas (modo red interna).
    pub usuario: Option<String>,
    pub clave: Option<String>,
    pub secreto_sesion: Vec<u8>,
    pub acceso: Acceso,
    /// Dias que se guardan los logs (0 = para siempre).
    pub retencion_dias: u32,
    /// Minutos sin reportes tras los cuales una sala deja de estar "en configuracion".
    pub activa_min: i64,
    pub titulo: String,
    /// Correos que siempre son administradores (en minusculas).
    pub admins: Vec<String>,
    /// Con que se cifran las claves y los instaladores. Sin ella, esa parte queda desactivada.
    pub llave: Option<Secreto>,
}

fn var(nombre: &str) -> Option<String> {
    std::env::var(nombre).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Acepta `miequipo`, `miequipo.cloudflareaccess.com` o `https://miequipo.cloudflareaccess.com/`.
pub fn normalizar_equipo(e: &str) -> String {
    let e = e.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/');
    if e.contains('.') { e.to_string() } else { format!("{e}.cloudflareaccess.com") }
}

/// "Ana@ejemplo.local; beto@ejemplo.local" -> en minusculas, separados por coma, punto y coma o espacio.
pub fn separar_correos(s: &str) -> Vec<String> {
    s.split([',', ';', ' ', '\n']).map(crate::usuarios::normalizar).filter(|c| !c.is_empty()).collect()
}

impl Config {
    pub fn desde_entorno() -> Result<Config, String> {
        let puerto = match var("LABSETUP_PUERTO") {
            Some(p) => p.parse().map_err(|_| format!("LABSETUP_PUERTO no es un número: {p}"))?,
            None => 8080,
        };
        let usuario = var("LABSETUP_USUARIO");
        let clave = var("LABSETUP_CLAVE");
        if usuario.is_some() != clave.is_some() {
            return Err("Pon LABSETUP_USUARIO y LABSETUP_CLAVE juntas (o ninguno de los dos)".into());
        }
        let acceso = match var("LABSETUP_ACCESO").unwrap_or_else(|| "no".into()).to_lowercase().as_str() {
            "no" | "" => Acceso::No,
            "confiar" => Acceso::Confiar,
            "validar" => {
                let equipo = var("LABSETUP_CF_EQUIPO")
                    .ok_or("Con LABSETUP_ACCESO=validar falta LABSETUP_CF_EQUIPO (ej. miequipo.cloudflareaccess.com)")?;
                let aud = var("LABSETUP_CF_AUD")
                    .ok_or("Con LABSETUP_ACCESO=validar falta LABSETUP_CF_AUD (Application Audience de la aplicación de Access)")?;
                Acceso::Validar { equipo: normalizar_equipo(&equipo), aud }
            }
            otro => return Err(format!("LABSETUP_ACCESO debe ser no, confiar o validar (es '{otro}')")),
        };
        let retencion_dias = match var("LABSETUP_RETENCION_DIAS") {
            Some(d) => d.parse().map_err(|_| format!("LABSETUP_RETENCION_DIAS no es un número: {d}"))?,
            None => 0,
        };
        let activa_min = match var("LABSETUP_ACTIVA_MIN") {
            Some(d) => d.parse().map_err(|_| format!("LABSETUP_ACTIVA_MIN no es un número: {d}"))?,
            None => 120,
        };
        let secreto_sesion = match var("LABSETUP_SECRETO_SESION") {
            Some(s) => s.into_bytes(),
            None => {
                // Sin secreto fijo, las sesiones se pierden al reiniciar el contenedor (hay que volver a entrar).
                let mut b = vec![0u8; 32];
                rand::RngCore::fill_bytes(&mut rand::rng(), &mut b);
                b
            }
        };
        if let Some(t) = var("LABSETUP_TOKEN") {
            if t.len() < 16 {
                return Err("LABSETUP_TOKEN es muy corto: usa al menos 16 caracteres (mejor 32 o más)".into());
            }
        }
        let llave = var("LABSETUP_LLAVE").map(Secreto);
        if llave.as_ref().is_some_and(|l| l.0.chars().count() < MIN_LLAVE) {
            return Err(format!("LABSETUP_LLAVE es muy corta: usa un texto al azar de al menos {MIN_LLAVE} caracteres (ver docs/dashboard.md)"));
        }
        Ok(Config {
            puerto,
            datos: PathBuf::from(var("LABSETUP_DATOS").unwrap_or_else(|| "/datos".into())),
            token: var("LABSETUP_TOKEN"),
            usuario,
            clave,
            secreto_sesion,
            acceso,
            retencion_dias,
            activa_min,
            titulo: var("LABSETUP_TITULO").unwrap_or_else(|| "LabSetup".into()),
            admins: separar_correos(&var("LABSETUP_ADMINS").unwrap_or_default()),
            llave,
        })
    }

    /// Descripcion del modo, para el pie de pagina y el arranque.
    pub fn modo(&self) -> String {
        let api = if self.token.is_some() { "los PCs envían sus reportes en vivo" } else { "solo subida desde el pendrive (API desactivada)" };
        let entrada = match (&self.acceso, self.usuario.is_some()) {
            (Acceso::Validar { .. }, _) => "Cloudflare Access (verificado)",
            (Acceso::Confiar, _) => "Cloudflare Access (confiado)",
            (Acceso::No, true) => "usuario y contraseña",
            (Acceso::No, false) => "sin contraseña",
        };
        format!("Entrada: {entrada} · {api}")
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn correos_de_administradores() {
        assert_eq!(separar_correos(" Ana@ejemplo.local, beto@ejemplo.local;"), vec!["ana@ejemplo.local", "beto@ejemplo.local"]);
        assert!(separar_correos("").is_empty());
    }
    #[test]
    fn equipo_de_cloudflare() {
        assert_eq!(normalizar_equipo("miequipo"), "miequipo.cloudflareaccess.com");
        assert_eq!(normalizar_equipo("https://miequipo.cloudflareaccess.com/"), "miequipo.cloudflareaccess.com");
    }
}
