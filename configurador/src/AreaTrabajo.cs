// Area de trabajo del tecnico: carpeta LabSetup-datos\ junto al exe (portable: nada en el registro ni en AppData).
//   perfiles\<nombre>.json  config\secretos.json  salas\Sala<id>\  programas\<id>\  ajustes.json  _papelera\
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;

namespace LabSetup
{
    public class SalaEnDisco
    {
        public Sala Sala;
        public string Dir;
        public override string ToString() => $"{Sala.Id} - {Sala.Nombre}";
    }

    public class ProgramaEnDisco
    {
        public Programa Programa;
        public string Dir;
        public string RutaInstalador => string.IsNullOrEmpty(Programa.Instalador) ? "" : Path.Combine(Dir, Programa.Instalador.Replace('/', '\\'));
        public override string ToString() => $"{Programa.Nombre} ({Programa.Id})";
    }

    public class AreaTrabajo
    {
        public string Raiz { get; }
        public string DirPerfiles => Path.Combine(Raiz, "perfiles");
        public string DirSalas => Path.Combine(Raiz, "salas");
        public string DirProgramas => Path.Combine(Raiz, "programas");
        public string RutaSecretos => Path.Combine(Raiz, "config", "secretos.json");
        public string RutaAjustes => Path.Combine(Raiz, "ajustes.json");
        public string RutaNomenclatura => Path.Combine(Raiz, "config", "nomenclatura.json");
        public string DirNetSupport => Path.Combine(DirProgramas, "netsupport");
        public string RutaAutologon => Path.Combine(DirProgramas, "autologon", "Autologon64.exe");

        public HashSet<string> Problemas { get; } = new HashSet<string>();   // archivos que no se pudieron leer

        public AreaTrabajo(string raiz)
        {
            Raiz = raiz;
            foreach (var d in new[] { DirPerfiles, DirSalas, DirProgramas, Path.GetDirectoryName(RutaSecretos) })
                Directory.CreateDirectory(d);
        }

        public static string RaizPorDefecto()
        {
            string exe = Path.GetDirectoryName(System.Windows.Forms.Application.ExecutablePath);
            return Path.Combine(exe, "LabSetup-datos");
        }

        // ------------------------------------------------------------------ ajustes y perfiles
        public Ajustes LeerAjustes() => File.Exists(RutaAjustes) ? Intentar(() => Json.Leer<Ajustes>(RutaAjustes)) ?? new Ajustes() : new Ajustes();
        public void GuardarAjustes(Ajustes a) => Json.Escribir(RutaAjustes, a);

        public List<Tecnico> Perfiles()
        {
            var r = new List<Tecnico>();
            foreach (var f in Directory.GetFiles(DirPerfiles, "*.json"))
            {
                var t = Intentar(() => Json.Leer<Tecnico>(f), f);
                if (t != null) { t.Normalizar(); r.Add(t); }
            }
            return r.OrderBy(t => t.Nombre).ToList();
        }

        public static string NombreArchivo(string texto)
        {
            var sb = new StringBuilder();
            foreach (char c in texto.Normalize(NormalizationForm.FormD))
            {
                if (char.GetUnicodeCategory(c) == System.Globalization.UnicodeCategory.NonSpacingMark) continue;
                sb.Append(char.IsLetterOrDigit(c) ? char.ToLowerInvariant(c) : '-');
            }
            string s = System.Text.RegularExpressions.Regex.Replace(sb.ToString(), "-+", "-").Trim('-');
            return s.Length == 0 ? "perfil" : s;
        }

        public void GuardarPerfil(Tecnico t, string nombreAnterior = null)
        {
            if (!string.IsNullOrEmpty(nombreAnterior) && nombreAnterior != t.Nombre)
            {
                string viejo = Path.Combine(DirPerfiles, NombreArchivo(nombreAnterior) + ".json");
                if (File.Exists(viejo)) File.Delete(viejo);
            }
            Json.Escribir(Path.Combine(DirPerfiles, NombreArchivo(t.Nombre) + ".json"), t);
        }

        // ------------------------------------------------------------------ secretos
        public Secretos LeerSecretos()
        {
            var s = File.Exists(RutaSecretos) ? Intentar(() => Json.Leer<Secretos>(RutaSecretos), RutaSecretos) : null;
            s ??= new Secretos();
            s.Normalizar();
            return s;
        }
        public void GuardarSecretos(Secretos s) => Json.Escribir(RutaSecretos, s);

        // ------------------------------------------------------------------ nomenclatura
        public CatalogoNomenclatura LeerCatalogo()
        {
            var c = File.Exists(RutaNomenclatura) ? Intentar(() => Json.Leer<CatalogoNomenclatura>(RutaNomenclatura), RutaNomenclatura) : null;
            c ??= CatalogoNomenclatura.PorDefecto();
            c.Normalizar();
            return c;
        }
        public void GuardarCatalogo(CatalogoNomenclatura c) => Json.Escribir(RutaNomenclatura, c);

        // ------------------------------------------------------------------ salas
        public List<SalaEnDisco> Salas()
        {
            var r = new List<SalaEnDisco>();
            foreach (var d in Directory.GetDirectories(DirSalas))
            {
                string f = Path.Combine(d, "sala.json");
                if (!File.Exists(f)) continue;
                var s = Intentar(() => Json.Leer<Sala>(f), f);
                if (s == null) continue;
                s.Normalizar();
                r.Add(new SalaEnDisco { Sala = s, Dir = d });
            }
            return r.OrderBy(x => x.Sala.Id, StringComparer.OrdinalIgnoreCase).ToList();
        }

