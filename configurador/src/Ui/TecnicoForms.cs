using System;
using System.Drawing;
using System.Linq;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    /// <summary>Crear o editar el perfil de un tecnico y sus valores por defecto para salas nuevas.</summary>
    public class PerfilForm : Form
    {
        public Tecnico Resultado;
        readonly TextBox nombre, contacto, sede, ambito, tipo, uso, profesor, ssid, fqdn, netbios, ou, alumno, docente;
        readonly NumericUpDown digitos;
        readonly RadioButton wifi = new RadioButton { Text = "Wi-Fi", AutoSize = true, Checked = true }, cable = new RadioButton { Text = "Cable", AutoSize = true };
        readonly CheckBox unir = Estilo.Casilla("Unir los equipos a un dominio");

        public PerfilForm(Tecnico t, bool primeraVez)
        {
            t ??= new Tecnico(); t.Normalizar();
            var p = t.Predeterminados;
            AutoScaleDimensions = new SizeF(96F, 96F); AutoScaleMode = AutoScaleMode.Dpi;
            Text = primeraVez ? "LabSetup - Bienvenido" : "Perfil del técnico";
            Icon = Estilo.Icono(); Font = Estilo.Fuente; BackColor = Estilo.Fondo;
            Size = new Size(720, 760); StartPosition = FormStartPosition.CenterParent; FormBorderStyle = FormBorderStyle.FixedDialog; MaximizeBox = false; MinimizeBox = false;
            if (primeraVez) StartPosition = FormStartPosition.CenterScreen;

            var col = Estilo.Columna();
            if (primeraVez)
            {
                var (bt, bg) = Estilo.Seccion("Bienvenido a LabSetup",
                    "Todo empieza por quien configura las salas. Escribe tu nombre: queda en cada sala que configures y en los reportes. " +
                    "Los valores de abajo rellenan las salas nuevas (después puedes cambiarlos en cada sala) y puedes dejarlos vacíos.");
                col.Controls.Add(bt);
            }
            var (t1, g1) = Estilo.Seccion("Técnico");
            Estilo.Fila(g1, "Nombre", nombre = Estilo.Texto_(t.Nombre));
            Estilo.Fila(g1, "Contacto (opcional)", contacto = Estilo.Texto_(t.Contacto));
            col.Controls.Add(t1);

            var (t2, g2) = Estilo.Seccion("Valores por defecto para salas nuevas", "Puedes dejarlos vacíos y completarlos en cada sala.");
            Estilo.Fila(g2, "Sede / Ámbito / Tipo / Uso", Estilo.Linea(sede = Estilo.Texto_(p.Nomenclatura.Sede, 60), ambito = Estilo.Texto_(p.Nomenclatura.Ambito, 50), tipo = Estilo.Texto_(p.Nomenclatura.Tipo, 60), uso = Estilo.Texto_(p.Nomenclatura.Uso, 60)), "códigos que más usas, ej. SE / A / WS / LC");
            Estilo.Fila(g2, "Dígitos del equipo", digitos = Estilo.Numero(1, 4, p.Nomenclatura.DigitosEquipo));
            Estilo.Fila(g2, "Número del PC del profesor", profesor = Estilo.Texto_(p.Nomenclatura.NumeroProfesor ?? "00", 70), "vacío = las salas no tienen PC del profesor");
            wifi.Checked = p.Red.EsWifi; cable.Checked = !p.Red.EsWifi;
            Estilo.Fila(g2, "Red", Estilo.Linea(wifi, cable, ssid = Estilo.Texto_(p.Red.Ssid, 180)));
            unir.Checked = p.Dominio.Unir;
            Estilo.Fila(g2, "Dominio", unir);
            Estilo.Fila(g2, "Nombre completo (FQDN)", fqdn = Estilo.Texto_(p.Dominio.Fqdn), "ej. ejemplo.local");
            Estilo.Fila(g2, "NetBIOS", netbios = Estilo.Texto_(p.Dominio.Netbios, 160), "ej. EJEMPLO");
            Estilo.Fila(g2, "OU (opcional)", ou = Estilo.Texto_(p.Dominio.Ou));
            Estilo.Fila(g2, "Autologon alumnos", alumno = Estilo.Texto_(p.Autologon.Alumno), "DOMINIO\\usuario");
            Estilo.Fila(g2, "Autologon profesor", docente = Estilo.Texto_(p.Autologon.Profesor));
            col.Controls.Add(t2);

            var barra = new FlowLayoutPanel { Dock = DockStyle.Bottom, Height = 52, FlowDirection = FlowDirection.RightToLeft, Padding = new Padding(16, 10, 16, 0), BackColor = Color.White };
            var ok = Estilo.Boton(primeraVez ? "Crear perfil y empezar" : "Guardar", true, (s, e) => Aceptar());
            var cancelar = Estilo.Boton("Cancelar", false, (s, e) => { DialogResult = DialogResult.Cancel; });
            barra.Controls.Add(ok); barra.Controls.Add(cancelar);
            AcceptButton = ok; CancelButton = cancelar;
            Controls.Add(col); Controls.Add(barra);
        }

        void Aceptar()
        {
            if (string.IsNullOrWhiteSpace(nombre.Text)) { Estilo.Avisar(this, "Escribe tu nombre."); nombre.Focus(); return; }
            Resultado = new Tecnico
            {
                Nombre = nombre.Text.Trim(), Contacto = contacto.Text.Trim(),
                Predeterminados = new Predeterminados
                {
                    Nomenclatura = new Nomenclatura { Sede = sede.Text.Trim().ToUpper(), Ambito = ambito.Text.Trim().ToUpper(), Tipo = tipo.Text.Trim().ToUpper(), Uso = uso.Text.Trim().ToUpper(), DigitosEquipo = (int)digitos.Value, NumeroProfesor = profesor.Text.Trim(), CantidadEquipos = 30 },
                    Red = wifi.Checked ? new Red { Tipo = "wifi", Ssid = ssid.Text.Trim() } : new Red { Tipo = "cable" },
                    Dominio = new Dominio { Unir = unir.Checked, Fqdn = fqdn.Text.Trim(), Netbios = netbios.Text.Trim().ToUpper(), Ou = ou.Text.Trim() },
                    Autologon = new Autologon { Alumno = alumno.Text.Trim(), Profesor = docente.Text.Trim() },
                }
            };
            DialogResult = DialogResult.OK;
        }
    }

    /// <summary>Elegir con que perfil trabajar (cada tecnico tiene el suyo).</summary>
    public class SelectorTecnicoForm : Form
    {
        public Tecnico Elegido;
        readonly Contexto ctx;
        readonly ListBox lista = new ListBox { Dock = DockStyle.Fill, Font = new Font("Segoe UI", 11f), IntegralHeight = false, BorderStyle = BorderStyle.None };

        public SelectorTecnicoForm(Contexto ctx)
        {
            this.ctx = ctx;
            AutoScaleDimensions = new SizeF(96F, 96F); AutoScaleMode = AutoScaleMode.Dpi;
            Text = "Elegir técnico"; Icon = Estilo.Icono(); Font = Estilo.Fuente; Size = new Size(460, 420);
            StartPosition = FormStartPosition.CenterParent; FormBorderStyle = FormBorderStyle.FixedDialog; MaximizeBox = false; MinimizeBox = false; BackColor = Color.White;
            var barra = new FlowLayoutPanel { Dock = DockStyle.Bottom, Height = 52, FlowDirection = FlowDirection.RightToLeft, Padding = new Padding(12, 10, 12, 0) };
            barra.Controls.Add(Estilo.Boton("Usar este perfil", true, (s, e) => Usar()));
            barra.Controls.Add(Estilo.Boton("Editar", false, (s, e) => Editar(lista.SelectedItem as Tecnico)));
            barra.Controls.Add(Estilo.Boton("Nuevo", false, (s, e) => Editar(null)));
            var marco = new Panel { Dock = DockStyle.Fill, Padding = new Padding(16) };
            marco.Controls.Add(lista);
            Controls.Add(marco); Controls.Add(barra);
            lista.DisplayMember = "Nombre";
            lista.DoubleClick += (s, e) => Usar();
            Cargar(ctx.NombreTecnico);
        }

        void Cargar(string seleccionar)
        {
            lista.Items.Clear();
            foreach (var t in ctx.At.Perfiles()) lista.Items.Add(t);
            lista.SelectedItem = lista.Items.Cast<Tecnico>().FirstOrDefault(t => t.Nombre == seleccionar) ?? (lista.Items.Count > 0 ? lista.Items[0] : null);
        }

        void Editar(Tecnico t)
        {
            using (var f = new PerfilForm(t, false))
            {
                if (f.ShowDialog(this) != DialogResult.OK) return;
                ctx.At.GuardarPerfil(f.Resultado, t?.Nombre);
                if (t != null && t.Nombre == ctx.NombreTecnico) ctx.UsarTecnico(f.Resultado);
                Cargar(f.Resultado.Nombre);
            }
        }

        void Usar()
        {
            if (!(lista.SelectedItem is Tecnico t)) return;
            Elegido = t; DialogResult = DialogResult.OK;
        }
    }
}
