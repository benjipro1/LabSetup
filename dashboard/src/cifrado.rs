//! Cifrado de las claves y los instaladores: AES-256-GCM con la llave de `LABSETUP_LLAVE`. La llave nunca se guarda
//! en la base, en el respaldo ni en los registros: sin ella, lo guardado no se puede leer.
//!
//! Cada valor o bloque lleva su propio nonce al azar y va atado a su lugar (los "datos autenticados"): si alguien
//! cambia un byte, o pone el valor de una clave en el lugar de otra, no se descifra.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hmac::{Hmac, Mac};
use rusqlite::{params, OptionalExtension};
use sha2::Sha256;

use crate::db::Db;

/// Largo minimo de LABSETUP_LLAVE. Es un texto al azar, no una contrasena para recordar.
pub const MIN_LLAVE: usize = 32;
const NONCE: usize = 12;
/// Lo que crece un texto al cifrarlo (nonce + marca de autenticacion).
pub const EXTRA: usize = NONCE + 16;

/// Un texto que no debe salir en ningun registro: `{:?}` no lo muestra.
#[derive(Clone)]
pub struct Secreto(pub String);

impl std::fmt::Debug for Secreto {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("(oculto)")
    }
}

#[derive(Clone)]
pub struct Cifrador(Aes256Gcm);

impl Cifrador {
    /// La llave real sale del texto con HKDF-SHA256.
    pub fn nuevo(texto: &Secreto) -> Cifrador {
        let hmac = |llave: &[u8], datos: &[u8]| {
            let mut m = <Hmac<Sha256> as Mac>::new_from_slice(llave).expect("hmac");
            m.update(datos);
            m.finalize().into_bytes()
        };
        let llave = hmac(&hmac(b"labsetup", texto.0.as_bytes()), b"claves y archivos v1\x01");
        Cifrador(Aes256Gcm::new(&llave))
    }

    /// nonce + cifrado + marca.
    pub fn cifrar(&self, datos: &[u8], lugar: &str) -> Vec<u8> {
        let nonce: [u8; NONCE] = rand::random();
        let c = self.0.encrypt(Nonce::from_slice(&nonce), Payload { msg: datos, aad: lugar.as_bytes() }).expect("cifrar");
        [&nonce[..], &c].concat()
    }

    pub fn descifrar(&self, datos: &[u8], lugar: &str) -> Result<Vec<u8>, String> {
        let falla = || "No se pudo descifrar: el dato está dañado o se guardó con otra llave.".to_string();
        if datos.len() < EXTRA {
            return Err(falla());
        }
        let (nonce, c) = datos.split_at(NONCE);
        self.0.decrypt(Nonce::from_slice(nonce), Payload { msg: c, aad: lugar.as_bytes() }).map_err(|_| falla())
    }
}

/// Que pasa con la llave de este dashboard.
#[derive(Clone)]
pub enum Llave {
    /// Sin LABSETUP_LLAVE: la parte de configuracion esta desactivada.
    Falta,
    /// Lo guardado se cifro con otra.
    Otra,
    Lista(Cifrador),
}

const PRUEBA: &str = "llave_prueba";
const TEXTO_PRUEBA: &[u8] = b"labsetup";

/// Compara la llave con la que se uso antes, con un texto de prueba cifrado. La primera vez lo deja guardado.
pub fn revisar(db: &Db, texto: Option<&Secreto>) -> rusqlite::Result<Llave> {
    let Some(texto) = texto else { return Ok(Llave::Falta) };
    let c = Cifrador::nuevo(texto);
    let guardada: Option<String> = db.con.query_row("SELECT valor FROM ajustes WHERE clave = ?1", params![PRUEBA], |f| f.get(0)).optional()?;
    match guardada {
        None => {
            db.con.execute("INSERT INTO ajustes (clave, valor) VALUES (?1, ?2)", params![PRUEBA, hex::encode(c.cifrar(TEXTO_PRUEBA, PRUEBA))])?;
            Ok(Llave::Lista(c))
        }
        Some(g) => match hex::decode(g).ok().and_then(|g| c.descifrar(&g, PRUEBA).ok()) {
            Some(t) if t == TEXTO_PRUEBA => Ok(Llave::Lista(c)),
            _ => Ok(Llave::Otra),
        },
    }
}

/// Olvida la llave anterior (al empezar de nuevo, cuando se perdio).
pub fn olvidar(con: &rusqlite::Connection) -> rusqlite::Result<()> {
    con.execute("DELETE FROM ajustes WHERE clave = ?1", params![PRUEBA]).map(|_| ())
}

#[cfg(test)]
pub mod pruebas {
    use super::*;

    pub fn llave(t: &str) -> Secreto {
        Secreto(format!("{t:->40}"))
    }

    #[test]
    fn ida_y_vuelta() {
        let c = Cifrador::nuevo(&llave("a"));
        for datos in [&b""[..], b"clave-wifi", &[7u8; 5000]] {
            let x = c.cifrar(datos, "lugar");
            assert_eq!(x.len(), datos.len() + EXTRA);
            assert_eq!(c.descifrar(&x, "lugar").unwrap(), datos);
        }
        // Dos veces lo mismo no da lo mismo
        assert_ne!(c.cifrar(b"igual", "x"), c.cifrar(b"igual", "x"));
    }

    #[test]
    fn no_se_descifra_si_algo_cambio() {
        let c = Cifrador::nuevo(&llave("a"));
        let x = c.cifrar(b"clave-wifi", "red A");
        assert!(Cifrador::nuevo(&llave("b")).descifrar(&x, "red A").is_err(), "otra llave");
        assert!(c.descifrar(&x, "red B").is_err(), "otro lugar");
        for i in 0..x.len() {
            let mut y = x.clone();
            y[i] ^= 1;
            assert!(c.descifrar(&y, "red A").is_err(), "byte {i} cambiado");
        }
        assert!(c.descifrar(&x[..x.len() - 1], "red A").is_err());
        assert!(c.descifrar(b"", "red A").is_err());
    }

    #[test]
    fn reconoce_la_llave_de_antes() {
        let dir = std::env::temp_dir().join(format!("labsetup-llave-{}", rand::random::<u64>()));
        let db = Db::abrir(&dir).unwrap();
        assert!(matches!(revisar(&db, None).unwrap(), Llave::Falta));
        assert!(matches!(revisar(&db, Some(&llave("a"))).unwrap(), Llave::Lista(_)));
        assert!(matches!(revisar(&db, Some(&llave("a"))).unwrap(), Llave::Lista(_)));
        assert!(matches!(revisar(&db, Some(&llave("b"))).unwrap(), Llave::Otra));
        olvidar(&db.con).unwrap();
        assert!(matches!(revisar(&db, Some(&llave("b"))).unwrap(), Llave::Lista(_)));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn no_sale_en_los_registros() {
        assert_eq!(format!("{:?}", llave("a")), "(oculto)");
    }
}
