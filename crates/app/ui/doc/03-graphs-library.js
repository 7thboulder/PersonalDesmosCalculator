// Math document view, part 3 of 4 (graph blocks, undo, library, title,
// switching views). The parts run as one script: this continues the closure
// opened in 01-lines.js.
  // ---- The whole document --------------------------------------------------

  // ---- Graph blocks --------------------------------------------------------

  // A graph block draws its rows with the calculator's engine, off screen,
  // as an image. Rows that came from a line of the document follow that
  // line (src is its id), and the live definitions above the block are
  // there too, so a = 3 on a live line above sets a.
  var GRAPH_HEIGHT = 320;
  var graphSeq = 0;
  var editingGraph = null;

  function defaultView() { return { x: 0, y: 0, w: 20 }; }

  function lineById(id) {
    return lines.filter(function (l) { return l.kind === 'math' && l.id === id; })[0] || null;
  }

  // The block's rows with linked rows brought up to date, and the live
  // definitions above it that its rows don't make themselves.
  function graphRows(line, forEditing) {
    var own = line.rows.map(function (r) {
      var copy = Object.assign({}, r);
      var from = r.src ? lineById(r.src) : null;
      if (from) copy.latex = evalLatex(from.field.latex());
      return copy;
    });
    var named = {};
    own.forEach(function (r) {
      var n = definedName(r.latex || '');
      if (n) named[n] = true;
    });
    var latest = {};
    var order = [];
    lines.slice(0, indexOf(line)).forEach(function (l) {
      if (l.kind !== 'math' || !l.live) return;
      var latex = evalLatex(l.field.latex());
      var n = definedName(latex);
      if (!n || named[n]) return;
      if (!(n in latest)) order.push(n);
      latest[n] = { latex: latex, src: l.id };
    });
    var context = order.map(function (n, k) {
      var r = { latex: latest[n].latex, src: latest[n].src };
      if (!forEditing) { r.id = CONTEXT_ID + k; r.hidden = true; }
      return r;
    });
    return context.concat(own);
  }

  function makeGraph(block, at) {
    var el = lineShell('graph');
    el.tabIndex = 0;
    var line = {
      kind: 'graph', el: el, id: block.id || newId(),
      rows: (block.rows || []).filter(function (r) { return r && typeof r === 'object'; }),
      view: block.view && block.view.w > 0 ? block.view : defaultView(),
      height: block.height > 0 ? block.height : GRAPH_HEIGHT,
      // Its own wrench-menu settings, as Desmos keeps per graph.
      settings: block.settings && typeof block.settings === 'object' ? block.settings : {},
      shown: null, inflight: false, again: false
    };
    var box = document.createElement('div');
    box.className = 'dgraph';
    box.style.height = line.height + 'px';
    var img = document.createElement('img');
    img.alt = 'Graph';
    img.draggable = false;
    box.appendChild(img);
    var bar = document.createElement('div');
    bar.className = 'dgraph-bar';
    [['open', 'Open in graph view', function () { openGraph(line); }],
      ['home', 'Reset the view', function () { line.view = defaultView(); changed(); drawGraph(line); }],
      ['grid', '', function () {
        line.settings = Object.assign({}, line.settings, { polarMode: !line.settings.polarMode, showGrid: true });
        showGridButton(line);
        changed();
        drawGraph(line);
      }],
      ['remove', 'Remove the graph', function () {
        var i = indexOf(line);
        removeLine(line);
        focusLine(Math.min(i, lines.length - 1), 'end');
        changed();
      }]].forEach(function (b) {
      var btn = document.createElement('button');
      btn.className = 'dgraph-' + b[0];
      btn.textContent = b[1];
      btn.addEventListener('mousedown', function (e) { e.preventDefault(); });
      btn.addEventListener('click', b[2]);
      bar.appendChild(btn);
    });
    box.appendChild(bar);
    line.gridButton = bar.querySelector('.dgraph-grid');
    showGridButton(line);
    var note = document.createElement('div');
    note.className = 'dgraph-note';
    box.appendChild(note);
    el.appendChild(box);
    line.box = box;
    line.img = img;
    line.note = note;

    // Drag to pan, scroll to zoom about the pointer, as on the graph.
    var drag = null;
    box.addEventListener('mousedown', function (e) {
      if (e.button !== 0 || e.target.closest('button')) return;
      e.preventDefault();
      el.focus();
      drag = { x: e.clientX, y: e.clientY, view: Object.assign({}, line.view) };
    });
    window.addEventListener('mousemove', function (e) {
      if (!drag) return;
      var per = drag.view.w / box.clientWidth;
      var ys = drag.view.ys || 1;
      line.view = Object.assign({}, drag.view, { x: drag.view.x - (e.clientX - drag.x) * per, y: drag.view.y + (e.clientY - drag.y) * per * ys });
      placeImage(line);
      drawGraph(line);
    });
    window.addEventListener('mouseup', function () {
      if (!drag) return;
      drag = null;
      changed();
    });
    box.addEventListener('wheel', function (e) {
      e.preventDefault();
      var r = box.getBoundingClientRect();
      var per = line.view.w / r.width;
      // A log graph's paper is stretched up by its own ys.
      var ys = line.view.ys || 1;
      var px = e.clientX - r.left - r.width / 2;
      var py = e.clientY - r.top - r.height / 2;
      var wx = line.view.x + px * per;
      var wy = line.view.y - py * per * ys;
      var f = Math.pow(1.0015, e.deltaY);
      var w = Math.min(1e12, Math.max(1e-9, line.view.w * f));
      per = w / r.width;
      line.view = Object.assign({}, line.view, { x: wx - px * per, y: wy + py * per * ys, w: w });
      placeImage(line);
      drawGraph(line);
      clearTimeout(line.wheelTimer);
      line.wheelTimer = setTimeout(changed, 300);
    }, { passive: false });
    box.addEventListener('dblclick', function (e) {
      if (!e.target.closest('button')) openGraph(line);
    });

    el.addEventListener('keydown', function (e) {
      if (e.target !== el) return;
      var i = indexOf(line);
      var handled = true;
      if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') focusLine(i - 1, 'end');
      else if (e.key === 'ArrowDown' || e.key === 'ArrowRight') {
        if (i + 1 < lines.length) focusLine(i + 1, 'start');
        else focusLine(i + 1, 'start', newMath('', i + 1));
      } else if (e.key === 'Enter' && !e.ctrlKey && !e.altKey) {
        if (e.shiftKey) openGraph(line);
        else { focusLine(i + 1, 'start', newMath('', i + 1)); changed(); }
      } else if (e.key === 'Backspace' || e.key === 'Delete') {
        removeLine(line);
        focusLine(e.key === 'Backspace' ? Math.max(0, i - 1) : Math.min(i, lines.length - 1), 'end');
        changed();
      } else handled = false;
      if (handled) { e.preventDefault(); e.stopPropagation(); }
    });
    insertLine(line, at);
    setTimeout(function () { drawGraph(line); }, 0);
    return line;
  }

  // While a new image is drawn, the last one moves with the view.
  function placeImage(line) {
    var s = line.shown;
    if (!s) return;
    var w = line.box.clientWidth;
    var k = s.w / line.view.w;
    var dx = (s.x - line.view.x) / line.view.w * w;
    var dy = -(s.y - line.view.y) / (line.view.w * (line.view.ys || 1)) * w;
    line.img.style.transform = 'translate(' + dx + 'px,' + dy + 'px) scale(' + k + ')';
  }

  // Asks the engine for the block's picture; one request at a time.
  // The grid switch names the grid it changes to.
  function showGridButton(line) {
    var polar = !!line.settings.polarMode;
    line.gridButton.textContent = polar ? 'Cartesian grid' : 'Polar grid';
    line.gridButton.title = polar ? 'Show a Cartesian grid' : 'Show a polar grid';
  }

  function drawGraph(line) {
    if (indexOf(line) < 0) return;
    if (line.inflight) { line.again = true; return; }
    var width = line.box.clientWidth;
    if (!width) { setTimeout(function () { drawGraph(line); }, 100); return; }
    var ask = {
      type: 'docGraph', id: line.id, rows: graphRows(line, false), view: Object.assign({}, line.view),
      settings: line.settings,
      width: Math.round(width * scale()), height: Math.round(line.height * scale()), scale: scale()
    };
    // Nothing changed since the picture showing was drawn.
    var key = JSON.stringify(ask);
    if (key === line.drawnKey) return;
    line.inflight = true;
    line.again = false;
    line.seq = ++graphSeq;
    line.asked = ask.view;
    line.askedKey = key;
    ask.seq = line.seq;
    send(ask);
  }

  // Sharp on screen and in print.
  function scale() { return Math.max(2, window.devicePixelRatio || 1); }

  function graphRendered(reply) {
    var line = lines.filter(function (l) { return l.kind === 'graph' && l.id === reply.id; })[0];
    if (!line || reply.seq !== line.seq) return;
    line.inflight = false;
    if (reply.png) {
      line.img.src = reply.png;
      line.shown = line.asked;
      line.drawnKey = line.askedKey;
      placeImage(line);
      line.note.textContent = '';
    } else if (reply.error) {
      line.note.textContent = reply.error;
    }
    var empty = !line.rows.length;
    line.el.classList.toggle('empty', empty);
    if (empty) line.note.textContent = 'Graph a live line with its Graph button, or open this in the graph view to add curves.';
    if (line.again) drawGraph(line);
  }

  function redrawGraphs() {
    lines.forEach(function (l) { if (l.kind === 'graph') drawGraph(l); });
  }

  // The Graph button: the line goes into the graph block under it (or under
  // its group of steps), which is made if there is none.
  function graphLine(line) {
    if (!line || line.kind !== 'math') return;
    if (!line.live) setLive([line], true);
    var i = indexOf(line);
    var end = i;
    while (end + 1 < lines.length && lines[end + 1].kind === 'math' && lines[end + 1].step) end++;
    var block = lines[end + 1] && lines[end + 1].kind === 'graph' ? lines[end + 1] : null;
    if (!block) block = makeGraph({}, end + 1);
    var have = block.rows.some(function (r) { return r.src === line.id; });
    if (!have) block.rows.push({ latex: evalLatex(line.field.latex()), src: line.id });
    changed();
    drawGraph(block);
    block.el.scrollIntoView({ block: 'nearest' });
  }

  // Opens the block in the graph view; its rows come back as they change
  // and its view when Done.
  function openGraph(line) {
    editingGraph = { line: line, sent: graphRows(line, true) };
    send({
      type: 'graphEdit', rows: editingGraph.sent, view: line.view, settings: line.settings,
      title: titleEl.value || 'Untitled'
    });
    show(false);
  }

  function graphEdited(msg) {
    var e = editingGraph;
    if (!e || indexOf(e.line) < 0) { editingGraph = null; return; }
    // A row keeps its link to a line while it reads the same.
    var linked = {};
    e.sent.forEach(function (r) { if (r.src) linked[r.latex] = r.src; });
    e.line.rows = (msg.rows || []).filter(function (r) {
      return r && (r.latex || r.note || r.table || r.matrix);
    }).map(function (r) {
      var copy = Object.assign({}, r);
      delete copy.id;
      if (!copy.src && linked[copy.latex]) copy.src = linked[copy.latex];
      return copy;
    });
    if (msg.view && msg.view.w > 0) e.line.view = msg.view;
    if (msg.settings && typeof msg.settings === 'object') {
      e.line.settings = msg.settings;
      showGridButton(e.line);
    }
    if (msg.done) editingGraph = null;
    changed();
    drawGraph(e.line);
  }

  function serialize() {
    var out = {
      format: 'graphcalc-document',
      version: 1,
      title: titleEl.value,
      lines: lines.map(function (l) {
        if (l.kind === 'math') {
          var m = { type: 'math', latex: l.field.latex() };
          if (l.step) m.step = true; else m.id = l.id;
          if (l.live) m.live = true;
          return m;
        }
        if (l.kind === 'graph') {
          var g = { type: 'graph', id: l.id, rows: l.rows, view: l.view, height: l.height };
          if (Object.keys(l.settings).length) g.settings = l.settings;
          return g;
        }
        if (l.kind === 'end') return { type: 'end', env: l.env };
        var text = lineText(l);
        if (l.kind === 'heading') return { type: 'heading', level: l.level, text: text };
        if (l.env) return { type: 'text', text: text, env: l.env };
        return { type: 'text', text: text };
      })
    };
    if (docComplex) out.complex = docComplex;
    return out;
  }

  // Brackets in every line are sized together once all lines are in.
  // (Still loading meanwhile, so sizing them isn't an edit.)
  function build(doc) {
    loading++;
    try {
      MQ.deferReflows(function () { buildNow(doc); });
    } finally {
      loading--;
    }
  }

  function buildNow(doc) {
    loading++;
    lines.slice().forEach(removeLine);
    titleEl.value = doc.title || '';
    docComplex = doc.complex && typeof doc.complex.letters === 'string'
      ? { letters: doc.complex.letters, all: !!doc.complex.all } : null;
    showComplex();
    (doc.lines || []).forEach(function (l, i) {
      if (l.type === 'text' && ENV_NAMES[l.env]) setEnv(newText(l.text, 'text', 1, i), l.env);
      else if (l.type === 'end') makeEnd(ENV_NAMES[l.env] ? l.env : 'proof', i);
      else if (l.type === 'text') newText(l.text, 'text', 1, i);
      else if (l.type === 'heading') newText(l.text, 'heading', l.level || 1, i);
      else if (l.type === 'graph') makeGraph(l, i);
      else newMath(l.latex || '', i, { step: !!l.step, id: l.id, live: !!l.live });
    });
    if (!lines.length) newMath('', 0);
    loading--;
    scheduleLayout();
    scheduleEval();
  }

  function isBlank(doc) {
    return !doc.title && doc.lines.every(function (l) { return !(l.latex || l.text); });
  }

  function changed() {
    if (loading) return;
    scheduleLayout();
    scheduleEval();
    dirty = true;
    snapshot();
    showStatus('Edited');
    clearTimeout(saveTimer);
    saveTimer = setTimeout(save, SAVE_MS);
  }

  function save() {
    clearTimeout(saveTimer);
    saveTimer = null;
    if (!dirty) return;
    var doc = serialize();
    // A new document gets its file once it has something in it.
    if (!path && isBlank(doc)) { dirty = false; return; }
    if (saving) { saveAgain = true; return; }
    saving = true;
    dirty = false;
    send({ type: 'docSave', path: path, doc: doc });
  }

  function flush() {
    if (saveTimer || dirty) save();
  }

  function showStatus(text, error) {
    statusEl.textContent = text;
    statusEl.classList.toggle('error', !!error);
  }

  function fileName(p) {
    return String(p || '').split(/[\\/]/).pop().replace(/\.gcdoc$/i, '');
  }

  function newDocument() {
    flush();
    path = null;
    dirty = false;
    build({ title: '', lines: [] });
    forgetHistory();
    send({ type: 'docNew' });
    showStatus('');
    renderLibrary();
    focusLine(0, 'start');
  }

  // ---- Undo ----------------------------------------------------------------

  var history = [];
  var historyAt = -1;
  var lastChange = 0;
  var undoButton = document.getElementById('doc-undo');
  var redoButton = document.getElementById('doc-redo');

  // What each history entry holds, kept beside it so a snapshot compares
  // strings instead of parsing the previous entry back.
  var historyDocs = [];
  var historyMeta = [];

  function snapshot() {
    var doc = JSON.stringify(serialize());
    var state = '{"doc":' + doc + ',"focus":' + JSON.stringify(lastFocus === undefined ? null : lastFocus) + '}';
    var now = Date.now();
    if (history[historyAt] && historyDocs[historyAt] === doc) return;
    history.length = historyAt + 1;
    historyDocs.length = historyAt + 1;
    historyMeta.length = historyAt + 1;
    // Typing in one line merges into one step; a new or removed line, or a
    // different line, starts the next step.
    var prev = historyMeta[historyAt] || null;
    var sameLine = prev && prev.focus === lastFocus && prev.lines === lines.length;
    if (!(historyAt > 0 && sameLine && now - lastChange < MERGE_MS)) {
      history.push(null);
      historyDocs.push(null);
      historyMeta.push(null);
    }
    historyAt = history.length - 1;
    history[historyAt] = state;
    historyDocs[historyAt] = doc;
    historyMeta[historyAt] = { focus: lastFocus, lines: lines.length };
    lastChange = now;
    showUndo();
  }

  function forgetHistory() {
    var doc = JSON.stringify(serialize());
    history = ['{"doc":' + doc + ',"focus":0}'];
    historyDocs = [doc];
    historyMeta = [{ focus: 0, lines: lines.length }];
    historyAt = 0;
    lastChange = 0;
    showUndo();
  }

  function undoTo(at) {
    if (at < 0 || at >= history.length || at === historyAt) return;
    // Undo returns to the line that changed; redo goes to the redone one.
    var focus = JSON.parse(history[Math.max(at, historyAt)]).focus;
    historyAt = at;
    var state = JSON.parse(history[at]);
    build(state.doc);
    // Rebuilt lines serialize as the entry did; keep its own text so the
    // next snapshot compares like with like.
    historyDocs[at] = JSON.stringify(serialize());
    lastChange = 0;
    dirty = true;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(save, SAVE_MS);
    showUndo();
    focusLine(Math.min(focus, lines.length - 1), 'end');
  }

  function showUndo() {
    undoButton.disabled = historyAt <= 0;
    redoButton.disabled = historyAt >= history.length - 1;
  }
  undoButton.addEventListener('click', function () { undoTo(historyAt - 1); });
  redoButton.addEventListener('click', function () { undoTo(historyAt + 1); });

  // ---- Library sidebar -----------------------------------------------------

  function when(ms) {
    if (!ms) return '';
    var d = new Date(ms);
    var now = new Date();
    if (d.toDateString() === now.toDateString()) {
      return 'Today ' + d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
    }
    return d.toLocaleDateString([], { month: 'short', day: 'numeric', year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric' });
  }

  function samePath(a, b) {
    return !!a && !!b && String(a).toLowerCase() === String(b).toLowerCase();
  }

  function renderLibrary() {
    deleteButton.disabled = !path;
    var q = searchEl.value.trim().toLowerCase();
    listEl.textContent = '';
    var items = library.items.filter(function (it) {
      return !q || it.name.toLowerCase().indexOf(q) >= 0 || (it.group || '').toLowerCase().indexOf(q) >= 0;
    });
    if (!items.length) {
      var empty = document.createElement('div');
      empty.className = 'empty';
      empty.textContent = q ? 'No documents match.' : 'No documents yet. Start typing and this one is saved here.';
      listEl.appendChild(empty);
      return;
    }
    var groups = {};
    var order = [];
    items.forEach(function (it) {
      var g = it.group || '';
      if (!groups[g]) { groups[g] = []; order.push(g); }
      groups[g].push(it);
    });
    order.sort(function (a, b) { return a === '' ? -1 : b === '' ? 1 : a.localeCompare(b); });
    order.forEach(function (g) {
      if (g) {
        var head = document.createElement('div');
        head.className = 'group';
        head.textContent = g;
        listEl.appendChild(head);
      }
      groups[g].forEach(function (it) {
        var el = document.createElement('div');
        el.className = 'item' + (samePath(it.path, path) ? ' on' : '');
        el.title = it.path;
        var name = document.createElement('span');
        name.className = 'name';
        name.textContent = it.name;
        var w = document.createElement('span');
        w.className = 'when';
        w.textContent = when(it.modified);
        el.appendChild(name);
        el.appendChild(w);
        // Desmos's graph list shows a delete button on the row under the
        // mouse; this does the same.
        var del = document.createElement('button');
        del.className = 'delete';
        del.title = 'Delete ' + it.name;
        del.innerHTML = TRASH_ICON;
        del.addEventListener('click', function (e) {
          e.stopPropagation();
          deleteDocument(it.path, it.name);
        });
        el.appendChild(del);
        el.addEventListener('click', function () {
          if (samePath(it.path, path)) return;
          flush();
          send({ type: 'docOpen', path: it.path });
        });
        listEl.appendChild(el);
      });
    });
  }
  searchEl.addEventListener('input', renderLibrary);

  var TRASH_ICON = '<svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">' +
    '<path d="M2.5 4h11M6 4V2.6h4V4M4 4l.7 9.4h6.6L12 4M6.6 6.5v4.6M9.4 6.5v4.6" fill="none" ' +
    'stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>';

  // Asks first, then the engine moves the file to the Recycle Bin (the
  // Trash on a Mac). Deleting the open document leaves a new, empty one.
  function deleteDocument(p, name) {
    if (!p || !window.confirmDelete) return;
    flush();
    window.confirmDelete.ask('Delete \u201c' + (name || fileName(p)) + '\u201d?',
      'The document moves to the ' + window.confirmDelete.bin() + ', where you can restore it.',
      function () {
        if (samePath(p, path)) {
          // Nothing more may be written to it once it is gone.
          clearTimeout(saveTimer);
          saveTimer = null;
          dirty = false;
          saveAgain = false;
        }
        send({ type: 'docDelete', path: p });
      });
  }

  function deleted(info) {
    if (!samePath(info.path, path)) return;
    path = null;
    dirty = false;
    clearTimeout(saveTimer);
    saveTimer = null;
    build({ title: '', lines: [] });
    forgetHistory();
    send({ type: 'docNew' });
    showStatus('Deleted ' + fileName(info.path));
    renderLibrary();
    if (visible()) focusLine(0, 'start');
  }

  deleteButton.addEventListener('click', function () {
    if (path) deleteDocument(path, fileName(path));
  });

  document.getElementById('doc-new').addEventListener('click', newDocument);
  document.getElementById('doc-open').addEventListener('click', function () {
    flush();
    send({ type: 'docOpen', path: null });
  });
  document.getElementById('doc-save-as').addEventListener('click', saveAs);
  document.getElementById('doc-side-toggle').addEventListener('click', function () {
    root.classList.toggle('side-closed');
  });

  function saveAs() {
    flush();
    send({ type: 'docSaveAs', doc: serialize() });
  }

  // ---- Title ---------------------------------------------------------------

  titleEl.addEventListener('input', changed);
  titleEl.addEventListener('change', function () {
    if (path) send({ type: 'docRename', path: path, title: titleEl.value });
  });
  titleEl.addEventListener('keydown', function (e) {
    if (e.key === 'Enter' || e.key === 'ArrowDown') {
      e.preventDefault();
      focusLine(0, 'start');
    }
  });

  // Clicking below the last line goes to it, or starts a new one.
  document.getElementById('doc-tail').addEventListener('mousedown', function (e) {
    e.preventDefault();
    var last = lines[lines.length - 1];
    if (last && isEmpty(last)) focusLine(lines.length - 1, 'end');
    else focusLine(lines.length, 'start', newMath('', lines.length));
  });

  // Ctrl+Alt+P: the next "Problem N" heading, with a math line under it.
  function insertProblem() {
    var n = 0;
    lines.forEach(function (l) {
      var m = l.kind === 'heading' && /^problem\s+(\d+)/i.exec(lineText(l));
      if (m) n = Math.max(n, +m[1]);
    });
    var at = Math.min(lastFocus + 1, lines.length);
    var current = lines[lastFocus];
    if (current && isEmpty(current)) {
      at = lastFocus;
      removeLine(current);
    }
    newText('Problem ' + (n + 1), 'heading', 1, at);
    var math = newMath('', at + 1);
    focusLine(at + 1, 'start', math);
    changed();
  }

  // ---- Switching views -----------------------------------------------------

  // The Daily problems page shares this view's place; any switch of view
  // leaves it (it opens itself again over the document).
  function dailyShowing() { return document.body.classList.contains('daily-view'); }

  function show(doc) {
    var was = visible();
    if (window.daily) window.daily.toggle(false);
    document.body.classList.toggle('doc-view', doc);
    if (doc !== was) send({ type: 'view', view: doc ? 'doc' : 'graph' });
    if (doc) {
      setTimeout(function () {
        if (!dailyShowing()) focusLine(Math.min(lastFocus, lines.length - 1), 'end');
      }, 0);
    } else {
      flush();
    }
  }

  root.querySelectorAll('#views button').forEach(function (b) {
    b.addEventListener('click', function () {
      if (b.dataset.view === 'daily') { if (window.daily) window.daily.open(); }
      else if (b.dataset.view === 'practice') { if (window.practice) window.practice.open(); }
      else show(b.dataset.view === 'doc');
    });
  });

  function openHelp(open) {
    helpBox.classList.toggle('open', open);
  }
  document.getElementById('doc-help').addEventListener('click', function () { openHelp(true); });
  helpBox.querySelector('.close').addEventListener('click', function () { openHelp(false); });
  helpBox.addEventListener('mousedown', function (e) { if (e.target === helpBox) openHelp(false); });

  // Keys for the document. They run before the graph panel's own shortcuts,
  // which stand aside while the document shows.
  window.addEventListener('keydown', function (e) {
    var ctrl = e.ctrlKey || e.metaKey;
    var k = e.key.toLowerCase();
    if (ctrl && e.altKey && !e.shiftKey && (k === 'd' || k === 'g')) {
      e.preventDefault();
      e.stopPropagation();
      show(k === 'd');
      return;
    }
    if (!visible() || dailyShowing()) return;
    var handled = true;
    if (helpBox.classList.contains('open') && e.key === 'Escape') openHelp(false);
    else if (scBox.classList.contains('open') && e.key === 'Escape') closeShortcuts();
    else if (pdfBox.classList.contains('open') && e.key === 'Escape') closePdf();
    else if (e.key === 'Escape' && !ctrl && cancelSolves()) handled = true;
    else if (e.key === 'F9' && !ctrl && !e.altKey) checkAll();
    else if (ctrl && !e.altKey && k === 'l' && !scBox.classList.contains('open')) {
      var cur = currentLine();
      if (cur && cur.kind === 'math') {
        var list = e.shiftKey ? groupOf(cur) : [cur];
        setLive(list, !cur.live);
      }
    } else if (ctrl && e.altKey && !e.shiftKey && k === 's') {
      solveLine(currentLine(), null);
    } else if (ctrl && e.altKey && !e.shiftKey && k === 'a') {
      solveLine(currentLine(), 'analyze');
    } else if (ctrl && e.shiftKey && !e.altKey && k === 'g') {
      graphLine(currentLine());
    }
    else if (ctrl && !e.altKey && !e.shiftKey && k === 'p') openPdf();
    else if (scBox.classList.contains('open') && !(ctrl && e.altKey)) handled = false;
    else if (ctrl && !e.altKey && (k === 'z' || k === 'y') && e.target !== searchEl) {
      if (k === 'y' || e.shiftKey) undoTo(historyAt + 1); else undoTo(historyAt - 1);
    } else if (ctrl && !e.altKey && k === 's') {
      if (e.shiftKey) saveAs();
      else { dirty = true; save(); }
    } else if (ctrl && !e.altKey && !e.shiftKey && k === 'o') {
      flush();
      send({ type: 'docOpen', path: null });
    } else if (ctrl && !e.altKey && !e.shiftKey && k === 'n') {
      newDocument();
    } else if (ctrl && !e.altKey && (k === '/' || k === '?')) {
      openHelp(!helpBox.classList.contains('open'));
    } else if (ctrl && e.altKey && !e.shiftKey && k === 'p') {
      insertProblem();
    } else {
      handled = false;
    }
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  }, true);

