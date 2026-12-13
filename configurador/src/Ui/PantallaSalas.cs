using System;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    /// <summary>Lista de salas y resumen de la elegida. Crear y editar se hace con el asistente de 5 pasos.</summary>
    public class PantallaSalas : UserControl, IPantalla
    {
        readonly Contexto ctx;
        readonly ListView lista = Estilo.Lista(("Sala", 60), ("Nombre", 130), ("Equipos", 120));
        readonly FlowLayoutPanel col = Estilo.Columna();
        SalaEnDisco elegida;
        public string Titulo => "Salas";
        public string Subtitulo => "Cada sala define cómo se llaman sus equipos y qué se instala en ellos.";

        public PantallaSalas(Contexto ctx)
        {
            this.ctx = ctx; BackColor = Estilo.Fondo;
            var izq = new Panel { Dock = DockStyle.Left, Width = 360, Padding = new Padding(24, 0, 0, 24) };
            var marco = new Panel { Dock = DockStyle.Fill, BackColor = Color.White, Padding = new Padding(1) };
            marco.Paint += (s, e) => { using (var p = new Pen(Estilo.Borde)) e.Graphics.DrawRectangle(p, 0, 0, marco.Width - 1, marco.Height - 1); };
            lista.Dock = DockStyle.Fill; marco.Controls.Add(lista);
            var botones = new FlowLayoutPanel { Dock = DockStyle.Top, Height = 44 };
            botones.Controls.Add(Estilo.Boton("+ Nueva sala", true, (s, e) => NuevaSala()));
            izq.Controls.Add(marco); izq.Controls.Add(botones);
            Controls.Add(col); Controls.Add(izq);
            lista.SelectedIndexChanged += (s, e) => { if (lista.SelectedItems.Count == 1) Mostrar((SalaEnDisco)lista.SelectedItems[0].Tag); };
            lista.DoubleClick += (s, e) => Editar();
        }

        public void Refrescar() => Cargar(elegida?.Sala.Id);

        void Cargar(string seleccionar)
        {
            lista.BeginUpdate(); lista.Items.Clear();
            var salas = ctx.At.Salas();
            foreach (var s in salas)
            {
                var n = s.Sala.Nomenclatura;
                var it = new ListViewItem(new[] { s.Sala.Id, s.Sala.Nombre, $"{n.CantidadEquipos} PCs" }) { Tag = s };
                lista.Items.Add(it);
                if (s.Sala.Id == seleccionar) it.Selected = true;
            }
            lista.EndUpdate();
            if (lista.SelectedItems.Count == 0)
            {
                if (lista.Items.Count > 0) lista.Items[0].Selected = true;
                else Vacio();
            }
        }

        void Vacio()
        {
            elegida = null; col.Controls.Clear();
            var (t, g) = Estilo.Seccion("Todavía no hay salas", "Una sala dice cómo se llaman sus equipos (por ejemplo SEDWSA01LC0105) y qué se instala en ellos.");
            Estilo.FilaCompleta(g, Estilo.Boton("+ Crear la primera sala", true, (s, e) => NuevaSala()));
            col.Controls.Add(t);
        }

        void Mostrar(SalaEnDisco sd)
        {
            elegida = sd; var s = sd.Sala; var n = s.Nomenclatura; var m = s.Modulos;
            col.SuspendLayout(); col.Controls.Clear();
            var (t, g) = Estilo.Seccion($"Sala {s.Id}" + (s.Nombre != $"Sala {s.Id}" ? $" · {s.Nombre}" : ""),
                string.IsNullOrEmpty(s.ConfiguradaPor) ? null : $"Configurada por {s.ConfiguradaPor}" + (s.Actualizada?.Length >= 16 ? $" el {s.Actualizada.Substring(8, 2)}-{s.Actualizada.Substring(5, 2)}-{s.Actualizada.Substring(0, 4)} a las {s.Actualizada.Substring(11, 5)}" : ""));
            Estilo.Fila(g, "Equipos", Estilo.Etiqueta($"{n.NombreEquipo(1)} a {n.NombreEquipo(n.CantidadEquipos)}", Estilo.Mono));
            Estilo.Fila(g, "PC del profesor", Estilo.Etiqueta(n.NumeroProfesor == "" ? "no hay" : n.PrefijoEfectivo + n.NumeroProfesorNormalizado, Estilo.Mono));
            Estilo.Fila(g, "Red", Estilo.Etiqueta(s.Red.EsWifi ? $"Wi-Fi {s.Red.Ssid}" : "Cable"));
            Estilo.Fila(g, "Dominio", Estilo.Etiqueta(s.Dominio.Unir ? s.Dominio.Fqdn : "No se unen a un dominio"));
            Estilo.Fila(g, "Inicio de sesión", Estilo.Etiqueta($"Alumnos: {s.Autologon.Alumno ?? "no"}" + (n.NumeroProfesor == "" ? "" : $"   ·   Profesor: {s.Autologon.Profesor ?? "no"}")));
            var mods = new FlowLayoutPanel { AutoSize = true, Margin = new Padding(0) };
            void Mod(bool activo, string texto) => mods.Controls.Add(new Pastilla((activo ? "✓ " : "✗ ") + texto, activo ? Estilo.Ok : Estilo.TextoSuave));
            Mod(m.NetSupport.Activo, "NetSupport"); Mod(m.Office.Activo, "Office"); Mod(m.DeepFreeze.Activo, "Deep Freeze");
            Estilo.Fila(g, "Se instala", mods);
            var progs = ctx.At.Programas();
            Estilo.Fila(g, "Programas extra", Estilo.Etiqueta(s.Programas.Any() ? string.Join(", ", s.Programas.Select(p => progs.FirstOrDefault(x => x.Programa.Id == p.Id)?.Programa.Nombre ?? p.Id)) : "ninguno"));
            Estilo.FilaCompleta(g, Estilo.Linea(
                Estilo.Boton("Editar", true, (o, e) => Editar()),
                Estilo.Boton("Duplicar", false, (o, e) => Duplicar()),
                Estilo.Boton("Eliminar", false, (o, e) => Eliminar())));
            col.Controls.Add(t);

            var hall = Validador.Revisar(ctx.At, new[] { sd }).Where(h => h.Ambito == $"Sala {s.Id}").ToList();
            var (te, ge) = Estilo.Seccion("Estado");
            foreach (var h in hall.OrderBy(h => h.Nivel == Nivel.Error ? 0 : h.Nivel == Nivel.Aviso ? 1 : 2))
                Estilo.FilaCompleta(ge, Estilo.Etiqueta((h.Nivel == Nivel.Ok ? "✓  " : h.Nivel == Nivel.Aviso ? "!  " : "✗  ") + h.Mensaje, null, Estilo.ColorDe(h.Nivel), 760));
            col.Controls.Add(te);
            col.ResumeLayout();
        }

        public void SeleccionarPrimera() { if (lista.Items.Count > 0) lista.Items[0].Selected = true; }

        public void NuevaSala()
        {
            var t = ctx.Tecnico ?? new Tecnico(); t.Normalizar();
            var p = t.Predeterminados;
            var s = new Sala
            {
                Nomenclatura = new Nomenclatura { Sede = p.Nomenclatura.Sede, Ambito = p.Nomenclatura.Ambito, Tipo = p.Nomenclatura.Tipo, Uso = p.Nomenclatura.Uso, DigitosEquipo = Math.Max(1, p.Nomenclatura.DigitosEquipo), NumeroProfesor = p.Nomenclatura.NumeroProfesor, CantidadEquipos = 30 },
                Red = new Red { Tipo = p.Red.Tipo, Ssid = p.Red.Ssid },
                Dominio = new Dominio { Unir = p.Dominio.Unir, Fqdn = p.Dominio.Fqdn, Netbios = p.Dominio.Netbios, Ou = p.Dominio.Ou },
                Autologon = new Autologon { Alumno = p.Autologon.Alumno, Profesor = p.Autologon.Profesor },
            };
            s.Normalizar();
            s.Modulos.NetSupport.Activo = s.Modulos.Office.Activo = s.Modulos.DeepFreeze.Activo = true;
            Abrir(null, s);
        }

        void Editar() { if (elegida != null) Abrir(elegida, null); }

        void Duplicar()
        {
            if (elegida == null) return;
            var copia = Json.Leer<Sala>(Path.Combine(elegida.Dir, "sala.json")); copia.Normalizar();
            copia.Id = ""; copia.Nombre = ""; copia.Nomenclatura.CodigoSala = ""; copia.Nomenclatura.Prefijo = ""; copia.ConfiguradaPor = ""; copia.Actualizada = "";
            copia.Modulos.DeepFreeze.Instalador = null;   // el instalador de Deep Freeze es propio de cada sala
            Abrir(null, copia);
        }

        void Abrir(SalaEnDisco existente, Sala plantilla)
        {
            using (var f = new AsistenteSala(ctx, existente, plantilla))
                if (f.ShowDialog(FindForm()) == DialogResult.OK) { Cargar(f.IdGuardado); ctx.Notificar(); }
        }

        void Eliminar()
        {
            if (elegida == null) return;
            if (!Estilo.Preguntar(this, $"¿Eliminar la sala {elegida.Sala.Id}?\n\nSe mueve a la papelera de LabSetup (carpeta _papelera), así que se puede recuperar.")) return;
            ctx.At.EliminarSala(elegida); elegida = null; Cargar(null); ctx.Notificar();
        }
    }
}
