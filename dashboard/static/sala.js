// Pagina de una sala: ubica los equipos segun la distribucion, elige, filtra y edita la distribucion.
// El servidor manda los equipos por numero; aqui se decide en que puesto va cada uno.
(function () {
  'use strict';
  var MAX = { filas: 20, izq: 10, der: 10 };
  var e = { clave: new URLSearchParams(location.search).get('equipo') || '', f: 'todos', vista: 'mapa', hoja: false, mensajes: false, bajado: 0, borrador: null };
  var $ = function (id) { return document.getElementById(id); };
  var sala = function () { return $('sala'); };
  var todos = function (sel) { return Array.prototype.slice.call(sala().querySelectorAll(sel)); };
  var total = function () { return Number(sala().dataset.total); };
  var guardada = function () { return JSON.parse(sala().dataset.distribucion); };
  var crear = function (tag, clase, texto) { var x = document.createElement(tag); if (clase) x.className = clase; if (texto) x.textContent = texto; return x; };

  /** Recorre la sala fila por fila y numera los puestos. n = 0: vacio o sobra. */
  function ubicar(d, cuantos) {
    var ancho = d.izq + d.der, n = 0, filas = [], donde = {};
    for (var f = 0; f < d.filas; f++) {
      var fila = new Array(ancho), alReves = d.orden === 'di' || (d.orden === 'iv' && f % 2 === 1);
      for (var i = 0; i < ancho; i++) {
        var c = alReves ? ancho - 1 - i : i, vacio = d.vacios.indexOf(f + '-' + c) >= 0;
        if (!vacio) n++;
        var num = vacio || n > cuantos ? 0 : n;
        fila[c] = { p: f + '-' + c, vacio: vacio, n: num, lugar: 'Fila ' + (f + 1) + ', puesto ' + (c + 1) };
        if (num) donde[num] = fila[c].lugar;
      }
      filas.push(fila);
    }
    return { filas: filas, donde: donde, puestos: n };
  }

  function columnas(d) {
    var lado = function (n) { return 'repeat(' + n + ', minmax(0, 1fr))'; };
    var partes = ['var(--rot)'];
    if (d.izq) partes.push(lado(d.izq));
    if (d.izq && d.der) partes.push('var(--pas)');
    if (d.der) partes.push(lado(d.der));
    return partes.join(' ');
  }

  /** Dibuja las filas; `celda` da el elemento de cada puesto. */
  function dibujar(d, u, celda) {
    var caja = $('puestos'), filas = document.createDocumentFragment(), foco = document.activeElement;
    u.filas.forEach(function (fila, f) {
      var r = crear('div', 'row');
      r.style.gridTemplateColumns = columnas(d);
      r.append(crear('em', '', 'Fila ' + (f + 1)));
      fila.forEach(function (x, c) {
        if (c === d.izq && d.izq && d.der) r.append(crear('i', 'lib'));
        r.append(celda(x));
      });
      filas.append(r);
    });
    caja.classList.add('armado');
    caja.replaceChildren(filas);
    if (foco && foco !== document.activeElement && caja.contains(foco)) foco.focus({ preventScroll: true });   // mover un boton le quita el foco
  }

  var celdas = {};   // numero -> boton del equipo
  function juntarCeldas() { celdas = {}; todos('.c[data-n]').forEach(function (b) { celdas[b.dataset.n] = b; }); }

  function mapa() {
    if (!total()) return;
    if (e.borrador) return mapaEditable();
    var d = guardada(), u = ubicar(d, total()), conPuesto = sala().dataset.guardada === 'true';
    dibujar(d, u, function (x) { return (x.n && celdas[x.n]) || crear('i', 'lib'); });
    var fuera = Object.keys(celdas).filter(function (n) { return !u.donde[n]; }).map(function (n) { return celdas[n]; });
    $('fuera').hidden = !fuera.length;
    $('fuera').lastElementChild.replaceChildren.apply($('fuera').lastElementChild, fuera);
    var lugar = function (n) { return u.donde[n] || (Number(n) ? 'Sin puesto en el mapa' : ''); };
    if (!conPuesto) return;
    todos('[data-puesto]').forEach(function (t) { t.textContent = lugar(t.dataset.puesto); });
    todos('.ficha').forEach(function (x) { x.querySelector('.donde').textContent = lugar(x.dataset.n); });
  }

  function mapaEditable() {
    var d = e.borrador, u = ubicar(d, total()), faltan = total() - u.puestos;
    var foco = document.activeElement && document.activeElement.dataset ? document.activeElement.dataset.p : '';
    var digitos = Object.keys(celdas).length ? celdas[Object.keys(celdas)[0]].querySelector('b').textContent.length : 2;
    dibujar(d, u, function (x) {
      var b = crear('button', 'c ' + (x.n ? 'ed' : 'va')), num = x.n ? String(x.n).padStart(digitos, '0') : '';
      b.type = 'button';
      b.dataset.p = x.p;
      b.setAttribute('aria-pressed', String(x.vacio));
      b.setAttribute('aria-label', x.lugar + ': ' + (x.vacio ? 'vacío' : x.n ? 'equipo ' + num : 'libre'));
      b.append(num ? crear('b', '', num) : crear('span', '', x.vacio ? 'Vacío' : 'Libre'));
      return b;
    });
    if (foco) { var b = sala().querySelector('[data-p="' + foco + '"]'); if (b) b.focus(); }
    ['filas', 'izq', 'der'].forEach(function (k) {
      var min = k === 'filas' ? 1 : (k === 'izq' ? d.der : d.izq) ? 0 : 1;
      $(k).textContent = d[k];
      $(k + '-menos').disabled = d[k] <= min;
      $(k + '-mas').disabled = d[k] >= MAX[k];
    });
    $('orden').value = d.orden;
    var cabe = $('cabe'), eq = total() + (total() === 1 ? ' equipo' : ' equipos');
    cabe.classList.toggle('mal', faltan > 0);
    cabe.textContent = faltan > 0 ? (faltan === 1 ? 'Falta 1 puesto' : 'Faltan ' + faltan + ' puestos') + ' para ' + eq + '.'
      : faltan < 0 ? (faltan === -1 ? 'Sobra 1 puesto' : 'Sobran ' + -faltan + ' puestos') + ' para ' + eq + '.'
      : 'Puestos justos para ' + eq + '.';
    $('guardar').disabled = faltan > 0;
  }

  function elegir() {
    var claves = todos('.ficha').map(function (x) { return x.dataset.clave; });
    if (claves.indexOf(e.clave) < 0) {
      var b = sala().querySelector('.c[data-k="error"]') || sala().querySelector('.c[data-clave]:not([data-k="sin"])') || sala().querySelector('.c[data-clave]');
      e.clave = b ? b.dataset.clave : '';
    }
    todos('.ficha').forEach(function (x) { x.hidden = x.dataset.clave !== e.clave; });
    todos('.c[data-clave]').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.clave === e.clave)); });
    todos('tr[data-clave]').forEach(function (t) { t.classList.toggle('on', t.dataset.clave === e.clave); });
    $('detalle').classList.toggle('cerrada', !e.hoja);
    todos('.ficha details').forEach(function (x) { x.open = e.mensajes; });
    todos('[data-hoja]').forEach(function (b) { b.setAttribute('aria-expanded', String(e.hoja)); b.textContent = e.hoja ? 'Ocultar detalle' : b.dataset.texto; });
  }

  function aplicar() {
    if (!sala()) return;
    var edita = !!e.borrador;
    if (e.f !== 'todos' && !$('f-' + e.f)) e.f = 'todos';
    mapa();
    elegir();
    $('herramientas').hidden = edita;
    $('detalle').hidden = edita || !e.clave;
    if ($('editor')) $('editor').hidden = !edita;
    $('mapa').hidden = !edita && e.vista !== 'mapa';
    $('tabla').hidden = edita || e.vista !== 'tabla';
    ['nota-mapa', 'faltan'].forEach(function (id) { if ($(id)) $(id).hidden = edita; });
    todos('.fuera').forEach(function (x) { if (x.id !== 'fuera' || edita) x.hidden = edita; });
    todos('[data-vista]').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.vista === e.vista)); });
    todos('[data-f]').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.f === e.f)); });
    todos('.c[data-k]').forEach(function (b) { b.classList.toggle('off', e.f !== 'todos' && b.dataset.k !== e.f); });
    todos('tr[data-k]').forEach(function (t) { t.hidden = e.f !== 'todos' && t.dataset.k !== e.f; });
  }

  function mensaje(texto, mal) {
    var m = $('mensaje');
    m.textContent = texto; m.hidden = !texto; m.classList.toggle('mal', !!mal);
  }

  function cerrarEditor(texto) {
    e.borrador = null;
    aplicar();
    mensaje(texto || '');
    if ($('editar')) $('editar').focus();
  }

  async function guardar() {
    var boton = $('guardar'), url = '/sala/' + encodeURIComponent(sala().dataset.sala);
    boton.disabled = true;
    try {
      var r = await fetch(url + '/distribucion', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(e.borrador) });
      if (r.redirected) { location.href = '/entrar'; return; }   // se vencio la sesion
      if (!r.ok) {
        var j = await r.json().catch(function () { return {}; });
        throw new Error(j.error || 'el servidor respondió ' + r.status + '.');
      }
      sala().dataset.distribucion = JSON.stringify(e.borrador);
      e.borrador = null;
      e.vista = 'mapa';
      await htmx.ajax('GET', '/fragmento' + url, { target: '#sala', swap: 'outerHTML' });
      cerrarEditor('Distribución guardada.');
    } catch (x) {
      if (!e.borrador) { location.reload(); return; }
      boton.disabled = false;
      $('cabe').classList.add('mal');
      $('cabe').textContent = 'No se pudo guardar: ' + x.message;
    }
  }

  document.addEventListener('click', function (ev) {
    if (!sala() || !sala().contains(ev.target)) return;
    var b = ev.target.closest('button'), fila = ev.target.closest('tr[data-clave]');
    if (!b && !fila) return;
    if (!b || (b.dataset.clave && !b.dataset.p)) { e.clave = (b || fila).dataset.clave; return elegir(); }
    if (b.dataset.vista) { e.vista = b.dataset.vista; return aplicar(); }
    if (b.dataset.f) { e.f = b.dataset.f; return aplicar(); }
    if ('hoja' in b.dataset) { e.hoja = !e.hoja; return elegir(); }
    if (b.id === 'editar') { e.borrador = guardada(); mensaje(''); aplicar(); return $('editor-titulo').focus(); }
    if (b.id === 'cancelar') return cerrarEditor();
    if (b.id === 'guardar') return guardar();
    if (b.dataset.campo) { e.borrador[b.dataset.campo] += Number(b.dataset.suma); return mapaEditable(); }
    if (b.dataset.p) {
      var v = e.borrador.vacios, i = v.indexOf(b.dataset.p);
      if (i >= 0) v.splice(i, 1); else v.push(b.dataset.p);
      mapaEditable();
    }
  });
  document.addEventListener('change', function (ev) {
    if (ev.target.id === 'cambiar-sala') location.href = '/sala/' + encodeURIComponent(ev.target.value);
    if (ev.target.id === 'orden') { e.borrador.orden = ev.target.value; mapaEditable(); }
  });
  // Mientras se edita no se actualiza sola: se perderia lo que se esta cambiando
  document.addEventListener('htmx:beforeRequest', function (ev) { if (e.borrador && ev.target.id === 'sala') ev.preventDefault(); });
  document.addEventListener('htmx:beforeSwap', function (ev) {
    if (ev.detail.target.id !== 'sala') return;
    if (e.borrador) ev.detail.shouldSwap = false;
    e.bajado = $('detalle').scrollTop;
  });
  function llego() {
    if (!sala()) return;
    juntarCeldas();
    aplicar();
    $('detalle').scrollTop = e.bajado;
  }
  document.addEventListener('htmx:afterSwap', llego);
  document.addEventListener('htmx:afterSettle', llego);   // htmx repone las clases del servidor al terminar
  document.addEventListener('toggle', function (ev) { if (ev.target.closest && ev.target.closest('.ficha:not([hidden])')) e.mensajes = ev.target.open; }, true);
  juntarCeldas();
  aplicar();
})();
