// Expression list, part 6 of 6 (saving and opening, 2D or 3D, the wrench
// menu). The parts run as one script: this ends the closure opened in
// 01-setup.js.
  // ---- Saving and opening ---------------------------------------------------

  // The ☰ drawer: My graphs, as Desmos lists them, above the file
  // commands. The engine does the file work; the panel only asks.
  var fileMenu = document.getElementById('file-menu');
  var graphListEl = document.getElementById('graph-list');
  var graphSearch = document.getElementById('graph-search');
  var graphItems = { items: [], current: null };
  var GRAPH_TRASH = '<svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">' +
    '<path d="M2.5 4h11M6 4V2.6h4V4M4 4l.7 9.4h6.6L12 4M6.6 6.5v4.6M9.4 6.5v4.6" fill="none" ' +
    'stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>';

  function openDrawer(open) {
    if (open) {
      var panelEl = document.getElementById('panel');
      fileMenu.style.width = panelEl.getBoundingClientRect().width + 'px';
      graphSearch.value = '';
      renderGraphs();
      send({ type: 'graphList' });
    }
    fileMenu.classList.toggle('open', open);
  }
  function drawerOpen() { return fileMenu.classList.contains('open'); }

  function graphWhen(ms) {
    if (!ms) return '';
    var d = new Date(ms);
    var now = new Date();
    if (d.toDateString() === now.toDateString()) {
      return 'Today ' + d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
    }
    return d.toLocaleDateString([], { month: 'short', day: 'numeric',
      year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric' });
  }
  function sameFile(a, b) {
    return !!a && !!b && String(a).replace(/\\/g, '/').toLowerCase() ===
      String(b).replace(/\\/g, '/').toLowerCase();
  }

  function renderGraphs() {
    var q = graphSearch.value.trim().toLowerCase();
    graphListEl.textContent = '';
    var items = graphItems.items.filter(function (it) {
      return !q || it.name.toLowerCase().indexOf(q) >= 0 || (it.folder || '').toLowerCase().indexOf(q) >= 0;
    });
    if (!items.length) {
      var empty = document.createElement('div');
      empty.className = 'empty';
      empty.textContent = q ? 'No graphs match.' :
        'No saved graphs yet. Graphs you save or open show up here.';
      graphListEl.appendChild(empty);
      return;
    }
    items.forEach(function (it) {
      var el = document.createElement('div');
      el.className = 'item' + (sameFile(it.path, graphItems.current) ? ' on' : '');
      el.title = it.path;
      var name = document.createElement('span');
      name.className = 'name';
      name.textContent = it.name;
      var sub = document.createElement('span');
      sub.className = 'sub';
      sub.textContent = [graphWhen(it.modified), it.folder].filter(Boolean).join(' \u00b7 ');
      var del = document.createElement('button');
      del.className = 'delete';
      del.title = 'Delete ' + it.name;
      del.innerHTML = GRAPH_TRASH;
      del.addEventListener('click', function (e) {
        e.stopPropagation();
        askDelete('Delete \u201c' + it.name + '\u201d?',
          'The graph file moves to the ' + binName() + ', where you can restore it.' +
          (sameFile(it.path, graphItems.current) ? ' It is the graph that is open, so a new, empty graph takes its place.' : ''),
          function () { send({ type: 'deleteGraphConfirmed', path: it.path }); });
      });
      el.appendChild(name);
      el.appendChild(sub);
      el.appendChild(del);
      el.addEventListener('click', function () {
        openDrawer(false);
        if (!sameFile(it.path, graphItems.current)) send({ type: 'openGraph', path: it.path });
      });
      graphListEl.appendChild(el);
    });
  }
  graphSearch.addEventListener('input', renderGraphs);
  graphSearch.addEventListener('keydown', function (e) {
    if (e.key === 'Enter') {
      var first = graphListEl.querySelector('.item');
      if (first) first.click();
    }
  });

  document.getElementById('menu').addEventListener('mousedown', function (e) {
    e.stopPropagation();
    openDrawer(!drawerOpen());
  });
  fileMenu.querySelector('.close').addEventListener('click', function () { openDrawer(false); });
  fileMenu.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  fileMenu.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b || !b.dataset.file) return;
    openDrawer(false);
    if (b.dataset.file === 'import') openImport();
    else if (b.dataset.file === 'csv') openCsv();
    else if (b.dataset.file === 'help') openHelp();
    else if (b.dataset.file === 'daily') { if (window.daily) window.daily.open(); }
    else if (b.dataset.file === 'palette') { if (window.palette) window.palette.open(''); }
    else if (b.dataset.file === 'practice') { if (window.practice) window.practice.open(); }
    else if (b.dataset.file === 'changelog') { if (window.changelog) window.changelog.open(); }
    else if (b.dataset.file === 'record') { if (window.recorder) window.recorder.open(); }
    else send({ type: b.dataset.file });
  });
  document.addEventListener('mousedown', function () { openDrawer(false); });
  window.addEventListener('resize', function () {
    if (drawerOpen()) fileMenu.style.width = document.getElementById('panel').getBoundingClientRect().width + 'px';
  });
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape' && drawerOpen()) {
      e.preventDefault();
      e.stopPropagation();
      openDrawer(false);
    }
  }, true);
  document.addEventListener('keydown', function (e) {
    if (document.body.classList.contains('doc-view')) return;
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    var k = e.key.toLowerCase();
    var action = k === 's' ? (e.shiftKey ? 'saveAs' : 'save') : k === 'o' ? 'open' : null;
    if (!action) return;
    e.preventDefault();
    e.stopPropagation();
    send({ type: action });
  }, true);

  function applyStyle(target, saved) {
    ['color', 'hidden', 'style', 'width', 'opacity', 'fillOpacity', 'pointStyle', 'pointSize',
      'dots', 'connect', 'complex', 'label', 'showLabel', 'dragMode', 'colorLatex',
      'labelSize', 'labelPlace', 'hidePoint']
      .forEach(function (k) { if (saved[k] !== undefined && saved[k] !== null) target[k] = saved[k]; });
    // A vector field's settings and a slice plane's place.
    if (saved.field && typeof saved.field === 'object') target.vfield = saved.field;
    if (saved.slice && typeof saved.slice === 'object') target.sliceAt = saved.slice;
    if (saved.tool && typeof saved.tool === 'object') target.toolOptions = saved.tool;
    if (saved.fractal && typeof saved.fractal === 'object') target.fractalStyle = saved.fractal;
  }

  function loadTransform(row, saved) {
    if (typeof saved.transform !== 'number') return;
    row.transform = { on: true, t: Math.max(0, Math.min(1, saved.transform)) };
    paintTransform(row);
  }

  // Replaces every row with the saved ones (the rows array the panel sends).
  function loadRows(saved) {
    loading = true;
    closeMenu();
    rows.slice().forEach(function (r) {
      if (r.playing) togglePlay(r);
      r.el.parentNode.removeChild(r.el);
    });
    rows = [];
    nextColor = 0;
    selectedId = null;
    removeTicker();
    (saved || []).filter(function (s) { return s.ticker; }).slice(0, 1).forEach(function (s) {
      addTicker(s.latex || '', s.ticker.step || '0');
    });
    // Brackets in every row are sized together once all rows are in,
    // still while loading, so sizing them sends nothing.
    MQ.deferReflows(function () { (saved || []).filter(function (s) { return !s.ticker; }).forEach(function (s, i) {
      if (s.folder && typeof s.folder === 'object') {
        addFolder(i, s.folder.title || '', { collapsed: s.folder.collapsed, hidden: s.hidden });
        return;
      }
      if (typeof s.note === 'string') {
        addNote(i, s.note).inFolder = !!s.inFolder;
        return;
      }
      if (s.physics && typeof s.physics === 'object' && window.physicsRows) {
        var pr = window.physicsRows.add(i, s.physics);
        if (pr) pr.inFolder = !!s.inFolder;
        return;
      }
      if (s.script && typeof s.script === 'object' && window.scriptRows) {
        var sr = window.scriptRows.add(i, s.script);
        if (sr) sr.inFolder = !!s.inFolder;
        return;
      }
      if (s.matrix) {
        var m = addMatrix(i, s.latex || '', s.matrix);
        m.inFolder = !!s.inFolder;
        applyStyle(m, s);
        paintMatrix(m);
        loadTransform(m, s);
        return;
      }
      if (s.table) {
        var t = addTable(i, s.table.map(function (c) { return { header: c.header, cells: c.cells }; }));
        t.inFolder = !!s.inFolder;
        t.columns.forEach(function (c, ci) {
          applyStyle(c, s.table[ci] || {});
          paintColumn(c);
        });
        return;
      }
      var row = addRow(s.latex || '', i);
      row.inFolder = !!s.inFolder;
      applyStyle(row, s);
      if (s.slider && typeof s.slider.min === 'number') row.slider = s.slider;
      if (s.domain && s.domain.length === 2) row.domain = s.domain;
      loadTransform(row, s);
      if (typeof s.seeds === 'string') row.seeds = s.seeds;
      if (Array.isArray(s.derivs)) row.derivs = s.derivs.map(String);
      // A simulation saved while playing opens paused: it waits for Play.
      if (s.sim && typeof s.sim === 'object') row.sim = { playing: false, speed: +s.sim.speed || 1, end: +s.sim.end || undefined };
      if (Array.isArray(s.axes) && s.axes.length === 2) row.axes = s.axes.map(Number);
      if (s.section && typeof s.section === 'object') {
        row.section = {
          every: !!s.section.every,
          latex: String(s.section.latex || ''),
          points: String(s.section.points || '')
        };
      }
      if (Array.isArray(s.start)) row.start = [String(s.start[0] || ''), String(s.start[1] || '')];
      if (s.stats && typeof s.stats === 'object') row.stats = s.stats;
      if (s.generated) markGenerated(row);
      paintRow(row);
    }); });
    if (rows.length === 0) addRow('', 0);
    // Colors carry on after the last one used, as in Desmos.
    nextColor = rows.length;
    loading = false;
    renumber();
    // Focus typesets a shortened long list in full (seconds for thousands
    // of points), so the first row that isn't one takes it.
    var first = 0;
    while (first < rows.length - 1 && typeof rows[first].big === 'string') first++;
    if (typeof rows[first].big !== 'string') focusRow(first);
    sendRows();
  }

  // ---- 2D or 3D ----------------------------------------------------------------

  var modeButtons = document.querySelectorAll('#mode button');
  // '2d', '3d' or 'geometry' (true and false for 3D and 2D, as before).
  var currentMode = '2d';
  function showMode(mode) {
    if (mode === true) mode = '3d';
    else if (mode === false || !mode) mode = '2d';
    currentMode = mode;
    // The wrench menu shows a 3D graph's own settings.
    document.getElementById('settings-menu').classList.toggle('three', mode === '3d');
    modeButtons.forEach(function (b) {
      b.classList.toggle('on', b.dataset.mode === mode);
    });
    if (window.geometry) window.geometry.mode(mode);
    if (window.physics) window.physics.mode(mode);
  }
  modeButtons.forEach(function (b) {
    b.addEventListener('mousedown', function (e) { e.preventDefault(); });
    b.addEventListener('click', function () {
      var was = currentMode;
      if (was === b.dataset.mode) return;
      showMode(b.dataset.mode);
      send({ type: 'mode', mode: b.dataset.mode });
      // Physics starts with a problem row to draw into.
      if (b.dataset.mode === 'physics' && window.physicsRows) window.physicsRows.ensure();
      // Geometry starts as desmos.com/geometry does: plain paper, angles
      // in degrees. Leaving it brings the grid and axes back.
      if (b.dataset.mode === 'geometry') {
        changeSettings({ showGrid: false, showXAxis: false, showYAxis: false, degreeMode: true });
      } else if (was === 'geometry') {
        changeSettings({ showGrid: true, showXAxis: true, showYAxis: true });
      }
    });
  });

  // ---- Graph settings (the wrench menu) -------------------------------------

  // As Desmos names them in a graph's state. The engine keeps the real copy
  // and sends it back whenever a graph opens. The axis steps and the normal
  // distribution helper are this app's own: LaTeX, which may name sliders.
  var NORMAL_DEFAULTS = {
    on: false, mean: '0', sd: '1', sigmaLabels: true, yAuto: true,
    shade: false, shadeFrom: '-1', shadeTo: '1'
  };
  var graphSettings = {
    polarMode: false, showGrid: true, minorGridlines: true, showXAxis: true,
    showYAxis: true, xAxisNumbers: true, yAxisNumbers: true, degreeMode: false,
    xAxisScale: 'linear', yAxisScale: 'linear',
    showZAxis: true, zAxisNumbers: true, showBox: true, clipToBox: true, translucentSurfaces: false,
    xStep: '', yStep: '', xCenter: '', normal: Object.assign({}, NORMAL_DEFAULTS),
    complexLetters: null, allComplex: false, roundScriptData: false, extremeZoom: false,
    fractalQuality: 2, randomSeed: 0
  };
  var settingsMenu = document.getElementById('settings-menu');
  var normalBox = settingsMenu.querySelector('.normal');

  // The step fields, by the setting each holds: 'xStep', or 'normal.mean'.
  var stepFields = {};
  var settingSteps = false;
  function stepValue(g, key) {
    return key.indexOf('normal.') === 0 ? g.normal[key.slice(7)] : g[key];
  }
  settingsMenu.querySelectorAll('.step-field:not([data-bound])').forEach(function (el) {
    var key = el.dataset.axis || 'normal.' + el.dataset.normalField;
    var field = MQ.MathField(el, Object.assign({}, MATH_OPTIONS, {
      handlers: {
        edit: function () {
          if (settingSteps) return;
          var change = {};
          if (key.indexOf('normal.') === 0) {
            change.normal = Object.assign({}, graphSettings.normal);
            change.normal[key.slice(7)] = field.latex();
          } else {
            change[key] = field.latex();
          }
          changeSettings(change);
        },
        enter: function () { field.blur(); }
      }
    }));
    stepFields[key] = field;
  });
  MQ.StaticMath(settingsMenu.querySelector('.peak-math')).latex('\\frac{1}{\\sigma\\sqrt{2\\pi}}');

  // A 3D graph's range: what the box shows along each axis. Typing sets an
  // axis once both its ends are numbers, low below high; turning and
  // zooming the box fill them in.
  var boundFields = {};
  settingsMenu.querySelectorAll('[data-bound]').forEach(function (el) {
    var key = el.dataset.bound;
    var field = MQ.MathField(el, Object.assign({}, MATH_OPTIONS, {
      handlers: {
        edit: function () {
          if (settingBounds) return;
          var axis = key.charAt(0), bounds = {};
          bounds[axis + 'min'] = boundFields[axis + 'min'].latex();
          bounds[axis + 'max'] = boundFields[axis + 'max'].latex();
          send({ type: 'bounds3', bounds: bounds });
        },
        enter: function () { field.blur(); }
      }
    }));
    boundFields[key] = field;
  });
  var settingBounds = false;
  function showBounds(b) {
    settingBounds = true;
    Object.keys(boundFields).forEach(function (key) {
      var field = boundFields[key];
      if (typeof b[key] !== 'number' || field.el().classList.contains('mq-focused')) return;
      var text = String(Number(b[key].toPrecision(6)));
      if (/e/.test(text)) text = text.replace(/e\+?(-?\d+)/, '\\cdot10^{$1}');
      if (field.latex() !== text) field.latex(text);
    });
    settingBounds = false;
  }
  function setMenuOpen(open) {
    if (settingsMenu.classList.contains('open') === open) return;
    settingsMenu.classList.toggle('open', open);
    send({ type: 'settingsOpen', open: open });
  }
  var spinBox = settingsMenu.querySelector('.spin-box');
  var spinSpeed = settingsMenu.querySelector('.spin-speed');
  function sendSpin() {
    settingsMenu.querySelector('.spin-value').textContent = spinSpeed.value + '\u00d7';
    settingsMenu.querySelector('.spin-line').classList.toggle('off', !spinBox.checked);
    send({ type: 'spin', on: spinBox.checked, speed: Number(spinSpeed.value) });
  }
  settingsMenu.querySelector('.spin-line').classList.add('off');
  spinSpeed.addEventListener('input', function (e) { e.stopPropagation(); sendSpin(); });

  function showSettings(s) {
    Object.keys(graphSettings).forEach(function (k) {
      if (typeof s[k] === 'boolean') graphSettings[k] = s[k];
    });
    ['xStep', 'yStep', 'xCenter'].forEach(function (k) {
      graphSettings[k] = typeof s[k] === 'string' ? s[k] : '';
    });
    ['xAxisScale', 'yAxisScale'].forEach(function (k) {
      graphSettings[k] = s[k] === 'logarithmic' ? 'logarithmic' : 'linear';
    });
    graphSettings.normal = Object.assign({}, NORMAL_DEFAULTS, s.normal || {});
    graphSettings.complexLetters = typeof s.complexLetters === 'string' ? s.complexLetters : null;
    // Written only when on, so a graph without it has it off.
    graphSettings.roundScriptData = !!s.roundScriptData;
    graphSettings.extremeZoom = !!s.extremeZoom;
    // The ⚄ button's seed: kept, or re-randomizing sends the old one.
    graphSettings.randomSeed = typeof s.randomSeed === 'number' && s.randomSeed > 0 ? s.randomSeed : 0;
    graphSettings.fractalQuality = s.fractalQuality >= 1 && s.fractalQuality <= 4
      ? Math.round(s.fractalQuality) : 2;
    var g = graphSettings;
    // A graph that never chose its complex letters shows the last choice.
    var cx = complexChoice();
    var cxField = settingsMenu.querySelector('.complex-field');
    if (document.activeElement !== cxField) cxField.value = cx.letters;
    settingsMenu.querySelector('.complex-all').checked = cx.all;
    settingsMenu.querySelectorAll('[data-grid]').forEach(function (b) {
      b.classList.toggle('on', (b.dataset.grid === 'polar') === g.polarMode);
    });
    settingsMenu.querySelectorAll('[data-degrees]').forEach(function (b) {
      b.classList.toggle('on', (b.dataset.degrees === 'true') === g.degreeMode);
    });
    settingsMenu.querySelectorAll('[data-quality]').forEach(function (b) {
      b.classList.toggle('on', Number(b.dataset.quality) === g.fractalQuality);
    });
    // Linear or logarithmic per axis; the polar grid is always linear.
    settingsMenu.querySelectorAll('[data-axis-scale]').forEach(function (box) {
      var key = box.dataset.axisScale;
      box.classList.toggle('off', g.polarMode);
      box.title = g.polarMode ? 'The polar grid has linear axes'
        : 'How the ' + key.charAt(0) + ' axis is spaced';
      box.querySelectorAll('button').forEach(function (b) {
        b.classList.toggle('on', b.dataset.scale === g[key]);
      });
    });
    var xLog = g.xAxisScale === 'logarithmic' && !g.polarMode;
    var yLog = g.yAxisScale === 'logarithmic' && !g.polarMode;
    settingsMenu.querySelectorAll('input[data-set]').forEach(function (box) {
      box.checked = g[box.dataset.set];
    });
    settingsMenu.querySelectorAll('[data-set-choice]').forEach(function (box) {
      box.value = g[box.dataset.setChoice] || 'NONE';
    });
    settingsMenu.querySelectorAll('[data-set-text]').forEach(function (box) {
      if (document.activeElement !== box) box.value = g[box.dataset.setText] || '';
    });
    // A sub-option only matters while its parent is on.
    [['minorGridlines', 'showGrid'], ['xAxisNumbers', 'showXAxis'], ['yAxisNumbers', 'showYAxis'],
      ['zAxisNumbers', 'showZAxis'], ['showBox', 'clipToBox']]
      .forEach(function (p) {
        var box = settingsMenu.querySelector('input[data-set="' + p[0] + '"]');
        box.disabled = !g[p[1]];
        box.parentNode.classList.toggle('off', !g[p[1]]);
      });
    // The fields, unless one is being typed in: the engine's echo of an
    // earlier keystroke must not undo a later one.
    settingSteps = true;
    Object.keys(stepFields).forEach(function (key) {
      var field = stepFields[key];
      var value = stepValue(g, key) || '';
      if (field.latex() !== value && !field.el().classList.contains('mq-focused')) field.latex(value);
    });
    settingSteps = false;
    var n = g.normal;
    normalBox.classList.toggle('on', n.on);
    settingsMenu.querySelectorAll('input[data-normal]').forEach(function (box) {
      box.checked = !!n[box.dataset.normal];
    });
    settingsMenu.querySelectorAll('[data-labels]').forEach(function (b) {
      b.classList.toggle('on', (b.dataset.labels === 'sigma') === n.sigmaLabels);
    });
    // The helper sets the x step and centre, and the y step when auto.
    stepFields.xStep.el().parentNode.classList.toggle('covered', n.on);
    stepFields.xCenter.el().parentNode.classList.toggle('covered', n.on);
    stepFields.yStep.el().parentNode.classList.toggle('covered', n.on && n.yAuto);
    stepFields.xStep.el().parentNode.classList.toggle('logged', xLog);
    stepFields.xCenter.el().parentNode.classList.toggle('logged', xLog);
    stepFields.yStep.el().parentNode.classList.toggle('logged', yLog);
    settingsMenu.querySelector('.auto-note').style.display = n.yAuto ? '' : 'none';
    settingsMenu.querySelector('.shade-line').classList.toggle('off', !n.shade);
    settingsMenu.querySelector('.shade-note').style.display = n.shade ? '' : 'none';
  }
  // The letters Solve takes as complex: the graph's own, or else the last
  // choice made in any graph or document (z and w at first).
  function complexChoice() {
    if (typeof graphSettings.complexLetters === 'string') {
      return { letters: graphSettings.complexLetters, all: !!graphSettings.allComplex };
    }
    return window.complexDefault();
  }
  settingsMenu.querySelector('.complex-field').addEventListener('input', function (e) {
    var choice = { letters: e.target.value, all: settingsMenu.querySelector('.complex-all').checked };
    window.rememberComplex(choice);
    changeSettings({ complexLetters: choice.letters, allComplex: choice.all });
  });
  settingsMenu.querySelector('.complex-field').addEventListener('keydown', function (e) {
    e.stopPropagation();
    if (e.key === 'Enter' || e.key === 'Escape') e.target.blur();
  });
  settingsMenu.querySelector('.complex-all').addEventListener('change', function (e) {
    var choice = { letters: settingsMenu.querySelector('.complex-field').value, all: e.target.checked };
    window.rememberComplex(choice);
    changeSettings({ complexLetters: choice.letters, allComplex: choice.all });
    e.stopPropagation();
  });
  // Ctrl+Shift+B: a 3D graph's graphs cut off at the box, or running out
  // into the open world. Also called by the graph when it has the keyboard.
  // Whether there was a 3D graph to change.
  window.toggleClipToBox = function () {
    if (!settingsMenu.classList.contains('three')) return false;
    changeSettings({ clipToBox: !graphSettings.clipToBox });
    return true;
  };
  function changeSettings(change) {
    var next = Object.assign({}, graphSettings, change);
    showSettings(next);
    send({ type: 'settings', settings: Object.assign({}, graphSettings) });
  }
  // Once the remembered choice arrives, a graph without its own shows it.
  window.showComplexDefault = function () { showSettings(graphSettings); };
  function changeNormal(change) {
    changeSettings({ normal: Object.assign({}, graphSettings.normal, change) });
  }
  // Numbers in the menu: four significant figures.
  function shortNumber(v) {
    if (typeof v !== 'number' || !isFinite(v)) return '';
    return String(Number(v.toPrecision(4))).replace('-', '−');
  }
  // What the engine made of the fields: which are not numbers, the peak and
  // the shaded probability.
  function showAxes(r) {
    var errors = (r && r.errors) || [];
    Object.keys(stepFields).forEach(function (key) {
      var name = key.indexOf('normal.') === 0 ? key.slice(7) : key;
      stepFields[key].el().classList.toggle('bad', errors.indexOf(name) >= 0);
    });
    settingsMenu.querySelector('.peak-value').textContent =
      r && typeof r.peak === 'number' ? ' = ' + shortNumber(r.peak) : '';
    settingsMenu.querySelector('.shade-note').textContent =
      r && typeof r.probability === 'number' ? 'P = ' + shortNumber(r.probability) : '';
  }
  // The normal density as a row, with the helper's μ and σ.
  function normalCurveLatex() {
    var n = graphSettings.normal;
    var simple = function (t) {
      return /^([A-Za-z](_\{?[A-Za-z0-9]+\}?)?|\\[A-Za-z]+|\d+(\.\d+)?)$/.test(t);
    };
    var group = function (t) { return simple(t) ? t : '\\left(' + t + '\\right)'; };
    var m = group(n.mean || '0'), sd = group(n.sd || '1');
    var times = /^\d/.test(sd) ? '\\cdot ' : '';
    return 'y=\\frac{1}{' + sd + '\\sqrt{2\\pi}}e^{-\\frac{\\left(x-' + m + '\\right)^{2}}{2' +
      times + sd + '^{2}}}';
  }
  document.getElementById('settings-btn').addEventListener('mousedown', function (e) {
    e.stopPropagation();
    e.preventDefault();
    setMenuOpen(!settingsMenu.classList.contains('open'));
  });
  settingsMenu.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  settingsMenu.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b) return;
    if (b.dataset.facing) send({ type: 'facing', facing: b.dataset.facing });
    else if (b.dataset.zoom) send({ type: b.dataset.zoom });
    else if (b.dataset.grid) changeSettings({ polarMode: b.dataset.grid === 'polar', showGrid: true });
    else if (b.dataset.degrees) changeSettings({ degreeMode: b.dataset.degrees === 'true' });
    else if (b.dataset.quality) changeSettings({ fractalQuality: Number(b.dataset.quality) });
    else if (b.dataset.scale) {
      var box = b.closest('[data-axis-scale]');
      if (graphSettings.polarMode) return;
      var change = {};
      change[box.dataset.axisScale] = b.dataset.scale;
      changeSettings(change);
    }
    else if (b.dataset.labels) changeNormal({ sigmaLabels: b.dataset.labels === 'sigma' });
    else if (b.dataset.normalAction === 'fit') send({ type: 'fitNormal' });
    else if (b.dataset.normalAction === 'curve') {
      addRow(normalCurveLatex(), rows.length);
      sendRows();
    }
  });
  settingsMenu.addEventListener('change', function (e) {
    var box = e.target;
    if (box === spinBox || box === spinSpeed) {
      sendSpin();
      return;
    }
    if (!box.dataset) return;
    if (box.dataset.normal) {
      var change = {};
      change[box.dataset.normal] = box.checked;
      changeNormal(change);
      // Turning the helper on shows the whole bell.
      if (box.dataset.normal === 'on' && box.checked) send({ type: 'fitNormal' });
      return;
    }
    var change = {};
    // Axis arrows and labels, as Desmos's settings name them.
    if (box.dataset.setChoice || box.dataset.setText) {
      change[box.dataset.setChoice || box.dataset.setText] = box.value;
      changeSettings(change);
      return;
    }
    if (!box.dataset.set) return;
    change[box.dataset.set] = box.checked;
    changeSettings(change);
  });
  document.addEventListener('mousedown', function () { setMenuOpen(false); });
  showSettings(graphSettings);

  // ---- Graph tabs ------------------------------------------------------------
  // The engine keeps each tab's graph and says which tabs there are; the
  // panel keeps each tab's undo history while it isn't showing.
  var tabBar = document.getElementById('graph-tabs');
  var tabList = tabBar.querySelector('.tab-list');
  var tabHistories = {};
  var tabState = { tabs: [], active: null };
  var tabDragged = null;

  function tabSend(action, extra) {
    send(Object.assign({ type: 'tab', action: action }, extra || {}));
  }

  function drawTabs() {
    tabList.textContent = '';
    tabState.tabs.forEach(function (t, i) {
      var el = document.createElement('div');
      el.className = 'graph-tab' + (t.id === tabState.active ? ' on' : '') + (t.dirty ? ' dirty' : '');
      el.title = t.name + (t.dirty ? ' (not saved)' : '') + (i < 9 ? '  Ctrl+' + (i + 1) : '');
      el.draggable = true;
      var name = document.createElement('span');
      name.className = 'name';
      name.textContent = t.name;
      var close = document.createElement('button');
      close.className = 'close';
      close.title = 'Close tab (Ctrl+W)';
      close.innerHTML = '&times;';
      close.addEventListener('click', function (e) {
        e.stopPropagation();
        tabSend('close', { id: t.id });
      });
      el.appendChild(name);
      el.appendChild(close);
      el.addEventListener('mousedown', function (e) {
        if (e.button === 0 && t.id !== tabState.active && !e.target.closest('.close')) tabSend('switch', { id: t.id });
      });
      // Middle-click closes, as in a browser.
      el.addEventListener('auxclick', function (e) {
        if (e.button === 1) { e.preventDefault(); tabSend('close', { id: t.id }); }
      });
      el.addEventListener('dragstart', function (e) {
        tabDragged = t.id;
        e.dataTransfer.effectAllowed = 'move';
        try { e.dataTransfer.setData('text/plain', t.name); } catch (err) { /* optional */ }
      });
      el.addEventListener('dragover', function (e) {
        if (tabDragged == null) return;
        e.preventDefault();
        var r = el.getBoundingClientRect();
        el.classList.toggle('drop-before', e.clientX < r.left + r.width / 2);
        el.classList.toggle('drop-after', e.clientX >= r.left + r.width / 2);
      });
      el.addEventListener('dragleave', function () { el.classList.remove('drop-before', 'drop-after'); });
      el.addEventListener('drop', function (e) {
        e.preventDefault();
        var after = el.classList.contains('drop-after');
        el.classList.remove('drop-before', 'drop-after');
        if (tabDragged == null || tabDragged === t.id) return;
        var from = -1;
        tabState.tabs.forEach(function (x, j) { if (x.id === tabDragged) from = j; });
        var to = i + (after ? 1 : 0);
        if (from < to) to -= 1;
        tabSend('move', { id: tabDragged, to: to });
      });
      el.addEventListener('dragend', function () { tabDragged = null; });
      tabList.appendChild(el);
    });
    var on = tabList.querySelector('.graph-tab.on');
    if (on) on.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }

  // Menus that open from the top bar sit just below it, however tall the
  // bars above it and its own wrapping make it.
  var topbarEl = document.getElementById('topbar');
  function placeMenus() {
    var bottom = topbarEl.getBoundingClientRect().bottom;
    if (bottom > 0) document.documentElement.style.setProperty('--nav-h', Math.max(0, bottom - 44) + 'px');
  }
  if (window.ResizeObserver) new ResizeObserver(placeMenus).observe(topbarEl);
  window.addEventListener('resize', placeMenus);
  placeMenus();

  tabBar.querySelector('.tab-new').addEventListener('click', function () { tabSend('new'); });
  // Double-click on the empty part of the bar opens a tab too.
  tabList.addEventListener('dblclick', function (e) {
    if (e.target === tabList) tabSend('new');
  });
  // The wheel scrolls a long bar sideways.
  tabList.addEventListener('wheel', function (e) {
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      tabList.scrollLeft += e.deltaY;
      e.preventDefault();
    }
  }, { passive: false });

  // Ctrl+T, Ctrl+W, Ctrl+Tab, Ctrl+Shift+Tab and Ctrl+1..9, as in a browser.
  document.addEventListener('keydown', function (e) {
    if (document.body.classList.contains('doc-view')) return;
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    var k = e.key.toLowerCase();
    var msg = null;
    if (e.key === 'Tab' && e.ctrlKey) msg = [e.shiftKey ? 'previous' : 'next'];
    else if (e.shiftKey) return;
    else if (k === 't') msg = ['new'];
    else if (k === 'w') msg = ['close'];
    else if (/^[1-9]$/.test(e.key)) msg = ['number', { n: Number(e.key) }];
    if (!msg) return;
    e.preventDefault();
    e.stopPropagation();
    tabSend(msg[0], msg[1]);
  }, true);

  if (window.palette) {
    window.palette.register([
      { id: 'tab-new', title: 'New graph tab', keys: 'Ctrl+T', keywords: 'tab graph open another blank',
        view: 'any', run: function () { tabSend('new'); } },
      { id: 'tab-close', title: 'Close graph tab', keys: 'Ctrl+W', keywords: 'tab graph close',
        view: 'graph', run: function () { tabSend('close'); } },
      { id: 'tab-next', title: 'Next graph tab', keys: 'Ctrl+Tab', keywords: 'tab graph switch',
        view: 'graph', when: function () { return tabState.tabs.length > 1; }, run: function () { tabSend('next'); } }
    ]);
    // Each open tab, to jump to from anywhere.
    window.palette.source(function () {
      return tabState.tabs.map(function (t, i) {
        return {
          id: 'tab-go-' + t.id, title: 'Graph tab: ' + t.name, group: 'Command',
          detail: t.id === tabState.active ? 'showing' : (t.dirty ? 'not saved' : ''),
          keys: i < 9 ? 'Ctrl+' + (i + 1) : '', keywords: 'tab graph switch go',
          view: 'any', run: function () { tabSend('switch', { id: t.id }); }
        };
      });
    });
  }

  // The view buttons above the tabs: every part of the app from the graph.
  document.querySelectorAll('#graph-views button').forEach(function (b) {
    b.addEventListener('click', function () {
      var v = b.dataset.view;
      if (v === 'daily') { if (window.daily) window.daily.open(); }
      else if (v === 'practice') { if (window.practice) window.practice.open(); }
      else if (v === 'doc') { if (window.doc) window.doc.show(true); }
    });
  });

  // Called by Rust through evaluate_script.
  window.engine = {
    // The graph tabs: [{ id, name, dirty }] and which one shows.
    tabs: function (info) {
      tabState = { tabs: info.tabs || [], active: info.active };
      tabBar.classList.toggle('single', tabState.tabs.length < 2);
      drawTabs();
    },
    // The tab showing is about to be put aside: keep its undo history.
    parkHistory: function (id) {
      tabHistories[id] = { history: history, at: historyAt };
      forgetHistory();
    },
    // A tab's graph is back: its rows, and the history it left with.
    loadTab: function (saved, id) {
      forgetHistory();
      loadRows(saved);
      var h = tabHistories[id];
      delete tabHistories[id];
      if (h && h.history.length) {
        history = h.history;
        historyAt = h.at;
        lastChange = 0;
        showUndoState();
      }
    },
    dropHistory: function (id) { delete tabHistories[id]; },

    // The wrench menu's settings, from a graph opened or a graph block.
    settings: showSettings,
    // What the wrench menu's axis fields came to, after every update.
    axes: showAxes,
    // The graph became 2D or 3D, from the switch, a file or a new graph.
    mode: showMode,
    // The 3D box's range, for the wrench menu's fields while it is open.
    bounds3: showBounds,
    // While desmos.com is asked for a pasted link.
    fetching: function (on) {
      toast.textContent = 'Getting the graph from desmos.com\u2026';
      toast.classList.toggle('open', on);
    },
    // A graph opened from a file starts a fresh history.
    load: function (saved) {
      forgetHistory();
      loadRows(saved);
    },
    // A document's graph block is open (its document's title), or null
    // once it is back in the document.
    blockMode: function (title) {
      var bar = document.getElementById('block-bar');
      bar.hidden = title == null;
      if (title != null) bar.querySelector('b').textContent = title;
    },
    // The graph for Desmos, after Export to Desmos in the menu.
    exported: showExport,
    // ☰ → My graphs: the graph files the engine knows of.
    graphs: function (info) {
      graphItems = { items: info.items || [], current: info.current || null };
      if (drawerOpen()) renderGraphs();
    },
    // ☰ → Delete graph: ask first, then the engine deletes it.
    confirmDelete: confirmGraphDelete,
    deleted: function (info) {
      showToast('Deleted \u201c' + info.name + '\u201d. It is in the ' + binName() + '.');
    },
    info: function (adapter) {
      document.getElementById('engine').textContent = 'Graph engine: ' + adapter;
    },
    stats: function (sceneMs, frameMs, vertices, updateMs) {
      document.getElementById('frame').textContent =
        'Last frame: ' + frameMs.toFixed(2) + ' ms (scene ' + sceneMs.toFixed(2) + ' ms, ' +
        vertices.toLocaleString() + ' vertices)' +
        (updateMs != null ? ', last edit: ' + updateMs.toFixed(2) + ' ms' : '');
    },
    analysis: function (results) {
      var byId = {};
      results.forEach(function (r) { byId[r.id] = r; });
      if (ticker) showTickerResult(byId[ticker.id]);
      rows.forEach(function (row) {
        var r = byId[row.id];
        if (!r || row.kind === 'note' || row.kind === 'script' || row.kind === 'folder') return;
        if (row.kind === 'table') showTableResult(row, r);
        else if (row.kind === 'matrix') showMatrixResult(row, r);
        else showResult(row, r);
      });
    },
    // Clicking a curve on the graph selects its row; clicking empty paper
    // selects nothing, as in Desmos.
    select: function (id) {
      var row = rows.filter(function (r) { return r.id === id; })[0] || null;
      selectedId = id;
      setActive(row);
      if (row) row.el.scrollIntoView({ block: 'nearest' });
      else if (document.activeElement) document.activeElement.blur();
    },
    // Dragging a point on the graph moves the sliders it is made of.
    setSliders: function (pairs) {
      pairs.forEach(function (p) {
        var row = rows.filter(function (r) { return r.id === p[0]; })[0];
        if (!row || row.kind) return;
        row.playPos = null;
        setSlider(row, p[1], true);
      });
    },
    // The correct step for a wrong step row, after Show correct step.
    fixed: fixed,
    // The working for a row, after its Solve button was pressed.
    solved: function (r) {
      var row = rows.filter(function (x) { return x.id === r.id; })[0];
      if (row && !row.kind && row.solveLatex != null) showSteps(row, r);
    },
    // Dragging a differential equation's initial point on the graph
    // rewrites its initial points.
    setSeeds: function (id, latex) {
      var row = rows.filter(function (r) { return r.id === id; })[0];
      if (!row || row.kind || !row.seedsField) return;
      row.seeds = latex;
      row.settingSeeds = true;
      row.seedsField.latex(latex);
      row.settingSeeds = false;
      sendRows();
    },
    // For ui/qol.js: adds a row under the active one (or at the end) and
    // returns its id.
    addRow: function (latex) {
      var at = activeIndex();
      var row = addRowAfter(at >= 0 ? rows[at] : null, latex);
      return row && row.id;
    },
    // For ui/qol.js: shows working kept from an earlier Solve under row
    // `id`, without solving again.
    showSolved: function (id, r) {
      var row = rows.filter(function (x) { return x.id === id; })[0];
      if (!row || row.kind) return;
      row.solveLatex = row.field.latex();
      row.solveOp = r.op || null;
      row.el.classList.add('has-steps');
      var copy = {};
      for (var k in r) copy[k] = r[k];
      copy.id = id;
      showSteps(row, copy);
    },
    // Used by the smoke test: adds a slider and plays it.
    demo: function () {
      var at = rows.length;
      addRow('a=1', at);
      addRow('y=a\\cos\\left(x\\right)', at + 1);
      sendRows();
      togglePlay(rows[at]);
    }
  };

  // The divider on the list's right edge. The window owns the width (it
  // clamps it and remembers it across starts) and moves the panel and the
  // graph; the list follows the pointer at once so dragging feels direct.
  var LIST_DEFAULT = 380, LIST_MIN = 250;
  var listMax = Infinity;
  var divider = document.createElement('div');
  divider.id = 'list-divider';
  divider.title = 'Drag to resize the expression list (double-click to reset)';
  document.body.appendChild(divider);
  function clampListWidth(w) {
    return Math.round(Math.max(LIST_MIN, Math.min(listMax, w)));
  }
  function showListWidth(w) {
    document.documentElement.style.setProperty('--list-w', w + 'px');
  }
  function setListWidth(w, max) {
    if (max) listMax = Math.max(LIST_MIN, max);
    if (!divider.classList.contains('dragging')) showListWidth(w);
  }
  var dragFrom = null, dragLast = null;
  divider.addEventListener('pointerdown', function (e) {
    if (e.button !== 0) return;
    e.preventDefault();
    divider.setPointerCapture(e.pointerId);
    var current = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--list-w')) || LIST_DEFAULT;
    dragFrom = { x: e.clientX, w: current };
    dragLast = current;
    divider.classList.add('dragging');
    document.body.classList.add('list-resizing');
  });
  divider.addEventListener('pointermove', function (e) {
    if (!dragFrom) return;
    var w = clampListWidth(dragFrom.w + e.clientX - dragFrom.x);
    if (w === dragLast) return;
    dragLast = w;
    showListWidth(w);
    send({ type: 'listWidth', width: w });
  });
  // Not endDrag: a second function of that name in this scope would
  // replace the row drag's, and a dragged row would never let go.
  function endListResize() {
    if (!dragFrom) return;
    dragFrom = null;
    divider.classList.remove('dragging');
    document.body.classList.remove('list-resizing');
    showListWidth(dragLast);
    send({ type: 'listWidth', width: dragLast, done: true });
  }
  divider.addEventListener('pointerup', endListResize);
  divider.addEventListener('pointercancel', endListResize);
  divider.addEventListener('lostpointercapture', endListResize);
  divider.addEventListener('dblclick', function () {
    var w = clampListWidth(LIST_DEFAULT);
    dragLast = w;
    showListWidth(w);
    send({ type: 'listWidth', width: w, done: true });
  });

  // Formulas shown but not edited (values, steps, the reference panel)
  // write the app's own operator names (div, curl, taylor …) upright too,
  // as the rows do.
  MQ.config({ autoOperatorNames: MATH_OPTIONS.autoOperatorNames });

  // The document view (doc.js) types with the same editor settings.
  window.panel = {
    mathOptions: MATH_OPTIONS, absBars: absBars, send: send, currentField: currentField,
    setListWidth: setListWidth,
    // For the geometry tools (geometry.js).
    rows: function () { return rows; }, addRow: addRow, sendRows: sendRows,
    focusRow: focusRow, indexOf: indexOf, formatNumber: formatNumber,
    // For Python script rows (script.js).
    list: list, newId: function () { return nextId++; }, renumber: renumber,
    removeRow: removeRow, setActive: setActive, leaveDown: leaveDown,
    applyStyle: applyStyle, paintRow: paintRow, markGenerated: markGenerated,
    isLoading: function () { return loading; },
    mode: function () { return currentMode; },
    // For the command palette (palette.js).
    functionReference: FUNCTION_REFERENCE, openHelp: openHelp
  };
  document.getElementById('block-done').addEventListener('click', function () {
    if (window.doc) window.doc.show(true);
  });

  addRow('y=\\sin\\left(x\\right)', 0);
  // The empty row after it comes from keepEmptyLastRow.
  keepEmptyLastRow();
  focusRow(0);
  // Rows first, so a graph the engine loads on 'ready' replaces them. History
  // starts from here, not from the rows being built.
  forgetHistory();
  sendRows();
  // Ready once every script on the page has run: the engine answers by
  // loading the last session, and rows such as Python scripts need their
  // own script (loaded after this one) to come back.
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', function () { send({ type: 'ready' }); });
  } else {
    send({ type: 'ready' });
  }
})();
