// Math document view: a page of lines. Every line is math typed as in the
// Desmos expression list, unless it is made a text line (" on an empty
// line) or a heading (#). Text lines hold math between $ signs. The engine
// side reads and writes the .gcdoc files; this page only asks.
(function () {
  'use strict';

  var MQ = MathQuill.getInterface(2);
  var panel = window.panel || { mathOptions: {}, send: function () {} };
  var absBars = panel.absBars || function (latex) { return latex; };
  var send = panel.send;

  var root = document.getElementById('doc');
  var linesEl = document.getElementById('doc-lines');
  var titleEl = document.getElementById('doc-title');
  var statusEl = root.querySelector('.doc-status');
  var listEl = document.getElementById('doc-list');
  var searchEl = document.getElementById('doc-search');
  var helpBox = document.getElementById('doc-help-box');

  var lines = [];
  var loading = 0;          // building lines: edits are not changes
  var path = null;          // the document's file, once it has one
  var saveTimer = null;
  var saving = false;       // a save is waiting for the engine's answer
  var saveAgain = false;    // and the document changed meanwhile
  var dirty = false;
  var library = { folder: '', items: [] };
  var deleteButton = document.getElementById('doc-delete');
  var lastFocus = 0;
  var SAVE_MS = 400;
  var MERGE_MS = 700;
  var ZW = '​';

  function visible() { return document.body.classList.contains('doc-view'); }

  // ---- Lines ---------------------------------------------------------------

  function indexOf(line) { return lines.indexOf(line); }

  // Documents also write lim as an operator, as in lim_{h→0}.
  var DOC_OPTIONS = Object.assign({}, panel.mathOptions, {
    autoOperatorNames: (panel.mathOptions.autoOperatorNames || 'sin cos tan ln log') + ' lim'
  });

  function mathOptions(handlers) {
    return Object.assign({}, DOC_OPTIONS, { handlers: handlers });
  }

  function lineShell(kind) {
    var el = document.createElement('div');
    el.className = 'dline ' + kind;
    var gut = document.createElement('div');
    gut.className = 'gut';
    el.appendChild(gut);
    return el;
  }

  function insertLine(line, at) {
    var next = lines[at];
    if (next) linesEl.insertBefore(line.el, next.el); else linesEl.appendChild(line.el);
    lines.splice(at, 0, line);
    line.el.addEventListener('focusin', function () {
      lastFocus = indexOf(line);
      lines.forEach(function (l) { l.el.classList.toggle('focused', l === line); });
    });
    line.el.addEventListener('focusout', function () { line.el.classList.remove('focused'); });
    return line;
  }

  // Line ids for references: short, unique enough within a document.
  function newId() { return 'g' + Math.random().toString(36).slice(2, 9); }

  function makeMath(latex, at, opts) {
    opts = opts || {};
    var el = lineShell('math');
    var box = document.createElement('div');
    box.className = 'dmath';
    var span = document.createElement('span');
    box.appendChild(span);
    el.appendChild(box);
    var line = { kind: 'math', el: el, step: !!opts.step, id: opts.id || newId(), live: !!opts.live };
    // A live line computes: its value shows on the right, as in Desmos.
    var res = document.createElement('div');
    res.className = 'dres';
    el.appendChild(res);
    line.resEl = res;
    var dot = document.createElement('button');
    dot.className = 'dlive';
    dot.tabIndex = -1;
    dot.title = 'Live: compute this line (Ctrl+L)';
    dot.addEventListener('mousedown', function (e) { e.preventDefault(); });
    dot.addEventListener('click', function () { setLive([line], !line.live); });
    el.appendChild(dot);
    // A live line that draws a curve can go in a graph block below it.
    var gb = document.createElement('button');
    gb.className = 'dgraphbtn';
    gb.tabIndex = -1;
    gb.title = 'Graph this line (Ctrl+Shift+G)';
    gb.textContent = 'Graph';
    gb.addEventListener('mousedown', function (e) { e.preventDefault(); });
    gb.addEventListener('click', function () { graphLine(line); });
    el.appendChild(gb);
    el.classList.toggle('live', line.live);
    line.field = MQ.MathField(span, mathOptions({
      edit: function () { line.latexCache = null; clearCheck(line); changed(); },
      enter: function () {
        var i = indexOf(line);
        var latex = line.field.latex();
        // Enter on an empty last line of a proof block leaves the block.
        if (latex === '' && lines[i + 1] && lines[i + 1].kind === 'end') {
          var end = lines[i + 1];
          removeLine(line);
          var after = newMath('', indexOf(end) + 1);
          focusLine(indexOf(after), 'start', after);
          changed();
          return;
        }
        // Enter on an empty step ends the group of steps.
        if (line.step && latex === '') {
          line.step = false;
          changed();
          return;
        }
        // After an equation (or inside a group) the next line is a step,
        // lined up under it.
        var step = line.step || relationAt(latex) >= 0;
        focusLine(i + 1, 'start', newMath('', i + 1, { step: step }));
        changed();
      },
      upOutOf: function () { focusLine(indexOf(line) - 1, 'end'); },
      downOutOf: function () { focusLine(indexOf(line) + 1, 'down'); },
      moveOutOf: function (dir) {
        if (dir === MQ.L) focusLine(indexOf(line) - 1, 'end');
        else focusLine(indexOf(line) + 1, 'start');
      },
      deleteOutOf: function (dir) {
        if (dir !== MQ.L) return;
        var i = indexOf(line);
        if (line.field.latex() === '') {
          if (lines.length === 1) return;
          removeLine(line);
          if (i > 0) focusLine(i - 1, 'end'); else focusLine(0, 'start');
          changed();
        } else if (i > 0 && isEmpty(lines[i - 1])) {
          removeLine(lines[i - 1]);
          changed();
        }
      }
    }));
    cacheLatex(line);
    if (latex) {
      loading++;
      line.field.latex(absBars(latex));
      loading--;
    }
    // Check as I type: leaving a changed line checks its group again.
    el.addEventListener('focusout', function (e) {
      if (!checkAsType || el.contains(e.relatedTarget)) return;
      if (line.checkedLatex === line.field.latex()) return;
      setTimeout(function () { if (lines.indexOf(line) >= 0) checkGroups([groupOf(line)], false); }, 0);
    });
    el.addEventListener('keydown', function (e) {
      var i = indexOf(line);
      if (e.key === 'Enter' && e.shiftKey && !e.ctrlKey && !e.altKey) {
        // Shift+Enter: a plain line, outside the group.
        e.preventDefault();
        e.stopPropagation();
        focusLine(i + 1, 'start', newMath('', i + 1));
        changed();
        return;
      }
      if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && !e.altKey) {
        // Carry down: the line again as the next step. An equation's copy
        // starts at its relation, ready for the next = ...
        e.preventDefault();
        e.stopPropagation();
        var latex = line.field.latex();
        var at = relationAt(latex);
        var copy = at > 0 ? latex.slice(at) : latex;
        focusLine(i + 1, 'end', newMath(copy, i + 1, { step: true }));
        changed();
        return;
      }
      if (e.key === '@' && !e.ctrlKey && !e.altKey) {
        e.preventDefault();
        e.stopPropagation();
        var cursor = el.querySelector('.mq-cursor');
        openRefPicker(cursor || el, function (id) {
          line.field.focus();
          if (id) line.field.write('\\embed{ref}[' + id + ']');
        });
        return;
      }
      // " or # on an empty line makes it text or a heading, the way " makes
      // a note in Desmos.
      if (e.ctrlKey || e.altKey || e.metaKey || line.field.latex() !== '') return;
      if (e.key === '"' || e.key === '#') {
        e.preventDefault();
        e.stopPropagation();
        var i = indexOf(line);
        removeLine(line);
        var made = e.key === '"' ? newText('', 'text', 1, i) : newText('', 'heading', 1, i);
        focusLine(i, 'start', made);
        changed();
      }
    }, true);
    return insertLine(line, at);
  }

  // A math line's LaTeX, kept until the line changes. Layout, undo and
  // saving read every line's LaTeX after each key, and MathQuill builds it
  // afresh from the whole formula each time it is asked.
  function cacheLatex(line) {
    var field = line.field;
    var real = field.latex;
    line.latexCache = null;
    field.latex = function (v) {
      if (arguments.length) {
        line.latexCache = null;
        return real.apply(field, arguments);
      }
      if (line.latexCache === null) line.latexCache = real.call(field);
      return line.latexCache;
    };
    ['write', 'cmd', 'typedText', 'keystroke', 'select', 'clearSelection'].forEach(function (name) {
      var method = field[name];
      if (typeof method !== 'function') return;
      field[name] = function () {
        line.latexCache = null;
        var out = method.apply(field, arguments);
        line.latexCache = null;
        return out;
      };
    });
  }

  function newMath(latex, at, opts) {
    var line = makeMath(latex, at, opts);
    scheduleLayout();
    return line;
  }

  // ---- Steps, alignment and equation numbers -------------------------------

  var RELATION_CMDS = ['le', 'leq', 'ge', 'geq', 'ne', 'neq', 'approx', 'to', 'Rightarrow',
    'Leftarrow', 'Leftrightarrow', 'iff', 'implies', 'sim', 'equiv', 'lt', 'gt'];
  var RELATION_SYMBOLS = ['=', '<', '>', '\u2264', '\u2265', '\u2260', '\u2248', '\u2192', '\u21D2',
    '\u21D0', '\u21D4', '\u223C', '\u2261', '\u27F9', '\u27FA'];

  // Where the first relation (=, <, \le, ...) outside any brackets starts
  // in a line's LaTeX, or -1.
  function relationAt(latex) {
    var depth = 0;
    for (var i = 0; i < latex.length; i++) {
      var c = latex[i];
      if (c === '{') depth++;
      else if (c === '}') depth--;
      else if (c === '\\') {
        var m = /^\\([A-Za-z]+)/.exec(latex.slice(i));
        if (!m) { i++; continue; }
        if (m[1] === 'left') depth++;
        else if (m[1] === 'right') depth--;
        else if (depth === 0 && RELATION_CMDS.indexOf(m[1]) >= 0) return i;
        i += m[0].length - 1;
      } else if (depth === 0 && (c === '=' || c === '<' || c === '>')) {
        return i;
      }
    }
    return -1;
  }

  var numbers = {};
  var layoutFrame = 0;
  function scheduleLayout() {
    if (layoutFrame) return;
    layoutFrame = requestAnimationFrame(function () {
      layoutFrame = 0;
      layout();
    });
  }

  // Numbers theorems, lemmas, definitions and corollaries together and
  // marks the lines inside each block, for its rule and its type.
  function layoutBlocks() {
    var open = [];
    var count = 0;
    lines.forEach(function (l) {
      var inside = open.length ? open[open.length - 1] : null;
      l.el.classList.toggle('in-env', !!inside && !(l.kind === 'text' && l.env) && l.kind !== 'end');
      Object.keys(ENV_NAMES).forEach(function (k) {
        l.el.classList.toggle('in-' + k, inside === k && !(l.kind === 'text' && l.env) && l.kind !== 'end');
      });
      if (l.kind === 'text' && l.env) {
        if (l.env !== 'proof') count++;
        if (l.label) l.label.textContent = ENV_NAMES[l.env] + (l.env === 'proof' ? '.' : ' ' + count + '.');
        l.el.classList.toggle('in-env', !!inside);
        open.push(l.env);
      } else if (l.kind === 'end') {
        l.el.classList.toggle('in-env', open.length > 1);
        open.pop();
      }
    });
  }

  // The x position of a math line's first top-level relation, in pixels
  // from the start of its math.
  function relationX(line) {
    var root = line.el.querySelector('.mq-root-block');
    if (!root) return null;
    for (var c = root.firstElementChild; c; c = c.nextElementSibling) {
      if (c.classList.contains('mq-binary-operator') &&
          RELATION_SYMBOLS.indexOf(c.textContent.trim()) >= 0) {
        return c.getBoundingClientRect().left - root.getBoundingClientRect().left;
      }
    }
    return null;
  }

  // Groups steps, numbers the groups that hold an equation, lines up each
  // group on its relations and renumbers references.
  function layout() {
    var groups = [];
    var current = null;
    lines.forEach(function (l) {
      if (l.kind !== 'math') { current = null; return; }
      if (!l.step || !current) {
        l.step = false;
        current = { lines: [l] };
        groups.push(current);
      } else {
        current.lines.push(l);
      }
    });
    lines.forEach(function (l) {
      if (l.kind === 'math') return;
      l.el.classList.remove('step', 'cont');
      setText(l.gutEl || (l.gutEl = l.el.querySelector('.gut')), '');
    });
    layoutBlocks();
    numbers = {};
    var n = 0;
    // Every write first, then every measurement, then the paddings: a
    // measurement after a write makes the browser lay out the whole
    // document again, and doing that once per line made typing in a long
    // document slow.
    groups.forEach(function (g) {
      var numbered = g.lines.some(function (l) { return relationAt(l.field.latex()) >= 0; });
      if (numbered) numbers[g.lines[0].id] = ++n;
      g.lines.forEach(function (l, k) {
        l.el.classList.toggle('step', k > 0);
        l.el.classList.toggle('cont', k < g.lines.length - 1);
        setText(l.gutEl || (l.gutEl = l.el.querySelector('.gut')), k === 0 && numbered ? '(' + n + ')' : '');
      });
    });
    // A line on its own lines up with nothing, so only groups of steps are
    // measured.
    var pads = groups.map(function (g) {
      if (g.lines.length < 2) return null;
      var xs = g.lines.map(relationX);
      var known = xs.filter(function (x) { return x !== null; });
      var max = known.length > 1 ? Math.max.apply(null, known) : 0;
      return xs.map(function (x) { return known.length > 1 && x !== null ? max - x : 0; });
    });
    groups.forEach(function (g, gi) {
      g.lines.forEach(function (l, k) {
        var pad = pads[gi] ? pads[gi][k] : 0;
        var box = l.mathEl || (l.mathEl = l.el.querySelector('.dmath'));
        var want = pad ? pad + 'px' : '';
        if (box.style.paddingLeft !== want) box.style.paddingLeft = want;
      });
    });
    document.querySelectorAll('#doc .dref[data-g]').forEach(function (el) {
      var num = numbers[el.dataset.g];
      setText(el, '(' + (num || '?') + ')');
      el.classList.toggle('missing', !num);
      var title = num ? 'Equation ' + num : 'That equation was deleted';
      if (el.title !== title) el.title = title;
    });
  }

  // Sets an element's text only when it differs, so an unchanged line
  // isn't laid out again.
  function setText(el, text) {
    if (el && el.textContent !== text) el.textContent = text;
  }

  // References to a group of steps: (3), kept up to date as lines move.
  MQ.registerEmbed('ref', function (id) {
    return {
      htmlString: '<span class="dref" data-g="' + id + '">(' + (numbers[id] || '?') + ')</span>',
      text: function () { return '(' + (numbers[id] || '?') + ')'; },
      latex: function () { return '\\embed{ref}[' + id + ']'; }
    };
  });

  // @ opens a list of the numbered equations; typing a number or arrowing
  // picks one.
  var picker = document.getElementById('ref-pick');
  var pickerInput = picker.querySelector('input');
  var pickerList = picker.querySelector('.items');
  var pickerDone = null;
  var pickerAt = 0;

  function pickerItems() {
    var q = pickerInput.value.replace(/[()\s]/g, '');
    var out = [];
    lines.forEach(function (l) {
      if (l.kind !== 'math' || !numbers[l.id]) return;
      var num = String(numbers[l.id]);
      if (!q || num.indexOf(q) === 0) out.push({ id: l.id, num: num, latex: l.field.latex() });
    });
    return out;
  }

  function renderPicker() {
    var items = pickerItems();
    pickerAt = Math.max(0, Math.min(pickerAt, items.length - 1));
    pickerList.textContent = '';
    if (!items.length) {
      var none = document.createElement('div');
      none.className = 'none';
      none.textContent = Object.keys(numbers).length ? 'No equation with that number.' : 'No numbered equations yet.';
      pickerList.appendChild(none);
    }
    items.forEach(function (it, k) {
      var row = document.createElement('div');
      row.className = 'item' + (k === pickerAt ? ' on' : '');
      var num = document.createElement('span');
      num.className = 'num';
      num.textContent = '(' + it.num + ')';
      var m = document.createElement('span');
      m.className = 'preview';
      m.textContent = it.latex.replace(/\\embed\{[a-z]+\}(\[[^\]]*\])?/g, '');
      row.appendChild(num);
      row.appendChild(m);
      row.addEventListener('mousedown', function (e) {
        e.preventDefault();
        closePicker(it.id);
      });
      pickerList.appendChild(row);
      try { MQ.StaticMath(m); } catch (err) { /* plain text is fine */ }
    });
    return items;
  }

  function openRefPicker(anchor, done) {
    pickerDone = done;
    pickerAt = 0;
    pickerInput.value = '';
    var r = anchor.getBoundingClientRect();
    picker.style.left = Math.min(r.left, window.innerWidth - 340) + 'px';
    picker.style.top = Math.min(r.bottom + 6, window.innerHeight - 260) + 'px';
    picker.classList.add('open');
    renderPicker();
    pickerInput.focus();
  }

  function closePicker(id) {
    if (!picker.classList.contains('open')) return;
    picker.classList.remove('open');
    var done = pickerDone;
    pickerDone = null;
    if (done) done(id || null);
  }

  pickerInput.addEventListener('input', function () { pickerAt = 0; renderPicker(); });
  pickerInput.addEventListener('keydown', function (e) {
    var items = pickerItems();
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      pickerAt += e.key === 'ArrowDown' ? 1 : -1;
      renderPicker();
    } else if (e.key === 'Enter' || e.key === 'Tab' || e.key === ' ') {
      e.preventDefault();
      closePicker(items[pickerAt] && items[pickerAt].id);
    } else if (e.key === 'Escape' || (e.key === 'Backspace' && !pickerInput.value)) {
      e.preventDefault();
      closePicker(null);
    }
    e.stopPropagation();
  });
  pickerInput.addEventListener('blur', function () { setTimeout(function () { closePicker(null); }, 0); });

  // A text line or heading: editable text with math islands between $s.
  function newText(text, kind, level, at) {
    var el = lineShell(kind === 'heading' ? 'heading h' + level : 'text');
    var t = document.createElement('div');
    t.className = 'dtext';
    t.contentEditable = 'true';
    t.spellcheck = true;
    t.dataset.hint = kind === 'heading' ? 'Heading' : 'Text (type $ for math)';
    el.appendChild(t);
    var line = { kind: kind, level: level || 1, el: el, text: t };
    loading++;
    fillText(line, text || '');
    loading--;
    t.addEventListener('keydown', function (e) { textKey(line, e); });
    t.addEventListener('input', function () { textInput(line); });
    t.addEventListener('paste', function (e) {
      e.preventDefault();
      var plain = e.clipboardData ? e.clipboardData.getData('text/plain') : '';
      document.execCommand('insertText', false, plain);
    });
    t.addEventListener('drop', function (e) { e.preventDefault(); });
    return insertLine(line, at);
  }

  function removeLine(line) {
    var i = indexOf(line);
    if (i < 0) return;
    lines.splice(i, 1);
    line.el.remove();
    // Removing a group's first line makes the next step its first line,
    // with the same id, so references to it still work.
    var next = lines[i];
    if (line.kind === 'math' && !line.step && next && next.kind === 'math' && next.step) {
      next.step = false;
      next.id = line.id;
    }
    scheduleLayout();
  }

  // ---- Proof blocks --------------------------------------------------------

  // A proof, theorem, lemma, definition or corollary: a text line that
  // starts with its label (Theorem 1.), the lines inside it, and an end line.
  // A proof's end line shows ∎ at the right. Theorems, lemmas, definitions
  // and corollaries are numbered together, as Theorem 1, Lemma 2, ….
  var ENV_NAMES = { proof: 'Proof', theorem: 'Theorem', lemma: 'Lemma', definition: 'Definition', corollary: 'Corollary' };

  function setEnv(line, env) {
    line.env = env;
    line.el.classList.add('env-start', 'env-' + env);
    var label = document.createElement('span');
    label.className = 'env-label';
    label.contentEditable = 'false';
    label.textContent = ENV_NAMES[env] + '.';
    line.el.insertBefore(label, line.text);
    line.label = label;
    line.text.dataset.hint = env === 'proof' ? 'Write the proof' : 'State the ' + ENV_NAMES[env].toLowerCase();
  }

  function dropEnv(line) {
    var end = matchingEnd(line);
    if (end) removeLine(end);
    line.el.classList.remove('env-start', 'env-' + line.env);
    if (line.label) line.label.remove();
    line.env = null;
    line.label = null;
    line.text.dataset.hint = 'Text (type $ for math)';
  }

  function makeEnd(env, at) {
    var el = lineShell('env-end env-' + env);
    if (env === 'proof') {
      var qed = document.createElement('span');
      qed.className = 'qed';
      qed.textContent = '∎';
      el.appendChild(qed);
    }
    var line = { kind: 'end', env: env, el: el };
    el.addEventListener('mousedown', function (e) {
      // A click on the end goes to the line after the block.
      e.preventDefault();
      var i = indexOf(line);
      if (!lines[i + 1]) newMath('', i + 1);
      focusLine(i + 1, 'start');
    });
    return insertLine(line, at);
  }

  // The end line that closes a block's start line (blocks can nest).
  function matchingEnd(start) {
    var depth = 0;
    for (var i = indexOf(start) + 1; i < lines.length; i++) {
      if (lines[i].env && lines[i].kind === 'text') depth++;
      else if (lines[i].kind === 'end') {
        if (depth === 0) return lines[i];
        depth--;
      }
    }
    return null;
  }

  function startBlock(env, at, text) {
    var head = newText(text || '', 'text', 1, at);
    setEnv(head, env);
    makeEnd(env, at + 1);
    return head;
  }

  // From a shortcut (;proof, ;thm, ...) typed in a math line: an empty
  // line becomes the block, otherwise the block goes after it.
  window.docBlocks = {
    start: function (env, fieldRoot) {
      if (!ENV_NAMES[env]) return;
      var line = lines.filter(function (l) { return l.kind === 'math' && l.el.contains(fieldRoot); })[0];
      var at = line ? indexOf(line) + 1 : lines.length;
      if (line && line.field.latex() === '') {
        at = indexOf(line);
        removeLine(line);
      }
      var head = startBlock(env, at);
      focusLine(at, 'start', head);
      changed();
    },
    names: ENV_NAMES
  };

  function isEmpty(line) {
    if (!line) return false;
    if (line.kind === 'math') return line.field.latex() === '';
    if (line.kind === 'graph' || line.kind === 'end') return false;
    return lineText(line) === '';
  }

  function focusLine(i, where, line) {
    line = line || lines[i];
    if (!line) return;
    // Moving down lands at the end of a math line, as between Desmos rows,
    // and at the start of text.
    if (line.kind === 'end') {
      // An end line holds nothing to type in: go on past it.
      var at = indexOf(line);
      if (where === 'end') return focusLine(at - 1, 'end');
      if (!lines[at + 1]) newMath('', at + 1);
      return focusLine(at + 1, where === 'down' ? 'down' : 'start');
    }
    if (where === 'down') where = line.kind === 'math' ? 'end' : 'start';
    if (line.kind === 'graph') {
      line.el.focus();
    } else if (line.kind === 'math') {
      line.field.focus();
      if (where === 'start') line.field.moveToLeftEnd(); else line.field.moveToRightEnd();
    } else {
      line.text.focus();
      caretAtEdge(line.text, where);
    }
    line.el.scrollIntoView({ block: 'nearest' });
  }

  // ---- Text lines ----------------------------------------------------------

  // Text is stored with math between $ signs; \$ and \\ are a literal $ and \.
  function serializeNodes(nodes) {
    var out = '';
    Array.prototype.forEach.call(nodes, function (n) {
      if (n.nodeType === 3) {
        out += n.nodeValue.replace(/​/g, '').replace(/\\/g, '\\\\').replace(/\$/g, '\\$');
      } else if (n.nodeType === 1) {
        if (n.classList.contains('dinl')) out += '$' + (n.dataset.latex || '') + '$';
        else if (n.classList.contains('dref')) out += '\\ref{' + n.dataset.g + '}';
        else if (n.tagName === 'BR') out += '\n';
        else {
          var inner = serializeNodes(n.childNodes);
          out += (out && n.tagName === 'DIV' ? '\n' : '') + inner;
        }
      }
    });
    return out;
  }

  // A line's stored text. Chromium leaves a <br> behind when the last
  // character is deleted; that is not a line break anyone typed.
  function lineText(line) {
    var t = line.text;
    var text = serializeNodes(t.childNodes);
    if (t.lastChild && t.lastChild.nodeName === 'BR') text = text.replace(/\n$/, '');
    return text;
  }

  // Splits stored text into plain runs and math.
  function parseText(text) {
    var parts = [];
    var run = '';
    var i = 0;
    while (i < text.length) {
      var c = text[i];
      var ref = c === '\\' && /^\\ref\{([-\w]+)\}/.exec(text.slice(i));
      if (ref) {
        if (run) parts.push({ text: run });
        run = '';
        parts.push({ ref: ref[1] });
        i += ref[0].length;
      } else if (c === '\\' && i + 1 < text.length && (text[i + 1] === '$' || text[i + 1] === '\\')) {
        run += text[i + 1];
        i += 2;
      } else if (c === '$') {
        var end = text.indexOf('$', i + 1);
        if (end < 0) { run += text.slice(i); break; }
        if (run) parts.push({ text: run });
        run = '';
        parts.push({ math: text.slice(i + 1, end) });
        i = end + 1;
      } else {
        run += c;
        i++;
      }
    }
    if (run) parts.push({ text: run });
    return parts;
  }

  function fillText(line, text) {
    var t = line.text;
    t.textContent = '';
    parseText(text).forEach(function (p) {
      if (p.math != null) t.appendChild(makeIsland(p.math, line));
      else if (p.ref) t.appendChild(makeChip(p.ref));
      else {
        p.text.split('\n').forEach(function (piece, k) {
          if (k > 0) t.appendChild(document.createElement('br'));
          if (piece) t.appendChild(document.createTextNode(piece));
        });
      }
    });
  }

  // A reference inside text, shown as (3).
  function makeChip(id) {
    var chip = document.createElement('span');
    chip.className = 'dref chip';
    chip.contentEditable = 'false';
    chip.dataset.g = id;
    chip.textContent = '(' + (numbers[id] || '?') + ')';
    return chip;
  }

  function makeIsland(latex, line) {
    var span = document.createElement('span');
    span.className = 'dinl';
    span.contentEditable = 'false';
    var inner = document.createElement('span');
    span.appendChild(inner);
    span.dataset.latex = latex || '';
    var mf = MQ.MathField(inner, mathOptions({
      edit: function () {
        span.dataset.latex = mf.latex();
        changed();
      },
      enter: function () { caretBeside(span, 1); },
      upOutOf: function () { caretBeside(span, 1); },
      downOutOf: function () { caretBeside(span, 1); },
      moveOutOf: function (dir) { caretBeside(span, dir === MQ.L ? -1 : 1); },
      deleteOutOf: function (dir) {
        if (mf.latex() === '') {
          var after = caretBeside(span, -1);
          span.remove();
          if (after) after();
          changed();
        } else if (dir === MQ.L) {
          caretBeside(span, -1);
        }
      }
    }));
    if (latex) {
      loading++;
      mf.latex(absBars(latex));
      loading--;
    }
    span.mq = mf;
    // $ leaves the math again, as it would in LaTeX.
    span.addEventListener('keydown', function (e) {
      if (e.key === '$' && !e.ctrlKey && !e.altKey) {
        e.preventDefault();
        e.stopPropagation();
        caretBeside(span, 1);
      } else if (e.key === 'Escape') {
        e.preventDefault();
        caretBeside(span, 1);
      }
    }, true);
    span.addEventListener('mousedown', function (e) { e.stopPropagation(); });
    return span;
  }

  // Puts the text caret just before (dir -1) or after (dir 1) a math island.
  // A zero-width space gives the caret somewhere to sit next to it.
  function caretBeside(span, dir) {
    var t = span.parentNode;
    if (!t) return null;
    var sib = dir < 0 ? span.previousSibling : span.nextSibling;
    if (!sib || sib.nodeType !== 3) {
      sib = document.createTextNode(ZW);
      t.insertBefore(sib, dir < 0 ? span : span.nextSibling);
    }
    var node = sib;
    var offset = dir < 0 ? node.nodeValue.length : 0;
    if (dir > 0 && node.nodeValue.charAt(0) === ZW) offset = 1;
    var place = function () {
      t.focus();
      var r = document.createRange();
      r.setStart(node, Math.min(offset, node.nodeValue.length));
      r.collapse(true);
      var s = window.getSelection();
      s.removeAllRanges();
      s.addRange(r);
    };
    place();
    return place;
  }

  function caretAtEdge(t, where) {
    var r = document.createRange();
    r.selectNodeContents(t);
    r.collapse(where === 'start');
    var s = window.getSelection();
    s.removeAllRanges();
    s.addRange(r);
  }

  function caretRange(t) {
    var s = window.getSelection();
    if (!s.rangeCount) return null;
    var r = s.getRangeAt(0);
    if (!t.contains(r.startContainer)) return null;
    return r;
  }

  // The text before or after the caret, as stored (math included).
  function textAround(t, r, dir) {
    var span = document.createRange();
    span.selectNodeContents(t);
    if (dir < 0) span.setEnd(r.startContainer, r.startOffset);
    else span.setStart(r.endContainer, r.endOffset);
    return serializeNodes(span.cloneContents().childNodes);
  }

  // The math island right beside a collapsed caret, if there is one.
  function islandBeside(t, r, dir) {
    var node = r.startContainer;
    var offset = r.startOffset;
    var candidate = null;
    if (node.nodeType === 3) {
      var text = node.nodeValue;
      var rest = dir < 0 ? text.slice(0, offset) : text.slice(offset);
      if (rest.replace(/​/g, '') !== '') return null;
      candidate = dir < 0 ? node.previousSibling : node.nextSibling;
    } else {
      candidate = dir < 0 ? node.childNodes[offset - 1] : node.childNodes[offset];
    }
    return candidate && candidate.nodeType === 1 && candidate.classList.contains('dinl') ? candidate : null;
  }

  function onFirstRow(t, r, last) {
    var rects = r.getClientRects();
    var box = t.getBoundingClientRect();
    var lh = parseFloat(getComputedStyle(t).lineHeight) || 24;
    if (!rects.length) return last ? textAround(t, r, 1) === '' : textAround(t, r, -1) === '';
    var c = rects[0];
    var pad = parseFloat(getComputedStyle(t).paddingTop) || 0;
    var padB = parseFloat(getComputedStyle(t).paddingBottom) || 0;
    return last ? c.bottom > box.bottom - padB - lh * 0.8 : c.top < box.top + pad + lh * 0.8;
  }

  function textKey(line, e) {
    var t = line.text;
    var r = caretRange(t);
    if (!r || e.ctrlKey || e.metaKey || e.altKey) return;
    var i = indexOf(line);
    var collapsed = r.collapsed;
    var island;
    if (e.key === '@') {
      e.preventDefault();
      var saved = r.cloneRange();
      openRefPicker(t, function (id) {
        t.focus();
        var s = window.getSelection();
        s.removeAllRanges();
        s.addRange(saved);
        if (!id) return;
        saved.deleteContents();
        var chip = makeChip(id);
        saved.insertNode(chip);
        if (!chip.nextSibling || chip.nextSibling.nodeType !== 3) {
          t.insertBefore(document.createTextNode(ZW), chip.nextSibling);
        }
        caretBeside(chip, 1);
        changed();
      });
    } else if (e.key === '$') {
      e.preventDefault();
      r.deleteContents();
      var span = makeIsland('', line);
      r.insertNode(span);
      if (!span.nextSibling || span.nextSibling.nodeType !== 3) {
        t.insertBefore(document.createTextNode(ZW), span.nextSibling);
      }
      span.mq.focus();
      changed();
    } else if (e.key === 'Enter' && e.shiftKey) {
      e.preventDefault();
      document.execCommand('insertLineBreak');
    } else if (e.key === 'Enter') {
      e.preventDefault();
      // Enter splits the text at the caret; with nothing after it, the next
      // line is math.
      r.deleteContents();
      var before = textAround(t, r, -1);
      var after = textAround(t, r, 1);
      loading++;
      fillText(line, before);
      loading--;
      var made = after.trim() === '' ? newMath('', i + 1) : newText(after, 'text', 1, i + 1);
      focusLine(i + 1, 'start', made);
      changed();
    } else if (e.key === 'Backspace' && collapsed) {
      island = islandBeside(t, r, -1);
      if (island) {
        e.preventDefault();
        island.mq.focus();
        island.mq.moveToRightEnd();
        return;
      }
      if (textAround(t, r, -1) !== '') return;
      e.preventDefault();
      var rest = lineText(line);
      if (line.env) {
        // Backspace at the start of a block takes its label away first.
        dropEnv(line);
        changed();
        return;
      }
      if (rest === '') {
        // An empty heading becomes text, empty text becomes math.
        removeLine(line);
        var back = line.kind === 'heading' ? newText('', 'text', 1, i) : newMath('', i);
        focusLine(i, 'start', back);
        changed();
        return;
      }
      var prev = lines[i - 1];
      if (!prev) return;
      if (prev.kind === 'end') {
        focusLine(i - 1, 'end');
      } else if (isEmpty(prev)) {
        removeLine(prev);
        changed();
      } else if (prev.kind !== 'math') {
        // Join this text onto the line above.
        var joinAt = lineText(prev);
        removeLine(line);
        loading++;
        fillText(prev, joinAt + rest);
        loading--;
        prev.text.focus();
        placeAtStoredOffset(prev, joinAt);
        changed();
      } else {
        focusLine(i - 1, 'end');
      }
    } else if (e.key === 'Delete' && collapsed) {
      island = islandBeside(t, r, 1);
      if (island) {
        e.preventDefault();
        island.mq.focus();
        island.mq.moveToLeftEnd();
      }
    } else if (e.key === 'ArrowLeft' && collapsed && !e.shiftKey) {
      island = islandBeside(t, r, -1);
      if (island) {
        e.preventDefault();
        island.mq.focus();
        island.mq.moveToRightEnd();
      } else if (textAround(t, r, -1) === '' && i > 0) {
        e.preventDefault();
        focusLine(i - 1, 'end');
      }
    } else if (e.key === 'ArrowRight' && collapsed && !e.shiftKey) {
      island = islandBeside(t, r, 1);
      if (island) {
        e.preventDefault();
        island.mq.focus();
        island.mq.moveToLeftEnd();
      } else if (textAround(t, r, 1) === '' && i < lines.length - 1) {
        e.preventDefault();
        focusLine(i + 1, 'start');
      }
    } else if (e.key === 'ArrowUp' && !e.shiftKey && i > 0 && onFirstRow(t, r, false)) {
      e.preventDefault();
      focusLine(i - 1, 'end');
    } else if (e.key === 'ArrowDown' && !e.shiftKey && i < lines.length - 1 && onFirstRow(t, r, true)) {
      e.preventDefault();
      focusLine(i + 1, 'down');
    }
  }

  // Puts the caret after the first `prefix.length` stored characters, which
  // is where two joined lines meet.
  function placeAtStoredOffset(line, prefix) {
    var t = line.text;
    var want = prefix;
    var nodes = t.childNodes;
    for (var k = 0; k <= nodes.length; k++) {
      var r = document.createRange();
      r.selectNodeContents(t);
      r.setEnd(t, k);
      var got = serializeNodes(r.cloneContents().childNodes);
      if (got === want) {
        r.collapse(false);
        var s = window.getSelection();
        s.removeAllRanges();
        s.addRange(r);
        return;
      }
      if (got.length > want.length && nodes[k - 1] && nodes[k - 1].nodeType === 3) {
        // Inside a text node.
        var node = nodes[k - 1];
        var before = serializeNodes(Array.prototype.slice.call(nodes, 0, k - 1));
        var offset = want.length - before.length;
        var r2 = document.createRange();
        r2.setStart(node, Math.max(0, Math.min(offset, node.nodeValue.length)));
        r2.collapse(true);
        var s2 = window.getSelection();
        s2.removeAllRanges();
        s2.addRange(r2);
        return;
      }
    }
    caretAtEdge(t, 'end');
  }

  function textInput(line) {
    if (line.kind === 'text' && !line.env && window.shortcuts) {
      // A block's shortcut typed at the end of text, as in a math line.
      var typed = lineText(line);
      var hit = window.shortcuts.list().filter(function (s) {
        return s.on && s.block && typed.slice(-s.trigger.length) === s.trigger;
      })[0];
      if (hit) {
        var at = indexOf(line);
        var keep = typed.slice(0, -hit.trigger.length).replace(/\s+$/, '');
        loading++;
        fillText(line, keep);
        loading--;
        var head;
        if (keep === '') {
          removeLine(line);
          head = startBlock(hit.block, at);
        } else {
          head = startBlock(hit.block, at + 1);
        }
        focusLine(indexOf(head), 'start', head);
        changed();
        return;
      }
    }
    if (line.kind === 'text' && !line.env) {
      // "# " or "## " at the start makes a heading, as in Markdown.
      var text = lineText(line);
      var m = /^(#{1,3})[  ]/.exec(text);
      if (m) {
        var i = indexOf(line);
        removeLine(line);
        var h = newText(text.slice(m[0].length), 'heading', m[1].length, i);
        focusLine(i, 'start', h);
      }
    }
    changed();
  }

