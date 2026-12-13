// Asistente de sala en 5 pasos (Ubicacion, Equipos, Red y cuentas, Que se instala, Resumen), pensado para
// operadores que no son de informatica: preguntas que conocen y todo lo tecnico se calcula solo. Lo avanzado
// (prefijo a mano, digitos, sala de NetSupport, conjunto de claves...) aparece solo en Modo tecnico.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    public class AsistenteSala : Form
    {
        readonly Contexto ctx;
        readonly bool tecnico;
        readonly SalaEnDisco existente;   // null = sala nueva
        readonly Sala s;
        readonly Secretos sec;
        readonly CatalogoNomenclatura cat;
        readonly List<ProgramaEnDisco> catalogo;
        readonly string[] titulos = { "Ubicación", "Equipos", "Red y cuentas", "Qué se instala", "Resumen" };
        readonly List<Panel> pasos = new List<Panel>();
        readonly List<Label> indicadores = new List<Label>();
        readonly Panel host = new Panel { Dock = DockStyle.Fill, BackColor = Estilo.Fondo };
        readonly Button atras, siguiente;
        int actual;
        public string IdGuardado;

        // Paso 1
        ComboCodigo sede, ambito, tipo, torre, uso; ComboBox piso; TextBox codigo, nombre, idManual, prefijoManual; NumericUpDown digitos;
        Label vista1;
        // Paso 2
        NumericUpDown cantidad; CheckBox hayProfesor; TextBox numProf; Label vista2;
        // Paso 3
        RadioButton wifi, cable; ComboBox ssid; TextBox claveWifi; Label estadoWifi; CheckBox unir; Label lblDominio; TextBox fqdn, netbios, ou; Panel panelDominio;
        ComboBox ctaAlumno, ctaProfesor; TextBox claveAlumno, claveProfesor;
        // Paso 4
        CheckBox nss, office, df, tutor, dfProfesor; TextBox roomSpec; ComboBox conjunto; Label lblNss, lblDf; string dfOrigen;
        CheckedListBox programas; ComboBox aplicaA; FlowLayoutPanel archivosSala;
        readonly Dictionary<string, string> archivosNuevos = new Dictionary<string, string>();   // "prog|archivo" -> origen
        readonly Dictionary<string, string> aplica = new Dictionary<string, string>();
        // Paso 5
        TextBox resumen; Label avisos;

        public AsistenteSala(Contexto ctx, SalaEnDisco existente, Sala plantilla)
        {
            this.ctx = ctx; this.existente = existente; tecnico = ctx.Ajustes.ModoTecnico;
            s = existente != null ? Json.Leer<Sala>(Path.Combine(existente.Dir, "sala.json")) : plantilla;
            s.Normalizar();
            sec = ctx.At.LeerSecretos(); cat = ctx.At.LeerCatalogo(); catalogo = ctx.At.Programas();
            foreach (var p in s.Programas) aplica[p.Id] = p.AplicaA;

            AutoScaleDimensions = new SizeF(96F, 96F); AutoScaleMode = AutoScaleMode.Dpi;
            Text = existente == null ? "Nueva sala" : $"Editar sala {s.Id}";
            Icon = Estilo.Icono(); Font = Estilo.Fuente; Size = new Size(900, 720); MinimumSize = new Size(760, 600);
            StartPosition = FormStartPosition.CenterParent; BackColor = Estilo.Fondo; MinimizeBox = false;

            var barraPasos = new FlowLayoutPanel { Dock = DockStyle.Top, Height = 54, Padding = new Padding(22, 14, 22, 0), BackColor = Color.White };
            for (int i = 0; i < titulos.Length; i++)
            {
                int n = i;
                var l = new Label { Text = $"{i + 1}  {titulos[i]}", AutoSize = true, Padding = new Padding(10, 5, 10, 5), Margin = new Padding(0, 0, 8, 0), Font = Estilo.Fuente, Cursor = Cursors.Hand };
                l.Click += (o, e) => { if (existente != null || n < actual) Ir(n); };
                indicadores.Add(l); barraPasos.Controls.Add(l);
            }
            var barra = new FlowLayoutPanel { Dock = DockStyle.Bottom, Height = 56, FlowDirection = FlowDirection.RightToLeft, Padding = new Padding(18, 10, 18, 0), BackColor = Color.White };
            siguiente = Estilo.Boton("Siguiente", true, (o, e) => Siguiente());
            atras = Estilo.Boton("Atrás", false, (o, e) => Ir(actual - 1));
            barra.Controls.Add(siguiente); barra.Controls.Add(atras); barra.Controls.Add(Estilo.Boton("Cancelar", false, (o, e) => DialogResult = DialogResult.Cancel));
            Controls.Add(host); Controls.Add(barraPasos); Controls.Add(barra);

            pasos.Add(Paso1()); pasos.Add(Paso2()); pasos.Add(Paso3()); pasos.Add(Paso4()); pasos.Add(Paso5());
            Actualizar();
            Ir(0);
        }

        // ================================================================== pasos
        Panel Paso1()
        {
            var col = Estilo.Columna(); var n = s.Nomenclatura;
            var (t, g) = Estilo.Seccion("¿Dónde está la sala?", "Elige cada parte de la lista o escribe un código nuevo. Con esto se arma el nombre de los equipos.");
            Estilo.Fila(g, "Sede", sede = new ComboCodigo(cat.Sedes, 260));
            Estilo.Fila(g, "Ámbito", ambito = new ComboCodigo(cat.Ambitos, 260));
            Estilo.Fila(g, "Tipo de equipo", tipo = new ComboCodigo(cat.Tipos, 260));
            Estilo.Fila(g, "Torre", torre = new ComboCodigo(cat.Torres, 260));
            piso = Estilo.Combo(true, Enumerable.Range(0, 11).Select(i => i.ToString("00")).ToArray()); piso.Width = 90; piso.Anchor = AnchorStyles.Left;
            Estilo.Fila(g, "Piso", piso);
            Estilo.Fila(g, "Uso de la sala", uso = new ComboCodigo(cat.Usos, 260));
            codigo = Estilo.Texto_("", 70); codigo.MaxLength = 3; codigo.Font = Estilo.MonoGrande;
            Estilo.Fila(g, "Número de sala", codigo, "los 2 dígitos de la sala dentro del piso (ej. 11 en la sala 211)");
            Estilo.Fila(g, "Nombre (opcional)", nombre = Estilo.Texto_(s.Nombre), "cómo la llaman ustedes, ej. \"Laboratorio de redes\"");
            col.Controls.Add(t);
            col.Controls.Add(CajaVista(out vista1));
            if (tecnico)
            {
                var (ta, ga) = Estilo.Seccion("Modo técnico", "Solo si la sala no sigue la regla normal.");
                Estilo.Fila(ga, "Identificador", idManual = Estilo.Texto_(existente != null && s.Id != IdCalculado(n) ? s.Id : "", 120), "vacío = se calcula (piso + número de sala)");
                Estilo.Fila(ga, "Prefijo a mano", prefijoManual = Estilo.Texto_(n.Prefijo != n.PrefijoCalculado ? n.Prefijo : "", 200), "vacío = se arma con las partes de arriba");
                Estilo.Fila(ga, "Dígitos del equipo", digitos = Estilo.Numero(1, 4, n.DigitosEquipo));
                prefijoManual.CharacterCasing = CharacterCasing.Upper;
                col.Controls.Add(ta);
            }
            sede.Valor = n.Sede; ambito.Valor = n.Ambito; tipo.Valor = n.Tipo; torre.Valor = n.Torre; piso.Text = n.Piso; uso.Valor = n.Uso; codigo.Text = n.CodigoSala;
            foreach (Control c in new Control[] { sede, ambito, tipo, torre, piso, uso, codigo, idManual, prefijoManual }.Where(c => c != null)) c.TextChanged += (o, e) => Actualizar();
            if (digitos != null) digitos.ValueChanged += (o, e) => Actualizar();
            return Envolver(col);
        }

        Panel Paso2()
        {
            var col = Estilo.Columna(); var n = s.Nomenclatura;
            var (t, g) = Estilo.Seccion("¿Cuántos equipos tiene la sala?");
            Estilo.Fila(g, "PCs de alumnos", cantidad = Estilo.Numero(1, 999, n.CantidadEquipos), "se numeran desde el 1");
            Estilo.Fila(g, "", hayProfesor = Estilo.Casilla("La sala tiene un PC del profesor", !string.IsNullOrWhiteSpace(n.NumeroProfesor)));
            Estilo.Fila(g, "Número del PC del profesor", numProf = Estilo.Texto_(string.IsNullOrWhiteSpace(n.NumeroProfesor) ? "00" : n.NumeroProfesor, 70), "normalmente 00");
            col.Controls.Add(t);
            col.Controls.Add(CajaVista(out vista2));
            cantidad.ValueChanged += (o, e) => Actualizar(); hayProfesor.CheckedChanged += (o, e) => Actualizar(); numProf.TextChanged += (o, e) => Actualizar();
            return Envolver(col);
        }

        Panel Paso3()
        {
            var col = Estilo.Columna();
            var (t1, g1) = Estilo.Seccion("¿Cómo se conectan a la red?");
            wifi = new RadioButton { Text = "Wi-Fi", AutoSize = true, Checked = s.Red.EsWifi, Margin = new Padding(0, 6, 14, 0) };
            cable = new RadioButton { Text = "Cable", AutoSize = true, Checked = !s.Red.EsWifi, Margin = new Padding(0, 6, 14, 0) };
            Estilo.Fila(g1, "Conexión", Estilo.Linea(wifi, cable));
            ssid = Estilo.Combo(true, sec.Redes.Keys.ToArray()); ssid.Width = 260; ssid.Anchor = AnchorStyles.Left; ssid.Text = s.Red.Ssid ?? sec.Redes.Keys.FirstOrDefault() ?? "";
            Estilo.Fila(g1, "Red Wi-Fi", ssid);
            claveWifi = Estilo.Texto_("", 260); claveWifi.UseSystemPasswordChar = true;
            Estilo.Fila(g1, "Contraseña del Wi-Fi", Estilo.Linea(claveWifi, estadoWifi = Estilo.Etiqueta("", Estilo.Pequena)));
            col.Controls.Add(t1);

            var (t2, g2) = Estilo.Seccion("Dominio", "La cuenta para unir cada PC al dominio se pide en ese PC y no se guarda.");
            Estilo.Fila(g2, "", unir = Estilo.Casilla("Unir los PCs al dominio", s.Dominio.Unir));
            Estilo.Fila(g2, "Dominio", Estilo.Linea(lblDominio = Estilo.Etiqueta("", Estilo.Negrita), new LinkLabel { Text = "Cambiar", AutoSize = true, Margin = new Padding(0, 6, 0, 0), LinkColor = Estilo.Acento }));
            ((LinkLabel)lblDominio.Parent.Controls[1]).LinkClicked += (o, e) => panelDominio.Visible = !panelDominio.Visible;
            panelDominio = new Panel { AutoSize = true, Visible = tecnico || string.IsNullOrWhiteSpace(s.Dominio.Fqdn), Anchor = AnchorStyles.Left | AnchorStyles.Right };
            var gd = new TableLayoutPanel { ColumnCount = 2, AutoSize = true, Dock = DockStyle.Top };
            gd.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 160)); gd.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            var dPred = ctx.Tecnico?.Predeterminados?.Dominio ?? new Dominio();
            Estilo.Fila(gd, "Nombre completo", fqdn = Estilo.Texto_(s.Dominio.Fqdn ?? dPred.Fqdn, 260), "ej. ejemplo.local");
            Estilo.Fila(gd, "Nombre corto (NetBIOS)", netbios = Estilo.Texto_(s.Dominio.Netbios ?? dPred.Netbios, 160));
            Estilo.Fila(gd, "OU (opcional)", ou = Estilo.Texto_(s.Dominio.Ou ?? dPred.Ou));
            panelDominio.Controls.Add(gd);
            Estilo.FilaCompleta(g2, panelDominio);
            col.Controls.Add(t2);

            var (t3, g3) = Estilo.Seccion("Inicio de sesión automático", "El usuario con que cada PC entra solo al encenderse. Vacío = sin inicio automático.");
            var cuentas = sec.Cuentas.Keys.ToArray();
            ctaAlumno = Estilo.Combo(true, cuentas); ctaAlumno.Width = 300; ctaAlumno.Anchor = AnchorStyles.Left; ctaAlumno.Text = s.Autologon.Alumno ?? "";
            ctaProfesor = Estilo.Combo(true, cuentas); ctaProfesor.Width = 300; ctaProfesor.Anchor = AnchorStyles.Left; ctaProfesor.Text = s.Autologon.Profesor ?? "";
            claveAlumno = Estilo.Texto_("", 200); claveAlumno.UseSystemPasswordChar = true;
            claveProfesor = Estilo.Texto_("", 200); claveProfesor.UseSystemPasswordChar = true;
            Estilo.Fila(g3, "PCs de alumnos", ctaAlumno, "DOMINIO\\usuario, o .\\usuario para un usuario local del PC");
            Estilo.Fila(g3, "   Contraseña", claveAlumno, "déjala vacía si ya está guardada o si prefieres escribirla en cada PC");
            Estilo.Fila(g3, "PC del profesor", ctaProfesor);
            Estilo.Fila(g3, "   Contraseña", claveProfesor);
            col.Controls.Add(t3);

            foreach (var r in new[] { wifi, cable }) r.CheckedChanged += (o, e) => Actualizar();
            ssid.TextChanged += (o, e) => Actualizar(); unir.CheckedChanged += (o, e) => Actualizar(); fqdn.TextChanged += (o, e) => Actualizar(); netbios.TextChanged += (o, e) => Actualizar();
            return Envolver(col);
        }

        Panel Paso4()
        {
            var col = Estilo.Columna(); var m = s.Modulos;
            var (t1, g1) = Estilo.Seccion("¿Qué se instala en la sala?", "Marca lo que usa esta sala. Lo técnico (configuración de NetSupport, claves de Office) se hace solo.");
            Estilo.Fila(g1, "NetSupport School", nss = Estilo.Casilla("Instalar", m.NetSupport.Activo));
            Estilo.Fila(g1, "", lblNss = Estilo.Etiqueta("", Estilo.Pequena, Estilo.TextoSuave));
            if (tecnico)
            {
                roomSpec = Estilo.Texto_(m.NetSupport.RoomSpec, 140); roomSpec.CharacterCasing = CharacterCasing.Upper;
                Estilo.Fila(g1, "   Sala de NetSupport", Estilo.Linea(roomSpec, tutor = Estilo.Casilla("Tutor en el PC del profesor", m.NetSupport.TutorEnProfesor)), "vacío = LAB + número de sala");
                roomSpec.TextChanged += (o, e) => Actualizar();
            }
            Estilo.Fila(g1, "Office", office = Estilo.Casilla("Activar Office", m.Office.Activo));
            if (tecnico)
            {
                conjunto = Estilo.Combo(true, sec.Office.Keys.ToArray()); conjunto.Width = 200; conjunto.Anchor = AnchorStyles.Left;
                conjunto.Text = m.Office.Claves ?? sec.Office.Keys.FirstOrDefault() ?? "";
                Estilo.Fila(g1, "   Claves de Office", conjunto, "conjunto del kit base");
            }
            Estilo.Fila(g1, "Deep Freeze", df = Estilo.Casilla("Instalar al final (congela el PC y lo reinicia)", m.DeepFreeze.Activo));
            Estilo.Fila(g1, "   Instalador", Estilo.Linea(lblDf = Estilo.Etiqueta("", Estilo.Fuente), Estilo.Boton("Elegir...", false, (o, e) => ElegirDF())),
                "el de esta sala, descargado desde la consola de Faronics");
            if (tecnico) Estilo.Fila(g1, "", dfProfesor = Estilo.Casilla("También en el PC del profesor", m.DeepFreeze.EnProfesor));
            col.Controls.Add(t1);

            var (t2, g2) = Estilo.Seccion("Programas extra", "Los de la pantalla Programas. Se instalan en este orden.");
            programas = new CheckedListBox { Height = 150, CheckOnClick = true, Font = Estilo.Fuente, Anchor = AnchorStyles.Left | AnchorStyles.Right, BorderStyle = BorderStyle.FixedSingle, IntegralHeight = false };
            foreach (var ps in s.Programas) { var p = catalogo.FirstOrDefault(c => c.Programa.Id == ps.Id); if (p != null) programas.Items.Add(p, true); }
            foreach (var p in catalogo.Where(c => !s.Programas.Any(x => x.Id == c.Programa.Id))) programas.Items.Add(p, false);
            if (catalogo.Count == 0) Estilo.FilaCompleta(g2, Estilo.Etiqueta("Todavía no hay programas. Se agregan en la pantalla Programas.", null, Estilo.TextoSuave));
            else Estilo.FilaCompleta(g2, programas);
            if (tecnico)
            {
                aplicaA = Estilo.Combo(false, "todos", "alumnos", "profesor"); aplicaA.Width = 120; aplicaA.Anchor = AnchorStyles.Left;
                Estilo.Fila(g2, "Programa marcado: se instala en", aplicaA);
                programas.SelectedIndexChanged += (o, e) => { if (programas.SelectedItem is ProgramaEnDisco p) aplicaA.SelectedItem = aplica.TryGetValue(p.Programa.Id, out var a) ? a : "todos"; };
                aplicaA.SelectedIndexChanged += (o, e) => { if (programas.SelectedItem is ProgramaEnDisco p) aplica[p.Programa.Id] = (string)aplicaA.SelectedItem; };
            }
            archivosSala = new FlowLayoutPanel { FlowDirection = FlowDirection.TopDown, AutoSize = true, WrapContents = false, Anchor = AnchorStyles.Left | AnchorStyles.Right };
            Estilo.FilaCompleta(g2, archivosSala);
            col.Controls.Add(t2);

            foreach (var c in new[] { nss, office, df }) c.CheckedChanged += (o, e) => Actualizar();
            programas.ItemCheck += (o, e) => BeginInvoke((Action)Actualizar);
            if (m.DeepFreeze.Activo && string.IsNullOrEmpty(m.DeepFreeze.Instalador)) BuscarDFEnDescargas();
            return Envolver(col);
        }

        Panel Paso5()
        {
            var col = Estilo.Columna();
            var (t, g) = Estilo.Seccion("Revisa y guarda");
            resumen = new TextBox { Multiline = true, ReadOnly = true, Height = 300, Font = Estilo.Mono, BackColor = Color.White, BorderStyle = BorderStyle.None, Anchor = AnchorStyles.Left | AnchorStyles.Right, ScrollBars = ScrollBars.Vertical };
            Estilo.FilaCompleta(g, resumen);
            Estilo.FilaCompleta(g, avisos = Estilo.Etiqueta("", Estilo.Negrita, Estilo.Aviso, 760));
            col.Controls.Add(t);
            return Envolver(col);
        }

        Panel Envolver(Control c) { var p = new Panel { Dock = DockStyle.Fill }; p.Controls.Add(c); return p; }

        Panel CajaVista(out Label vista)
        {
            var caja = new Panel { BackColor = Estilo.AcentoSuave, Padding = new Padding(18, 12, 18, 12), Margin = new Padding(0, 0, 0, 14), Height = 92 };
            vista = new Label { Dock = DockStyle.Fill, Font = new Font("Segoe UI", 11f), ForeColor = Estilo.Texto };
            caja.Controls.Add(vista);
            return caja;
        }

        // ================================================================== calculos
        Nomenclatura Nom()
        {
            var n = new Nomenclatura
            {
                Sede = sede.Valor, Ambito = ambito.Valor, Tipo = tipo.Valor, Torre = torre.Valor, Piso = (piso.Text ?? "").Trim(), Uso = uso.Valor,
                CodigoSala = (codigo.Text ?? "").Trim().ToUpperInvariant(), DigitosEquipo = digitos != null ? (int)digitos.Value : Math.Max(1, s.Nomenclatura.DigitosEquipo),
                CantidadEquipos = cantidad != null ? (int)cantidad.Value : s.Nomenclatura.CantidadEquipos,
                NumeroProfesor = hayProfesor == null ? s.Nomenclatura.NumeroProfesor : hayProfesor.Checked ? numProf.Text.Trim() : "",
            };
            n.Prefijo = !string.IsNullOrWhiteSpace(prefijoManual?.Text) ? prefijoManual.Text.Trim() : n.PrefijoCalculado;
            return n;
        }

        static string IdCalculado(Nomenclatura n)
        {
            string p = int.TryParse(n.Piso, out int pi) ? pi.ToString() : (n.Piso ?? "");
            return (p + (n.CodigoSala ?? "")).Trim();
        }

        string Id(Nomenclatura n) => !string.IsNullOrWhiteSpace(idManual?.Text) ? idManual.Text.Trim() : IdCalculado(n);
        string Room(string id) => tecnico && !string.IsNullOrWhiteSpace(roomSpec?.Text) ? roomSpec.Text.Trim() : "LAB" + id.ToUpperInvariant();

        void Actualizar()
        {
            if (pasos.Count < 5) return;
            var n = Nom(); string id = Id(n);
            string nombres = n.PrefijoEfectivo.Length == 0 ? "Completa las partes para ver el nombre de los equipos." :
                $"Esta es la sala {id}.   Equipos: {n.NombreEquipo(1)} a {n.NombreEquipo(n.CantidadEquipos)}" +
                (string.IsNullOrWhiteSpace(n.NumeroProfesor) ? "   (sin PC del profesor)" : $"   ·   Profesor: {n.PrefijoEfectivo}{n.NumeroProfesorNormalizado}") +
                (n.Largo > 15 ? $"\n¡Ojo! El nombre tiene {n.Largo} caracteres y Windows admite 15." : $"\nNombre de {n.Largo} caracteres (máximo 15).");
            vista1.Text = vista2.Text = nombres;
            vista1.ForeColor = vista2.ForeColor = n.Largo > 15 ? Estilo.Error : Estilo.Texto;

            ssid.Enabled = claveWifi.Enabled = wifi.Checked;
            bool guardada = sec.Redes.TryGetValue(ssid.Text ?? "", out var k) && !string.IsNullOrEmpty(k);
            estadoWifi.Text = !wifi.Checked ? "" : guardada ? "✓ guardada (escribe solo para cambiarla)" : "falta: escríbela";
            estadoWifi.ForeColor = guardada ? Estilo.Ok : Estilo.Aviso;
            lblDominio.Text = string.IsNullOrWhiteSpace(fqdn.Text) ? "(sin definir)" : $"{fqdn.Text} ({netbios.Text})";
            lblDominio.Parent.Enabled = panelDominio.Enabled = unir.Checked;

            lblNss.Text = nss.Checked ? $"Los alumnos quedan en la sala {Room(id)} de NetSupport; el PC del profesor, con el Tutor." : "";
            if (tecnico) roomSpec.Enabled = tutor.Enabled = nss.Checked;
            lblDf.Text = dfOrigen != null ? $"{Path.GetFileName(dfOrigen)}  (se copia al guardar)" :
                         !string.IsNullOrEmpty(s.Modulos.DeepFreeze.Instalador) ? Path.GetFileName(s.Modulos.DeepFreeze.Instalador) : "sin elegir";
            lblDf.ForeColor = dfOrigen == null && string.IsNullOrEmpty(s.Modulos.DeepFreeze.Instalador) && df.Checked ? Estilo.Aviso : Estilo.Texto;

            // Archivos propios de la sala que piden los programas marcados
            archivosSala.SuspendLayout(); archivosSala.Controls.Clear();
            foreach (ProgramaEnDisco p in programas.CheckedItems)
                foreach (var a in p.Programa.ArchivosPorSala)
                {
                    string clave = p.Programa.Id + "|" + a;
                    bool listo = archivosNuevos.ContainsKey(clave) || (existente != null && File.Exists(Path.Combine(existente.Dir, "archivos", p.Programa.Id, a)));
                    var b = Estilo.Boton(listo ? "Cambiar..." : "Elegir...", false, (o, e) => ElegirArchivo(p, a));
                    archivosSala.Controls.Add(Estilo.Linea(Estilo.Etiqueta($"{p.Programa.Nombre} necesita el archivo \"{a}\" de esta sala:", null, listo ? Estilo.Texto : Estilo.Aviso),
                        Estilo.Etiqueta(listo ? "✓" : "falta", Estilo.Negrita, listo ? Estilo.Ok : Estilo.Aviso), b));
                }
            archivosSala.ResumeLayout();
        }

        // ================================================================== navegacion
        void Ir(int n)
        {
            if (n < 0 || n >= pasos.Count) return;
            actual = n;
            host.SuspendLayout(); host.Controls.Clear(); host.Controls.Add(pasos[n]); host.ResumeLayout();
            for (int i = 0; i < indicadores.Count; i++)
            {
                indicadores[i].BackColor = i == n ? Estilo.Acento : i < n ? Estilo.AcentoSuave : Estilo.Fondo;
                indicadores[i].ForeColor = i == n ? Color.White : i < n ? Estilo.Acento : Estilo.TextoSuave;
            }
            atras.Visible = n > 0;
            siguiente.Text = n == pasos.Count - 1 ? "Guardar sala" : "Siguiente";
            if (n == pasos.Count - 1) ArmarResumen();
        }

        void Siguiente()
        {
            string error = Validar(actual);
            if (error != null) { Estilo.Avisar(this, error, true); return; }
            if (actual == pasos.Count - 1) Guardar(); else Ir(actual + 1);
        }

        string Validar(int paso)
        {
            var n = Nom(); string id = Id(n);
            switch (paso)
            {
                case 0:
                    if (n.PrefijoEfectivo.Length == 0 || string.IsNullOrWhiteSpace(n.CodigoSala)) return "Completa la ubicación y el número de sala.";
                    if (!Sala.IdValido(id)) return "El número de sala solo puede tener letras, números y guiones.";
                    if (!System.Text.RegularExpressions.Regex.IsMatch(n.PrefijoEfectivo, "^[A-Z0-9-]+$")) return "Usa solo letras sin tilde, números y guiones.";
                    if (n.Largo > 15) return $"El nombre de los equipos tendría {n.Largo} caracteres y Windows admite 15. Acorta algún código.";
                    if ((existente == null || !string.Equals(existente.Sala.Id, id, StringComparison.OrdinalIgnoreCase)) && ctx.At.Salas().Any(x => string.Equals(x.Sala.Id, id, StringComparison.OrdinalIgnoreCase)))
                        return $"Ya existe la sala {id}.";
                    return null;
                case 1:
                    if (hayProfesor.Checked && !System.Text.RegularExpressions.Regex.IsMatch(numProf.Text.Trim(), @"^\d{1,4}$")) return "El número del PC del profesor debe ser un número (ej. 00).";
                    return null;
                case 2:
                    if (wifi.Checked && string.IsNullOrWhiteSpace(ssid.Text)) return "Escribe o elige la red Wi-Fi.";
                    if (wifi.Checked && claveWifi.Text == "" && !(sec.Redes.TryGetValue(ssid.Text.Trim(), out var k) && k != "")) return "Escribe la contraseña del Wi-Fi.";
                    if (unir.Checked && (string.IsNullOrWhiteSpace(fqdn.Text) || string.IsNullOrWhiteSpace(netbios.Text))) { panelDominio.Visible = true; return "Completa el nombre del dominio."; }
                    return null;
                default: return null;
            }
        }

        Sala Armar()
        {
            var n = Nom(); string id = Id(n);
            var r = new Sala
            {
                Id = id, Nombre = string.IsNullOrWhiteSpace(nombre.Text) ? $"Sala {id}" : nombre.Text.Trim(),
                ConfiguradaPor = s.ConfiguradaPor, Actualizada = s.Actualizada, Nomenclatura = n,
                Red = wifi.Checked ? new Red { Tipo = "wifi", Ssid = ssid.Text.Trim() } : new Red { Tipo = "cable" },
                Dominio = unir.Checked ? new Dominio { Unir = true, Fqdn = fqdn.Text.Trim(), Netbios = netbios.Text.Trim().ToUpperInvariant(), Ou = string.IsNullOrWhiteSpace(ou.Text) ? null : ou.Text.Trim() } : new Dominio(),
                Autologon = new Autologon { Alumno = Nulo(ctaAlumno.Text), Profesor = n.NumeroProfesor == "" ? null : Nulo(ctaProfesor.Text) },
                Modulos = new Modulos
                {
                    NetSupport = new ModNetSupport { Activo = nss.Checked, RoomSpec = nss.Checked ? Room(id) : null, TutorEnProfesor = tutor?.Checked ?? true },
                    Office = new ModOffice { Activo = office.Checked, Claves = office.Checked ? (Nulo(conjunto?.Text) ?? s.Modulos.Office.Claves ?? sec.Office.Keys.FirstOrDefault()) : null, ProductosSinClave = s.Modulos.Office.ProductosSinClave },
                    DeepFreeze = new ModDeepFreeze { Activo = df.Checked, Instalador = s.Modulos.DeepFreeze.Instalador, EnProfesor = dfProfesor?.Checked ?? s.Modulos.DeepFreeze.EnProfesor },
                },
                Programas = programas.CheckedItems.Cast<ProgramaEnDisco>().Select(p => new ProgramaSala { Id = p.Programa.Id, AplicaA = aplica.TryGetValue(p.Programa.Id, out var a) ? a : "todos" }).ToList(),
            };
            return r;
        }

        static string Nulo(string t) => string.IsNullOrWhiteSpace(t) ? null : t.Trim();

        void ArmarResumen()
        {
            var r = Armar(); var n = r.Nomenclatura;
            var l = new List<string>
            {
                $"Sala {r.Id}  ({r.Nombre})",
                $"Equipos      {n.NombreEquipo(1)} a {n.NombreEquipo(n.CantidadEquipos)}  ({n.CantidadEquipos} PCs de alumnos)",
                $"Profesor     {(n.NumeroProfesor == "" ? "no hay" : n.PrefijoEfectivo + n.NumeroProfesorNormalizado)}",
                $"Red          {(r.Red.EsWifi ? "Wi-Fi " + r.Red.Ssid : "cable")}",
                $"Dominio      {(r.Dominio.Unir ? r.Dominio.Fqdn : "no se unen")}",
                $"Inicio solo  alumnos: {r.Autologon.Alumno ?? "no"}   profesor: {r.Autologon.Profesor ?? "no"}",
                $"NetSupport   {(r.Modulos.NetSupport.Activo ? "sí, sala " + r.Modulos.NetSupport.RoomSpec : "no")}",
                $"Office       {(r.Modulos.Office.Activo ? "sí" : "no")}",
                $"Deep Freeze  {(r.Modulos.DeepFreeze.Activo ? "sí (" + (dfOrigen != null ? Path.GetFileName(dfOrigen) : r.Modulos.DeepFreeze.Instalador == null ? "falta el instalador" : Path.GetFileName(r.Modulos.DeepFreeze.Instalador)) + ")" : "no")}",
                $"Programas    {(r.Programas.Any() ? string.Join(", ", r.Programas.Select(p => catalogo.First(c => c.Programa.Id == p.Id).Programa.Nombre)) : "ninguno")}",
            };
            resumen.Text = string.Join(Environment.NewLine, l);
            var falta = new List<string>();
            if (r.Modulos.DeepFreeze.Activo && dfOrigen == null && string.IsNullOrEmpty(r.Modulos.DeepFreeze.Instalador)) falta.Add("Falta el instalador de Deep Freeze (paso 4).");
            if ((r.Modulos.NetSupport.Activo || r.Modulos.Office.Activo) && KitBase.Faltantes(ctx.At).Any()) falta.Add("El kit base no está completo: NetSupport u Office pueden fallar. Pídeselo al técnico a cargo.");
            if (archivosSala.Controls.Cast<Control>().Any(c => c.Controls.Cast<Control>().Any(x => x.Text == "falta"))) falta.Add("Faltan archivos que piden los programas (paso 4).");
            avisos.Text = falta.Any() ? "Puedes guardar igual, pero antes de ir a la sala:\n• " + string.Join("\n• ", falta) : "Todo listo.";
            avisos.ForeColor = falta.Any() ? Estilo.Aviso : Estilo.Ok;
        }

        // ================================================================== archivos
        void BuscarDFEnDescargas()
        {
            try
            {
                string desc = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads");
                string id = Id(Nom());
                if (string.IsNullOrEmpty(id) || !Directory.Exists(desc)) return;
                var f = new DirectoryInfo(desc).GetFiles("*.exe").Where(x => x.Name.IndexOf(id, StringComparison.OrdinalIgnoreCase) >= 0 &&
                        (x.Name.StartsWith("Lab", StringComparison.OrdinalIgnoreCase) || x.Name.IndexOf("freeze", StringComparison.OrdinalIgnoreCase) >= 0))
                        .OrderByDescending(x => x.LastWriteTime).FirstOrDefault();
                if (f != null) { dfOrigen = f.FullName; }
            }
            catch { }
        }

        void ElegirDF()
        {
            using (var d = new OpenFileDialog { Title = "Instalador de Deep Freeze de esta sala", Filter = "Instaladores (*.exe;*.msi)|*.exe;*.msi",
                InitialDirectory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads") })
                if (d.ShowDialog(this) == DialogResult.OK) { dfOrigen = d.FileName; df.Checked = true; Actualizar(); }
        }

        void ElegirArchivo(ProgramaEnDisco p, string archivo)
        {
            using (var d = new OpenFileDialog { Title = $"Archivo \"{archivo}\" de esta sala para {p.Programa.Nombre}" })
                if (d.ShowDialog(this) == DialogResult.OK) { archivosNuevos[p.Programa.Id + "|" + archivo] = d.FileName; Actualizar(); }
        }

        // ================================================================== guardar
        void Guardar()
        {
            var r = Armar();
            try
            {
                Cursor = Cursors.WaitCursor;
                // Contrasenas escritas en el asistente
                var secretos = ctx.At.LeerSecretos(); bool cambio = false;
                if (wifi.Checked && claveWifi.Text != "") { secretos.Redes[r.Red.Ssid] = claveWifi.Text; cambio = true; }
                if (r.Autologon.Alumno != null && claveAlumno.Text != "") { secretos.Cuentas[r.Autologon.Alumno] = claveAlumno.Text; cambio = true; }
                if (r.Autologon.Profesor != null && claveProfesor.Text != "") { secretos.Cuentas[r.Autologon.Profesor] = claveProfesor.Text; cambio = true; }
                if (cambio) ctx.At.GuardarSecretos(secretos);

                var sd = ctx.At.GuardarSala(r, existente?.Sala.Id, ctx.NombreTecnico);
                if (dfOrigen != null)
                {
                    r.Modulos.DeepFreeze.Instalador = "archivos/deepfreeze/" + AreaTrabajo.CopiarA(dfOrigen, Path.Combine(sd.Dir, "archivos", "deepfreeze"));
                    sd = ctx.At.GuardarSala(r, r.Id, ctx.NombreTecnico);
                }
                foreach (var kv in archivosNuevos)
                {
                    var partes = kv.Key.Split('|');
                    string dest = Path.Combine(sd.Dir, "archivos", partes[0], partes[1].Replace('/', '\\'));
                    Directory.CreateDirectory(Path.GetDirectoryName(dest)); File.Copy(kv.Value, dest, true);
                }
                // NetSupport: la configuracion de la sala se genera sola (antes era el boton "Generar .ini")
                string avisoNss = null;
                if (r.Modulos.NetSupport.Activo && !NetSupportIni.EsDeSala(Path.Combine(sd.Dir, "archivos", "netsupport", "client32u.ini"), r.Modulos.NetSupport.RoomSpec))
                {
                    try { NetSupportIni.Generar(ctx.At.DirNetSupport, sd.Dir, r.Modulos.NetSupport.RoomSpec); }
                    catch (Exception e) { avisoNss = "La sala se guardó, pero no se pudo preparar NetSupport: " + e.Message + "\nPídele el kit base al técnico a cargo y vuelve a guardar la sala."; }
                }
                IdGuardado = r.Id;
                Cursor = Cursors.Default;
                if (avisoNss != null) Estilo.Avisar(this, avisoNss, true);
                DialogResult = DialogResult.OK;
            }
            catch (Exception e) { Cursor = Cursors.Default; Estilo.Avisar(this, "No se pudo guardar la sala: " + e.Message, true); }
        }

        // Para capturas y pruebas (--captura con LABSETUP_PRUEBA_GUARDAR=1)
        public void GuardarParaPrueba() { Ir(pasos.Count - 1); Guardar(); }
        public void MostrarPaso(int n) { for (int i = 0; i < n; i++) if (Validar(i) != null) break; Ir(n); }
    }
}
