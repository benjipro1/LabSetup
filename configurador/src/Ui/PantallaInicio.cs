using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    public class PantallaInicio : UserControl, IPantalla
    {
        readonly Contexto ctx; readonly VentanaPrincipal ventana;
        readonly FlowLayoutPanel col = Estilo.Columna();
        public string Titulo => string.IsNullOrEmpty(ctx.NombreTecnico) ? "Inicio" : $"Hola, {ctx.NombreTecnico.Split(' ')[0]}";
        public string Subtitulo => "Tus salas y lo que falta antes de ir a configurar.";

        public PantallaInicio(Contexto ctx, VentanaPrincipal v) { this.ctx = ctx; ventana = v; BackColor = Estilo.Fondo; Controls.Add(col); }

        public void Refrescar()
        {
            col.SuspendLayout(); col.Controls.Clear();
            var salas = ctx.At.Salas(); var progs = ctx.At.Programas();
            var hall = Validador.Revisar(ctx.At);
            var kit = KitBase.Faltantes(ctx.At);
            int listas = salas.Count(s => !hall.Any(h => h.Ambito == $"Sala {s.Sala.Id}" && h.Nivel == Nivel.Error));

            if (kit.Any())
            {
                var (tk, gk) = Estilo.Seccion("Falta el kit base",
                    "Son los archivos técnicos de NetSupport, Autologon, la licencia y las claves de Office. Se preparan una vez y no hay que tocarlos. " +
                    "Pídele al técnico a cargo su carpeta de LabSetup (\"Exportar para un compañero\") o cárgalo tú en Modo técnico.");
                Estilo.FilaCompleta(gk, Estilo.Etiqueta("Falta: " + string.Join(", ", kit) + ".", Estilo.Negrita, Estilo.Aviso, 800));
                col.Controls.Add(tk);
            }

            var fila = new FlowLayoutPanel { AutoSize = true, WrapContents = false, Margin = new Padding(0, 0, 0, 14), BackColor = Estilo.Fondo };
            fila.Controls.Add(Numero(salas.Count.ToString(), salas.Count == 1 ? "sala" : "salas", Estilo.Acento));
            fila.Controls.Add(Numero(listas.ToString(), listas == 1 ? "lista para ir" : "listas para ir", listas == salas.Count && salas.Any() ? Estilo.Ok : Estilo.Aviso));
            fila.Controls.Add(Numero(progs.Count.ToString(), "programas extra", Estilo.Acento));
            col.Controls.Add(fila);

            var (ta, ga) = Estilo.Seccion("¿Qué quieres hacer?");
            Estilo.FilaCompleta(ga, Estilo.Linea(
                Estilo.Boton("+ Nueva sala", true, (s, e) => { ventana.Mostrar(ventana.Salas); ventana.Salas.NuevaSala(); }),
                Estilo.Boton("Preparar pendrive", false, (s, e) => ventana.Mostrar(ventana.PendriveP)),
                Estilo.Boton("Traer salas de un pendrive...", false, (s, e) => TraerSalas()),
                Estilo.Boton("Exportar para un compañero...", false, (s, e) => Exportar())));
            col.Controls.Add(ta);

            if (!salas.Any())
            {
                var (tp, gp) = Estilo.Seccion("Primeros pasos",
                    "1. Si ya usaban la versión anterior (carpeta papuconfiguracion), impórtala: trae las salas, las contraseñas y el kit base.\n" +
                    "2. Si no, crea una sala con \"Nueva sala\".\n" +
                    "3. Prepara el pendrive y, en cada PC de la sala, abre INICIAR.bat.");
                Estilo.FilaCompleta(gp, Estilo.Boton("Importar la versión anterior...", false, (s, e) => Importar()));
                col.Controls.Add(tp);
            }

            var problemas = hall.Where(h => h.Nivel != Nivel.Ok).OrderBy(h => h.Nivel == Nivel.Error ? 0 : 1).ToList();
            var (te, ge) = Estilo.Seccion("Antes de ir a la sala", problemas.Any() ? "Lo rojo hay que arreglarlo; lo amarillo es solo un aviso." : "Todo listo: puedes preparar el pendrive.");
            foreach (var h in problemas.Take(20))
                Estilo.FilaCompleta(ge, Estilo.Etiqueta((h.Nivel == Nivel.Error ? "✗  " : "!  ") + (h.Ambito == "General" ? "" : h.Ambito + ": ") + h.Mensaje, null, Estilo.ColorDe(h.Nivel), 820));
            foreach (var s in salas.Where(s => !problemas.Any(h => h.Ambito == $"Sala {s.Sala.Id}")))
                Estilo.FilaCompleta(ge, Estilo.Etiqueta($"✓  Sala {s.Sala.Id}: lista", null, Estilo.Ok));
            col.Controls.Add(te);
            col.ResumeLayout();
        }

        static Control Numero(string valor, string texto, Color color)
        {
            var p = new Panel { BackColor = Color.White, Size = new Size(200, 92), Margin = new Padding(0, 0, 14, 0) };
            var v = Estilo.Etiqueta(valor, Estilo.Grande, color); v.Location = new Point(14, 8);
            var t = Estilo.Etiqueta(texto, null, Estilo.TextoSuave); t.Location = new Point(17, 58);
            p.Controls.Add(v); p.Controls.Add(t);
            p.Paint += (s, e) => { using (var pen = new Pen(Estilo.Borde)) e.Graphics.DrawRectangle(pen, 0, 0, p.Width - 1, p.Height - 1); };
            return p;
        }

        void Tarea(string titulo, Func<IProgress<string>, System.Collections.Generic.IEnumerable<string>> trabajo)
        {
            using (var f = new ProgresoForm(titulo))
            {
                var prog = new Progress<string>(f.Agregar);
                f.Shown += async (s, e) =>
                {
                    try { foreach (var l in await Task.Run(() => trabajo(prog).ToList())) f.Agregar(l); f.Terminar(true); }
                    catch (Exception ex) { f.Agregar("No se pudo: " + ex.Message); f.Terminar(false); }
                };
                f.ShowDialog(this);
            }
            ctx.Notificar(); Refrescar();
        }

        void Importar()
        {
            using (var d = new FolderBrowserDialog { Description = "Elige la carpeta papuconfiguracion (la que tiene Configurar-Equipo.ps1)" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                if (!Importador.PareceFormatoAnterior(d.SelectedPath)) { Estilo.Avisar(this, "Esa carpeta no es de la versión anterior (no tiene Configurar-Equipo.ps1 ni DeepFreeze).", true); return; }
                Tarea("Importando la versión anterior", p => { Importador.Importar(d.SelectedPath, ctx.At, ctx.Tecnico, p); return new string[0]; });
            }
        }

        void TraerSalas()
        {
            using (var d = new FolderBrowserDialog { Description = "Elige el pendrive (o su carpeta LabSetup) del que quieres traer salas" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                string dir = Directory.Exists(Path.Combine(d.SelectedPath, "LabSetup", "salas")) ? Path.Combine(d.SelectedPath, "LabSetup") : d.SelectedPath;
                var salas = KitBase.SalasEnPendrive(dir);
                if (!salas.Any()) { Estilo.Avisar(this, "Ahí no hay salas de LabSetup.", true); return; }
                var mias = ctx.At.Salas().Select(s => s.Sala.Id).ToHashSet(StringComparer.OrdinalIgnoreCase);
                using (var f = new Form { Text = "Traer salas", Size = new Size(460, 420), StartPosition = FormStartPosition.CenterParent, Font = Estilo.Fuente, Icon = Estilo.Icono(), FormBorderStyle = FormBorderStyle.FixedDialog, MaximizeBox = false, MinimizeBox = false })
                {
                    var l = new CheckedListBox { Dock = DockStyle.Fill, CheckOnClick = true, BorderStyle = BorderStyle.None };
                    foreach (var s in salas) l.Items.Add($"{s.Sala.Id} - {s.Sala.Nombre}{(mias.Contains(s.Sala.Id) ? "  (ya la tienes: se reemplaza)" : "")}", !mias.Contains(s.Sala.Id));
                    var ok = Estilo.Boton("Traer las marcadas", true, (o, e) => f.DialogResult = DialogResult.OK); ok.Dock = DockStyle.Bottom;
                    f.Controls.Add(l); f.Controls.Add(ok);
                    if (f.ShowDialog(this) != DialogResult.OK) return;
                    var ids = l.CheckedIndices.Cast<int>().Select(i => salas[i].Sala.Id).ToList();
                    Tarea("Trayendo salas", p => KitBase.TraerSalas(ctx.At, dir, ids, true));
                }
            }
        }

        void Exportar()
        {
            using (var d = new FolderBrowserDialog { Description = "Dónde crear la carpeta LabSetup para tu compañero (un pendrive o una carpeta compartida)" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                Tarea("Exportando para un compañero", p =>
                {
                    string dir = KitBase.Exportar(ctx.At, d.SelectedPath, Application.ExecutablePath);
                    return new[] { $"Listo en {dir}", "Tu compañero copia esa carpeta a su PC y abre LabSetup.exe: le pedirá su nombre y tendrá tus salas, programas y el kit base." };
                });
            }
        }
    }

    /// <summary>Ventana con un registro de texto para tareas largas.</summary>
    public class ProgresoForm : Form
    {
        readonly TextBox log = new TextBox { Multiline = true, ReadOnly = true, ScrollBars = ScrollBars.Vertical, Dock = DockStyle.Fill, Font = Estilo.Mono, BackColor = Color.White, BorderStyle = BorderStyle.None };
        readonly Button cerrar;
        public ProgresoForm(string titulo)
        {
            AutoScaleDimensions = new SizeF(96F, 96F); AutoScaleMode = AutoScaleMode.Dpi;
            Text = titulo; Icon = Estilo.Icono(); Font = Estilo.Fuente; Size = new Size(760, 460); StartPosition = FormStartPosition.CenterParent;
            var barra = new FlowLayoutPanel { Dock = DockStyle.Bottom, Height = 52, FlowDirection = FlowDirection.RightToLeft, Padding = new Padding(12, 10, 12, 0) };
            cerrar = Estilo.Boton("Cerrar", true, (s, e) => Close()); cerrar.Enabled = false;
            barra.Controls.Add(cerrar);
            var marco = new Panel { Dock = DockStyle.Fill, Padding = new Padding(12), BackColor = Color.White }; marco.Controls.Add(log);
            Controls.Add(marco); Controls.Add(barra);
            FormClosing += (s, e) => { if (!cerrar.Enabled) e.Cancel = true; };
        }
        public void Agregar(string m) { if (m != null) log.AppendText(m + Environment.NewLine); }
        public void Terminar(bool ok) { Agregar(ok ? "--- Terminado ---" : "--- Terminó con problemas ---"); cerrar.Enabled = true; }
    }

    public class PantallaAcerca : UserControl, IPantalla
    {
        readonly Contexto ctx; readonly VentanaPrincipal ventana; readonly FlowLayoutPanel col = Estilo.Columna();
        public string Titulo => "Acerca de LabSetup";
        public string Subtitulo => $"Versión {Program.Version}";
        public PantallaAcerca(Contexto ctx, VentanaPrincipal v) { this.ctx = ctx; ventana = v; BackColor = Estilo.Fondo; Controls.Add(col); }

        public void Refrescar()
        {
            col.Controls.Clear();
            var (t, g) = Estilo.Seccion("LabSetup",
                "Configura los PCs de las salas después de clonarlos: nombre, red, dominio, inicio de sesión automático, NetSupport, Office, " +
                "programas de la sala y Deep Freeze. Este programa prepara los pendrives; en cada PC se usa INICIAR.bat.");
            Estilo.Fila(g, "Autor", Estilo.Etiqueta(Program.Autor, Estilo.Negrita));
            var link = new LinkLabel { Text = Program.GitHub.Replace("https://", ""), AutoSize = true, Font = Estilo.Fuente, Margin = new Padding(0, 7, 0, 3), LinkColor = Estilo.Acento };
            link.LinkClicked += (s, e) => Process.Start(Program.GitHub);
            Estilo.Fila(g, "GitHub", link);
            Estilo.Fila(g, "Ayuda", Estilo.Etiqueta("Si algo falla o necesitas un cambio, escríbeme por GitHub y adjunta la carpeta logs del pendrive.", null, Estilo.TextoSuave, 700));
            Estilo.Fila(g, "Licencia", Estilo.Etiqueta("MIT (libre para usar y modificar)"));
            col.Controls.Add(t);

            var (t2, g2) = Estilo.Seccion("Tus datos", "Todo lo que configuras se guarda junto al programa. Para llevarte LabSetup a otro PC, usa \"Exportar para un compañero\" en Inicio o copia el .exe con su carpeta.");
            Estilo.Fila(g2, "Carpeta de datos", Estilo.Linea(Estilo.Etiqueta(ctx.At.Raiz, Estilo.Mono), Estilo.Boton("Abrir", false, (s, e) => Process.Start("explorer.exe", ctx.At.Raiz))));
            col.Controls.Add(t2);

            var (t3, g3) = Estilo.Seccion("Modo técnico",
                "Muestra el kit base (archivos de NetSupport y Autologon, licencia, claves de Office, dashboard y listas de nomenclatura) y opciones avanzadas en las salas y los programas. " +
                "Úsalo solo si mantienes LabSetup.");
            var modo = Estilo.Casilla("Activar el modo técnico", ctx.Ajustes.ModoTecnico);
            modo.CheckedChanged += (s, e) => { ctx.Ajustes.ModoTecnico = modo.Checked; ctx.At.GuardarAjustes(ctx.Ajustes); ventana.ActualizarModo(); };
            Estilo.FilaCompleta(g3, modo);
            col.Controls.Add(t3);

            var (t4, g4) = Estilo.Seccion("Cómo se usa en la sala");
            Estilo.FilaCompleta(g4, Estilo.Etiqueta(
                "1. En el PC recién clonado, abre INICIAR.bat desde el pendrive y elige [1]: sala y número de equipo. Conecta la red, cambia el nombre, une al dominio y reinicia.\n" +
                "2. Inicia sesión con el usuario que indica la pantalla, abre INICIAR.bat y elige [2]: inicio automático, NetSupport, Office, programas y Deep Freeze.\n" +
                "3. Después del reinicio, [3] Verificar.\n" +
                "COMPROBAR.bat revisa el pendrive en cualquier PC. Los registros quedan en la carpeta logs del pendrive.", null, null, 900));
            col.Controls.Add(t4);
        }
    }
}
