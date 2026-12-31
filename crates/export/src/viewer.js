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

  // The Sheet beside the drawing, where the page has one.
  var sheet = document.getElementById('sheet');
  var reading = false;
  var things = sheet ? Array.prototype.slice.call(sheet.querySelectorAll('.thing')) : [];
  var folds = sheet ? Array.prototype.slice.call(sheet.querySelectorAll('details')) : [];
  var bar = document.getElementById('bar');
  var said = document.getElementById('said');
  var ask = document.getElementById('ask');
  var back = document.getElementById('back');
  var picked = null;
  var folded = null;
  function each(name, on) {
    things.forEach(function (n) { n.classList.toggle(name, on ? on(n) : false); });
  }
  function answer(id) { return sheet.querySelector('#answers [data-of="' + Number(id) + '"]'); }
  var rests = sheet && sheet.querySelector('#answers [data-planned]');
  var not_counted = rests ? ' ' + rests.getAttribute('data-planned') : '';
  // What there was no room for is not said to take nothing with it.
  function plain(id) {
    var rest = sheet.querySelector('#answers [data-unasked]');
    var open = rest && rest.getAttribute('data-unasked').split(' ').indexOf(id) >= 0;
    return open ? '. This page does not say what stops without it. Ask in NexMap.' : '. Nothing else stops without it, as far as is written down.' + not_counted;
  }
  function calm() {
    ['off', 'cut', 'gone'].forEach(function (name) { each(name); });
    bar.classList.remove('asked');
  }
  function pick(id) {
    calm();
    picked = id;
    each('picked', function (n) { return id !== null && n.getAttribute('data-t') === id; });
    bar.hidden = id === null;
    if (id === null) return;
    var own = things.filter(function (n) { return n.getAttribute('data-t') === id; })[0];
    var number = (own.getAttribute('data-find') || '').split(' ')[0];
    var found = answer(id);
    said.textContent = own.getAttribute('data-name') + (number ? '  ' + number : '') + (found ? '' : plain(id));
    ask.hidden = !found;
    back.hidden = true;
  }
  function stops(id) {
    var found = answer(id);
    if (!found) return;
    var list = function (name) { return (found.getAttribute(name) || '').split(' ').filter(Boolean); };
    var off = list('data-off');
    var cut = list('data-cut');
    calm();
    each('off', function (n) { return off.indexOf(n.getAttribute('data-t')) >= 0; });
    each('cut', function (n) { return cut.indexOf(n.getAttribute('data-t')) >= 0; });
    each('gone', function (n) { return n.getAttribute('data-t') === id; });
    said.textContent = found.textContent;
    order(list('data-back'));
    bar.classList.add('asked');
    bar.hidden = false;
    ask.hidden = true;
    back.hidden = false;
  }
  // Everything to bring back, in its order, where one asks for it.
  function order(all) {
    if (all.length < 2) return;
    var more = document.createElement('button');
    more.type = 'button';
    more.textContent = 'Show the order for all ' + all.length;
    more.addEventListener('click', function () {
      var rows = document.createElement('ol');
      all.forEach(function (id) {
        var own = sheet.querySelector('#answers [data-n="' + Number(id) + '"]');
        var row = document.createElement('li');
        row.textContent = own ? own.textContent : '';
        rows.appendChild(row);
      });
      said.replaceChild(rows, more);
      rows.tabIndex = -1;
      rows.focus();
    });
    said.appendChild(more);
  }
  function read(on) {
    reading = on;
    document.body.classList.toggle('read', on);
    document.getElementById('to-sheet').setAttribute('aria-pressed', String(on));
    document.getElementById('to-drawing').setAttribute('aria-pressed', String(!on));
    if (!on) { pick(null); draw(); }
    find();
  }
  function choose(n) {
    var id = n.getAttribute('data-t');
    if (id === null) return;
    var asks = n.hasAttribute('data-asks') || bar.classList.contains('asked');
    pick(id);
    if (asks) stops(id);
  }
  function sift(words) {
    var none = true;
    // Little is left of each card then, so none has to be split over two columns.
    sheet.classList.toggle('sifted', !!words);
    if (words && !folded) folded = folds.map(function (f) { return f.open; });
    things.forEach(function (n) {
      var text = (n.textContent + ' ' + (n.getAttribute('data-find') || '')).toLowerCase();
      var out = !!words && text.indexOf(words) < 0;
      n.hidden = out;
      n.style.display = out ? 'none' : '';
      if (!out) none = false;
    });
    // Whatever is left empty goes, and what is folded opens while something is looked for.
    folds.forEach(function (f, i) { f.open = words ? true : folded ? folded[i] : f.open; });
    if (!words) folded = null;
    Array.prototype.forEach.call(sheet.querySelectorAll('section.card,.part,details,h3,.tolls,.plain,.way,.top'), function (n) {
      var empty = false;
      if (words && n.tagName === 'H3') empty = true;
      else if (words) empty = !Array.prototype.some.call(n.querySelectorAll('.thing'), function (t) { return !t.hidden; });
      n.style.display = empty ? 'none' : '';
      // What is found in a machine says which machine it is in.
      var head = words && !empty && n.tagName === 'SECTION' && n.firstElementChild;
      if (head) { head.hidden = false; head.style.display = ''; }
    });
    Array.prototype.forEach.call(sheet.querySelectorAll('.free'), function (n) { n.style.display = words ? 'none' : ''; });
    document.getElementById('none').hidden = !words || !none;
    if (words) sheet.scrollTop = 0;
  }
  if (sheet) {
    document.getElementById('to-sheet').addEventListener('click', function () { read(true); });
    document.getElementById('to-drawing').addEventListener('click', function () { read(false); });
    sheet.addEventListener('click', function (e) {
      var n = e.target.closest('.thing[data-t]');
      if (n) choose(n);
    });
    sheet.addEventListener('keydown', function (e) {
      if ((e.key === 'Enter' || e.key === ' ') && e.target.matches('.thing[data-t]')) { e.preventDefault(); choose(e.target); }
    });
    ask.addEventListener('click', function () { stops(picked); });
    back.addEventListener('click', function () { pick(null); });
  }

  var search = document.getElementById('search');
  function hits() {
    var words = search.value.trim().toLowerCase();
    if (!words) return null;
    // What a device is, and its own ports, but not what is at the other end of them.
    return pages.filter(function (p) {
      return Array.prototype.some.call(p.querySelectorAll('.own,.near'), function (n) { return n.textContent.toLowerCase().indexOf(words) >= 0; });
    })
      .map(function (p) { return p.getAttribute('data-for'); });
  }
  function find() {
    if (reading) { sift(search.value.trim().toLowerCase()); return; }
    var found = hits();
    clear();
    if (!found) return;
    svg.classList.add('dim');
    mark(function (n) { return found.indexOf(n.getAttribute('data-id')) >= 0; });
  }
  search.addEventListener('input', find);
  document.addEventListener('keydown', function (e) {
    if (reading) {
      if (e.key === 'Escape') { if (search.value) { search.value = ''; find(); } else pick(null); }
      else if (e.key === '/' && e.target !== search) { e.preventDefault(); search.focus(); }
      return;
    }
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
  // On paper all of the drawing is shown, however close one was.
  document.body.classList.toggle('wide', home.w > home.h);
  window.addEventListener('beforeprint', function () {
    svg.setAttribute('viewBox', home.x + ' ' + home.y + ' ' + home.w + ' ' + home.h);
  });
  window.addEventListener('afterprint', draw);
  // On a phone one reads. A drawing is for a wide window.
  if (sheet && window.innerWidth < 760) read(true);
})();
