// Panel > Archivos: elegir registros para descargarlos juntos o borrarlos.
(function () {
  'use strict';
  var $ = function (id) { return document.getElementById(id); };
  var cajas = function () { return Array.prototype.slice.call(document.querySelectorAll('#archivos [data-id]')); };
  function tamano(b) { return b >= 1048576 ? (b / 1048576).toFixed(1).replace('.', ',') + ' MB' : Math.ceil(b / 1024) + ' KB'; }
  function actualizar() {
    var barra = $('seleccion');
    if (!barra) return;
    var todas = cajas(), si = todas.filter(function (c) { return c.checked; }), n = si.length;
    var ids = si.map(function (c) { return c.dataset.id; }).join(',');
    var peso = tamano(si.reduce(function (s, c) { return s + Number(c.dataset.bytes); }, 0));
    var texto = n === 1 ? '1 registro' : n + ' registros';
    barra.hidden = !n;
    $('todos').checked = n > 0 && n === todas.length;
    $('todos').indeterminate = n > 0 && n < todas.length;
    $('cuantos').textContent = n ? (n === 1 ? '1 elegido, ' : n + ' elegidos, ') + peso : '';
    $('ids').value = ids;
    $('bajar').href = '/admin/archivos/zip?ids=' + ids;
    var b = $('borrar');
    b.setAttribute('hx-confirm', '¿Borrar ' + texto + '?');
    b.dataset.detalle = 'Se liberan ' + peso + '. No se pueden recuperar.';
    b.dataset.boton = 'Borrar ' + texto;
  }
  document.addEventListener('change', function (e) {
    if (e.target.id === 'todos') cajas().forEach(function (c) { c.checked = e.target.checked; });
    if (e.target.id === 'todos' || e.target.matches('#archivos [data-id]')) actualizar();
  });
  document.addEventListener('click', function (e) {
    if (e.target.id !== 'quitar') return;
    cajas().forEach(function (c) { c.checked = false; });
    actualizar();
    $('todos').focus();
  });
  document.addEventListener('htmx:afterSettle', actualizar);
  actualizar();
})();
