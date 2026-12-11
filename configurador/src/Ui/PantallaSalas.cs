using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

namespace LabSetup.Ui
{
    public class PantallaSalas : UserControl, IPantalla
    {
        readonly Contexto ctx;
        readonly ListView lista = Estilo.Lista(("Sala", 52), ("Nombre", 92), ("Equipos", 170));
        readonly EditorSala editor;
        public string Titulo => "Salas";
        public string Subtitulo => "Cada sala define como se nombran sus equipos y que se instala en ellos.";

        public PantallaSalas(Contexto ctx)
        {
            this.ctx = ctx; BackColor = Estilo.Fondo;
            editor = new EditorSala(ctx) { Dock = DockStyle.Fill };
            editor.Guardada += id => { Cargar(id); ctx.Notificar(); };

            var izq = new Panel { Dock = DockStyle.Left, Width = 350, Padding = new Padding(24, 0, 0, 24), BackColor = Estilo.Fondo };
            var marcoLista = new Panel { Dock = DockStyle.Fill, BackColor = Color.White, Padding = new Padding(1) };
            marcoLista.Paint += (s, e) => { using (var p = new Pen(Estilo.Borde)) e.Graphics.DrawRectangle(p, 0, 0, marcoLista.Width - 1, marcoLista.Height - 1); };
            lista.Dock = DockStyle.Fill;
            marcoLista.Controls.Add(lista);
            var botones = new FlowLayoutPanel { Dock = DockStyle.Top, Height = 44, BackColor = Estilo.Fondo };
            botones.Controls.Add(Estilo.Boton("+ Nueva", true, (s, e) => NuevaSala()));
            botones.Controls.Add(Estilo.Boton("Duplicar", false, (s, e) => Duplicar()));
            botones.Controls.Add(Estilo.Boton("Eliminar", false, (s, e) => Eliminar()));
            izq.Controls.Add(marcoLista); izq.Controls.Add(botones);
            Controls.Add(editor); Controls.Add(izq);
            lista.SelectedIndexChanged += (s, e) => { if (lista.SelectedItems.Count == 1) editor.Editar((SalaEnDisco)lista.SelectedItems[0].Tag); };
        }

        public void Refrescar() => Cargar(editor.IdActual);

        void Cargar(string seleccionar)
        {
            lista.BeginUpdate();
            lista.Items.Clear();
            foreach (var s in ctx.At.Salas())
            {
                var n = s.Sala.Nomenclatura;
                var it = new ListViewItem(new[] { s.Sala.Id, s.Sala.Nombre, $"{n.PrefijoEfectivo}{new string('x', n.DigitosEquipo)} ({n.CantidadEquipos})" }) { Tag = s };
                lista.Items.Add(it);
                if (s.Sala.Id == seleccionar) it.Selected = true;
            }
            lista.EndUpdate();
            if (lista.SelectedItems.Count == 0 && editor.IdActual == null) editor.Vacio();
        }

        public void SeleccionarPrimera() { if (lista.Items.Count > 0) { lista.Items[0].Selected = true; lista.Focus(); } }
        public void DesplazarAbajo() => editor.IrA(5);

        public void NuevaSala()
        {
            lista.SelectedItems.Clear();
            var t = ctx.Tecnico ?? new Tecnico(); t.Normalizar();
            var p = t.Predeterminados;
            var s = new Sala
            {
                Nomenclatura = new Nomenclatura { Sede = p.Nomenclatura.Sede, Tipo = p.Nomenclatura.Tipo, Uso = p.Nomenclatura.Uso, DigitosEquipo = Math.Max(1, p.Nomenclatura.DigitosEquipo), NumeroProfesor = p.Nomenclatura.NumeroProfesor, CantidadEquipos = 30 },
                Red = new Red { Tipo = p.Red.Tipo, Ssid = p.Red.Ssid },
                Dominio = new Dominio { Unir = p.Dominio.Unir, Fqdn = p.Dominio.Fqdn, Netbios = p.Dominio.Netbios, Ou = p.Dominio.Ou },
                Autologon = new Autologon { Alumno = p.Autologon.Alumno, Profesor = p.Autologon.Profesor },
            };
            s.Normalizar();
            editor.EditarNueva(s);
        }

