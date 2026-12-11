// "Preparar pendrive": escribe <destino>\LabSetup\ con el motor (que viaja dentro del exe), el perfil del tecnico,
// las claves, las salas elegidas y solo los instaladores que esas salas usan. Verifica cada archivo por SHA-256
// y no vuelve a copiar lo que ya esta igual. Nunca toca logs\.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;

namespace LabSetup
{
    public class OpcionesPendrive
    {
        public string Destino;                 // raiz del pendrive (E:\) o una carpeta
        public List<SalaEnDisco> Salas;
        public Tecnico Tecnico;
        public bool QuitarOtrasSalas = true;
    }

    public static class Pendrive
    {
        public static string Carpeta(string destino) => Path.Combine(destino, "LabSetup");

        public static IEnumerable<DriveInfo> Unidades() =>
            DriveInfo.GetDrives().Where(d => d.IsReady && (d.DriveType == DriveType.Removable ||
                (d.DriveType == DriveType.Fixed && Directory.Exists(Carpeta(d.RootDirectory.FullName)) && d.Name != Path.GetPathRoot(Environment.SystemDirectory))));

        /// <summary>Archivos a escribir: ruta relativa en LabSetup\ -> origen (archivo en disco o recurso del exe)</summary>
        static List<(string Rel, string Archivo, string Recurso)> Plan(AreaTrabajo at, OpcionesPendrive o)
        {
            var plan = new List<(string, string, string)>();
            var asm = Assembly.GetExecutingAssembly();
            foreach (var r in asm.GetManifestResourceNames().Where(n => n.StartsWith("motor/")))
            {
                string rel = r.Substring("motor/".Length).Replace('/', '\\');
                rel = rel.StartsWith("raiz\\", StringComparison.OrdinalIgnoreCase) ? rel.Substring(5) : Path.Combine("motor", rel);
                plan.Add((rel, null, r));
            }
            void Carpeta(string origen, string relDestino)
            {
                if (!Directory.Exists(origen)) return;
                foreach (var f in Directory.GetFiles(origen, "*", SearchOption.AllDirectories))
                    plan.Add((Path.Combine(relDestino, f.Substring(origen.Length + 1)), f, null));
            }
            var salas = o.Salas;
            if (salas.Any(s => s.Sala.Modulos.NetSupport.Activo)) Carpeta(at.DirNetSupport, @"programas\netsupport");
            if (salas.Any(s => !string.IsNullOrWhiteSpace(s.Sala.Autologon.Alumno) || !string.IsNullOrWhiteSpace(s.Sala.Autologon.Profesor)))
                Carpeta(Path.GetDirectoryName(at.RutaAutologon), @"programas\autologon");
            foreach (var id in salas.SelectMany(s => s.Sala.Programas.Select(p => p.Id)).Distinct(StringComparer.OrdinalIgnoreCase))
                Carpeta(Path.Combine(at.DirProgramas, id), Path.Combine("programas", id));
            foreach (var s in salas) Carpeta(s.Dir, Path.Combine("salas", s.Sala.Carpeta));
            if (File.Exists(at.RutaSecretos)) plan.Add((@"config\secretos.json", at.RutaSecretos, null));
            return plan;
        }

        public static long BytesNecesarios(AreaTrabajo at, OpcionesPendrive o) =>
            Plan(at, o).Where(p => p.Archivo != null && File.Exists(p.Archivo)).Sum(p => new FileInfo(p.Archivo).Length);

