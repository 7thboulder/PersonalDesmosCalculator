// Geometry mode: a toolbar like desmos.com/geometry's. A tool takes clicks
// on the graph (points, or objects such as segments and circles) and, once
// it has what it needs, adds rows such as A=(1,2) and s_1=segment(A,B).
// Points written with plain numbers and gliders drag on the graph.
(function () {
  'use strict';
  var panel = window.panel;
  var bar = document.getElementById('geo-bar');
  if (!panel || !bar) return;

  // What each input is: a point (clicked, made, or a glider on an object),
  // or an object of the kinds listed.
  var LINEAR = ['segment', 'line', 'ray', 'vector'];
  var ROUND = ['circle', 'arc'];
  var ANY = LINEAR.concat(ROUND, ['polygon', 'point', 'angle']);
  function P(hint) { return { kind: 'point', hint: hint }; }
  function O(kinds, hint) { return { kind: 'object', kinds: kinds, hint: hint }; }

  // The toolbar's groups, as desmos.com/geometry has them. `make` turns the
  // inputs' names into the row (without its name); `prefix` names it.
  var GROUPS = [
    { label: 'Select', icon: '↖', tools: [{ id: 'select', name: 'Select', hint: 'Drag points to move them' }] },
    { label: 'Point', icon: '•', tools: [
      { id: 'point', name: 'Point', inputs: [P('Click anywhere for a point, or on an object for a glider')] },
      { id: 'midpoint', name: 'Midpoint', inputs: [P('Click the first point'), P('Click the second point')],
        make: function (a) { return fn('midpoint', a); }, prefix: 'point' },
      { id: 'intersection', name: 'Intersection', inputs: [O(LINEAR.concat(ROUND), 'Click the first object'), O(LINEAR.concat(ROUND), 'Click the second object')],
        make: function (a) { return fn('intersection', a); }, prefix: 'point' }
    ] },
    { label: 'Line', icon: '╱', tools: [
      { id: 'segment', name: 'Segment', inputs: [P('Click the start'), P('Click the end')],
        make: function (a) { return fn('segment', a); }, prefix: 's' },
      { id: 'line', name: 'Line', inputs: [P('Click a point on the line'), P('Click another point')],
        make: function (a) { return fn('line', a); }, prefix: 'l' },
      { id: 'ray', name: 'Ray', inputs: [P('Click where the ray starts'), P('Click a point it passes through')],
        make: function (a) { return fn('ray', a); }, prefix: 'r' },
      { id: 'vector', name: 'Vector', inputs: [P('Click the tail'), P('Click the head')],
        make: function (a) { return fn('vector', a); }, prefix: 'v' },
      { id: 'parallel', name: 'Parallel', inputs: [O(LINEAR, 'Click a line, segment, ray or vector'), P('Click a point for the parallel to pass through')],
        make: function (a) { return fn('parallel', a); }, prefix: 'l' },
      { id: 'perpendicular', name: 'Perpendicular', inputs: [O(LINEAR, 'Click a line, segment, ray or vector'), P('Click a point for the perpendicular to pass through')],
        make: function (a) { return fn('perpendicular', a); }, prefix: 'l' },
      { id: 'anglebisector', name: 'Angle bisector', inputs: [P('Click a point on the first arm'), P('Click the vertex'), P('Click a point on the second arm')],
        make: function (a) { return fn('anglebisector', a); }, prefix: 'r' }
    ] },
    { label: 'Circle', icon: '◯', tools: [
      { id: 'circle', name: 'Circle', inputs: [P('Click the centre'), P('Click a point on the circle')],
        make: function (a) { return fn('circle', a); }, prefix: 'c' },
      { id: 'compass', name: 'Compass', inputs: [O(['segment'], 'Click a segment for the radius'), P('Click the centre')],
        make: function (a) { return fn('circle', [a[1], a[0]]); }, prefix: 'c' },
      { id: 'arc', name: 'Arc', inputs: [P('Click where the arc starts'), P('Click a point it passes through'), P('Click where it ends')],
        make: function (a) { return fn('arc', a); }, prefix: 'a' }
    ] },
    { label: 'Angle', icon: '∠', tools: [
      { id: 'angle', name: 'Angle', inputs: [P('Click a point on the first arm'), P('Click the vertex'), P('Click a point on the second arm')],
        make: function (a) { return fn('angle', a); }, prefix: 'angle' },
      { id: 'directedangle', name: 'Directed angle', inputs: [P('Click a point on the first arm'), P('Click the vertex'), P('Click a point on the second arm (counterclockwise)')],
        make: function (a) { return fn('directedangle', a); }, prefix: 'angle' }
    ] },
    { label: 'Polygon', icon: '⬠', tools: [
      { id: 'polygon', name: 'Polygon', polygon: true, inputs: [P('Click the corners, then the first corner again to finish')],
        prefix: 'p' }
    ] },
    { label: 'Transform', icon: '⟲', tools: [
      { id: 'translate', name: 'Translate', inputs: [O(ANY, 'Click the object to move'), P('Click where the move starts'), P('Click where it ends')],
        make: function (a) { return fn('translate', a); }, prefix: 'same' },
      { id: 'reflect', name: 'Reflect', inputs: [O(ANY, 'Click the object to reflect'), O(LINEAR, 'Click the line to reflect in')],
        make: function (a) { return fn('reflect', a); }, prefix: 'same' },
      { id: 'rotate', name: 'Rotate', inputs: [O(ANY, 'Click the object to rotate'), P('Click the centre of rotation')],
        make: function (a) { return fn('rotate', a.concat([degrees() ? '90' : '\\frac{\\pi}{2}'])); }, prefix: 'same', edit: true },
      { id: 'dilate', name: 'Dilate', inputs: [O(ANY, 'Click the object to dilate'), P('Click the centre of dilation')],
        make: function (a) { return fn('dilate', a.concat(['2'])); }, prefix: 'same', edit: true }
    ] }
  ];

  function fn(name, args) {
    return '\\operatorname{' + name + '}\\left(' + args.join(',') + '\\right)';
  }

  function degrees() {
    var on = document.querySelector('#settings-menu [data-degrees="true"].on');
    return !!on;
  }

  var tool = GROUPS[0].tools[0];
  var chosen = {};           // the tool last picked in each group
  var picked = [];           // names given to the tool so far
  var hint = document.createElement('div');
  hint.className = 'geo-hint';

  function build() {
    bar.innerHTML = '';
    GROUPS.forEach(function (g, gi) {
      var current = chosen[gi] || g.tools[0];
      var wrap = document.createElement('div');
      wrap.className = 'geo-group';
      var b = document.createElement('button');
      b.className = 'geo-tool' + (g.tools.indexOf(tool) >= 0 ? ' on' : '');
      b.title = current.name + (g.tools.length > 1 ? ' (click again for more)' : '');
      b.innerHTML = '<span class="geo-icon">' + g.icon + '</span><span class="geo-name">' + current.name + '</span>';
      b.addEventListener('mousedown', function (e) { e.preventDefault(); });
      b.addEventListener('click', function () {
        if (g.tools.length > 1 && g.tools.indexOf(tool) >= 0) {
          wrap.classList.toggle('open');
          return;
        }
        closeMenus();
        choose(current, gi);
      });
      wrap.appendChild(b);
      if (g.tools.length > 1) {
        var menu = document.createElement('div');
        menu.className = 'geo-menu';
        g.tools.forEach(function (t) {
          var item = document.createElement('button');
          item.textContent = t.name;
          if (t === tool) item.className = 'on';
          item.addEventListener('mousedown', function (e) { e.preventDefault(); });
          item.addEventListener('click', function () {
            closeMenus();
            choose(t, gi);
          });
          menu.appendChild(item);
        });
        wrap.appendChild(menu);
      }
      bar.appendChild(wrap);
    });
    bar.appendChild(hint);
    showHint();
  }

  function closeMenus() {
    bar.querySelectorAll('.geo-group.open').forEach(function (w) { w.classList.remove('open'); });
  }
  document.addEventListener('mousedown', function (e) {
    if (!bar.contains(e.target)) closeMenus();
  });

  function choose(t, gi) {
    tool = t;
    if (gi != null) chosen[gi] = t;
    picked = [];
    panel.send({ type: 'geoTool', on: t.id !== 'select' });
    build();
  }

  function showHint() {
    var text = tool.hint || '';
    if (tool.inputs) {
      var input = tool.inputs[Math.min(picked.length, tool.inputs.length - 1)];
      text = input.hint;
      if (tool.polygon && picked.length > 0) text = 'Corner ' + (picked.length + 1) + ': click the next corner, or the first one to finish';
    }
    hint.textContent = text;
  }

  // ---- Names ---------------------------------------------------------------

  var GREEK = ['alpha', 'beta', 'gamma', 'delta', 'epsilon', 'zeta', 'eta', 'kappa', 'lambda', 'mu', 'nu', 'xi', 'rho', 'sigma', 'tau', 'phi', 'chi', 'psi', 'omega'];

  // The name a row defines, as LaTeX, such as A, s_1 or \alpha.
  function nameOf(row) {
    if (!row || row.kind || !row.field) return null;
    var m = /^((?:\\[a-zA-Z]+|[a-zA-Z])(?:_(?:\{[a-zA-Z0-9]+\}|[a-zA-Z0-9]))?)=/.exec(row.field.latex());
    return m ? m[1] : null;
  }

  function usedNames() {
    var used = {};
    panel.rows().forEach(function (r) {
      var n = nameOf(r);
      if (n) used[n.replace(/[{}]/g, '')] = true;
    });
    return used;
  }

  function sub(base, i) { return base + '_' + (i < 10 ? String(i) : '{' + i + '}'); }

  // The next free name of a kind: points A, B, … Z then A_1; angles α, β, …;
  // other objects s_1, s_2, … by their letter.
  function freshName(prefix) {
    var used = usedNames();
    var free = function (n) { return !used[n.replace(/[{}]/g, '')]; };
    var i, n;
    if (prefix === 'point') {
      for (i = 0; i < 26; i++) {
        n = String.fromCharCode(65 + i);
        // E and some letters mean nothing special here; all are fine.
        if (free(n)) return n;
      }
      for (i = 1; ; i++) {
        for (var k = 0; k < 26; k++) {
          n = sub(String.fromCharCode(65 + k), i);
          if (free(n)) return n;
        }
      }
    }
    if (prefix === 'angle') {
      for (i = 0; i < GREEK.length; i++) {
        n = '\\' + GREEK[i];
        if (free(n)) return n;
      }
      for (i = 1; ; i++) {
        n = sub('\\alpha', i);
        if (free(n)) return n;
      }
    }
    for (i = 1; ; i++) {
      n = sub(prefix, i);
      if (free(n)) return n;
    }
  }

  function rowById(id) {
    return panel.rows().filter(function (r) { return r.id === id; })[0] || null;
  }

  // A row's name, naming it first when it has none.
  function nameRow(row, prefix) {
    var n = nameOf(row);
    if (n) return n;
    n = freshName(prefix);
    row.field.latex(n + '=' + row.field.latex());
    return n;
  }

  // The prefix for an object row, from what it draws.
  function prefixOfKinds(kinds) {
    var k = (kinds || [])[0];
    return {
      segment: 's', line: 'l', ray: 'r', vector: 'v', circle: 'c', arc: 'a',
      angle: 'angle', polygon: 'p', point: 'point'
    }[k] || 'o';
  }

  function kindsOf(row) {
    return (row && row.result && row.result.geo) || [];
  }

  // New rows go at the end, before a trailing empty row.
  function appendRow(latex) {
    var rows = panel.rows();
    var at = rows.length;
    if (at > 0 && !rows[at - 1].kind && rows[at - 1].field.latex() === '') at -= 1;
    return panel.addRow(latex, at);
  }

  function num(v) { return panel.formatNumber(v, 10); }

  // ---- Clicks from the graph -----------------------------------------------

  function pointFrom(hit) {
    if (hit.point != null) {
      var row = rowById(hit.point);
      if (row) return nameRow(row, 'point');
    }
    var name = freshName('point');
    if (hit.object != null && hit.t != null) {
      var obj = rowById(hit.object);
      var kinds = kindsOf(obj);
      if (obj && kinds.length === 1 && LINEAR.concat(ROUND).indexOf(kinds[0]) >= 0) {
        var on = nameRow(obj, prefixOfKinds(kinds));
        appendRow(name + '=' + fn('glider', [on, num(hit.t)]));
        return name;
      }
    }
    appendRow(name + '=\\left(' + num(hit.x) + ',' + num(hit.y) + '\\right)');
    return name;
  }

  function objectFrom(hit, kinds) {
    var tryRow = function (id) {
      var row = rowById(id);
      if (!row) return null;
      var have = kindsOf(row);
      if (have.length !== 1 || kinds.indexOf(have[0]) < 0) return null;
      return nameRow(row, prefixOfKinds(have));
    };
    var got = null;
    if (hit.object != null) got = tryRow(hit.object);
    if (!got && hit.point != null && kinds.indexOf('point') >= 0) got = tryRow(hit.point);
    return got;
  }

  function click(hit) {
    if (!tool.inputs || panel.mode() !== 'geometry') return;
    var input = tool.inputs[Math.min(picked.length, tool.inputs.length - 1)];
    if (tool.id === 'point') {
      pointFrom(hit);
      panel.sendRows();
      return;
    }
    if (tool.polygon) {
      var name = pointFrom(hit);
      if (picked.length >= 3 && name === picked[0]) {
        appendRow(freshName('p') + '=' + fn('polygon', picked));
        picked = [];
      } else if (picked.indexOf(name) < 0) {
        picked.push(name);
      }
      panel.sendRows();
      showHint();
      return;
    }
    var got = input.kind === 'point' ? pointFrom(hit) : objectFrom(hit, input.kinds);
    if (!got) {
      hint.textContent = input.hint + ' (nothing of that kind there)';
      return;
    }
    picked.push(got);
    if (picked.length === tool.inputs.length) {
      var prefix = tool.prefix;
      if (prefix === 'same') prefix = prefixOfKinds(kindsOf(rowByName(picked[0])));
      var row = appendRow(freshName(prefix) + '=' + tool.make(picked));
      picked = [];
      // Rotate and dilate ask for their angle or factor.
      if (tool.edit && row) panel.focusRow(panel.indexOf(row), true);
    }
    panel.sendRows();
    showHint();
  }

  function rowByName(n) {
    return panel.rows().filter(function (r) { return nameOf(r) === n; })[0] || null;
  }

  // ---- Dragging ------------------------------------------------------------

  // A point of plain numbers moved: A=(1,2) becomes A=(x,y).
  function movePoint(id, x, y) {
    var row = rowById(id);
    if (!row || row.kind) return;
    var name = nameOf(row);
    var point = '\\left(' + num(x) + ',' + num(y) + '\\right)';
    row.field.latex(name ? name + '=' + point : point);
  }

  // A glider moved: its last number changes.
  function glide(id, t) {
    var row = rowById(id);
    if (!row || row.kind) return;
    var latex = row.field.latex();
    var next = latex.replace(/,\s*-?[0-9.]+\\right\)$/, ',' + num(t) + '\\right)');
    if (next !== latex) row.field.latex(next);
  }

  // ---- Mode ----------------------------------------------------------------

  function mode(m) {
    var on = m === 'geometry';
    bar.hidden = !on;
    document.body.classList.toggle('geometry-mode', on);
    if (!on && tool.id !== 'select') {
      tool = GROUPS[0].tools[0];
      picked = [];
    }
    if (on) build();
  }

  document.addEventListener('keydown', function (e) {
    // Esc drops a half-built object and goes back to Select.
    if (e.key === 'Escape' && panel.mode() === 'geometry' && tool.id !== 'select') {
      choose(GROUPS[0].tools[0], 0);
    }
  });

  // Chooses a tool by its id, as its toolbar button does (the command palette).
  function pick(id) {
    for (var g = 0; g < GROUPS.length; g++) {
      for (var t = 0; t < GROUPS[g].tools.length; t++) {
        if (GROUPS[g].tools[t].id === id) { choose(GROUPS[g].tools[t], g); return true; }
      }
    }
    return false;
  }

  window.geometry = { mode: mode, click: click, tools: GROUPS, pick: pick };
  window.engine.geoClick = click;
  window.engine.movePoint = movePoint;
  window.engine.glide = glide;
  mode(panel.mode());
})();
