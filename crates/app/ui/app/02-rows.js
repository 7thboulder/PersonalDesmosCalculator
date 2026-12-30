// Expression list, part 2 of 6 (numbers, sliders, style menu, rows). The
// parts run as one script: this continues the closure opened in 01-setup.js.
  // ---- Numbers -------------------------------------------------------------

  // Shortest decimal for v with at most `places` places: 2.50 -> 2.5, -0 -> 0.
  function formatNumber(v, places) {
    var s = v.toFixed(Math.max(0, Math.min(10, places)));
    if (s.indexOf('.') >= 0) s = s.replace(/0+$/, '').replace(/\.$/, '');
    return s === '-0' ? '0' : s;
  }

  function placesFor(step) {
    return Math.max(0, Math.ceil(-Math.log10(step) - 1e-9));
  }

  // Snaps a slider value to its step, or to a resolution fine enough for
  // dragging when it has none.
  function sliderValue(row, v) {
    var s = row.slider;
    if (s.step > 0) {
      v = s.min + Math.round((v - s.min) / s.step) * s.step;
      // Extra places absorb float noise (0.1 * 3); trailing zeros are trimmed.
      return formatNumber(v, placesFor(s.step) + 3);
    }
    return formatNumber(v, placesFor((s.max - s.min) / 1000));
  }

  function parseLimit(text) {
    var t = String(text).trim().replace(/−/g, '-');
    if (t === '') return null;
    var v = Number(t);
    return isFinite(v) ? v : null;
  }

  // ---- Sliders -------------------------------------------------------------

  // `exact` keeps v as given (already rounded by the engine for a dragged
  // point) unless the slider has a step to snap to.
  function setSlider(row, v, exact) {
    var latex = row.field.latex();
    var eq = latex.indexOf('=');
    if (eq < 0) return;
    var text = exact && !(row.slider.step > 0) ? formatNumber(v, 10) : sliderValue(row, v);
    // Keep the left side exactly as typed, and replace only the number.
    row.settingSlider = true;
    row.field.latex(latex.slice(0, eq) + '=' + text);
    row.settingSlider = false;
  }

  function refreshSliderBox(row) {
    var s = row.slider;
    row.minEl.textContent = formatNumber(s.min, 10).replace('-', '−');
    row.maxEl.textContent = formatNumber(s.max, 10).replace('-', '−');
    row.range.min = String(s.min);
    row.range.max = String(s.max);
    row.range.step = s.step > 0 ? String(s.step) : 'any';
    if (row.result && row.result.slider != null) row.range.value = String(row.result.slider);
  }

  function openLimits(row) {
    var s = row.slider;
    row.limMin.value = formatNumber(s.min, 10);
    row.limMax.value = formatNumber(s.max, 10);
    row.limStep.value = s.step > 0 ? formatNumber(s.step, 10) : '';
    row.el.classList.add('limits-open');
  }

  function applyLimits(row) {
    var min = parseLimit(row.limMin.value);
    var max = parseLimit(row.limMax.value);
    var step = parseLimit(row.limStep.value);
    if (min != null && max != null && max > min) {
      row.slider.min = min;
      row.slider.max = max;
    }
    row.slider.step = step != null && step > 0 ? step : null;
    refreshSliderBox(row);
  }

  var lastTick = null;
  function tick(now) {
    var playing = rows.filter(function (r) { return r.playing; });
    if (playing.length === 0) { lastTick = null; return; }
    var dt = lastTick == null ? 0 : Math.min(0.1, (now - lastTick) / 1000);
    lastTick = now;
    playing.forEach(function (r) {
      // The engine has not said what this row is yet.
      if (!r.result || r.result.slider == null) return;
      var s = r.slider;
      var span = s.max - s.min;
      if (r.playPos == null) r.playPos = r.result.slider;
      var mode = s.loop || 'bounce';
      if (mode !== 'bounce') r.playDir = 1;
      r.playPos += r.playDir * span * dt * (s.speed || 1) / PLAY_SECONDS;
      var done = false;
      if (mode === 'bounce') {
        // Back and forth between the limits, Desmos's default.
        if (r.playPos >= s.max) { r.playPos = s.max; r.playDir = -1; }
        if (r.playPos <= s.min) { r.playPos = s.min; r.playDir = 1; }
      } else if (mode === 'forward' && r.playPos >= s.max) {
        r.playPos = s.min;
      } else if (mode === 'once' && r.playPos >= s.max) {
        r.playPos = s.max;
        done = true;
      }
      setSlider(r, r.playPos);
      if (done) togglePlay(r);
    });
    requestAnimationFrame(tick);
  }

  // Desmos's play speeds, slowest first.
  var SPEEDS = [0.05, 0.1, 0.15, 0.2, 0.35, 0.5, 0.7, 1, 1.5, 2, 3, 4, 5, 10, 20];
  // Desmos's loop modes, in the order its loop button cycles through them.
  var LOOPS = [
    { mode: 'bounce', glyph: '\u21C4', title: 'Loop back and forth' },
    { mode: 'forward', glyph: '\u21BB', title: 'Loop forward' },
    { mode: 'once', glyph: '\u21E5', title: 'Play once' },
    { mode: 'forever', glyph: '\u221E', title: 'Play indefinitely' }
  ];

  function showPlayOptions(row) {
    var s = row.slider;
    var speed = s.speed || 1;
    row.speedEl.textContent = formatNumber(speed, 2) + '\u00D7';
    var loop = LOOPS.filter(function (l) { return l.mode === (s.loop || 'bounce'); })[0] || LOOPS[0];
    row.loopEl.textContent = loop.glyph;
    row.loopEl.title = loop.title;
  }

  function changeSpeed(row, by) {
    var speed = row.slider.speed || 1;
    // The nearest listed speed, then one step along.
    var at = 0;
    SPEEDS.forEach(function (v, i) {
      if (Math.abs(v - speed) < Math.abs(SPEEDS[at] - speed)) at = i;
    });
    row.slider.speed = SPEEDS[Math.max(0, Math.min(SPEEDS.length - 1, at + by))];
    showPlayOptions(row);
    sendRows();
  }

  function nextLoop(row) {
    var at = LOOPS.map(function (l) { return l.mode; }).indexOf(row.slider.loop || 'bounce');
    row.slider.loop = LOOPS[(at + 1) % LOOPS.length].mode;
    showPlayOptions(row);
    sendRows();
  }

  function togglePlay(row) {
    row.playing = !row.playing;
    row.playPos = null;
    // Playing once from the end starts again from the beginning.
    var s = row.slider;
    if (row.playing && s.loop === 'once' && row.result && row.result.slider >= s.max) {
      row.playPos = s.min;
    }
    if (row.playing) showPlayOptions(row);
    row.el.classList.toggle('playing', row.playing);
    if (row.playing && lastTick == null) requestAnimationFrame(tick);
  }

  // ---- Style menu ----------------------------------------------------------

  var menu = document.getElementById('style-menu');
  var menuRow = null;

  function buildMenu() {
    var colors = menu.querySelector('.colors');
    COLORS.forEach(function (c) {
      var b = document.createElement('button');
      b.className = 'color';
      b.style.background = c;
      b.dataset.color = c;
      b.title = c;
      colors.appendChild(b);
    });
    menu.addEventListener('mousedown', function (e) { e.stopPropagation(); });
    menu.addEventListener('click', function (e) {
      if (!menuRow) return;
      var t = e.target.closest('button');
      if (!t) return;
      if (t.dataset.color) menuRow.color = t.dataset.color;
      if (t.dataset.style) menuRow.style = t.dataset.style;
      if (t.dataset.point) menuRow.pointStyle = t.dataset.point;
      if (t.dataset.complex) menuRow.complex = t.dataset.complex;
      if (t.dataset.method) toolOf(menuRow).method = t.dataset.method;
      if (t.dataset.axis) toolOf(menuRow).axis = t.dataset.axis;
      if (t.dataset.fieldShow) fieldOf(menuRow).show = t.dataset.fieldShow;
      if (t.dataset.fieldLength) fieldOf(menuRow).length = t.dataset.fieldLength;
      paintTarget(menuRow);
      refreshMenu();
      sendRows();
    });
    menu.querySelector('.width').addEventListener('input', function (e) {
      if (!menuRow) return;
      menuRow.width = Number(e.target.value);
      sendRows();
    });
    menu.querySelector('.point-size').addEventListener('input', function (e) {
      if (!menuRow) return;
      menuRow.pointSize = Number(e.target.value);
      sendRows();
    });
    menu.querySelector('.opacity').addEventListener('input', function (e) {
      if (!menuRow) return;
      menuRow.opacity = Number(e.target.value);
      paintTarget(menuRow);
      sendRows();
    });
    menu.querySelector('.fill-opacity').addEventListener('input', function (e) {
      if (!menuRow) return;
      menuRow.fillOpacity = Number(e.target.value);
      sendRows();
    });
    menu.querySelector('.revolve-at').addEventListener('input', function (e) {
      if (!menuRow) return;
      var v = Number(e.target.value);
      if (!isFinite(v)) return;
      toolOf(menuRow).at = v;
      sendRows();
    });
    menu.querySelector('.revolve-at').addEventListener('keydown', function (e) { e.stopPropagation(); });
    menu.querySelector('.revolve-angle').addEventListener('input', function (e) {
      if (!menuRow) return;
      toolOf(menuRow).angle = Number(e.target.value);
      sendRows();
    });
    menu.querySelector('.revolve-slices').addEventListener('input', function (e) {
      if (!menuRow) return;
      toolOf(menuRow).slices = Number(e.target.value);
      sendRows();
    });
    menu.querySelector('.field-density').addEventListener('input', function (e) {
      if (!menuRow) return;
      fieldOf(menuRow).density = Number(e.target.value);
      sendRows();
    });
    ['magnitude', 'streamlines', 'particles'].forEach(function (key) {
      menu.querySelector('.field-' + key).addEventListener('change', function (e) {
        if (!menuRow) return;
        fieldOf(menuRow)[key] = e.target.checked;
        sendRows();
      });
    });
    menu.querySelector('.show-label').addEventListener('change', function (e) {
      if (!menuRow) return;
      menuRow.showLabel = e.target.checked;
      sendRows();
    });
    menu.querySelector('.label-size').addEventListener('change', function (e) {
      if (!menuRow) return;
      menuRow.labelSize = e.target.value || undefined;
      sendRows();
    });
    menu.querySelector('.label-place').addEventListener('change', function (e) {
      if (!menuRow) return;
      menuRow.labelPlace = e.target.value || undefined;
      sendRows();
    });
    menu.querySelector('.show-point').addEventListener('change', function (e) {
      if (!menuRow) return;
      menuRow.hidePoint = !e.target.checked || undefined;
      sendRows();
    });
    var labelText = menu.querySelector('.label-text');
    labelText.addEventListener('input', function (e) {
      if (!menuRow) return;
      menuRow.label = e.target.value;
      // Typing a label shows it.
      if (e.target.value) menuRow.showLabel = true;
      menu.querySelector('.show-label').checked = !!menuRow.showLabel;
      sendRows();
    });
    labelText.addEventListener('keydown', function (e) {
      e.stopPropagation();
      if (e.key === 'Enter' || e.key === 'Escape') e.target.blur();
    });
    var colorLatex = menu.querySelector('.color-latex');
    colorLatex.addEventListener('input', function (e) {
      if (!menuRow) return;
      menuRow.colorLatex = e.target.value.trim() || undefined;
      sendRows();
    });
    colorLatex.addEventListener('keydown', function (e) {
      e.stopPropagation();
      if (e.key === 'Enter' || e.key === 'Escape') e.target.blur();
    });
    menu.querySelector('.drag-mode').addEventListener('change', function (e) {
      if (!menuRow) return;
      menuRow.dragMode = e.target.value || undefined;
      sendRows();
    });
    ['dots', 'connect'].forEach(function (key) {
      menu.querySelector('.' + key).addEventListener('change', function (e) {
        if (!menuRow) return;
        menuRow[key] = e.target.checked;
        refreshMenu();
        sendRows();
      });
    });
    window.fractalMenu.build(menu.querySelector('.fractal-options'),
      function () { return menuRow; },
      function () {
        if (!menuRow) return;
        paintTarget(menuRow);
        sendRows();
      });
    document.addEventListener('mousedown', closeMenu);
  }

  function labelTextField() { return menu.querySelector('.label-text'); }

  function refreshMenu() {
    if (!menuRow) return;
    menu.querySelectorAll('.color').forEach(function (b) {
      b.classList.toggle('chosen', b.dataset.color === menuRow.color);
    });
    menu.querySelectorAll('[data-style]').forEach(function (b) {
      b.classList.toggle('chosen', b.dataset.style === menuRow.style);
      b.style.color = menuRow.color;
    });
    menu.querySelectorAll('[data-complex]').forEach(function (b) {
      b.classList.toggle('chosen', b.dataset.complex === menuRow.complex);
    });
    // A calculus tool's settings: a Riemann sum's method, a solid's axis.
    var tool = menuRow.toolOptions || {};
    menu.querySelectorAll('[data-method]').forEach(function (b) {
      b.classList.toggle('chosen', b.dataset.method === (tool.method || (document.querySelector('#mode button[data-mode="3d"].on') ? 'mid' : 'left')));
    });
    menu.querySelectorAll('[data-axis]').forEach(function (b) {
      b.classList.toggle('chosen', b.dataset.axis === (tool.axis || 'x'));
    });
    menu.querySelector('.axis-name').textContent = (tool.axis || 'x') === 'x' ? 'y' : 'x';
    if (document.activeElement !== menu.querySelector('.revolve-at')) {
      menu.querySelector('.revolve-at').value = String(tool.at || 0);
    }
    menu.querySelector('.revolve-angle').value = String(tool.angle == null ? 360 : tool.angle);
    menu.querySelector('.revolve-slices').value = String(tool.slices || 0);
    // A vector field's arrows and flow lines.
    var field = menuRow.vfield || {};
    menu.querySelectorAll('[data-field-show]').forEach(function (b) {
      b.classList.toggle('chosen', b.dataset.fieldShow === (field.show || 'both'));
    });
    menu.querySelectorAll('[data-field-length]').forEach(function (b) {
      b.classList.toggle('chosen', b.dataset.fieldLength === (field.length || 'equal'));
    });
    menu.querySelector('.field-density').value = String(field.density || 1);
    menu.querySelector('.field-magnitude').checked = !!field.magnitude;
    menu.querySelector('.field-streamlines').checked = !!field.streamlines;
    menu.querySelector('.field-particles').checked = !!field.particles;
    menu.querySelectorAll('[data-point]').forEach(function (b) {
      b.classList.toggle('chosen', b.dataset.point === menuRow.pointStyle);
      b.style.color = menuRow.color;
    });
    // Point rows get point options, curves line options, as in Desmos.
    // Points can also be joined by lines, so they get both.
    var r = menuRow.result || {};
    var points = menuRow.isColumn || !!r.points;
    menu.classList.toggle('has-points', points);
    menu.classList.toggle('has-lines', !!r.lines || !points || menuRow.connect);
    menu.classList.toggle('no-dots', points && !menuRow.dots);
    menu.querySelector('.dots').checked = menuRow.dots;
    menu.querySelector('.connect').checked = menuRow.connect;
    menu.querySelector('.point-size').value = String(menuRow.pointSize);
    // Labels and drag modes belong to point rows, not table columns.
    menu.classList.toggle('has-label', points && !menuRow.isColumn);
    menu.querySelector('.show-label').checked = !!menuRow.showLabel;
    if (document.activeElement !== labelTextField()) labelTextField().value = menuRow.label || '';
    menu.querySelector('.label-size').value = menuRow.labelSize || '';
    menu.querySelector('.label-place').value = menuRow.labelPlace || '';
    menu.querySelector('.show-point').checked = !menuRow.hidePoint;
    menu.querySelector('.drag-mode').value = menuRow.dragMode || '';
    var colorField = menu.querySelector('.color-latex');
    if (document.activeElement !== colorField) colorField.value = menuRow.colorLatex || '';
    menu.querySelector('.width').value = String(menuRow.width);
    menu.querySelector('.opacity').value = String(menuRow.opacity);
    menu.classList.toggle('has-fill', !!r.polygons);
    // A complex plot is drawn as colors or as a warped grid.
    menu.classList.toggle('has-complex', !!r.complex);
    menu.classList.toggle('has-field', !!r.field);
    // An escape-time fractal is colored by a gradient.
    menu.classList.toggle('has-fractal', !!r.fractal);
    if (r.fractal) window.fractalMenu.refresh();
    menu.classList.toggle('has-riemann', r.tool === 'riemann');
    menu.classList.toggle('has-revolve', r.tool === 'revolve');
    menu.querySelector('.fill-opacity').value = String(menuRow.fillOpacity);
  }

  // A step of working (a row starting with =, < or >) checked against the
  // rows above it: red with the likely mistake when it doesn't follow, and
  // the correct step for the first wrong one, hidden until asked for.
  var fixSeq = 0;
  function showCheck(row, check) {
    var el = row.el;
    var box = el.querySelector('.check');
    var status = check ? check.status : null;
    el.classList.toggle('step', !!check);
    el.classList.toggle('check-bad', status === 'bad');
    el.classList.toggle('check-carried', status === 'carried');
    el.classList.toggle('check-ok', status === 'ok');
    var reason = status === 'bad' ? check.reason
      : status === 'carried' ? 'Follows the row above, but carries its mistake forward' : '';
    box.querySelector('.check-reason').textContent = reason;
    var fixButton = box.querySelector('.show-fix');
    var fixKey = status === 'bad' && check.first && check.source ? check.source + '|' + !!check.equation : null;
    fixButton.style.display = fixKey && row.fixKey !== fixKey ? '' : 'none';
    if (row.fixKey !== fixKey) {
      box.querySelector('.fix-math').innerHTML = '';
      row.fixKey = null;
    }
    fixButton.disabled = false;
    fixButton.textContent = 'Show correct step';
    fixButton.onclick = function () {
      fixButton.disabled = true;
      fixButton.textContent = 'Working it out\u2026';
      row.fixToken = ++fixSeq;
      row.fixPending = fixKey;
      var context = rows.filter(function (x) {
        return x.field && x.field.latex && !x.el.classList.contains('step') && x.field.latex().trim();
      }).map(function (x) { return x.field.latex(); });
      send({ type: 'checkFix', token: row.fixToken, source: check.source, equation: !!check.equation, context: context });
    };
  }

  function fixed(reply) {
    var row = rows.filter(function (x) { return x.fixToken === reply.token; })[0];
    if (!row) return;
    var box = row.el.querySelector('.check');
    var out = box.querySelector('.fix-math');
    box.querySelector('.show-fix').style.display = 'none';
    row.fixKey = row.fixPending;
    if (reply.fix) {
      out.textContent = '';
      var span = document.createElement('span');
      out.appendChild(document.createTextNode('Correct step: '));
      out.appendChild(span);
      MQ.StaticMath(span).latex(reply.fix);
    } else {
      out.textContent = 'Solve can\u2019t work this step out';
    }
  }

  // The slice plane of a number over space, such as div F: which axis
  // it crosses and where, typed or dragged.
  function bindSlice(row) {
    var box = row.el.querySelector('.slice');
    var axis = box.querySelector('.slice-axis');
    var at = box.querySelector('.slice-at');
    var range = box.querySelector('.slice-range');
    var set = function (value, from) {
      var v = Number(value);
      if (!isFinite(v)) return;
      row.sliceAt = { axis: axis.value, at: v };
      if (from !== at) at.value = String(v);
      if (from !== range) {
        range.min = String(Math.min(-10, v));
        range.max = String(Math.max(10, v));
        range.value = String(v);
      }
      sendRows();
    };
    axis.addEventListener('change', function () { set(at.value, null); });
    at.addEventListener('input', function () { set(at.value, at); });
    range.addEventListener('input', function () { set(range.value, range); });
    [axis, at, range].forEach(function (c) {
      c.addEventListener('mousedown', function (e) { e.stopPropagation(); });
      c.addEventListener('keydown', function (e) { e.stopPropagation(); });
    });
    row.showSlice = function () {
      var s = row.sliceAt || { axis: 'z', at: 0 };
      axis.value = s.axis || 'z';
      at.value = String(s.at || 0);
      range.min = String(Math.min(-10, s.at || 0));
      range.max = String(Math.max(10, s.at || 0));
      range.value = String(s.at || 0);
    };
  }

  // A calculus tool row's settings, made on first change.
  function toolOf(t) {
    if (!t.toolOptions) t.toolOptions = {};
    return t.toolOptions;
  }

  // A vector field row's settings, made on first change.
  function fieldOf(t) {
    if (!t.vfield) t.vfield = {};
    return t.vfield;
  }

  function openMenu(target) {
    menuRow = target;
    var box = target.swatch.getBoundingClientRect();
    menu.style.top = Math.min(box.top, window.innerHeight - 230) + 'px';
    menu.style.left = (box.right + 8) + 'px';
    menu.classList.add('open');
    refreshMenu();
    // A tall menu (a fractal's) stays on screen.
    var height = menu.offsetHeight;
    if (box.top + height > window.innerHeight - 8) {
      menu.style.top = Math.max(8, window.innerHeight - height - 8) + 'px';
    }
  }

  function closeMenu() {
    menu.classList.remove('open');
    menuRow = null;
  }

  // ---- Rows ----------------------------------------------------------------

  function paintTarget(t) {
    if (t.isColumn) paintColumn(t);
    else if (t.kind === 'matrix') paintMatrix(t);
    else paintRow(t);
  }

  // Click a color circle to hide or show; hold it (or right-click) for the
  // style menu, as in Desmos.
  function bindSwatch(target) {
    var swatch = target.swatch;
    var pressTimer = null, longPressed = false;
    swatch.addEventListener('mousedown', function (e) {
      if (e.button !== 0) return;
      e.stopPropagation();
      e.preventDefault();
      longPressed = false;
      pressTimer = setTimeout(function () {
        // Held still, the icon opens its menu; dragged, it moves the row.
        if (drag && drag.moved) return;
        longPressed = true;
        openMenu(target);
      }, LONG_PRESS_MS);
    });
    swatch.addEventListener('mouseup', function () { clearTimeout(pressTimer); });
    swatch.addEventListener('mouseleave', function () { clearTimeout(pressTimer); });
    swatch.addEventListener('click', function () {
      if (longPressed) return;
      target.hidden = !target.hidden;
      paintTarget(target);
      sendRows();
    });
    swatch.addEventListener('contextmenu', function (e) {
      e.preventDefault();
      openMenu(target);
    });
  }

  function newStyle() {
    return {
      color: COLORS[nextColor++ % COLORS.length],
      hidden: false,
      style: 'solid',
      width: DEFAULT_WIDTH,
      pointStyle: 'filled',
      pointSize: DEFAULT_POINT_SIZE,
      opacity: 1,
      fillOpacity: 0.4,
      dots: true,
      connect: false,
      complex: 'colors'
    };
  }

  // rgb(…) and hsv(…) rows show their colors as swatches.
  function showColors(row, colors) {
    var box = row.el.querySelector('.color-swatches');
    if (!colors.length) {
      if (box) box.parentNode.removeChild(box);
      return;
    }
    if (!box) {
      box = document.createElement('div');
      box.className = 'color-swatches';
      row.el.querySelector('.body').appendChild(box);
    }
    box.textContent = '';
    colors.slice(0, 50).forEach(function (c) {
      var s = document.createElement('span');
      s.style.background = c;
      s.title = c;
      box.appendChild(s);
    });
  }

  function paintRow(row) {
    // A color taken from a name (c = rgb(…)) shows as the engine found it.
    var shown = (row.colorLatex && row.result && row.result.colorOf) || row.color;
    row.swatch.style.borderColor = shown;
    row.swatch.style.background = window.fractalMenu.swatch(row) || (row.hidden ? '#fff' : shown);
    row.swatch.style.opacity = String(0.35 + 0.65 * row.opacity);
    row.swatch.title = row.hidden ? 'Show (hold for style)' : 'Hide (hold for style)';
    row.play.style.color = row.color;
  }

  // Shows what the engine said about a row.
  function showResult(row, r) {
    var key = JSON.stringify(r);
    if (key === row.resultKey) return;
    row.resultKey = key;
    row.result = r;
    var el = row.el;
    // A fractal's color circle shows its gradient.
    if (row.play && (!!r.fractal || row.wasFractal)) paintRow(row);
    row.wasFractal = !!r.fractal;

    var warn = r.error && r.kind !== 'empty';
    el.classList.toggle('has-error', !!warn);
    el.classList.toggle('not-yet', r.kind === 'notyet');
    row.warn.dataset.tip = r.error || '';

    var hasSlider = r.slider != null;
    el.classList.toggle('graphed', !!r.graphed && !warn);
    el.classList.toggle('slider', hasSlider);
    if (hasSlider) {
      el.querySelector('.lname').textContent = (r.name || '').replace(/_/g, '');
      var s = row.slider;
      if (r.slider > s.max) s.max = Math.ceil(r.slider);
      if (r.slider < s.min) s.min = Math.floor(r.slider);
      refreshSliderBox(row);
    } else if (row.playing) {
      togglePlay(row);
    }

    el.classList.toggle('action', r.kind === 'action' && !warn);

    var showValue = (r.value != null || r.fit != null) && !hasSlider && !warn;
    el.classList.toggle('has-value', showValue);
    if (showValue) row.valueMath.latex(r.fit != null ? r.fit : '=' + r.value);
    showColors(row, warn ? [] : (r.colors || []));
    if (row.colorLatex) paintRow(row);
    showMatrixValue(row, warn ? null : r.matrix);
    showTransform(row, r);
    showStats(row, r);
    showSummaryButton(row, r);

    var p = r.parameter;
    el.classList.toggle('has-domain', !!p);
    if (p) {
      if (!row.domainShown) {
        // First time: Desmos's defaults, which the engine applies anyway.
        row.settingDomain = true;
        row.domainMin.latex(row.domain ? row.domain[0] : p['default'][0]);
        row.domainMax.latex(row.domain ? row.domain[1] : p['default'][1]);
        row.settingDomain = false;
        row.domainShown = true;
      }
      MQ.StaticMath(el.querySelector('.dname')).latex(p.latex);
      var domainEl = el.querySelector('.domain');
      domainEl.classList.toggle('bad', !!p.error);
      domainEl.title = p.error || '';
    }

    // A differential equation's initial points, which its solution
    // curves pass through. The first time, one at (0, 1) to start from.
    var ode = r.ode;
    el.classList.toggle('has-seeds', !!ode);
    if (ode) {
      if (!row.seedsShown) {
        row.seedsShown = true;
        if (row.seeds == null) {
          // In space, a start is a point (x, y, z).
          row.seeds = ode.space ? '\\left(1,1,1\\right)' : '\\left(0,1\\right)';
          setTimeout(sendRows, 0);
        }
        row.settingSeeds = true;
        row.seedsField.latex(row.seeds);
        row.settingSeeds = false;
      }
      var seedsEl = el.querySelector('.seeds');
      seedsEl.classList.toggle('bad', !!ode.error);
      seedsEl.title = ode.error || '';
      showPhaseAxes(row, ode);
      showDerivs(row, ode);
      showSection(row, ode, r.section);
      var derivsEl = el.querySelector('.derivs');
      derivsEl.classList.toggle('bad', !!ode.derivsError);
      derivsEl.title = ode.derivsError || '';
    }

    showSim(row, r.pde);
    showOrbit(row, r.orbit);

    showCheck(row, r.check);

    // div F of a field in space shows on a plane the row moves.
    var hadSlice = el.classList.contains('has-slice');
    el.classList.toggle('has-slice', !!r.slice);
    if (r.slice && !hadSlice) row.showSlice();

    var missing = r.missing || [];
    el.classList.toggle('has-missing', missing.length > 0);
    row.missingButtons.innerHTML = '';
    missing.forEach(function (m) {
      row.missingButtons.appendChild(sliderButton(row, m.latex, [m]));
    });
    if (missing.length > 1) row.missingButtons.appendChild(sliderButton(row, null, missing, 'all'));
  }

  // A differential equation's quantities as plain text for the axis
  // menus: θ' for \theta'.
  var GREEK_TEXT = {
    alpha: 'α', beta: 'β', gamma: 'γ', delta: 'δ', epsilon: 'ε', zeta: 'ζ', eta: 'η',
    theta: 'θ', iota: 'ι', kappa: 'κ', lambda: 'λ', mu: 'μ', nu: 'ν', xi: 'ξ',
    pi: 'π', rho: 'ρ', sigma: 'σ', tau: 'τ', upsilon: 'υ', phi: 'φ', chi: 'χ',
    psi: 'ψ', omega: 'ω', Gamma: 'Γ', Delta: 'Δ', Theta: 'Θ', Lambda: 'Λ', Xi: 'Ξ',
    Pi: 'Π', Sigma: 'Σ', Phi: 'Φ', Psi: 'Ψ', Omega: 'Ω'
  };
  function quantityText(latex) {
    return latex.replace(/\\([A-Za-z]+) ?/g, function (m, n) { return GREEK_TEXT[n] || n; })
      .replace(/'/g, '′');
  }

  // Which quantity goes on each axis: y against x unless the person
  // picks others, such as y' against y for a phase portrait.
  function showPhaseAxes(row, ode) {
    var names = ode.names || [];
    var box = row.el.querySelector('.phase');
    box.style.display = names.length > 2 && !ode.field && !ode.space ? '' : 'none';
    var key = names.join('|');
    var selects = [box.querySelector('.ax-h'), box.querySelector('.ax-v')];
    if (row.axesKey !== key) {
      row.axesKey = key;
      selects.forEach(function (sel, which) {
        sel.innerHTML = '';
        names.forEach(function (n, k) {
          var o = document.createElement('option');
          o.value = String(k);
          o.textContent = quantityText(n);
          sel.appendChild(o);
        });
        sel.onchange = function () {
          // The latest analysis, and the axes as last picked (the analysis
          // of that pick may still be on its way).
          var before = row.result && row.result.ode ? row.result.ode : ode;
          var old = (row.axes || before.axes || [0, 1]).slice();
          var axes = old.slice();
          var k = Number(sel.value);
          // Picking the other axis's quantity swaps the two.
          if (axes[1 - which] === k) axes[1 - which] = axes[which];
          axes[which] = k;
          setAxes(row, before, old, axes);
        };
      });
    }
    var axes = ode.axes || [0, 1];
    selects[0].value = String(axes[0]);
    selects[1].value = String(axes[1]);
  }

  // Moves the initial points onto new axes, keeping where each solution
  // starts when the points are plain numbers: the quantities the axes
  // leave off go into their boxes.
  function setAxes(row, ode, old, axes) {
    var states = ode.states;
    var num = function (v) {
      var s = String(+(+v).toPrecision(6));
      return s.indexOf('e') >= 0 ? String(v) : s;
    };
    if (states && states.length) {
      var pts = states.map(function (st) {
        return '\\left(' + num(st[axes[0]]) + ',' + num(st[axes[1]]) + '\\right)';
      });
      row.seeds = pts.length === 1 ? pts[0] : '\\left[' + pts.join(',') + '\\right]';
      row.settingSeeds = true;
      row.seedsField.latex(row.seeds);
      row.settingSeeds = false;
      old.forEach(function (k) {
        if (axes.indexOf(k) >= 0) return;
        var vals = states.map(function (st) { return num(st[k]); });
        var same = vals.every(function (v) { return v === vals[0]; });
        var latex = same ? vals[0] : '\\left[' + vals.join(',') + '\\right]';
        if (k < 2) row.start[k] = latex;
        else {
          while (row.derivs.length <= k - 2) row.derivs.push('');
          row.derivs[k - 2] = latex;
        }
      });
    }
    row.axes = axes;
    row.derivsKey = '';
    sendRows();
  }

  // The starting values the initial points leave off: y'(x₀) to y⁽ⁿ⁻¹⁾(x₀)
  // for an equation of order n, and any quantity the axes don't show
  // (t₀ only when the equation reads t). One box each; what is typed in a
  // box is kept when it goes away, so nothing is lost.
  function showDerivs(row, ode) {
    var names = ode.names || [];
    var axes = ode.axes || [0, 1];
    var shown = [];
    names.forEach(function (n, k) {
      if (axes.indexOf(k) >= 0) return;
      if (k === 0 && ode.autonomous) return;
      // In space the start gives x, y and z: only t₀ can be left off.
      if (ode.space && k > 0) return;
      shown.push(k);
    });
    var key = names.join('|') + '/' + shown.join(',');
    if (row.derivsKey === key) return;
    row.derivsKey = key;
    var box = row.el.querySelector('.derivs');
    box.innerHTML = '';
    row.derivFields = [];
    var at = names[0] + '_0';
    shown.forEach(function (k) {
      var label = document.createElement('span');
      MQ.StaticMath(label).latex(k === 0 ? at + '=' : names[k] + '\\left(' + at + '\\right)=');
      var field = document.createElement('span');
      field.className = 'bound';
      box.appendChild(label);
      box.appendChild(field);
      var mf = MQ.MathField(field, Object.assign({}, MATH_OPTIONS, {
        handlers: {
          edit: function () {
            if (row.settingSeeds) return;
            if (k < 2) row.start[k] = mf.latex();
            else {
              while (row.derivs.length <= k - 2) row.derivs.push('');
              row.derivs[k - 2] = mf.latex();
            }
            sendRows();
          },
          enter: function () { row.field.focus(); }
        }
      }));
      row.settingSeeds = true;
      mf.latex((k < 2 ? row.start[k] : row.derivs[k - 2]) || '0');
      row.settingSeeds = false;
      row.derivFields.push(mf);
    });
  }