        void Duplicar()
        {
            if (lista.SelectedItems.Count != 1) return;
            var orig = (SalaEnDisco)lista.SelectedItems[0].Tag;
            var copia = Json.Leer<Sala>(Path.Combine(orig.Dir, "sala.json")); copia.Normalizar();
            copia.Id = ""; copia.Nombre = orig.Sala.Nombre + " (copia)"; copia.Nomenclatura.CodigoSala = ""; copia.Nomenclatura.Prefijo = "";
            copia.Modulos.DeepFreeze.Instalador = null;   // el instalador de Deep Freeze es propio de cada sala
            lista.SelectedItems.Clear();
            editor.EditarNueva(copia);
        }

        void Eliminar()
        {
            if (lista.SelectedItems.Count != 1) return;
            var s = (SalaEnDisco)lista.SelectedItems[0].Tag;
            if (!Estilo.Preguntar(this, $"Eliminar la sala {s.Sala.Id}?\n\nSe mueve a la carpeta _papelera del area de trabajo (se puede recuperar).")) return;
            ctx.At.EliminarSala(s);
            editor.Vacio(); Cargar(null); ctx.Notificar();
        }
    }

    public class EditorSala : UserControl
    {
        readonly Contexto ctx;
        public event Action<string> Guardada;
        public string IdActual { get; private set; }
        string dirActual;
        readonly FlowLayoutPanel col = Estilo.Columna();
        readonly Panel barra = new Panel { Dock = DockStyle.Bottom, Height = 56, BackColor = Color.White };
        readonly Label estado = Estilo.Etiqueta("", null, Estilo.TextoSuave);
        readonly List<Control> secciones = new List<Control>();

        // Campos
        TextBox id, nombre, sede, tipo, torre, piso, uso, codigo, prefijo, numProf, fqdn, netbios, ou, roomSpec, sinClave;
        NumericUpDown digitos, cantidad;
        CheckBox prefijoManual, unir, nss, tutor, office, df, dfProfesor;
        RadioButton wifi, cable;
        ComboBox ssid, alumno, profesor, conjunto, aplicaA;
        Label vista, vistaProf, largo, info, estadoRed, estadoIni, dfArchivo, estadoArchivos;
        ListView programas;
        string dfOrigenNuevo;                                         // instalador elegido, se copia al guardar
        readonly Dictionary<string, string> archivosNuevos = new Dictionary<string, string>();   // "prog|archivo" -> origen
        Sala original;
        bool cargando;

        public EditorSala(Contexto ctx)
        {
            this.ctx = ctx; BackColor = Estilo.Fondo;
            var bf = new FlowLayoutPanel { Dock = DockStyle.Fill, Padding = new Padding(24, 10, 24, 0), BackColor = Color.White };
            bf.Controls.Add(Estilo.Boton("Guardar sala", true, (s, e) => Guardar()));
            bf.Controls.Add(Estilo.Boton("Descartar cambios", false, (s, e) => { if (original != null) Cargar(original, dirActual); }));
            estado.Margin = new Padding(8, 9, 0, 0); bf.Controls.Add(estado);
            barra.Controls.Add(bf);
            barra.Paint += (s, e) => { using (var p = new Pen(Estilo.Borde)) e.Graphics.DrawLine(p, 0, 0, barra.Width, 0); };
            Controls.Add(col); Controls.Add(barra);
            Construir();
            Vacio();
        }

        public void IrA(int seccion) { if (seccion < secciones.Count) col.ScrollControlIntoView(secciones[seccion]); }