        public static List<string> Preparar(AreaTrabajo at, OpcionesPendrive o, IProgress<(int Pct, string Msg)> progreso)
        {
            var log = new List<string>();
            void L(int pct, string m) { log.Add(m); progreso?.Report((pct, m)); }
            string raiz = Carpeta(o.Destino);
            Directory.CreateDirectory(raiz);

            var plan = Plan(at, o);
            var drive = new DriveInfo(Path.GetPathRoot(Path.GetFullPath(o.Destino)));
            long falta = plan.Where(p => p.Archivo != null).Sum(p => { var d = Path.Combine(raiz, p.Rel); return File.Exists(d) && new FileInfo(d).Length == new FileInfo(p.Archivo).Length ? 0 : new FileInfo(p.Archivo).Length; });
            if (drive.IsReady && drive.AvailableFreeSpace < falta + 5 * 1024 * 1024)
                throw new IOException($"No hay espacio: faltan {Mb(falta)} y quedan {Mb(drive.AvailableFreeSpace)} libres.");

            // Salas que ya no van (solo si se pidio) y archivos viejos del motor: se quitan
            if (o.QuitarOtrasSalas && Directory.Exists(Path.Combine(raiz, "salas")))
                foreach (var d in Directory.GetDirectories(Path.Combine(raiz, "salas")))
                    if (!o.Salas.Any(s => string.Equals(s.Sala.Carpeta, Path.GetFileName(d), StringComparison.OrdinalIgnoreCase)))
                    { Directory.Delete(d, true); L(0, $"Quitada {Path.GetFileName(d)} (no estaba marcada)"); }
            string dirMotor = Path.Combine(raiz, "motor");
            if (Directory.Exists(dirMotor)) Directory.Delete(dirMotor, true);

            int i = 0, copiados = 0, iguales = 0;
            var asm = Assembly.GetExecutingAssembly();
            foreach (var p in plan)
            {
                i++;
                string dest = Path.Combine(raiz, p.Rel);
                Directory.CreateDirectory(Path.GetDirectoryName(dest));
                byte[] hashOrigen;
                if (p.Recurso != null)
                {
                    using (var s = asm.GetManifestResourceStream(p.Recurso)) using (var ms = new MemoryStream()) { s.CopyTo(ms); File.WriteAllBytes(dest, ms.ToArray()); hashOrigen = Sha(ms.ToArray()); }
                    copiados++;
                }
                else
                {
                    hashOrigen = ShaArchivo(p.Archivo);
                    if (File.Exists(dest) && new FileInfo(dest).Length == new FileInfo(p.Archivo).Length && ShaArchivo(dest).SequenceEqual(hashOrigen)) { iguales++; continue; }
                    progreso?.Report((i * 100 / plan.Count, $"Copiando {p.Rel} ({Mb(new FileInfo(p.Archivo).Length)})"));
                    File.Copy(p.Archivo, dest, true);
                    copiados++;
                }
                if (!ShaArchivo(dest).SequenceEqual(hashOrigen)) throw new IOException($"{p.Rel} quedo distinto despues de copiar (pendrive danado?).");
                progreso?.Report((i * 100 / plan.Count, null));
            }
            Json.Escribir(Path.Combine(raiz, "config", "tecnico.json"), o.Tecnico);
            Directory.CreateDirectory(Path.Combine(raiz, "logs"));
            L(100, $"Listo: {copiados} archivo(s) escritos y verificados, {iguales} ya estaban iguales. Salas: {string.Join(", ", o.Salas.Select(s => s.Sala.Id))}.");
            return log;
        }

        public static int ReportesPendientes(string destino)
        {
            string d = Path.Combine(Carpeta(destino), "logs", "reportes");
            return Directory.Exists(d) ? Directory.GetFiles(d, "*.json").Length : 0;
        }

        public static string Mb(long b) => b >= 1L << 30 ? $"{b / 1024.0 / 1024.0 / 1024.0:0.#} GB" : b >= 1024 * 1024 ? $"{b / 1024.0 / 1024.0:0.#} MB" : b >= 1024 ? $"{b / 1024.0:0} KB" : $"{b} bytes";
        static byte[] Sha(byte[] b) { using (var h = SHA256.Create()) return h.ComputeHash(b); }
        static byte[] ShaArchivo(string f) { using (var h = SHA256.Create()) using (var s = File.OpenRead(f)) return h.ComputeHash(s); }
    }
}
