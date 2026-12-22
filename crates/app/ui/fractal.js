// The fractal colors section of the style menu: a gradient along how fast
// each point escapes (or settles), with stops to add, drag, recolor and
// remove, presets, the color of points that never escape, and how the
// escape time is spread over the gradient.
//
// A row keeps its choices as `fractalStyle`, saved and sent to the engine
// as `fractal`: { stops: [{at, color}], interior, cycle, offset, scale,
// smooth, mode, byRoot, iterations, bailout, color3 }. color3 is for 3D
// fractals: 'trap' (default) or 'escape'. Anything missing takes the
// engine's default, which these defaults match.
(function () {
  var DEFAULT_STOPS = [
    { at: 0, color: '#000764' },
    { at: 0.16, color: '#206bcb' },
    { at: 0.42, color: '#edffff' },
    { at: 0.6425, color: '#ffaa00' },
    { at: 0.8575, color: '#000200' }
  ];
  var DEFAULT_CYCLE = 20;
  var DEFAULT_BAILOUT = 256;

  var PRESETS = [
    ['Classic', DEFAULT_STOPS],
    ['Fire', [['#000000', 0], ['#7a0000', 0.25], ['#ff4000', 0.5], ['#ffd000', 0.75], ['#fff8e0', 0.9]]],
    ['Ocean', [['#001219', 0], ['#005f73', 0.25], ['#0a9396', 0.45], ['#94d2bd', 0.65], ['#e9d8a6', 0.85]]],
    ['Sunset', [['#2d0b59', 0], ['#8a1c7c', 0.3], ['#e8505b', 0.55], ['#f9a826', 0.8]]],
    ['Electric', [['#000000', 0], ['#2b00ff', 0.3], ['#00e5ff', 0.6], ['#ffffff', 0.8]]],
    ['Forest', [['#081c15', 0], ['#2d6a4f', 0.3], ['#95d5b2', 0.6], ['#f1faee', 0.8]]],
    ['Gray', [['#000000', 0], ['#ffffff', 0.5]]],
    ['Rainbow', [['#ff0000', 0], ['#ffff00', 0.17], ['#00ff00', 0.33], ['#00ffff', 0.5], ['#0000ff', 0.67], ['#ff00ff', 0.83]]]
  ].map(function (p) {
    return {
      name: p[0],
      stops: p[1].map(function (s) { return Array.isArray(s) ? { at: s[1], color: s[0] } : s; })
    };
  });

  function css(stops, wrap) {
    if (!stops.length) return '#fff';
    var sorted = stops.slice().sort(function (a, b) { return a.at - b.at; });
    var parts = sorted.map(function (s) { return s.color + ' ' + (s.at * 100).toFixed(2) + '%'; });
    // A repeating gradient blends its last stop back into the first.
    if (wrap) parts.push(sorted[0].color + ' 100%');
    return 'linear-gradient(to right, ' + parts.join(', ') + ')';
  }

  function hex(n) { var s = Math.round(n).toString(16); return s.length < 2 ? '0' + s : s; }
  function rgb(c) {
    return [1, 3, 5].map(function (i) { return parseInt(c.slice(i, i + 2), 16) || 0; });
  }
  // The gradient's color at t, for a stop added there.
  function colorAt(stops, t) {
    var s = stops.slice().sort(function (a, b) { return a.at - b.at; });
    if (t <= s[0].at) return s[0].color;
    for (var i = 1; i < s.length; i++) {
      if (t <= s[i].at) {
        var f = (t - s[i - 1].at) / Math.max(s[i].at - s[i - 1].at, 1e-6);
        var a = rgb(s[i - 1].color), b = rgb(s[i].color);
        return '#' + [0, 1, 2].map(function (k) { return hex(a[k] + (b[k] - a[k]) * f); }).join('');
      }
    }
    return s[s.length - 1].color;
  }

  // The stops a row shows: its own, the default for a typed formula, or
  // none (the row's own color) for mandelbrot() and julia().
  function stopsOf(row) {
    var st = row.fractalStyle || {};
    if (st.stops && st.stops.length) return st.stops;
    var r = row.result || {};
    return r.fractal === 'formula' || r.fractal === 'formula3' ? DEFAULT_STOPS : [];
  }

  // The row's color circle shows its gradient.
  function swatch(row) {
    var r = row.result || {};
    if (!r.fractal || row.hidden) return null;
    var stops = stopsOf(row);
    return stops.length ? css(stops, true) : null;
  }

  var root = null, getRow = null, changed = null, selected = 0, drag = null;

  function styleOf(row) {
    if (!row.fractalStyle) row.fractalStyle = {};
    return row.fractalStyle;
  }
  // Editing starts from the stops shown, so the default becomes the row's.
  function ownStops(row) {
    var st = styleOf(row);
    if (!st.stops || !st.stops.length) {
      st.stops = stopsOf(row).map(function (s) { return { at: s.at, color: s.color }; });
    }
    return st.stops;
  }

  function el(tag, cls, html) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (html != null) e.innerHTML = html;
    return e;
  }

  function build(container, rowFn, changedFn) {
    root = container;
    getRow = rowFn;
    changed = changedFn;
    root.innerHTML =
      '<div class="fr-title">Fractal colors</div>' +
      '<div class="fr-bar" title="Click to add a color; drag a marker to move it, or off the bar to remove it">' +
      '<div class="fr-strip"></div><div class="fr-stops"></div></div>' +
      '<div class="fr-stop-edit"><label>Color <input type="color" class="fr-stop-color"></label>' +
      '<button class="fr-remove" title="Remove this color">Remove</button>' +
      '<button class="fr-reverse" title="Reverse the gradient">Reverse</button></div>' +
      '<div class="fr-presets"></div>' +
      '<div class="fr-legacy-note">Shaded in the row\'s color. Pick a gradient to color by escape speed.</div>' +
      '<div class="styles fr-mode fr-formula-only">' +
      '<button data-fr-mode="escape" title="Color by how fast each point runs off to infinity">Escape</button>' +
      '<button data-fr-mode="converge" title="Color by how fast each point settles down, as in Newton\'s method">Settle</button></div>' +
      '<div class="styles fr-color3 fr-3d-only">' +
      '<button data-fr-color3="trap" title="Color by how near each point\'s orbit comes to the origin (an orbit trap): shows the shape\'s layers">Orbit trap</button>' +
      '<button data-fr-color3="escape" title="Color by how fast each point on the surface runs off to infinity">Escape</button></div>' +
      '<label class="toggle fr-root-row fr-formula-only" title="Hue by which value a point settles on, darker the longer it takes">' +
      '<input type="checkbox" class="fr-byroot"> Color by where it settles</label>' +
      '<label class="fr-grad-only"><span class="fr-interior-name">Never escapes</span> <input type="color" class="fr-interior"></label>' +
      '<label class="fr-grad-only" title="Iterations for one pass through the gradient; 0 spreads it once over all of them">' +
      'Repeat every <input type="number" class="fr-cycle" min="0" step="1"></label>' +
      '<label class="fr-grad-only" title="Slide the gradient along">Shift <input type="range" class="fr-offset" min="0" max="1" step="0.01"></label>' +
      '<div class="styles fr-scale fr-grad-only">' +
      '<button data-fr-scale="linear" title="Colors change evenly with escape time">Linear</button>' +
      '<button data-fr-scale="sqrt" title="Square root of escape time">Sqrt</button>' +
      '<button data-fr-scale="log" title="Logarithm of escape time: slow escapes get as much color as fast ones">Log</button></div>' +
      '<label class="toggle fr-grad-only" title="Blend between whole steps instead of banding"><input type="checkbox" class="fr-smooth"> Smooth</label>' +
      '<label title="How many times the formula is applied before a point counts as never escaping; empty means more as you zoom in">' +
      'Iterations <input type="number" class="fr-iter" min="1" step="50" placeholder="auto"></label>' +
      '<label class="fr-bail-row fr-formula-only" title="A point has escaped once |z| passes this">Bailout <input type="number" class="fr-bail" min="1" step="1"></label>';

    var presets = root.querySelector('.fr-presets');
    var legacy = el('button', 'fr-preset fr-legacy', '');
    legacy.title = 'Row color: shade the set in the row\'s own color';
    legacy.dataset.preset = 'row';
    presets.appendChild(legacy);
    PRESETS.forEach(function (p, i) {
      var b = el('button', 'fr-preset');
      b.title = p.name;
      b.dataset.preset = String(i);
      b.style.background = css(p.stops, true);
      presets.appendChild(b);
    });

    root.addEventListener('keydown', function (e) { e.stopPropagation(); });
    root.addEventListener('click', function (e) {
      var row = getRow();
      if (!row) return;
      var b = e.target.closest('button');
      if (!b) return;
      e.stopPropagation();
      var st = styleOf(row);
      if (b.dataset.preset === 'row') {
        delete st.stops;
      } else if (b.dataset.preset != null) {
        st.stops = PRESETS[Number(b.dataset.preset)].stops.map(function (s) { return { at: s.at, color: s.color }; });
        selected = 0;
      } else if (b.dataset.frColor3) {
        st.color3 = b.dataset.frColor3;
      } else if (b.dataset.frMode) {
        st.mode = b.dataset.frMode;
      } else if (b.dataset.frScale) {
        st.scale = b.dataset.frScale;
      } else if (b.classList.contains('fr-remove')) {
        var stops = ownStops(row);
        if (stops.length > 2) {
          stops.splice(selected, 1);
          selected = Math.max(0, selected - 1);
        }
      } else if (b.classList.contains('fr-reverse')) {
        ownStops(row).forEach(function (s) { s.at = Math.round((1 - s.at) * 1e4) / 1e4; });
      } else {
        return;
      }
      update();
    });

    var strip = root.querySelector('.fr-bar');
    strip.addEventListener('mousedown', function (e) {
      var row = getRow();
      if (!row || e.button !== 0) return;
      e.preventDefault();
      var box = strip.getBoundingClientRect();
      var at = Math.min(1, Math.max(0, (e.clientX - box.left) / box.width));
      var stops = ownStops(row);
      var handle = e.target.closest('.fr-handle');
      if (handle) {
        selected = Number(handle.dataset.i);
      } else {
        stops.push({ at: Math.round(at * 1e4) / 1e4, color: colorAt(stops, at) });
        selected = stops.length - 1;
        update();
      }
      drag = { row: row, box: box, startY: e.clientY, moved: false };
      draw();
    });
    document.addEventListener('mousemove', function (e) {
      if (!drag) return;
      var stops = ownStops(drag.row);
      var s = stops[selected];
      if (!s) return;
      drag.moved = true;
      s.at = Math.round(Math.min(1, Math.max(0, (e.clientX - drag.box.left) / drag.box.width)) * 1e4) / 1e4;
      // Pulled well off the bar, a marker is on its way out.
      drag.away = Math.abs(e.clientY - drag.startY) > 40 && stops.length > 2;
      draw();
      changed();
    });
    document.addEventListener('mouseup', function () {
      if (!drag) return;
      var d = drag;
      drag = null;
      if (d.away) {
        ownStops(d.row).splice(selected, 1);
        selected = 0;
      }
      update();
    });

    root.querySelector('.fr-stop-color').addEventListener('input', function (e) {
      var row = getRow();
      if (!row) return;
      var stops = ownStops(row);
      if (!stops[selected]) return;
      stops[selected].color = e.target.value;
      draw();
      changed();
    });
    function field(cls, key, read) {
      var input = root.querySelector(cls);
      input.addEventListener(input.type === 'checkbox' ? 'change' : 'input', function () {
        var row = getRow();
        if (!row) return;
        var v = read(input);
        var st = styleOf(row);
        if (v === undefined) delete st[key];
        else st[key] = v;
        if (key === 'interior' || key === 'byRoot') draw();
        changed();
      });
    }
    var number = function (min) {
      return function (input) {
        if (input.value.trim() === '') return undefined;
        var v = Number(input.value);
        return isFinite(v) && v >= min ? v : undefined;
      };
    };
    field('.fr-interior', 'interior', function (i) { return i.value; });
    field('.fr-cycle', 'cycle', number(0));
    field('.fr-offset', 'offset', function (i) { return Number(i.value); });
    field('.fr-smooth', 'smooth', function (i) { return i.checked; });
    field('.fr-byroot', 'byRoot', function (i) { return i.checked; });
    field('.fr-iter', 'iterations', number(1));
    field('.fr-bail', 'bailout', number(0.0001));
  }

  function update() {
    draw();
    changed();
  }

  // Shows the row's settings.
  function draw() {
    var row = getRow && getRow();
    if (!row || !root) return;
    var r = row.result || {};
    var st = row.fractalStyle || {};
    var stops = stopsOf(row);
    var gradient = stops.length > 0;
    var three = r.fractal === 'formula3';
    var converge = !three && (st.mode ? st.mode === 'converge' : !!r.settles);
    root.classList.toggle('fr-gradient', gradient);
    root.classList.toggle('fr-formula', r.fractal === 'formula' || three);
    root.classList.toggle('fr-3d', three);
    root.classList.toggle('fr-converge', converge);
    root.querySelector('.fr-strip').style.background = gradient ? css(stops, true) : row.color;
    var handles = root.querySelector('.fr-stops');
    handles.innerHTML = '';
    if (selected >= stops.length) selected = 0;
    stops.forEach(function (s, i) {
      var h = el('div', 'fr-handle' + (i === selected ? ' chosen' : '') + (drag && drag.away && i === selected ? ' away' : ''));
      h.dataset.i = String(i);
      h.style.left = (s.at * 100) + '%';
      h.style.background = s.color;
      handles.appendChild(h);
    });
    root.querySelector('.fr-stop-edit').style.display = gradient ? '' : 'none';
    if (gradient) root.querySelector('.fr-stop-color').value = stops[selected].color;
    root.querySelector('.fr-remove').disabled = stops.length <= 2;
    root.querySelector('.fr-legacy-note').style.display = gradient ? 'none' : '';
    root.querySelector('.fr-legacy').style.display = r.fractal === 'formula' || three ? 'none' : '';
    root.querySelector('.fr-mode').style.display = three ? 'none' : '';
    root.querySelector('.fr-root-row').style.display = three ? 'none' : '';
    root.querySelector('.fr-color3').style.display = three ? '' : 'none';
    root.querySelectorAll('[data-fr-color3]').forEach(function (b) {
      b.classList.toggle('chosen', b.dataset.frColor3 === (st.color3 || 'trap'));
    });
    root.querySelectorAll('.fr-preset').forEach(function (b) {
      var p = b.dataset.preset === 'row' ? null : PRESETS[Number(b.dataset.preset)];
      var same = p ? gradient && JSON.stringify(p.stops) === JSON.stringify(stops) : !gradient;
      b.classList.toggle('chosen', same);
    });
    root.querySelectorAll('[data-fr-mode]').forEach(function (b) {
      b.classList.toggle('chosen', (b.dataset.frMode === 'converge') === converge);
    });
    root.querySelectorAll('[data-fr-scale]').forEach(function (b) {
      b.classList.toggle('chosen', b.dataset.frScale === (st.scale || 'linear'));
    });
    root.querySelector('.fr-interior-name').textContent = converge ? 'Never settles' : three ? 'Inside (cut faces)' : 'Never escapes';
    var set = function (cls, v) {
      var input = root.querySelector(cls);
      if (document.activeElement !== input) input.value = v;
    };
    set('.fr-interior', st.interior || '#000000');
    set('.fr-cycle', st.cycle == null ? String(DEFAULT_CYCLE) : String(st.cycle));
    set('.fr-offset', String(st.offset || 0));
    set('.fr-iter', st.iterations == null ? '' : String(st.iterations));
    set('.fr-bail', st.bailout == null ? String(DEFAULT_BAILOUT) : String(st.bailout));
    root.querySelector('.fr-smooth').checked = st.smooth !== false;
    root.querySelector('.fr-byroot').checked = st.byRoot !== false;
  }

  window.fractalMenu = {
    build: build,
    refresh: function () { draw(); },
    swatch: swatch,
    DEFAULT_STOPS: DEFAULT_STOPS
  };
})();