        /// <summary>Guarda la sala. Si cambio el id, mueve la carpeta (con sus archivos).</summary>
        public SalaEnDisco GuardarSala(Sala s, string idAnterior, string tecnico)
        {
            string dir = Path.Combine(DirSalas, s.Carpeta);
            if (!string.IsNullOrEmpty(idAnterior) && !string.Equals(idAnterior, s.Id, StringComparison.OrdinalIgnoreCase))
            {
                string viejo = Path.Combine(DirSalas, "Sala" + idAnterior);
                if (Directory.Exists(dir)) throw new InvalidOperationException($"Ya existe la sala {s.Id}.");
                if (Directory.Exists(viejo)) Directory.Move(viejo, dir);
            }
            s.Nomenclatura.Prefijo = s.Nomenclatura.PrefijoEfectivo;   // el motor no depende de como se calcula
            s.ConfiguradaPor = tecnico;
            s.Actualizada = DateTime.Now.ToString("yyyy-MM-ddTHH:mm:sszzz");
            Json.Escribir(Path.Combine(dir, "sala.json"), s);
            return new SalaEnDisco { Sala = s, Dir = dir };
        }

        public void EliminarSala(SalaEnDisco s) => APapelera(s.Dir);

        // ------------------------------------------------------------------ programas
        public List<ProgramaEnDisco> Programas()
        {
            var r = new List<ProgramaEnDisco>();
            foreach (var d in Directory.GetDirectories(DirProgramas))
            {
                string f = Path.Combine(d, "programa.json");
                if (!File.Exists(f)) continue;   // netsupport\ y autologon\ son modulos: no llevan programa.json
                var p = Intentar(() => Json.Leer<Programa>(f), f);
                if (p == null) continue;
                p.Normalizar();
                r.Add(new ProgramaEnDisco { Programa = p, Dir = d });
            }
            return r.OrderBy(x => x.Programa.Nombre, StringComparer.OrdinalIgnoreCase).ToList();
        }

        public ProgramaEnDisco GuardarPrograma(Programa p, string idAnterior)
        {
            string dir = Path.Combine(DirProgramas, p.Id);
            if (p.Id == "netsupport" || p.Id == "autologon") throw new InvalidOperationException($"'{p.Id}' esta reservado para un modulo integrado.");
            if (!string.IsNullOrEmpty(idAnterior) && idAnterior != p.Id)
            {
                string viejo = Path.Combine(DirProgramas, idAnterior);
                if (Directory.Exists(dir)) throw new InvalidOperationException($"Ya existe el programa {p.Id}.");
                if (Directory.Exists(viejo)) Directory.Move(viejo, dir);
                foreach (var s in Salas())   // renombrar referencias y archivos por sala
                {
                    bool cambio = false;
                    foreach (var ps in s.Sala.Programas.Where(x => x.Id == idAnterior)) { ps.Id = p.Id; cambio = true; }
                    string a = Path.Combine(s.Dir, "archivos", idAnterior);
                    if (Directory.Exists(a)) Directory.Move(a, Path.Combine(s.Dir, "archivos", p.Id));
                    if (cambio) Json.Escribir(Path.Combine(s.Dir, "sala.json"), s.Sala);
                }
            }
            Json.Escribir(Path.Combine(dir, "programa.json"), p);
            return new ProgramaEnDisco { Programa = p, Dir = dir };
        }

        public void EliminarPrograma(ProgramaEnDisco p) => APapelera(p.Dir);

        /// <summary>Copia un archivo al area de trabajo y devuelve el nombre con que quedo.</summary>
        public static string CopiarA(string origen, string carpeta)
        {
            Directory.CreateDirectory(carpeta);
            string dest = Path.Combine(carpeta, Path.GetFileName(origen));
            if (!string.Equals(Path.GetFullPath(origen), Path.GetFullPath(dest), StringComparison.OrdinalIgnoreCase))
                File.Copy(origen, dest, true);
            return Path.GetFileName(dest);
        }

        public static void CopiarCarpeta(string origen, string destino)
        {
            Directory.CreateDirectory(destino);
            foreach (var f in Directory.GetFiles(origen)) File.Copy(f, Path.Combine(destino, Path.GetFileName(f)), true);
            foreach (var d in Directory.GetDirectories(origen)) CopiarCarpeta(d, Path.Combine(destino, Path.GetFileName(d)));
        }

        void APapelera(string dir)
        {
            if (!Directory.Exists(dir)) return;
            string pap = Path.Combine(Raiz, "_papelera");
            Directory.CreateDirectory(pap);
            Directory.Move(dir, Path.Combine(pap, Path.GetFileName(dir) + "_" + DateTime.Now.ToString("yyyyMMdd_HHmmss")));
        }

        T Intentar<T>(Func<T> f, string ruta = null) where T : class
        {
            try { return f(); }
            catch (Exception e) { if (ruta != null) Problemas.Add($"{ruta.Replace(Raiz + "\\", "")}: {e.Message}"); return null; }
        }
    }
}
