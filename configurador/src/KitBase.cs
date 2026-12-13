// "Kit base": lo tecnico que se prepara UNA vez (instalador y plantillas de NetSupport, CKSINI, Autologon,
// licencia, claves de Office, dashboard y listas de nomenclatura) y que los operadores no necesitan ver.
// Tambien: exportar LabSetup para un companero y traer salas desde un pendrive ya preparado.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace LabSetup
{
    public static class KitBase
    {
        /// <summary>Lo que falta del kit base (vacio = completo).</summary>
        public static List<string> Faltantes(AreaTrabajo at)
        {
            var f = new List<string>();
            if (!File.Exists(Path.Combine(at.DirNetSupport, "Setup.exe"))) f.Add("instalador de NetSupport");
            if (!File.Exists(Path.Combine(at.DirNetSupport, "CKSINI.exe"))) f.Add("CKSINI.exe");
            if (!File.Exists(Path.Combine(at.DirNetSupport, NetSupportIni.PlantillaU))) f.Add("plantilla client32u.ini");
            if (!File.Exists(at.RutaAutologon)) f.Add("Autologon64.exe");
            var s = at.LeerSecretos();
            if (!s.LicenciaCompleta) f.Add("licencia de NetSupport");
            if (!s.Office.Values.Any(l => l.Any(c => Secretos.ClaveOfficeValida(c.Clave)))) f.Add("claves de Office");
            return f;
        }

        /// <summary>
        /// Carga el kit base desde otra area de trabajo (carpeta LabSetup-datos de un companero) o desde un
        /// pendrive preparado (carpeta LabSetup). No toca salas, programas extra ni perfiles.
        /// </summary>
        public static List<string> Cargar(AreaTrabajo at, string origen)
        {
            var log = new List<string>();
            string Prog(string sub) => Path.Combine(origen, "programas", sub);
            foreach (var sub in new[] { "netsupport", "autologon" })
                if (Directory.Exists(Prog(sub))) { AreaTrabajo.CopiarCarpeta(Prog(sub), Path.Combine(at.DirProgramas, sub)); log.Add($"Copiado: programas\\{sub}"); }

            string sec = Path.Combine(origen, "config", "secretos.json");
            if (File.Exists(sec))
            {
                var otro = Json.Leer<Secretos>(sec); otro.Normalizar();
                var mio = at.LeerSecretos();
                foreach (var kv in otro.Redes) mio.Redes[kv.Key] = kv.Value;
                foreach (var kv in otro.Cuentas) mio.Cuentas[kv.Key] = kv.Value;
                foreach (var kv in otro.Office) mio.Office[kv.Key] = kv.Value;
                if (otro.LicenciaCompleta) mio.NetSupport = otro.NetSupport;
                if (!string.IsNullOrWhiteSpace(otro.Dashboard.Url)) mio.Dashboard = otro.Dashboard;
                at.GuardarSecretos(mio);
                log.Add("Contraseñas, claves de Office, licencia y dashboard combinados");
            }
            string nom = Path.Combine(origen, "config", "nomenclatura.json");
            if (File.Exists(nom)) { File.Copy(nom, at.RutaNomenclatura, true); log.Add("Listas de nomenclatura copiadas"); }
            if (log.Count == 0) throw new InvalidDataException("Esa carpeta no tiene un kit base (programas\\netsupport, config\\secretos.json...).");
            return log;
        }

        /// <summary>Carpeta para un companero: LabSetup.exe + LabSetup-datos sin perfiles, ajustes ni papelera.</summary>
        public static string Exportar(AreaTrabajo at, string destino, string exe)
        {
            string dir = Path.Combine(destino, "LabSetup");
            Directory.CreateDirectory(dir);
            File.Copy(exe, Path.Combine(dir, "LabSetup.exe"), true);
            string datos = Path.Combine(dir, "LabSetup-datos");
            foreach (var sub in new[] { "config", "programas", "salas" })
                if (Directory.Exists(Path.Combine(at.Raiz, sub))) AreaTrabajo.CopiarCarpeta(Path.Combine(at.Raiz, sub), Path.Combine(datos, sub));
            Directory.CreateDirectory(Path.Combine(datos, "perfiles"));
            return dir;
        }

        /// <summary>Salas de un pendrive preparado (carpeta ...\LabSetup) que no estan en el area de trabajo.</summary>
        public static List<SalaEnDisco> SalasEnPendrive(string carpetaLabSetup)
        {
            var otra = new AreaTrabajoSoloLectura(carpetaLabSetup);
            return otra.Salas();
        }

        public static List<string> TraerSalas(AreaTrabajo at, string carpetaLabSetup, IEnumerable<string> ids, bool reemplazar)
        {
            var log = new List<string>();
            var otras = SalasEnPendrive(carpetaLabSetup);
            var mias = at.Salas().Select(s => s.Sala.Id).ToHashSet(StringComparer.OrdinalIgnoreCase);
            foreach (var s in otras.Where(s => ids.Contains(s.Sala.Id)))
            {
                if (mias.Contains(s.Sala.Id) && !reemplazar) { log.Add($"Sala {s.Sala.Id}: ya existe, no se cambia"); continue; }
                string dest = Path.Combine(at.DirSalas, s.Sala.Carpeta);
                if (Directory.Exists(dest)) Directory.Delete(dest, true);
                AreaTrabajo.CopiarCarpeta(s.Dir, dest);
                foreach (var p in s.Sala.Programas)
                {
                    string po = Path.Combine(carpetaLabSetup, "programas", p.Id), pd = Path.Combine(at.DirProgramas, p.Id);
                    if (Directory.Exists(po) && !Directory.Exists(pd)) { AreaTrabajo.CopiarCarpeta(po, pd); log.Add($"Programa {p.Id} agregado al catálogo"); }
                }
                log.Add($"Sala {s.Sala.Id} traída");
            }
            return log;
        }

        class AreaTrabajoSoloLectura
        {
            readonly string raiz;
            public AreaTrabajoSoloLectura(string r) { raiz = r; }
            public List<SalaEnDisco> Salas()
            {
                var r = new List<SalaEnDisco>();
                string d = Path.Combine(raiz, "salas");
                if (!Directory.Exists(d)) return r;
                foreach (var s in Directory.GetDirectories(d))
                {
                    string f = Path.Combine(s, "sala.json");
                    if (!File.Exists(f)) continue;
                    try { var sala = Json.Leer<Sala>(f); sala.Normalizar(); r.Add(new SalaEnDisco { Sala = sala, Dir = s }); } catch { }
                }
                return r.OrderBy(x => x.Sala.Id).ToList();
            }
        }
    }
}
