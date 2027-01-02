// Expression list, part 4 of 6 (Solve, notes, long lists, tables,
// matrices). The parts run as one script: this continues the closure opened
// in 01-setup.js.
  // ---- Solve ---------------------------------------------------------------

  // Symbolic algebra runs only when the Solve button (or Ctrl+Alt+S) asks for
  // it, never while typing. The engine sends back the working, step by step.
  function requestSolve(row, op) {
    if (!row || row.kind) return;
    var latex = row.field.latex();
    row.solveLatex = latex;
    row.solveOp = op;
    row.el.classList.add('has-steps', 'solving');
    row.el.classList.remove('steps-stale');
    if (!row.stepsEl.firstChild) row.stepsEl.innerHTML = '<div class="steps-wait">Solving…</div>';
    send({ type: 'solve', id: row.id, latex: latex, op: op, complex: complexChoice() });
  }

  function closeSteps(row) {
    row.el.classList.remove('has-steps', 'solving', 'steps-stale');
    row.stepsEl.innerHTML = '';
    row.solveLatex = null;
  }

  function markStepsStale(row) {
    if (row.solveLatex == null) return;
    row.el.classList.toggle('steps-stale', row.field.latex() !== row.solveLatex);
  }

  // Words with maths between $ signs, as the engine writes its notes.
  function richText(el, text) {
    text.split('$').forEach(function (part, i) {
      var span = document.createElement('span');
      if (i % 2) {
        span.className = 'inline-math';
        el.appendChild(span);
        MQ.StaticMath(span).latex(part);
      } else {
        span.textContent = part;
        el.appendChild(span);
      }
    });
  }

  function mathBlock(className, latex) {
    var div = document.createElement('div');
    div.className = className;
    var span = document.createElement('span');
    div.appendChild(span);
    MQ.StaticMath(span).latex(latex);
    return div;
  }

  // A step note that starts with this is a section heading.
  var HEADING = '\u00a7 ';

  // The findings of a report that lists several (curve analysis): label,
  // maths, and a + button for the ones the graph can draw.
  function summaryTable(lines, add) {
    var box = document.createElement('div');
    box.className = 'steps-summary';
    lines.forEach(function (l) {
      var item = document.createElement('div');
      item.className = 'summary-item';
      var label = document.createElement('div');
      label.className = 'summary-label';
      label.textContent = l.label;
      item.appendChild(label);
      var body = document.createElement('div');
      body.className = 'summary-math';
      var span = document.createElement('span');
      body.appendChild(span);
      MQ.StaticMath(span).latex(l.latex);
      if (l.row && add) {
        var b = document.createElement('button');
        b.className = 'summary-add';
        b.textContent = '+';
        b.title = 'Add to the graph';
        b.addEventListener('mousedown', function (e) { e.preventDefault(); });
        b.addEventListener('click', function () { add(l.row); });
        body.appendChild(b);
      }
      item.appendChild(body);
      box.appendChild(item);
    });
    return box;
  }
  window.solveSummaryTable = summaryTable;
  window.solveHeading = HEADING;

  function showSteps(row, r) {
    row.el.classList.remove('solving');
    var box = row.stepsEl;
    box.innerHTML = '';
    var head = document.createElement('div');
    head.className = 'steps-head';
    (r.choices || []).forEach(function (c) {
      var b = document.createElement('button');
      b.className = 'chip' + (c.op === r.op ? ' on' : '');
      richText(b, c.label);
      b.addEventListener('mousedown', function (e) { e.preventDefault(); });
      b.addEventListener('click', function () { requestSolve(row, c.op); });
      head.appendChild(b);
    });
    var close = document.createElement('button');
    close.className = 'steps-close';
    close.title = 'Close the working';
    close.innerHTML = '&#x2715;';
    close.addEventListener('click', function () { closeSteps(row); });
    head.appendChild(close);
    box.appendChild(head);

    var stale = document.createElement('div');
    stale.className = 'steps-stale-note';
    stale.textContent = 'The expression changed. ';
    var again = document.createElement('button');
    again.textContent = 'Solve again';
    again.addEventListener('click', function () { requestSolve(row, row.solveOp); });
    stale.appendChild(again);
    box.appendChild(stale);

    // Curve analysis: the findings first, one per line, each with a + that
    // adds what it can draw to the graph; the working below, in sections
    // that open when clicked.
    var summary = r.summary || [];
    if (summary.length) box.appendChild(summaryTable(summary, function (latex) {
      addRow(latex, indexOf(row) + 1);
      sendRows();
    }));
    var list = document.createElement('ol');
    list.className = 'steps-list' + (summary.length ? ' sectioned' : '');
    var section = null;
    (r.steps || []).forEach(function (st) {
      var li = document.createElement('li');
      if (st.note && st.note.indexOf(HEADING) === 0) {
        li.className = 'step-heading' + (summary.length ? ' shut' : '');
        li.textContent = st.note.slice(HEADING.length);
        li.title = 'Show or hide this part of the working';
        var items = [];
        li.addEventListener('click', function () {
          var shut = li.classList.toggle('shut');
          items.forEach(function (it) { it.classList.toggle('hidden', shut); });
        });
        section = items;
        list.appendChild(li);
        return;
      }
      if (section) {
        section.push(li);
        if (summary.length) li.classList.add('hidden');
      }
      if (st.note) {
        var note = document.createElement('div');
        note.className = 'step-note';
        richText(note, st.note);
        li.appendChild(note);
      }
      if (st.latex) li.appendChild(mathBlock('step-math', st.latex));
      list.appendChild(li);
    });
    box.appendChild(list);

    if (r.result && !summary.length) {
      var res = mathBlock('steps-result', r.result);
      if (r.answer) {
        var add = document.createElement('button');
        add.className = 'steps-add';
        add.textContent = 'Add to graph';
        add.title = 'Add the answer as a new expression below';
        add.addEventListener('click', function () {
          addRow(r.answer, indexOf(row) + 1);
          sendRows();
        });
        res.appendChild(add);
      }
      box.appendChild(res);
    }
    if (r.error) {
      var err = document.createElement('div');
      err.className = 'steps-error';
      richText(err, r.error);
      box.appendChild(err);
    }
    markStepsStale(row);
  }

  // ---- Notes ---------------------------------------------------------------

  // A note: a row of plain text between expressions, as in Desmos. The engine
  // gets it as an empty row, so it draws nothing and has no result.
  function addNote(at, text) {
    var el = document.createElement('div');
    el.className = 'row note-row';
    el.innerHTML =
      '<div class="tab"><span class="index"></span></div>' +
      '<div class="body"><textarea class="note-text" rows="1" spellcheck="true"></textarea></div>' +
      '<button class="remove" title="Delete">&#x2715;</button>';
    var note = {
      kind: 'note',
      id: nextId++,
      el: el,
      indexEl: el.querySelector('.index'),
      text: el.querySelector('.note-text')
    };
    var area = note.text;
    area.value = text || '';
    var fit = function () {
      area.style.height = 'auto';
      area.style.height = area.scrollHeight + 'px';
    };
    var target = rows[at];
    if (target) list.insertBefore(el, target.el); else list.appendChild(el);
    rows.splice(at, 0, note);
    fit();
    area.addEventListener('input', function () { fit(); sendRows(); });
    area.addEventListener('keydown', function (e) {
      var i = indexOf(note);
      var start = area.selectionStart, end = area.selectionEnd;
      if (e.key === 'Enter' && !e.shiftKey) {
        // Enter starts a new expression below; Shift+Enter breaks the line.
        e.preventDefault();
        addRow('', i + 1).field.focus();
        sendRows();
      } else if (e.key === 'ArrowUp' && start === end &&
          area.value.lastIndexOf('\n', start - 1) < 0) {
        e.preventDefault();
        focusRow(i - 1, true, true);
      } else if (e.key === 'ArrowDown' && start === end &&
          area.value.indexOf('\n', start) < 0) {
        e.preventDefault();
        leaveDown(note);
      } else if (e.key === 'Backspace' && area.value === '' && rows.length > 1) {
        e.preventDefault();
        removeRow(note);
      }
    });
    el.addEventListener('focusin', function () { setActive(note); });
    el.querySelector('.remove').addEventListener('click', function () { removeRow(note); });
    renumber();
    return note;
  }

  // ---- Long lists ------------------------------------------------------------

  // A row this long (a script's thousands of points, say) shows a short
  // preview instead of being typeset: typesetting it took seconds or
  // minutes, and the graph needs only its LaTeX. Clicking or moving into the
  // row typesets it in full to edit. Until then row.big holds the LaTeX and
  // row.field.latex() gives it back.
  var BIG_LATEX = 3000;

  // Where each top-level item of the list at `open` (\left[) ends, and where
  // the list ends: commas and \right] at bracket depth 1.
  function listItems(latex, open) {
    var depth = 0, starts = [], ends = [];
    var re = /\\left|\\right|[{}]|,/g, m;
    re.lastIndex = open;
    while ((m = re.exec(latex))) {
      var t = m[0];
      if (t === '\\left' || t === '{') {
        depth += 1;
        if (depth === 1) starts.push(re.lastIndex + (t === '\\left' ? 1 : 0));
      } else if (t === '\\right' || t === '}') {
        depth -= 1;
        if (depth === 0) { ends.push(m.index); return { starts: starts, ends: ends, close: m.index }; }
      } else if (depth === 1) {
        ends.push(m.index);
        starts.push(m.index + 1);
      }
    }
    return null;
  }

  // Numbers to two decimal places, as the preview shows them.
  function roundedLatex(latex) {
    return latex.replace(/(-?)(\d+\.\d+)(?!\d)/g, function (_, sign, n) {
      var v = Number(Number(n).toFixed(2));
      return (v === 0 ? '' : sign) + String(v);
    });
  }

  // The preview: the first three items, …, the last; and how many there are.
  function bigPreview(latex) {
    var open = latex.indexOf('\\left[');
    var list = open < 0 ? null : listItems(latex, open);
    if (!list || list.starts.length < 5) return null;
    var item = function (i) { return latex.slice(list.starts[i], list.ends[i]); };
    var n = list.starts.length;
    var short = latex.slice(0, open) + '\\left[' + [item(0), item(1), item(2), '\\ldots', item(n - 1)].join(',') +
      latex.slice(list.close);
    var points = /^\\left\(/.test(item(0));
    return {
      latex: roundedLatex(short),
      note: n.toLocaleString('en-US') + (points ? ' points' : ' numbers') + ' \u00b7 click to edit'
    };
  }

  function bindBig(row) {
    var field = row.field;
    var real = field.latex;
    var box = document.createElement('div');
    box.className = 'big-preview';
    box.title = 'Shown shortened, to two decimal places; the graph uses every number in full. Click to edit it all';
    box.innerHTML = '<span class="big-math"></span><span class="big-note"></span>';
    var math = row.el.querySelector('.math');
    math.insertBefore(box, math.firstChild);
    var shown = null;
    row.big = null;
    field.latex = function (v) {
      if (!arguments.length) return row.big !== null ? row.big : real.call(field);
      var preview = typeof v === 'string' && v.length > BIG_LATEX ? bigPreview(v) : null;
      if (preview) {
        row.big = v;
        real.call(field, '');
        if (!shown) shown = MQ.StaticMath(box.querySelector('.big-math'));
        shown.latex(preview.latex);
        box.querySelector('.big-note').textContent = preview.note;
        row.el.classList.add('big');
        return field;
      }
      row.big = null;
      row.el.classList.remove('big');
      return real.call(field, v);
    };
    // Editing it in any way typesets it in full first.
    var expand = function () {
      if (row.big === null) return;
      var latex = row.big;
      row.big = null;
      row.el.classList.remove('big');
      real.call(field, latex);
    };
    ['focus', 'write', 'cmd', 'typedText', 'keystroke', 'select'].forEach(function (name) {
      var method = field[name];
      if (typeof method !== 'function') return;
      field[name] = function () { expand(); return method.apply(field, arguments); };
    });
    box.addEventListener('mousedown', function (e) {
      e.preventDefault();
      e.stopPropagation();
      box.querySelector('.big-note').textContent = 'Typesetting\u2026';
      // A frame first, so the note shows while it typesets.
      setTimeout(function () { field.focus(); }, 0);
    });
  }

  // A row made by a Python script: marked, and replaced by the next run.
  function markGenerated(row) {
    row.generated = true;
    row.el.classList.add('generated');
    row.el.title = 'Made by the Python script above; running it again replaces this row';
  }

  // ---- Tables --------------------------------------------------------------

  function activeIndex() {
    for (var i = 0; i < rows.length; i++) if (rows[i].el.classList.contains('active')) return i;
    return -1;
  }

  // Moving down out of the last line of a row: into the next row, or a new
  // expression when it was the last.
  function leaveDown(row) {
    var i = indexOf(row);
    if (i === rows.length - 1) addRow('', i + 1).field.focus(); else focusRow(i + 1, false);
  }

  // The lowest n with no x_n or y_n header in any table yet.
  function nextTableIndex() {
    var used = {};
    rows.forEach(function (r) {
      if (r.kind !== 'table') return;
      r.columns.forEach(function (c) {
        var m = /^[a-z]_\{?(\d+)\}?$/.exec(c.field.latex());
        if (m) used[m[1]] = true;
      });
    });
    var n = 1;
    while (used[n]) n++;
    return n;
  }

  // Next unused name for a new column: y_n, y_{n+1}, ...
  function nextColumnName(t) {
    var taken = {};
    rows.forEach(function (r) {
      if (r.kind === 'table') r.columns.forEach(function (c) { taken[c.field.latex()] = true; });
    });
    var n = t.index;
    while (taken['y_' + (n > 9 ? '{' + n + '}' : n)]) n++;
    return 'y_' + (n > 9 ? '{' + n + '}' : n);
  }

  function paintColumn(c) {
    c.swatch.style.borderColor = c.color;
    c.swatch.style.background = c.hidden ? '#fff' : c.color;
    c.swatch.style.opacity = String(0.35 + 0.65 * c.opacity);
  }

  // Focuses column `ci` at table row `ri` (-1 for the header).
  function tableFocus(t, ci, ri, atStart) {
    var c = t.columns[Math.max(0, Math.min(t.columns.length - 1, ci))];
    if (!c) return;
    var f = ri < 0 ? c.field : c.cells[Math.min(ri, t.nrows - 1)];
    f.focus();
    if (atStart) f.moveToLeftEnd(); else f.moveToRightEnd();
  }

  function cellOptions(t, c, ri) {
    // ri is a getter so the handlers follow the cell when rows move.
    return Object.assign({}, MATH_OPTIONS, {
      handlers: {
        edit: function () {
          if (t.filling) return;
          growTable(t);
          sendRows();
        },
        enter: function () {
          var r = ri();
          if (r === t.nrows - 1) addTableRow(t);
          tableFocus(t, t.columns.indexOf(c), r + 1);
        },
        upOutOf: function () {
          var r = ri();
          if (r < 0) focusRow(indexOf(t) - 1, true, true);
          else tableFocus(t, t.columns.indexOf(c), r - 1);
        },
        downOutOf: function () {
          var r = ri();
          if (r >= t.nrows - 1) leaveDown(t);
          else tableFocus(t, t.columns.indexOf(c), r + 1);
        },
        moveOutOf: function (dir) {
          var ci = t.columns.indexOf(c);
          if (dir === MQ.L) {
            if (ci > 0) tableFocus(t, ci - 1, ri());
            return;
          }
          // Moving right from the last column adds one, as in Desmos.
          if (ci === t.columns.length - 1) {
            if (c.field.latex() === '') return;
            addColumn(t, nextColumnName(t));
            sendRows();
          }
          tableFocus(t, ci + 1, ri(), true);
        },
        deleteOutOf: function (dir) {
          var ci = t.columns.indexOf(c);
          if (dir !== MQ.L) return;
          var f = ri() < 0 ? c.field : c.cells[ri()];
          if (f.latex() !== '') return;
          // Backspace in an empty header removes an empty column; in an
          // empty cell it steps left.
          var empty = c.cells.every(function (x) { return x.latex() === ''; });
          if (ri() < 0 && empty && t.columns.length > 1) {
            removeColumn(t, c);
            tableFocus(t, ci - 1, -1);
            sendRows();
          } else if (ci > 0) {
            tableFocus(t, ci - 1, ri());
          } else if (ri() > 0) {
            tableFocus(t, t.columns.length - 1, ri() - 1);
          }
        }
      }
    });
  }

  // A field that stays plain text until it is edited: a table cell, or one
  // of the boxes a row keeps hidden until it needs them (domain, through
  // points, statistics bounds). Making a MathQuill field took about half a
  // millisecond each, so a pasted table of thousands of numbers took seconds
  // to show, and every row made eight. A field holding a plain number shows
  // it as text; anything else, and any field that is focused, clicked or
  // moved into, becomes a real one.
  var PLAIN_CELL = /^-?(\d+\.?\d*|\.\d+)?$/;
  function lazyCell(span, options) {
    var mq = null, latex = '';
    span.classList.add('lazy-cell');
    var upgrade = function () {
      if (mq) return mq;
      span.textContent = '';
      span.classList.remove('lazy-cell');
      mq = MQ.MathField(span, options);
      if (latex) mq.latex(latex);
      return mq;
    };
    var cell = {
      latex: function (v) {
        if (!arguments.length) return mq ? mq.latex() : latex;
        if (mq) { mq.latex(v); return cell; }
        latex = String(v == null ? '' : v);
        if (PLAIN_CELL.test(latex)) span.textContent = latex.replace(/^-/, '\u2212');
        else upgrade();
        return cell;
      },
      el: function () { return mq ? mq.el() : span; },
      upgrade: upgrade
    };
    span.addEventListener('mousedown', function (e) {
      if (mq) return;
      e.preventDefault();
      e.stopPropagation();
      cell.focus();
    });
    ['focus', 'blur', 'moveToLeftEnd', 'moveToRightEnd', 'write', 'cmd', 'typedText',
      'keystroke', 'select', 'clearSelection', 'reflow'].forEach(function (name) {
      cell[name] = function () {
        var f = upgrade();
        var out = f[name].apply(f, arguments);
        return out === f ? cell : out;
      };
    });
    return cell;
  }

  // A computed column's value, typeset only once it has one.
  function lazyValue(span) {
    var mq = null;
    return {
      latex: function (v) {
        if (!arguments.length) return mq ? mq.latex() : '';
        if (!mq && !v) return this;
        if (!mq) mq = MQ.StaticMath(span);
        mq.latex(v);
        return this;
      }
    };
  }

  function addCell(t, c) {
    var ri = c.cells.length;
    var box = document.createElement('div');
    box.className = 'cell';
    box.innerHTML = '<span class="cell-field"></span><span class="cell-value"></span>';
    c.el.appendChild(box);
    var field = lazyCell(box.querySelector('.cell-field'), cellOptions(t, c, function () {
      return c.cells.indexOf(field);
    }));
    c.cells.push(field);
    c.values.push(lazyValue(box.querySelector('.cell-value')));
    box.addEventListener('mousedown', function (e) {
      if (!e.target.closest('.mq-editable-field')) { e.preventDefault(); field.focus(); }
    });
  }

  function addColumn(t, header, cells) {
    var c = Object.assign(newStyle(), {
      isColumn: true, table: t, cells: [], values: [], computed: false
    });
    c.el = document.createElement('div');
    c.el.className = 'col';
    c.el.innerHTML = '<div class="head"><button class="swatch col-swatch"></button>' +
      '<span class="head-field"></span><span class="warn col-warn" tabindex="-1">⚠</span></div>';
    t.grid.appendChild(c.el);
    c.swatch = c.el.querySelector('.swatch');
    c.warn = c.el.querySelector('.col-warn');
    c.field = MQ.MathField(c.el.querySelector('.head-field'), cellOptions(t, c, function () { return -1; }));
    t.columns.push(c);
    for (var r = 0; r < t.nrows; r++) addCell(t, c);
    t.filling = true;
    c.field.latex(header || '');
    (cells || []).forEach(function (v, r) { if (c.cells[r]) c.cells[r].latex(v); });
    t.filling = false;
    bindSwatch(c);
    paintColumn(c);
    return c;
  }

  function removeColumn(t, c) {
    var i = t.columns.indexOf(c);
    if (i < 0) return;
    c.el.parentNode.removeChild(c.el);
    t.columns.splice(i, 1);
  }

  function addTableRow(t) {
    t.nrows++;
    t.columns.forEach(function (c) { addCell(t, c); });
  }

  // Keeps one blank row at the bottom to type into.
  function growTable(t) {
    var last = t.nrows - 1;
    var used = t.columns.some(function (c) { return c.cells[last] && c.cells[last].latex() !== ''; });
    if (used) addTableRow(t);
  }

  function addTable(at, columns) {
    var el = document.createElement('div');
    el.className = 'row table-row';
    el.innerHTML =
      '<div class="tab"><span class="index"></span></div>' +
      '<div class="body"><div class="grid"></div>' + TABLE_TOOLS_HTML +
      '<div class="missing">add slider: <span class="buttons"></span></div></div>' +
      '<button class="remove" title="Delete">&#x2715;</button>';
    var t = {
      kind: 'table',
      id: nextId++,
      el: el,
      indexEl: el.querySelector('.index'),
      grid: el.querySelector('.grid'),
      missingButtons: el.querySelector('.missing .buttons'),
      stepsEl: el.querySelector('.steps'),
      solveLatex: null,
      solveOp: null,
      columns: [],
      nrows: 0,
      filling: false,
      result: null,
      resultKey: ''
    };
    var target = rows[at];
    if (target) list.insertBefore(el, target.el); else list.appendChild(el);
    rows.splice(at, 0, t);
    t.index = nextTableIndex();
    var sub = t.index > 9 ? '{' + t.index + '}' : String(t.index);
    columns = columns || [{ header: 'x_' + sub }, { header: 'y_' + sub }];
    t.nrows = Math.max(1, columns.reduce(function (n, c) { return Math.max(n, (c.cells || []).length); }, 0));
    columns.forEach(function (c) { addColumn(t, c.header, c.cells); });
    growTable(t);
    // The first column holds the inputs and is not drawn.
    t.columns[0].swatch.style.visibility = 'hidden';
    el.addEventListener('focusin', function () { setActive(t); });
    el.querySelector('.remove').addEventListener('click', function () { removeRow(t); });
    bindTableTools(t);
    renumber();
    return t;
  }

  function showTableResult(t, r) {
    var key = JSON.stringify(r);
    if (key === t.resultKey) return;
    t.resultKey = key;
    t.result = r;
    (r.columns || []).forEach(function (cr, i) {
      var c = t.columns[i];
      if (!c) return;
      c.result = cr;
      c.el.classList.toggle('bad', !!cr.error);
      c.warn.dataset.tip = cr.error || '';
      c.swatch.classList.toggle('shown', i > 0 && !!cr.points && !cr.error);
      var computed = cr.computed != null;
      c.computed = computed;
      c.el.classList.toggle('computed', computed);
      var bad = {};
      (cr.cellErrors || []).forEach(function (e) { bad[e[0]] = e[1]; });
      c.cells.forEach(function (f, ri) {
        var box = f.el().parentNode;
        box.classList.toggle('bad', bad[ri] != null);
        box.title = bad[ri] || '';
        if (computed) c.values[ri].latex(cr.computed[ri] || '');
      });
    });
    var missing = r.missing || [];
    t.el.classList.toggle('has-missing', missing.length > 0);
    t.missingButtons.innerHTML = '';
    missing.forEach(function (m) {
      t.missingButtons.appendChild(sliderButton(t, m.latex, [m]));
    });
  }


  // ---- Matrices --------------------------------------------------------------

  // A matrix row: a name, then a grid of cells, each an expression that may
  // use sliders. Rows such as det(A), A^{-1} or A(1, 2) use it by name.
  var MATRIX_LIMIT = 20;
  // What typing matrix writes in place.
  var EMPTY_MATRIX = '\\begin{bmatrix}&\\\\&\\end{bmatrix}';
  var TRANSFORM_SECONDS = 2;

  // The first capital letter no row has taken as a name yet.
  function nextMatrixName() {
    var taken = {};
    rows.forEach(function (r) {
      if (!r.field) return;
      var m = /^([A-Za-z](?:_\{?\w+\}?)?)=?/.exec(r.field.latex());
      if (m) taken[m[1]] = true;
    });
    var letters = 'ABCDEFGHJKLMNPQRSUVW';
    for (var i = 0; i < letters.length; i++) if (!taken[letters[i]]) return letters[i];
    return 'M_{' + rows.length + '}';
  }

  function matrixFocus(m, ri, ci, atStart) {
    var line = m.cells[Math.max(0, Math.min(m.cells.length - 1, ri))];
    var f = line[Math.max(0, Math.min(line.length - 1, ci))];
    f.focus();
    if (atStart) f.moveToLeftEnd(); else f.moveToRightEnd();
  }

  function where(m, field) {
    for (var ri = 0; ri < m.cells.length; ri++) {
      var ci = m.cells[ri].indexOf(field);
      if (ci >= 0) return [ri, ci];
    }
    return [0, 0];
  }

  function matrixCellOptions(m, getField) {
    return Object.assign({}, MATH_OPTIONS, {
      handlers: {
        edit: function () { if (!m.filling) sendRows(); },
        // Enter starts the next row of the matrix, so it is typed row by
        // row; from the last row it goes on to a new expression.
        enter: function () {
          var at = where(m, getField());
          if (at[0] < m.cells.length - 1) matrixFocus(m, at[0] + 1, 0);
          else leaveDown(m);
        },
        upOutOf: function () {
          var at = where(m, getField());
          if (at[0] > 0) matrixFocus(m, at[0] - 1, at[1]); else m.field.focus();
        },
        downOutOf: function () {
          var at = where(m, getField());
          if (at[0] < m.cells.length - 1) matrixFocus(m, at[0] + 1, at[1]); else leaveDown(m);
        },
        moveOutOf: function (dir) {
          var at = where(m, getField());
          var line = m.cells[at[0]];
          if (dir === MQ.L) {
            if (at[1] > 0) matrixFocus(m, at[0], at[1] - 1);
            else if (at[0] > 0) matrixFocus(m, at[0] - 1, line.length - 1);
            else { m.field.focus(); m.field.moveToRightEnd(); }
          } else if (at[1] < line.length - 1) {
            matrixFocus(m, at[0], at[1] + 1, true);
          } else if (at[0] < m.cells.length - 1) {
            matrixFocus(m, at[0] + 1, 0, true);
          }
        },
        deleteOutOf: function (dir) {
          if (dir !== MQ.L) return;
          var at = where(m, getField());
          if (at[1] > 0) matrixFocus(m, at[0], at[1] - 1);
          else if (at[0] > 0) matrixFocus(m, at[0] - 1, m.cells[at[0] - 1].length - 1);
        }
      }
    });
  }

  // Rebuilds the grid at a new size, keeping what fits.
  function resizeMatrix(m, nrows, ncols) {
    nrows = Math.max(1, Math.min(MATRIX_LIMIT, nrows));
    ncols = Math.max(1, Math.min(MATRIX_LIMIT, ncols));
    var old = m.cells.map(function (line) { return line.map(function (f) { return f.latex(); }); });
    fillMatrix(m, nrows, ncols, old);
    sendRows();
  }

  function fillMatrix(m, nrows, ncols, values) {
    m.grid.innerHTML = '';
    m.cells = [];
    m.filling = true;
    for (var ri = 0; ri < nrows; ri++) {
      var tr = document.createElement('tr');
      var line = [];
      for (var ci = 0; ci < ncols; ci++) {
        var td = document.createElement('td');
        td.innerHTML = '<span class="mx-cell"></span>';
        tr.appendChild(td);
        (function (td) {
          var field = MQ.MathField(td.firstChild, matrixCellOptions(m, function () { return field; }));
          var v = values && values[ri] && values[ri][ci];
          if (v) field.latex(v);
          line.push(field);
          td.addEventListener('mousedown', function (e) {
            if (!e.target.closest('.mq-editable-field')) { e.preventDefault(); field.focus(); }
          });
        })(td);
      }
      m.cells.push(line);
      m.grid.appendChild(tr);
    }
    m.filling = false;
    m.sizeEl.textContent = nrows + ' × ' + ncols;
  }

  function addMatrix(at, name, values) {
    var el = document.createElement('div');
    el.className = 'row matrix-row';
    el.innerHTML =
      '<div class="tab"><span class="index"></span>' +
      '<button class="swatch"></button>' +
      '<span class="warn" tabindex="-1">⚠</span></div>' +
      '<div class="body">' +
      '<div class="mx-line"><span class="mx-name"></span><span class="mx-equals">=</span>' +
      '<div class="mx-bracket"><table class="mx-grid"></table></div></div>' +
      '<div class="mx-size">' +
      '<button data-size="r-" title="Remove a row">−</button><span class="mx-dim">rows</span>' +
      '<button data-size="r+" title="Add a row">+</button>' +
      '<button data-size="c-" title="Remove a column">−</button><span class="mx-dim">columns</span>' +
      '<button data-size="c+" title="Add a column">+</button>' +
      '<span class="mx-size-label"></span></div>' +
      TRANSFORM_HTML +
      '<div class="missing">add slider: <span class="buttons"></span></div>' +
      '</div>' +
      '<button class="remove" title="Delete">&#x2715;</button>';
    var m = Object.assign(newStyle(), {
      kind: 'matrix',
      id: nextId++,
      el: el,
      indexEl: el.querySelector('.index'),
      swatch: el.querySelector('.swatch'),
      warn: el.querySelector('.warn'),
      grid: el.querySelector('.mx-grid'),
      sizeEl: el.querySelector('.mx-size-label'),
      missingButtons: el.querySelector('.missing .buttons'),
      cells: [],
      filling: false,
      result: null,
      resultKey: ''
    });
    var target = rows[at];
    if (target) list.insertBefore(el, target.el); else list.appendChild(el);
    rows.splice(at, 0, m);
    m.field = MQ.MathField(el.querySelector('.mx-name'), Object.assign({}, MATH_OPTIONS, {
      handlers: {
        edit: function () { if (!m.filling) sendRows(); },
        enter: function () { matrixFocus(m, 0, 0); },
        moveOutOf: function (dir) { if (dir === MQ.R) matrixFocus(m, 0, 0, true); },
        downOutOf: function () { matrixFocus(m, 0, 0); },
        upOutOf: function () { focusRow(indexOf(m) - 1, true, true); },
        deleteOutOf: function (dir) {
          var empty = m.cells.every(function (line) {
            return line.every(function (f) { return f.latex() === ''; });
          });
          if (dir === MQ.L && m.field.latex() === '' && empty && rows.length > 1) removeRow(m);
        }
      }
    }));
    m.filling = true;
    m.field.latex(name == null ? nextMatrixName() : name);
    m.filling = false;
    values = values && values.length ? values : [['', ''], ['', '']];
    fillMatrix(m, values.length, Math.max.apply(null, values.map(function (l) { return l.length || 1; })), values);
    el.querySelector('.mx-size').addEventListener('mousedown', function (e) {
      var b = e.target.closest('button');
      if (!b) return;
      e.preventDefault();
      var nr = m.cells.length, nc = m.cells[0].length;
      var k = b.dataset.size;
      resizeMatrix(m, nr + (k === 'r+' ? 1 : k === 'r-' ? -1 : 0), nc + (k === 'c+' ? 1 : k === 'c-' ? -1 : 0));
    });
    el.addEventListener('focusin', function () { setActive(m); });
    el.querySelector('.remove').addEventListener('click', function () { removeRow(m); });
    bindSwatch(m);
    bindTransform(m);
    paintMatrix(m);
    renumber();
    return m;
  }

  function paintMatrix(m) {
    m.swatch.style.borderColor = m.color;
    m.swatch.style.background = m.hidden ? '#fff' : m.color;
    m.swatch.style.opacity = String(0.35 + 0.65 * m.opacity);
  }

  function showMatrixResult(m, r) {
    var key = JSON.stringify(r);
    if (key === m.resultKey) return;
    m.resultKey = key;
    m.result = r;
    var warn = !!r.error;
    m.el.classList.toggle('has-error', warn);
    m.el.classList.toggle('graphed', !!r.graphed && !warn);
    m.warn.dataset.tip = r.error || '';
    showTransform(m, r);
    var missing = r.missing || [];
    m.el.classList.toggle('has-missing', missing.length > 0);
    m.missingButtons.innerHTML = '';
    missing.forEach(function (x) { m.missingButtons.appendChild(sliderButton(m, x.latex, [x])); });
    if (missing.length > 1) m.missingButtons.appendChild(sliderButton(m, null, missing, 'all'));
  }

  // A matrix value under an expression row, such as rref(A). When the size
  // stays the same (dragging a slider, stepping through rref), only the
  // cells whose value changed are written again. Plain numbers, most of a
  // big result, are written as the markup MathQuill makes for them rather
  // than typeset by it: a 20×20 result is 400 formulas, and typesetting
  // them took over 100 ms on every update.
  var PLAIN_NUMBER = /^-?[0-9]+(\.[0-9]+)?$/;

  function matrixCell(td, latex) {
    td.textContent = '';
    var span = document.createElement('span');
    if (PLAIN_NUMBER.test(latex)) {
      span.className = 'mq-math-mode';
      var html = '<span class="mq-selectable">$' + latex + '$</span><span class="mq-root-block">';
      for (var k = 0; k < latex.length; k++) {
        html += '<span>' + (latex[k] === '-' ? '\u2212' : latex[k]) + '</span>';
      }
      span.innerHTML = html + '</span>';
      td.appendChild(span);
    } else {
      span.textContent = latex;
      td.appendChild(span);
      MQ.StaticMath(span);
    }
  }

  function showMatrixValue(row, mx) {
    var box = row.el.querySelector('.matrix-value');
    row.el.classList.toggle('has-matrix', !!mx);
    var key = mx ? JSON.stringify(mx.cells) : '';
    if (key === row.matrixKey) return;
    row.matrixKey = key;
    var bracket = box.querySelector('.mx-bracket');
    if (!mx) { bracket.innerHTML = ''; row.matrixShown = null; return; }
    var old = row.matrixShown;
    var same = old && old.cells.length === mx.cells.length &&
      old.cells.every(function (line, i) { return line.length === mx.cells[i].length; }) &&
      bracket.contains(old.table);
    if (same) {
      mx.cells.forEach(function (line, i) {
        line.forEach(function (latex, j) {
          if (old.cells[i][j] === latex) return;
          old.cells[i][j] = latex;
          matrixCell(old.table.rows[i].cells[j], latex);
        });
      });
      return;
    }
    bracket.innerHTML = '';
    var table = document.createElement('table');
    table.className = 'mx-grid';
    mx.cells.forEach(function (line) {
      var tr = document.createElement('tr');
      line.forEach(function (latex) {
        var td = document.createElement('td');
        tr.appendChild(td);
        matrixCell(td, latex);
      });
      table.appendChild(tr);
    });
    bracket.appendChild(table);
    row.matrixShown = {
      table: table,
      cells: mx.cells.map(function (line) { return line.slice(); })
    };
  }

  // ---- The transformation view ---------------------------------------------

  // A 2×2 matrix can show what it does to the plane, 3Blue1Brown style: the
  // grid, the unit square and the basis arrows move from where they are to
  // where the matrix sends them. t runs from 0 (nothing done) to 1.
  var TRANSFORM_HTML =
    '<div class="transform-box">' +
    '<button class="tf-toggle" title="Show what this matrix does to the plane">' +
    '<span class="tf-check"></span><span class="tf-name">Show transformation</span></button>' +
    '<span class="tf-controls"><button class="tf-play" title="Play the transformation">' +
    '<span class="tri"></span><span class="bars"></span></button>' +
    '<input class="tf-t" type="range" min="0" max="1" step="any">' +
    '<span class="tf-label"></span><span class="tf-op"></span></span></div>';

  function transformOf(row) {
    return row.transform && row.transform.on ? row.transform.t : undefined;
  }

  function bindTransform(row) {
    var box = row.el.querySelector('.transform-box');
    row.tfRange = box.querySelector('.tf-t');
    row.tfLabel = box.querySelector('.tf-label');
    row.tfOp = box.querySelector('.tf-op');
    row.tfName = box.querySelector('.tf-name');
    box.addEventListener('mousedown', function (e) {
      if (e.target.closest('button')) e.preventDefault();
    });
    box.querySelector('.tf-toggle').addEventListener('click', function () {
      var on = !(row.transform && row.transform.on);
      row.transform = { on: on, t: on ? 0 : 1 };
      paintTransform(row);
      sendRows();
      if (on) playTransform(row);
    });
    box.querySelector('.tf-play').addEventListener('click', function () {
      if (!row.transform) return;
      if (row.transform.playing) { row.transform.playing = false; paintTransform(row); return; }
      if (row.transform.t >= 1) row.transform.t = 0;
      playTransform(row);
    });
    row.tfRange.addEventListener('input', function () {
      row.transform.playing = false;
      row.transform.t = Number(row.tfRange.value);
      paintTransform(row);
      sendRows();
    });
  }

  function paintTransform(row) {
    var tf = row.transform || { on: false, t: 1 };
    row.el.classList.toggle('transforming', !!tf.on);
    row.el.classList.toggle('tf-playing', !!tf.playing);
    row.tfRange.value = String(tf.t);
    var steps = row.stepOps;
    if (!steps) {
      row.tfLabel.textContent = 't = ' + tf.t.toFixed(2);
      if (row.tfOpKey) { row.tfOp.textContent = ''; row.tfOpKey = ''; }
      return;
    }
    // rref(A) step by step: the slider picks a row operation, worked out
    // as the engine does, so the label matches the matrix shown.
    var last = steps.length - 1;
    var k = tf.on ? Math.min(last, Math.round(tf.t * last)) : last;
    row.tfLabel.textContent = k === 0 ? 'Start' : 'Step ' + k + '/' + last;
    var op = k === 0 ? '' : steps[k];
    if (op !== row.tfOpKey) {
      row.tfOpKey = op;
      row.tfOp.textContent = op;
      if (op) MQ.StaticMath(row.tfOp);
    }
  }

  function playTransform(row) {
    var tf = row.transform;
    tf.playing = true;
    paintTransform(row);
    var last = null;
    function frame(now) {
      if (!tf.playing || row.transform !== tf || !document.body.contains(row.el)) return;
      // Row reduction plays at about a second a step.
      var seconds = row.stepOps ? Math.max(TRANSFORM_SECONDS, row.stepOps.length - 1) : TRANSFORM_SECONDS;
      if (last != null) tf.t = Math.min(1, tf.t + (now - last) / 1000 / seconds);
      last = now;
      if (tf.t >= 1) tf.playing = false;
      paintTransform(row);
      sendRows();
      if (tf.playing) requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
  }

  function showTransform(row, r) {
    var steps = r.matrix && r.matrix.steps ? r.matrix.steps.ops : null;
    var can = !!(r.matrix && (r.matrix.transforms || steps)) && !r.error;
    var key = steps ? JSON.stringify(steps) : '';
    if (key !== (row.stepKey || '')) {
      row.stepKey = key;
      row.stepOps = steps;
      row.tfName.textContent = steps ? 'Show steps' : 'Show transformation';
      row.tfRange.step = steps ? String(1 / (steps.length - 1)) : 'any';
      if (row.tfRange) paintTransform(row);
    }
    row.el.classList.toggle('can-transform', can);
    if (!can && row.transform && row.transform.on) {
      row.transform = { on: false, t: 1 };
      paintTransform(row);
    }
  }

  function replaceWithMatrix(row) {
    var i = indexOf(row);
    row.el.parentNode.removeChild(row.el);
    rows.splice(i, 1);
    var m = addMatrix(i);
    renumber();
    matrixFocus(m, 0, 0);
    sendRows();
  }

