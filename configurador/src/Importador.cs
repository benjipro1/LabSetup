// Importa una carpeta del formato anterior (Configurar-Equipo.ps1 + DeepFreeze\LabXXX_*.exe + NetSupport\ +
// Office\claves.txt + secretos.json) al area de trabajo. Todo se lee de los archivos: nada esta fijo aqui.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace LabSetup
{
    public static class Importador
    {
        public static bool PareceFormatoAnterior(string dir) =>
            File.Exists(Path.Combine(dir, "Configurar-Equipo.ps1")) && Directory.Exists(Path.Combine(dir, "DeepFreeze"));

        /// <summary>Devuelve un resumen de lo importado. Las salas que ya existen no se pisan.</summary>
        public static List<string> Importar(string origen, AreaTrabajo at, Tecnico tecnico, IProgress<string> progreso)
        {
            var log = new List<string>();
            void L(string m) { log.Add(m); progreso?.Report(m); }

            string script = File.ReadAllText(Path.Combine(origen, "Configurar-Equipo.ps1"));
            string Cfg(string k, string def = "") { var m = Regex.Match(script, $@"(?m)^\s*{k}\s*=\s*""([^""]*)"""); return m.Success ? m.Groups[1].Value : def; }
            string prefijo = Cfg("PrefijoNombre"), fqdn = Cfg("Dominio"), netbios = Cfg("AutologonDominio"), ssid = Cfg("WifiSSID");
            string usrAlumno = Cfg("AutologonUsuario"), usrProfesor = Cfg("ProfesorUsuario"), numProf = Cfg("NumeroProfesor", "00"), prefSala = Cfg("NSSPrefijoSala", "LAB");
            var sinClave = Regex.Match(script, @"ProductosSinClave\s*=\s*@\(([^)]*)\)") is var mm && mm.Success
                ? Regex.Matches(mm.Groups[1].Value, "'([^']+)'").Cast<Match>().Select(x => x.Groups[1].Value).ToList() : new List<string>();
            if (string.IsNullOrEmpty(prefijo)) throw new InvalidDataException("No se encontro PrefijoNombre en Configurar-Equipo.ps1.");
            L($"Configuración anterior: prefijo {prefijo}, dominio {fqdn}, red {ssid}");

            // --- Claves ---
            var sec = at.LeerSecretos();
            string cuentaAlumno = string.IsNullOrEmpty(usrAlumno) ? null : $"{netbios}\\{usrAlumno}";
            string cuentaProfesor = string.IsNullOrEmpty(usrProfesor) ? null : $"{netbios}\\{usrProfesor}";
            string rutaSec = Path.Combine(origen, "secretos.json");
            if (File.Exists(rutaSec))
            {
                string txt = File.ReadAllText(rutaSec);
                string J(string k) { var m = Regex.Match(txt, $"\"{k}\"\\s*:\\s*\"((?:[^\"\\\\]|\\\\.)*)\""); return m.Success ? Regex.Unescape(m.Groups[1].Value) : ""; }
                if (!string.IsNullOrEmpty(ssid) && J("WifiClave") != "") sec.Redes[ssid] = J("WifiClave");
                if (cuentaAlumno != null) sec.Cuentas[cuentaAlumno] = J("AutologonPassword");
                if (cuentaProfesor != null) sec.Cuentas[cuentaProfesor] = J("ProfesorPassword");
                L("Contraseñas de Wi-Fi y cuentas importadas");
            }
            else L("[!] No hay secretos.json: escribe las contraseñas de Wi-Fi y cuentas en Contraseñas");

            string conjunto = "office";
            string rutaClaves = Path.Combine(origen, "Office", "claves.txt");
            if (File.Exists(rutaClaves))
            {
                var lista = File.ReadAllLines(rutaClaves).Select(l => Regex.Match(l, @"^\s*(.+?)\s*:\s*([A-Z0-9]{5}(-[A-Z0-9]{5}){4})\s*$"))
                    .Where(m => m.Success).Select(m => new ClaveOffice { Nombre = m.Groups[1].Value, Clave = m.Groups[2].Value }).ToList();
                if (lista.Any()) { sec.Office[conjunto] = lista; L($"Office: {lista.Count} clave(s) en el conjunto '{conjunto}'"); }
            }

            string dirNss = Path.Combine(origen, "NetSupport");
            var lic = Directory.Exists(dirNss) ? Directory.GetFiles(dirNss, "Licencia*.txt").FirstOrDefault() : null;
            if (lic != null)
            {
                string t = File.ReadAllText(lic);
                int i = t.IndexOf("License Sheet", StringComparison.OrdinalIgnoreCase);   // bloque de Windows (no el de Mac)
                if (i >= 0)
                {
                    t = t.Substring(i);
                    string C(string campo) { var m = Regex.Match(t, campo + @"\s*:\s*(\S+)"); return m.Success ? m.Groups[1].Value : ""; }
                    sec.NetSupport = new LicenciaNss { Licenciatario = C("Licensee"), Serie = C("Serial Number"), MaxClientes = C("Maximum Clients"), CodigoAutorizacion = C("Authorisation") };
                    L(sec.LicenciaCompleta ? "Licencia de NetSupport importada" : "[!] La licencia de NetSupport quedó incompleta: revísala en Kit base (Modo técnico)");
                }
            }
            at.GuardarSecretos(sec);

            // --- Modulos integrados (instaladores) ---
            Directory.CreateDirectory(at.DirNetSupport);
            foreach (var (o, d) in new[] { ("Setup.exe", "Setup.exe"), ("CKSINI.exe", "CKSINI.exe"), ("client32u.ini", NetSupportIni.PlantillaU), ("Client32.ini", NetSupportIni.Plantilla) })
            {
                string src = Path.Combine(dirNss, o);
                if (File.Exists(src)) { progreso?.Report($"Copiando NetSupport\\{o}..."); File.Copy(src, Path.Combine(at.DirNetSupport, d), true); }
            }
            string auto = Path.Combine(origen, "Autologon", "Autologon64.exe");
            if (File.Exists(auto)) { Directory.CreateDirectory(Path.GetDirectoryName(at.RutaAutologon)); File.Copy(auto, at.RutaAutologon, true); }
            L("Kit base copiado (NetSupport, CKSINI, plantillas, Autologon)");

            // --- Salas (una por instalador LabXXX_*.exe) ---
            var existentes = new HashSet<string>(at.Salas().Select(s => s.Sala.Id), StringComparer.OrdinalIgnoreCase);
            var partes = Regex.Match(prefijo, @"^([A-Z]{2})([A-Z])([A-Z]{2})([A-Z])(\d{2})([A-Z]{2})$");   // SEDE AMBITO TIPO TORRE PISO USO
            if (partes.Success)
            {
                // Los codigos encontrados pasan a las listas (sin significado: se completa en Modo tecnico)
                var cat = at.LeerCatalogo();
                void Agregar(List<Codigo> l, string v) { if (!l.Any(c => c.Valor == v)) l.Add(new Codigo { Valor = v }); }
                Agregar(cat.Sedes, partes.Groups[1].Value); Agregar(cat.Ambitos, partes.Groups[2].Value); Agregar(cat.Tipos, partes.Groups[3].Value);
                Agregar(cat.Torres, partes.Groups[4].Value); Agregar(cat.Usos, partes.Groups[6].Value);
                at.GuardarCatalogo(cat);
            }
            foreach (var df in Directory.GetFiles(Path.Combine(origen, "DeepFreeze"), "Lab*_*.exe").OrderBy(f => f))
            {
                var m = Regex.Match(Path.GetFileName(df), @"^Lab(\d{3})_", RegexOptions.IgnoreCase);
                if (!m.Success) continue;
                string id = m.Groups[1].Value, codigo = id.Substring(1);
                if (existentes.Contains(id)) { L($"Sala {id}: ya existe, no se modifica"); continue; }
                var s = new Sala { Id = id, Nombre = $"Sala {id}" };
                s.Normalizar();
                s.Nomenclatura = partes.Success
                    ? new Nomenclatura { Sede = partes.Groups[1].Value, Ambito = partes.Groups[2].Value, Tipo = partes.Groups[3].Value, Torre = partes.Groups[4].Value, Piso = partes.Groups[5].Value, Uso = partes.Groups[6].Value, CodigoSala = codigo }
                    : new Nomenclatura { Prefijo = prefijo + codigo };
                s.Nomenclatura.DigitosEquipo = 2; s.Nomenclatura.NumeroProfesor = numProf; s.Nomenclatura.CantidadEquipos = 45;
                s.Red = string.IsNullOrEmpty(ssid) ? new Red { Tipo = "cable" } : new Red { Tipo = "wifi", Ssid = ssid };
                s.Dominio = string.IsNullOrEmpty(fqdn) ? new Dominio() : new Dominio { Unir = true, Fqdn = fqdn, Netbios = netbios, Ou = Cfg("OUPath") };
                s.Autologon = new Autologon { Alumno = cuentaAlumno, Profesor = cuentaProfesor };
                string room = prefSala + id;
                s.Modulos.NetSupport = new ModNetSupport { Activo = File.Exists(Path.Combine(dirNss, "Setup.exe")), RoomSpec = room, TutorEnProfesor = true };
                s.Modulos.Office = new ModOffice { Activo = sec.Office.ContainsKey(conjunto), Claves = conjunto, ProductosSinClave = sinClave };
                s.Modulos.DeepFreeze = new ModDeepFreeze { Activo = true, Instalador = "archivos/deepfreeze/" + Path.GetFileName(df), EnProfesor = false };

                var sd = at.GuardarSala(s, null, tecnico?.Nombre ?? "");
                AreaTrabajo.CopiarA(df, Path.Combine(sd.Dir, "archivos", "deepfreeze"));
                string iniDir = Path.Combine(sd.Dir, "archivos", "netsupport");
                foreach (var (o, d) in new[] { ($"{room}_u.ini", "client32u.ini"), ($"{room}.ini", "client32.ini") })
                {
                    string src = Path.Combine(dirNss, "salas", o);
                    if (File.Exists(src)) { Directory.CreateDirectory(iniDir); File.Copy(src, Path.Combine(iniDir, d), true); }
                }
                L($"Sala {id}: {s.Nomenclatura.NombreEquipo(1)}..., NetSupport {room}, Deep Freeze {Path.GetFileName(df)}");
            }
            L("Listo. Revisa cada sala: la cantidad de equipos quedó en 45 (cámbiala si es otra).");
            return log;
        }
    }
}
