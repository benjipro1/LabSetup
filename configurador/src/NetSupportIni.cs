// Genera client32u.ini y client32.ini de una sala a partir de las plantillas, recalculando el checksum
// propietario de la primera linea con CKSINI.exe (el unico que lo sabe calcular). Antes de generar nada,
// valida que CKSINI reproduzca el checksum de las plantillas originales (igual que el antiguo GENERAR-SALAS).
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;

namespace LabSetup
{
    public static class NetSupportIni
    {
        public const string PlantillaU = "plantilla-client32u.ini";
        public const string Plantilla = "plantilla-client32.ini";

        public static bool EsDeSala(string ini, string roomSpec) =>
            !string.IsNullOrEmpty(roomSpec) && File.Exists(ini) &&
            File.ReadAllLines(ini).Any(l => l.Trim().Equals("RoomSpec=" + roomSpec, StringComparison.OrdinalIgnoreCase));

        static string RoomSpecDe(string[] lineas) =>
            lineas.Where(l => l.StartsWith("RoomSpec=", StringComparison.OrdinalIgnoreCase)).Select(l => l.Substring(9).Trim()).FirstOrDefault();

        /// <summary>Genera los .ini de la sala en salaDir\archivos\netsupport\. Devuelve un texto con lo hecho.</summary>
        public static string Generar(string dirNetSupport, string salaDir, string roomSpec)
        {
            string cksini = Path.Combine(dirNetSupport, "CKSINI.exe");
            var tipos = new[] { (Nombre: "client32u.ini", Plantilla: Path.Combine(dirNetSupport, PlantillaU)),
                                (Nombre: "client32.ini", Plantilla: Path.Combine(dirNetSupport, Plantilla)) };
            if (!File.Exists(cksini)) throw new FileNotFoundException("Falta CKSINI.exe en Programas > Modulos integrados > NetSupport.");
            if (!File.Exists(tipos[0].Plantilla)) throw new FileNotFoundException($"Falta la plantilla {PlantillaU} (un client32u.ini de un equipo que funciona).");

            string tmp = Path.Combine(Path.GetTempPath(), "labsetup_nss_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tmp);
            try
            {
                File.Copy(cksini, Path.Combine(tmp, "CKSINI.exe"));
                var validos = tipos.Where(t => File.Exists(t.Plantilla)).ToList();
                var originales = validos.ToDictionary(t => t.Nombre, t => File.ReadAllLines(t.Plantilla));

                // 1) CKSINI debe reproducir el checksum de las plantillas con su propia sala
                var prueba = Ejecutar(tmp, originales, l => RoomSpecDe(l));
                var buenos = validos.Where(t => prueba[t.Nombre][0] == originales[t.Nombre][0]).ToList();
                if (!buenos.Any(t => t.Nombre == "client32u.ini"))
                    throw new InvalidOperationException("CKSINI no reproduce el checksum de la plantilla client32u.ini: no se generan archivos. " +
                        "Alternativa: en un PC, poner la sala con el Configurador de NetSupport y copiar sus client32u.ini y client32.ini.");

                // 2) Generar para la sala
                var res = Ejecutar(tmp, originales.Where(o => buenos.Any(b => b.Nombre == o.Key)).ToDictionary(o => o.Key, o => o.Value), _ => roomSpec);
                string dest = Path.Combine(salaDir, "archivos", "netsupport");
                Directory.CreateDirectory(dest);
                foreach (var kv in res) File.WriteAllLines(Path.Combine(dest, kv.Key), kv.Value, Encoding.ASCII);
                return string.Join(", ", res.Select(kv => $"{kv.Key} (checksum {kv.Value[0]})"));
            }
            finally { try { Directory.Delete(tmp, true); } catch { } }
        }

        static System.Collections.Generic.Dictionary<string, string[]> Ejecutar(string tmp, System.Collections.Generic.Dictionary<string, string[]> archivos, Func<string[], string> sala)
        {
            foreach (var kv in archivos)
            {
                string room = sala(kv.Value);
                var lineas = kv.Value.Select(l => l.StartsWith("RoomSpec=", StringComparison.OrdinalIgnoreCase) ? "RoomSpec=" + room : l).ToArray();
                lineas[0] = "0x00000000";
                File.WriteAllLines(Path.Combine(tmp, kv.Key), lineas, Encoding.ASCII);
            }
            var psi = new ProcessStartInfo(Path.Combine(tmp, "CKSINI.exe")) { WorkingDirectory = tmp, UseShellExecute = false, CreateNoWindow = true };
            using (var p = Process.Start(psi))
                if (!p.WaitForExit(30000)) { try { p.Kill(); } catch { } throw new TimeoutException("CKSINI.exe no termino en 30 s."); }
            return archivos.Keys.ToDictionary(k => k, k => File.ReadAllLines(Path.Combine(tmp, k)));
        }
    }
}