        void Construir()
        {
            // 0. Sala
            var (t0, g0) = Estilo.Seccion("Sala");
            Estilo.Fila(g0, "Identificador", id = Estilo.Texto_("", 110), "ej. 101 o A-204 (letras, numeros y -). Es el nombre de la carpeta de la sala.");
            Estilo.Fila(g0, "Nombre visible", nombre = Estilo.Texto_());
            Estilo.FilaCompleta(g0, info = Estilo.Etiqueta("", null, Estilo.TextoSuave));
            Agregar(t0);

            // 1. Nomenclatura
            var (t1, g1) = Estilo.Seccion("1. Nomenclatura de los equipos",
                "El nombre de cada PC es el prefijo + el numero de equipo. El prefijo se arma con estos campos (sede, tipo, torre, piso, uso y sala).");
            var campos = new FlowLayoutPanel { AutoSize = true, WrapContents = true, Margin = new Padding(0, 0, 0, 4) };
            foreach (var (etq, ancho, ej, asignar) in new (string, int, string, Action<TextBox>)[] {
                ("Sede", 64, "SED", x => sede = x), ("Tipo", 52, "WS", x => tipo = x), ("Torre", 52, "A", x => torre = x),
                ("Piso", 52, "01", x => piso = x), ("Uso", 52, "LC", x => uso = x), ("Sala", 56, "01", x => codigo = x) })
            {
                var p = new FlowLayoutPanel { FlowDirection = FlowDirection.TopDown, AutoSize = true, Margin = new Padding(0, 0, 10, 0) };
                p.Controls.Add(Estilo.Etiqueta(etq, Estilo.Negrita, Estilo.TextoSuave));
                var tb = Estilo.Texto_("", ancho); tb.CharacterCasing = CharacterCasing.Upper; tb.Font = Estilo.MonoGrande; asignar(tb);
                p.Controls.Add(tb); p.Controls.Add(Estilo.Etiqueta("ej. " + ej, new Font("Segoe UI", 8f), Estilo.TextoSuave));
                campos.Controls.Add(p);
            }
            Estilo.FilaCompleta(g1, campos);
            Estilo.Fila(g1, "Digitos del equipo", digitos = Estilo.Numero(1, 4, 2));
            Estilo.Fila(g1, "Equipos de alumnos", cantidad = Estilo.Numero(1, 9999, 30), "se numeran desde 1");
            Estilo.Fila(g1, "Numero del profesor", numProf = Estilo.Texto_("00", 70), "vacio = la sala no tiene PC de profesor");
            prefijoManual = Estilo.Casilla("Escribir el prefijo a mano");
            prefijo = Estilo.Texto_("", 200); prefijo.CharacterCasing = CharacterCasing.Upper; prefijo.Font = Estilo.Mono;
            Estilo.Fila(g1, "Prefijo", Estilo.Linea(prefijo, prefijoManual));
            var cajaVista = new Panel { BackColor = Estilo.AcentoSuave, Padding = new Padding(14, 10, 14, 10), AutoSize = true, Margin = new Padding(0, 8, 0, 0), Anchor = AnchorStyles.Left | AnchorStyles.Right };
            var fv = new FlowLayoutPanel { FlowDirection = FlowDirection.TopDown, AutoSize = true, BackColor = Estilo.AcentoSuave };
            fv.Controls.Add(Estilo.Etiqueta("Vista previa", Estilo.Negrita, Estilo.Acento));
            fv.Controls.Add(vista = Estilo.Etiqueta("", Estilo.MonoGrande, Estilo.Texto));
            fv.Controls.Add(vistaProf = Estilo.Etiqueta("", Estilo.Mono, Estilo.Texto));
            fv.Controls.Add(largo = Estilo.Etiqueta("", Estilo.Negrita));
            cajaVista.Controls.Add(fv);
            Estilo.FilaCompleta(g1, cajaVista);
            Agregar(t1);

            // 2. Red
            var (t2, g2) = Estilo.Seccion("2. Red", "La red a la que se conecta el PC en la fase 1. Con Wi-Fi se crea un perfil para todos los usuarios con conexion automatica.");
            wifi = new RadioButton { Text = "Wi-Fi", AutoSize = true, Margin = new Padding(0, 6, 12, 0) }; cable = new RadioButton { Text = "Cable", AutoSize = true, Margin = new Padding(0, 6, 12, 0) };
            Estilo.Fila(g2, "Tipo", Estilo.Linea(wifi, cable));
            ssid = Estilo.Combo(true); ssid.Width = 240; ssid.Anchor = AnchorStyles.Left;
            Estilo.Fila(g2, "Red Wi-Fi (SSID)", Estilo.Linea(ssid, estadoRed = Estilo.Etiqueta("")));
            Agregar(t2);

            // 3. Dominio
            var (t3, g3) = Estilo.Seccion("3. Dominio", "Las credenciales para unir al dominio NUNCA se guardan: se piden en cada PC.");
            Estilo.Fila(g3, "", unir = Estilo.Casilla("Unir los equipos al dominio"));
            Estilo.Fila(g3, "Nombre completo (FQDN)", fqdn = Estilo.Texto_("", 260), "ej. ejemplo.local");
            Estilo.Fila(g3, "NetBIOS", netbios = Estilo.Texto_("", 140), "ej. EJEMPLO");
            Estilo.Fila(g3, "OU (opcional)", ou = Estilo.Texto_(), "vacio = contenedor Computers");
            Agregar(t3);

            // 4. Autologon
            var (t4, g4) = Estilo.Seccion("4. Inicio de sesion automatico (Autologon)",
                "Cuenta con que el PC inicia sesion solo. DOMINIO\\usuario, o .\\usuario para una cuenta local. Vacio = sin inicio automatico. Las claves van en Claves > Cuentas.");
            Estilo.Fila(g4, "PCs de alumnos", alumno = Estilo.Combo(true));
            Estilo.Fila(g4, "PC del profesor", profesor = Estilo.Combo(true));
            alumno.Width = profesor.Width = 300; alumno.Anchor = profesor.Anchor = AnchorStyles.Left;
            Agregar(t4);

            // 5. Modulos
            var (t5, g5) = Estilo.Seccion("5. Modulos", "Programas con logica propia. Desmarca los que esta sala no usa.");
            Estilo.Fila(g5, "NetSupport School", nss = Estilo.Casilla("Instalar (alumno en la sala de abajo)"));
            roomSpec = Estilo.Texto_("", 140); roomSpec.CharacterCasing = CharacterCasing.Upper;
            Estilo.Fila(g5, "   Sala de NetSupport", Estilo.Linea(roomSpec, tutor = Estilo.Casilla("Tutor en el PC del profesor", true)));
            Estilo.Fila(g5, "   Archivos .ini", Estilo.Linea(estadoIni = Estilo.Etiqueta(""), Estilo.Boton("Generar .ini", false, (s, e) => GenerarIni())));
            Estilo.Fila(g5, "Office", office = Estilo.Casilla("Activar Office con claves MAK"));
            conjunto = Estilo.Combo(true); conjunto.Width = 200; conjunto.Anchor = AnchorStyles.Left;
            Estilo.Fila(g5, "   Conjunto de claves", conjunto, "de Claves > Office");
            Estilo.Fila(g5, "   Productos sin clave", sinClave = Estilo.Texto_(), "separados por coma; sin activar = aviso, no error");
            Estilo.Fila(g5, "Deep Freeze", df = Estilo.Casilla("Instalar al final (reinicia el PC)"));
            Estilo.Fila(g5, "   Instalador de la sala", Estilo.Linea(dfArchivo = Estilo.Etiqueta("", Estilo.Mono), Estilo.Boton("Elegir...", false, (s, e) => ElegirDF()), dfProfesor = Estilo.Casilla("Tambien en el PC del profesor")));
            Agregar(t5);

            // 6. Programas
            var (t6, g6) = Estilo.Seccion("6. Programas extra", "Marca los programas del catalogo (pantalla Programas) que lleva esta sala. Se instalan en este orden.");
            programas = Estilo.Lista(("Programa", 300), ("Tipo", 120), ("Aplica a", 100), ("Archivos de la sala", 260));
            programas.CheckBoxes = true; programas.Height = 180; programas.Anchor = AnchorStyles.Left | AnchorStyles.Right; programas.BorderStyle = BorderStyle.FixedSingle;
            Estilo.FilaCompleta(g6, programas);
            aplicaA = Estilo.Combo(false, "todos", "alumnos", "profesor"); aplicaA.Width = 120; aplicaA.Anchor = AnchorStyles.Left;
            Estilo.FilaCompleta(g6, Estilo.Linea(Estilo.Etiqueta("Programa seleccionado: aplica a", null, Estilo.TextoSuave), aplicaA,
                Estilo.Boton("Elegir archivo de la sala...", false, (s, e) => ElegirArchivoSala()), estadoArchivos = Estilo.Etiqueta("", null, Estilo.TextoSuave)));
            Agregar(t6);

            // Eventos de la vista previa y estados
            foreach (var c in new Control[] { sede, tipo, torre, piso, uso, codigo, prefijo, numProf }) c.TextChanged += (s, e) => Actualizar();
            digitos.ValueChanged += (s, e) => Actualizar(); cantidad.ValueChanged += (s, e) => Actualizar();
            prefijoManual.CheckedChanged += (s, e) => Actualizar();
            id.TextChanged += (s, e) => { if (!cargando && nss.Checked && (roomSpec.Text == "" || roomSpec.Text.StartsWith("LAB"))) roomSpec.Text = "LAB" + id.Text.ToUpper(); };
            foreach (var r in new[] { wifi, cable }) r.CheckedChanged += (s, e) => Actualizar();
            foreach (var c in new[] { unir, nss, office, df }) c.CheckedChanged += (s, e) => Actualizar();
            ssid.TextChanged += (s, e) => Actualizar(); roomSpec.TextChanged += (s, e) => Actualizar();
            programas.SelectedIndexChanged += (s, e) => { if (programas.SelectedItems.Count == 1) { cargando = true; aplicaA.SelectedItem = programas.SelectedItems[0].SubItems[2].Text; cargando = false; } Actualizar(); };
            programas.ItemChecked += (s, e) => Actualizar();
            aplicaA.SelectedIndexChanged += (s, e) => { if (!cargando && programas.SelectedItems.Count == 1) programas.SelectedItems[0].SubItems[2].Text = (string)aplicaA.SelectedItem; };
        }

