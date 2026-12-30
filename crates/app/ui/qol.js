// Quality-of-life features, kept apart from the expression list's own code:
// version history, search everything, one-click fixes for row errors, a
// row menu that sends an expression elsewhere, Solve history, copy graph
// as image and pinned favorites in the + menu. The engine side is
// src/gui/qol.rs; replies come back through window.qol.
(function () {
  'use strict';
  var MQ = window.MathQuill && MathQuill.getInterface(2);

  function send(message) {
    if (window.ipc && window.ipc.postMessage) window.ipc.postMessage(JSON.stringify(message));
  }
  function load(key, fallback) {
    try { var v = JSON.parse(localStorage.getItem(key)); return v == null ? fallback : v; } catch (e) { return fallback; }
  }
  function store(key, value) {
    try { localStorage.setItem(key, JSON.stringify(value)); return true; } catch (e) { return false; }
  }
  var toastTimer = null;
  function toast(message) {
    var t = document.getElementById('toast');
    if (!t) return;
    t.textContent = message;
    t.classList.add('open');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { t.classList.remove('open'); }, 3500);
  }
  function inDoc() { return document.body.classList.contains('doc-view'); }
  function toGraph() { if (inDoc() && window.doc) window.doc.show(false); }
  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }
  function math(latex) {
    var s = el('span', 'qol-math');
    if (MQ) {
      try { MQ.StaticMath(s).latex(latex); } catch (e) { s.textContent = latex; }
    } else s.textContent = latex;
    return s;
  }
  function when(ms) {
    var d = new Date(ms), now = Date.now(), secs = (now - ms) / 1000;
    var ago = secs < 60 ? 'just now' : secs < 3600 ? Math.round(secs / 60) + ' min ago' :
      secs < 86400 ? Math.round(secs / 3600) + ' h ago' : Math.round(secs / 86400) + ' days ago';
    return d.toLocaleString(undefined, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' }) +
      ' \u00b7 ' + ago;
  }

  // ---- A box over the panel -------------------------------------------------

  var overlay = el('div', '');
  overlay.id = 'qol-overlay';
  overlay.innerHTML = '<div class="qol-box"><div class="qol-head"><b></b>' +
    '<button class="qol-close" title="Close (Esc)">&#x2715;</button></div>' +
    '<div class="qol-body"></div><div class="qol-foot"></div></div>';
  document.body.appendChild(overlay);
  var box = overlay.querySelector('.qol-box');
  var body = overlay.querySelector('.qol-body');
  var foot = overlay.querySelector('.qol-foot');
  var showing = null;
  function openBox(name, title, footText) {
    showing = name;
    overlay.querySelector('.qol-head b').textContent = title;
    body.innerHTML = '';
    foot.textContent = footText || '';
    overlay.classList.add('open');
    box.dataset.kind = name;
  }
  function closeBox() {
    overlay.classList.remove('open');
    showing = null;
  }
  overlay.addEventListener('mousedown', function (e) {
    if (e.target === overlay) closeBox();
    e.stopPropagation();
  });
  overlay.querySelector('.qol-close').addEventListener('click', closeBox);
  overlay.addEventListener('keydown', function (e) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeBox(); }
  });

  // ---- 1. Version history ---------------------------------------------------

  function openHistory() {
    var kind = inDoc() ? 'doc' : 'graph';
    var path = kind === 'doc' && window.doc ? window.doc.currentPath() : null;
    if (kind === 'doc' && !path) {
      toast('This document has no versions yet: they start once it is saved.');
      return;
    }
    if (kind === 'doc' && window.doc.flush) window.doc.flush();
    openBox('history', kind === 'doc' ? 'Version history: this document' : 'Version history: this graph',
      'A version is kept each time you pause editing and each time you save. Restoring keeps the current version too, so nothing is lost.');
    body.appendChild(el('div', 'qol-wait', 'Loading\u2026'));
    send({ type: 'qol.history', kind: kind, path: path });
  }

  function showHistory(info) {
    if (showing !== 'history') return;
    body.innerHTML = '';
    if (info.name) overlay.querySelector('.qol-head b').textContent = 'Version history: ' + info.name;
    var items = info.items || [];
    if (!items.length) {
      body.appendChild(el('div', 'qol-empty', 'No earlier versions yet. They are kept from now on as you edit.'));
      return;
    }
    items.forEach(function (it, i) {
      var row = el('div', 'qol-item');
      var top = el('div', 'qol-line');
      top.appendChild(el('span', 'qol-when', when(it.time)));
      if (i === 0) top.appendChild(el('span', 'qol-tag', 'latest'));
      if (it.saved) top.appendChild(el('span', 'qol-tag saved', 'saved'));
      var grow = el('span', 'grow');
      top.appendChild(grow);
      if (i > 0 || info.kind === 'doc') {
        var b = el('button', 'qol-btn', 'Restore');
        b.addEventListener('click', function () {
          send({ type: 'qol.restore', kind: info.kind, id: it.id,
            path: info.kind === 'doc' && window.doc ? window.doc.currentPath() : null });
        });
        top.appendChild(b);
      }
      row.appendChild(top);
      var s = it.summary || {};
      var what = el('div', 'qol-sub');
      var n = s.count || 0;
      what.appendChild(el('span', 'qol-count', (s.title ? '\u201c' + s.title + '\u201d, ' : '') +
        n + (info.kind === 'doc' ? (n === 1 ? ' line' : ' lines') : (n === 1 ? ' row' : ' rows'))));
      (s.first || []).forEach(function (f) {
        what.appendChild(f.latex != null ? math(f.latex) : el('span', 'qol-text', f.text));
      });
      row.appendChild(what);
      body.appendChild(row);
    });
  }

  // ---- 3. Search everything -------------------------------------------------

  var searchSeq = 0, searchTimer = null, searchInput = null;
  function openSearch(q) {
    openBox('search', 'Search all graphs and documents',
      'Finds words in notes and text, and equations however they were typed (x^2 finds x\u00b2).');
    searchInput = el('input', 'qol-input');
    searchInput.placeholder = 'Type words or an equation, such as sin(x) or heat';
    var list = el('div', 'qol-results');
    body.appendChild(searchInput);
    body.appendChild(list);
    searchInput.addEventListener('input', function () {
      clearTimeout(searchTimer);
      searchTimer = setTimeout(runSearch, 180);
    });
    searchInput.addEventListener('keydown', function (e) {
      if (e.key === 'Enter') {
        var first = list.querySelector('.qol-hit');
        if (first) first.click();
      }
    });
    if (q) { searchInput.value = q; runSearch(); }
    setTimeout(function () { searchInput.focus(); }, 0);
  }
  function runSearch() {
    var q = searchInput ? searchInput.value.trim() : '';
    var list = body.querySelector('.qol-results');
    if (!list) return;
    if (!q) { list.innerHTML = ''; return; }
    send({ type: 'qol.search', q: q, seq: ++searchSeq });
  }
  function found(reply) {
    if (showing !== 'search' || reply.seq !== searchSeq) return;
    var list = body.querySelector('.qol-results');
    list.innerHTML = '';
    var hits = reply.hits || [];
    if (!hits.length) {
      list.appendChild(el('div', 'qol-empty', 'Nothing found in ' + reply.files + ' graphs and documents.'));
      return;
    }
    hits.forEach(function (h) {
      var b = el('button', 'qol-hit');
      var head = el('div', 'qol-line');
      head.appendChild(el('span', 'qol-kind ' + h.kind, h.kind === 'doc' ? 'Doc' : 'Graph'));
      head.appendChild(el('b', '', h.name));
      if (h.at != null) head.appendChild(el('span', 'qol-at', (h.kind === 'doc' ? 'line ' : 'row ') + (h.at + 1)));
      b.appendChild(head);
      if (h.what === 'latex') b.appendChild(math(h.match));
      else if (h.what === 'text') b.appendChild(el('div', 'qol-text', h.match));
      b.addEventListener('click', function () { openHit(h); });
      list.appendChild(b);
    });
    if (hits.length >= 60) list.appendChild(el('div', 'qol-empty', 'Showing the first 60 matches.'));
  }
  function openHit(h) {
    closeBox();
    if (h.kind === 'doc') {
      if (window.doc) window.doc.show(true);
      send({ type: 'docOpen', path: h.path });
    } else {
      toGraph();
      send({ type: 'openGraph', path: h.path });
      if (h.at != null) setTimeout(function () { flashRow(h.at); }, 600);
    }
  }
  function flashRow(at) {
    var rowsEls = document.querySelectorAll('#rows > .row, #list > .row');
    var r = rowsEls[at];
    if (!r) return;
    r.scrollIntoView({ block: 'center' });
    r.classList.add('qol-flash');
    setTimeout(function () { r.classList.remove('qol-flash'); }, 1600);
  }

  // ---- 4. One-click fixes for row errors ------------------------------------

  var FUNCS = 'sin|cos|tan|sec|csc|cot|arcsin|arccos|arctan|sinh|cosh|tanh|ln|log|exp';
  function bracketDepth(latex) {
    var s = latex.replace(/\\left|\\right/g, '');
    var open = 0, extra = 0;
    for (var i = 0; i < s.length; i++) {
      var c = s[i];
      if (s[i - 1] === '\\') continue;
      if (c === '(' || c === '[') open++;
      else if (c === ')' || c === ']') { if (open) open--; else extra++; }
    }
    return { open: open, extra: extra };
  }
  // The fix for a row's error, or null: {label, apply(latex) -> new latex
  // or null, row: latex for a new row}.
  function fixFor(latex, error) {
    var m;
    if (!error) return null;
    if (/^Incomplete expression/.test(error) || /^Unbalanced brackets/.test(error)) {
      if ((m = /(\+|-|\\cdot|\\times|\/|=|,|\\pm)\s*$/.exec(latex))) {
        var op = m[1].replace('\\cdot', '\u00b7').replace('\\times', '\u00d7').replace('\\pm', '\u00b1');
        return { label: 'Remove the trailing ' + op, apply: function (l) { return l.replace(/(\+|-|\\cdot|\\times|\/|=|,|\\pm)\s*$/, ''); } };
      }
      if (/\^\{\}|_\{\}/.test(latex)) {
        return { label: 'Remove the empty power', apply: function (l) { return l.replace(/\^\{\}|_\{\}/g, ''); } };
      }
      var d = bracketDepth(latex);
      if (d.open > 0) {
        var closing = '';
        var s = latex.replace(/\\left|\\right/g, '');
        var stack = [];
        for (var i = 0; i < s.length; i++) {
          if (s[i - 1] === '\\') continue;
          if (s[i] === '(' || s[i] === '[') stack.push(s[i]);
          else if ((s[i] === ')' || s[i] === ']') && stack.length) stack.pop();
        }
        while (stack.length) closing += stack.pop() === '[' ? ']' : ')';
        return { label: 'Close the bracket ' + closing, apply: function (l) { return l + closing; } };
      }
      if (d.extra > 0) {
        return { label: 'Remove the extra bracket', apply: function (l) {
          // Drops each bare ) or ] that closes nothing.
          var bal = 0, out = '';
          for (var i = 0; i < l.length; i++) {
            var c = l[i];
            if (c === '(' || c === '[') bal++;
            else if (c === ')' || c === ']') {
              if (!bal && !/\\right$/.test(out)) continue;
              bal--;
            }
            out += c;
          }
          return out;
        } };
      }
      if (/\\frac\{[^{}]*\}\{\}|\\frac\{\}|\\sqrt\{\}/.test(latex)) {
        return { label: 'Fill in the empty box', focus: true };
      }
    }
    if ((m = /^Function '(\w+)' needs an argument/.exec(error))) {
      var name = m[1];
      return { label: 'Add (x) after ' + name, apply: function (l) {
        return l.replace(new RegExp('\\\\(operatorname\\{)?' + name + '\\}?(?!\\\\left|\\w)'), function (w) { return w + '\\left(x\\right)'; });
      } };
    }
    if ((m = /^'(\w+)' is not defined/.exec(error)) &&
        new RegExp('(^|[^\\\\a-zA-Z])' + m[1] + '\\\\left\\(').test(latex)) {
      return { label: 'Define ' + m[1] + '(x)', row: m[1] + '\\left(x\\right)=' };
    }
    if ((m = /^(\w+) isn't defined as a function|^Function '(\w+)' is not defined/.exec(error))) {
      var f = m[1] || m[2];
      return { label: 'Define ' + f + '(x)', row: f + '\\left(x\\right)=' };
    }
    if (/^Variables can't depend on x or y/.test(error) && (m = /^([a-zA-Z])(_\{?\w+\}?)?=/.exec(latex))) {
      var lhs = m[0].slice(0, -1);
      return { label: 'Make it a function: ' + lhs + '(x)=\u2026', apply: function (l) {
        return lhs + '\\left(x\\right)=' + l.slice(lhs.length + 1);
      } };
    }
    if (/are not defined|is not defined/.test(error) &&
        (m = new RegExp('(^|[^\\\\a-zA-Z])(' + FUNCS + ')([a-zA-Z0-9])').exec(latex))) {
      var fn = m[2], arg = m[3];
      return { label: 'Did you mean ' + fn + '(' + arg + ')?', apply: function (l) {
        return l.replace(new RegExp('(^|[^\\\\a-zA-Z])(' + FUNCS + ')([a-zA-Z0-9])'), function (all, pre, f, a) {
          return pre + '\\' + f + '\\left(' + a + '\\right)';
        });
      } };
    }
    if (/^Equations can't be chained/.test(error) && (m = /^([^=<>]*=[^=<>]*)=/.exec(latex))) {
      var keep = m[1];
      return { label: 'Keep only ' + (keep.length > 20 ? 'the first equation' : keep.replace(/\\left|\\right|\\/g, '')), apply: function () { return keep; } };
    }
    return null;
  }

  function mainField(rowEl) {
    var f = rowEl.querySelector('.body > .math > .field');
    return f && MQ ? MQ(f) : null;
  }

  function refreshFixes() {
    document.querySelectorAll('.row').forEach(function (rowEl) {
      var chip = rowEl.querySelector('.qol-fix');
      var warn = rowEl.querySelector('.tab > .warn');
      var err = rowEl.classList.contains('has-error') && warn ? warn.dataset.tip : '';
      var field = err ? mainField(rowEl) : null;
      var fix = field ? fixFor(field.latex(), err) : null;
      if (!fix) { if (chip) chip.remove(); return; }
      if (!chip) {
        chip = el('button', 'qol-fix');
        chip.addEventListener('mousedown', function (e) { e.preventDefault(); e.stopPropagation(); });
        chip.addEventListener('click', function (e) {
          e.stopPropagation();
          var f = mainField(rowEl);
          var tip = rowEl.querySelector('.tab > .warn');
          var now = f && fixFor(f.latex(), tip ? tip.dataset.tip : '');
          if (!now) return;
          if (now.apply) {
            var next = now.apply(f.latex());
            if (next != null && next !== f.latex()) { f.latex(next); f.focus(); f.moveToRightEnd(); }
          } else if (now.row) {
            var id = window.engine && window.engine.addRow(now.row);
            setTimeout(function () {
              var rowsEls = document.querySelectorAll('.row');
              rowsEls.forEach(function (r) {
                var mf = mainField(r);
                if (mf && mf.latex() === now.row) { mf.focus(); mf.moveToRightEnd(); }
              });
            }, 0);
            void id;
          } else if (now.focus) {
            f.focus();
          }
        });
        var bodyEl = rowEl.querySelector('.body');
        if (!bodyEl) return;
        bodyEl.appendChild(chip);
      }
      chip.textContent = '\u2728 ' + fix.label;
      chip.title = err;
    });
  }

  // ---- 5. Send to: the row menu ---------------------------------------------

  var rowMenu = el('div', '');
  rowMenu.id = 'qol-row-menu';
  document.body.appendChild(rowMenu);
  var menuRow = null;
  function closeRowMenu() { rowMenu.classList.remove('open'); menuRow = null; }
  document.addEventListener('mousedown', function (e) {
    if (!rowMenu.contains(e.target)) closeRowMenu();
  });
  function practiceKind(latex) {
    if (/\\mathcal\{L\}|\\mathcal\{F\}|laplace|fourier/.test(latex)) return 'transform';
    if (/\\partial/.test(latex) && /=/.test(latex)) return 'pde';
    if ((latex.match(/\\int/g) || []).length > 1 || /\\iint|\\iiint/.test(latex)) return 'multiple';
    if (/\\int/.test(latex)) return 'integral';
    if (/y'|y''|\\frac\{dy\}\{d[xt]\}|\\frac\{d\^\{2\}y\}/.test(latex) && /=/.test(latex)) return 'differential';
    if (/\\frac\{d\}\{d[xt]\}|'|\\frac\{d\^/.test(latex)) return 'derivative';
    return '';
  }
  function practiseLike(latex) {
    if (!window.practice) return;
    window.practice.open();
    var sel = document.getElementById('practice-kind');
    var kind = practiceKind(latex);
    if (!sel) return;
    sel.value = kind;
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    var e = window.palette && window.palette.entries && window.palette.entries().filter(function (x) { return x.id === 'practice.new'; })[0];
    if (e) e.run({});
    toast(kind ? 'Practice: a new ' + sel.options[sel.selectedIndex].text.toLowerCase().replace(/s$/, '') + ' problem.' :
      'Practice: a new problem (this expression matched no one kind).');
  }
  function sendToDoc(latex) {
    if (!window.doc || !window.doc.appendLines) return;
    window.doc.appendLines([{ type: 'math', latex: latex }]);
    window.doc.show(true);
    toast('Added to the end of the open document.');
  }
  function openRowMenu(rowEl, x, y) {
    var f = mainField(rowEl);
    if (!f) return;
    var latex = f.latex();
    menuRow = rowEl;
    rowMenu.innerHTML = '';
    var item = function (label, run, key) {
      var b = el('button', '', label);
      if (key) b.appendChild(el('span', 'key', key));
      b.addEventListener('mousedown', function (e) { e.preventDefault(); e.stopPropagation(); });
      b.addEventListener('click', function () { closeRowMenu(); run(); });
      rowMenu.appendChild(b);
    };
    rowMenu.appendChild(el('div', 'qol-menu-head', 'Send to'));
    if (latex) {
      item('Document (add as a line)', function () { sendToDoc(latex); });
      var solveBtn = rowEl.querySelector('.solve-btn');
      if (solveBtn) item('Solve (show the working)', function () { solveBtn.click(); });
      item('Practice (problems like this)', function () { practiseLike(latex); });
      rowMenu.appendChild(el('div', 'qol-menu-sep'));
      var pinned = favorites().some(function (p) { return p.latex === latex; });
      item(pinned ? 'Unpin from the + menu' : 'Pin to the + menu', function () { togglePin(latex); });
    }
    item('Copy graph as image', copyImage, 'Ctrl+Alt+C');
    item('Version history', openHistory, 'Ctrl+Alt+V');
    rowMenu.classList.add('open');
    var w = rowMenu.offsetWidth, h = rowMenu.offsetHeight;
    rowMenu.style.left = Math.max(4, Math.min(x, window.innerWidth - w - 4)) + 'px';
    rowMenu.style.top = Math.max(4, Math.min(y, window.innerHeight - h - 4)) + 'px';
  }
  document.addEventListener('contextmenu', function (e) {
    var rowEl = e.target.closest && e.target.closest('.row');
    if (!rowEl || inDoc() || e.target.closest('textarea, input, .script-code')) return;
    if (!rowEl.querySelector('.body > .math > .field')) return;
    e.preventDefault();
    openRowMenu(rowEl, e.clientX, e.clientY);
  });

  // ---- 6. Solve history -----------------------------------------------------

  var asked = {};   // what each solve in flight was asked: graph by row id, doc by token
  function wrapIpc() {
    if (!window.ipc || !window.ipc.postMessage || window.ipc.postMessage.qolWrapped) return;
    var post = window.ipc.postMessage.bind(window.ipc);
    var wrapped = function (text) {
      try {
        if (text.indexOf('olve"') >= 0) {
          var m = JSON.parse(text);
          if (m.type === 'solve') asked['g' + m.id] = { latex: m.latex, op: m.op || null, from: 'graph' };
          else if (m.type === 'docSolve') asked['d' + m.token] = { latex: m.latex, op: m.op || null, from: 'doc' };
        }
      } catch (e) { /* not ours to judge */ }
      return post(text);
    };
    wrapped.qolWrapped = true;
    try { window.ipc.postMessage = wrapped; } catch (e) { /* read-only: no Solve history */ }
  }
  wrapIpc();
  function solveHistory() { return load('qol.solveHistory', []); }
  function keepSolve(q, reply) {
    if (!q || !reply || reply.error || !q.latex) return;
    if (!(reply.steps && reply.steps.length) && !reply.result && !(reply.summary && reply.summary.length)) return;
    var list = solveHistory().filter(function (h) { return !(h.latex === q.latex && h.op === q.op); });
    list.unshift({ latex: q.latex, op: q.op, from: q.from, time: Date.now(), reply: reply });
    list = list.slice(0, 40);
    // localStorage holds a few MB: drop the oldest until it fits.
    while (list.length > 1 && JSON.stringify(list).length > 1500000) list.pop();
    store('qol.solveHistory', list);
  }
  function wrapSolved() {
    if (window.engine && window.engine.solved && !window.engine.solved.qolWrapped) {
      var g = window.engine.solved;
      window.engine.solved = function (r) {
        keepSolve(asked['g' + r.id], r);
        delete asked['g' + r.id];
        return g.apply(this, arguments);
      };
      window.engine.solved.qolWrapped = true;
    }
    if (window.doc && window.doc.solved && !window.doc.solved.qolWrapped) {
      var d = window.doc.solved;
      window.doc.solved = function (msg) {
        keepSolve(asked['d' + msg.token], msg.reply);
        delete asked['d' + msg.token];
        return d.apply(this, arguments);
      };
      window.doc.solved.qolWrapped = true;
    }
  }
  wrapSolved();

  function openSolveHistory() {
    openBox('solves', 'Solve history', 'Your last 40 Solve answers. Open one to see its working again without solving again.');
    var list = solveHistory();
    if (!list.length) {
      body.appendChild(el('div', 'qol-empty', 'Nothing solved yet. Each Solve answer is kept here from now on.'));
      return;
    }
    list.forEach(function (h, i) {
      var row = el('div', 'qol-item');
      var top = el('div', 'qol-line');
      top.appendChild(el('span', 'qol-when', when(h.time)));
      if (h.from === 'doc') top.appendChild(el('span', 'qol-tag', 'document'));
      top.appendChild(el('span', 'grow'));
      var open = el('button', 'qol-btn', 'Open');
      open.addEventListener('click', function () {
        closeBox();
        toGraph();
        var id = window.engine && window.engine.addRow(h.latex);
        if (id != null) window.engine.showSolved(id, h.reply);
      });
      var del = el('button', 'qol-x', '\u2715');
      del.title = 'Remove from the history';
      del.addEventListener('click', function () {
        var l = solveHistory();
        l.splice(i, 1);
        store('qol.solveHistory', l);
        openSolveHistory();
      });
      top.appendChild(open);
      top.appendChild(del);
      row.appendChild(top);
      var what = el('div', 'qol-sub');
      what.appendChild(math(h.latex));
      row.appendChild(what);
      body.appendChild(row);
    });
    var clear = el('button', 'qol-btn quiet', 'Clear the history');
    clear.addEventListener('click', function () { store('qol.solveHistory', []); openSolveHistory(); });
    body.appendChild(clear);
  }

  // ---- 7. Copy graph as image -----------------------------------------------

  function copyImage() {
    if (inDoc()) { toast('Copy graph as image works on the graph: switch to it first.'); return; }
    send({ type: 'qol.copyImage' });
  }

  // ---- 8. Pinned favorites in the + menu --------------------------------------

  function favorites() { return load('qol.favorites', []); }
  function togglePin(latex) {
    var list = favorites();
    var at = -1;
    list.forEach(function (p, i) { if (p.latex === latex) at = i; });
    if (at >= 0) { list.splice(at, 1); toast('Unpinned from the + menu.'); }
    else { list.unshift({ latex: latex }); toast('Pinned to the top of the + menu.'); }
    store('qol.favorites', list.slice(0, 20));
  }
  function activeLatex() {
    var active = document.querySelector('.row.active');
    var f = active && mainField(active);
    return f ? f.latex() : '';
  }
  var addMenu = document.getElementById('add-menu');
  function drawPinned() {
    if (!addMenu) return;
    addMenu.querySelectorAll('.qol-pinned, .qol-pin-head').forEach(function (b) { b.remove(); });
    var list = favorites();
    if (!list.length) return;
    var head = el('div', 'qol-pin-head', 'Pinned');
    addMenu.insertBefore(head, addMenu.firstChild);
    var after = head;
    list.forEach(function (p) {
      var b = el('div', 'qol-pinned');
      b.title = 'Add this as a new row (right-click to unpin)';
      b.appendChild(el('span', 'glyph', '\u2605'));
      b.appendChild(math(p.latex));
      var x = el('span', 'qol-unpin', '\u2715');
      x.title = 'Unpin';
      b.appendChild(x);
      b.addEventListener('mousedown', function (e) { e.preventDefault(); e.stopPropagation(); });
      b.addEventListener('click', function (e) {
        e.stopPropagation();
        if (e.target === x) { togglePin(p.latex); drawPinned(); return; }
        addMenu.classList.remove('open');
        toGraph();
        if (window.engine) window.engine.addRow(p.latex);
      });
      b.addEventListener('contextmenu', function (e) {
        e.preventDefault();
        togglePin(p.latex);
        drawPinned();
      });
      addMenu.insertBefore(b, after.nextSibling);
      after = b;
    });
  }
  var addBtn = document.getElementById('add');
  if (addBtn) addBtn.addEventListener('mousedown', drawPinned, true);

  // ---- Menus, keys and the command palette ------------------------------------

  var paletteBtn = document.querySelector('[data-file="palette"]');
  if (paletteBtn && paletteBtn.parentNode) {
    [['Search all graphs and documents\u2026', 'Ctrl+Shift+F', function () { openSearch(''); }],
      ['Version history\u2026', 'Ctrl+Alt+V', openHistory],
      ['Solve history\u2026', '', openSolveHistory],
      ['Copy graph as image', 'Ctrl+Alt+C', copyImage]].forEach(function (m) {
      var b = el('button', 'qol-menu-item', m[0]);
      if (m[1]) b.appendChild(el('span', 'key', m[1]));
      b.addEventListener('click', function (e) {
        e.stopPropagation();
        var close = document.querySelector('#file-menu .close');
        if (close) close.click();
        m[2]();
      });
      paletteBtn.parentNode.insertBefore(b, paletteBtn.nextSibling);
    });
  }

  window.addEventListener('keydown', function (e) {
    var cmd = e.ctrlKey || e.metaKey;
    if (!cmd) return;
    var run = null;
    if (e.altKey && !e.shiftKey && e.code === 'KeyC') run = copyImage;
    else if (e.altKey && !e.shiftKey && e.code === 'KeyV') run = openHistory;
    else if (e.shiftKey && !e.altKey && e.code === 'KeyF') run = function () { openSearch(''); };
    if (!run) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    run();
  }, true);

  if (window.palette && window.palette.register) {
    var reg = window.palette.register;
    reg({ id: 'qol.search', title: 'Search all graphs and documents', group: 'Files', keys: 'Ctrl+Shift+F',
      keywords: 'find everywhere text equation files', view: 'any', run: function () { openSearch(''); } });
    reg({ id: 'qol.history', title: 'Version history', group: 'Files', keys: 'Ctrl+Alt+V',
      keywords: 'versions undo restore earlier backup', view: 'any', run: openHistory });
    reg({ id: 'qol.solves', title: 'Solve history', group: 'Solve',
      keywords: 'recent answers working steps reopen', view: 'any', run: openSolveHistory });
    reg({ id: 'qol.copyImage', title: 'Copy graph as image', group: 'Files', keys: 'Ctrl+Alt+C',
      keywords: 'clipboard picture png screenshot homework', view: 'graph', run: copyImage });
    reg({ id: 'qol.pin', title: 'Pin the current expression to the + menu', group: 'Expressions',
      keywords: 'favorite favourite star template', view: 'graph',
      when: function () { return !!activeLatex(); }, run: function () { togglePin(activeLatex()); } });
    reg({ id: 'qol.sendDoc', title: 'Send the current expression to the document', group: 'Expressions',
      keywords: 'copy move line', view: 'graph',
      when: function () { return !!activeLatex(); }, run: function () { sendToDoc(activeLatex()); } });
    reg({ id: 'qol.practise', title: 'Practise problems like the current expression', group: 'Expressions',
      keywords: 'practice similar', view: 'graph',
      when: function () { return !!activeLatex(); }, run: function () { practiseLike(activeLatex()); } });
  }

  // Fixes follow every analysis.
  if (window.engine && window.engine.analysis) {
    var analysis = window.engine.analysis;
    var fixTimer = null;
    window.engine.analysis = function () {
      var out = analysis.apply(this, arguments);
      clearTimeout(fixTimer);
      fixTimer = setTimeout(refreshFixes, 60);
      return out;
    };
  }

  window.qol = {
    history: showHistory,
    restored: function (info) {
      closeBox();
      toast(info.kind === 'doc' ? 'Restored that version of the document.' : 'Restored that version of the graph. Ctrl+S saves it.');
    },
    found: found,
    toast: toast,
    copyImage: copyImage,
    openHistory: openHistory,
    openSearch: function () { openSearch(''); },
    openSolveHistory: openSolveHistory,
    // For tests.
    fixFor: fixFor,
    practiceKind: practiceKind,
    favorites: favorites
  };
})();
