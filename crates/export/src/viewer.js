'use strict';
(function () {
  var stage = document.getElementById('stage');
  var svg = stage.querySelector('svg');
  var box = svg.viewBox.baseVal;
  var home = { x: box.x, y: box.y, w: box.width, h: box.height };
  var view = { x: home.x, y: home.y, w: home.w, h: home.h };
  var waiting = false;
  svg.removeAttribute('width');
  svg.removeAttribute('height');
  function draw() {
    if (waiting) return;
    waiting = true;
    requestAnimationFrame(function () {
      waiting = false;
      svg.setAttribute('viewBox', view.x + ' ' + view.y + ' ' + view.w + ' ' + view.h);
    });
  }
  // Pixels per unit; the drawing is centred in whatever room is left.
  function scale() { return Math.min(stage.clientWidth / view.w, stage.clientHeight / view.h); }
  function zoom(by, px, py) {
    var next = Math.min(home.w * 4, Math.max(home.w / 60, view.w / by));
    by = view.w / next;
    var s = scale();
    var x = view.x + view.w / 2 + (px - stage.clientWidth / 2) / s;
    var y = view.y + view.h / 2 + (py - stage.clientHeight / 2) / s;
    view.x = x - (x - view.x) / by;
    view.y = y - (y - view.y) / by;
    view.w = next;
    view.h = view.h / by;
    draw();
  }
  function middle(by) { zoom(by, stage.clientWidth / 2, stage.clientHeight / 2); }
  function fit() { view = { x: home.x, y: home.y, w: home.w, h: home.h }; draw(); }

  var items = Array.prototype.slice.call(svg.querySelectorAll('[data-id]'));
  var pages = Array.prototype.slice.call(document.querySelectorAll('article[data-for]'));
  var hint = document.getElementById('hint');
  function mark(test) {
    items.forEach(function (n) { n.classList.toggle('hit', test(n)); });
  }
  function clear() {
    svg.classList.remove('dim');
    mark(function () { return false; });
  }
  function show(id, go) {
    var found = null;
    pages.forEach(function (p) {
      p.hidden = p.getAttribute('data-for') !== id;
      if (!p.hidden) found = p;
    });
    hint.hidden = !!found;
    clear();
    mark(function (n) { return id !== null && n.getAttribute('data-id') === id; });
    var node = items.filter(function (n) { return n.getAttribute('data-id') === id && n.querySelector('use'); })[0];
    if (go && node) {
      var b = node.getBBox();
      view.w = Math.min(home.w, Math.max(b.width * 8, home.w / 4));
      view.h = view.w * home.h / home.w;
      view.x = b.x + b.width / 2 - view.w / 2;
      view.y = b.y + b.height / 2 - view.h / 2;
      draw();
    }
  }

  stage.addEventListener('wheel', function (e) {
    e.preventDefault();
    var r = stage.getBoundingClientRect();
    zoom(Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.0015)), e.clientX - r.left, e.clientY - r.top);
  }, { passive: false });
  var held = {};
  var moved = 0;
  var from = null;
  stage.addEventListener('pointerdown', function (e) {
    if (e.target.closest('button')) return;
    held[e.pointerId] = { x: e.clientX, y: e.clientY };
    if (Object.keys(held).length === 1) { moved = 0; from = e.target.closest('[data-id]'); }
    stage.setPointerCapture(e.pointerId);
    stage.classList.add('drag');
  });
  stage.addEventListener('pointermove', function (e) {
    var was = held[e.pointerId];
    if (!was) return;
    var ids = Object.keys(held);
    var dx = e.clientX - was.x;
    var dy = e.clientY - was.y;
    moved += Math.abs(dx) + Math.abs(dy);
    if (ids.length === 1) {
      var s = scale();
      view.x -= dx / s;
      view.y -= dy / s;
      draw();
    } else {
      var other = held[ids[0] === String(e.pointerId) ? ids[1] : ids[0]];
      var before = Math.hypot(was.x - other.x, was.y - other.y);
      var after = Math.hypot(e.clientX - other.x, e.clientY - other.y);
      var r = stage.getBoundingClientRect();
      if (before > 10 && after > 10) zoom(after / before, (e.clientX + other.x) / 2 - r.left, (e.clientY + other.y) / 2 - r.top);
    }
    was.x = e.clientX;
    was.y = e.clientY;
  });
  function release(e) {
    if (!held[e.pointerId]) return;
    delete held[e.pointerId];
    if (Object.keys(held).length) return;
    stage.classList.remove('drag');
    if (e.type === 'pointerup' && moved < 5) show(from ? from.getAttribute('data-id') : null, false);
  }
  stage.addEventListener('pointerup', release);
  stage.addEventListener('pointercancel', release);

  document.getElementById('in').addEventListener('click', function () { middle(1.4); });
  document.getElementById('out').addEventListener('click', function () { middle(1 / 1.4); });
  document.getElementById('fit').addEventListener('click', fit);
  Array.prototype.forEach.call(document.querySelectorAll('button[data-target]'), function (b) {
    var id = b.getAttribute('data-target');
    if (!items.some(function (n) { return n.getAttribute('data-id') === id; })) {
      b.disabled = true;
      b.title = 'Not in this drawing';
      return;
    }
    b.addEventListener('click', function () { show(id, true); });
  });

  var search = document.getElementById('search');
  function hits() {
    var words = search.value.trim().toLowerCase();
    if (!words) return null;
    return pages.filter(function (p) { return p.querySelector('.own').textContent.toLowerCase().indexOf(words) >= 0; })
      .map(function (p) { return p.getAttribute('data-for'); });
  }
  search.addEventListener('input', function () {
    var found = hits();
    clear();
    if (!found) return;
    svg.classList.add('dim');
    mark(function (n) { return found.indexOf(n.getAttribute('data-id')) >= 0; });
  });
  document.addEventListener('keydown', function (e) {
    if (e.target === search) {
      if (e.key === 'Enter') { var found = hits(); if (found && found[0]) show(found[0], true); }
      if (e.key === 'Escape') { search.value = ''; clear(); search.blur(); }
      return;
    }
    var by = { x: view.w / 12, y: view.h / 12 };
    if (e.key === '+' || e.key === '=') middle(1.25);
    else if (e.key === '-') middle(0.8);
    else if (e.key === '0') fit();
    else if (e.key === 'ArrowLeft') { view.x -= by.x; draw(); }
    else if (e.key === 'ArrowRight') { view.x += by.x; draw(); }
    else if (e.key === 'ArrowUp') { view.y -= by.y; draw(); }
    else if (e.key === 'ArrowDown') { view.y += by.y; draw(); }
    else if (e.key === '/') { e.preventDefault(); search.focus(); }
    else if (e.key === 'Escape') show(null, false);
  });
})();
