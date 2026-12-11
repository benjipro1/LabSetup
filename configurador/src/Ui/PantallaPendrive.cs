using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    public class PantallaPendrive : UserControl, IPantalla
    {
        readonly Contexto ctx;
        readonly FlowLayoutPanel col = Estilo.Columna();
        readonly ComboBox destino = Estilo.Combo(false);
        readonly Label infoDestino = Estilo.Etiqueta("", null, Estilo.TextoSuave, 820), infoTecnico = Estilo.Etiqueta(""), tamano = Estilo.Etiqueta("", null, Estilo.TextoSuave);
        readonly CheckedListBox salas = new CheckedListBox { Height = 170, CheckOnClick = true, Font = Estilo.Fuente, Anchor = AnchorStyles.Left | AnchorStyles.Right, BorderStyle = BorderStyle.FixedSingle, IntegralHeight = false };
        readonly CheckBox quitar = Estilo.Casilla("Quitar del pendrive las salas que no esten marcadas", true);
        readonly ListView revision = Estilo.Lista(("", 24), ("Donde", 140), ("Detalle", 640));
        readonly ProgressBar barra = new ProgressBar { Height = 18, Anchor = AnchorStyles.Left | AnchorStyles.Right };
        readonly TextBox log = new TextBox { Multiline = true, ReadOnly = true, ScrollBars = ScrollBars.Vertical, Height = 150, Font = Estilo.Mono, Anchor = AnchorStyles.Left | AnchorStyles.Right, BackColor = Color.White };
        readonly Button preparar;
        bool trabajando;
        public string Titulo => "Preparar pendrive";
        public string Subtitulo => "Escribe en el pendrive el motor, las salas elegidas y solo los instaladores que esas salas usan. Verifica cada archivo.";

        public PantallaPendrive(Contexto ctx)
        {
            this.ctx = ctx; BackColor = Estilo.Fondo; Controls.Add(col);
            var (t1, g1) = Estilo.Seccion("1. Destino");
            destino.Width = 420; destino.Anchor = AnchorStyles.Left;
            Estilo.Fila(g1, "Pendrive", Estilo.Linea(destino, Estilo.Boton("Actualizar", false, (s, e) => CargarUnidades()), Estilo.Boton("Otra carpeta...", false, (s, e) => ElegirCarpeta())));
            Estilo.FilaCompleta(g1, infoDestino);
            col.Controls.Add(t1);

            var (t2, g2) = Estilo.Seccion("2. Salas");
            Estilo.FilaCompleta(g2, salas);
            Estilo.FilaCompleta(g2, Estilo.Linea(Estilo.Boton("Todas", false, (s, e) => Marcar(true)), Estilo.Boton("Ninguna", false, (s, e) => Marcar(false)), quitar, tamano));
            col.Controls.Add(t2);

            var (t3, g3) = Estilo.Seccion("3. Revision", "Errores (rojo) que conviene corregir antes de ir a la sala. Los avisos (amarillo) no impiden configurar.");
            revision.HeaderStyle = ColumnHeaderStyle.None; revision.Height = 150; revision.Anchor = AnchorStyles.Left | AnchorStyles.Right; revision.BorderStyle = BorderStyle.FixedSingle;
            Estilo.FilaCompleta(g3, revision);
            col.Controls.Add(t3);

            var (t4, g4) = Estilo.Seccion("4. Preparar");
            Estilo.FilaCompleta(g4, infoTecnico);
            preparar = Estilo.Boton("Preparar pendrive", true, (s, e) => Preparar());
            Estilo.FilaCompleta(g4, preparar);
            Estilo.FilaCompleta(g4, barra);
            Estilo.FilaCompleta(g4, log);
            col.Controls.Add(t4);

            destino.SelectedIndexChanged += (s, e) => InfoDestino();
            salas.ItemCheck += (s, e) => BeginInvoke((Action)Revisar);
        }

        public void Refrescar()
        {
            if (trabajando) return;
            CargarUnidades();
            var marcadas = salas.CheckedItems.Cast<SalaEnDisco>().Select(x => x.Sala.Id).ToHashSet();
            bool primera = salas.Items.Count == 0;
            salas.Items.Clear();
            foreach (var s in ctx.At.Salas()) salas.Items.Add(s, primera || marcadas.Contains(s.Sala.Id));
            infoTecnico.Text = $"Dueno del pendrive: {ctx.NombreTecnico}  (sale en los reportes de cada PC)";
            Revisar();
        }

        void Marcar(bool v) { for (int i = 0; i < salas.Items.Count; i++) salas.SetItemChecked(i, v); }

        void CargarUnidades()
        {
            string antes = (destino.SelectedItem as Destino)?.Ruta ?? ctx.Ajustes.UltimoDestino;
            destino.Items.Clear();
            foreach (var d in Pendrive.Unidades())
                destino.Items.Add(new Destino { Ruta = d.RootDirectory.FullName, Texto = $"{d.Name}  {(string.IsNullOrEmpty(d.VolumeLabel) ? "(sin etiqueta)" : d.VolumeLabel)}  -  {d.DriveFormat}, {Pendrive.Mb(d.AvailableFreeSpace)} libres" });
            if (!string.IsNullOrEmpty(antes) && Directory.Exists(antes) && !destino.Items.Cast<Destino>().Any(x => x.Ruta == antes) && Path.GetPathRoot(antes) != antes)
                destino.Items.Add(new Destino { Ruta = antes, Texto = antes });
            destino.SelectedItem = destino.Items.Cast<Destino>().FirstOrDefault(x => x.Ruta == antes) ?? (destino.Items.Count > 0 ? destino.Items[0] : null);
            InfoDestino();
        }

        void ElegirCarpeta()
        {
            using (var d = new FolderBrowserDialog { Description = "Carpeta donde crear LabSetup\\ (por ejemplo para copiarla despues a otro pendrive)" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                var item = new Destino { Ruta = d.SelectedPath, Texto = d.SelectedPath };
                destino.Items.Add(item); destino.SelectedItem = item;
            }
        }

        void InfoDestino()
        {
            if (!(destino.SelectedItem is Destino d)) { infoDestino.Text = "No hay pendrives conectados. Conecta uno y pulsa Actualizar, o elige otra carpeta."; return; }
            string c = Pendrive.Carpeta(d.Ruta);
            if (!Directory.Exists(c)) { infoDestino.Text = $"Se creara {c}"; return; }
            var ya = Directory.Exists(Path.Combine(c, "salas")) ? Directory.GetDirectories(Path.Combine(c, "salas")).Select(Path.GetFileName).ToArray() : new string[0];
            int pend = Pendrive.ReportesPendientes(d.Ruta);
            infoDestino.Text = $"Ya tiene LabSetup con {ya.Length} sala(s): {string.Join(", ", ya)}. Sus registros (logs\\) no se tocan." +
                               (pend > 0 ? $"  Tiene {pend} reporte(s) sin enviar al dashboard (logs\\reportes\\): subelos desde la pagina Subir del dashboard." : "");
        }

        void Revisar()
        {
            var elegidas = salas.CheckedItems.Cast<SalaEnDisco>().ToList();
            revision.BeginUpdate(); revision.Items.Clear();
            var hall = Validador.Revisar(ctx.At, elegidas).Where(h => h.Ambito == "General" || h.Ambito.StartsWith("Programa") ? true : elegidas.Any(s => h.Ambito == $"Sala {s.Sala.Id}"));
            foreach (var h in hall.OrderBy(h => h.Nivel == Nivel.Error ? 0 : h.Nivel == Nivel.Aviso ? 1 : 2))
            {
                var it = new ListViewItem(new[] { h.Nivel == Nivel.Ok ? "✓" : h.Nivel == Nivel.Aviso ? "!" : "✕", h.Ambito, h.Mensaje }) { ForeColor = Estilo.ColorDe(h.Nivel), UseItemStyleForSubItems = false };
                it.SubItems[1].ForeColor = it.SubItems[2].ForeColor = Estilo.Texto;
                revision.Items.Add(it);
            }
            revision.EndUpdate();
            if (elegidas.Any()) tamano.Text = $"  Tamano aprox.: {Pendrive.Mb(Pendrive.BytesNecesarios(ctx.At, Opciones(null)))}";
            else tamano.Text = "";
        }

        OpcionesPendrive Opciones(string dest) => new OpcionesPendrive
        {
            Destino = dest, Salas = salas.CheckedItems.Cast<SalaEnDisco>().ToList(), Tecnico = ctx.Tecnico, QuitarOtrasSalas = quitar.Checked,
        };

        async void Preparar()
        {
            if (!(destino.SelectedItem is Destino d)) { Estilo.Avisar(this, "Elige un pendrive o una carpeta."); return; }
            var o = Opciones(d.Ruta);
            if (!o.Salas.Any()) { Estilo.Avisar(this, "Marca al menos una sala."); return; }
            if (ctx.Tecnico == null) { Estilo.Avisar(this, "Crea tu perfil de tecnico primero."); return; }
            int errores = revision.Items.Cast<ListViewItem>().Count(i => i.ForeColor == Estilo.Error);
            if (errores > 0 && !Estilo.Preguntar(this, $"La revision tiene {errores} error(es). En la sala esos pasos van a fallar.\n\nPreparar el pendrive igual?")) return;

            trabajando = true; preparar.Enabled = false; log.Clear(); barra.Value = 0;
            var prog = new Progress<(int Pct, string Msg)>(p => { barra.Value = Math.Max(0, Math.Min(100, p.Pct)); if (p.Msg != null) log.AppendText(p.Msg + Environment.NewLine); });
            try
            {
                await Task.Run(() => Pendrive.Preparar(ctx.At, o, prog));
                ctx.Ajustes.UltimoDestino = d.Ruta; ctx.At.GuardarAjustes(ctx.Ajustes);
                log.AppendText($"{Environment.NewLine}Pendrive listo en {Pendrive.Carpeta(d.Ruta)}. En cada PC de la sala: INICIAR.bat.{Environment.NewLine}");
                if (Estilo.Preguntar(this, "Pendrive listo. Abrir la carpeta?")) Process.Start("explorer.exe", Pendrive.Carpeta(d.Ruta));
            }
            catch (Exception e) { log.AppendText("ERROR: " + e.Message + Environment.NewLine); Estilo.Avisar(this, "No se pudo preparar el pendrive: " + e.Message, true); }
            finally { trabajando = false; preparar.Enabled = true; InfoDestino(); }
        }

        class Destino { public string Ruta, Texto; public override string ToString() => Texto; }
    }
}
