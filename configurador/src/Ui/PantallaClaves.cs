using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    static class Grillas
    {
        /// <summary>Tabla editable; las columnas marcadas como secretas se ven con puntos salvo que "mostrar" diga lo contrario.</summary>
        public static DataGridView Crear(Func<bool> mostrar, params (string Titulo, bool Secreta)[] cols)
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
                if (e.RowIndex < 0 || !(bool)g.Columns[e.ColumnIndex].Tag || mostrar() || !(e.Value is string v) || v == "") return;
                e.Value = new string('•', Math.Min(12, v.Length)); e.FormattingApplied = true;
            };
            g.EditingControlShowing += (s, e) => { if (e.Control is TextBox tb) tb.UseSystemPasswordChar = (bool)g.CurrentCell.OwningColumn.Tag && !mostrar(); };
            return g;
        }

        public static IEnumerable<string[]> Filas(DataGridView g) =>
            g.Rows.Cast<DataGridViewRow>().Where(r => !r.IsNewRow).Select(r => r.Cells.Cast<DataGridViewCell>().Select(c => (c.Value as string ?? "").Trim()).ToArray())
             .Where(f => f.Any(x => x != ""));
    }

    /// <summary>Contrasenas que usan los operadores: Wi-Fi y cuentas del inicio de sesion automatico.</summary>
    public class PantallaContrasenas : UserControl, IPantalla
    {
        readonly Contexto ctx;
        readonly FlowLayoutPanel col = Estilo.Columna();
        readonly CheckBox mostrar = Estilo.Casilla("Mostrar las contraseñas");
        readonly Label estado = Estilo.Etiqueta("", null, Estilo.TextoSuave);
        readonly DataGridView redes, cuentas;
        public string Titulo => "Contraseñas";
        public string Subtitulo => "Del Wi-Fi y de los usuarios que inician sesión solos. Se guardan en este PC, en la carpeta de LabSetup, y viajan en el pendrive.";

        public PantallaContrasenas(Contexto ctx)
        {
            this.ctx = ctx; BackColor = Estilo.Fondo;
            var barra = new Panel { Dock = DockStyle.Bottom, Height = 56, BackColor = Color.White };
            var bf = new FlowLayoutPanel { Dock = DockStyle.Fill, Padding = new Padding(24, 10, 24, 0) };
            bf.Controls.Add(Estilo.Boton("Guardar", true, (s, e) => Guardar()));
            bf.Controls.Add(Estilo.Boton("Descartar cambios", false, (s, e) => Refrescar()));
            mostrar.Margin = new Padding(12, 9, 12, 0); bf.Controls.Add(mostrar);
            estado.Margin = new Padding(8, 9, 0, 0); bf.Controls.Add(estado);
            barra.Controls.Add(bf);
            Controls.Add(col); Controls.Add(barra);
            var (t1, g1) = Estilo.Seccion("Redes Wi-Fi", "Una fila por red. Las salas eligen la red por su nombre.");
            Estilo.FilaCompleta(g1, redes = Grillas.Crear(() => mostrar.Checked, ("Red (nombre del Wi-Fi)", false), ("Contraseña", true)));
            col.Controls.Add(t1);
            var (t2, g2) = Estilo.Seccion("Usuarios que inician sesión solos",
                "Como DOMINIO\\usuario, o .\\usuario si es un usuario local del PC. Si dejas la contraseña vacía, se pedirá en cada PC. La cuenta para unir los PCs al dominio NO se guarda aquí.");
            Estilo.FilaCompleta(g2, cuentas = Grillas.Crear(() => mostrar.Checked, ("Usuario", false), ("Contraseña", true)));
            col.Controls.Add(t2);
            var (t3, g3) = Estilo.Seccion("Cuidado");
            Estilo.FilaCompleta(g3, Estilo.Etiqueta("Estas contraseñas quedan en el pendrive para que los PCs las usen. Trata el pendrive como una llave: no lo dejes en un PC de alumnos ni en carpetas compartidas.", null, Estilo.Aviso, 760));
            col.Controls.Add(t3);
            mostrar.CheckedChanged += (s, e) => { redes.Invalidate(); cuentas.Invalidate(); };
        }

        public void Refrescar()
        {
            var s = ctx.At.LeerSecretos();
            redes.Rows.Clear(); foreach (var kv in s.Redes) redes.Rows.Add(kv.Key, kv.Value);
            cuentas.Rows.Clear(); foreach (var kv in s.Cuentas) cuentas.Rows.Add(kv.Key, kv.Value);
            mostrar.Checked = false; estado.Text = "";
        }

        void Guardar()
        {
            redes.EndEdit(); cuentas.EndEdit();
            var s = ctx.At.LeerSecretos();
            s.Redes = new Dictionary<string, string>(); s.Cuentas = new Dictionary<string, string>();
            foreach (var f in Grillas.Filas(redes)) { if (f[0] == "") { Estilo.Avisar(this, "Hay una red sin nombre.", true); return; } s.Redes[f[0]] = f[1]; }
            foreach (var f in Grillas.Filas(cuentas)) { if (f[0] == "") { Estilo.Avisar(this, "Hay una contraseña sin usuario.", true); return; } s.Cuentas[f[0]] = f[1]; }
            ctx.At.GuardarSecretos(s);
            estado.Text = $"Guardado a las {DateTime.Now:HH:mm}"; estado.ForeColor = Estilo.Ok;
            ctx.Notificar();
        }
    }

    /// <summary>Modo tecnico: el kit base (NetSupport, Autologon, licencia, claves de Office, dashboard) y las listas de nomenclatura.</summary>
    public class PantallaKitBase : UserControl, IPantalla
    {
        readonly Contexto ctx;
        readonly FlowLayoutPanel col = Estilo.Columna();
        readonly CheckBox mostrar = Estilo.Casilla("Mostrar claves");
        readonly Label estado = Estilo.Etiqueta("", null, Estilo.TextoSuave);
        readonly EditorModulos modulos;
        readonly Label banner = Estilo.Etiqueta("", Estilo.Negrita, null, 800);
        DataGridView office, listas;
        TextBox licLic, licSerie, licMax, licAuth, dUrl, dToken, dCfId, dCfSec;
        public string Titulo => "Kit base (modo técnico)";
        public string Subtitulo => "Lo que se prepara una vez y los operadores no necesitan ver. Viaja con \"Exportar para un compañero\".";

        public PantallaKitBase(Contexto ctx)
        {
            this.ctx = ctx; BackColor = Estilo.Fondo;
            modulos = new EditorModulos(ctx);
            var barra = new Panel { Dock = DockStyle.Bottom, Height = 56, BackColor = Color.White };
            var bf = new FlowLayoutPanel { Dock = DockStyle.Fill, Padding = new Padding(24, 10, 24, 0) };
            bf.Controls.Add(Estilo.Boton("Guardar", true, (s, e) => Guardar()));
            bf.Controls.Add(Estilo.Boton("Descartar cambios", false, (s, e) => Refrescar()));
            mostrar.Margin = new Padding(12, 9, 12, 0); bf.Controls.Add(mostrar);
            estado.Margin = new Padding(8, 9, 0, 0); bf.Controls.Add(estado);
            barra.Controls.Add(bf);
            Controls.Add(col); Controls.Add(barra);

            var (t0, g0) = Estilo.Seccion("Estado del kit base");
            Estilo.FilaCompleta(g0, banner);
            Estilo.FilaCompleta(g0, Estilo.Linea(
                Estilo.Boton("Cargar desde una carpeta...", false, (s, e) => Cargar()),
                Estilo.Etiqueta("de un compañero (LabSetup-datos), de un pendrive preparado (LabSetup) o de la versión anterior (papuconfiguracion)", Estilo.Pequena, Estilo.TextoSuave)));
            col.Controls.Add(t0);

            var (t1, g1) = Estilo.Seccion("Archivos de NetSupport y Autologon");
            Estilo.FilaCompleta(g1, modulos.Contenido);
            col.Controls.Add(t1);

            var (t2, g2) = Estilo.Seccion("Licencia de NetSupport School", "Del bloque de Windows (\"License Sheet\") de la hoja de licencia, no del de Mac.");
            Estilo.Fila(g2, "Licenciatario", licLic = Estilo.Texto_("", 240));
            Estilo.Fila(g2, "Número de serie", licSerie = Estilo.Texto_("", 240));
            Estilo.Fila(g2, "Máximo de clientes", licMax = Estilo.Texto_("", 120));
            Estilo.Fila(g2, "Código de autorización", licAuth = Estilo.Texto_("", 240));
            Estilo.FilaCompleta(g2, Estilo.Boton("Leer desde la hoja de licencia (.txt)...", false, (s, e) => LeerLicencia()));
            col.Controls.Add(t2);

            var (t3, g3) = Estilo.Seccion("Claves de Office (MAK)", "Agrupadas en conjuntos; las salas usan el primero salvo que en Modo técnico se elija otro. Una fila por producto.");
            Estilo.FilaCompleta(g3, office = Grillas.Crear(() => mostrar.Checked, ("Conjunto", false), ("Producto", false), ("Clave XXXXX-XXXXX-XXXXX-XXXXX-XXXXX", true)));
            col.Controls.Add(t3);

            var (t4, g4) = Estilo.Seccion("Listas de nomenclatura", "Códigos que aparecen en el paso 1 de cada sala, con su significado. Lista: sede, ambito, tipo, torre o uso.");
            Estilo.FilaCompleta(g4, listas = Grillas.Crear(() => true, ("Lista", false), ("Código", false), ("Significado", false)));
            listas.Height = 220;
            col.Controls.Add(t4);

            var (t5, g5) = Estilo.Seccion("Dashboard", "Dónde envían los PCs su reporte al terminar cada fase. Vacío = los reportes quedan en el pendrive.");
            Estilo.Fila(g5, "Dirección", dUrl = Estilo.Texto_(), "ej. https://labsetup.ejemplo.cl");
            Estilo.Fila(g5, "Token de la app", dToken = Estilo.Texto_());
            Estilo.Fila(g5, "Cloudflare Access ID", dCfId = Estilo.Texto_());
            Estilo.Fila(g5, "Cloudflare Access secreto", dCfSec = Estilo.Texto_());
            col.Controls.Add(t5);
            mostrar.CheckedChanged += (s, e) => Ocultar();
        }

        void Ocultar()
        {
            foreach (var t in new[] { licAuth, dToken, dCfSec }) t.UseSystemPasswordChar = !mostrar.Checked;
            office.Invalidate();
        }

        public void Refrescar()
        {
            var falta = KitBase.Faltantes(ctx.At);
            banner.Text = falta.Any() ? "Falta: " + string.Join(", ", falta) + "." : "✓ Kit base completo.";
            banner.ForeColor = falta.Any() ? Estilo.Aviso : Estilo.Ok;
            modulos.Refrescar();
            var s = ctx.At.LeerSecretos();
            office.Rows.Clear(); foreach (var kv in s.Office) foreach (var c in kv.Value) office.Rows.Add(kv.Key, c.Nombre, c.Clave);
            licLic.Text = s.NetSupport.Licenciatario; licSerie.Text = s.NetSupport.Serie; licMax.Text = s.NetSupport.MaxClientes; licAuth.Text = s.NetSupport.CodigoAutorizacion;
            dUrl.Text = s.Dashboard.Url; dToken.Text = s.Dashboard.Token; dCfId.Text = s.Dashboard.CfAccessClientId; dCfSec.Text = s.Dashboard.CfAccessClientSecret;
            var cat = ctx.At.LeerCatalogo();
            listas.Rows.Clear();
            foreach (var (nom, l) in new[] { ("sede", cat.Sedes), ("ambito", cat.Ambitos), ("tipo", cat.Tipos), ("torre", cat.Torres), ("uso", cat.Usos) })
                foreach (var c in l) listas.Rows.Add(nom, c.Valor, c.Nombre);
            mostrar.Checked = false; Ocultar(); estado.Text = "";
        }

        void Guardar()
        {
            office.EndEdit(); listas.EndEdit();
            var s = ctx.At.LeerSecretos();
            s.Office = new Dictionary<string, List<ClaveOffice>>();
            foreach (var f in Grillas.Filas(office))
            {
                string clave = f[2].ToUpperInvariant();
                if (f[0] == "" || !Secretos.ClaveOfficeValida(clave)) { Estilo.Avisar(this, $"Office: revisa la fila \"{f[0]} / {f[1]}\" (conjunto y clave XXXXX-XXXXX-XXXXX-XXXXX-XXXXX).", true); return; }
                if (!s.Office.TryGetValue(f[0], out var l)) s.Office[f[0]] = l = new List<ClaveOffice>();
                l.Add(new ClaveOffice { Nombre = f[1], Clave = clave });
            }
            s.NetSupport = new LicenciaNss { Licenciatario = licLic.Text.Trim(), Serie = licSerie.Text.Trim(), MaxClientes = licMax.Text.Trim(), CodigoAutorizacion = licAuth.Text.Trim() };
            s.Dashboard = new DashboardCfg { Url = dUrl.Text.Trim().TrimEnd('/'), Token = dToken.Text.Trim(), CfAccessClientId = dCfId.Text.Trim(), CfAccessClientSecret = dCfSec.Text.Trim() };
            var cat = new CatalogoNomenclatura();
            foreach (var f in Grillas.Filas(listas))
            {
                var c = new Codigo { Valor = f[1].ToUpperInvariant(), Nombre = f[2] };
                switch (f[0].ToLowerInvariant().Replace("á", "a"))
                {
                    case "sede": cat.Sedes.Add(c); break; case "ambito": cat.Ambitos.Add(c); break; case "tipo": cat.Tipos.Add(c); break;
                    case "torre": cat.Torres.Add(c); break; case "uso": cat.Usos.Add(c); break;
                    default: Estilo.Avisar(this, $"Listas: \"{f[0]}\" no es una lista (usa sede, ambito, tipo, torre o uso).", true); return;
                }
            }
            ctx.At.GuardarSecretos(s); ctx.At.GuardarCatalogo(cat);
            estado.Text = $"Guardado a las {DateTime.Now:HH:mm}"; estado.ForeColor = Estilo.Ok;
            ctx.Notificar(); Refrescar();
        }

        void LeerLicencia()
        {
            using (var d = new OpenFileDialog { Title = "Hoja de licencia de NetSupport (.txt)", Filter = "Texto (*.txt)|*.txt|Todos|*.*" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                string t = File.ReadAllText(d.FileName);
                int i = t.IndexOf("License Sheet", StringComparison.OrdinalIgnoreCase);
                if (i < 0) { Estilo.Avisar(this, "El archivo no tiene el bloque \"License Sheet\" (el de Windows).", true); return; }
                t = t.Substring(i);
                string C(string campo) { var m = Regex.Match(t, campo + @"\s*:\s*(\S+)"); return m.Success ? m.Groups[1].Value : ""; }
                licLic.Text = C("Licensee"); licSerie.Text = C("Serial Number"); licMax.Text = C("Maximum Clients"); licAuth.Text = C("Authorisation");
                estado.Text = "Licencia leída: revisa y guarda."; estado.ForeColor = Estilo.Acento;
            }
        }

        void Cargar()
        {
            using (var d = new FolderBrowserDialog { Description = "Carpeta LabSetup-datos de un compañero, LabSetup de un pendrive preparado o papuconfiguracion (versión anterior)" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                using (var f = new ProgresoForm("Cargando kit base"))
                {
                    var prog = new Progress<string>(f.Agregar);
                    f.Shown += async (s, e) =>
                    {
                        try
                        {
                            if (Importador.PareceFormatoAnterior(d.SelectedPath)) await Task.Run(() => Importador.Importar(d.SelectedPath, ctx.At, ctx.Tecnico, prog));
                            else foreach (var l in await Task.Run(() => KitBase.Cargar(ctx.At, d.SelectedPath))) f.Agregar(l);
                            f.Terminar(true);
                        }
                        catch (Exception ex) { f.Agregar("No se pudo: " + ex.Message); f.Terminar(false); }
                    };
                    f.ShowDialog(this);
                }
                ctx.Notificar(); Refrescar();
            }
        }
    }
}
