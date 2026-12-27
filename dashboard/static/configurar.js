// Configurar: el asistente de sala (5 pasos) y agregar programas. Lo que se revisa y calcula esta en el servidor.
(function () {
  'use strict';
  var S = window.Subidas, $ = function (id) { return document.getElementById(id); };
  var lista = function (x) { return Array.prototype.slice.call(x); };
  function pedir(url, datos) {
    return fetch(url, { method: 'POST', headers: { 'HX-Request': 'true', 'Content-Type': 'application/json' }, body: JSON.stringify(datos) }).then(function (r) {
      return r.json().catch(function () { return {}; }).then(function (j) {
        if (!r.ok) throw j.error || 'No se pudo guardar. Recarga la página e intenta de nuevo.';
        return j;
      });
    }, function () { throw 'No hay conexión con el dashboard. Intenta de nuevo.'; });
  }
  function decir(caja, texto) { caja.hidden = !texto; caja.textContent = texto || ''; }
  var sinRuta = function (n) { return n.split(/[\\/]/).pop(); };

  // ================================================================ asistente de sala
  var f = $('asistente');
  if (f) (function () {
    var original = f.dataset.original, pasos = lista(f.querySelectorAll('fieldset')), actual = 0, alcanzado = original ? 4 : 0;
    var archivos = new Map(); // caja del archivo -> {archivo, ruta}
    var nombres = lista(f.querySelectorAll('[data-ir] span')).map(function (x) { return x.textContent; });

    // --------------------------------------------------- leer lo escrito
    function valor(c) {
      if (c.type === 'checkbox') return c.checked;
      if (c.value === '__otro' && 'otro' in c.dataset) return c.parentElement.querySelector('.otro').value;
      return c.value;
    }
    function escrito() {
      var d = { original: original, instalador: '', programas: [] };
      lista(f.elements).forEach(function (c) { if (c.name && (c.type !== 'radio' || c.checked)) d[c.name] = valor(c); });
      var dom = $('c-dominio'), o = dom.selectedOptions[0];
      d.dominio = dom.value === 'no' || !dom.value ? 'no' : 'si';
      if (o && 'netbios' in o.dataset) { d.fqdn = dom.value; d.netbios = o.dataset.netbios; d.ou = o.dataset.ou; }
      lista(f.querySelectorAll('[data-programa]')).forEach(function (li) {
        if (li.querySelector('input[type=checkbox]').checked) d.programas.push({ id: li.dataset.programa, aplicaA: li.querySelector('select').value });
      });
      var df = f.querySelector('.archivo-sala[data-carpeta="deepfreeze"]');
      if (df) d.instalador = archivos.has(df) ? comoSeGuarda(df, archivos.get(df).archivo) : df.dataset.listo || '';
      return d;
    }

    // --------------------------------------------------- mostrar segun lo elegido
    function acomodar() {
      lista(f.querySelectorAll('[data-otro]')).forEach(function (s) { s.parentElement.querySelector('.otro').hidden = s.value !== '__otro'; });
      lista(f.querySelectorAll('[data-si]')).forEach(function (x) {
        var p = x.dataset.si.split('='), c = f.elements[p[0]];
        x.hidden = p[1] ? c.value !== p[1] : !c.checked;
      });
      $('otro-dominio').hidden = $('c-dominio').value !== '__otro';
      lista(f.querySelectorAll('[data-programa]')).forEach(function (li) {
        var si = li.querySelector('input[type=checkbox]').checked;
        lista(li.querySelectorAll('.mover, .pide')).forEach(function (x) { x.hidden = !si; });
      });
    }
    var turno = 0, espera, grupo = '';
    function previa() {
      clearTimeout(espera);
      espera = setTimeout(function () { revisar(-1).catch(function () { /* se avisa al seguir */ }); }, 200);
    }
    /** Pregunta al servidor: actualiza la vista previa y devuelve que corregir, si hay algo. */
    function revisar(paso) {
      var mio = ++turno, d = escrito();
      d.paso = paso;
      return pedir('/configurar/salas/revisar', d).then(function (r) {
        if (mio === turno) pintar(r);
        return r;
      });
    }
    function pintar(r) {
      var v = $('vista');
      v.textContent = '';
      v.hidden = actual > 1;
      $('room').textContent = r.room || '';
      grupo = r.grupo || '';
      lista(f.querySelectorAll('[data-grupo]')).forEach(function (x) { x.textContent = grupo; });
      lista(f.querySelectorAll('[data-padre]')).forEach(function (x) { x.textContent = f.elements.grupo_padre.value || 'el área de la sala'; });
      $('solicitud').textContent = r.solicitud || '';
      if (!r.nombres.length) { v.append('Elige la ubicación para ver cómo se llamarán los equipos.'); return; }
      var t = document.createElement('p');
      t.append('Sala ' + r.id + '. Sus equipos se llamarán:');
      v.append(t);
      var ul = document.createElement('ul');
      r.nombres.forEach(function (n, i) {
        var li = document.createElement('li'), b = document.createElement('b');
        b.className = 'mono';
        b.textContent = n[0];
        li.append(b);
        if (n[1]) li.append(' ' + n[1]);
        ul.append(li);
        if (i === 1 && r.nombres.some(function (x) { return x[1] === 'el último'; })) { var p = document.createElement('li'); p.textContent = '…'; ul.append(p); }
      });
      v.append(ul);
      if (r.largo > r.max) { var m = document.createElement('p'); m.className = 't-error'; m.textContent = 'Son ' + r.largo + ' letras y Windows acepta ' + r.max + '. Usa algún código más corto.'; v.append(m); }
    }

    // --------------------------------------------------- pasos
    function ir(n, enfocar) {
      actual = n;
      alcanzado = Math.max(alcanzado, n);
      pasos.forEach(function (p, i) { p.hidden = i !== n; });
      lista(f.querySelectorAll('[data-ir]')).forEach(function (b, i) {
        b.disabled = i > alcanzado;
        if (i === n) b.setAttribute('aria-current', 'step'); else b.removeAttribute('aria-current');
        b.classList.toggle('hecho', i < n);
      });
      $('donde-va').textContent = 'Paso ' + (n + 1) + ' de 5: ' + nombres[n];
      $('atras').hidden = n === 0;
      $('siguiente').textContent = n === 4 ? 'Guardar sala' : 'Siguiente';
      $('vista').hidden = n > 1;
      decir($('problema'), '');
      esperar();
      if (enfocar) { f.scrollIntoView({ block: 'start' }); var l = pasos[n].querySelector('legend'); l.tabIndex = -1; l.focus({ preventScroll: true }); }
    }
    var ocupado = false;
    /** Listas que siguen en "Elige…" en los pasos anteriores a `hasta`: [paso, nombres]. */
    function porElegir(hasta) {
      for (var i = 0; i < hasta; i++) {
        var v = lista(pasos[i].querySelectorAll('select')).filter(function (s) { return s.selectedOptions[0] && s.selectedOptions[0].disabled && !s.closest('[hidden]:not(fieldset)'); });
        if (v.length) return [i, v.map(function (s) { return s.parentElement.querySelector('label').textContent.replace(/[¿?]/g, ''); })];
      }
    }
    /** Avanza a un paso revisando todo lo anterior. */
    function avanzar(hasta) {
      if (ocupado) return;
      var falta = porElegir(hasta);
      if (falta) { if (falta[0] !== actual) ir(falta[0], true); decir($('problema'), 'Falta elegir: ' + falta[1].join(', ') + '.'); return; }
      ocupado = true;
      revisar(hasta === 4 ? 4 : hasta - 1).then(function (r) {
        if (r.error) { ir(r.paso, true); decir($('problema'), r.error); return; }
        ubicar(r.id);
        if (hasta === 4) $('resumen').innerHTML = r.resumen; // lo arma el servidor, ya escapado
        ir(hasta, true);
      }).catch(function (m) { decir($('problema'), String(m)); }).then(function () { ocupado = false; });
    }
    function guardar() {
      if (ocupado) return;
      ocupado = true;
      $('siguiente').disabled = true;
      pedir('/configurar/salas/guardar', escrito()).then(function (r) {
        if (r.error) { ir(r.paso, true); decir($('problema'), r.error); return; }
        cambiado = false;
        location.href = '/configurar/salas?lista=' + encodeURIComponent(r.id);
      }).catch(function (m) { decir($('problema'), String(m)); }).then(function () { ocupado = false; esperar(); });
    }
    f.addEventListener('submit', function (e) { e.preventDefault(); if (actual === 4) guardar(); else avanzar(actual + 1); });

    // --------------------------------------------------- archivos de la sala
    /** El instalador de Deep Freeze baja con el mismo nombre para todas las salas: se guarda con el numero de la suya. */
    function comoSeGuarda(caja, x) {
      if (caja.dataset.nombre) return caja.dataset.nombre;
      return 'DeepFreeze_Sala-' + sala + (/\.msi$/i.test(x.name) ? '.msi' : '.exe');
    }
    /** Sube cada archivo elegido a la carpeta de la sala. Si cambio el numero de sala, va a la nueva. */
    function ubicar(id) {
      sala = id;
      archivos.forEach(function (a, caja) {
        var ruta = 'salas/Sala' + id + '/archivos/' + caja.dataset.carpeta + '/' + comoSeGuarda(caja, a.archivo);
        if (a.ruta === ruta) return;
        if (a.ruta) S.cancelar(a.ruta, true);
        a.ruta = ruta;
        S.agregar(a.archivo, ruta);
      });
    }
    var sala = original;
    function esperar() {
      var subiendo = false;
      archivos.forEach(function (a, caja) {
        var s = S.todas().filter(function (x) { return x.ruta === a.ruta; })[0];
        S.pintar(caja.querySelector('.sube'), s && s.estado !== 'lista' ? s : null);
        if (s && S.activa(s)) subiendo = true;
      });
      $('siguiente').disabled = actual === 4 && subiendo;
      if (actual === 4 && subiendo) $('siguiente').textContent = 'Subiendo archivos…';
      else if (actual === 4) $('siguiente').textContent = 'Guardar sala';
      return subiendo;
    }
    document.addEventListener('subida', function (e) {
      if (!esperar() && actual === 4 && e.detail.estado === 'lista') revisar(4).then(function (r) { $('resumen').innerHTML = r.resumen; });
    });
    lista(f.querySelectorAll('.archivo-sala')).forEach(function (caja) {
      var cual = caja.querySelector('.cual');
      if (!cual.querySelector('.gris')) caja.dataset.listo = cual.textContent.trim();
      caja.querySelector('input').addEventListener('change', function (e) {
        var x = e.target.files[0];
        e.target.value = '';
        if (!x) return;
        if (caja.dataset.carpeta !== 'deepfreeze') return elegir(x);
        window.confirmar({
          pregunta: '¿Es el instalador de la sala ' + sala + '?',
          detalle: 'Tiene que estar hecho con el grupo ' + grupo + '. Si es el de otra sala, los PCs quedan en el grupo equivocado de Deep Freeze.',
          nota: 'El archivo no dice de qué sala es: si tienes dudas, pregúntale a quien te lo envió.', boton: 'Sí, es de esta sala', clase: 'pri'
        }, function () { elegir(x); });
      });
      function elegir(x) {
        var antes = archivos.get(caja);
        if (antes && antes.ruta) S.cancelar(antes.ruta, true);
        archivos.set(caja, { archivo: x, ruta: '' });
        cual.textContent = x.name + ' (' + S.tamano(x.size) + ')';
        caja.querySelector('.elige').firstChild.textContent = 'Cambiar';
        ubicar(sala);
        esperar();
        cambiado = true;
      }
      caja.querySelector('.sube button').addEventListener('click', function () {
        var a = archivos.get(caja);
        archivos.delete(caja);
        if (a) S.cancelar(a.ruta, true);
        S.pintar(caja.querySelector('.sube'), null);
        cual.textContent = caja.dataset.listo || 'Sin elegir';
        esperar();
      });
    });

    function copiar() {
      var pre = $('solicitud'), dicho = function (t) { $('copiado').textContent = t; };
      var marcar = function () { getSelection().selectAllChildren(pre); dicho('Quedó marcado: cópialo con Ctrl+C.'); };
      if (!navigator.clipboard) return marcar(); // sin https el navegador no deja copiar solo
      navigator.clipboard.writeText(pre.textContent).then(function () { dicho('Copiado.'); setTimeout(function () { dicho(''); }, 4000); }, marcar);
    }

    // --------------------------------------------------- eventos
    var cambiado = false;
    ['input', 'change'].forEach(function (t) { f.addEventListener(t, function (e) {
      cambiado = true;
      decir($('problema'), '');
      if (e.type === 'change' && e.target.value === '__otro') { var o = e.target.parentElement.querySelector('.otro'); if (o) setTimeout(function () { o.focus(); }); }
      acomodar();
      previa();
    }); });
    f.addEventListener('click', function (e) {
      var b = e.target.closest('button');
      if (!b) return;
      if (b.id === 'atras') ir(actual - 1, true);
      else if (b.id === 'copiar-solicitud') copiar();
      else if (b.dataset.ir) { var n = Number(b.dataset.ir); if (n < actual) ir(n, true); else if (n > actual) avanzar(n); }
      else if ('subirP' in b.dataset) { var li = b.closest('li'), a = li.previousElementSibling; if (a) { a.before(li); b.focus(); cambiado = true; } }
    });
    window.addEventListener('beforeunload', function (e) { if (cambiado) e.preventDefault(); });
    acomodar();
    ir(0);
    revisar(-1).catch(function () {});
  })();

  // ================================================================ programas
  var problema = function (m) { decir($('problema-programa'), m); };
  /** Sube varios archivos mostrando un solo avance. Devuelve una promesa. */
  function subirTodos(items) {
    var caja = $('subiendo-programa'), total = items.reduce(function (s, x) { return s + x.archivo.size; }, 0), rutas = items.map(function (x) { return x.ruta; });
    var ver = function () {
      var mias = S.todas().filter(function (s) { return rutas.indexOf(s.ruta) >= 0; });
      var va = mias.filter(function (s) { return s.estado !== 'lista' && s.estado !== 'espera'; })[0];
      if (!va) return;
      if (items.length === 1) return S.pintar(caja, va);
      var enviados = mias.reduce(function (s, x) { return s + x.enviados; }, 0), listos = mias.filter(function (s) { return s.estado === 'lista'; }).length;
      S.pintar(caja, va);
      var b = caja.querySelector('progress');
      b.max = total || 1;
      b.value = enviados;
      caja.querySelector('span').textContent = va.estado === 'mal' || va.estado === 'cortada' ? va.mensaje : Math.floor(enviados * 100 / (total || 1)) + ' % de ' + S.tamano(total) + ', ' + listos + ' de ' + items.length + ' archivos';
    };
    document.addEventListener('subida', ver);
    var dejar = function () { rutas.forEach(function (r) { S.cancelar(r); }); };
    caja.querySelector('button').onclick = dejar;
    return Promise.all(items.map(function (x) { return S.agregar(x.archivo, x.ruta); })).then(function () {
      caja.querySelector('span').textContent = 'Revisando cómo se instala…';
    }, function (m) { dejar(); throw m; }).finally(function () { document.removeEventListener('subida', ver); });
  }
  function agregar(nombre, archivos, instalador) {
    problema('');
    $('elegir-programa').hidden = true;
    return pedir('/configurar/programas/preparar', { nombre: nombre }).then(function (r) {
      return subirTodos(archivos.map(function (x) { return { archivo: x.archivo, ruta: 'programas/' + r.id + '/' + x.dentro }; })).then(function () {
        return pedir('/configurar/programas/crear', { id: r.id, nombre: nombre, instalador: instalador, archivos: archivos.map(function (x) { return x.dentro; }) });
      });
    }).then(function (r) { location.href = '/configurar/programa/' + r.id + '?nuevo=1'; }).catch(function (m) {
      $('subiendo-programa').hidden = true;
      $('elegir-programa').hidden = false;
      problema(String(m));
    });
  }
  document.addEventListener('change', function (e) {
    var t = e.target, x = t.files && t.files[0];
    if (!x) return;
    if (t.id === 'un-instalador') {
      agregar(x.name, [{ archivo: x, dentro: x.name }], x.name);
    } else if (t.id === 'una-carpeta') {
      carpeta(lista(t.files));
    } else if (t.id === 'otro-instalador') {
      var id = $('programa').dataset.id;
      problema('');
      subirTodos([{ archivo: x, ruta: 'programas/' + id + '/' + x.name }]).then(function () { return pedir('/configurar/programa/' + id + '/instalador', { instalador: x.name }); })
        .then(function () { location.href = '/configurar/programa/' + id + '?nuevo=1'; })
        .catch(function (m) { $('subiendo-programa').hidden = true; problema(String(m)); });
    } else return;
    t.value = '';
  });
  var BASURA = ['thumbs.db', 'desktop.ini', '.ds_store'], elegida;
  /** Una carpeta completa: hay que saber cual de sus archivos es el instalador. */
  function carpeta(archivos) {
    var nombre = archivos[0].webkitRelativePath.split('/')[0];
    archivos = archivos.map(function (a) { return { archivo: a, dentro: a.webkitRelativePath.split('/').slice(1).join('/') }; }).filter(function (a) { return BASURA.indexOf(sinRuta(a.dentro).toLowerCase()) < 0; });
    var hondo = function (a) { return a.dentro.split('/').length; };
    var puntos = function (a) { var n = sinRuta(a.dentro).toLowerCase(); return hondo(a) * 10 - (/^(setup|install|instalar)/.test(n) ? 5 : 0) - (/\.msi$/.test(n) ? 2 : 0); };
    var inst = archivos.filter(function (a) { return /\.(exe|msi)$/i.test(a.dentro); }).sort(function (a, b) { return puntos(a) - puntos(b); });
    var total = archivos.reduce(function (s, a) { return s + a.archivo.size; }, 0);
    elegida = { nombre: nombre, archivos: archivos };
    $('que-carpeta').textContent = nombre + ': ' + (archivos.length === 1 ? '1 archivo' : archivos.length + ' archivos') + ', ' + S.tamano(total) + '.';
    var s = $('cual');
    s.textContent = '';
    inst.slice(0, 50).forEach(function (a) { s.add(new Option(a.dentro, a.dentro)); });
    s.add(new Option('Ninguno: se copia la carpeta tal cual a los PCs', ''));
    problema('');
    $('elegir-programa').hidden = true;
    $('cual-instalador').hidden = false;
    s.focus();
  }
  if ($('cual-instalador')) {
    $('cual-instalador').addEventListener('submit', function (e) {
      e.preventDefault();
      this.hidden = true;
      var i = $('cual').value;
      agregar(elegida.nombre, i ? elegida.archivos : elegida.archivos.map(function (a) { return { archivo: a.archivo, dentro: 'archivos/' + a.dentro }; }), i);
    });
    $('otra-carpeta').onclick = function () { $('cual-instalador').hidden = true; $('elegir-programa').hidden = false; };
    if (!('webkitdirectory' in $('una-carpeta'))) $('con-carpeta').hidden = true;
  }
})();