        void Agregar(Control seccion) { secciones.Add(seccion); col.Controls.Add(seccion); }

        public void Vacio()
        {
            IdActual = null; original = null; dirActual = null;
            col.Visible = false; barra.Visible = false;
        }

        public void Editar(SalaEnDisco s) => Cargar(s.Sala, s.Dir);
        public void EditarNueva(Sala s) => Cargar(s, null);

        void Cargar(Sala s, string dir)
        {
            cargando = true;
            original = s; dirActual = dir; IdActual = dir == null ? null : s.Id;
            dfOrigenNuevo = null; archivosNuevos.Clear();
            col.Visible = barra.Visible = true;
            var sec = ctx.At.LeerSecretos();
            var n = s.Nomenclatura;
            id.Text = s.Id; nombre.Text = s.Nombre;
            info.Text = dir == null ? $"Sala nueva. Quedara registrada a nombre de {ctx.NombreTecnico}."
                                    : $"Configurada por {(string.IsNullOrEmpty(s.ConfiguradaPor) ? "(desconocido)" : s.ConfiguradaPor)}{(string.IsNullOrEmpty(s.Actualizada) ? "" : ", ultima modificacion " + s.Actualizada.Replace("T", " ").Substring(0, Math.Min(16, s.Actualizada.Length)))}";
            sede.Text = n.Sede; tipo.Text = n.Tipo; torre.Text = n.Torre; piso.Text = n.Piso; uso.Text = n.Uso; codigo.Text = n.CodigoSala;
            digitos.Value = Math.Max(1, Math.Min(4, n.DigitosEquipo)); cantidad.Value = Math.Max(1, Math.Min(9999, n.CantidadEquipos)); numProf.Text = n.NumeroProfesor;
            prefijoManual.Checked = !string.IsNullOrWhiteSpace(n.Prefijo) && n.Prefijo.ToUpper() != n.PrefijoCalculado;
            prefijo.Text = prefijoManual.Checked ? n.Prefijo : n.PrefijoCalculado;
            wifi.Checked = s.Red.EsWifi; cable.Checked = !s.Red.EsWifi;
            ssid.Items.Clear(); ssid.Items.AddRange(sec.Redes.Keys.ToArray()); ssid.Text = s.Red.Ssid ?? "";
            unir.Checked = s.Dominio.Unir; fqdn.Text = s.Dominio.Fqdn; netbios.Text = s.Dominio.Netbios; ou.Text = s.Dominio.Ou;
            var cuentas = sec.Cuentas.Keys.ToArray();
            alumno.Items.Clear(); alumno.Items.AddRange(cuentas); alumno.Text = s.Autologon.Alumno ?? "";
            profesor.Items.Clear(); profesor.Items.AddRange(cuentas); profesor.Text = s.Autologon.Profesor ?? "";
            var m = s.Modulos;
            nss.Checked = m.NetSupport.Activo; roomSpec.Text = m.NetSupport.RoomSpec; tutor.Checked = m.NetSupport.TutorEnProfesor;
            office.Checked = m.Office.Activo; conjunto.Items.Clear(); conjunto.Items.AddRange(sec.Office.Keys.ToArray()); conjunto.Text = m.Office.Claves ?? "";
            sinClave.Text = string.Join(", ", m.Office.ProductosSinClave);
            df.Checked = m.DeepFreeze.Activo; dfProfesor.Checked = m.DeepFreeze.EnProfesor;
            dfArchivo.Text = string.IsNullOrEmpty(m.DeepFreeze.Instalador) ? "(sin elegir)" : Path.GetFileName(m.DeepFreeze.Instalador);

            programas.BeginUpdate(); programas.Items.Clear();
            var catalogo = ctx.At.Programas();
            foreach (var ps in s.Programas)   // primero los de la sala, en su orden
            {
                var p = catalogo.FirstOrDefault(c => c.Programa.Id == ps.Id);
                programas.Items.Add(ItemPrograma(p, ps.Id, ps.AplicaA, true));
            }
            foreach (var p in catalogo.Where(c => !s.Programas.Any(ps => ps.Id == c.Programa.Id)))
                programas.Items.Add(ItemPrograma(p, p.Programa.Id, "todos", false));
            programas.EndUpdate();
            estado.Text = "";
            cargando = false;
            Actualizar();
            col.AutoScrollPosition = new Point(0, 0);
        }

