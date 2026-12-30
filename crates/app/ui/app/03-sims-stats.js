// Expression list, part 3 of 6 (PDE simulations, statistics, deleting).
// The parts run as one script: this continues the closure opened in
// 01-setup.js.
  // ---- Live PDE simulations ----------------------------------------------

  // How many times real time a simulation can run, slowest first.
  var SIM_SPEEDS = [0.05, 0.1, 0.25, 0.5, 1, 2, 5, 10, 20, 50, 100];

  // A PDE row's play bar. It waits for Play; the slider goes to any time
  // between the start and its end, and the engine says how far it has got.
  function showSim(row, pde) {
    row.el.classList.toggle('has-sim', !!pde);
    if (!pde) return;
    if (!row.sim) row.sim = { playing: false, speed: 1 };
    row.simT0 = +pde.t0 || 0;
    if (!(row.sim.end > row.simT0)) row.sim.end = row.simT0 + 10;
    var bar = row.el.querySelector('.sim-bar');
    var range = bar.querySelector('.sim-range');
    var endEl = bar.querySelector('.sim-end');
    if (!bar.bound) {
      bar.bound = true;
      bar.querySelector('.sim-play').addEventListener('click', function () { toggleSim(row); });
      bar.querySelector('.sim-restart').addEventListener('click', function () { restartSim(row); });
      bar.querySelector('.sim-slower').addEventListener('click', function () { simSpeed(row, -1); });
      bar.querySelector('.sim-faster').addEventListener('click', function () { simSpeed(row, 1); });
      range.addEventListener('input', function () {
        if (row.sim.playing) { row.sim.playing = false; paintSim(row); sendRows(); }
        seekSim(row, +range.value);
      });
      range.addEventListener('mousedown', function () { row.simDragging = true; });
      document.addEventListener('mouseup', function () { row.simDragging = false; });
      endEl.addEventListener('change', function () {
        var v = parseFloat(endEl.value);
        if (isFinite(v) && v > row.simT0) {
          row.sim.end = v;
          range.max = String(v);
          if (row.simValue > v) seekSim(row, v);
          sendRows();
        } else {
          endEl.value = formatNumber(row.sim.end, 4);
        }
      });
      endEl.addEventListener('keydown', function (e) { if (e.key === 'Enter') endEl.blur(); });
      row.simValue = row.simT0;
      showSimTime(row, row.simT0);
    }
    range.min = String(row.simT0);
    range.max = String(row.sim.end);
    if (document.activeElement !== endEl) endEl.value = formatNumber(row.sim.end, 4);
    paintSim(row);
    var note = bar.querySelector('.sim-note');
    if (!row.simError) {
      note.classList.remove('bad');
      note.textContent = pde.noStart
        ? 'Starts from ' + quantityText(pde.unknown) + ' = 0: add a row like ' + quantityText(pde.unknown) +
          (pde.dims === 2 ? '(x,y,0)' : '(x,0)') + ' = \u2026 for its starting shape'
        : '';
    }
  }

  // ---- Gravity rows (gravity(m, P, V)) -----------------------------------

  // A gravity row's energy plot under its play bar: kinetic, potential and
  // total energy over the whole run, with a line at the time shown.
  function showOrbit(row, orbit) {
    row.el.classList.toggle('has-orbit', !!orbit);
    row.orbit = orbit || null;
    if (!orbit) return;
    var input = row.el.querySelector('.orbit-trail input');
    if (!input.bound) {
      input.bound = true;
      input.addEventListener('change', function () {
        var v = parseFloat(input.value);
        if (isFinite(v) && v > 0) row.sim.trail = v; else { delete row.sim.trail; input.value = ''; }
        sendRows();
      });
      input.addEventListener('keydown', function (e) { if (e.key === 'Enter') input.blur(); });
    }
    if (document.activeElement !== input) input.value = row.sim && row.sim.trail ? formatNumber(row.sim.trail, 4) : '';
    paintOrbit(row);
  }

  var ENERGY_COLORS = { k: '#c74440', u: '#2d70b3', e: '#222' };

  function paintOrbit(row) {
    var o = row.orbit;
    var box = row.el.querySelector('.orbit-energy');
    var canvas = box.querySelector('canvas');
    var data = (o && o.energy) || [];
    var w = Math.max(120, canvas.clientWidth || 300), h = 84;
    var dpr = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
    if (canvas.height !== Math.round(h * dpr)) { canvas.height = Math.round(h * dpr); canvas.style.height = h + 'px'; }
    var c = canvas.getContext('2d');
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    c.clearRect(0, 0, w, h);
    c.save();
    c.beginPath(); c.rect(0, 0, w, h); c.clip();
    if (data.length < 2) return;
    // Close passes spike the energies; the scale leaves out the top and
    // bottom 2% so the rest stays readable.
    var ks = [], us = [], lo = Infinity, hi = -Infinity;
    data.forEach(function (d) {
      if (isFinite(d[1])) ks.push(d[1]);
      if (isFinite(d[2])) us.push(d[2]);
      var e = d[1] + d[2];
      if (isFinite(e)) { lo = Math.min(lo, e); hi = Math.max(hi, e); }
    });
    var pick = function (list, q) { list.sort(function (a, b) { return a - b; }); return list[Math.floor(q * (list.length - 1))]; };
    if (ks.length) { hi = Math.max(hi, pick(ks, 0.98)); lo = Math.min(lo, pick(ks, 0.02)); }
    if (us.length) { lo = Math.min(lo, pick(us, 0.02)); hi = Math.max(hi, pick(us, 0.98)); }
    if (!(hi > lo)) { hi = lo + 1; lo -= 1; }
    var pad = (hi - lo) * 0.08;
    lo -= pad; hi += pad;
    var t1 = data[data.length - 1][0] || 1;
    var X = function (t) { return 4 + (w - 8) * t / t1; };
    var Y = function (v) { return h - 4 - (h - 8) * (v - lo) / (hi - lo); };
    c.strokeStyle = '#ddd'; c.lineWidth = 1;
    c.strokeRect(0.5, 0.5, w - 1, h - 1);
    if (lo < 0 && hi > 0) { c.beginPath(); c.moveTo(0, Y(0)); c.lineTo(w, Y(0)); c.stroke(); }
    [['k', function (d) { return d[1]; }], ['u', function (d) { return d[2]; }], ['e', function (d) { return d[1] + d[2]; }]]
      .forEach(function (s) {
        c.strokeStyle = ENERGY_COLORS[s[0]]; c.lineWidth = s[0] === 'e' ? 2 : 1.5;
        c.beginPath();
        data.forEach(function (d, i) { var x = X(d[0]), y = Y(s[1](d)); if (i) c.lineTo(x, y); else c.moveTo(x, y); });
        c.stroke();
      });
    var t = row.simValue || 0;
    if (t <= t1) {
      c.strokeStyle = 'rgba(0,0,0,0.45)'; c.lineWidth = 1;
      c.beginPath(); c.moveTo(X(t), 0); c.lineTo(X(t), h); c.stroke();
    }
    c.restore();
    var e0 = data[0][1] + data[0][2];
    var drift = Math.max.apply(null, data.map(function (d) { return Math.abs(d[1] + d[2] - e0); }));
    var now = row.orbitNow;
    var legend = box.querySelector('.orbit-legend');
    var item = function (key, name, v) {
      return '<span><i style="background:' + ENERGY_COLORS[key] + '"></i>' + name +
        (v == null ? '' : ' ' + formatNumber(v, 4)) + '</span>';
    };
    legend.innerHTML = item('k', 'kinetic', now && now[0]) + item('u', 'potential', now && now[1]) +
      item('e', 'total', now ? now[0] + now[1] : e0) +
      '<span class="orbit-drift" title="How far the total energy wanders over the run, as a share of where it starts (0 for exact physics)">drift ' +
      shortDrift(e0 ? drift / Math.abs(e0) : drift) + '</span>';
  }

  function shortDrift(v) {
    if (!(v > 0)) return '0';
    if (v >= 1e-3) return formatNumber(v * 100, 2) + '%';
    var parts = v.toExponential(1).split('e');
    var sup = { '-': '\u207B', '0': '\u2070', '1': '\u00B9', '2': '\u00B2', '3': '\u00B3', '4': '\u2074',
      '5': '\u2075', '6': '\u2076', '7': '\u2077', '8': '\u2078', '9': '\u2079' };
    return parts[0] + ' \u00D7 10' + parts[1].replace('+', '').split('').map(function (c) { return sup[c] || ''; }).join('');
  }

  function paintSim(row) {
    var bar = row.el.querySelector('.sim-bar');
    var play = bar.querySelector('.sim-play');
    play.textContent = row.sim.playing ? '\u275A\u275A' : '\u25B6 Play';
    play.title = row.sim.playing ? 'Pause the simulation' : 'Play the simulation';
    bar.querySelector('.sim-speed').textContent = formatNumber(row.sim.speed, 2) + '\u00D7';
  }

  function showSimTime(row, t, slowed) {
    var bar = row.el.querySelector('.sim-bar');
    bar.querySelector('.sim-time').textContent = 't = ' + formatNumber(t, 3) + (slowed ? ' (slowed to keep up)' : '');
    if (!row.simDragging) bar.querySelector('.sim-range').value = String(t);
  }

  // Asks the engine for time t, at most once a frame while dragging.
  function seekSim(row, t) {
    row.simValue = t;
    showSimTime(row, t);
    if (row.orbit) paintOrbit(row);
    if (row.seekPending) return;
    row.seekPending = true;
    requestAnimationFrame(function () {
      row.seekPending = false;
      send({ type: 'pdeSeek', id: row.id, t: row.simValue });
    });
  }

  function toggleSim(row) {
    row.sim.playing = !row.sim.playing;
    // Play at the end starts again from the beginning.
    if (row.sim.playing && row.simValue != null && row.simValue >= row.sim.end - 1e-9) {
      row.simError = null;
      seekSim(row, row.simT0);
    }
    paintSim(row);
    sendRows();
  }

  function restartSim(row) {
    row.simError = null;
    if (row.sim.playing) { row.sim.playing = false; paintSim(row); sendRows(); }
    seekSim(row, row.simT0);
  }

  function simSpeed(row, by) {
    var at = 0;
    SIM_SPEEDS.forEach(function (v, i) {
      if (Math.abs(v - row.sim.speed) < Math.abs(SIM_SPEEDS[at] - row.sim.speed)) at = i;
    });
    row.sim.speed = SIM_SPEEDS[Math.max(0, Math.min(SIM_SPEEDS.length - 1, at + by))];
    paintSim(row);
    sendRows();
  }

  // From the engine, ten times a second while simulations play.
  window.pdeStatus = function (list) {
    list.forEach(function (st) {
      var row = rows.filter(function (r) { return r.id === st.id; })[0];
      if (!row || !row.sim) return;
      var bar = row.el.querySelector('.sim-bar');
      // While a drag's time is on its way, the slider keeps the drag's.
      if (!row.seekPending && !row.simDragging) {
        row.simValue = st.value;
        showSimTime(row, st.value, st.slowed);
      }
      row.simError = st.error || null;
      if (st.energy && row.orbit) { row.orbitNow = st.energy; paintOrbit(row); }
      var note = bar.querySelector('.sim-note');
      if (st.error) {
        note.textContent = st.error + '. Drag the time back or press \u27F2 to start again.';
        note.classList.add('bad');
      } else if (note.classList.contains('bad')) {
        note.classList.remove('bad');
        note.textContent = '';
      }
      if ((st.ended || st.error) && row.sim.playing) {
        row.sim.playing = false;
        paintSim(row);
        sendRows();
      }
    });
  };

  // A Poincaré section instead of the solution curves: dots where each
  // solution is every period T of the independent variable (for a forced
  // equation), or where it crosses a surface such as z = 27 upward.
  function showSection(row, ode, result) {
    var box = row.el.querySelector('.section');
    box.style.display = ode.field ? 'none' : '';
    var mode = box.querySelector('.sec-mode');
    var names = ode.names || [];
    if (!row.sectionField) {
      row.sectionField = MQ.MathField(box.querySelector('.sec-field'), Object.assign({}, MATH_OPTIONS, {
        handlers: {
          edit: function () {
            if (row.settingSeeds || !row.section) return;
            row.section.latex = row.sectionField.latex();
            sendRows();
          },
          enter: function () { row.field.focus(); }
        }
      }));
      var points = box.querySelector('.sec-points');
      mode.addEventListener('change', function () {
        var names = (row.result && row.result.ode && row.result.ode.names) || [];
        if (!mode.value) {
          row.section = null;
        } else {
          var every = mode.value === 'every';
          var old = row.section;
          var guess = every ? '2\\pi' :
            (names.length === 4 ? 'z=27' : (names[names.length - 1] || 'y') + '=0');
          row.section = {
            every: every,
            latex: old && old.every === every ? old.latex : guess,
            points: old ? old.points : ''
          };
        }
        row.sectionKey = '';
        sendRows();
        showSection(row, (row.result && row.result.ode) || ode, null);
      });
      points.addEventListener('input', function () {
        if (!row.section) return;
        row.section.points = points.value.trim();
        sendRows();
      });
      points.addEventListener('keydown', function (e) { e.stopPropagation(); });
    }
    var sec = row.section;
    var key = sec ? (sec.every ? 'every' : 'where') + '|' + sec.latex + '|' + sec.points : '';
    if (row.sectionKey !== key) {
      row.sectionKey = key;
      mode.value = sec ? (sec.every ? 'every' : 'where') : '';
      row.settingSeeds = true;
      row.sectionField.latex(sec ? sec.latex : '');
      row.settingSeeds = false;
      box.querySelector('.sec-points').value = sec ? sec.points : '';
    }
    box.classList.toggle('on', !!sec);
    var unit = names[0] ? quantityText(names[0]) : 't';
    box.querySelector('.sec-in').textContent = sec && sec.every ? ' in ' + unit : '';
    var bad = !!(result && result.error);
    box.classList.toggle('bad', bad);
    if (!box.dataset.title) box.dataset.title = box.title;
    box.title = bad ? result.error : box.dataset.title;
    box.querySelector('.sec-note').textContent = result && !bad ? result.count + ' dots' : '';
  }

  function sliderButton(row, latex, names, label) {
    var b = document.createElement('button');
    b.className = 'add-slider';
    if (latex) MQ.StaticMath(b).latex(latex); else b.textContent = label;
    b.addEventListener('click', function () {
      var at = indexOf(row) + 1;
      names.forEach(function (m, i) { addRow(m.latex + '=1', at + i); });
      sendRows();
    });
    return b;
  }

  function addRow(latex, at) {
    var el = document.createElement('div');
    el.className = 'row';
    el.innerHTML =
      '<div class="tab"><span class="index"></span>' +
      '<button class="swatch"></button>' +
      '<button class="play" title="Play"><span class="tri"></span><span class="bars"></span></button>' +
      '<span class="warn" tabindex="-1">⚠</span></div>' +
      '<div class="body">' +
      '<div class="math"><span class="field"></span></div>' +
      '<div class="value"><span class="value-math"></span></div>' +
      '<div class="matrix-value"><span class="mx-equals">=</span><div class="mx-bracket"></div></div>' +
      TRANSFORM_HTML +
      '<div class="run-box"><button class="run" title="Run this action">&#x25B6; Run</button></div>' +
      '<div class="slider-box"><span class="lim min" title="Edit range"></span>' +
      '<input type="range" min="-10" max="10" step="any">' +
      '<span class="lim max" title="Edit range"></span>' +
      '<span class="play-options"><button class="slower" title="Slower">\u2212</button>' +
      '<span class="speed"></span><button class="faster" title="Faster">+</button>' +
      '<button class="loop"></button></span></div>' +
      '<div class="limits"><input class="lmin" size="5"> ≤ <span class="lname"></span> ≤ ' +
      '<input class="lmax" size="5"> Step: <input class="lstep" size="4"></div>' +
      '<div class="domain"><span class="bound dmin"></span> ≤ <span class="dname"></span> ≤ ' +
      '<span class="bound dmax"></span></div>' +
      '<div class="seeds" title="">through <span class="bound seeds-field"></span>' +
      '<span class="derivs"></span></div>' +
      '<div class="sim-bar"><button class="sim-play" title="Pause or play the simulation"></button>' +
      '<button class="sim-restart" title="Start the simulation again">\u27F2</button>' +
      '<button class="sim-slower" title="Slower">\u2212</button><span class="sim-speed"></span>' +
      '<button class="sim-faster" title="Faster">+</button><span class="sim-time"></span>' +
      '<span class="sim-break"></span><input class="sim-range" type="range" step="any" title="Drag to any time">' +
      '<span class="sim-end-box">to <input class="sim-end" size="4" title="Where the time slider ends"></span>' +
      '<span class="sim-note"></span></div>' +
      '<div class="orbit-energy"><canvas title="Energy over the run: kinetic, potential and their total"></canvas>' +
      '<div class="orbit-legend"></div><div class="orbit-trail">trail <input size="4" placeholder="all" ' +
      'title="How far back each trail reaches, in time; empty for the whole run"></div></div>' +
      '<div class="phase" title="Choose what each axis shows, as angle against angular velocity for a pendulum">' +
      'horizontal <select class="ax-h"></select> vertical <select class="ax-v"></select></div>' +
      '<div class="section" title="A Poincar\u00e9 section: a dot where each solution is every period of a forced equation, or each time it crosses a surface such as z = 27">' +
      '<select class="sec-mode"><option value="">solution curves</option>' +
      '<option value="every">Poincar\u00e9 section, every</option>' +
      '<option value="where">Poincar\u00e9 section, where</option></select>' +
      '<span class="bound sec-field"></span><span class="sec-in"></span>' +
      '<span class="sec-count">points <input class="sec-points" size="5" placeholder="2000"></span>' +
      '<span class="sec-note"></span></div>' +
      '<div class="check"><span class="check-reason"></span> <button class="show-fix">Show correct step</button>' +
      '<span class="fix-math"></span></div>' +
      '<div class="slice" title="Move the plane that shows this number across space">' +
      'slice <select class="slice-axis"><option>x</option><option>y</option><option selected>z</option></select>' +
      ' = <input class="slice-at" size="4" value="0"><input class="slice-range" type="range" min="-10" max="10" step="0.1" value="0"></div>' +
      STATS_HTML +
      '<div class="missing">add slider: <span class="buttons"></span></div>' +
      '<div class="steps"></div>' +
      '</div>' +
      '<button class="solve-btn" title="Solve with steps (Ctrl+Alt+S)">Solve</button>' +
      '<button class="reroll" title="Re-randomize">&#x2684;</button>' +
      '<button class="summary-btn" title="Summary statistics of this list">\u03a3 stats</button>' +
      '<button class="remove" title="Delete">&#x2715;</button>';
    var row = {
      id: nextId++,
      el: el,
      indexEl: el.querySelector('.index'),
      swatch: el.querySelector('.swatch'),
      play: el.querySelector('.play'),
      warn: el.querySelector('.warn'),
      range: el.querySelector('.slider-box input[type=range]'),
      minEl: el.querySelector('.lim.min'),
      maxEl: el.querySelector('.lim.max'),
      limMin: el.querySelector('.lmin'),
      limMax: el.querySelector('.lmax'),
      limStep: el.querySelector('.lstep'),
      speedEl: el.querySelector('.speed'),
      loopEl: el.querySelector('.loop'),
      missingButtons: el.querySelector('.missing .buttons'),
      stepsEl: el.querySelector('.steps'),
      solveLatex: null,
      solveOp: null,
      valueMath: null,
      domain: null,
      domainShown: false,
      settingDomain: false,
      domainMin: null,
      domainMax: null,
      seeds: null,
      derivs: [],
      start: ['', ''],
      axes: null,
      section: null,
      sectionField: null,
      sectionKey: '',
      derivFields: [],
      derivsKey: '',
      axesKey: '',
      seedsShown: false,
      settingSeeds: false,
      seedsField: null,
      stats: {},
      statsShown: false,
      settingStats: false,
      slider: { min: -10, max: 10, step: null },
      playing: false,
      settingSlider: false,
      playDir: 1,
      playPos: null,
      result: null,
      resultKey: '',
      field: null
    };
    Object.assign(row, newStyle());

    var options = Object.assign({}, MATH_OPTIONS, {
      handlers: {
        edit: function () {
          // Typing table into an empty row makes a table there, as in Desmos,
          // and matrix makes a matrix row; anywhere else, matrix makes a
          // matrix in place.
          var latex = row.field.latex(), before = row.typed;
          row.typed = latex;
          if (!loading && latex === 'table') { replaceWithTable(row); return; }
          if (!loading && latex === 'folder') { replaceWithFolder(row); return; }
          // note and ticker typed into an empty row, as in Desmos.
          if (!loading && latex === 'note') { replaceWithNote(row); return; }
          if (!loading && latex === 'ticker') { replaceWithTicker(row); return; }
          if (!loading && /^matrix?$/.test(before) && latex === EMPTY_MATRIX) { replaceWithMatrix(row); return; }
          if (!row.settingSlider) row.playPos = null;
          markStepsStale(row);
          showReroll(row);
          sendRows();
        },
        enter: function () {
          var i = indexOf(row);
          var next = rows[i + 1];
          // The list's empty last row is already there to type into, as in
          // Desmos: Enter moves to it rather than adding a second one.
          if (row.field.latex() !== '' && !row.inFolder && next && i + 1 === rows.length - 1 &&
              !next.kind && !next.inFolder && next.field.latex() === '') {
            next.field.focus();
            return;
          }
          addRow('', i + 1).field.focus();
        },
        upOutOf: function () { focusRow(indexOf(row) - 1, true, true); },
        downOutOf: function () { leaveDown(row); },
        deleteOutOf: function (dir) {
          if (dir === MQ.L && row.field.latex() === '' && rows.length > 1) removeRow(row);
        }
      }
    });

    var target = rows[at];
    if (target) list.insertBefore(el, target.el); else list.appendChild(el);
    rows.splice(at, 0, row);
    row.field = MQ.MathField(el.querySelector('.field'), options);
    row.valueMath = MQ.StaticMath(el.querySelector('.value-math'));
    bindSlice(row);
    // MathQuill keeps and rewrites the options it is given, so each field
    // needs an object of its own.
    var domainOptions = function () {
      return Object.assign({}, MATH_OPTIONS, {
        handlers: {
          edit: function () {
            if (row.settingDomain || !row.domainMin || !row.domainMax) return;
            row.domain = [row.domainMin.latex(), row.domainMax.latex()];
            sendRows();
          },
          enter: function () { row.field.focus(); }
        }
      });
    };
    row.domainMin = lazyCell(el.querySelector('.dmin'), domainOptions());
    row.domainMax = lazyCell(el.querySelector('.dmax'), domainOptions());
    row.seedsField = lazyCell(el.querySelector('.seeds-field'), Object.assign({}, MATH_OPTIONS, {
      handlers: {
        edit: function () {
          if (row.settingSeeds) return;
          row.seeds = row.seedsField.latex();
          sendRows();
        },
        enter: function () { row.field.focus(); }
      }
    }));
    bindBig(row);
    if (latex) row.field.latex(absBars(latex));
    el.querySelector('.math').addEventListener('keydown', function (e) {
      if (e.key === '"' && row.field.latex() === '') {
        e.preventDefault();
        e.stopPropagation();
        replaceWithNote(row);
      }
    }, true);

    el.addEventListener('focusin', function (e) {
      if (!e.target.closest('.limits')) setActive(row);
    });
    el.querySelector('.math').addEventListener('mousedown', function (e) {
      if (e.target === e.currentTarget) { e.preventDefault(); row.field.focus(); }
    });
    el.querySelector('.remove').addEventListener('click', function () { removeRow(row); });
    el.querySelector('.solve-btn').addEventListener('mousedown', function (e) { e.preventDefault(); });
    el.querySelector('.solve-btn').addEventListener('click', function () { requestSolve(row, null); });
    el.querySelector('.run').addEventListener('mousedown', function (e) { e.preventDefault(); });
    el.querySelector('.run').addEventListener('click', function () {
      if (row.result) runUpdates(row.result.updates);
    });

    bindSwatch(row);
    bindTransform(row);
    bindStats(row);
    showReroll(row);
    ['.reroll', '.summary-btn'].forEach(function (sel) {
      el.querySelector(sel).addEventListener('mousedown', function (e) { e.preventDefault(); });
    });
    el.querySelector('.reroll').addEventListener('click', reroll);
    el.querySelector('.summary-btn').addEventListener('click', function () { summaryOf(row); });

    row.play.addEventListener('click', function () { togglePlay(row); });
    el.querySelector('.slower').addEventListener('click', function () { changeSpeed(row, -1); });
    el.querySelector('.faster').addEventListener('click', function () { changeSpeed(row, 1); });
    row.loopEl.addEventListener('click', function () { nextLoop(row); });
    row.range.addEventListener('input', function () {
      row.playPos = null;
      setSlider(row, Number(row.range.value));
    });
    row.minEl.addEventListener('click', function () { openLimits(row); });
    row.maxEl.addEventListener('click', function () { openLimits(row); });
    [row.limMin, row.limMax, row.limStep].forEach(function (input) {
      input.addEventListener('change', function () { applyLimits(row); });
      input.addEventListener('keydown', function (e) {
        if (e.key === 'Enter' || e.key === 'Escape') {
          applyLimits(row);
          el.classList.remove('limits-open');
          row.field.focus();
        }
      });
    });
    el.addEventListener('focusout', function (e) {
      // Close the range editor once focus leaves it.
      if (e.relatedTarget && e.relatedTarget.closest && e.relatedTarget.closest('.limits')) return;
      if (e.target.closest('.limits')) {
        applyLimits(row);
        el.classList.remove('limits-open');
      }
    });

    paintRow(row);
    renumber();
    return row;
  }

  // ---- Statistics rows -------------------------------------------------------

  // What a distribution, histogram, dot plot, box plot, test or summary row
  // shows under it, as Desmos lays it out: Find Cumulative Probability with
  // its min and max, bin alignment and bar heights, a box plot's offset and
  // height, a test's tail picker and its table of results.
  var STATS_HTML =
    '<div class="stats-box">' +
    '<div class="st-cdf">' +
    '<button class="st-toggle st-cdf-toggle"><span class="st-check"></span>Find Cumulative Probability</button>' +
    '<div class="st-cdf-fields"><span class="st-label">Min</span><span class="bound st-min"></span>' +
    '<span class="st-label">Max</span><span class="bound st-max"></span>' +
    '<span class="st-prob"></span></div></div>' +
    '<div class="st-bins">' +
    '<span class="st-label">Bins</span><span class="st-seg st-align">' +
    '<button data-v="left" title="Bins start at multiples of the width">Left</button>' +
    '<button data-v="center" title="Bins are centred on multiples of the width">Center</button></span>' +
    '<span class="st-seg st-height">' +
    '<button data-v="count" title="Bar height is how many values fall in the bin">Count</button>' +
    '<button data-v="relative" title="Bar height is the share of all values">Relative</button>' +
    '<button data-v="density" title="Bar area is the share of all values, so the bars total 1">Density</button></span></div>' +
    '<div class="st-box"><span class="st-label">Offset</span><span class="bound st-offset"></span>' +
    '<span class="st-label">Height</span><span class="bound st-bh"></span>' +
    '<button class="st-toggle st-outliers" title="Draw values more than 1.5 IQR past the box as dots">' +
    '<span class="st-check"></span>Show outliers</button></div>' +
    '<div class="st-table"><div class="st-tails"><span class="st-hyp"></span>' +
    '<span class="st-seg"><button data-v="less" title="Alternative: less than">&lt;</button>' +
    '<button data-v="ne" title="Alternative: not equal">&ne;</button>' +
    '<button data-v="greater" title="Alternative: greater than">&gt;</button></span></div>' +
    '<div class="st-grid"></div></div>' +
    '</div>';

  // The settings a row keeps, as the engine reads them.
  function statsSent(row) {
    var s = row.stats;
    if (!s || !Object.keys(s).length) return undefined;
    return s;
  }

  function changeStats(row, change) {
    row.stats = Object.assign({}, row.stats || {}, change);
    paintStats(row);
    sendRows();
  }

  function bindStats(row) {
    var el = row.el.querySelector('.stats-box');
    var fieldOptions = function (key) {
      return Object.assign({}, MATH_OPTIONS, {
        handlers: {
          edit: function () {
            if (row.settingStats) return;
            if (key === 'cdf') {
              row.stats = Object.assign({}, row.stats, { cdf: [row.cdfMin.latex(), row.cdfMax.latex()] });
            } else {
              var change = {};
              change[key] = (key === 'offset' ? row.offsetField : row.heightField).latex();
              row.stats = Object.assign({}, row.stats, change);
            }
            sendRows();
          },
          enter: function () { row.field.focus(); }
        }
      });
    };
    row.cdfMin = lazyCell(el.querySelector('.st-min'), fieldOptions('cdf'));
    row.cdfMax = lazyCell(el.querySelector('.st-max'), fieldOptions('cdf'));
    row.offsetField = lazyCell(el.querySelector('.st-offset'), fieldOptions('offset'));
    row.heightField = lazyCell(el.querySelector('.st-bh'), fieldOptions('boxHeight'));
    el.querySelectorAll('button').forEach(function (b) {
      b.addEventListener('mousedown', function (e) { e.preventDefault(); });
    });
    el.querySelector('.st-cdf-toggle').addEventListener('click', function () {
      var on = !(row.stats && row.stats.cdf);
      // Desmos starts from the whole line; typing a bound narrows it.
      var last = row.lastCdf || ['', ''];
      changeStats(row, { cdf: on ? last : null });
      if (on) {
        row.settingStats = true;
        row.cdfMin.latex(last[0]);
        row.cdfMax.latex(last[1]);
        row.settingStats = false;
        row.cdfMin.focus();
      }
    });
    el.querySelector('.st-outliers').addEventListener('click', function () {
      changeStats(row, { ends: !(row.stats && row.stats.ends) });
    });
    [['.st-align', 'align'], ['.st-height', 'height'], ['.st-tails .st-seg', 'tail']].forEach(function (p) {
      el.querySelectorAll(p[0] + ' button').forEach(function (b) {
        b.addEventListener('click', function () {
          var change = {};
          change[p[1]] = b.dataset.v;
          changeStats(row, change);
        });
      });
    });
  }

  // The buttons and fields as the row's settings say.
  function paintStats(row) {
    var el = row.el.querySelector('.stats-box');
    var s = row.stats || {};
    el.classList.toggle('cdf-on', !!s.cdf);
    if (s.cdf) row.lastCdf = s.cdf;
    el.classList.toggle('outliers-on', !s.ends);
    var pick = function (sel, v) {
      el.querySelectorAll(sel + ' button').forEach(function (b) { b.classList.toggle('on', b.dataset.v === v); });
    };
    pick('.st-align', s.align || 'left');
    pick('.st-height', s.height || 'count');
    pick('.st-tails .st-seg', s.tail || 'ne');
  }

  // Shows what the engine said about a statistics row.
  function showStats(row, r) {
    var st = r.stats;
    var el = row.el;
    var box = el.querySelector('.stats-box');
    el.classList.toggle('has-stats', !!st);
    ['distribution', 'histogram', 'dotplot', 'boxplot', 'table'].forEach(function (k) {
      box.classList.toggle('st-' + k, !!st && st.kind === k);
    });
    if (!st) return;
    if (!row.statsShown) {
      // The fields take what was saved, the first time.
      row.statsShown = true;
      var s = row.stats || {};
      row.settingStats = true;
      if (s.cdf) { row.cdfMin.latex(s.cdf[0] || ''); row.cdfMax.latex(s.cdf[1] || ''); }
      // Empty means the defaults, which the fields show.
      row.offsetField.latex(s.offset || '1');
      row.heightField.latex(s.boxHeight || '1');
      row.settingStats = false;
    }
    paintStats(row);
    box.querySelector('.st-cdf-fields').classList.toggle('bad', !!st.cdfError);
    box.querySelector('.st-cdf-fields').title = st.cdfError || '';
    box.querySelector('.st-box').classList.toggle('bad', !!st.boxError);
    box.querySelector('.st-box').title = st.boxError || '';
    var prob = box.querySelector('.st-prob');
    if (st.probability != null) {
      var range = st.discrete ? '\\le x\\le' : '<x<';
      MQ.StaticMath(prob).latex('P\\left(\\min' + range + '\\max\\right)=' + st.probability);
    } else {
      prob.textContent = '';
    }
    box.querySelector('.st-tails').style.display = st.tails ? '' : 'none';
    var hyp = box.querySelector('.st-hyp');
    if (st.hypotheses) MQ.StaticMath(hyp).latex(st.hypotheses[0] + ',\\ \\ ' + st.hypotheses[1]);
    else hyp.textContent = '';
    var grid = box.querySelector('.st-grid');
    grid.innerHTML = '';
    (st.rows || []).forEach(function (pair) {
      var cell = document.createElement('span');
      cell.className = 'st-cell';
      grid.appendChild(cell);
      MQ.StaticMath(cell).latex(pair[0] + '=' + pair[1]);
    });
  }

  // Rows with random draws get a button to draw again, as in Desmos. All
  // draws change together, from a new seed for the graph.
  function showReroll(row) {
    var latex = row.field.latex();
    row.el.classList.toggle('random', /operatorname\{(random|shuffle)\}/.test(latex));
  }
  function reroll() {
    changeSettings({ randomSeed: 1 + Math.floor(Math.random() * 2147483646) });
  }

  // Adds a row under `after` (or at the end).
  function addRowAfter(after, latex) {
    var at = after ? indexOf(after) + 1 : rows.length;
    var r = addRow(latex, at);
    sendRows();
    return r;
  }

  // A row's value is a list of numbers: offer its summary.
  function showSummaryButton(row, r) {
    var list = r.value != null && !r.error && /^\\left\[/.test(r.value) && r.value.indexOf('\\left(') < 0;
    row.el.classList.toggle('number-list', !!list);
  }
  function summaryOf(row) {
    var latex = row.field.latex();
    var m = /^([A-Za-z](?:_\{?[A-Za-z0-9]+\}?)?)=/.exec(latex);
    var arg = m ? m[1] : latex;
    addRowAfter(row, '\\operatorname{stats}\\left(' + arg + '\\right)').field.focus();
  }

  // ---- Tables: statistics menu, regressions and pasted data ---------------

  // Regressions Desmos users type, with the table's columns in place.
  // Each model has #p for a parameter p and X for the first column.
  var FITS = [
    ['Linear', '#mX+#b', ['m', 'b'], 'mx + b'],
    ['Quadratic', '#aX^{2}+#bX+#c', ['a', 'b', 'c'], 'ax\u00b2 + bx + c'],
    ['Cubic', '#aX^{3}+#bX^{2}+#cX+#d', ['a', 'b', 'c', 'd'], 'ax\u00b3 + bx\u00b2 + cx + d'],
    ['Exponential', '#a#b^{X}', ['a', 'b'], 'ab\u02e3'],
    ['Logarithmic', '#a+#b\\ln X', ['a', 'b'], 'a + b ln x'],
    ['Power', '#aX^{#b}', ['a', 'b'], 'ax\u1d47'],
    ['Logistic', '\\frac{#c}{1+#ae^{-#bX}}', ['a', 'b', 'c'], 'c / (1 + ae\u207b\u1d47\u02e3)'],
    ['Sinusoidal', '#a\\sin\\left(#bX+#c\\right)+#d', ['a', 'b', 'c', 'd'], 'a sin(bx + c) + d']
  ];

  // Names some row already defines, so a regression's parameters can
  // steer clear of them.
  function definedNames() {
    var names = {};
    rows.forEach(function (r) {
      if (r.kind === 'table') {
        r.columns.forEach(function (c) { names[c.field.latex()] = true; });
        return;
      }
      if (!r.field) return;
      var m = /^([A-Za-z](?:_\{?[A-Za-z0-9]+\}?)?)(?:\\left\(.*\\right\))?=/.exec(r.field.latex());
      if (m) names[m[1]] = true;
      var fit = /\\sim/.test(r.field.latex()) ? r.field.latex() : '';
      if (fit) FITS.forEach(function (f) { f[2].forEach(function (p) { if (fit.indexOf(p) >= 0) names[p] = true; }); });
    });
    return names;
  }

  function regressionLatex(xName, yName, fit) {
    var taken = definedNames();
    var used = fit[2].some(function (p) { return taken[p]; });
    // a, b → a_1, b_1, or the first subscript that is free.
    var n = 0;
    if (used) {
      n = 1;
      while (fit[2].some(function (p) { return taken[p + '_' + n]; })) n++;
    }
    var body = fit[1].replace(/#([a-z])/g, function (all, p) { return n ? p + '_' + n : p; });
    // x in the model is the table's first column, so a product such as
    // m x_1 keeps a space.
    body = body.replace(/X/g, ' ' + xName + ' ').replace(/ +/g, ' ').replace(/ (?=[+^}=]|$)/g, '');
    return yName + '\\sim ' + body.trim();
  }

  var TABLE_TOOLS_HTML =
    '<div class="table-tools"><select class="st-menu" title="Statistics for this table">' +
    '<option value="">Statistics…</option></select></div>';

  function fillTableMenu(t) {
    var sel = t.el.querySelector('.st-menu');
    var names = t.columns.map(function (c) { return c.field.latex(); }).filter(function (n) { return n; });
    var key = names.join('|');
    if (sel.dataset.key === key) return;
    sel.dataset.key = key;
    sel.innerHTML = '<option value="">Statistics…</option>';
    var group = function (label, items) {
      var g = document.createElement('optgroup');
      g.label = label;
      items.forEach(function (it) {
        var o = document.createElement('option');
        o.value = it[0];
        o.textContent = it[1];
        g.appendChild(o);
      });
      sel.appendChild(g);
    };
    var plain = function (n) { return quantityText(n.replace(/_\{?([^}]*)\}?/, '$1')); };
    group('Summary', names.map(function (n) { return ['stats|' + n, 'Summary of ' + plain(n)]; }));
    group('Plot', names.reduce(function (out, n) {
      return out.concat([
        ['histogram|' + n, 'Histogram of ' + plain(n)],
        ['dotplot|' + n, 'Dot plot of ' + plain(n)],
        ['boxplot|' + n, 'Box plot of ' + plain(n)]
      ]);
    }, []));
    if (names.length >= 2) {
      var x = names[0];
      group('Fit ' + names.slice(1).map(plain).join(', ') + ' against ' + plain(x),
        FITS.map(function (f, i) { return ['fit|' + i, f[0] + ': ' + plain(names[1]) + ' ~ ' + f[3]]; }));
    }
  }

  function bindTableTools(t) {
    var sel = t.el.querySelector('.st-menu');
    sel.addEventListener('focus', function () { fillTableMenu(t); });
    sel.addEventListener('mousedown', function () { fillTableMenu(t); });
    sel.addEventListener('change', function () {
      var v = sel.value;
      sel.value = '';
      if (!v) return;
      var parts = v.split('|');
      var latex;
      if (parts[0] === 'fit') {
        var names = t.columns.map(function (c) { return c.field.latex(); });
        latex = regressionLatex(names[0], names[1], FITS[Number(parts[1])]);
      } else {
        latex = '\\operatorname{' + parts[0] + '}\\left(' + parts[1] + '\\right)';
      }
      addRowAfter(t, latex);
    });
  }

  // A number as typed into a cell: 1.5e3 becomes 1.5·10³, and thousands
  // separators go.
  function cellLatex(text) {
    var s = text.trim().replace(/^"|"$/g, '').replace(/,(?=\d{3}(\D|$))/g, '');
    var m = /^([+-]?\d*\.?\d+)[eE]([+-]?\d+)$/.exec(s);
    if (m) return m[1] + '\\cdot10^{' + m[2] + '}';
    return s.replace(/^\+/, '');
  }
  function numeric(text) {
    var s = text.trim().replace(/^"|"$/g, '').replace(/,(?=\d{3}(\D|$))/g, '');
    return s === '' || /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(s);
  }

  // Rows of cells from text copied out of Excel or Google Sheets (tabs),
  // or a CSV file (commas). Null when it isn't a grid of numbers.
  function parseGrid(text, csv) {
    var lines = text.replace(/\r\n?/g, '\n').replace(/\n+$/, '').split('\n');
    var sep = text.indexOf('\t') >= 0 ? '\t' : csv || /,/.test(lines[0]) ? ',' : null;
    if (!sep || (lines.length < 2 && sep === ',')) {
      if (lines.length < 2) return null;
      sep = '\t';
    }
    var grid = lines.map(function (l) {
      if (sep !== ',') return l.split(sep);
      // Quoted CSV fields may hold commas.
      var out = [], cur = '', q = false;
      for (var i = 0; i < l.length; i++) {
        var ch = l.charAt(i);
        if (ch === '"') q = !q;
        else if (ch === ',' && !q) { out.push(cur); cur = ''; }
        else cur += ch;
      }
      out.push(cur);
      return out;
    });
    // A header row of words is dropped.
    var header = null;
    if (grid.length > 1 && !grid[0].every(numeric)) header = grid.shift();
    if (!grid.length || !grid.every(function (r) { return r.every(numeric); })) return null;
    var width = grid.reduce(function (w, r) { return Math.max(w, r.length); }, 0);
    return { header: header, rows: grid, width: width };
  }

  // Puts a grid of numbers into table `t` from column `ci`, row `ri`,
  // adding rows and columns as needed.
  function fillTable(t, ci, ri, g) {
    t.filling = true;
    while (t.columns.length < ci + g.width) addColumn(t, nextColumnName(t));
    while (t.nrows < ri + g.rows.length) addTableRow(t);
    g.rows.forEach(function (r, i) {
      r.forEach(function (v, j) { t.columns[ci + j].cells[ri + i].latex(cellLatex(v)); });
    });
    t.filling = false;
    growTable(t);
    sendRows();
  }

  // A table made from a grid of numbers, in place of row `at`.
  function tableFromGrid(at, g) {
    var t = addTable(at);
    // addTable gives two columns and one row to start.
    fillTable(t, 0, 0, g);
    tableFocus(t, 0, 0);
    return t;
  }

  // Pasting copied cells into a table fills it from the cell; pasting them
  // into an empty expression makes a table there.
  document.addEventListener('paste', function (e) {
    if (document.body.classList.contains('doc-view')) return;
    var text = e.clipboardData && e.clipboardData.getData('text/plain');
    if (!text || looksLikeDesmos(text)) return;
    var cellBox = e.target.closest && e.target.closest('.table-row');
    var g = parseGrid(text, false);
    if (!g) return;
    if (cellBox) {
      var t = rows.filter(function (r) { return r.el === cellBox; })[0];
      if (!t) return;
      var ci = -1, ri = -1;
      t.columns.forEach(function (c, i) {
        c.cells.forEach(function (f, j) {
          if (f.el().contains(e.target) || f.el().classList.contains('mq-focused')) { ci = i; ri = j; }
        });
      });
      if (ci < 0) return;
      e.preventDefault();
      e.stopPropagation();
      fillTable(t, ci, ri, g);
      return;
    }
    var i = activeIndex();
    var row = rows[i];
    if (!row || row.kind || !row.field || row.field.latex() !== '') return;
    e.preventDefault();
    e.stopPropagation();
    row.el.parentNode.removeChild(row.el);
    rows.splice(i, 1);
    tableFromGrid(i, g);
    renumber();
  }, true);

  // ☰ → Open CSV as table: a file picker in the panel, read here.
  var csvInput = document.createElement('input');
  csvInput.type = 'file';
  csvInput.accept = '.csv,.tsv,.txt,text/csv';
  csvInput.style.display = 'none';
  document.body.appendChild(csvInput);
  csvInput.addEventListener('change', function () {
    var file = csvInput.files && csvInput.files[0];
    csvInput.value = '';
    if (!file) return;
    var reader = new FileReader();
    reader.onload = function () {
      var g = parseGrid(String(reader.result), /\.csv$/i.test(file.name));
      if (!g) {
        showToast(file.name + ' has no table of numbers to open');
        return;
      }
      // Into an empty last row, or a new one at the end.
      var at = rows.length;
      var last = rows[rows.length - 1];
      if (last && !last.kind && last.field && last.field.latex() === '') {
        at = rows.length - 1;
        last.el.parentNode.removeChild(last.el);
        rows.splice(at, 1);
      }
      tableFromGrid(at, g);
      renumber();
    };
    reader.readAsText(file);
  });
  function openCsv() { csvInput.click(); }

  var toastTimer = 0;
  function showToast(message) {
    toast.textContent = message;
    toast.classList.add('open');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { toast.classList.remove('open'); }, 3500);
  }

  // ---- Deleting graphs and documents ----------------------------------------

  // One "Delete …?" box for both views, in the style of Desmos's own
  // confirmations. Files go to the Recycle Bin (the Trash on a Mac), so a
  // slip can be undone from there.
  var deleteBox = document.getElementById('confirm-delete');
  var deleteYes = null;
  var deleteFocus = null;
  function binName() { return window.GRAPHCALC_MAC ? 'Trash' : 'Recycle Bin'; }
  function askDelete(title, text, yes) {
    deleteYes = yes;
    deleteFocus = document.activeElement;
    deleteBox.querySelector('h2').textContent = title;
    deleteBox.querySelector('.text').textContent = text;
    deleteBox.classList.add('open');
    deleteBox.querySelector('.cancel').focus();
  }
  function closeDelete(confirmed) {
    if (!deleteBox.classList.contains('open')) return;
    deleteBox.classList.remove('open');
    var yes = deleteYes;
    deleteYes = null;
    if (deleteFocus && deleteFocus.focus && document.contains(deleteFocus)) deleteFocus.focus();
    deleteFocus = null;
    if (confirmed && yes) yes();
  }
  deleteBox.addEventListener('mousedown', function (e) {
    e.stopPropagation();
    if (e.target === deleteBox) { e.preventDefault(); closeDelete(false); }
  });
  deleteBox.querySelector('.cancel').addEventListener('click', function () { closeDelete(false); });
  deleteBox.querySelector('.go').addEventListener('click', function () { closeDelete(true); });
  // While the box is up no other shortcut runs; Esc cancels, and Enter
  // presses the focused button (Cancel, unless Tab moved to Delete).
  window.addEventListener('keydown', function (e) {
    if (!deleteBox.classList.contains('open')) return;
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); closeDelete(false); }
    else if (e.key === 'Tab') {
      e.preventDefault();
      var b = deleteBox.querySelectorAll('button');
      (document.activeElement === b[0] ? b[1] : b[0]).focus();
    }
  }, true);
  window.confirmDelete = {
    ask: askDelete,
    bin: binName,
  };

  // ☰ → Delete graph…: the engine says which file is open.
  function confirmGraphDelete(info) {
    if (!info || info.unsaved || !info.path) {
      showToast('This graph isn\u2019t saved to a file, so there is nothing to delete.');
      return;
    }
    askDelete('Delete \u201c' + info.name + '\u201d?',
      'The graph file moves to the ' + binName() + ', where you can restore it. ' +
      'A new, empty graph takes its place.',
      function () { send({ type: 'deleteGraphConfirmed', path: info.path }); });
  }

