// Panel > Kit base: subir los archivos, buscarlos en una carpeta, reemplazar claves y leer la hoja de licencia.
(function () {
  'use strict';
  var S = window.Subidas;
  var piezas = function () { return Array.prototype.slice.call(document.querySelectorAll('#kit-archivos [data-pieza]')); };

  // ---------------------------------------------------------------- avance de cada archivo
  function pintar() {
    piezas().forEach(function (li) {
      var s = S.todas().filter(function (x) { return x.ruta === li.dataset.pieza && x.estado !== 'lista'; })[0], caja = li.querySelector('.sube');
      caja.hidden = !s;
      li.classList.toggle('subiendo', !!s && S.activa(s));
      if (!s) return;
      caja.classList.toggle('t-error', s.estado === 'mal');
      caja.querySelector('span').textContent = S.texto(s);
      var b = caja.querySelector('progress');
      b.hidden = s.estado === 'mal';
      b.max = s.total || 1;
      b.value = s.enviados;
      caja.querySelector('button').textContent = s.estado === 'mal' ? 'Cerrar' : 'Cancelar';
    });
  }
  /** Pone al dia lo que dice el servidor sin tocar los formularios que se esten llenando. */
  function refrescar() {
    return fetch('/admin/kit').then(function (r) { return r.text(); }).then(function (t) {
      var nueva = new DOMParser().parseFromString(t, 'text/html');
      ['kit-estado', 'kit-archivos'].forEach(function (id) {
        var a = document.getElementById(id), b = nueva.getElementById(id);
        if (!a || !b) return;
        a.replaceWith(b);
        window.htmx.process(b);
      });
      pintar();
    }).catch(function () { /* se pone al dia al recargar */ });
  }
  document.addEventListener('subida', function (e) {
    pintar();
    if (e.detail.estado === 'lista' || e.detail.estado === 'mal') refrescar();
  });
  document.addEventListener('htmx:afterSettle', pintar);

  // ---------------------------------------------------------------- elegir archivos
  function subir(archivo, li) {
    if (li.dataset.pieza.slice(-4) === '.ini' && archivo.size > 1048576) return avisar('Ese archivo es demasiado grande para ser una plantilla .ini.');
    S.agregar(archivo, li.dataset.pieza);
  }
  function avisar(texto) {
    var a = document.getElementById('kit-aviso');
    a.hidden = !texto;
    a.textContent = texto || '';
  }
  /** En una carpeta puede haber varios con el mismo nombre: gana el nombre preferido, luego el que esta en su carpeta y luego el menos profundo. */
  function buscar(archivos, li) {
    var nombres = li.dataset.nombres.split(','), carpeta = li.dataset.pieza.split('/')[1].slice(0, 5), mejor = null, nota = Infinity;
    archivos.forEach(function (f) {
      var ruta = f.webkitRelativePath.toLowerCase().split('/'), n = nombres.indexOf(ruta[ruta.length - 1]);
      if (n < 0) return;
      var x = n * 1000 + (ruta.slice(0, -1).some(function (d) { return d.indexOf(carpeta) >= 0; }) ? 0 : 100) + ruta.length;
      if (x < nota) { nota = x; mejor = f; }
    });
    return mejor;
  }
  document.addEventListener('change', function (e) {
    var t = e.target;
    if (t.matches('#kit-archivos [data-elegir]')) {
      avisar('');
      if (t.files[0]) subir(t.files[0], t.closest('[data-pieza]'));
      t.value = '';
    } else if (t.id === 'kit-carpeta') {
      var archivos = Array.prototype.slice.call(t.files), hay = [];
      piezas().forEach(function (li) { var f = buscar(archivos, li); if (f) hay.push({ f: f, li: li }); });
      t.value = '';
      if (!hay.length) return avisar('En esa carpeta no hay ninguno de estos archivos.');
      avisar('');
      window.confirmar({
        pregunta: hay.length === 1 ? '¿Subir este archivo?' : '¿Subir estos ' + hay.length + ' archivos?',
        detalle: hay.map(function (x) { return x.f.webkitRelativePath + ' (' + S.tamano(x.f.size) + ')'; }).join('\n'),
        nota: 'Reemplazan a los que ya estén guardados. Lo demás de la carpeta no se sube.', boton: 'Subir', clase: 'pri'
      }, function () { hay.forEach(function (x) { subir(x.f, x.li); }); });
    } else if (t.id === 'hoja-licencia' && t.files[0]) {
      t.files[0].text().then(leerLicencia);
      t.value = '';
    }
  });

  // ---------------------------------------------------------------- hoja de licencia: se lee aqui, no se sube
  function leerLicencia(texto) {
    var i = texto.toLowerCase().indexOf('license sheet'), f = document.getElementById('form-licencia'), nota = document.getElementById('nota-licencia');
    var campo = function (n) { var m = new RegExp(n + '\\s*:\\s*(\\S+)', 'i').exec(texto.slice(Math.max(0, i))); return m ? m[1] : ''; };
    var v = { licenciatario: campo('Licensee'), serie: campo('Serial Number'), max: campo('Maximum Clients'), codigo: campo('Authori[sz]ation(?: Code)?') };
    if (i < 0 || !v.serie) { nota.textContent = 'Ese archivo no parece la hoja de licencia de NetSupport («License Sheet»).'; return; }
    Object.keys(v).forEach(function (k) { f.elements[k].value = v[k]; });
    nota.textContent = 'Datos leídos. Revísalos y guarda.';
  }

  // ---------------------------------------------------------------- botones
  document.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b) return;
    if (b.matches('[data-ver]')) {
      var c = b.parentElement.querySelector('input'), ver = c.type === 'password';
      c.type = ver ? 'text' : 'password';
      b.textContent = ver ? 'Ocultar' : 'Ver';
    } else if (b.matches('[data-reemplazar]')) {
      // Abre el formulario de la seccion con el nombre puesto: solo falta la clave
      var det = b.closest('section').querySelector('details'), f = det.querySelector('form');
      det.open = true;
      if (b.dataset.grupo) f.elements.grupo.value = b.dataset.grupo;
      f.elements.nombre.value = b.dataset.reemplazar;
      f.elements.clave.focus();
    } else if (b.matches('.sube button')) {
      S.cancelar(b.closest('[data-pieza]').dataset.pieza, true).then(refrescar);
    } else if (b.matches('[data-descartar]')) {
      fetch('/subidas/' + b.dataset.descartar, { method: 'DELETE', headers: { 'HX-Request': 'true' } }).then(refrescar, refrescar);
    }
  });
  pintar();
})();