        ListViewItem ItemPrograma(ProgramaEnDisco p, string idProg, string aplica, bool marcado)
        {
            var it = new ListViewItem(new[] { p?.Programa.Nombre ?? $"{idProg} (no esta en el catalogo)", p?.Programa.Tipo ?? "", aplica, "" }) { Checked = marcado, Tag = p ?? (object)idProg };
            if (p == null) it.ForeColor = Estilo.Error;
            return it;
        }

        void Actualizar()
        {
            if (cargando) return;
            prefijo.ReadOnly = !prefijoManual.Checked;
            var n = LeerNomenclatura();
            if (!prefijoManual.Checked) { cargando = true; prefijo.Text = n.PrefijoCalculado; cargando = false; }
            int cant = (int)cantidad.Value;
            vista.Text = $"{n.NombreEquipo(1)}  ...  {n.NombreEquipo(cant)}";
            vistaProf.Text = string.IsNullOrWhiteSpace(numProf.Text) ? "Sin PC de profesor" : $"PC del profesor: {n.PrefijoEfectivo}{n.NumeroProfesorNormalizado}";
            bool okLargo = n.Largo <= 15 && n.PrefijoEfectivo.Length > 0;
            largo.Text = n.PrefijoEfectivo.Length == 0 ? "Completa los campos para ver el nombre" : $"{n.Largo} de 15 caracteres{(okLargo ? "" : "  -  Windows no admite nombres de mas de 15")}";
            largo.ForeColor = okLargo ? Estilo.Ok : Estilo.Error;

            ssid.Enabled = wifi.Checked;
            var sec = ctx.At.LeerSecretos();
            if (wifi.Checked)
            {
                bool tiene = sec.Redes.TryGetValue(ssid.Text ?? "", out var k) && !string.IsNullOrEmpty(k);
                estadoRed.Text = string.IsNullOrWhiteSpace(ssid.Text) ? "" : tiene ? "✓ clave guardada" : "! falta la clave en Claves > Redes";
                estadoRed.ForeColor = tiene ? Estilo.Ok : Estilo.Aviso;
            }
            else estadoRed.Text = "";
            fqdn.Enabled = netbios.Enabled = ou.Enabled = unir.Checked;
            roomSpec.Enabled = tutor.Enabled = nss.Checked;
            conjunto.Enabled = sinClave.Enabled = office.Checked;
            dfProfesor.Enabled = df.Checked;

            if (nss.Checked)
            {
                bool ok = dirActual != null && NetSupportIni.EsDeSala(Path.Combine(dirActual, "archivos", "netsupport", "client32u.ini"), roomSpec.Text);
                estadoIni.Text = ok ? $"✓ client32u.ini de {roomSpec.Text}" : "! faltan (genera con el boton)";
                estadoIni.ForeColor = ok ? Estilo.Ok : Estilo.Aviso;
            }
            else estadoIni.Text = "";

            // Archivos propios de la sala que piden los programas marcados
            foreach (ListViewItem it in programas.Items)
            {
                if (!(it.Tag is ProgramaEnDisco p)) continue;
                var req = p.Programa.ArchivosPorSala.ToList();
                if (!req.Any()) { it.SubItems[3].Text = "-"; continue; }
                int listos = req.Count(a => archivosNuevos.ContainsKey(p.Programa.Id + "|" + a) || (dirActual != null && File.Exists(Path.Combine(dirActual, "archivos", p.Programa.Id, a))));
                it.SubItems[3].Text = $"{listos} de {req.Count}: {string.Join(", ", req)}";
            }
        }

