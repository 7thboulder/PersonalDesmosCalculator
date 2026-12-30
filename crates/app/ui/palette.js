// The command palette (Ctrl+Shift+P, or Ctrl+K): one search box for every
// command, setting and symbol in the app. Type a few letters, pick with the
// arrow keys and Enter, or click.
//
// Other scripts add their own entries. This file loads before them, so
// window.palette is always there:
//
//   window.palette.register({
//     id: 'pde-sim',                    // unique; a second register replaces it
//     title: 'Simulate a PDE',          // what the list shows and searches first
//     group: 'Command',                 // Command, Setting, Symbol, Function, Reference…
//     detail: 'Heat or waves from any start',   // optional grey text
//     keywords: 'heat wave live',       // optional extra search words
//     keys: 'Ctrl+Alt+H',               // optional shortcut, shown on the right
//     view: 'graph',                    // 'graph', 'doc' or 'any' (default)
//     when: function () { return true; },       // optional: listed only while true
//     state: function () { return 'On'; },      // optional: a setting's value
//     run: function (ctx) { ... }       // ctx.field() is the math field typed in
//   });                                 // last; ctx.insert(latex) types there
//
// register takes an array too. window.palette.source(fn) adds a function
// called each time the palette opens, returning a list of entries, for
// lists that change (such as the typing shortcuts).
(function () {
  'use strict';

  var MQ = MathQuill.getInterface(2);
  var MAC = !!window.GRAPHCALC_MAC;
  var LIMIT = 60;

  var registered = [];
  var byId = {};
  var sources = [];

  function register(entry) {
    if (Array.isArray(entry)) { entry.forEach(register); return; }
    if (!entry || !entry.title || typeof entry.run !== 'function') return;
    var id = entry.id || entry.title;
    entry.id = id;
    if (byId[id]) registered.splice(registered.indexOf(byId[id]), 1);
    byId[id] = entry;
    registered.push(entry);
  }

  function source(fn) {
    if (typeof fn === 'function') sources.push(fn);
  }

  // ---- Where things are ------------------------------------------------------

  function docView() { return document.body.classList.contains('doc-view'); }
  function dailyView() { return document.body.classList.contains('daily-view'); }
  function view() { return docView() ? 'doc' : 'graph'; }
  function $(sel) { return document.querySelector(sel); }
  function $$(sel) { return Array.prototype.slice.call(document.querySelectorAll(sel)); }
  function graphMode() { return window.panel && window.panel.mode ? window.panel.mode() : '2d'; }

  // The math field typed in last, in the graph list and in the document.
  var lastGraph = null, lastDoc = null;
  document.addEventListener('focusin', function (e) {
    var f = e.target.closest && e.target.closest('.mq-editable-field');
    if (!f || f.closest('#palette, #reference, #settings-menu')) return;
    if (f.closest('#doc')) lastDoc = f; else if (f.closest('#list')) lastGraph = f;
  }, true);

  function targetField() {
    var el = docView() ? lastDoc : lastGraph;
    if (el && document.body.contains(el)) return MQ(el);
    if (!docView() && window.panel && window.panel.currentField) return window.panel.currentField();
    return null;
  }

  // Types LaTeX at the cursor of the field typed in last. A template's
  // empty boxes (from the typing shortcuts) work as when it is typed.
  function insert(latex, how) {
    var mf = targetField();
    if (!mf) return false;
    mf.focus();
    var sc = window.shortcuts;
    if (how && how.block) {
      if (sc) sc.expand(mf, mf.el(), '', how.block);
    } else if (how && how.cmd) {
      mf.cmd(how.cmd);
    } else if (sc && sc.SLOT && latex.indexOf(sc.SLOT) >= 0) {
      sc.expand(mf, mf.el(), latex);
    } else {
      mf.write(latex);
    }
    return true;
  }

  // A shortcut pressed as if from the keyboard, where the focus is, so the
  // app's own handler does what the keys do.
  function press(keys) {
    var parts = keys.split('+');
    var key = parts.pop();
    var mods = {};
    parts.forEach(function (p) { mods[p.toLowerCase()] = true; });
    var k = key.length === 1 ? (mods.shift ? key.toUpperCase() : key.toLowerCase()) : key;
    var code = /^[A-Za-z]$/.test(key) ? 'Key' + key.toUpperCase()
      : /^[0-9]$/.test(key) ? 'Digit' + key : key === '/' ? 'Slash' : key;
    var target = document.activeElement || document.body;
    target.dispatchEvent(new KeyboardEvent('keydown', {
      key: k, code: code, bubbles: true, cancelable: true,
      ctrlKey: !!mods.ctrl, altKey: !!mods.alt, shiftKey: !!mods.shift, metaKey: false
    }));
  }

  function click(sel) {
    var el = typeof sel === 'string' ? $(sel) : sel;
    if (el) el.click();
    return !!el;
  }
  // For buttons that act on mousedown (menus that toggle open).
  function mousedown(sel) {
    var el = typeof sel === 'string' ? $(sel) : sel;
    if (el) el.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 }));
    return !!el;
  }
  // The copy of a button that shows in this view (some sit in both bars).
  function visibleOne(sel) {
    var all = $$(sel);
    return all.filter(function (b) { return b.offsetParent !== null; })[0] || all[0];
  }

  function label(el) {
    var t = (el.textContent || '').replace(/\s+/g, ' ').trim();
    return t;
  }

  // ---- Built-in commands -----------------------------------------------------

  function cmd(id, title, run, more) {
    var e = { id: id, title: title, group: 'Command', run: run };
    if (more) Object.keys(more).forEach(function (k) { e[k] = more[k]; });
    return e;
  }
  function keyCmd(id, title, keys, more) {
    var e = cmd(id, title, function () { press(keys); }, more);
    e.keys = keys;
    return e;
  }
  var G = { view: 'graph' };
  function g(more) { return Object.assign({ view: 'graph' }, more || {}); }
  function d(more) { return Object.assign({ view: 'doc' }, more || {}); }

  register([
    // Adding to the graph
    keyCmd('add-expression', 'Add an expression', 'Ctrl+Alt+X', g({ keywords: 'new row line equation' })),
    keyCmd('add-table', 'Add a table', 'Ctrl+Alt+T', g({ keywords: 'new data points' })),
    keyCmd('add-note', 'Add a note', 'Ctrl+Alt+O', g({ keywords: 'text comment' })),
    cmd('add-folder', 'Add a folder', function () { click('#add-menu [data-add="folder"]'); }, G),
    cmd('add-matrix', 'Add a matrix', function () { click('#add-menu [data-add="matrix"]'); }, G),
    cmd('add-ticker', 'Add a ticker', function () { click('#add-menu [data-add="ticker"]'); }, g({ keywords: 'timer animation actions' })),
    cmd('add-script', 'Add a Python script', function () { click('#add-menu [data-add="script"]'); }, g({ keywords: 'py numpy scipy code' })),
    keyCmd('delete-row', 'Delete the current expression', 'Ctrl+Shift+D', g({ keywords: 'remove row' })),
    keyCmd('focus-list', 'Go to the expression list', 'Ctrl+Alt+E', g({ keywords: 'focus rows' })),
    keyCmd('solve-row', 'Solve the current expression', 'Ctrl+Alt+S', g({ keywords: 'simplify factor differentiate integrate steps working cas' })),
    keyCmd('analyze-row', 'Curve analysis of the current expression', 'Ctrl+Alt+A', g({ keywords: 'domain range intercepts extrema maximum minimum concavity inflection asymptotes tangents analyze' })),
        keyCmd('keypad', 'Show or hide the keypad', 'Ctrl+Alt+K', g({ keywords: 'keyboard buttons' })),
    cmd('undo', 'Undo', function () { click('#undo'); }, g({ keys: 'Ctrl+Z', when: function () { return !$('#undo').disabled; } })),
    cmd('redo', 'Redo', function () { click('#redo'); }, g({ keys: 'Ctrl+Y', when: function () { return !$('#redo').disabled; } })),
    // Modes
    cmd('mode-2d', 'Graph in 2D', function () { click('#mode [data-mode="2d"]'); }, g({ keywords: 'flat plane', when: function () { return graphMode() !== '2d'; } })),
    cmd('mode-3d', 'Graph in 3D', function () { click('#mode [data-mode="3d"]'); }, g({ keywords: 'surface space', when: function () { return graphMode() !== '3d'; } })),
    cmd('mode-geo', 'Geometry mode', function () { click('#mode [data-mode="geometry"]'); }, g({ keywords: 'constructions compass ruler geo', when: function () { return graphMode() !== 'geometry'; } })),
    // Files
    cmd('my-graphs', 'My graphs', function () { mousedown('#menu'); }, g({ keywords: 'files list drawer open recent' })),
    cmd('new-graph', 'New blank graph', function () { click('#file-menu [data-file="new"]'); }, g({ keywords: 'file clear' })),
    cmd('open-graph', 'Open a graph…', function () { click('#file-menu [data-file="open"]'); }, g({ keys: 'Ctrl+O', keywords: 'file load' })),
    cmd('save-graph', 'Save', function () { click('#file-menu [data-file="save"]'); }, g({ keys: 'Ctrl+S', keywords: 'file' })),
    cmd('save-graph-as', 'Save as…', function () { click('#file-menu [data-file="saveAs"]'); }, g({ keys: 'Ctrl+Shift+S', keywords: 'file copy' })),
    cmd('delete-graph', 'Delete this graph…', function () { click('#file-menu [data-file="deleteGraph"]'); }, g({ keywords: 'file trash remove' })),
    cmd('import-desmos', 'Import from Desmos…', function () { click('#file-menu [data-file="import"]'); }, g({ keywords: 'paste link desmos.com state' })),
    cmd('open-csv', 'Open a CSV as a table…', function () { click('#file-menu [data-file="csv"]'); }, g({ keywords: 'data spreadsheet file' })),
    cmd('export-desmos', 'Export to Desmos…', function () { click('#file-menu [data-file="exportDesmos"]'); }, g({ keywords: 'desmos.com copy state' })),
    cmd('graph-settings', 'Graph settings (wrench menu)', function () { mousedown('#settings-btn'); }, g({ keywords: 'grid axes options' })),
    // Help
    cmd('help-keys', 'Keyboard shortcuts', function () { openHelp('keys'); }, g({ keys: 'Ctrl+/', keywords: 'help keys' })),
    cmd('help-functions', 'Function list', function () { openHelp('functions'); }, g({ keywords: 'help functions reference examples' })),
    cmd('help-units', 'Units and constants', function () { openHelp('units'); }, g({ keywords: 'help units physics constants' })),
    cmd('reference', 'Reference panel', function () { if (window.reference) window.reference.show(!window.reference.isOpen()); },
      { keys: 'Ctrl+Alt+R', keywords: 'formulas identities derivatives integrals' }),
    cmd('updates', 'Updates', function () { mousedown(visibleOne('.update-toggle')); }, { keywords: 'version build install new' }),
    cmd('check-updates', 'Check for updates now', function () {
      mousedown(visibleOne('.update-toggle'));
      var b = $('#update-menu [data-up="check"]');
      if (b) b.click();
    }, { keywords: 'version build install new' }),
    // Views
    cmd('view-doc', 'Math document', function () { if (window.doc) window.doc.show(true); },
      g({ keys: 'Ctrl+Alt+D', keywords: 'document notes view' })),
    cmd('view-graph', 'Graphing calculator', function () { if (window.doc) window.doc.show(false); },
      { keys: 'Ctrl+Alt+G', keywords: 'graph view', when: function () { return docView(); } }),
    cmd('view-daily', 'Daily problems', function () { if (window.daily) window.daily.open(); },
      { keywords: 'dailyintegral practice integrals derivatives', when: function () { return !dailyView(); } }),
    cmd('daily-fetch', 'Fetch today\u2019s daily problems', function () {
      if (window.daily) window.daily.open();
      click('#daily-fetch');
    }, { keywords: 'dailyintegral download' }),
    // Documents
    cmd('doc-new', 'New document', function () { click('#doc-new'); }, d({ keys: 'Ctrl+N' })),
    cmd('doc-open', 'Open a document…', function () { click('#doc-open'); }, d({ keys: 'Ctrl+O', keywords: 'file load' })),
    keyCmd('doc-save', 'Save', 'Ctrl+S', d({ keywords: 'file document' })),
    cmd('doc-save-as', 'Save as…', function () { click('#doc-save-as'); }, d({ keys: 'Ctrl+Shift+S', keywords: 'file copy' })),
    cmd('doc-delete', 'Delete this document…', function () { click('#doc-delete'); }, d({ keywords: 'trash remove file' })),
    cmd('doc-side', 'Show or hide the documents list', function () { click('#doc-side-toggle'); }, d({ keywords: 'sidebar files' })),
    cmd('doc-check', 'Check steps', function () { click('#doc-check'); }, d({ keys: 'F9', keywords: 'verify working proof each step follows' })),
    keyCmd('doc-live', 'Make this line live (or not)', 'Ctrl+L', d({ keywords: 'definition use in solve' })),
    keyCmd('doc-live-group', 'Make this group of lines live (or not)', 'Ctrl+Shift+L', d({ keywords: 'definition' })),
    keyCmd('doc-solve', 'Solve this line', 'Ctrl+Alt+S', d({ keywords: 'simplify factor differentiate integrate steps working' })),
    keyCmd('doc-analyze', 'Curve analysis of this line', 'Ctrl+Alt+A', d({ keywords: 'domain range intercepts extrema concavity inflection asymptotes analyze' })),
        keyCmd('doc-graph', 'Graph this line', 'Ctrl+Shift+G', d({ keywords: 'plot' })),
    keyCmd('doc-problem', 'Insert a daily problem', 'Ctrl+Alt+P', d({ keywords: 'dailyintegral' })),
    cmd('doc-pdf', 'Export as PDF…', function () { click('#doc-pdf-btn'); }, d({ keys: 'Ctrl+P', keywords: 'print save' })),
    cmd('doc-copy-latex', 'Copy the document as LaTeX', function () { mousedown('#doc-copy-menu [data-as="latex"]'); }, d({ keywords: 'tex export clipboard' })),
    cmd('doc-copy-text', 'Copy the document as plain text', function () { mousedown('#doc-copy-menu [data-as="text"]'); }, d({ keywords: 'unicode export clipboard' })),
    cmd('doc-shortcuts', 'Typing shortcuts…', function () { click('#doc-shortcuts-btn'); }, d({ keywords: 'triggers templates make edit' })),
    cmd('doc-complex', 'Complex letters in Solve', function () { mousedown('#doc-complex-btn'); }, d({ keywords: 'complex numbers z w' })),
    cmd('doc-help', 'Document keys', function () { click('#doc-help'); }, d({ keys: 'Ctrl+/', keywords: 'help shortcuts' })),
    cmd('doc-undo', 'Undo', function () { click('#doc-undo'); }, d({ keys: 'Ctrl+Z', when: function () { return !$('#doc-undo').disabled; } })),
    cmd('doc-redo', 'Redo', function () { click('#doc-redo'); }, d({ keys: 'Ctrl+Y', when: function () { return !$('#doc-redo').disabled; } }))
  ]);

  function openHelp(tab) {
    if (window.panel && window.panel.openHelp) { window.panel.openHelp(tab); return; }
    mousedown('#help');
  }

  // The tools in the + menu: calculus tools and fractals.
  source(function () {
    var out = [];
    $$('#calc-tools [data-tool]').forEach(function (b) {
      out.push({ id: 'calc-' + b.dataset.tool, title: label(b), detail: 'Calculus tool', group: 'Command',
        keywords: 'add calculus tool', view: 'graph', run: function () { b.click(); } });
    });
    $$('#prob-tools [data-tool]').forEach(function (b) {
      out.push({ id: 'prob-' + b.dataset.tool, title: label(b), detail: 'Probability simulation', group: 'Command',
        keywords: 'add probability simulation random walk markov chain central limit theorem clt animate',
        view: 'graph', run: function () { b.click(); } });
    });
    $$('#chaos-tools [data-tool]').forEach(function (b) {
      out.push({ id: 'chaos-' + b.dataset.tool, title: label(b), detail: 'Chaos tool', group: 'Command',
        keywords: 'add chaos dynamics attractor map', view: 'graph', run: function () { b.click(); } });
    });
    $$('#optics-tools [data-tool]').forEach(function (b) {
      out.push({ id: 'optics-' + b.dataset.tool, title: label(b), detail: 'Optics', group: 'Command',
        keywords: 'add optics light ray lens mirror wave interference physics', view: 'graph', run: function () { b.click(); } });
    });
        $$('#fractal-tools [data-tool]').forEach(function (b) {
      out.push({ id: 'fractal-' + b.dataset.tool, title: label(b), detail: 'Fractal', group: 'Command',
        keywords: 'add fractal', view: 'graph', run: function () { b.click(); } });
    });
    return out;
  });

  // Geometry tools, while the graph is in geometry mode.
  source(function () {
    var geo = window.geometry;
    if (!geo || !geo.tools || !geo.pick || graphMode() !== 'geometry') return [];
    var out = [];
    geo.tools.forEach(function (grp) {
      grp.tools.forEach(function (t) {
        out.push({ id: 'geo-' + t.id, title: t.name, detail: 'Geometry tool', group: 'Command',
          keywords: 'geometry tool ' + grp.label, view: 'graph', run: function () { geo.pick(t.id); } });
      });
    });
    return out;
  });

  // ---- Settings, read from the menus that hold them ---------------------------

  // Whether a wrench-menu item applies to this graph (2D or 3D only).
  function settingShown(el) {
    var three = $('#settings-menu').classList.contains('three');
    if (el.closest('.three-only') && !three) return false;
    if (el.closest('.flat-only') && three) return false;
    return true;
  }

  function checkboxSetting(id, title, box, more) {
    return Object.assign({
      id: id, title: title, group: 'Setting', view: 'graph',
      state: function () { return box.checked ? 'On' : 'Off'; },
      when: function () { return !box.disabled && settingShown(box); },
      run: function () { box.click(); }
    }, more || {});
  }

  // A row of buttons where one is chosen, such as Radians | Degrees.
  function choiceSettings(prefix, name, buttons, more) {
    return buttons.map(function (b) {
      var text = label(b) || b.title;
      return Object.assign({
        id: prefix + ':' + text, title: name + ': ' + text, group: 'Setting', view: 'graph',
        detail: b.title && b.title !== text ? b.title : '',
        state: function () { return b.classList.contains('on') ? 'Current' : ''; },
        when: function () { return settingShown(b); },
        run: function () { b.click(); }
      }, more || {});
    });
  }

  var AXIS_NAMES = {
    showGrid: 'Grid', minorGridlines: 'Minor gridlines', showXAxis: 'X-axis', xAxisNumbers: 'X-axis numbers',
    showYAxis: 'Y-axis', yAxisNumbers: 'Y-axis numbers', showZAxis: 'Z-axis', zAxisNumbers: 'Z-axis numbers',
    clipToBox: 'Clip to box', showBox: 'Box', translucentSurfaces: 'Translucent surfaces',
    extremeZoom: 'Extreme zoom (fractals)', roundScriptData: 'Round Python script data'
  };

  source(function () {
    var menu = $('#settings-menu');
    if (!menu) return [];
    var out = [];
    menu.querySelectorAll('input[type="checkbox"][data-set]').forEach(function (box) {
      var key = box.dataset.set;
      out.push(checkboxSetting('set-' + key, AXIS_NAMES[key] || label(box.parentNode), box, {
        keys: key === 'clipToBox' ? 'Ctrl+Shift+B' : undefined,
        detail: box.parentNode.title || '', keywords: 'show hide toggle ' + key
      }));
    });
    menu.querySelectorAll('input[type="checkbox"][data-normal]').forEach(function (box) {
      var t = label(box.parentNode);
      out.push(checkboxSetting('normal-' + box.dataset.normal,
        box.dataset.normal === 'on' ? 'Normal distribution helper' : 'Normal distribution: ' + t, box,
        { keywords: 'statistics bell gaussian mean sigma', when: function () {
          return !box.disabled && settingShown(box) && (box.dataset.normal === 'on' || $('#settings-menu .normal').classList.contains('on'));
        } }));
    });
    var spin = menu.querySelector('.spin-box');
    if (spin) out.push(checkboxSetting('spin', 'Spin the 3D box', spin, { keywords: 'rotate turn animate 3d' }));
    var cxAll = menu.querySelector('.complex-all');
    if (cxAll) out.push(checkboxSetting('complex-all', 'Every letter is complex (Solve)', cxAll, { keywords: 'complex numbers' }));
    out = out.concat(
      choiceSettings('grid', 'Grid', $$('#settings-menu [data-grid]'), { keywords: 'polar cartesian' }),
      choiceSettings('angles', 'Angles', $$('#settings-menu [data-degrees]'), { keywords: 'degree radian mode trig' }),
      choiceSettings('quality', 'Fractal smoothing', $$('#settings-menu [data-quality]'), { keywords: 'samples antialias quality' }),
      choiceSettings('xscale', 'X-axis scale', $$('#settings-menu [data-axis-scale="xAxisScale"] button'), { keywords: 'log logarithmic linear' }),
      choiceSettings('yscale', 'Y-axis scale', $$('#settings-menu [data-axis-scale="yAxisScale"] button'), { keywords: 'log logarithmic linear' }),
      choiceSettings('facing', '3D view', $$('#settings-menu [data-facing]'), { keywords: 'camera look top front side' }),
      choiceSettings('labels', 'Normal distribution labels', $$('#settings-menu [data-labels]'), {
        keywords: 'statistics sigma', when: function () { return $('#settings-menu .normal').classList.contains('on'); } })
    );
    // The typed fields (steps, ranges, μ and σ): open the menu at the field.
    menu.querySelectorAll('.step-field').forEach(function (f) {
      var line = f.closest('.step-line, .bound-line');
      var name = f.dataset.axis ? { xStep: 'X-axis step', yStep: 'Y-axis step', xCenter: 'X-axis center' }[f.dataset.axis]
        : f.dataset.bound ? '3D range: ' + f.dataset.bound.charAt(0) + (f.dataset.bound.slice(1) === 'min' ? ' min' : ' max')
        : f.dataset.normalField ? 'Normal distribution: ' + ({ mean: 'mean \u03bc', sd: 'standard deviation \u03c3', shadeFrom: 'shade from', shadeTo: 'shade to' }[f.dataset.normalField] || f.dataset.normalField)
        : null;
      if (!name || !line) return;
      out.push({ id: 'field-' + name, title: name + '\u2026', group: 'Setting', view: 'graph', keywords: 'set type axis range',
        when: function () { return settingShown(f) && !(f.dataset.normalField && !$('#settings-menu .normal').classList.contains('on')); },
        run: function () {
          if (!menu.classList.contains('open')) mousedown('#settings-btn');
          var mq = f.querySelector('.mq-editable-field') || f;
          try { MQ(mq).focus(); } catch (err) { /* not a field */ }
        } });
    });
    out.push({ id: 'complex-letters', title: 'Complex letters in Solve\u2026', group: 'Setting', view: 'graph',
      keywords: 'complex numbers z w', run: function () {
        if (!menu.classList.contains('open')) mousedown('#settings-btn');
        var f = menu.querySelector('.complex-field');
        if (f) f.focus();
      } });
    // Elsewhere: updates, daily problems, the document's own.
    $$('#update-menu input[type="checkbox"][data-up-set]').forEach(function (box) {
      out.push({ id: 'up-' + box.dataset.upSet, title: label(box.parentNode), group: 'Setting', keywords: 'updates',
        state: function () { return box.checked ? 'On' : 'Off'; }, when: function () { return !box.disabled; },
        run: function () { box.click(); } });
    });
    var auto = $('#daily-auto');
    if (auto) {
      out.push({ id: 'daily-auto', title: 'Fetch daily problems when the app opens', group: 'Setting', keywords: 'daily dailyintegral',
        state: function () { return auto.checked ? 'On' : 'Off'; }, run: function () { auto.click(); } });
    }
    var checkType = $('#doc-check-type input');
    if (checkType) {
      out.push({ id: 'doc-check-type', title: 'Check steps as I type', group: 'Setting', view: 'doc', keywords: 'verify',
        state: function () { return checkType.checked ? 'On' : 'Off'; }, run: function () { checkType.click(); } });
    }
    return out;
  });

  // ---- Symbols and functions --------------------------------------------------

  var GREEK = [
    ['alpha', '\u03b1'], ['beta', '\u03b2'], ['gamma', '\u03b3'], ['delta', '\u03b4'], ['epsilon', '\u03b5'],
    ['zeta', '\u03b6'], ['eta', '\u03b7'], ['theta', '\u03b8'], ['iota', '\u03b9'], ['kappa', '\u03ba'],
    ['lambda', '\u03bb'], ['mu', '\u03bc'], ['nu', '\u03bd'], ['xi', '\u03be'], ['pi', '\u03c0'], ['rho', '\u03c1'],
    ['sigma', '\u03c3'], ['tau', '\u03c4'], ['upsilon', '\u03c5'], ['phi', '\u03c6'], ['chi', '\u03c7'],
    ['psi', '\u03c8'], ['omega', '\u03c9'], ['Gamma', '\u0393'], ['Delta', '\u0394'], ['Theta', '\u0398'],
    ['Lambda', '\u039b'], ['Xi', '\u039e'], ['Pi', '\u03a0'], ['Sigma', '\u03a3'], ['Upsilon', '\u03a5'],
    ['Phi', '\u03a6'], ['Psi', '\u03a8'], ['Omega', '\u03a9']
  ];

  // Desmos's own typed words, and the symbols on its keypad.
  var SYMBOLS = [
    ['Square root', '\\sqrt{x}', 'sqrt', { cmd: '\\sqrt' }],
    ['nth root', '\\sqrt[n]{x}', 'nthroot', { cmd: '\\nthroot' }],
    ['Fraction', '\\frac{a}{b}', '/', { cmd: '\\frac' }],
    ['Exponent', 'a^b', '^', { cmd: '^' }],
    ['Subscript', 'a_b', '_', { cmd: '_' }],
    ['Sum \u03a3', '\\sum_{n=1}^{10}', 'sum', { cmd: '\\sum' }],
    ['Product \u03a0', '\\prod_{n=1}^{10}', 'prod', { cmd: '\\prod' }],
    ['Integral \u222b', '\\int_{a}^{b}', 'int', { cmd: '\\int' }],
    ['Contour integral \u222e', '\\oint', 'oint', { cmd: '\\oint' }],
    ['Double integral \u222c', '\\iint', 'iint', { cmd: '\\iint' }],
    ['Absolute value |x|', '\\left|x\\right|', 'abs', { cmd: '|' }],
    ['Floor \u230ax\u230b', '\\lfloor x\\rfloor', 'floor', { cmd: '\\lfloor' }],
    ['Ceiling \u2308x\u2309', '\\lceil x\\rceil', 'ceil', { cmd: '\\lceil' }],
    ['Infinity \u221e', '\\infty', 'infinity', { cmd: '\\infty' }],
    ['Less or equal \u2264', '\\le', '<=', { cmd: '\\le' }],
    ['Greater or equal \u2265', '\\ge', '>=', { cmd: '\\ge' }],
    ['Not equal \u2260', '\\ne', '!=', { cmd: '\\ne' }],
    ['Multiplication dot \u00b7', '\\cdot', '*', { cmd: '\\cdot' }],
    ['Cross product \u00d7', '\\times', 'cross', { cmd: '\\times' }],
    ['Action arrow \u2192', '\\to', '->', { cmd: '\\to' }],
    ['Regression ~', '\\sim', '~', { cmd: '\\sim' }],
    ['Partial \u2202', '\\partial', 'partial', { cmd: '\\partial' }],
    ['Nabla \u2207', '\\nabla', 'nabla', { cmd: '\\nabla' }],
    ['Hat accent', '\\hat{k}', 'hat', { cmd: '\\hat' }],
    ['Bar accent', '\\bar{x}', 'bar', { cmd: '\\bar' }],
    ['Vector arrow', '\\vec{v}', 'vec', { cmd: '\\vec' }],
    ['Angle brackets \u27e8\u27e9', '\\langle x\\rangle', 'langle', { cmd: '\\langle' }],
    ['Matrix', '\\begin{matrix}a&b\\\\c&d\\end{matrix}', 'matrix', { cmd: '\\matrix' }]
  ];

  source(function () {
    var out = [];
    SYMBOLS.forEach(function (s) {
      out.push({ id: 'sym-' + s[0], title: s[0], group: 'Symbol', latex: s[1], trigger: s[2],
        keywords: 'type insert ' + s[2], run: function (ctx) { ctx.insert(s[1], s[3]); }, insert: true });
    });
    GREEK.forEach(function (gk) {
      out.push({ id: 'greek-' + gk[0], title: gk[1] + '  ' + gk[0], group: 'Symbol', glyph: gk[1], trigger: gk[0],
        keywords: 'greek letter ' + gk[0], run: function (ctx) { ctx.insert('\\' + gk[0] + ' '); }, insert: true });
    });
    // The typing shortcuts (;pd, ;R, …), the person's own included.
    var sc = window.shortcuts;
    if (sc) {
      sc.list().forEach(function (s) {
        if (!s.on || !s.trigger) return;
        var here = s.where === 'both' || docView();
        if (!here || (s.block && !docView())) return;
        out.push({ id: 'sc-' + s.trigger, title: s.note || s.trigger, group: 'Symbol', latex: s.latex || '',
          glyph: s.block ? '\u220e' : '', trigger: s.trigger, detail: s.group || '',
          keywords: 'shortcut type insert ' + s.trigger + ' ' + (s.group || ''), insert: true,
          run: function (ctx) { ctx.insert(s.latex, s.block ? { block: s.block } : null); } });
      });
    }
    // The help box's function list, with an example of each.
    var fns = window.panel && window.panel.functionReference;
    if (fns && !docView()) {
      fns.forEach(function (grp) {
        grp[1].forEach(function (f, i) {
          out.push({ id: 'fn-' + grp[0] + i, title: f[1], group: 'Function', latex: f[0],
            detail: grp[0].charAt(0) + grp[0].slice(1).toLowerCase(), insert: true,
            keywords: grp[0].toLowerCase() + ' ' + f[0].replace(/\\(operatorname|left|right|frac)/g, ' ').replace(/[\\{}]/g, ' '),
            run: function (ctx) { ctx.insert(f[0]); } });
        });
      });
    }
    return out;
  });

  // Sections of the reference panel, and a search there for what was typed.
  source(function () {
    var ref = window.reference;
    if (!ref || !ref.sections) return [];
    return ref.sections.map(function (s) {
      return { id: 'ref-' + s.title, title: s.title, group: 'Reference', keywords: 'reference formulas',
        run: function () { openReferenceAt(s.title); } };
    });
  });

  function openReferenceAt(title) {
    var ref = window.reference;
    if (!ref) return;
    ref.show(true);
    var search = $('#reference .ref-search');
    if (search && search.value) { search.value = ''; search.dispatchEvent(new Event('input')); }
    var chip = $$('#reference .ref-jump button').filter(function (b) { return label(b) === title; })[0];
    if (chip) mousedown(chip);
  }

  // ---- Matching --------------------------------------------------------------

  var GROUP_WEIGHT = { Command: 6, Setting: 5, Symbol: 3, Function: 1, Reference: 2 };

  // Every letter of `w` in order in `s`; nearer together scores higher.
  function subsequence(s, w) {
    var at = -1, gaps = 0;
    for (var i = 0; i < w.length; i++) {
      var next = s.indexOf(w[i], at + 1);
      if (next < 0) return -1;
      if (at >= 0) gaps += next - at - 1;
      at = next;
    }
    return gaps;
  }

  function wordStart(s, i) { return i === 0 || /[\s(:,\-\u2026\/]/.test(s.charAt(i - 1)); }

  function scoreWord(item, w) {
    var t = item._t, h = item._h;
    var i = t.indexOf(w);
    if (i === 0) return 100;
    if (i > 0) return wordStart(t, i) ? 80 : 45;
    var j = h.indexOf(w);
    while (j > 0 && !wordStart(h, j)) j = h.indexOf(w, j + 1);
    if (j >= 0) return 40;
    if (h.indexOf(w) >= 0) return 20;
    if (w.length >= 3) {
      var gaps = subsequence(t, w);
      if (gaps >= 0 && gaps <= w.length * 1.5) return Math.max(4, 18 - gaps);
    }
    return -1;
  }

  function score(item, raw, words) {
    if (item._trig && raw === item._trig) return 1000;
    var total = 0;
    for (var i = 0; i < words.length; i++) {
      var s = scoreWord(item, words[i]);
      if (s < 0) return -1;
      total += s;
    }
    if (item._t === raw) total += 150;
    if (item._trig && item._trig.indexOf(raw) === 0) total += 30;
    total += GROUP_WEIGHT[item.group] || 0;
    total -= item._t.length * 0.05;
    var r = recent.indexOf(item.id);
    if (r >= 0) total += 25 - r;
    return total;
  }

  // ---- Recently used -----------------------------------------------------------

  var recent = [];
  try { recent = JSON.parse(window.localStorage.getItem('palette.recent') || '[]') || []; } catch (err) { recent = []; }
  function remember(id) {
    recent = [id].concat(recent.filter(function (r) { return r !== id; })).slice(0, 12);
    try { window.localStorage.setItem('palette.recent', JSON.stringify(recent)); } catch (err) { /* no storage */ }
  }

  // ---- The box ---------------------------------------------------------------

  var root = null, input = null, listEl = null, footEl = null;
  var items = [], shown = [], selected = 0, previous = null;

  function build() {
    root = document.createElement('div');
    root.id = 'palette';
    root.innerHTML = '<div class="pal-box" role="dialog" aria-label="Command palette">' +
      '<input class="pal-input" type="text" spellcheck="false" autocomplete="off" ' +
      'placeholder="Search commands, settings and symbols">' +
      '<div class="pal-list" role="listbox"></div>' +
      '<div class="pal-foot"></div></div>';
    document.body.appendChild(root);
    input = root.querySelector('.pal-input');
    listEl = root.querySelector('.pal-list');
    footEl = root.querySelector('.pal-foot');
    input.addEventListener('input', function () { selected = 0; render(); });
    root.addEventListener('mousedown', function (e) {
      e.stopPropagation();
      if (e.target === root) { e.preventDefault(); close(true); return; }
      var row = e.target.closest('.pal-item');
      if (row) {
        e.preventDefault();
        runAt(Number(row.dataset.i));
      } else if (e.target !== input) {
        e.preventDefault();
      }
    });
    listEl.addEventListener('mousemove', function (e) {
      var row = e.target.closest('.pal-item');
      if (row && Number(row.dataset.i) !== selected) { selected = Number(row.dataset.i); paintSelection(); }
    });
  }

  function isOpen() { return !!root && root.classList.contains('open'); }

  // Lower case without accents, so henon finds Hénon.
  function plain(text) {
    var t = String(text).toLowerCase();
    return t.normalize ? t.normalize('NFD').replace(/[\u0300-\u036f]/g, '') : t;
  }

    function gather() {
    var all = registered.slice();
    sources.forEach(function (fn) {
      try { all = all.concat(fn() || []); } catch (err) { /* one list failing leaves the rest */ }
    });
    var here = view();
    var seen = {};
    return all.filter(function (it) {
      if (!it || !it.title || seen[it.id]) return false;
      seen[it.id] = true;
      if (it.view && it.view !== 'any' && it.view !== here) return false;
      try { if (it.when && !it.when()) return false; } catch (err) { return false; }
      if (!it.group) it.group = 'Command';
      it._t = plain(it.title);
      it._h = plain([it.title, it.group, it.detail, it.keywords, it.keys, it.trigger].filter(Boolean).join(' '));
      it._trig = it.trigger ? String(it.trigger).toLowerCase() : '';
      return true;
    });
  }

  function open(query) {
    if (!root) build();
    if (!isOpen()) {
      var a = document.activeElement;
      previous = a && a !== document.body ? a : null;
      items = gather();
      root.classList.add('open');
    }
    input.value = query || '';
    selected = 0;
    render();
    input.focus();
    input.select();
  }

  // Puts the focus back where it was, a math field's cursor included.
  function restoreFocus() {
    var p = previous;
    previous = null;
    if (!p || !document.body.contains(p)) { if (document.activeElement === input) input.blur(); return; }
    var field = p.closest && p.closest('.mq-editable-field');
    if (field) { try { MQ(field).focus(); return; } catch (err) { /* not MathQuill's */ } }
    if (p.focus) p.focus();
  }

  function close(restore) {
    if (!isOpen()) return;
    root.classList.remove('open');
    if (restore) restoreFocus();
    else if (document.activeElement === input) input.blur();
  }

  function rank() {
    var raw = plain(input.value.trim());
    if (!raw) {
      var rec = recent.map(function (id) { return items.filter(function (it) { return it.id === id; })[0]; }).filter(Boolean);
      var rest = items.filter(function (it) { return rec.indexOf(it) < 0 && it.group !== 'Function' && it.group !== 'Symbol'; });
      return { list: rec.concat(rest), recentCount: rec.length, raw: raw };
    }
    var words = raw.split(/\s+/);
    var scored = [];
    items.forEach(function (it) {
      var s = score(it, raw, words);
      if (s >= 0) scored.push([s, it]);
    });
    scored.sort(function (a, b) { return b[0] - a[0]; });
    var list = scored.map(function (p) { return p[1]; });
    // Last: look the words up in the reference panel's formulas.
    if (window.reference) {
      list.push({ id: 'ref-search', title: 'Search the reference for \u201c' + input.value.trim() + '\u201d', group: 'Reference',
        run: function () { window.reference.show(true, input.value.trim()); }, _search: input.value.trim() });
    }
    return { list: list, recentCount: 0, raw: raw };
  }

  var mathCache = {};
  function mathNode(latex) {
    if (!mathCache[latex]) {
      var span = document.createElement('span');
      span.className = 'pal-math';
      span.textContent = latex;
      try { MQ.StaticMath(span); } catch (err) { span.textContent = latex; }
      mathCache[latex] = span;
    }
    return mathCache[latex].cloneNode(true);
  }

  function keyLabel(keys) {
    if (!MAC) return keys;
    return keys.replace(/Ctrl\+Alt\+Shift\+/g, '\u2318\u2325\u21e7').replace(/Ctrl\+Shift\+/g, '\u2318\u21e7')
      .replace(/Ctrl\+Alt\+/g, '\u2318\u2325').replace(/Ctrl\+/g, '\u2318');
  }

  function render() {
    var r = rank();
    var total = r.list.length;
    shown = r.list.slice(0, LIMIT);
    if (selected >= shown.length) selected = Math.max(0, shown.length - 1);
    listEl.textContent = '';
    if (!shown.length) {
      var empty = document.createElement('div');
      empty.className = 'pal-empty';
      empty.textContent = 'Nothing matches.';
      listEl.appendChild(empty);
    }
    shown.forEach(function (it, i) {
      if (i === 0 && r.recentCount) listEl.appendChild(head('Recently used'));
      if (i === r.recentCount && r.recentCount && !r.raw) listEl.appendChild(head('All commands and settings'));
      var row = document.createElement('div');
      row.className = 'pal-item';
      row.dataset.i = String(i);
      row.setAttribute('role', 'option');
      var icon = document.createElement('span');
      icon.className = 'pal-icon';
      if (it.latex) icon.appendChild(mathNode(it.latex));
      else if (it.glyph) icon.textContent = it.glyph;
      var text = document.createElement('span');
      text.className = 'pal-text';
      var title = document.createElement('span');
      title.className = 'pal-title';
      title.textContent = it.title;
      text.appendChild(title);
      var detail = it.detail || (it.trigger && it.group === 'Symbol' ? 'type ' + it.trigger : '');
      if (it.detail && it.trigger && it.group === 'Symbol') detail = it.detail + ' \u00b7 type ' + it.trigger;
      if (detail) {
        var sub = document.createElement('span');
        sub.className = 'pal-detail';
        sub.textContent = detail;
        text.appendChild(sub);
      }
      row.appendChild(icon);
      row.appendChild(text);
      var right = document.createElement('span');
      right.className = 'pal-right';
      var state = '';
      try { state = it.state ? it.state() : ''; } catch (err) { state = ''; }
      if (state) {
        var st = document.createElement('span');
        st.className = 'pal-state' + (state === 'On' || state === 'Current' ? ' on' : '');
        st.textContent = state;
        right.appendChild(st);
      }
      if (it.keys) {
        var k = document.createElement('span');
        k.className = 'pal-keys';
        k.textContent = keyLabel(it.keys);
        right.appendChild(k);
      }
      var grp = document.createElement('span');
      grp.className = 'pal-group';
      grp.textContent = it.group || '';
      right.appendChild(grp);
      row.appendChild(right);
      listEl.appendChild(row);
    });
    footEl.textContent = total > shown.length
      ? (total - shown.length) + ' more: keep typing to narrow it down'
      : '\u2191\u2193 to choose, Enter to run, Esc to close';
    footEl.classList.remove('warn');
    paintSelection();
  }

  function head(text) {
    var h = document.createElement('div');
    h.className = 'pal-head';
    h.textContent = text;
    return h;
  }

  function paintSelection() {
    listEl.querySelectorAll('.pal-item').forEach(function (row) {
      var on = Number(row.dataset.i) === selected;
      row.classList.toggle('sel', on);
      row.setAttribute('aria-selected', on ? 'true' : 'false');
      if (on) {
        var top = row.offsetTop, bottom = top + row.offsetHeight;
        if (top < listEl.scrollTop) listEl.scrollTop = top - 24;
        else if (bottom > listEl.scrollTop + listEl.clientHeight) listEl.scrollTop = bottom - listEl.clientHeight;
      }
    });
  }

  function runAt(i) {
    var it = shown[i];
    if (!it) return;
    if (it.insert && !targetField()) {
      footEl.textContent = docView() ? 'Click into a math line first, then try again.' : 'Click into an expression first, then try again.';
      footEl.classList.add('warn');
      return;
    }
    if (!it._search) remember(it.id);
    close(true);
    try {
      it.run({ field: targetField, insert: insert, press: press });
    } catch (err) {
      if (window.console) console.error('palette: ' + it.id, err);
    }
  }

  // Ctrl+Shift+P or Ctrl+K opens it, anywhere in the app. Registered on the
  // window before the other scripts' keys, so while it is open its own keys
  // (and typing) go to it alone.
  window.addEventListener('keydown', function (e) {
    var ctrl = e.ctrlKey || e.metaKey;
    var k = (e.key || '').toLowerCase();
    var opener = ctrl && !e.altKey && ((e.shiftKey && (k === 'p' || e.code === 'KeyP')) || (!e.shiftKey && k === 'k'));
    if (opener) {
      e.preventDefault();
      e.stopImmediatePropagation();
      if (isOpen()) close(true); else open('');
      return;
    }
    if (!isOpen()) return;
    if (e.key === 'Escape') { close(true); }
    else if (e.key === 'ArrowDown') { selected = Math.min(shown.length - 1, selected + 1); paintSelection(); }
    else if (e.key === 'ArrowUp') { selected = Math.max(0, selected - 1); paintSelection(); }
    else if (e.key === 'PageDown') { selected = Math.min(shown.length - 1, selected + 8); paintSelection(); }
    else if (e.key === 'PageUp') { selected = Math.max(0, selected - 8); paintSelection(); }
    else if (e.key === 'Enter') { runAt(selected); }
    else if (e.key === 'Tab') { /* stay in the box */ }
    else {
      // Typing in the box: nothing else in the app sees it.
      e.stopImmediatePropagation();
      return;
    }
    e.preventDefault();
    e.stopImmediatePropagation();
  }, true);

  window.palette = {
    register: register,
    source: source,
    open: open,
    close: function () { close(true); },
    isOpen: isOpen,
    insert: insert,
    press: press,
    // Everything listed right now, for tests.
    entries: function () { return gather(); }
  };
})();
