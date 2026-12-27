// Math document view, part 2 of 4 (live math, complex letters, checking
// steps, Solve). The parts run as one script: this continues the closure
// opened in 01-lines.js.
  // ---- Live math -----------------------------------------------------------

  // Lines are typeset unless marked live. Live lines work like Desmos rows:
  // a = 3 defines a for the live lines below it, and an expression shows its
  // value on the right. A name defined again starts over from there, so
  // each problem can use x and f of its own.

  var evalTimer = 0;
  var evalSeq = 0;
  var evalSent = null;
  var EVAL_MS = 120;
  var CONTEXT_ID = 1000000;

  function scheduleEval() {
    clearTimeout(evalTimer);
    evalTimer = setTimeout(evaluate, EVAL_MS);
  }

  function liveLines() {
    return lines.filter(function (l) { return l.kind === 'math' && l.live; });
  }

  // What the engine reads: references and blanks taken out, and a step that
  // starts with = worked out from its right side.
  function evalLatex(latex) {
    latex = latex.replace(/\\embed\{ref\}\[[^\]]*\]/g, '').replace(/\\embed\{slot\}/g, '');
    if (relationAt(latex) === 0) {
      var m = /^(=|<|>|\\[A-Za-z]+)\s*/.exec(latex);
      latex = latex.slice(m ? m[0].length : 1);
    }
    return latex.trim();
  }

  // The name a line defines (a, a_1, \alpha, f), or null. x = … and
  // y = … are curves, not definitions.
  function definedName(latex) {
    var m = /^\s*((?:[A-Za-z]|\\[A-Za-z]+)(?:_(?:\{[^{}]*\}|[A-Za-z0-9]))?)\s*(?:\\left\((?:(?!\\right\)).)*\\right\))?\s*=/.exec(latex);
    if (!m) return null;
    var name = m[1].replace(/[{}]/g, '');
    if (name === 'x' || name === 'y' || name === 'z' || /^\\(sin|cos|tan|ln|log|exp|operatorname)/.test(name)) return null;
    return name;
  }

  // Chunks of live lines for the engine: each holds the latest definition
  // of every name above it, then lines until a name is defined again.
  function liveChunks(live) {
    var chunks = [];
    var latest = {};
    var cur = null;
    var contextId = CONTEXT_ID;
    live.forEach(function (l, k) {
      var latex = evalLatex(l.field.latex());
      var name = definedName(latex);
      if (!cur || (name && cur.names[name])) {
        cur = { rows: [], names: {} };
        Object.keys(latest).forEach(function (n) {
          if (n === name) return;
          cur.rows.push({ id: contextId++, latex: latest[n] });
          cur.names[n] = true;
        });
        chunks.push(cur);
      }
      cur.rows.push({ id: k, latex: latex });
      if (name) {
        cur.names[name] = true;
        latest[name] = latex;
      }
    });
    return chunks.map(function (c) { return c.rows; });
  }

  // ---- Complex letters ----------------------------------------------------

  // The letters Solve takes as complex in this document: its own choice,
  // or the last one made anywhere.
  var docComplex = null;
  var complexBox = document.getElementById('doc-complex');
  var complexField = complexBox.querySelector('.complex-field');
  var complexAll = complexBox.querySelector('.complex-all');
  function complexChoice() {
    return docComplex ? { letters: docComplex.letters, all: docComplex.all } : window.complexDefault();
  }
  function showComplex() {
    if (!complexField) return;
    var c = complexChoice();
    if (document.activeElement !== complexField) complexField.value = c.letters;
    complexAll.checked = c.all;
  }
  function chooseComplex() {
    docComplex = { letters: complexField.value, all: complexAll.checked };
    window.rememberComplex(docComplex);
    changed();
  }
  document.getElementById('doc-complex-btn').addEventListener('mousedown', function (e) {
    e.preventDefault();
    e.stopPropagation();
    showComplex();
    complexBox.classList.toggle('open');
  });
  complexBox.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  complexField.addEventListener('input', chooseComplex);
  complexField.addEventListener('keydown', function (e) {
    e.stopPropagation();
    if (e.key === 'Enter' || e.key === 'Escape') complexBox.classList.remove('open');
  });
  complexAll.addEventListener('change', chooseComplex);
  document.addEventListener('mousedown', function () { complexBox.classList.remove('open'); });

  // ---- Checking steps ------------------------------------------------------

  var checkSeq = 0;
  var checkSent = {};
  var checkAsType = false;
  var checkTypeBox = document.querySelector('#doc-check-type input');
  try { checkAsType = localStorage.getItem('graphcalc.checkAsType') === '1'; } catch (e) {}
  checkTypeBox.checked = checkAsType;
  checkTypeBox.addEventListener('change', function () {
    checkAsType = checkTypeBox.checked;
    try { localStorage.setItem('graphcalc.checkAsType', checkAsType ? '1' : '0'); } catch (e) {}
    if (checkAsType) checkAll();
  });
  document.getElementById('doc-check').addEventListener('mousedown', function (e) { e.preventDefault(); });
  document.getElementById('doc-check').addEventListener('click', function () { checkAll(); });

  // A step as the checker reads it: references and blanks taken out, its
  // leading = kept.
  function checkLatex(latex) {
    return latex.replace(/\\embed\{ref\}\[[^\]]*\]/g, '').replace(/\\embed\{slot\}/g, '').trim();
  }

  // Every group of math lines that says something to check.
  function allGroups() {
    var groups = [];
    var cur = null;
    lines.forEach(function (l) {
      if (l.kind !== 'math') { cur = null; return; }
      if (!l.step || !cur) { cur = []; groups.push(cur); }
      cur.push(l);
    });
    return groups.filter(function (g) {
      return g.some(function (l) { return relationAt(l.field.latex()) >= 0; }) &&
        (g.length > 1 || /=.*=|[<>]|\\[lg]e/.test(g[0].field.latex()));
    });
  }

  function checkAll() {
    lines.forEach(function (l) { if (l.kind === 'math') clearCheck(l); });
    var groups = allGroups();
    if (!groups.length) {
      showStatus('No steps to check');
      return;
    }
    showStatus('Checking steps…');
    checkGroups(groups, true);
  }

  function checkGroups(groups, report) {
    var seq = ++checkSeq;
    var sent = groups.map(function (g) {
      return g.map(function (l) { return { line: l, latex: l.field.latex() }; });
    });
    checkSent[seq] = { groups: sent, report: report };
    var context = liveLines().map(function (l) { return evalLatex(l.field.latex()); })
      .filter(function (l) { return l; });
    send({
      type: 'docCheck',
      seq: seq,
      groups: sent.map(function (g) { return g.map(function (x) { return checkLatex(x.latex); }); }),
      context: context
    });
  }

  function checked(reply) {
    var sent = checkSent[reply.seq];
    delete checkSent[reply.seq];
    if (!sent) return;
    var bad = 0;
    var ok = 0;
    (reply.groups || []).forEach(function (results, gi) {
      var g = sent.groups[gi] || [];
      results.forEach(function (r, k) {
        var x = g[k];
        if (!x || lines.indexOf(x.line) < 0 || x.line.field.latex() !== x.latex) return;
        x.line.checkedLatex = x.latex;
        if (r.status === 'bad') bad++;
        else if (r.status === 'ok') ok++;
        markCheck(x.line, r.status === 'bad' ? r.reason : null, r);
      });
    });
    if (sent.report) {
      if (bad) showStatus(bad === 1 ? '1 step doesn’t follow' : bad + ' steps don’t follow', true);
      else if (ok) showStatus(ok === 1 ? '1 step checked: it follows' : ok + ' steps checked: they all follow');
      else showStatus('Nothing here could be checked');
    }
  }

  // A wrong line shows why; the first wrong line of a group also offers
  // the correct step, hidden until asked for. A line that only follows a
  // wrong one says the mistake carried forward.
  function markCheck(line, reason, r) {
    var carried = !reason && r && r.status === 'carried';
    line.el.classList.toggle('check-bad', !!reason);
    line.el.classList.toggle('check-carried', !!carried);
    if (carried) reason = 'Follows the line above, but carries its mistake forward';
    if (reason) {
      if (!line.checkEl) {
        line.checkEl = document.createElement('span');
        line.checkEl.className = 'dcheck';
        line.resEl.insertBefore(line.checkEl, line.resEl.firstChild);
      }
      line.checkEl.classList.toggle('carried', !!carried);
      line.checkEl.textContent = reason;
      line.checkEl.title = reason;
      if (r && r.status === 'bad' && r.first && r.source) {
        var b = document.createElement('button');
        b.className = 'dfix';
        b.textContent = 'Show correct step';
        b.addEventListener('mousedown', function (e) { e.preventDefault(); e.stopPropagation(); });
        b.addEventListener('click', function (e) {
          e.stopPropagation();
          b.disabled = true;
          b.textContent = 'Working it out…';
          var token = ++fixSeq;
          fixWaiting[token] = b;
          var context = liveLines().map(function (l) { return evalLatex(l.field.latex()); })
            .filter(function (l) { return l; });
          send({ type: 'checkFix', doc: true, token: token, source: r.source, equation: !!r.equation, context: context });
        });
        line.checkEl.appendChild(document.createTextNode(' '));
        line.checkEl.appendChild(b);
      }
      line.el.classList.add('has-res');
    } else if (line.checkEl) {
      line.checkEl.remove();
      line.checkEl = null;
      line.el.classList.toggle('has-res', line.resEl.childNodes.length > 0);
    }
  }

  var fixSeq = 0;
  var fixWaiting = {};
  // The correct step arrived: it replaces its button.
  function fixed(reply) {
    var b = fixWaiting[reply.token];
    delete fixWaiting[reply.token];
    if (!b || !b.isConnected) return;
    var span = document.createElement('span');
    span.className = 'dfix-math';
    if (reply.fix) {
      span.textContent = reply.fix;
      b.replaceWith(span);
      try { MQ.StaticMath(span); } catch (e) { /* Left as its LaTeX. */ }
    } else {
      span.textContent = 'Solve can\u2019t work this step out';
      b.replaceWith(span);
    }
  }

  function clearCheck(line) {
    line.checkedLatex = null;
    if (line.checkEl || line.el.classList.contains('check-bad') || line.el.classList.contains('check-carried')) markCheck(line, null);
  }

  function evaluate() {
    clearTimeout(evalTimer);
    redrawGraphs();
    var live = liveLines();
    lines.forEach(function (l) { if (l.kind === 'math' && !l.live) showResult(l, null); });
    if (!live.length) { evalSent = null; return; }
    evalSent = { seq: ++evalSeq, lines: live };
    send({ type: 'docEval', seq: evalSeq, chunks: liveChunks(live) });
  }

  function matrixLatex(cells) {
    return '\\begin{bmatrix}' + cells.map(function (r) { return r.join('&'); }).join('\\\\') +
      '\\end{bmatrix}';
  }

  function showResult(line, r) {
    var value = null;
    var warn = null;
    if (r && line.live) {
      if (r.error && r.kind !== 'empty') warn = r.error;
      else if (r.missing && r.missing.length) {
        warn = 'Define ' + r.missing.map(function (m) { return m.name; }).join(', ') +
          ' on a live line above';
      } else if (r.matrix) {
        // A matrix written out in full needs no value beside it.
        if (!(r.kind === 'variable' && /=\s*\\begin\{bmatrix\}(?:(?!\\end\{bmatrix\}).)*\\end\{bmatrix\}\s*$/.test(line.field.latex()))) {
          value = '=' + matrixLatex(r.matrix.cells);
        }
      }
      else if (r.value != null && r.slider == null) value = '=' + r.value;
      // A summary, test or interval: its results in a line.
      else if (r.stats && r.stats.rows) {
        value = '\\Rightarrow\\ ' + r.stats.rows.map(function (p) { return p[0] + '=' + p[1]; }).join(',\\ ');
      }
    }
    line.el.classList.toggle('graphable', !!(r && line.live && r.graphed && !warn));
    var key = JSON.stringify([value, warn]);
    if (line.resKey === key) return;
    line.resKey = key;
    var el = line.resEl;
    el.innerHTML = '';
    el.title = '';
    // A step check's reason stays.
    if (line.checkEl) el.appendChild(line.checkEl);
    line.el.classList.toggle('has-res', !!(value || warn || line.checkEl));
    if (value) {
      var span = document.createElement('span');
      el.appendChild(span);
      MQ.StaticMath(span).latex(value);
    } else if (warn) {
      var w = document.createElement('span');
      w.className = 'dwarn';
      w.textContent = '!';
      el.appendChild(w);
      el.title = warn;
    }
  }

  function evaluated(reply) {
    if (!evalSent || reply.seq !== evalSent.seq) return;
    var live = evalSent.lines;
    var got = {};
    (reply.results || []).forEach(function (chunk) {
      (chunk || []).forEach(function (r) { if (r.id < CONTEXT_ID) got[r.id] = r; });
    });
    live.forEach(function (l, k) { showResult(l, got[k] || null); });
  }

  // Marks lines live or typeset.
  function setLive(list, on) {
    list.forEach(function (l) {
      if (l.kind !== 'math') return;
      l.live = on;
      l.el.classList.toggle('live', on);
      if (!on) showResult(l, null);
    });
    changed();
  }

  // The group of steps a line belongs to.
  function groupOf(line) {
    var i = indexOf(line);
    var start = i;
    while (start > 0 && lines[start].kind === 'math' && lines[start].step &&
      lines[start - 1].kind === 'math') start--;
    var end = i;
    while (end + 1 < lines.length && lines[end + 1].kind === 'math' && lines[end + 1].step) end++;
    return lines.slice(start, end + 1);
  }

  function currentLine() {
    var a = document.activeElement;
    for (var i = 0; i < lines.length; i++) {
      if (a && lines[i].el.contains(a)) return lines[i];
    }
    return lines[lastFocus] || null;
  }

  // ---- Solve ---------------------------------------------------------------

  // Ctrl+Alt+S works out a line with the same algebra as the calculator's
  // Solve, using the live lines' definitions. It runs in the background:
  // the page keeps working, and Esc stops waiting.

  var solveToken = 0;

  function solveLine(line, op) {
    if (!line || line.kind !== 'math') return;
    var latex = evalLatex(line.field.latex());
    if (!latex) return;
    if (line.solve && line.solve.timer) clearInterval(line.solve.timer);
    var others = liveLines().filter(function (l) { return l !== line; })
      .map(function (l) { return evalLatex(l.field.latex()); })
      .filter(function (t) { return t; });
    var job = { token: ++solveToken, latex: latex, op: op || null, started: Date.now() };
    line.solve = job;
    var box = solveBox(line);
    box.innerHTML = '';
    box.classList.add('waiting');
    var wait = document.createElement('div');
    wait.className = 'dsolve-wait';
    box.appendChild(wait);
    var tick = function () {
      var secs = Math.floor((Date.now() - job.started) / 1000);
      wait.textContent = 'Solving' + (secs >= 1 ? ' (' + secs + ' s)' : '') + '… Esc stops it';
    };
    tick();
    job.timer = setInterval(tick, 500);
    send({ type: 'docSolve', token: job.token, latex: latex, op: job.op, lines: others,
      complex: complexChoice() });
  }

  function solveBox(line) {
    if (!line.solveEl) {
      line.solveEl = document.createElement('div');
      line.solveEl.className = 'dsolve';
      line.el.appendChild(line.solveEl);
    }
    line.el.classList.add('has-solve');
    return line.solveEl;
  }

  function closeSolve(line) {
    if (line.solve && line.solve.timer) clearInterval(line.solve.timer);
    line.solve = null;
    if (line.solveEl) line.solveEl.remove();
    line.solveEl = null;
    line.el.classList.remove('has-solve');
  }

  // Stops waiting for every solve in progress, and stops Giac if it is
  // working on one. The engine's answer, if it comes, is dropped.
  function cancelSolves() {
    var any = false;
    lines.forEach(function (l) {
      if (l.solve && l.solve.timer) {
        any = true;
        closeSolve(l);
      }
    });
    if (any) send({ type: 'docCancel' });
    return any;
  }

  function richText(el, text) {
    String(text).split('$').forEach(function (part, i) {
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

  function staticBlock(className, latex) {
    var div = document.createElement('div');
    div.className = className;
    var span = document.createElement('span');
    div.appendChild(span);
    MQ.StaticMath(span).latex(latex);
    return div;
  }

  function solved(msg) {
    var line = lines.filter(function (l) { return l.solve && l.solve.token === msg.token; })[0];
    if (!line) return;
    clearInterval(line.solve.timer);
    line.solve.timer = null;
    var r = msg.reply || {};
    line.solve.reply = r;
    var box = solveBox(line);
    box.classList.remove('waiting');
    box.innerHTML = '';
    var head = document.createElement('div');
    head.className = 'dsolve-head';
    (r.choices || []).forEach(function (c) {
      var b = document.createElement('button');
      b.className = 'chip' + (c.op === r.op ? ' on' : '');
      richText(b, c.label);
      b.addEventListener('mousedown', function (e) { e.preventDefault(); });
      b.addEventListener('click', function () { solveLine(line, c.op); });
      head.appendChild(b);
    });
    var spacer = document.createElement('span');
    spacer.className = 'grow';
    head.appendChild(spacer);
    if ((r.steps || []).length || r.result) {
      var ins = document.createElement('button');
      ins.className = 'dsolve-insert';
      ins.textContent = 'Insert steps';
      ins.title = 'Write the working into the document as steps below this line';
      ins.addEventListener('mousedown', function (e) { e.preventDefault(); });
      ins.addEventListener('click', function () { insertSteps(line, r); });
      head.appendChild(ins);
    }
    var close = document.createElement('button');
    close.className = 'dsolve-close';
    close.title = 'Close the working';
    close.innerHTML = '&#x2715;';
    close.addEventListener('mousedown', function (e) { e.preventDefault(); });
    close.addEventListener('click', function () { closeSolve(line); });
    head.appendChild(close);
    box.appendChild(head);
    var summary = r.summary || [];
    if (summary.length && window.solveSummaryTable) box.appendChild(window.solveSummaryTable(summary, null));
    var list = document.createElement('ol');
    list.className = 'dsolve-steps';
    (r.steps || []).forEach(function (st) {
      var li = document.createElement('li');
      if (st.note && st.note.indexOf('\u00a7 ') === 0) {
        li.className = 'dsolve-heading';
        li.textContent = st.note.slice(2);
        list.appendChild(li);
        return;
      }
      if (st.note) {
        var note = document.createElement('div');
        note.className = 'note';
        richText(note, st.note);
        li.appendChild(note);
      }
      if (st.latex) li.appendChild(staticBlock('math', st.latex));
      list.appendChild(li);
    });
    if (list.firstChild) box.appendChild(list);
    if (r.result && !summary.length) box.appendChild(staticBlock('dsolve-result', r.result));
    if (r.error) {
      var err = document.createElement('div');
      err.className = 'dsolve-error';
      richText(err, r.error);
      box.appendChild(err);
    }
  }

  // The working as lines of the document: steps lined up under the line.
  // A step that continues the same left side is written from its = on.
  function stepLines(line, r) {
    var out = [];
    var prev = evalLatex(line.field.latex());
    var prevLeft = null;
    var at0 = relationAt(prev);
    if (at0 > 0) prevLeft = prev.slice(0, at0);
    var steps = (r.steps || []).map(function (s) { return s.latex; });
    // The answer, unless the last step already ends with it.
    var last = steps[steps.length - 1] || '';
    if (r.summary && r.summary.length) {
      // Curve analysis: its findings, one line each, after the working.
      r.summary.forEach(function (l) { steps.push(l.latex); });
    } else if (r.result && last.slice(relationAt(last) + 1) !== r.result && last !== r.result) {
      steps.push(r.result);
    }
    steps.forEach(function (latex) {
      if (!latex || latex === prev) return;
      var at = relationAt(latex);
      var left = at > 0 ? latex.slice(0, at) : null;
      out.push(left !== null && left === prevLeft ? latex.slice(at) : latex);
      prev = latex;
      if (left !== null) prevLeft = left;
    });
    return out;
  }

  function insertSteps(line, r) {
    var i = indexOf(line);
    stepLines(line, r).forEach(function (latex, k) {
      newMath(latex, i + 1 + k, { step: true });
    });
    closeSolve(line);
    changed();
    focusLine(i, 'end');
  }

