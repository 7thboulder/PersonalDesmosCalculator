// Practice: new problems like the daily ones, made by the engine from
// templates that know each answer exactly, so marking never depends on
// Solve. Every attempt goes in a record (practice.json): right first time,
// right after a miss, or missed (a wrong answer, or the answer or working
// shown first). Missed problems can be tried again, and "Focus on what I
// miss" serves more of the templates missed most.
//
// A problem can have parts, each with its own answer: a number, an
// expression (checked by its values, antiderivatives up to a constant)
// or a set of equations (set up a system's differential equations, in any
// arrangement). Working can be checked line by line, sets can be made to
// order, timed, and each problem type comes back for review on a spaced
// schedule (1, 3, 7, 14, 30 days) once it's answered.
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
  var customBtn = document.getElementById('practice-custom-btn');
  var reviewBtn = document.getElementById('practice-review');
  var timedBox = document.getElementById('practice-timed');
  var minutesIn = document.getElementById('practice-minutes');
  var focusBox = document.getElementById('practice-focus');
  var recordBtn = document.getElementById('practice-record-btn');
  var statusEl = document.getElementById('practice-status');
  var timerEl = document.getElementById('practice-timer');
  var customEl = document.getElementById('practice-custom');
  var bodyEl = document.getElementById('practice-body');
  var recordEl = document.getElementById('practice-record');

  var KIND = {
    integral: 'Integral', derivative: 'Derivative', differential: 'Differential Equation', physics: 'Physics',
    dynamics: 'Physics System', pde: 'PDE', multiple: 'Multiple Integral', transform: 'Transform'
  };
  var KINDS = ['integral', 'derivative', 'differential', 'physics', 'dynamics', 'pde', 'multiple', 'transform'];
  var LEVELS = ['BEGINNER', 'EASY', 'MEDIUM', 'HARD', 'EXPERT'];
  // Days until a problem type comes back, by how many times in a row it
  // was right first time.
  var INTERVALS = [1, 3, 7, 14, 30];
  var DAY = 86400000;

  var record = { version: 1, focus: false, attempts: [], review: {}, sets: [], settings: {} };
  var catalog = [];
  var token = 0;
  var waiting = {};             // token -> what was asked
  var cards = [];               // the problems showing
  var setMode = false;          // the cards are a set
  var setName = '';
  var recent = [];              // templates shown lately, to vary what comes next
  var showRecord = false;
  var showCustom = false;
  var timer = null;             // { end, limit, started, name } while a timed set runs
  var tick = null;

  function level(l) { return String(l || '').charAt(0) + String(l || '').slice(1).toLowerCase(); }
  function kindName(k) { return KIND[k] || k; }
  function showing() { return document.body.classList.contains('practice-view'); }
  function now() { return Date.now(); }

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
    record.settings = record.settings || {};
    record.settings.timed = timedBox.checked;
    record.settings.minutes = minutes();
    send({ type: 'practiceSave', record: record });
    drawReviewButton();
  }

  function minutes() {
    var m = parseFloat(minutesIn.value);
    return isFinite(m) && m > 0 ? Math.min(m, 600) : 15;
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
    stopTimer();
    ask({
      type: 'practiceNew',
      kind: kindSel.value || null,
      level: levelSel.value || null,
      weights: weights(),
      avoid: recent.slice(-5)
    }, 'new');
    setStatus('Making a problem…');
  }

  function newSet() {
    ask({ type: 'practiceSet', weights: weights() }, { set: 'Set of 10' });
    setStatus('Making a set of 10…');
  }

  function customSet(spec, name) {
    ask({
      type: 'practiceCustom',
      kinds: spec.kinds || [],
      levels: spec.levels || [],
      topics: spec.topics || [],
      count: spec.count || 10,
      weights: weights()
    }, { set: name || 'Custom set' });
    setStatus('Making ' + (name ? '"' + name + '"' : 'your set') + '…');
  }

  // ---- Spaced review -------------------------------------------------------

  // Problem types due for review: each answered type comes back after 1,
  // 3, 7, 14 then 30 days while it keeps being right first time, and the
  // next day after a miss.
  function due() {
    var t = now();
    var known = {};
    catalog.forEach(function (c) { known[c.template] = true; });
    return Object.keys(record.review || {}).filter(function (id) {
      return known[id] && record.review[id].due <= t;
    }).sort(function (a, b) { return record.review[a].due - record.review[b].due; });
  }

  function reviewed(a) {
    if (a.reviewed) return;
    a.reviewed = true;
    var r = record.review[a.template] || { box: 0, due: 0 };
    r.box = a.status === 'right' ? Math.min(r.box + 1, INTERVALS.length) : 0;
    r.due = startOfDay(now()) + (r.box ? INTERVALS[r.box - 1] : 1) * DAY;
    r.last = now();
    record.review[a.template] = r;
  }

  function startOfDay(t) {
    var d = new Date(t);
    d.setHours(0, 0, 0, 0);
    return d.getTime();
  }

  function drawReviewButton() {
    var n = due().length;
    reviewBtn.textContent = n ? 'Review (' + n + ' due)' : 'Review';
    reviewBtn.classList.toggle('due', n > 0);
    reviewBtn.title = n ? 'Problem types due for review today, on a spaced schedule' :
      'Nothing is due for review. Problem types come back 1, 3, 7, 14 and 30 days after you answer them.';
  }

  function startReview() {
    var list = due();
    if (!list.length) { setStatus('Nothing is due for review today. Answered problem types come back on a spaced schedule.'); return; }
    customSet({ topics: list.slice(0, 10), count: Math.min(list.length, 10) }, 'Review');
  }

  // ---- Timed sets ----------------------------------------------------------

  function startTimer(name) {
    stopTimer();
    if (!timedBox.checked) return;
    var limit = minutes() * 60000;
    timer = { end: now() + limit, limit: limit, started: now(), name: name };
    tick = setInterval(drawTimer, 1000);
    drawTimer();
  }

  function stopTimer() {
    if (tick) clearInterval(tick);
    tick = null;
    timer = null;
    drawTimer();
  }

  function drawTimer() {
    if (!timer) { timerEl.textContent = ''; timerEl.className = ''; return; }
    var left = Math.max(0, timer.end - now());
    var s = Math.ceil(left / 1000);
    timerEl.textContent = '⏱ ' + Math.floor(s / 60) + ':' + ('0' + s % 60).slice(-2) + ' left';
    timerEl.className = 'on' + (left < 60000 ? ' low' : '');
    if (left <= 0) timeUp();
  }

  function allDone() {
    return cards.length && cards.every(function (c) { return c.state.solved || (c.attempt && c.attempt.shown); });
  }

  // Time is up: whatever isn't answered is missed, and nothing more can be
  // marked in this set.
  function timeUp() {
    if (!timer) return;
    cards.forEach(function (c) {
      c.state.locked = true;
      if (!c.state.solved) {
        var a = attemptFor(c);
        a.status = 'missed';
        a.timedOut = true;
        reviewed(a);
      }
    });
    finishRun(true);
    draw();
  }

  function finishRun(out) {
    if (!timer) return;
    var right = cards.filter(function (c) { return c.attempt && c.attempt.status === 'right'; }).length;
    var runs = record.settings.runs = record.settings.runs || [];
    runs.push({ at: timer.started, name: timer.name, n: cards.length, right: right,
      secs: Math.round((Math.min(now(), timer.end) - timer.started) / 1000), limit: Math.round(timer.limit / 1000), out: !!out });
    if (runs.length > 100) runs.splice(0, runs.length - 100);
    setStatus((out ? 'Time is up: ' : 'Finished in ' + clock((now() - timer.started) / 1000) + ': ') +
      right + ' of ' + cards.length + ' right first time.');
    stopTimer();
    save();
  }

  function clock(secs) {
    secs = Math.round(secs);
    return Math.floor(secs / 60) + ':' + ('0' + secs % 60).slice(-2);
  }

  // ---- Attempts ------------------------------------------------------------

  function attemptFor(card) {
    if (card.attempt) return card.attempt;
    var p = card.problem;
    var a = {
      id: now().toString(36) + Math.random().toString(36).slice(2, 6),
      at: now(),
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
    if (timer) a.timed = timer.started;
    record.attempts.push(a);
    card.attempt = a;
    return a;
  }

  // A retry put right first time clears the miss it retries.
  function cleared(a) {
    if (!a.retryOf || a.status !== 'right') return;
    record.attempts.forEach(function (b) { if (b.id === a.retryOf) b.cleared = true; });
  }

  function parts(p) {
    if (p.parts && p.parts.length) return p.parts;
    return [{ label: '', ask: '', prefix: '', answer: p.answer, kind: 'number', value: p.value }];
  }

  function newState(p) {
    return {
      hints: 0, solved: false, answer: false, solution: false, locked: false, started: now(),
      parts: parts(p).map(function () { return { solved: false, tries: 0, feedback: null, checking: false, shown: false, given: [] }; }),
      working: null, motion: null
    };
  }

  function partLatex(c, i) {
    var ps = c.state.parts[i];
    return (ps.fields || []).map(function (f) { return f.latex().trim(); });
  }

  function check(c, i) {
    var ps = c.state.parts[i];
    // One mark at a time: Enter pressed twice is one try.
    if (ps.checking || c.state.locked) return;
    var part = parts(c.problem)[i];
    var given = partLatex(c, i).filter(function (l) { return l; });
    if (!given.length) { ps.feedback = { problem: 'Type an answer first.' }; drawPart(c, i); return; }
    ps.checking = true;
    drawPart(c, i);
    var latex = part.kind === 'equations' ? given : given[0];
    ask({ type: 'practiceMark', latex: latex, template: c.problem.template, seed: c.problem.seed, part: i },
      { card: c, part: i, latex: latex });
  }

  function marked(c, i, latex, result) {
    var ps = c.state.parts[i];
    ps.checking = false;
    if (result.problem) {
      ps.feedback = { problem: result.problem };
      drawPart(c, i);
      return;
    }
    var a = attemptFor(c);
    a.parts = a.parts || parts(c.problem).map(function () { return { tries: 0, right: false }; });
    if (ps.solved) { drawPart(c, i); return; }
    ps.tries++;
    a.tries++;
    a.parts[i].tries++;
    a.given = Array.isArray(latex) ? latex.join(',\\ ') : latex;
    if (result.right) {
      ps.solved = true;
      a.parts[i].right = true;
      ps.feedback = { right: true, value: result.value, note: result.note };
    } else {
      a.status = 'missed';
      if (!a.wrong) a.wrong = a.given;
      ps.feedback = { right: false, value: result.value, note: result.note };
      reviewed(a);
    }
    var all = c.state.parts.every(function (s) { return s.solved; });
    if (all && !c.state.solved) {
      c.state.solved = true;
      if (a.status === 'open') a.status = 'right';
      a.secs = Math.max(1, Math.round((now() - c.state.started) / 1000));
      cleared(a);
      reviewed(a);
    }
    save();
    drawCard(c);
    if (showRecord) drawRecord();
    drawScore();
    if (timer && allDone()) finishRun(false);
    // The next part's box, so the parts go one after another.
    if (result.right) focusNext(c, i);
  }

  function focusNext(c, i) {
    var list = c.state.parts;
    for (var j = i + 1; j < list.length; j++) {
      if (!list[j].solved && list[j].fields && list[j].fields[0]) { list[j].fields[0].focus(); return; }
    }
  }

  function reveal(c, what, i) {
    var a = attemptFor(c);
    if (what === 'hint') {
      c.state.hints++;
      a.hints = Math.max(a.hints, c.state.hints);
    } else {
      // Seeing an answer or the working before getting it is a miss.
      if (!c.state.solved) {
        a.status = 'missed';
        reviewed(a);
      }
      a.shown = true;
      if (what === 'part') c.state.parts[i].shown = true;
      else if (what === 'answer') { c.state.answer = true; c.state.parts.forEach(function (s) { s.shown = true; }); }
      else c.state.solution = true;
    }
    save();
    drawCard(c);
    drawScore();
    if (timer && allDone()) finishRun(false);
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

  function span(cls, parent, text) {
    var s = document.createElement('span');
    if (cls) s.className = cls;
    if (text != null) s.textContent = text;
    if (parent) parent.appendChild(s);
    return s;
  }

  function show(problems, asSet, retryOf, name) {
    stopMotions();
    setMode = asSet;
    setName = name || (asSet ? 'Set' : '');
    cards = problems.map(function (p) {
      recent.push(p.template);
      return { problem: p, attempt: null, retryOf: retryOf || null, state: newState(p) };
    });
    recent = recent.slice(-10);
    showRecord = false;
    showCustom = false;
    draw();
    var first = cards[0];
    var f = first && first.state.parts[0].fields;
    if (f && f[0]) setTimeout(function () { f[0].focus(); }, 0);
  }

  function draw() {
    recordEl.style.display = showRecord ? '' : 'none';
    customEl.style.display = showCustom ? '' : 'none';
    bodyEl.style.display = showRecord || showCustom ? 'none' : '';
    recordBtn.classList.toggle('on', showRecord);
    customBtn.classList.toggle('on', showCustom);
    if (showRecord) { drawRecord(); return; }
    if (showCustom) { drawCustom(); return; }
    bodyEl.textContent = '';
    if (!cards.length) {
      var empty = div('daily-empty', bodyEl);
      empty.textContent = 'Choose a kind and level, then press "New problem", "Set of 10" for one of each like a day of daily problems, or "Custom set" to pick your own mix.';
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
    var done = cards.filter(function (c) { return c.attempt && (c.state.solved || c.attempt.shown || c.state.locked); });
    var right = cards.filter(function (c) { return c.attempt && c.attempt.status === 'right'; });
    el.textContent = setName + ' of ' + cards.length + ': ' + right.length + ' right first time, ' +
      done.length + ' of ' + cards.length + ' finished.';
  }

  function drawCard(c) {
    var p = c.problem;
    var el = c.el;
    if (!el) return;
    // Redrawing makes new answer boxes; the keyboard stays where it was,
    // so a wrong answer can be fixed straight away.
    var active = document.activeElement;
    var focusAt = null;
    c.state.parts.forEach(function (ps, i) {
      (ps.fields || []).forEach(function (f, j) {
        if (active && f.el && f.el().contains(active)) focusAt = [i, j];
      });
      ps.given = partLatex(c, i);
    });
    var workingFocus = c.state.working && c.state.working.fields &&
      c.state.working.fields.findIndex(function (f) { return active && f.el && f.el().contains(active); });
    // The working's lines as typed, unless a key just changed the list.
    if (c.state.working && c.state.working.fields && !c.state.working.fresh) c.state.working.lines = c.state.working.fields.map(function (f) { return f.latex(); });
    if (c.state.motion) c.state.motion.stop();
    el.textContent = '';

    var top = div('daily-problem-top', el);
    var badge = span('daily-badge ' + p.kind + ' ' + String(p.level).toLowerCase(), top, kindName(p.kind) + ' · ' + level(p.level));
    badge.title = p.template;
    span('practice-topic', top, p.topic);
    span('daily-title', top, p.title);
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
        staticMath(span('', d), l.latex);
      } else {
        richText(div('daily-text', st), l.text);
      }
    });

    // The parts, each with its own answer boxes.
    c.partEls = [];
    parts(p).forEach(function (part, i) {
      var pe = div('practice-part', el);
      c.partEls[i] = pe;
      drawPart(c, i);
    });

    // Hints, the answer and the working.
    var rev = div('daily-reveal', el);
    (p.hints || []).forEach(function (h, i) {
      if (i < c.state.hints) {
        var hr = div('daily-hint', rev);
        var b = document.createElement('b');
        b.textContent = 'Hint ' + (i + 1) + ': ';
        hr.appendChild(b);
        richText(span('', hr), h);
      }
    });
    var acts = div('practice-actions', rev);
    if (c.state.hints < (p.hints || []).length) {
      acts.appendChild(button('Hint ' + (c.state.hints + 1), 'daily-reveal-btn', 'Show the next hint', function () { reveal(c, 'hint'); }));
    }
    if (!c.state.answer && !c.state.solved) {
      acts.appendChild(button(parts(p).length > 1 ? 'Show all answers' : 'Show answer', 'daily-reveal-btn', 'Show the answer (counts as a miss)', function () { reveal(c, 'answer'); }));
    }
    if (!c.state.solution) {
      acts.appendChild(button('Show worked solution', 'daily-reveal-btn',
        c.state.solved ? 'Show the working' : 'Show the working (counts as a miss)', function () { reveal(c, 'solution'); }));
    }
    acts.appendChild(button(c.state.working ? 'Hide my working' : 'Check my working', 'daily-reveal-btn',
      'Type your working a line at a time and check each line (doesn\u2019t count against you)', function () {
        if (c.state.working) c.state.working = null;
        else c.state.working = { part: firstOpenPart(c), lines: [''], marks: [] };
        drawCard(c);
        var w = c.state.working;
        if (w && w.fields && w.fields[0]) w.fields[0].focus();
      }));
    span('grow', acts);
    if (c.attempt && c.attempt.status === 'missed') {
      acts.appendChild(button('Try a similar one', '', 'A new problem of the same type', function () {
        ask({ type: 'practiceNew', kind: p.kind, level: p.level, weights: onlyTemplate(p.template) }, 'new');
      }));
    }
    if (!setMode) acts.appendChild(button('Next problem', 'primary', 'A new problem (Ctrl+Enter)', newProblem));

    if (c.state.working) drawWorking(c, div('practice-working', rev));

    var finished = c.state.solved || c.state.solution || c.state.answer;
    if (finished && p.graph) {
      var gb = div('practice-after', rev);
      var live = p.kind === 'pde' && !p.graph.threeD;
      gb.appendChild(button(live ? 'Open the live simulation' : 'Open the graph', 'primary',
        live ? 'A new graph with the PDE and its conditions, simulated live (press Play)' : 'A new graph with this problem drawn', function () { openGraph(p); }));
      span('practice-after-note', gb, live ? 'Opens a new graph with the equation and its conditions; press Play to watch it.' : '');
    }
    if (finished && p.motion) drawMotion(c, div('practice-motion', rev));

    if (c.state.answer || c.state.solution || c.state.solved) {
      var ans = div('practice-answer-shown', rev);
      if (parts(p).length > 1) {
        parts(p).forEach(function (part) {
          var line = div('', ans);
          line.appendChild(document.createTextNode((part.label || 'Answer') + ': '));
          staticMath(span('', line), answerLatex(part));
        });
      } else {
        ans.appendChild(document.createTextNode('Answer: '));
        staticMath(span('', ans), answerLatex(parts(p)[0]));
      }
    }
    if (c.state.solution) drawSolution(p, rev);
    el.classList.toggle('practice-right', !!c.state.solved);
    el.classList.toggle('practice-missed', !!(c.attempt && c.attempt.status === 'missed'));
    el.classList.toggle('practice-locked', !!c.state.locked);
    if (focusAt && !c.state.solved) {
      var f = c.state.parts[focusAt[0]].fields;
      if (f && f[focusAt[1]]) f[focusAt[1]].focus();
    } else if (workingFocus != null && workingFocus >= 0 && c.state.working && c.state.working.fields[workingFocus]) {
      c.state.working.fields[workingFocus].focus();
    }
  }

  // The worked solution: the key idea, the steps (each with why it's the
  // right move), headed by part, and how to check the answer.
  function drawSolution(p, parent) {
    var box = div('dsolve daily-dsolve practice-solution', parent);
    if (p.idea) {
      var idea = div('practice-idea', box);
      span('practice-sol-label', idea, 'The idea');
      richText(div('', idea), p.idea);
    }
    var list = null;
    (p.steps || []).forEach(function (stp) {
      if (stp.heading) {
        richText(div('practice-sol-heading', box), stp.note);
        list = null;
        return;
      }
      if (!list) {
        list = document.createElement('ol');
        list.className = 'dsolve-steps';
        box.appendChild(list);
      }
      var li = document.createElement('li');
      if (stp.note) richText(div('note', li), stp.note);
      if (stp.latex) staticMath(span('', div('math', li)), stp.latex);
      if (stp.why) richText(div('practice-why', li), stp.why);
      list.appendChild(li);
    });
    if ((p.verify || []).length) {
      var v = div('practice-verify', box);
      span('practice-sol-label', v, 'Check the answer');
      p.verify.forEach(function (stp) {
        var row = div('practice-verify-row', v);
        if (stp.note) richText(div('note', row), stp.note);
        if (stp.latex) staticMath(span('', div('math', row)), stp.latex);
      });
    }
  }

  function firstOpenPart(c) {
    for (var i = 0; i < c.state.parts.length; i++) if (!c.state.parts[i].solved) return i;
    return 0;
  }

  function answerLatex(part) {
    if (part.kind === 'number') return (part.prefix || '') + part.answer + approx(part);
    if (part.kind === 'function') return (part.prefix || '') + part.answer + (part.plusC ? '+C' : '');
    return part.answer;
  }

  // One part: what it asks, its boxes, Check, and what marking said.
  function drawPart(c, i) {
    var pe = c.partEls && c.partEls[i];
    if (!pe) return;
    var part = parts(c.problem)[i];
    var ps = c.state.parts[i];
    if (ps.fields) ps.given = partLatex(c, i);
    pe.textContent = '';
    pe.className = 'practice-part' + (ps.solved ? ' solved' : '') + (c.state.parts.length > 1 ? ' numbered' : '');
    if (c.state.parts.length > 1 || part.ask) {
      var head = div('practice-part-head', pe);
      if (c.state.parts.length > 1) span('practice-part-n', head, (i + 1) + (part.label ? '. ' + part.label : ''));
      if (part.ask) richText(span('practice-part-ask', head), part.ask);
    }
    var row = div('practice-answer', pe);
    var n = part.kind === 'equations' ? Math.max(1, part.count || 1) : 1;
    var boxes = div('practice-boxes' + (n > 1 ? ' stack' : ''), row);
    ps.fields = [];
    for (var j = 0; j < n; j++) {
      (function (j) {
        var line = div('practice-box-line', boxes);
        if (part.prefix) staticMath(span('practice-prefix', line), part.prefix);
        else if (j === 0 && n === 1) span('practice-label', line, 'Answer');
        var box = span('practice-field', line);
        var f = MQ.MathField(box, Object.assign({}, panel.mathOptions || {}, {
          handlers: {
            enter: function () {
              if (j + 1 < n) ps.fields[j + 1].focus();
              else check(c, i);
            }
          }
        }));
        if (ps.given && ps.given[j]) f.latex(ps.given[j]);
        if (ps.solved || c.state.locked) box.classList.add('done');
        ps.fields.push(f);
      })(j);
    }
    var side = div('practice-check', row);
    var chk = button('Check', 'primary', part.kind === 'equations' ?
      'Mark these equations (Enter): any equivalent form counts, rearranged, scaled or solved for a different term' :
      part.kind === 'function' ? 'Mark this expression (Enter): it is checked by its values' + (part.plusC ? ', up to a constant' : '') :
      'Mark this answer (Enter). Exact answers and decimals both count, to 4 decimal places.', function () { check(c, i); });
    chk.disabled = !!(ps.solved || c.state.locked);
    side.appendChild(chk);
    if (c.state.parts.length > 1 && !ps.solved && !ps.shown && !c.state.locked) {
      side.appendChild(button('Show', 'daily-reveal-btn small', 'Show this part\u2019s answer (counts as a miss)', function () { reveal(c, 'part', i); }));
    }
    var fb = div('practice-feedback', pe);
    drawFeedback(c, i, fb);
    if (ps.shown && !ps.solved && c.state.parts.length > 1) {
      var sh = div('practice-answer-shown', pe);
      sh.appendChild(document.createTextNode('Answer: '));
      staticMath(span('', sh), answerLatex(part));
    }
    if (part.kind === 'equations' && !ps.solved) {
      var tip = div('practice-tip', pe);
      tip.textContent = 'One equation per box' + (part.unknowns && part.unknowns.length ? ', in ' + part.unknowns.map(plain).join(', ') : '') +
        '. Write derivatives as x\u2032\u2032, \u1e8d, d\u00b2x/dt\u00b2 or u_t, in any arrangement.';
    } else if (part.kind === 'function' && part.plusC && !ps.solved) {
      div('practice-tip', pe).textContent = 'Any antiderivative counts; the +C is optional.';
    }
  }

  // "≈ 0.7854" after an exact answer that isn't a plain number.
  function approx(part) {
    if (part.value == null || /^-?\d+$/.test(String(part.answer).trim())) return '';
    return '\\approx ' + roundTo(part.value);
  }

  function roundTo(v) {
    if (v == null || !isFinite(v)) return String(v);
    var s = Math.abs(v) >= 1e6 ? v.toPrecision(7) : (Math.round(v * 1e4) / 1e4).toString();
    return s.replace(/e\+?(-?\d+)/, '\\cdot 10^{$1}');
  }

  function drawFeedback(c, i, el) {
    var ps = c.state.parts[i];
    el.textContent = '';
    el.className = 'practice-feedback';
    var f = ps.feedback;
    if (ps.checking) { el.textContent = 'Checking…'; return; }
    if (c.state.locked && !ps.solved) { el.className += ' problem'; el.textContent = 'Time is up.'; return; }
    if (!f) return;
    if (f.problem) {
      el.className += ' problem';
      richText(el, f.problem);
    } else if (f.right) {
      el.className += ' right';
      el.textContent = ps.tries > 1 ? '✓ Right, on try ' + ps.tries + '.' :
        (c.attempt && c.attempt.shown ? '✓ Right.' : '✓ Right first time.');
    } else {
      el.className += ' wrong';
      el.textContent = '✗ Not quite' + (f.value != null && parts(c.problem)[i].kind === 'number' ? ' (yours is ' + roundTo(f.value) + ')' : '') + '.';
      if (f.note) richText(span('practice-note', el), ' ' + f.note);
      else el.appendChild(document.createTextNode(' Try again, or take a hint.'));
    }
  }

  // Plain text for a short LaTeX name, as θ₁ for \theta_{1}.
  function plain(latex) {
    var sub = { 0: '₀', 1: '₁', 2: '₂', 3: '₃', 4: '₄', 5: '₅', 6: '₆', 7: '₇', 8: '₈', 9: '₉' };
    return String(latex)
      .replace(/\\left|\\right/g, '')
      .replace(/\\(theta|phi|omega|alpha|beta|psi)/g, function (m, g) {
        return { theta: 'θ', phi: 'φ', omega: 'ω', alpha: 'α', beta: 'β', psi: 'ψ' }[g];
      })
      .replace(/_\{(\d+)\}|_(\d)/g, function (m, a, b) {
        return String(a || b).split('').map(function (d) { return sub[d]; }).join('');
      })
      .replace(/_\{([a-z]+)\}/g, '_$1');
  }

  // ---- Checking working line by line ---------------------------------------

  function drawWorking(c, el) {
    var w = c.state.working;
    var list = parts(c.problem);
    var head = div('practice-working-head', el);
    span('', head, 'Your working, a line at a time (Enter for a new line). Each line is checked on its own and doesn\u2019t count against you.');
    if (list.length > 1) {
      var sel = document.createElement('select');
      list.forEach(function (part, i) {
        var o = document.createElement('option');
        o.value = i;
        o.textContent = 'For part ' + (i + 1) + (part.label ? ': ' + part.label : '');
        sel.appendChild(o);
      });
      sel.value = w.part;
      sel.addEventListener('change', function () { w.part = +sel.value; w.marks = []; drawCard(c); });
      head.appendChild(sel);
    }
    w.fields = [];
    w.fresh = false;
    var lines = div('practice-working-lines', el);
    w.lines.forEach(function (l, j) {
      var line = div('practice-working-line', lines);
      var box = span('practice-field', line);
      var f = MQ.MathField(box, Object.assign({}, panel.mathOptions || {}, {
        handlers: {
          enter: function () {
            w.lines = w.fields.map(function (g) { return g.latex(); });
            w.lines.splice(j + 1, 0, '');
            w.marks.splice(j + 1, 0, null);
            w.fresh = true;
            drawCard(c);
            if (w.fields[j + 1]) w.fields[j + 1].focus();
          },
          deleteOutOf: function (dir) {
            if (f.latex() !== '' || w.lines.length < 2) return;
            w.lines = w.fields.map(function (g) { return g.latex(); });
            w.lines.splice(j, 1);
            w.marks.splice(j, 1);
            w.fresh = true;
            drawCard(c);
            var k = Math.max(0, j - 1);
            if (w.fields[k]) w.fields[k].focus();
          }
        }
      }));
      if (l) f.latex(l);
      w.fields.push(f);
      var m = w.marks[j];
      var mk = span('practice-step-mark', line);
      if (m) {
        mk.textContent = m.ok === true ? '✓' : m.ok === false ? '✗' : '·';
        mk.className += m.ok === true ? ' right' : m.ok === false ? ' wrong' : '';
        if (m.note) richText(span('practice-step-note', line), m.note);
      }
    });
    var acts = div('practice-actions', el);
    acts.appendChild(button('Check these lines', 'primary', 'Check each line of working', function () {
      w.lines = w.fields.map(function (g) { return g.latex(); });
      ask({ type: 'practiceSteps', template: c.problem.template, seed: c.problem.seed, part: w.part, lines: w.lines },
        { steps: c });
      w.checking = true;
    }));
    acts.appendChild(button('Clear', '', 'Start the working again', function () { w.lines = ['']; w.marks = []; w.fresh = true; drawCard(c); }));
  }

  function stepsBack(c, result) {
    var w = c.state.working;
    if (!w) return;
    w.checking = false;
    if (result.error) { setStatus(result.error, true); return; }
    w.marks = result.lines || [];
    drawCard(c);
  }

  // ---- Motion after answering ----------------------------------------------

  function stopMotions() {
    cards.forEach(function (c) { if (c.state && c.state.motion) c.state.motion.stop(); });
  }

  // The system moving, drawn from the solution the template knows: springs
  // and masses, pendulums, tanks, a path, or the solution curves in time.
  function drawMotion(c, el) {
    var m = c.problem.motion;
    var n = m.t.length;
    if (!n) return;
    var head = div('practice-motion-head', el);
    var play = button('▶ Play', 'primary', 'Watch the system move', function () { if (player.playing) player.stop(); else player.play(); });
    head.appendChild(play);
    var slider = document.createElement('input');
    slider.type = 'range';
    slider.min = 0;
    slider.max = n - 1;
    slider.value = 0;
    head.appendChild(slider);
    var read = span('practice-motion-read', head);
    var canvas = document.createElement('canvas');
    canvas.className = 'practice-canvas';
    el.appendChild(canvas);
    var W = 560, H = m.picture === 'plot' || m.picture === 'path' ? 260 : 220;
    var dpr = window.devicePixelRatio || 1;
    canvas.width = W * dpr;
    canvas.height = H * dpr;
    canvas.style.width = W + 'px';
    canvas.style.height = H + 'px';
    var g = canvas.getContext('2d');
    var tEnd = m.t[n - 1] || 1;
    // The whole run takes 6 to 15 seconds to watch.
    var wall = Math.max(6, Math.min(15, tEnd)) * 1000;
    var player = {
      playing: false, frame: 0, raf: 0, last: 0,
      play: function () {
        if (player.frame >= n - 1) player.frame = 0;
        player.playing = true;
        player.last = performance.now();
        play.textContent = '❚❚ Pause';
        var step = function (t) {
          if (!player.playing) return;
          var adv = (t - player.last) / wall * (n - 1);
          player.last = t;
          player.frame = Math.min(n - 1, player.frame + adv);
          render();
          if (player.frame >= n - 1) { player.stop(); return; }
          player.raf = requestAnimationFrame(step);
        };
        player.raf = requestAnimationFrame(step);
      },
      stop: function () {
        player.playing = false;
        cancelAnimationFrame(player.raf);
        play.textContent = '▶ Play';
      }
    };
    c.state.motion = player;
    slider.addEventListener('input', function () { player.stop(); player.frame = +slider.value; render(); });
    function at(k, f) {
      var s = m.series[k];
      var i = Math.floor(f), j = Math.min(n - 1, i + 1), u = f - i;
      return s[i] + (s[j] - s[i]) * u;
    }
    function render() {
      var f = player.frame;
      slider.value = Math.round(f);
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.clearRect(0, 0, W, H);
      g.fillStyle = '#fff';
      g.fillRect(0, 0, W, H);
      var draw = PICTURES[m.picture] || PICTURES.plot;
      draw(g, W, H, m, f, at);
      var t = m.t[Math.floor(f)] + (m.t[Math.min(n - 1, Math.floor(f) + 1)] - m.t[Math.floor(f)]) * (f - Math.floor(f));
      read.textContent = 't = ' + t.toFixed(2) + '   ' + m.names.map(function (nm, k) { return plain(nm) + ' = ' + at(k, f).toFixed(3); }).join('   ');
    }
    render();
  }

  function range(list) {
    var lo = Infinity, hi = -Infinity;
    list.forEach(function (s) { s.forEach(function (v) { if (v < lo) lo = v; if (v > hi) hi = v; }); });
    if (!isFinite(lo)) { lo = -1; hi = 1; }
    if (hi - lo < 1e-9) { lo -= 1; hi += 1; }
    return [lo, hi];
  }

  var COLORS = ['#c74440', '#2d70b3', '#388c46', '#6042a6', '#fa7e19'];

  function spring(g, x0, x1, y, coils) {
    var len = x1 - x0;
    g.beginPath();
    g.moveTo(x0, y);
    var lead = Math.min(10, len * 0.1);
    g.lineTo(x0 + lead, y);
    var k = coils * 2;
    for (var i = 1; i < k; i++) {
      g.lineTo(x0 + lead + (len - 2 * lead) * i / k, y + (i % 2 ? -8 : 8));
    }
    g.lineTo(x1 - lead, y);
    g.lineTo(x1, y);
    g.stroke();
  }

  var PICTURES = {
    // The solution curves against time, drawn up to now.
    plot: function (g, W, H, m, f, at) {
      var pad = 36;
      var r = range(m.series);
      var t0 = m.t[0], t1 = m.t[m.t.length - 1] || 1;
      var X = function (t) { return pad + (W - 2 * pad + 20) * (t - t0) / (t1 - t0); };
      var Y = function (v) { return H - pad - (H - 2 * pad) * (v - r[0]) / (r[1] - r[0]); };
      g.strokeStyle = '#bbb';
      g.lineWidth = 1;
      g.beginPath();
      g.moveTo(pad, pad / 2); g.lineTo(pad, H - pad); g.lineTo(W - pad / 2, H - pad);
      if (r[0] < 0 && r[1] > 0) { g.moveTo(pad, Y(0)); g.lineTo(W - pad / 2, Y(0)); }
      g.stroke();
      g.fillStyle = '#666';
      g.font = '11px Segoe UI, Arial, sans-serif';
      g.fillText(r[1].toPrecision(3), 2, Y(r[1]) + 4);
      g.fillText(r[0].toPrecision(3), 2, Y(r[0]) + 4);
      g.fillText('t = ' + t1.toPrecision(3), X(t1) - 40, H - pad + 14);
      m.series.forEach(function (s, k) {
        g.strokeStyle = COLORS[k % COLORS.length];
        g.globalAlpha = 0.25;
        g.lineWidth = 2;
        g.beginPath();
        s.forEach(function (v, i) { if (i) g.lineTo(X(m.t[i]), Y(v)); else g.moveTo(X(m.t[i]), Y(v)); });
        g.stroke();
        g.globalAlpha = 1;
        g.beginPath();
        for (var i = 0; i <= Math.floor(f); i++) { if (i) g.lineTo(X(m.t[i]), Y(s[i])); else g.moveTo(X(m.t[i]), Y(s[i])); }
        g.stroke();
        var tf = m.t[Math.floor(f)];
        g.fillStyle = g.strokeStyle;
        g.beginPath();
        g.arc(X(tf), Y(at(k, f)), 4, 0, 7);
        g.fill();
        g.fillText(plain(m.names[k] || ''), W - pad - 30, pad / 2 + 4 + 14 * k);
      });
    },
    // Masses on springs, from a wall on the left (and on the right when
    // params[1] is 1); the series are each mass's displacement.
    springs: function (g, W, H, m, f, at) {
      var count = m.params[0] || m.series.length;
      var right = !!m.params[1];
      var x0 = 30, x1 = W - 30;
      var gap = (x1 - x0) / (count + (right ? 1 : 0.6));
      var r = range(m.series);
      var amp = Math.max(Math.abs(r[0]), Math.abs(r[1])) || 1;
      var scale = gap * 0.38 / amp;
      var y = H / 2 + 10, size = 34;
      g.fillStyle = '#e8e8e8';
      g.fillRect(x0 - 14, y - 50, 14, 90);
      if (right) g.fillRect(x1, y - 50, 14, 90);
      g.strokeStyle = '#999';
      g.beginPath(); g.moveTo(x0, y + size / 2 + 2); g.lineTo(x1, y + size / 2 + 2); g.stroke();
      var pos = [];
      for (var i = 0; i < count; i++) pos.push(x0 + gap * (i + 1) + scale * at(i, f));
      g.strokeStyle = '#555';
      g.lineWidth = 1.5;
      var from = x0;
      pos.forEach(function (p) { spring(g, from, p - size / 2, y, 7); from = p + size / 2; });
      if (right) spring(g, from, x1, y, 7);
      pos.forEach(function (p, i) {
        g.fillStyle = COLORS[i % COLORS.length];
        g.fillRect(p - size / 2, y - size / 2, size, size);
        g.fillStyle = '#fff';
        g.font = 'bold 12px Segoe UI, Arial, sans-serif';
        g.fillText('m' + (count > 1 ? i + 1 : ''), p - 8, y + 4);
        // Where it rests.
        g.strokeStyle = '#ccc';
        g.setLineDash([3, 3]);
        g.beginPath(); g.moveTo(x0 + gap * (i + 1), y - 40); g.lineTo(x0 + gap * (i + 1), y - 24); g.stroke();
        g.setLineDash([]);
      });
    },
    pendulum: function (g, W, H, m, f, at) {
      var px = W / 2, py = 20, L = H - 60;
      var th = at(0, f);
      g.fillStyle = '#999';
      g.fillRect(px - 40, py - 6, 80, 6);
      g.strokeStyle = '#ddd';
      g.setLineDash([3, 3]);
      g.beginPath(); g.moveTo(px, py); g.lineTo(px, py + L); g.stroke();
      g.setLineDash([]);
      var bx = px + L * Math.sin(th), by = py + L * Math.cos(th);
      g.strokeStyle = '#444';
      g.lineWidth = 2;
      g.beginPath(); g.moveTo(px, py); g.lineTo(bx, by); g.stroke();
      g.fillStyle = COLORS[0];
      g.beginPath(); g.arc(bx, by, 12, 0, 7); g.fill();
    },
    double: function (g, W, H, m, f, at) {
      var px = W / 2, py = H / 2 - 10;
      var s = (H / 2 - 16) / ((m.params[0] || 1) + (m.params[1] || 1));
      var l1 = (m.params[0] || 1) * s, l2 = (m.params[1] || 1) * s;
      var pt = function (fr) {
        var a = at(0, fr), b = at(1, fr);
        var x1 = px + l1 * Math.sin(a), y1 = py + l1 * Math.cos(a);
        return [x1, y1, x1 + l2 * Math.sin(b), y1 + l2 * Math.cos(b)];
      };
      g.strokeStyle = 'rgba(96,66,166,0.35)';
      g.lineWidth = 1;
      g.beginPath();
      for (var i = Math.max(0, Math.floor(f) - 120); i <= Math.floor(f); i++) {
        var q = pt(i);
        if (i === Math.max(0, Math.floor(f) - 120)) g.moveTo(q[2], q[3]); else g.lineTo(q[2], q[3]);
      }
      g.stroke();
      var p = pt(f);
      g.strokeStyle = '#444';
      g.lineWidth = 2;
      g.beginPath(); g.moveTo(px, py); g.lineTo(p[0], p[1]); g.lineTo(p[2], p[3]); g.stroke();
      g.fillStyle = '#999'; g.fillRect(px - 4, py - 4, 8, 8);
      g.fillStyle = COLORS[0]; g.beginPath(); g.arc(p[0], p[1], 9, 0, 7); g.fill();
      g.fillStyle = COLORS[3]; g.beginPath(); g.arc(p[2], p[3], 9, 0, 7); g.fill();
    },
    // Tanks side by side, filled to the amount in each (params[1] is a
    // full tank).
    tanks: function (g, W, H, m, f, at) {
      var count = m.series.length;
      var cap = m.params[1] || range(m.series)[1] || 1;
      var w = Math.min(140, (W - 40) / count - 30), h = H - 70;
      for (var i = 0; i < count; i++) {
        var x = 20 + i * ((W - 40) / count) + ((W - 40) / count - w) / 2, y = 30;
        var v = at(i, f);
        var fill = Math.max(0, Math.min(1, v / cap));
        g.fillStyle = 'rgba(45,112,179,0.55)';
        g.fillRect(x, y + h * (1 - fill), w, h * fill);
        g.strokeStyle = '#555';
        g.lineWidth = 2;
        g.strokeRect(x, y, w, h);
        g.fillStyle = '#333';
        g.font = '12px Segoe UI, Arial, sans-serif';
        g.fillText(plain(m.names[i] || '') + ' = ' + v.toFixed(2), x, y + h + 18);
        if (i + 1 < count) {
          g.strokeStyle = '#888';
          g.beginPath(); g.moveTo(x + w + 14, y + h - 12); g.lineTo(x + w + 14 + ((W - 40) / count - w) - 14, y + h - 12); g.stroke();
        }
      }
    },
    // A path in the plane: a projectile over the ground, or an orbit
    // round a body at the origin (params[0] is 1).
    path: function (g, W, H, m, f, at) {
      var xs = m.series[0], ys = m.series[1];
      var orbit = m.params[0] === 1;
      var rx = range([xs].concat(orbit ? [[0]] : [])), ry = range([ys].concat([[0]]));
      var pad = 24;
      var sx = (W - 2 * pad) / (rx[1] - rx[0]), sy = (H - 2 * pad) / (ry[1] - ry[0]);
      var s = orbit ? Math.min(sx, sy) : Math.min(sx, sy * 3);
      sy = orbit ? s : Math.min(sy, s);
      sx = s;
      var cx = W / 2 - sx * (rx[0] + rx[1]) / 2, cy = H / 2 + sy * (ry[0] + ry[1]) / 2;
      var X = function (v) { return cx + sx * v; }, Y = function (v) { return cy - sy * v; };
      if (orbit) {
        g.fillStyle = '#fa7e19';
        g.beginPath(); g.arc(X(0), Y(0), 10, 0, 7); g.fill();
      } else {
        g.strokeStyle = '#8a6d3b';
        g.lineWidth = 2;
        g.beginPath(); g.moveTo(0, Y(0)); g.lineTo(W, Y(0)); g.stroke();
      }
      g.strokeStyle = 'rgba(45,112,179,0.25)';
      g.lineWidth = 1.5;
      g.beginPath();
      xs.forEach(function (x, i) { if (i) g.lineTo(X(x), Y(ys[i])); else g.moveTo(X(x), Y(ys[i])); });
      g.stroke();
      g.strokeStyle = COLORS[1];
      g.beginPath();
      for (var i = 0; i <= Math.floor(f); i++) { if (i) g.lineTo(X(xs[i]), Y(ys[i])); else g.moveTo(X(xs[i]), Y(ys[i])); }
      g.stroke();
      g.fillStyle = COLORS[0];
      g.beginPath(); g.arc(X(at(0, f)), Y(at(1, f)), 6, 0, 7); g.fill();
    }
  };

  // ---- Graphs and simulations ----------------------------------------------

  function openGraph(p) {
    var gb = document.querySelector('#views button[data-view="graph"]');
    if (gb) gb.click();
    send({ type: 'practiceGraph', rows: p.graph.rows, threeD: !!p.graph.threeD, range: p.graph.range || null, title: p.title });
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
    parts(p).forEach(function (part, i) {
      if (part.ask) lines.push({ type: 'text', text: (parts(p).length > 1 ? (i + 1) + '. ' : '') + part.ask });
    });
    lines.push({ type: 'math', latex: '' });
    var d = new Date();
    var title = 'Practice ' + (d.getMonth() + 1) + '-' + d.getDate() + ' ' + p.title;
    send({ type: 'dailyNewDoc', doc: { format: 'graphcalc-document', version: 1, title: title, lines: lines }, folder: 'Practice' });
    setStatus('Making "' + title + '"…');
  }

  // ---- Custom sets ---------------------------------------------------------

  var custom = { kinds: [], levels: [], topics: [], count: 10, name: '' };

  function checkboxes(parent, items, chosen, label, onChange) {
    var wrap = div('practice-checks', parent);
    items.forEach(function (it) {
      var l = document.createElement('label');
      var box = document.createElement('input');
      box.type = 'checkbox';
      box.checked = chosen.indexOf(it) >= 0;
      box.addEventListener('change', function () {
        var k = chosen.indexOf(it);
        if (box.checked && k < 0) chosen.push(it);
        if (!box.checked && k >= 0) chosen.splice(k, 1);
        onChange();
      });
      l.appendChild(box);
      l.appendChild(document.createTextNode(' ' + label(it)));
      wrap.appendChild(l);
    });
    return wrap;
  }

  function fits(t) {
    return (!custom.kinds.length || custom.kinds.indexOf(t.kind) >= 0) &&
      (!custom.levels.length || custom.levels.indexOf(t.level) >= 0);
  }

  function drawCustom() {
    customEl.textContent = '';
    var h = document.createElement('h2');
    h.textContent = 'Make your own set';
    customEl.appendChild(h);
    div('practice-summary', customEl).textContent = 'Pick any mix; leave a group empty to take all of it. Problem types don\u2019t repeat until every one that fits has come up.' +
      (timedBox.checked ? ' Timed: ' + minutes() + ' minutes.' : '');
    var g1 = div('practice-group', customEl);
    span('practice-group-name', g1, 'Kinds');
    checkboxes(g1, KINDS, custom.kinds, kindName, drawCustom);
    var g2 = div('practice-group', customEl);
    span('practice-group-name', g2, 'Levels');
    checkboxes(g2, LEVELS, custom.levels, level, drawCustom);
    // Topics of the chosen kinds and levels, by kind.
    var g3 = div('practice-group', customEl);
    span('practice-group-name', g3, 'Topics');
    var byKind = {};
    var count = 0;
    catalog.forEach(function (t) {
      if (!fits(t)) return;
      count++;
      var k = byKind[t.kind] = byKind[t.kind] || [];
      if (k.indexOf(t.topic) < 0) k.push(t.topic);
    });
    var tops = div('practice-topics', g3);
    KINDS.forEach(function (k) {
      if (!byKind[k]) return;
      var kb = div('practice-topic-kind', tops);
      span('daily-badge ' + k, kb, kindName(k));
      checkboxes(kb, byKind[k], custom.topics, function (x) { return x; }, drawCustom);
    });
    var matching = catalog.filter(function (t) { return fits(t) && (!custom.topics.length || custom.topics.indexOf(t.topic) >= 0); }).length;
    var foot = div('practice-actions', customEl);
    span('', foot, 'Problems:');
    var cnt = document.createElement('input');
    cnt.type = 'number';
    cnt.min = 1;
    cnt.max = 50;
    cnt.value = custom.count;
    cnt.className = 'practice-count';
    cnt.addEventListener('change', function () { custom.count = Math.max(1, Math.min(50, +cnt.value || 10)); });
    foot.appendChild(cnt);
    span('practice-pool', foot, matching + ' problem type' + (matching === 1 ? '' : 's') + ' fit' + (matching === 1 ? 's' : ''));
    var start = button('Start', 'primary', 'Make this set', function () {
      custom.count = Math.max(1, Math.min(50, +cnt.value || 10));
      customSet(custom, custom.name || 'Custom set');
    });
    start.disabled = !matching;
    foot.appendChild(start);
    span('grow', foot);
    var nameIn = document.createElement('input');
    nameIn.type = 'text';
    nameIn.placeholder = 'Name, to save it';
    nameIn.value = custom.name;
    nameIn.className = 'practice-name';
    nameIn.addEventListener('input', function () { custom.name = nameIn.value; });
    foot.appendChild(nameIn);
    foot.appendChild(button('Save set', '', 'Keep this mix to use again', function () {
      custom.count = Math.max(1, Math.min(50, +cnt.value || 10));
      var name = (custom.name || '').trim() || 'My set ' + ((record.sets || []).length + 1);
      record.sets = (record.sets || []).filter(function (s) { return s.name !== name; });
      record.sets.push({ name: name, kinds: custom.kinds.slice(), levels: custom.levels.slice(), topics: custom.topics.slice(), count: custom.count });
      custom.name = name;
      save();
      drawCustom();
    }));
    if ((record.sets || []).length) {
      var sh = document.createElement('h3');
      sh.textContent = 'Saved sets';
      customEl.appendChild(sh);
      record.sets.forEach(function (s, i) {
        var row = div('practice-miss', customEl);
        span('practice-miss-what', row, s.name);
        span('practice-miss-given', row, describe(s));
        span('grow', row);
        row.appendChild(button('Start', 'primary', 'Make this set', function () { customSet(s, s.name); }));
        row.appendChild(button('Edit', '', 'Change this set', function () {
          custom = { kinds: s.kinds.slice(), levels: s.levels.slice(), topics: s.topics.slice(), count: s.count, name: s.name };
          drawCustom();
        }));
        row.appendChild(button('×', 'daily-link', 'Forget this set', function () { record.sets.splice(i, 1); save(); drawCustom(); }));
      });
    }
  }

  function describe(s) {
    var bits = [];
    bits.push(s.kinds.length ? s.kinds.map(kindName).join(', ') : 'any kind');
    bits.push(s.levels.length ? s.levels.map(level).join(', ') : 'any level');
    if (s.topics.length) bits.push(s.topics.length + ' topic' + (s.topics.length === 1 ? '' : 's'));
    bits.push(s.count + ' problems');
    return bits.join(' · ');
  }

  // ---- The record ----------------------------------------------------------

  function finished(list) { return list.filter(function (a) { return a.status !== 'open'; }); }

  function dayKey(t) {
    var d = new Date(t);
    return d.getFullYear() + '-' + (d.getMonth() + 1) + '-' + d.getDate();
  }

  // Days in a row, up to today (or yesterday, before today's first
  // problem), with at least one problem finished.
  function dayStreak(all) {
    var days = {};
    all.forEach(function (a) { days[dayKey(a.at)] = true; });
    var t = startOfDay(now());
    if (!days[dayKey(t)]) t -= DAY;
    var n = 0;
    while (days[dayKey(t)]) { n++; t -= DAY; }
    return n;
  }

  function median(list) {
    if (!list.length) return null;
    var s = list.slice().sort(function (a, b) { return a - b; });
    return s[Math.floor(s.length / 2)];
  }

  function stat(parent, big, small) {
    var s = div('practice-stat', parent);
    span('big', s, big);
    span('small', s, small);
  }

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

    // Streaks and the day's work.
    var stats = div('practice-stats', recordEl);
    var today = all.filter(function (a) { return a.at >= startOfDay(now()); });
    var streak = dayStreak(all);
    stat(stats, String(streak), streak === 1 ? 'day in a row' : 'days in a row');
    stat(stats, today.length + '', 'today (' + today.filter(function (a) { return a.status === 'right'; }).length + ' right first time)');
    var run = 0;
    for (var i = all.length - 1; i >= 0 && all[i].status === 'right'; i--) run++;
    stat(stats, String(run), 'right first time in a row');
    var times = all.filter(function (a) { return a.status === 'right' && a.secs; }).map(function (a) { return a.secs; });
    if (times.length) stat(stats, clock(median(times)), 'typical time to get one right');
    var dueN = due().length;
    stat(stats, String(dueN), dueN === 1 ? 'type due for review' : 'types due for review');
    var runs = (record.settings && record.settings.runs) || [];
    if (runs.length) {
      var best = runs.slice().sort(function (a, b) { return b.right / b.n - a.right / a.n || a.secs - b.secs; })[0];
      stat(stats, best.right + '/' + best.n, 'best timed set (' + clock(best.secs) + ')');
    }

    // By kind.
    var kinds = div('practice-kinds', recordEl);
    KINDS.forEach(function (k) {
      var list = all.filter(function (a) { return a.kind === k; });
      if (!list.length) return;
      var r = list.filter(function (a) { return a.status === 'right'; }).length;
      var row = div('practice-kind-row', kinds);
      span('daily-badge ' + k, row, kindName(k));
      var bar = span('practice-kind-bar', row);
      span('fill', bar).style.width = Math.round(100 * r / list.length) + '%';
      span('', row, Math.round(100 * r / list.length) + '% of ' + list.length);
    });

    // By topic, the weakest first.
    var topics = {};
    all.forEach(function (a) {
      var k = a.kind + '|' + a.topic;
      var t = topics[k] || (topics[k] = { kind: a.kind, topic: a.topic, n: 0, right: 0, missed: 0, open: 0, levels: {}, list: [], templates: {} });
      t.n++;
      t.list.push(a);
      t.templates[a.template] = true;
      if (a.status === 'right') t.right++; else t.missed++;
      if (a.status === 'missed' && !a.cleared) t.open++;
      t.levels[a.level] = true;
    });
    var rows = Object.keys(topics).map(function (k) { return topics[k]; });
    rows.sort(function (a, b) { return (b.missed / b.n) - (a.missed / a.n) || b.n - a.n; });
    var table = document.createElement('table');
    table.className = 'practice-table';
    var thead = document.createElement('tr');
    ['Topic', 'Kind', 'Levels', 'Tried', 'Right first time', 'Streak', 'Time', 'Next review', ''].forEach(function (t) {
      var th = document.createElement('th');
      th.textContent = t;
      thead.appendChild(th);
    });
    table.appendChild(thead);
    rows.forEach(function (t) {
      var tr = document.createElement('tr');
      var pct = Math.round(100 * t.right / t.n);
      var st = 0;
      for (var i = t.list.length - 1; i >= 0 && t.list[i].status === 'right'; i--) st++;
      var tm = median(t.list.filter(function (a) { return a.status === 'right' && a.secs; }).map(function (a) { return a.secs; }));
      var next = Object.keys(t.templates).map(function (id) { return record.review[id] && record.review[id].due; })
        .filter(function (d) { return d; }).sort()[0];
      [t.topic, kindName(t.kind), LEVELS.filter(function (l) { return t.levels[l]; }).map(level).join(', '),
        String(t.n), pct + '%', st ? st + (st >= 3 ? ' 🔥' : '') : '–', tm ? clock(tm) : '–', next ? whenDue(next) : '–'].forEach(function (v, i) {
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
      recordEl.appendChild(button('Try them all again', 'primary', 'Try every missed problem again, in a set', function () { retryAll(misses.slice(0, 10)); }));
    }
    misses.slice(0, 60).forEach(function (a) {
      var m = div('practice-miss', recordEl);
      span('daily-badge ' + a.kind + ' ' + String(a.level).toLowerCase(), m, kindName(a.kind) + ' · ' + level(a.level));
      span('practice-miss-what', m, a.title + ' · ' + new Date(a.at).toLocaleDateString() + (a.timedOut ? ' · ran out of time' : ''));
      if (a.wrong) {
        var g = span('practice-miss-given', m);
        g.appendChild(document.createTextNode('you: '));
        staticMath(span('', g), a.wrong);
      }
      span('grow', m);
      m.appendChild(button('Try again', '', 'The same problem again', function () { retry(a); }));
      m.appendChild(button('Similar one', '', 'A new problem of the same type', function () {
        ask({ type: 'practiceNew', kind: a.kind, level: a.level, weights: onlyTemplate(a.template) }, 'new');
      }));
    });
  }

  function whenDue(t) {
    var days = Math.round((startOfDay(t) - startOfDay(now())) / DAY);
    if (days <= 0) return 'due now';
    if (days === 1) return 'tomorrow';
    return 'in ' + days + ' days';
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
          show(got, true, null, 'Retry');
          cards.forEach(function (c) { c.retryOf = c.problem._retryOf; });
          startTimer('Retry');
          setStatus('');
        }
      } });
    });
  }

  // ---- Buttons and keys ----------------------------------------------------

  newBtn.addEventListener('click', newProblem);
  setBtn.addEventListener('click', newSet);
  customBtn.addEventListener('click', function () { showCustom = !showCustom; showRecord = false; draw(); });
  reviewBtn.addEventListener('click', startReview);
  focusBox.addEventListener('change', save);
  kindSel.addEventListener('change', save);
  levelSel.addEventListener('change', save);
  timedBox.addEventListener('change', function () { minutesIn.disabled = !timedBox.checked; save(); if (showCustom) drawCustom(); });
  minutesIn.addEventListener('change', save);
  recordBtn.addEventListener('click', function () {
    showRecord = !showRecord;
    showCustom = false;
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
    drawReviewButton();
    draw();
  }

  // ---- Called by Rust through evaluate_script ------------------------------

  window.practice = {
    open: open,
    init: function (info) {
      record = info.record || record;
      record.attempts = record.attempts || [];
      record.review = record.review || {};
      record.sets = record.sets || [];
      record.settings = record.settings || {};
      catalog = info.catalog || [];
      focusBox.checked = !!record.focus;
      if (record.kind != null) kindSel.value = record.kind;
      if (record.level != null) levelSel.value = record.level;
      timedBox.checked = !!record.settings.timed;
      minutesIn.value = record.settings.minutes || 15;
      minutesIn.disabled = !timedBox.checked;
      // Attempts left open (shown, never answered) don't count.
      record.attempts = record.attempts.filter(function (a) { return a.status !== 'open'; });
      drawReviewButton();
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
      var what = waiting[msg.token];
      delete waiting[msg.token];
      setStatus('');
      var name = (what && what.set) || 'Set';
      show(msg.problems || [], true, null, name);
      startTimer(name);
    },
    marked: function (msg) {
      var what = waiting[msg.token];
      delete waiting[msg.token];
      if (what && what.card) marked(what.card, what.part || 0, what.latex, msg.result || {});
    },
    steps: function (msg) {
      var what = waiting[msg.token];
      delete waiting[msg.token];
      if (what && what.steps) stepsBack(what.steps, msg.result || {});
    },
    status: function (s) { setStatus(s.error || s.text || '', !!s.error); },
    // For tests.
    record: function () { return record; },
    cards: function () { return cards; },
    timeUp: function () { if (timer) { timer.end = now(); drawTimer(); } }
  };

  // Entries for the command palette, where this build has one.
  if (window.palette && window.palette.register) {
    window.palette.register({ id: 'practice.open', title: 'Practice: open', keywords: 'practice problems drill quiz', view: 'any', run: open });
    window.palette.register({ id: 'practice.new', title: 'Practice: new problem', keywords: 'practice problem next', view: 'any', run: function () { open(); newProblem(); } });
    window.palette.register({ id: 'practice.set', title: 'Practice: set of 10', keywords: 'practice set daily ten', view: 'any', run: function () { open(); newSet(); } });
    window.palette.register({ id: 'practice.custom', title: 'Practice: make your own set', keywords: 'practice custom set mix choose topics', view: 'any', run: function () { open(); showCustom = true; showRecord = false; draw(); } });
    window.palette.register({ id: 'practice.review', title: 'Practice: review what\u2019s due', keywords: 'practice review spaced repetition due', view: 'any', run: function () { open(); startReview(); } });
    window.palette.register({ id: 'practice.record', title: 'Practice: my record, streaks and missed problems', keywords: 'practice record missed stats streak', view: 'any', run: function () { open(); showRecord = true; showCustom = false; draw(); } });
    [['dynamics', 'physics systems (set up the ODEs)'], ['pde', 'PDEs'], ['multiple', 'double and triple integrals'], ['transform', 'Laplace and Fourier transforms']].forEach(function (k) {
      window.palette.register({ id: 'practice.kind.' + k[0], title: 'Practice: ' + k[1], keywords: 'practice ' + k[1], view: 'any', run: function () {
        open(); kindSel.value = k[0]; save(); newProblem();
      } });
    });
  }

  send({ type: 'practiceInit' });
})();
