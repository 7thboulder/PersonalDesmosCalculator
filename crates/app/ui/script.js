// Python script rows: + → python script. The code runs in Python 3.12 with
// numpy and scipy (inside the app) when Ctrl+Enter or ▶ is pressed, again
// whenever the graph changes when Auto is on, and on each ticker tick when
// Ticker is on. What it prints shows under it; the rows it makes (calc.row,
// calc.points, calc.curve …) appear right after it, marked, and the next
// run replaces them; calc.set moves sliders.
(function () {
  'use strict';
  var panel = window.panel;
  if (!panel || !panel.list) return;

  var EXAMPLE = '# Sliders and rows are Python names here: a, f(x), L …\n' +
    '# calc.row(), calc.curve(), calc.set() write to the graph. Ctrl+Enter runs.\n' +
    'xs = np.linspace(-5, 5, 200)\n' +
    'calc.curve(xs, np.sin(xs))\n';

  var running = {};      // script id → its run number while it runs
  var again = {};        // script id → run once more when this run ends
  var runCount = 0;
  var stopSent = {};     // script id → its stop was sent after its row went      // numbers runs, so Stop names the one it means
  var tickCount = 0;

  function scripts() {
    return panel.rows().filter(function (r) { return r.kind === 'script'; });
  }

  function add(at, saved) {
    saved = saved || {};
    var el = document.createElement('div');
    el.className = 'row script-row';
    el.innerHTML =
      '<div class="tab"><span class="index"></span></div>' +
      '<div class="body">' +
      '<div class="script-bar">' +
      '<button class="script-run" title="Run (Ctrl+Enter); while running, Stop (Esc)">▶ Run</button>' +
      '<label title="Run again whenever another row or a slider changes"><input type="checkbox" class="script-auto"> Auto</label>' +
      '<label title="Run on every tick of the ticker (+ → ticker)"><input type="checkbox" class="script-tick"> Ticker</label>' +
      '<span class="script-status"></span>' +
      '<button class="script-help" title="Python guide in the reference panel">?</button>' +
      '</div>' +
      '<div class="script-editor"><pre class="script-lines" aria-hidden="true"></pre>' +
      '<textarea class="script-code" spellcheck="false" wrap="off"></textarea></div>' +
      '<pre class="script-output" hidden></pre>' +
      '</div>' +
      '<button class="remove" title="Delete">&#x2715;</button>';
    var row = {
      kind: 'script',
      id: panel.newId(),
      el: el,
      indexEl: el.querySelector('.index'),
      text: el.querySelector('.script-code'),
      lines: el.querySelector('.script-lines'),
      out: el.querySelector('.script-output'),
      status: el.querySelector('.script-status'),
      auto: !!saved.auto,
      onTick: !!saved.tick,
      lastInputs: null
    };
    var area = row.text;
    area.value = typeof saved.code === 'string' ? saved.code : EXAMPLE;
    el.querySelector('.script-auto').checked = row.auto;
    el.querySelector('.script-tick').checked = row.onTick;
    var rows = panel.rows();
    var target = rows[at];
    if (target) panel.list.insertBefore(el, target.el); else panel.list.appendChild(el);
    rows.splice(at, 0, row);
    fit(row);

    area.addEventListener('input', function () { fit(row); panel.sendRows(); });
    area.addEventListener('scroll', function () { row.lines.scrollTop = area.scrollTop; });
    area.addEventListener('keydown', function (e) {
      if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
        // While it runs: stop it and run the new code.
        e.preventDefault();
        if (running[row.id]) { again[row.id] = true; stop(row); } else run(row);
      } else if (e.key === 'Tab' && !e.shiftKey) {
        // Four spaces, as Python is written.
        e.preventDefault();
        insert(area, '    ');
      } else if (e.key === 'Enter') {
        // A new line keeps the indent, one more after a colon.
        e.preventDefault();
        var before = area.value.slice(0, area.selectionStart);
        var line = before.slice(before.lastIndexOf('\n') + 1);
        var indent = /^\s*/.exec(line)[0];
        if (/:\s*$/.test(line)) indent += '    ';
        insert(area, '\n' + indent);
      } else if (e.key === 'Escape') {
        // Esc stops a running script; pressed again, it leaves the editor.
        if (running[row.id]) stop(row); else area.blur();
      }
      e.stopPropagation();
    });
    el.querySelector('.script-run').addEventListener('click', function () {
      if (running[row.id]) { delete again[row.id]; stop(row); } else run(row);
    });
    el.querySelector('.script-auto').addEventListener('change', function (e) {
      row.auto = e.target.checked;
      panel.sendRows();
      if (row.auto) run(row);
    });
    el.querySelector('.script-tick').addEventListener('change', function (e) {
      row.onTick = e.target.checked;
      panel.sendRows();
    });
    el.querySelector('.script-help').addEventListener('click', function () {
      if (window.reference) window.reference.show(true, 'Python scripts');
    });
    el.addEventListener('focusin', function () { panel.setActive(row); });
    el.querySelector('.remove').addEventListener('click', function () {
      delete again[row.id];
      if (running[row.id]) { stop(row); stopSent[row.id] = true; }
      clearGenerated(row);
      panel.removeRow(row);
    });
    panel.renumber();
    return row;
  }

  function insert(area, text) {
    var s = area.selectionStart, e = area.selectionEnd;
    area.value = area.value.slice(0, s) + text + area.value.slice(e);
    area.selectionStart = area.selectionEnd = s + text.length;
    area.dispatchEvent(new Event('input'));
  }

  function fit(row) {
    var area = row.text;
    area.style.height = 'auto';
    area.style.height = Math.max(60, area.scrollHeight + 2) + 'px';
    numberLines(row);
  }

  // The gutter: one number per line, the error's line marked.
  function numberLines(row) {
    var n = row.text.value.split('\n').length;
    var html = '';
    for (var i = 1; i <= n; i++) {
      html += (i === row.errorLine ? '<span class="error-line">' + i + '</span>' : i) + '\n';
    }
    row.lines.innerHTML = html;
    row.lines.scrollTop = row.text.scrollTop;
  }

  function saved(row) {
    return {
      id: row.id, latex: '',
      script: { code: row.text.value, auto: row.auto || undefined, tick: row.onTick || undefined }
    };
  }

  // ---- Running ---------------------------------------------------------------

  function run(row, tick) {
    if (running[row.id]) {
      again[row.id] = true;
      return;
    }
    runCount += 1;
    running[row.id] = runCount;
    row.stopping = false;
    row.el.classList.add('running');
    row.el.querySelector('.script-run').textContent = '■ Stop';
    row.status.textContent = 'Running… (Esc stops)';
    panel.send({ type: 'runScript', id: row.id, run: runCount, code: row.text.value, tick: tick || tickCount });
  }

  function stop(row) {
    if (!running[row.id] || row.stopping) return;
    row.stopping = true;
    if (row.status) row.status.textContent = 'Stopping…';
    panel.send({ type: 'stopScript', id: row.id, run: running[row.id] });
  }

  // Scripts whose rows are gone (deleted, or another graph opened) stop.
  function stopMissing() {
    var here = {};
    scripts().forEach(function (r) { here[r.id] = true; });
    Object.keys(running).forEach(function (id) {
      if (!here[id] && !stopSent[id]) {
        stopSent[id] = true;
        delete again[id];
        panel.send({ type: 'stopScript', id: Number(id), run: running[id] });
      }
    });
  }

  // The script so far, while it runs (each time.sleep or calc.update()):
  // its output, its rows and the sliders it has moved since last time.
  // The app sends the next only once this one is shown (scriptShown), so a
  // fast animation never queues up more than the window can draw.
  function progress(reply) {
    try { showProgress(reply); } finally { panel.send({ type: 'scriptShown' }); }
  }

  function showProgress(reply) {
    var row = scripts().filter(function (r) { return r.id === reply.id; })[0];
    if (!row || !running[row.id] || row.stopping) return;
    var out = reply.output || '';
    row.out.hidden = !out;
    showOutput(row.out, out);
    row.out.scrollTop = row.out.scrollHeight;
    applySets(reply.set || {});
    var key = JSON.stringify(reply.rows || []);
    if (key !== row.progressRows) {
      row.progressRows = key;
      replaceGenerated(row, reply.rows || []);
    }
    row.lastInputs = inputsKey();
    panel.sendRows();
  }

  function done(reply) {
    var row = scripts().filter(function (r) { return r.id === reply.id; })[0];
    delete running[reply.id];
    delete stopSent[reply.id];
    if (!row) return;
    row.progressRows = null;
    row.stopping = false;
    row.el.classList.remove('running');
    row.el.querySelector('.script-run').textContent = '▶ Run';
    if (reply.stopped && reply.keep) {
      // Stopped before it began, or Python had to be ended: what it showed stays.
      row.status.textContent = 'Stopped';
      if (again[row.id]) { delete again[row.id]; run(row); }
      return;
    }
    var err = reply.error;
    var out = reply.output || '';
    if (err) out += (out && !/\n$/.test(out) ? '\n' : '') + (err.line ? 'Line ' + err.line + ': ' : '') + err.message;
    row.out.hidden = !out;
    showOutput(row.out, out);
    row.out.classList.toggle('has-error', !!err);
    row.el.classList.toggle('has-error', !!err);
    row.status.textContent = err ? 'Error' : reply.stopped ? 'Stopped after ' + seconds(reply.ms) : 'Ran in ' + (reply.ms || 0) + ' ms';
    row.errorLine = err && err.line ? err.line : 0;
    numberLines(row);
    if (err && err.line) selectLine(row.text, err.line);
    applySets(reply.set || {});
    replaceGenerated(row, reply.rows || []);
    row.lastInputs = inputsKey();
    panel.sendRows();
    if (again[row.id]) {
      delete again[row.id];
      run(row);
    }
  }

  function seconds(ms) {
    return ((ms || 0) / 1000).toFixed(1) + ' s';
  }

  // Printed output: text, with typeset math wherever the script printed
  // Solve answers, steps or calc.math (they arrive between \x03 marks).
  function showOutput(el, out) {
    el.textContent = '';
    out.split('\x03').forEach(function (part, i) {
      if (!part) return;
      if (i % 2 === 0) { el.appendChild(document.createTextNode(part)); return; }
      var span = document.createElement('span');
      span.className = 'script-math';
      el.appendChild(span);
      try { MathQuill.getInterface(2).StaticMath(span).latex(part); } catch (e) { span.textContent = part; }
    });
  }

  function selectLine(area, n) {
    if (document.activeElement !== area) return;
    var lines = area.value.split('\n');
    var start = 0;
    for (var i = 0; i < n - 1 && i < lines.length; i++) start += lines[i].length + 1;
    area.setSelectionRange(start, start + (lines[n - 1] || '').length);
  }

  // calc.set: the row name = value is rewritten (a slider moves).
  function applySets(sets) {
    Object.keys(sets).forEach(function (name) {
      var latex = sets[name];
      var target = panel.rows().filter(function (r) {
        if (r.kind || !r.field || r.generated) return false;
        var l = r.field.latex();
        var eq = l.indexOf('=');
        return eq > 0 && plainName(l.slice(0, eq)) === name;
      })[0];
      if (target) {
        var l = target.field.latex();
        target.field.latex(l.slice(0, l.indexOf('=')) + '=' + latex);
      }
    });
  }

  // a_{1} and a_1 and \alpha are the engine's a_1 and alpha.
  function plainName(latex) {
    return latex.replace(/\\left|\\right/g, '').replace(/[{}\s]/g, '').replace(/^\\/, '');
  }

  function generatedAfter(row) {
    var rows = panel.rows();
    var out = [];
    for (var i = panel.indexOf(row) + 1; i < rows.length && rows[i].generated; i++) out.push(rows[i]);
    return out;
  }

  function clearGenerated(row) {
    var rows = panel.rows();
    generatedAfter(row).forEach(function (g) {
      g.el.parentNode.removeChild(g.el);
      rows.splice(rows.indexOf(g), 1);
    });
  }

  // The rows a run made replace the last run's, right under the script.
  function replaceGenerated(row, made) {
    var old = generatedAfter(row);
    var same = old.length === made.length && old.every(function (g, i) {
      return g.field.latex() === made[i].latex;
    });
    if (same) return;
    clearGenerated(row);
    var at = panel.indexOf(row) + 1;
    made.forEach(function (m, i) {
      var r = panel.addRow(m.latex, at + i);
      panel.applyStyle(r, m);
      panel.markGenerated(r);
      panel.paintRow(r);
    });
    panel.renumber();
  }

  // ---- Auto and ticker ---------------------------------------------------------

  // What auto scripts depend on: every row but scripts and what they made.
  function inputsKey() {
    return JSON.stringify(panel.rows().filter(function (r) {
      return r.kind !== 'script' && !r.generated && r.field;
    }).map(function (r) { return r.field.latex(); }));
  }

  var autoTimer = 0;
  function rowsChanged() {
    if (panel.isLoading()) return;
    stopMissing();
    clearTimeout(autoTimer);
    autoTimer = setTimeout(function () {
      var key = inputsKey();
      scripts().forEach(function (s) {
        if (s.auto && s.lastInputs !== key && !running[s.id]) run(s);
      });
    }, 250);
  }

  function ticking() {
    return scripts().some(function (s) { return s.onTick; });
  }

  function tick() {
    tickCount += 1;
    scripts().forEach(function (s) {
      // A tick waits for the last run, so slow scripts don't pile up.
      if (s.onTick && !running[s.id]) run(s, tickCount);
    });
  }

  // ---- From the reference panel ------------------------------------------------

  var lastScript = null;
  document.addEventListener('focusin', function (e) {
    var area = e.target.closest && e.target.closest('.script-code');
    if (area) lastScript = scripts().filter(function (r) { return r.text === area; })[0] || null;
  });

  function endIndex() {
    var rows = panel.rows();
    var at = rows.length;
    if (at > 0 && !rows[at - 1].kind && rows[at - 1].field && rows[at - 1].field.latex() === '') at -= 1;
    return at;
  }

  // A guide snippet: typed into the script used last, or a new one.
  function insertCode(code) {
    var row = lastScript && scripts().indexOf(lastScript) >= 0 ? lastScript : null;
    if (!row) {
      row = add(endIndex(), { code: '' });
    }
    var area = row.text;
    area.focus();
    var before = area.value.slice(0, area.selectionStart);
    insert(area, (before && !/\n$/.test(before) ? '\n' : '') + code + '\n');
    fit(row);
  }

  // An example: its rows, then its script, at the end of the graph; run.
  function example(ex) {
    var at = endIndex();
    // Rows naming something the graph has already are left out.
    var named = {};
    panel.rows().forEach(function (r) {
      if (r.kind || !r.field) return;
      var m = /^([^=]+)=/.exec(r.field.latex());
      if (m) named[plainName(m[1].replace(/\\left\(.*$/, ''))] = true;
    });
    var rows = (ex.rows || []).filter(function (latex) {
      var m = /^([^=]+)=/.exec(latex);
      return !(m && named[plainName(m[1].replace(/\\left\(.*$/, ''))]);
    });
    rows.forEach(function (latex, i) { panel.addRow(latex, at + i); });
    var row = add(at + rows.length, { code: ex.code, auto: ex.auto, tick: ex.tick });
    panel.renumber();
    panel.sendRows();
    row.el.scrollIntoView({ block: 'nearest' });
    run(row);
  }

  window.scriptRows = {
    add: add, saved: saved, ticking: ticking, tick: tick, rowsChanged: rowsChanged,
    insertCode: insertCode, example: example
  };
  window.engine.scriptDone = done;
  window.engine.scriptProgress = progress;
})();