        Nomenclatura LeerNomenclatura() => new Nomenclatura
        {
            Sede = sede.Text.Trim(), Tipo = tipo.Text.Trim(), Torre = torre.Text.Trim(), Piso = piso.Text.Trim(), Uso = uso.Text.Trim(), CodigoSala = codigo.Text.Trim(),
            Prefijo = prefijoManual.Checked ? prefijo.Text.Trim() : "", DigitosEquipo = (int)digitos.Value, CantidadEquipos = (int)cantidad.Value, NumeroProfesor = numProf.Text.Trim(),
        };

        Sala LeerSala()
        {
            var n = LeerNomenclatura();
            if (!prefijoManual.Checked) n.Prefijo = n.PrefijoCalculado;   // se guarda siempre el prefijo efectivo (lo usa el motor)
            var s = new Sala
            {
                Id = id.Text.Trim(), Nombre = nombre.Text.Trim(), ConfiguradaPor = original?.ConfiguradaPor, Actualizada = original?.Actualizada,
                Nomenclatura = n,
                Red = wifi.Checked ? new Red { Tipo = "wifi", Ssid = ssid.Text.Trim() } : new Red { Tipo = "cable" },
                Dominio = unir.Checked ? new Dominio { Unir = true, Fqdn = fqdn.Text.Trim(), Netbios = netbios.Text.Trim().ToUpper(), Ou = ou.Text.Trim() } : new Dominio { Unir = false },
                Autologon = new Autologon { Alumno = Nulo(alumno.Text), Profesor = Nulo(profesor.Text) },
                Modulos = new Modulos
                {
                    NetSupport = new ModNetSupport { Activo = nss.Checked, RoomSpec = Nulo(roomSpec.Text), TutorEnProfesor = tutor.Checked },
                    Office = new ModOffice { Activo = office.Checked, Claves = Nulo(conjunto.Text), ProductosSinClave = sinClave.Text.Split(',').Select(x => x.Trim()).Where(x => x != "").ToList() },
                    DeepFreeze = new ModDeepFreeze { Activo = df.Checked, Instalador = original?.Modulos.DeepFreeze.Instalador, EnProfesor = dfProfesor.Checked },
                },
                Programas = programas.Items.Cast<ListViewItem>().Where(i => i.Checked)
                    .Select(i => new ProgramaSala { Id = i.Tag is ProgramaEnDisco p ? p.Programa.Id : (string)i.Tag, AplicaA = i.SubItems[2].Text }).ToList(),
            };
            if (string.IsNullOrEmpty(s.Nombre)) s.Nombre = "Sala " + s.Id;
            return s;
        }

