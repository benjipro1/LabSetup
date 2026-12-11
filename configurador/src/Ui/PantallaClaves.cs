using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    public class PantallaClaves : UserControl, IPantalla
    {
        readonly Contexto ctx;
        readonly FlowLayoutPanel col = Estilo.Columna();
        readonly CheckBox mostrar = Estilo.Casilla("Mostrar las claves");
        readonly Label estado = Estilo.Etiqueta("", null, Estilo.TextoSuave);
        DataGridView redes, cuentas, office;
        TextBox licLic, licSerie, licMax, licAuth, dUrl, dToken, dCfId, dCfSec;
        public string Titulo => "Claves";
        public string Subtitulo => "Claves de Wi-Fi, cuentas, Office, licencia de NetSupport y dashboard. Se guardan en config\\secretos.json (texto plano).";

        public PantallaClaves(Contexto ctx)
        {
            this.ctx = ctx; BackColor = Estilo.Fondo;
            var barra = new Panel { Dock = DockStyle.Bottom, Height = 56, BackColor = Color.White };
            var bf = new FlowLayoutPanel { Dock = DockStyle.Fill, Padding = new Padding(24, 10, 24, 0) };
            bf.Controls.Add(Estilo.Boton("Guardar claves", true, (s, e) => Guardar()));
            bf.Controls.Add(Estilo.Boton("Descartar cambios", false, (s, e) => Refrescar()));
            mostrar.Margin = new Padding(12, 9, 12, 0); bf.Controls.Add(mostrar);
            estado.Margin = new Padding(8, 9, 0, 0); bf.Controls.Add(estado);
            barra.Controls.Add(bf);
            Controls.Add(col); Controls.Add(barra);

            var (t1, g1) = Estilo.Seccion("Redes Wi-Fi", "Una fila por red (WPA2-Personal). Las salas eligen la red por su nombre.");
            Estilo.FilaCompleta(g1, redes = Grilla(("Red (SSID)", false), ("Clave", true)));
            col.Controls.Add(t1);
            var (t2, g2) = Estilo.Seccion("Cuentas", "Para el inicio automatico (Autologon). Formato DOMINIO\\usuario o .\\usuario. Clave vacia = se pide en cada PC. Las credenciales para unir al dominio NO se guardan aqui.");
            Estilo.FilaCompleta(g2, cuentas = Grilla(("Cuenta", false), ("Clave", true)));
            col.Controls.Add(t2);
            var (t3, g3) = Estilo.Seccion("Office (claves MAK)", "Agrupa las claves en conjuntos (ej. 'office-2024'); cada sala elige un conjunto. Una fila por producto.");
            Estilo.FilaCompleta(g3, office = Grilla(("Conjunto", false), ("Producto", false), ("Clave XXXXX-XXXXX-XXXXX-XXXXX-XXXXX", true)));
            col.Controls.Add(t3);
            var (t4, g4) = Estilo.Seccion("Licencia de NetSupport School", "Del bloque de Windows (\"License Sheet\") de la hoja de licencia, no del de Mac.");
            Estilo.Fila(g4, "Licenciatario", licLic = Estilo.Texto_("", 240));
            Estilo.Fila(g4, "Numero de serie", licSerie = Estilo.Texto_("", 240));
            Estilo.Fila(g4, "Maximo de clientes", licMax = Estilo.Texto_("", 120));
            Estilo.Fila(g4, "Codigo de autorizacion", licAuth = Estilo.Texto_("", 240));
            Estilo.FilaCompleta(g4, Estilo.Boton("Leer desde el archivo de licencia (.txt)...", false, (s, e) => LeerLicencia()));
            col.Controls.Add(t4);
            var (t5, g5) = Estilo.Seccion("Dashboard", "Donde los PCs envian su reporte al terminar cada fase. Vacio = los reportes quedan en el pendrive para subirlos desde la web.");
            Estilo.Fila(g5, "Direccion", dUrl = Estilo.Texto_(), "ej. https://labsetup.ejemplo.cl");
            Estilo.Fila(g5, "Token de la app", dToken = Estilo.Texto_());
            Estilo.Fila(g5, "Cloudflare Access ID", dCfId = Estilo.Texto_());
            Estilo.Fila(g5, "Cloudflare Access secreto", dCfSec = Estilo.Texto_());
            col.Controls.Add(t5);
            mostrar.CheckedChanged += (s, e) => Ocultar();
        }

        DataGridView Grilla(params (string Titulo, bool Secreta)[] cols)
        {
            var g = new DataGridView
            {
                Height = 150, Anchor = AnchorStyles.Left | AnchorStyles.Right, AllowUserToResizeRows = false, RowHeadersWidth = 28, BackgroundColor = Color.White,
                BorderStyle = BorderStyle.FixedSingle, AutoSizeColumnsMode = DataGridViewAutoSizeColumnsMode.Fill, Font = Estilo.Fuente,
                ColumnHeadersHeightSizeMode = DataGridViewColumnHeadersHeightSizeMode.AutoSize, EnableHeadersVisualStyles = false, GridColor = Estilo.Borde,
            };
            g.ColumnHeadersDefaultCellStyle.BackColor = Estilo.Fondo; g.ColumnHeadersDefaultCellStyle.Font = Estilo.Negrita;
            foreach (var c in cols) g.Columns.Add(new DataGridViewTextBoxColumn { HeaderText = c.Titulo, Tag = c.Secreta, SortMode = DataGridViewColumnSortMode.NotSortable });
            g.CellFormatting += (s, e) =>
            {
                if (e.RowIndex < 0 || !(bool)g.Columns[e.ColumnIndex].Tag || mostrar.Checked || !(e.Value is string v) || v == "") return;
                e.Value = new string('•', Math.Min(12, v.Length)); e.FormattingApplied = true;
            };
            g.EditingControlShowing += (s, e) =>
            {
                if (e.Control is TextBox tb) tb.UseSystemPasswordChar = (bool)g.CurrentCell.OwningColumn.Tag && !mostrar.Checked;
            };
            return g;
        }

        void Ocultar()
        {
            foreach (var t in new[] { licAuth, dToken, dCfSec }) t.UseSystemPasswordChar = !mostrar.Checked;
            redes.Invalidate(); cuentas.Invalidate(); office.Invalidate();
        }

        public void Refrescar()
        {
            var s = ctx.At.LeerSecretos();
            redes.Rows.Clear(); foreach (var kv in s.Redes) redes.Rows.Add(kv.Key, kv.Value);
            cuentas.Rows.Clear(); foreach (var kv in s.Cuentas) cuentas.Rows.Add(kv.Key, kv.Value);
            office.Rows.Clear(); foreach (var kv in s.Office) foreach (var c in kv.Value) office.Rows.Add(kv.Key, c.Nombre, c.Clave);
            licLic.Text = s.NetSupport.Licenciatario; licSerie.Text = s.NetSupport.Serie; licMax.Text = s.NetSupport.MaxClientes; licAuth.Text = s.NetSupport.CodigoAutorizacion;
            dUrl.Text = s.Dashboard.Url; dToken.Text = s.Dashboard.Token; dCfId.Text = s.Dashboard.CfAccessClientId; dCfSec.Text = s.Dashboard.CfAccessClientSecret;
            mostrar.Checked = false; Ocultar(); estado.Text = "";
        }

        static IEnumerable<string[]> Filas(DataGridView g) =>
            g.Rows.Cast<DataGridViewRow>().Where(r => !r.IsNewRow).Select(r => r.Cells.Cast<DataGridViewCell>().Select(c => (c.Value as string ?? "").Trim()).ToArray())
             .Where(f => f.Any(x => x != ""));

        void Guardar()
        {
            redes.EndEdit(); cuentas.EndEdit(); office.EndEdit();
            var s = ctx.At.LeerSecretos();
            s.Redes = new Dictionary<string, string>(); s.Cuentas = new Dictionary<string, string>(); s.Office = new Dictionary<string, List<ClaveOffice>>();
            foreach (var f in Filas(redes)) { if (f[0] == "") { Estilo.Avisar(this, "Hay una red sin nombre.", true); return; } s.Redes[f[0]] = f[1]; }
            foreach (var f in Filas(cuentas)) { if (f[0] == "") { Estilo.Avisar(this, "Hay una cuenta sin nombre.", true); return; } s.Cuentas[f[0]] = f[1]; }
            foreach (var f in Filas(office))
            {
                string clave = f[2].ToUpperInvariant();
                if (f[0] == "" || !Secretos.ClaveOfficeValida(clave)) { Estilo.Avisar(this, $"Office: revisa la fila '{f[0]} / {f[1]}' (conjunto y clave XXXXX-XXXXX-XXXXX-XXXXX-XXXXX).", true); return; }
                if (!s.Office.TryGetValue(f[0], out var l)) s.Office[f[0]] = l = new List<ClaveOffice>();
                l.Add(new ClaveOffice { Nombre = f[1], Clave = clave });
            }
            s.NetSupport = new LicenciaNss { Licenciatario = licLic.Text.Trim(), Serie = licSerie.Text.Trim(), MaxClientes = licMax.Text.Trim(), CodigoAutorizacion = licAuth.Text.Trim() };
            s.Dashboard = new DashboardCfg { Url = dUrl.Text.Trim().TrimEnd('/'), Token = dToken.Text.Trim(), CfAccessClientId = dCfId.Text.Trim(), CfAccessClientSecret = dCfSec.Text.Trim() };
            ctx.At.GuardarSecretos(s);
            estado.Text = $"Guardadas a las {DateTime.Now:HH:mm}"; estado.ForeColor = Estilo.Ok;
            ctx.Notificar();
        }

        void LeerLicencia()
        {
            using (var d = new OpenFileDialog { Title = "Hoja de licencia de NetSupport (.txt)", Filter = "Texto (*.txt)|*.txt|Todos|*.*" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                string t = File.ReadAllText(d.FileName);
                int i = t.IndexOf("License Sheet", StringComparison.OrdinalIgnoreCase);
                if (i < 0) { Estilo.Avisar(this, "El archivo no tiene un bloque 'License Sheet' (el de Windows).", true); return; }
                t = t.Substring(i);
                string C(string campo) { var m = Regex.Match(t, campo + @"\s*:\s*(\S+)"); return m.Success ? m.Groups[1].Value : ""; }
                licLic.Text = C("Licensee"); licSerie.Text = C("Serial Number"); licMax.Text = C("Maximum Clients"); licAuth.Text = C("Authorisation");
                estado.Text = "Licencia leida: revisa y guarda."; estado.ForeColor = Estilo.Acento;
            }
        }
    }
}
