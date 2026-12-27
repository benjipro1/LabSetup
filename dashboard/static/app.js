// Modo claro u oscuro y menu del celular. Va en <head> sin defer: asi la pagina no parpadea al cargar.
(function () {
  var raiz = document.documentElement, CLAVE = 'labsetup-tema';
  function guardado() { try { return localStorage.getItem(CLAVE); } catch (e) { return null; } }
  var sistema = matchMedia('(prefers-color-scheme: dark)');
  function poner() { raiz.dataset.tema = guardado() || (sistema.matches ? 'oscuro' : 'claro'); }
  poner();
  sistema.addEventListener('change', poner);
  // Filtros que se envian al cambiar
  document.addEventListener('change', function (e) { if (e.target.matches('[data-enviar]')) e.target.form.submit(); });

  // Pregunta antes de algo delicado. q: pregunta, detalle, nota, boton y clase; alAceptar() corre al aceptar
  window.confirmar = function (q, alAceptar) {
    var d = document.createElement('dialog');
    var crear = function (tag, clase, texto) { var x = document.createElement(tag); if (clase) x.className = clase; x.textContent = texto || ''; return x; };
    d.className = 'confirmar';
    d.setAttribute('aria-label', q.pregunta);
    var botones = crear('div'), no = crear('button', 'btn', 'Cancelar'), si = crear('button', 'btn ' + (q.clase || 'rojo'), q.boton || 'Aceptar');
    no.type = si.type = 'button';
    botones.append(no, si);
    d.append(crear('h2', '', q.pregunta), crear('p', '', q.detalle));
    if (q.nota) d.append(crear('p', 'gris', q.nota));
    d.append(botones);
    no.onclick = function () { d.close(); };
    si.onclick = function () { d.close(); alAceptar(); };
    d.onclose = function () { d.remove(); };
    document.body.append(d);
    d.showModal();
  };
  // hx-confirm es la pregunta; data-detalle, data-nota, data-boton y data-clase, el resto
  document.addEventListener('htmx:confirm', function (e) {
    if (!e.detail.question) return;
    e.preventDefault();
    var x = e.detail.elt.dataset;
    window.confirmar({ pregunta: e.detail.question, detalle: x.detalle, nota: x.nota, boton: x.boton, clase: x.clase }, function () { e.detail.issueRequest(true); });
  });

  document.addEventListener('click', function (e) {
    if (e.target.closest('#tema')) {
      try { localStorage.setItem(CLAVE, raiz.dataset.tema === 'oscuro' ? 'claro' : 'oscuro'); } catch (x) { /* sin almacenamiento */ }
      poner();
    }
    var menu = e.target.closest('#menu');
    if (menu) menu.setAttribute('aria-expanded', String(document.getElementById('nav').classList.toggle('abierto')));
  });
})();