        static string Nulo(string t) => string.IsNullOrWhiteSpace(t) ? null : t.Trim();

        bool Guardar()
        {
            var s = LeerSala();
            if (!Sala.IdValido(s.Id)) { Estilo.Avisar(this, "El identificador de la sala solo admite letras, numeros y '-'.", true); id.Focus(); return false; }
            if (IdActual == null || !string.Equals(IdActual, s.Id, StringComparison.OrdinalIgnoreCase))
                if (ctx.At.Salas().Any(x => string.Equals(x.Sala.Id, s.Id, StringComparison.OrdinalIgnoreCase))) { Estilo.Avisar(this, $"Ya existe la sala {s.Id}.", true); return false; }
            if (s.Nomenclatura.PrefijoEfectivo.Length == 0) { Estilo.Avisar(this, "Completa la nomenclatura (o escribe el prefijo a mano).", true); return false; }
            if (s.Nomenclatura.Largo > 15 && !Estilo.Preguntar(this, "El nombre de los equipos pasa de 15 caracteres y Windows no lo acepta. Guardar igual?")) return false;
            try
            {
                var sd = ctx.At.GuardarSala(s, IdActual, ctx.NombreTecnico);
                if (dfOrigenNuevo != null)
                {
                    string nombreArchivo = AreaTrabajo.CopiarA(dfOrigenNuevo, Path.Combine(sd.Dir, "archivos", "deepfreeze"));
                    s.Modulos.DeepFreeze.Instalador = "archivos/deepfreeze/" + nombreArchivo;
                    sd = ctx.At.GuardarSala(s, s.Id, ctx.NombreTecnico);
                }
                foreach (var kv in archivosNuevos)
                {
                    var partes = kv.Key.Split('|');
                    string dest = Path.Combine(sd.Dir, "archivos", partes[0], partes[1].Replace('/', '\\'));
                    Directory.CreateDirectory(Path.GetDirectoryName(dest)); File.Copy(kv.Value, dest, true);
                }
                Cargar(sd.Sala, sd.Dir);
                estado.Text = $"Guardada a las {DateTime.Now:HH:mm}"; estado.ForeColor = Estilo.Ok;
                Guardada?.Invoke(sd.Sala.Id);
                return true;
            }
            catch (Exception e) { Estilo.Avisar(this, "No se pudo guardar: " + e.Message, true); return false; }
        }

