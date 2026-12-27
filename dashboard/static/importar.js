// Panel > Importar: lee una carpeta LabSetup o LabSetup-datos en el navegador, deja elegir que traer y lo sube.
(function () {
  'use strict';
  var S = window.Subidas, $ = function (id) { return document.getElementById(id); }, caja = $('importar');
  if (!caja) return;
  var PIEZAS = caja.dataset.piezas.split(','), cosas = [];
  function decir(texto) { $('problema-i').hidden = !texto; $('problema-i').textContent = texto || ''; }
  var json = function (f) { return f.text().then(function (t) { return JSON.parse(t.replace(/^\uFEFF/, '')); }); };

  /** Ruta de cada archivo desde la carpeta que tiene config, programas y salas. */
  function ordenar(archivos) {
    var v = archivos.map(function (f) { return { f: f, r: f.webkitRelativePath }; }), raiz = null;
    v.forEach(function (x) {
      var m = /^((?:[^/]+\/)*?)(config\/(?:secretos|nomenclatura)\.json|programas\/[^/]+\/.+|salas\/Sala[^/]+\/sala\.json)$/i.exec(x.r);
      if (m && (raiz === null || m[1].length < raiz.length)) raiz = m[1];
    });
    if (raiz === null) return null;
    return v.filter(function (x) { return x.r.indexOf(raiz) === 0; }).map(function (x) { return { f: x.f, r: x.r.slice(raiz.length) }; });
  }

  async function revisar(archivos) {
    var v = ordenar(archivos);
    if (!v) throw new Error('Esa carpeta no es de LabSetup: no tiene salas, programas ni claves.');
    var hay = await fetch('/admin/importar/que-hay').then(function (r) { return r.json(); });
    var uno = function (r) { return v.filter(function (x) { return x.r.toLowerCase() === r.toLowerCase(); })[0]; };
    var enCarpeta = function (c) { return v.filter(function (x) { return x.r.indexOf(c) === 0; }); };
    var peso = function (l) { return S.tamano(l.reduce(function (s, x) { return s + x.f.size; }, 0)); };
    var leer = async function (x, que) { try { return await json(x.f); } catch (e) { throw new Error('No se puede leer ' + que + ': el archivo está dañado.'); } };
    // Un pendrive escrito directo trae los .ini en un .zip hasta que el motor lo abre: sin ellos faltarian archivos
    var zip = uno('config/aparte.zip'), puestos = uno('config/aparte.txt');
    if (zip) {
      var h = new window.Sha256PorPartes();
      h.sumar(new Uint8Array(await zip.f.arrayBuffer()));
      if (!puestos || (await puestos.f.text()).split(/\r?\n/)[0].toLowerCase() !== h.terminar()) throw new Error('A ese pendrive le falta un paso: abre COMPROBAR.bat en él y elige la carpeta de nuevo.');
    }
    cosas = [];
    var sec = uno('config/secretos.json'), nom = uno('config/nomenclatura.json');
    if (sec) {
      var s = await leer(sec, 'config/secretos.json'), c = function (o) { return Object.keys(o || {}).length; };
      var n = c(s.redes) + c(s.cuentas) + Object.keys(s.office || {}).reduce(function (t, k) { return t + (s.office[k] || []).length; }, 0);
      cosas.push({ tipo: 'secretos', texto: 'Claves', nota: n + ' de redes, usuarios y Office, y la licencia de NetSupport si está', ya: hay.claves > 0, datos: s, subir: [] });
    }
    if (nom) cosas.push({ tipo: 'nomenclatura', texto: 'Códigos para los nombres de los equipos', nota: '', ya: false, datos: await leer(nom, 'config/nomenclatura.json'), subir: [] });
    var kit = PIEZAS.map(function (p) { var x = uno(p); return x && { f: x.f, r: p }; }).filter(Boolean);
    if (kit.length) cosas.push({ tipo: 'kit', texto: 'Archivos de NetSupport y Autologon', nota: kit.length + ' archivos, ' + peso(kit), ya: kit.some(function (x) { return hay.kit.indexOf(x.r) >= 0; }), subir: kit });
    for (var i = 0; i < v.length; i++) {
      var m = /^(programas|salas)\/([^/]+)\/(programa|sala)\.json$/i.exec(v[i].r);
      if (!m || (m[1] === 'programas') !== (m[3] === 'programa')) continue;
      var datos = await leer(v[i], v[i].r), carpeta = m[1] + '/' + m[2] + '/', prog = m[1] === 'programas';
      // La carpeta puede no llamarse igual que el id: en el pendrive manda el id
      var va = prog ? 'programas/' + datos.id + '/' : 'salas/Sala' + datos.id + '/';
      var suyos = enCarpeta(prog ? carpeta : carpeta + 'archivos/').filter(function (x) { return x !== v[i]; }).map(function (x) { return { f: x.f, r: va + x.r.slice(carpeta.length) }; });
      cosas.push({ tipo: m[1], texto: datos.nombre || datos.id, nota: suyos.length ? peso(suyos) : '', ya: hay[m[1]].indexOf(datos.id) >= 0, datos: datos, subir: suyos });
    }
    if (!cosas.length) throw new Error('Esa carpeta no tiene nada que importar.');
    var orden = ['secretos', 'nomenclatura', 'kit', 'programas', 'salas'];
    cosas.sort(function (a, b) { return orden.indexOf(a.tipo) - orden.indexOf(b.tipo) || a.texto.localeCompare(b.texto, 'es', { numeric: true }); });
  }
  function mostrar() {
    var ul = $('cosas-i');
    ul.textContent = '';
    cosas.forEach(function (c, i) {
      var li = document.createElement('li'), l = document.createElement('label'), k = document.createElement('input'), b = document.createElement('b'), n = document.createElement('span');
      l.className = 'si';
      k.type = 'checkbox';
      k.dataset.n = i;
      k.checked = !c.ya;
      b.textContent = (c.tipo === 'programas' ? 'Programa ' : '') + c.texto;
      n.className = c.ya ? 't-error' : 'gris';
      n.textContent = [c.nota, c.ya ? (c.tipo === 'secretos' ? 'reemplaza las que se llamen igual' : 'ya existe: se reemplaza') : ''].filter(Boolean).join(', ');
      l.append(k, b, n);
      li.append(l);
      ul.append(li);
    });
    $('lista-i').hidden = false;
  }
  $('carpeta-i').addEventListener('change', function (e) {
    var v = Array.prototype.slice.call(e.target.files);
    e.target.value = '';
    if (!v.length) return;
    decir('');
    $('listo-i').hidden = $('lista-i').hidden = true;
    $('cual-i').textContent = v[0].webkitRelativePath.split('/')[0];
    revisar(v).then(mostrar).catch(function (x) { decir(x.message); });
  });

  $('lista-i').addEventListener('submit', async function (e) {
    e.preventDefault();
    var si = cosas.filter(function (c, i) { return $('cosas-i').querySelector('[data-n="' + i + '"]').checked; });
    if (!si.length) return decir('Elige qué traer.');
    decir('');
    $('lista-i').hidden = true;
    var a = $('avance-i'), subir = [].concat.apply([], si.map(function (c) { return c.subir; })), total = subir.reduce(function (s, x) { return s + x.f.size; }, 0), listos = 0, actual = '', cancelado = false;
    var pintar = function (s) {
      var p = a.querySelector('progress');
      p.max = total || 1;
      p.value = listos + (s ? s.enviados : 0);
      a.querySelector('span').textContent = s && (s.estado === 'cortada' || s.estado === 'mal') ? s.mensaje : Math.floor(p.value * 100 / p.max) + ' % de ' + S.tamano(total) + (s ? '. ' + s.ruta.split('/').pop() : '');
    };
    var alSubir = function (x) { if (x.detail.ruta === actual) pintar(x.detail); };
    document.addEventListener('subida', alSubir);
    a.querySelector('button').onclick = function () { cancelado = true; S.cancelar(actual); };
    a.hidden = false;
    try {
      for (var i = 0; i < subir.length; i++) {
        actual = subir[i].r;
        pintar();
        try { await S.agregar(subir[i].f, actual); } catch (m) { throw new Error(cancelado ? 'Cancelado. Lo que ya subió no se repite si lo intentas de nuevo.' : subir[i].r.split('/').pop() + ': ' + m); }
        listos += subir[i].f.size;
      }
      a.querySelector('span').textContent = 'Guardando…';
      var de = function (t) { return si.filter(function (c) { return c.tipo === t; }); };
      var con = function (t) { return de(t).map(function (c) { return { datos: c.datos, archivos: c.subir.map(function (x) { return x.r; }) }; }); };
      var r = await fetch('/admin/importar', {
        method: 'POST', headers: { 'HX-Request': 'true', 'Content-Type': 'application/json' },
        body: JSON.stringify({ secretos: (de('secretos')[0] || {}).datos, nomenclatura: (de('nomenclatura')[0] || {}).datos, programas: con('programas'), salas: con('salas') })
      });
      var j = await r.json();
      if (!r.ok) throw new Error(j.error || 'No se pudo importar.');
      if (de('kit').length) j.bien.unshift('archivos de NetSupport y Autologon');
      resultado(j);
    } catch (x) { decir(x.message); $('lista-i').hidden = false; }
    document.removeEventListener('subida', alSubir);
    a.hidden = true;
  });
  function resultado(j) {
    var c = $('listo-i'), t = document.createElement('div'), p = document.createElement('p'), l = document.createElement('a');
    c.textContent = '';
    t.className = 'av';
    t.textContent = j.bien.length ? 'Se trajo: ' + j.bien.join(', ') + '.' : 'No se trajo nada.';
    c.append(t);
    if (j.mal.length) {
      var ul = document.createElement('ul');
      ul.className = 'faltas';
      j.mal.forEach(function (m) { var li = document.createElement('li'); li.className = 't-error'; li.textContent = m; ul.append(li); });
      c.append(ul);
    }
    l.href = '/configurar/salas';
    l.className = 'enlace';
    l.textContent = 'Ver las salas';
    p.append(l);
    c.append(p);
    c.hidden = false;
  }
})();
