// Practice: new problems like the daily ones, made by the engine from
// templates that know each answer exactly, so marking never depends on
// Solve. Every attempt goes in a record (practice.json): right first time,
// right after a miss, or missed (a wrong answer, or the answer or working
// shown first). Missed problems can be tried again, and "Focus on what I
// miss" serves more of the templates missed most.
//
// The page lives inside the Daily view's place (#daily), swapped in by the
// practice-view class, so the document bar and view buttons work as they
// do for Daily.
(function () {
  'use strict';

  var MQ = MathQuill.getInterface(2);
  var panel = window.panel || { send: function () {}, mathOptions: {} };
  var send = panel.send;

  var root = document.getElementById('practice');
  if (!root) return;
  var kindSel = document.getElementById('practice-kind');
  var levelSel = document.getElementById('practice-level');
  var newBtn = document.getElementById('practice-new');
  var setBtn = document.getElementById('practice-set');
  var focusBox = document.getElementById('practice-focus');
  var recordBtn = document.getElementById('practice-record-btn');
  var statusEl = document.getElementById('practice-status');
  var bodyEl = document.getElementById('practice-body');
  var recordEl = document.getElementById('practice-record');

  var KIND = { integral: 'Integral', derivative: 'Derivative', differential: 'Differential Equation', physics: 'Physics' };
  var LEVELS = ['BEGINNER', 'EASY', 'MEDIUM', 'HARD'];

  var record = { version: 1, focus: false, attempts: [] };
  var catalog = [];
  var token = 0;
  var waiting = {};             // token -> what was asked
  var cards = [];               // the problems showing: { problem, attempt, state, el }
  var setMode = false;          // the cards are a set of 10
  var recent = [];              // templates shown lately, to vary what comes next
  var showRecord = false;

  function level(l) { return String(l || '').charAt(0) + String(l || '').slice(1).toLowerCase(); }
  function kindName(k) { return KIND[k] || k; }
  function showing() { return document.body.classList.contains('practice-view'); }

  // ---- Talking to the app --------------------------------------------------

  function ask(msg, what) {
    msg.token = ++token;
    waiting[msg.token] = what || msg.type;
    send(msg);
    return msg.token;
  }

  function setStatus(text, error) {
    statusEl.textContent = text || '';
    statusEl.classList.toggle('error', !!error);
  }

  function save() {
    record.focus = focusBox.checked;
    record.kind = kindSel.value;
    record.level = levelSel.value;
    send({ type: 'practiceSave', record: record });
  }

  // How much more often each template comes up when focusing on misses:
  // by its miss rate over its last few attempts, more for misses not yet
  // put right, and a little more for templates never tried.
  function weights() {
    if (!focusBox.checked) return null;
    var by = {};
    record.attempts.forEach(function (a) { (by[a.template] = by[a.template] || []).push(a); });
    var out = {};
    catalog.forEach(function (t) {
      var list = (by[t.template] || []).filter(function (a) { return a.status !== 'open'; });
      if (!list.length) { out[t.template] = 1.5; return; }
      var last = list.slice(-6);
      var missed = last.filter(function (a) { return a.status === 'missed'; }).length;
      var open = list.filter(function (a) { return a.status === 'missed' && !a.cleared; }).length;
      out[t.template] = 0.5 + 4 * missed / last.length + Math.min(open, 3);
    });
    return out;
  }

  function newProblem() {
    var w = weights();
    ask({
      type: 'practiceNew',
      kind: kindSel.value || null,
      level: levelSel.value || null,
      weights: w,
      avoid: recent.slice(-5)
    }, 'new');
    setStatus('Making a problem…');
  }

  function newSet() {
    ask({ type: 'practiceSet', weights: weights() }, 'set');
    setStatus('Making a set of 10…');
  }

  // ---- Attempts ------------------------------------------------------------

  function attemptFor(card) {
    if (card.attempt) return card.attempt;
    var p = card.problem;
    var a = {
      id: Date.now().toString(36) + Math.random().toString(36).slice(2, 6),
      at: Date.now(),
      template: p.template,
      seed: p.seed,
      kind: p.kind,
      level: p.level,
      topic: p.topic,
      title: p.title,
      answer: p.answer,
      value: p.value,
      tries: 0,
      hints: 0,
      shown: false,
      status: 'open',
      given: ''
    };
    if (card.retryOf) a.retryOf = card.retryOf;
    record.attempts.push(a);
    card.attempt = a;
    return a;
  }

  // A retry put right first time clears the miss it retries.
  function cleared(a) {
    if (!a.retryOf || a.status !== 'right') return;
    record.attempts.forEach(function (b) { if (b.id === a.retryOf) b.cleared = true; });
  }

  function check(card) {
    // One mark at a time: Enter pressed twice is one try.
    if (card.state.checking) return;
    var latex = card.field.latex().trim();
    if (!latex) { card.state.feedback = { problem: 'Type an answer first.' }; drawCard(card); return; }
    card.state.checking = true;
    drawFeedback(card);
    ask({ type: 'practiceMark', latex: latex, template: card.problem.template, seed: card.problem.seed }, { card: card, latex: latex });
  }

  function marked(card, latex, result) {
    card.state.checking = false;
    if (result.problem) {
      card.state.feedback = { problem: result.problem };
      drawFeedback(card);
      return;
    }
    var a = attemptFor(card);
    if (a.status !== 'open' && card.state.solved) { drawFeedback(card); return; }
    a.tries++;
    a.given = latex;
    if (result.right) {
      card.state.solved = true;
      if (a.status === 'open') a.status = 'right';
      cleared(a);
      card.state.feedback = { right: true, value: result.value };
    } else {
      a.status = 'missed';
      if (!a.wrong) a.wrong = latex;
      card.state.feedback = { right: false, value: result.value };
    }
    save();
    drawCard(card);
    if (showRecord) drawRecord();
    drawScore();
  }

  function reveal(card, what) {
    var a = attemptFor(card);
    if (what === 'hint') {
      card.state.hints++;
      a.hints = Math.max(a.hints, card.state.hints);
    } else {
      // Seeing the answer or the working before getting it is a miss.
      if (!card.state.solved) a.status = 'missed';
      a.shown = true;
      if (what === 'answer') card.state.answer = true;
      else card.state.solution = true;
    }
    save();
    drawCard(card);
    drawScore();
  }

  // ---- Drawing -------------------------------------------------------------

  function staticMath(el, latex) {
    if (window.daily && window.daily.staticMath) return window.daily.staticMath(el, latex);
    try { MQ.StaticMath(el).latex(latex); } catch (e) { el.textContent = latex; }
  }

  function richText(el, text) {
    if (window.daily && window.daily.richText) return window.daily.richText(el, text);
    el.textContent = text;
  }

  function button(text, cls, title, onClick) {
    var b = document.createElement('button');
    b.textContent = text;
    if (cls) b.className = cls;
    if (title) b.title = title;
    b.addEventListener('click', onClick);
    return b;
  }

  function div(cls, parent) {
    var d = document.createElement('div');
    if (cls) d.className = cls;
    if (parent) parent.appendChild(d);
    return d;
  }

  function show(problems, asSet, retryOf) {
    setMode = asSet;
    cards = problems.map(function (p) {
      recent.push(p.template);
      return { problem: p, attempt: null, retryOf: retryOf || null, state: { hints: 0, solved: false, answer: false, solution: false, feedback: null } };
    });
    recent = recent.slice(-10);
    showRecord = false;
    draw();
    var first = cards[0];
    if (first && first.field) setTimeout(function () { first.field.focus(); }, 0);
  }

  function draw() {
    recordEl.style.display = showRecord ? '' : 'none';
    bodyEl.style.display = showRecord ? 'none' : '';
    recordBtn.classList.toggle('on', showRecord);
    if (showRecord) { drawRecord(); return; }
    bodyEl.textContent = '';
    if (!cards.length) {
      var empty = div('daily-empty', bodyEl);
      empty.textContent = 'Choose a kind and level, then press "New problem", or "Set of 10" for one of each, like a day of daily problems.';
      return;
    }
    if (setMode) {
      var score = div('practice-score', bodyEl);
      score.id = 'practice-score';
    }
    cards.forEach(function (c) {
      c.el = document.createElement('article');
      c.el.className = 'daily-problem practice-problem';
      bodyEl.appendChild(c.el);
      drawCard(c);
    });
    drawScore();
  }

  function drawScore() {
    var el = document.getElementById('practice-score');
    if (!el || !setMode) return;
    var done = cards.filter(function (c) { return c.attempt && (c.state.solved || c.attempt.shown); });
    var right = cards.filter(function (c) { return c.attempt && c.attempt.status === 'right'; });
    el.textContent = 'Set of ' + cards.length + ': ' + right.length + ' right first time, ' +
      done.length + ' of ' + cards.length + ' finished.';
  }

  function drawCard(c) {
    var p = c.problem;
    var el = c.el;
    if (!el) return;
    // Redrawing makes a new answer box; the keyboard stays in it, so a
    // wrong answer can be fixed straight away.
    var active = document.activeElement;
    var hadFocus = !!(active && active !== document.body && el.contains(active));
    el.textContent = '';
    var top = div('daily-problem-top', el);
    var badge = document.createElement('span');
    badge.className = 'daily-badge ' + p.kind + ' ' + String(p.level).toLowerCase();
    badge.textContent = kindName(p.kind) + ' · ' + level(p.level);
    top.appendChild(badge);
    var topic = document.createElement('span');
    topic.className = 'practice-topic';
    topic.textContent = p.topic;
    top.appendChild(topic);
    var title = document.createElement('span');
    title.className = 'daily-title';
    title.textContent = p.title;
    top.appendChild(title);
    top.appendChild(button('Open in a document', 'daily-add', 'Make a document with this problem, to work it out there', function () { toDocument(c); }));
    if (p.scene && window.physicsRows) {
      top.appendChild(button('Open in Physics mode', 'daily-add', 'Draw this problem in Physics mode on the graph, to work it out there', function () {
        window.physicsRows.open(p.scene, p.title);
      }));
    }

    var st = div('daily-statement', el);
    (p.lines || []).forEach(function (l) {
      if (l.type === 'math') {
        var d = div('daily-math', st);
        var s = document.createElement('span');
        d.appendChild(s);
        staticMath(s, l.latex);
      } else {
        richText(div('daily-text', st), l.text);
      }
    });

    // The answer box.
    var row = div('practice-answer', el);
    var label = document.createElement('span');
    label.className = 'practice-label';
    label.textContent = 'Answer';
    row.appendChild(label);
    var box = document.createElement('span');
    box.className = 'practice-field';
    row.appendChild(box);
    var given = c.field ? c.field.latex() : '';
    c.field = MQ.MathField(box, Object.assign({}, panel.mathOptions || {}, {
      handlers: { enter: function () { check(c); } }
    }));
    if (given) c.field.latex(given);
    row.appendChild(button('Check', 'primary', 'Mark this answer (Enter). Exact answers and decimals both count, to 4 decimal places.', function () { check(c); }));
    c.feedbackEl = div('practice-feedback', row);
    drawFeedback(c);

    // Hints, the answer and the working.
    var rev = div('daily-reveal', el);
    (p.hints || []).forEach(function (h, i) {
      if (i < c.state.hints) {
        var hr = div('daily-hint', rev);
        var b = document.createElement('b');
        b.textContent = 'Hint ' + (i + 1) + ': ';
        hr.appendChild(b);
        var t = document.createElement('span');
        richText(t, h);
        hr.appendChild(t);
      }
    });
    var acts = div('practice-actions', rev);
    if (c.state.hints < (p.hints || []).length) {
      acts.appendChild(button('Hint ' + (c.state.hints + 1), 'daily-reveal-btn', 'Show the next hint', function () { reveal(c, 'hint'); }));
    }
    if (!c.state.answer && !c.state.solved) {
      acts.appendChild(button('Show answer', 'daily-reveal-btn', 'Show the answer (counts as a miss)', function () { reveal(c, 'answer'); }));
    }
    if (!c.state.solution) {
      acts.appendChild(button('Show worked solution', 'daily-reveal-btn',
        c.state.solved ? 'Show the working' : 'Show the working (counts as a miss)', function () { reveal(c, 'solution'); }));
    }
    var grow = document.createElement('span');
    grow.className = 'grow';
    acts.appendChild(grow);
    if (c.attempt && c.attempt.status === 'missed') {
      acts.appendChild(button('Try a similar one', '', 'A new problem of the same type', function () {
        ask({ type: 'practiceNew', kind: p.kind, level: p.level, weights: onlyTemplate(p.template) }, 'new');
      }));
    }
    if (!setMode) acts.appendChild(button('Next problem', 'primary', 'A new problem (Ctrl+Enter)', newProblem));

    if (c.state.answer || c.state.solution || c.state.solved) {
      var ans = div('practice-answer-shown', rev);
      ans.appendChild(document.createTextNode('Answer: '));
      var s = document.createElement('span');
      ans.appendChild(s);
      staticMath(s, p.answer + approx(p));
    }
    if (c.state.solution) {
      var box2 = div('dsolve daily-dsolve', rev);
      var list = document.createElement('ol');
      list.className = 'dsolve-steps';
      (p.steps || []).forEach(function (stp) {
        var li = document.createElement('li');
        if (stp.note) richText(div('note', li), stp.note);
        if (stp.latex) {
          var m = div('math', li);
          var ms = document.createElement('span');
          m.appendChild(ms);
          staticMath(ms, stp.latex);
        }
        list.appendChild(li);
      });
      box2.appendChild(list);
    }
    el.classList.toggle('practice-right', !!c.state.solved);
    el.classList.toggle('practice-missed', !!(c.attempt && c.attempt.status === 'missed'));
    if (hadFocus && !c.state.solved) c.field.focus();
  }

  // "≈ 0.7854" after an exact answer that isn't a plain number.
  function approx(p) {
    if (/^-?\d+$/.test(String(p.answer).trim())) return '';
    return '\\approx ' + roundTo(p.value);
  }

  function roundTo(v) {
    if (!isFinite(v)) return String(v);
    var s = Math.abs(v) >= 1e6 ? v.toPrecision(7) : (Math.round(v * 1e4) / 1e4).toString();
    return s.replace(/e\+?(-?\d+)/, '\\cdot 10^{$1}');
  }

  function drawFeedback(c) {
    var el = c.feedbackEl;
    if (!el) return;
    el.textContent = '';
    el.className = 'practice-feedback';
    var f = c.state.feedback;
    if (c.state.checking) { el.textContent = 'Checking…'; return; }
    if (!f) return;
    if (f.problem) {
      el.className += ' problem';
      el.textContent = f.problem;
    } else if (f.right) {
      el.className += ' right';
      el.textContent = c.attempt && c.attempt.tries > 1 ? '✓ Right, on try ' + c.attempt.tries + '.' :
        (c.attempt && c.attempt.shown ? '✓ Right.' : '✓ Right first time.');
    } else {
      el.className += ' wrong';
      el.textContent = '✗ Not quite' + (f.value != null ? ' (yours is ' + roundTo(f.value) + ')' : '') +
        '. Try again, or take a hint.';
    }
  }

  function onlyTemplate(id) {
    var w = {};
    catalog.forEach(function (t) { w[t.template] = t.template === id ? 1 : 0; });
    return w;
  }

  // A new document with the problem, to work it out in; its lines are
  // the problem's lines under a heading, as Daily problems makes them.
  function toDocument(c) {
    var p = c.problem;
    var lines = [{ type: 'heading', level: 2, text: kindName(p.kind) + ' (' + level(p.level) + '): ' + p.topic }];
    if (p.title) lines.push({ type: 'text', text: p.title });
    (p.lines || []).forEach(function (l) { lines.push(l); });
    lines.push({ type: 'math', latex: '' });
    var d = new Date();
    var title = 'Practice ' + (d.getMonth() + 1) + '-' + d.getDate() + ' ' + p.title;
    send({ type: 'dailyNewDoc', doc: { format: 'graphcalc-document', version: 1, title: title, lines: lines }, folder: 'Practice' });
    setStatus('Making "' + title + '"…');
  }

  // ---- The record ----------------------------------------------------------

  function finished(list) { return list.filter(function (a) { return a.status !== 'open'; }); }

  function drawRecord() {
    recordEl.textContent = '';
    var all = finished(record.attempts);
    var head = div('practice-record-head', recordEl);
    var h = document.createElement('h2');
    h.textContent = 'Your record';
    head.appendChild(h);
    var right = all.filter(function (a) { return a.status === 'right'; }).length;
    var sum = div('practice-summary', recordEl);
    if (!all.length) {
      sum.textContent = 'Nothing yet. Problems you answer or reveal show up here.';
      return;
    }
    sum.textContent = all.length + ' problem' + (all.length === 1 ? '' : 's') + ' tried, ' + right +
      ' right first time (' + Math.round(100 * right / all.length) + '%).';

    // By topic, the weakest first.
    var topics = {};
    all.forEach(function (a) {
      var k = a.kind + '|' + a.topic;
      var t = topics[k] || (topics[k] = { kind: a.kind, topic: a.topic, n: 0, right: 0, missed: 0, open: 0, levels: {} });
      t.n++;
      if (a.status === 'right') t.right++; else t.missed++;
      if (a.status === 'missed' && !a.cleared) t.open++;
      t.levels[a.level] = true;
    });
    var rows = Object.keys(topics).map(function (k) { return topics[k]; });
    rows.sort(function (a, b) { return (b.missed / b.n) - (a.missed / a.n) || b.n - a.n; });
    var table = document.createElement('table');
    table.className = 'practice-table';
    var thead = document.createElement('tr');
    ['Topic', 'Kind', 'Levels', 'Tried', 'Right first time', 'Missed', ''].forEach(function (t) {
      var th = document.createElement('th');
      th.textContent = t;
      thead.appendChild(th);
    });
    table.appendChild(thead);
    rows.forEach(function (t) {
      var tr = document.createElement('tr');
      var pct = Math.round(100 * t.right / t.n);
      [t.topic, kindName(t.kind), LEVELS.filter(function (l) { return t.levels[l]; }).map(level).join(', '),
        String(t.n), pct + '%', String(t.missed)].forEach(function (v, i) {
        var td = document.createElement('td');
        td.textContent = v;
        if (i === 4) {
          var bar = document.createElement('span');
          bar.className = 'practice-bar';
          bar.style.width = Math.max(2, pct * 0.6) + 'px';
          td.insertBefore(bar, td.firstChild);
        }
        tr.appendChild(td);
      });
      var td = document.createElement('td');
      td.appendChild(button('Practise', 'daily-link', 'A new problem on this topic', function () {
        var w = {};
        catalog.forEach(function (c) { w[c.template] = c.topic === t.topic && c.kind === t.kind ? 1 : 0; });
        ask({ type: 'practiceNew', kind: t.kind, weights: w }, 'new');
      }));
      tr.appendChild(td);
      table.appendChild(tr);
    });
    recordEl.appendChild(table);

    // Misses not yet put right.
    var misses = all.filter(function (a) { return a.status === 'missed' && !a.cleared; }).reverse();
    var mh = document.createElement('h3');
    mh.textContent = misses.length ? 'Missed problems to try again (' + misses.length + ')' : 'No missed problems left to try again.';
    recordEl.appendChild(mh);
    if (misses.length) {
      var all1 = button('Try them all again', 'primary', 'Try every missed problem again, in a set', function () { retryAll(misses.slice(0, 10)); });
      recordEl.appendChild(all1);
    }
    misses.slice(0, 60).forEach(function (a) {
      var m = div('practice-miss', recordEl);
      var badge = document.createElement('span');
      badge.className = 'daily-badge ' + a.kind + ' ' + String(a.level).toLowerCase();
      badge.textContent = kindName(a.kind) + ' · ' + level(a.level);
      m.appendChild(badge);
      var what = document.createElement('span');
      what.className = 'practice-miss-what';
      what.textContent = a.title + ' · ' + new Date(a.at).toLocaleDateString();
      m.appendChild(what);
      if (a.wrong) {
        var g = document.createElement('span');
        g.className = 'practice-miss-given';
        g.appendChild(document.createTextNode('you: '));
        var gs = document.createElement('span');
        g.appendChild(gs);
        staticMath(gs, a.wrong);
        m.appendChild(g);
      }
      var grow = document.createElement('span');
      grow.className = 'grow';
      m.appendChild(grow);
      m.appendChild(button('Try again', '', 'The same problem again', function () { retry(a); }));
      m.appendChild(button('Similar one', '', 'A new problem of the same type', function () {
        ask({ type: 'practiceNew', kind: a.kind, level: a.level, weights: onlyTemplate(a.template) }, 'new');
      }));
    });
  }

  function retry(a) {
    ask({ type: 'practiceRemake', template: a.template, seed: a.seed }, { retryOf: a.id });
  }

  function retryAll(list) {
    var got = [];
    var left = list.length;
    list.forEach(function (a) {
      ask({ type: 'practiceRemake', template: a.template, seed: a.seed }, { gather: function (p) {
        if (p && !p.error) { p._retryOf = a.id; got.push(p); }
        if (--left === 0) {
          show(got, true);
          cards.forEach(function (c) { c.retryOf = c.problem._retryOf; });
          setStatus('');
        }
      } });
    });
  }

  // ---- Buttons and keys ----------------------------------------------------

  newBtn.addEventListener('click', newProblem);
  setBtn.addEventListener('click', newSet);
  focusBox.addEventListener('change', save);
  kindSel.addEventListener('change', save);
  levelSel.addEventListener('change', save);
  recordBtn.addEventListener('click', function () {
    showRecord = !showRecord;
    draw();
  });
  window.addEventListener('keydown', function (e) {
    if (!showing()) return;
    if ((e.ctrlKey || e.metaKey) && e.key === 'Enter' && !setMode) {
      e.preventDefault();
      e.stopPropagation();
      newProblem();
    }
  }, true);

  // ---- Showing the page ----------------------------------------------------

  function setViewButtons(view) {
    document.querySelectorAll('#views button').forEach(function (b) {
      b.classList.toggle('on', b.dataset.view === view);
    });
  }

  function open() {
    if (window.daily) window.daily.open();
    document.body.classList.add('practice-view');
    setViewButtons('practice');
    draw();
  }

  // ---- Called by Rust through evaluate_script ------------------------------

  window.practice = {
    open: open,
    init: function (info) {
      record = info.record || record;
      record.attempts = record.attempts || [];
      catalog = info.catalog || [];
      focusBox.checked = !!record.focus;
      if (record.kind != null) kindSel.value = record.kind;
      if (record.level != null) levelSel.value = record.level;
      // Attempts left open (shown, never answered) don't count.
      record.attempts = record.attempts.filter(function (a) { return a.status !== 'open'; });
    },
    problem: function (msg) {
      var what = waiting[msg.token];
      delete waiting[msg.token];
      var p = msg.problem || {};
      if (what && what.gather) { what.gather(p); return; }
      if (p.error) { setStatus(p.error, true); return; }
      setStatus('');
      show([p], false, what && what.retryOf);
    },
    set: function (msg) {
      delete waiting[msg.token];
      setStatus('');
      show(msg.problems || [], true);
    },
    marked: function (msg) {
      var what = waiting[msg.token];
      delete waiting[msg.token];
      if (what && what.card) marked(what.card, what.latex, msg.result || {});
    },
    status: function (s) { setStatus(s.error || s.text || '', !!s.error); },
    // For tests.
    record: function () { return record; },
    cards: function () { return cards; }
  };

  // Entries for the command palette, where this build has one.
  if (window.palette && window.palette.register) {
    window.palette.register({ id: 'practice.open', title: 'Practice: open', keywords: 'practice problems drill quiz', view: 'any', run: open });
    window.palette.register({ id: 'practice.new', title: 'Practice: new problem', keywords: 'practice problem next', view: 'any', run: function () { open(); newProblem(); } });
    window.palette.register({ id: 'practice.set', title: 'Practice: set of 10', keywords: 'practice set daily ten', view: 'any', run: function () { open(); newSet(); } });
    window.palette.register({ id: 'practice.record', title: 'Practice: my record and missed problems', keywords: 'practice record missed stats', view: 'any', run: function () { open(); showRecord = true; draw(); } });
  }

  send({ type: 'practiceInit' });
})();