        void GenerarIni()
        {
            if (!nss.Checked || string.IsNullOrWhiteSpace(roomSpec.Text)) { Estilo.Avisar(this, "Activa NetSupport y escribe la sala de NetSupport."); return; }
            if (!Guardar()) return;
            try
            {
                Cursor = Cursors.WaitCursor;
                string r = NetSupportIni.Generar(ctx.At.DirNetSupport, dirActual, roomSpec.Text.Trim());
                estado.Text = "Generados: " + r; estado.ForeColor = Estilo.Ok;
                Actualizar();
            }
            catch (Exception e) { Estilo.Avisar(this, e.Message, true); }
            finally { Cursor = Cursors.Default; }
        }

        void ElegirDF()
        {
            using (var d = new OpenFileDialog { Title = "Instalador de Deep Freeze de esta sala", Filter = "Instaladores (*.exe;*.msi)|*.exe;*.msi" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                dfOrigenNuevo = d.FileName; dfArchivo.Text = Path.GetFileName(d.FileName) + " (se copia al guardar)"; df.Checked = true;
            }
        }

        void ElegirArchivoSala()
        {
            if (programas.SelectedItems.Count != 1 || !(programas.SelectedItems[0].Tag is ProgramaEnDisco p)) { Estilo.Avisar(this, "Selecciona un programa de la lista."); return; }
            var req = p.Programa.ArchivosPorSala.ToList();
            if (!req.Any()) { Estilo.Avisar(this, $"{p.Programa.Nombre} no tiene acciones 'copiar archivo de la sala'. Se agregan en Programas."); return; }
            string archivo = req.Count == 1 ? req[0] : Elegir(req);
            if (archivo == null) return;
            using (var d = new OpenFileDialog { Title = $"Archivo '{archivo}' de esta sala para {p.Programa.Nombre}" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                archivosNuevos[p.Programa.Id + "|" + archivo] = d.FileName;
                estadoArchivos.Text = $"{Path.GetFileName(d.FileName)} -> {archivo} (se copia al guardar)";
                Actualizar();
            }
        }

        string Elegir(List<string> opciones)
        {
            using (var f = new Form { Text = "Que archivo?", Size = new Size(380, 280), StartPosition = FormStartPosition.CenterParent, FormBorderStyle = FormBorderStyle.FixedDialog, Font = Estilo.Fuente })
            {
                var l = new ListBox { Dock = DockStyle.Fill }; l.Items.AddRange(opciones.ToArray()); l.SelectedIndex = 0;
                var ok = Estilo.Boton("Elegir", true, (s, e) => f.DialogResult = DialogResult.OK); ok.Dock = DockStyle.Bottom;
                f.Controls.Add(l); f.Controls.Add(ok);
                return f.ShowDialog(this) == DialogResult.OK ? (string)l.SelectedItem : null;
            }
        }
    }
}
