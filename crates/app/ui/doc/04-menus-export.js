// Math document view, part 4 of 4 (shortcuts menu, copying, PDF export,
// calls from Rust). The parts run as one script: this ends the closure
// opened in 01-lines.js.
  // ---- Shortcuts menu ------------------------------------------------------

  var scBox = document.getElementById('doc-shortcuts');
  var scList = scBox.querySelector('.sc-list');
  var scTrigger = scBox.querySelector('.sc-trigger');
  var scNote = scBox.querySelector('.sc-note');
  var scWhere = scBox.querySelector('.sc-where');
  var scWarn = scBox.querySelector('.sc-warn');
  var scSave = scBox.querySelector('.sc-save');
  var scTitle = scBox.querySelector('.sc-form-title');
  var scTemplate = MQ.MathField(scBox.querySelector('.sc-template'),
    Object.assign({}, DOC_OPTIONS, { handlers: { edit: function () { checkForm(); } } }));
  var editing = null;   // the shortcut the form changes, or null to add one
  var scReturn = null;  // where the keyboard goes back to

  function sc() { return window.shortcuts; }

  function renderShortcuts() {
    scList.textContent = '';
    var table = document.createElement('table');
    table.innerHTML = '<tr><th>Trigger</th><th>Gives</th><th>Name</th><th>Works in</th><th>On</th><th></th></tr>';
    sc().list().forEach(function (s) {
      var tr = document.createElement('tr');
      if (!s.on) tr.className = 'off';
      var trig = document.createElement('td');
      var code = document.createElement('code');
      code.textContent = s.trigger;
      trig.appendChild(code);
      var gives = document.createElement('td');
      var m = document.createElement('span');
      m.textContent = s.latex;
      if (s.block) gives.textContent = ENV_NAMES[s.block] + ' block';
      else gives.appendChild(m);
      var note = document.createElement('td');
      note.textContent = s.note || '';
      var where = document.createElement('td');
      where.textContent = s.where === 'both' ? 'Documents and calculator' : 'Documents';
      var on = document.createElement('td');
      var box = document.createElement('input');
      box.type = 'checkbox';
      box.checked = s.on;
      box.title = s.on ? 'Turn off' : 'Turn on';
      box.addEventListener('change', function () { s.on = box.checked; sc().replace(sc().list()); });
      on.appendChild(box);
      var acts = document.createElement('td');
      acts.className = 'acts';
      var edit = document.createElement('button');
      edit.textContent = 'Edit';
      edit.addEventListener('click', function () { fillForm(s); });
      acts.appendChild(edit);
      var base = s.builtin && sc().builtIn().filter(function (b) { return b.base === s.base; })[0];
      if (base) {
        var changedFromBase = base.trigger !== s.trigger || base.latex !== s.latex || base.where !== s.where;
        if (changedFromBase) {
          var reset = document.createElement('button');
          reset.textContent = 'Reset';
          reset.title = 'Back to ' + base.trigger;
          reset.addEventListener('click', function () {
            var list = sc().list();
            list[list.indexOf(s)] = base;
            sc().replace(list);
          });
          acts.appendChild(reset);
        }
      } else {
        var del = document.createElement('button');
        del.textContent = 'Delete';
        del.addEventListener('click', function () {
          var list = sc().list().filter(function (x) { return x !== s; });
          if (editing === s) fillForm(null);
          sc().replace(list);
        });
        acts.appendChild(del);
      }
      [trig, gives, note, where, on, acts].forEach(function (td) { tr.appendChild(td); });
      table.appendChild(tr);
      try { MQ.StaticMath(m); } catch (err) { /* shown as LaTeX */ }
    });
    scList.appendChild(table);
  }

  function fillForm(s, latex) {
    editing = s || null;
    scTitle.textContent = s ? 'Change ' + s.trigger : 'Add a shortcut';
    scSave.textContent = s ? 'Save changes' : 'Add shortcut';
    scTrigger.value = s ? s.trigger : '';
    scNote.value = s ? s.note || '' : '';
    scWhere.value = s ? s.where : 'doc';
    scTemplate.latex(s ? s.latex : latex || '');
    checkForm();
    (s || latex ? scTrigger : scTrigger).focus();
  }

  // Problems that stop the shortcut being saved, then ones only worth knowing.
  function formProblems() {
    var trigger = scTrigger.value.trim();
    var all = sc().warnings(trigger, editing);
    var blocking = all.filter(function (w) {
      return /^Type a trigger|cannot contain spaces|already uses/.test(w);
    });
    // A proof block shortcut starts a block rather than typing math.
    var empty = !scTemplate.latex() && !(editing && editing.block);
    if (empty) blocking.push('Type the math it should give.');
    return { blocking: blocking, all: all.concat(empty ? ['Type the math it should give.'] : []) };
  }

  function checkForm() {
    var p = formProblems();
    scWarn.textContent = '';
    if (scTrigger.value || scTemplate.latex()) {
      p.all.forEach(function (w) {
        var li = document.createElement('li');
        li.textContent = w;
        if (p.blocking.indexOf(w) >= 0) li.className = 'stop';
        scWarn.appendChild(li);
      });
    }
    scSave.disabled = p.blocking.length > 0;
  }
  scTrigger.addEventListener('input', checkForm);

  scBox.querySelector('.sc-slot').addEventListener('click', function () {
    scTemplate.focus();
    scTemplate.write(sc().SLOT);
    checkForm();
  });
  scBox.querySelector('.sc-cancel').addEventListener('click', function () { fillForm(null); });
  scSave.addEventListener('click', function () {
    if (formProblems().blocking.length) return;
    var list = sc().list();
    var entry = editing || { on: true, builtin: false, base: '' };
    entry.trigger = scTrigger.value.trim();
    entry.latex = scTemplate.latex();
    entry.note = scNote.value.trim();
    entry.where = entry.block ? 'doc' : scWhere.value;
    if (!editing) list.push(entry);
    sc().replace(list);
    fillForm(null);
  });

  function openShortcuts(latex) {
    scReturn = document.activeElement;
    scBox.classList.add('open');
    renderShortcuts();
    fillForm(null, latex);
  }
  function closeShortcuts() {
    scBox.classList.remove('open');
    if (scReturn && document.body.contains(scReturn)) scReturn.focus();
  }
  if (window.shortcuts) window.shortcuts.onChange(function () { if (scBox.classList.contains('open')) renderShortcuts(); });
  document.getElementById('doc-shortcuts-btn').addEventListener('click', function () { openShortcuts(''); });
  scBox.querySelector('.close').addEventListener('click', closeShortcuts);
  scBox.addEventListener('mousedown', function (e) { if (e.target === scBox) closeShortcuts(); });

  // Right-clicking math offers to make a shortcut of the selection, or of
  // the whole line when nothing is selected.
  var contextMenu = document.getElementById('doc-context');
  var contextLatex = '';
  linesEl.addEventListener('contextmenu', function (e) {
    var math = e.target.closest && e.target.closest('.dmath, .dinl');
    if (!math) return;
    var root = math.querySelector('.mq-editable-field');
    var field = root && MQ(root);
    if (!field) return;
    e.preventDefault();
    var area = root.querySelector('textarea');
    var selected = area && area.value;
    contextLatex = selected || field.latex();
    if (!contextLatex) return;
    contextMenu.querySelector('button').textContent = selected ?
      'Make a shortcut from the selection…' : 'Make a shortcut from this line…';
    contextMenu.style.left = Math.min(e.clientX, window.innerWidth - 260) + 'px';
    contextMenu.style.top = Math.min(e.clientY, window.innerHeight - 40) + 'px';
    contextMenu.classList.add('open');
  });
  contextMenu.addEventListener('mousedown', function (e) {
    e.preventDefault();
    contextMenu.classList.remove('open');
    openShortcuts(contextLatex);
  });
  document.addEventListener('mousedown', function (e) {
    if (!contextMenu.contains(e.target)) contextMenu.classList.remove('open');
  });

  // ---- Copy as LaTeX or plain text -----------------------------------------

  var GREEK = 'alpha α beta β gamma γ delta δ epsilon ε varepsilon ϵ zeta ζ eta η theta θ vartheta ϑ iota ι kappa κ ' +
    'lambda λ mu μ nu ν xi ξ pi π varpi ϖ rho ρ varrho ϱ sigma σ varsigma ς tau τ upsilon υ phi ϕ varphi φ chi χ ' +
    'psi ψ omega ω Gamma Γ Delta Δ Theta Θ Lambda Λ Xi Ξ Pi Π Sigma Σ Upsilon Υ Phi Φ Psi Ψ Omega Ω digamma ϝ';
  var UNI = {
    forall: '∀', exists: '∃', nexists: '∄', in: '∈', isin: '∈', notin: '∉', ni: '∋', notni: '∌',
    subset: '⊂', subseteq: '⊆', subsetneq: '⊊', supset: '⊃', supseteq: '⊇', supsetneq: '⊋',
    nsubset: '⊄', nsubseteq: '⊈', nsupset: '⊅', nsupseteq: '⊉', cup: '∪', cap: '∩', bigcup: '⋃', bigcap: '⋂',
    setminus: '∖', varnothing: '∅', emptyset: '∅', neg: '¬', lnot: '¬', wedge: '∧', land: '∧', vee: '∨', lor: '∨',
    oplus: '⊕', veebar: '⊻', Rightarrow: '⇒', implies: '⇒', Leftarrow: '⇐', Leftrightarrow: '⇔', iff: '⇔',
    nRightarrow: '⇏', nLeftrightarrow: '⇎', to: '→', rightarrow: '→', leftarrow: '←', leftrightarrow: '↔',
    mapsto: '↦', top: '⊤', bot: '⊥', therefore: '∴', because: '∵', blacksquare: '∎', qed: '∎', QED: '∎', Box: '□',
    equiv: '≡', approx: '≈', sim: '∼', cong: '≅', ll: '≪', gg: '≫', circ: '∘', partial: '∂', nabla: '∇', mid: '∣',
    nmid: '∤', times: '×', cdot: '·', div: '÷', pm: '±', mp: '∓', le: '≤', leq: '≤', ge: '≥', geq: '≥', ne: '≠',
    neq: '≠', infty: '∞', aleph: 'ℵ', complement: '∁', triangleq: '≜', ldots: '…', cdots: '⋯', dots: '…',
    sum: '∑', prod: '∏', int: '∫', iint: '∬', iiint: '∭', oint: '∮', lfloor: '⌊', rfloor: '⌋', lceil: '⌈',
    rceil: '⌉', langle: '⟨', rangle: '⟩', degree: '°', prime: '′', hbar: 'ℏ', ell: 'ℓ',
    '{': '{', '}': '}', '|': '‖', '%': '%', '$': '$', '&': '&', '#': '#', '_': '_', ' ': ' ', ',': ' ', ';': ' ',
    ':': ' ', '!': '', quad: '  ', qquad: '    '
  };
  (function () {
    var g = GREEK.split(' ');
    for (var i = 0; i < g.length; i += 2) UNI[g[i]] = g[i + 1];
  })();
  var NAMED = /^(sin|cos|tan|sec|csc|cot|sinh|cosh|tanh|arcsin|arccos|arctan|ln|log|exp|lim|limsup|liminf|sup|inf|max|min|det|gcd|deg|dim|ker|arg|Pr)$/;
  var DOUBLE = { N: 'ℕ', Z: 'ℤ', Q: 'ℚ', R: 'ℝ', C: 'ℂ', P: 'ℙ', H: 'ℍ', A: '𝔸', I: '𝕀', O: '𝕆', F: '𝔽', E: '𝔼', K: '𝕂' };
  var SUP = { '0': '⁰', '1': '¹', '2': '²', '3': '³', '4': '⁴', '5': '⁵', '6': '⁶', '7': '⁷', '8': '⁸', '9': '⁹',
    '+': '⁺', '-': '⁻', '=': '⁼', '(': '⁽', ')': '⁾', n: 'ⁿ', i: 'ⁱ', c: 'ᶜ', '∘': '°', '′': '′', T: 'ᵀ', k: 'ᵏ', '*': '*' };
  var SUB = { '0': '₀', '1': '₁', '2': '₂', '3': '₃', '4': '₄', '5': '₅', '6': '₆', '7': '₇', '8': '₈', '9': '₉',
    '+': '₊', '-': '₋', '=': '₌', '(': '₍', ')': '₎', a: 'ₐ', e: 'ₑ', o: 'ₒ', x: 'ₓ', i: 'ᵢ', j: 'ⱼ', k: 'ₖ',
    n: 'ₙ', m: 'ₘ', p: 'ₚ', r: 'ᵣ', s: 'ₛ', t: 'ₜ', u: 'ᵤ', v: 'ᵥ', h: 'ₕ', l: 'ₗ' };

  // LaTeX math as plain text with Unicode symbols: ∀ε>0 ∃N∈ℕ, x², (a)/(b).
  function texToText(latex) {
    var s = piecewiseAs(String(latex || ''), 'text'), i = 0;
    function group() {
      while (s[i] === ' ') i++;
      if (s[i] === '{') {
        var depth = 1, start = ++i;
        while (i < s.length && depth) {
          if (s[i] === '\\') i++;
          else if (s[i] === '{') depth++;
          else if (s[i] === '}') depth--;
          i++;
        }
        return s.slice(start, i - 1);
      }
      if (s[i] === '\\') {
        var m = /^\\([a-zA-Z]+|.)/.exec(s.slice(i));
        i += m[0].length;
        return m[0];
      }
      return s[i++] || '';
    }
    function script(text, map, mark) {
      var chars = Array.from(text);
      if (chars.length && chars.every(function (c) { return map[c]; })) return chars.map(function (c) { return map[c]; }).join('');
      return mark + (chars.length > 1 ? '(' + text + ')' : text);
    }
    function wrap(t) { return /^[\w\u0370-\u03ff.]+$/.test(t) || /^\(.*\)$/.test(t) ? t : '(' + t + ')'; }
    var out = '';
    while (i < s.length) {
      var c = s[i];
      if (c === '\\') {
        var m = /^\\([a-zA-Z]+|.)/.exec(s.slice(i));
        var name = m ? m[1] : '';
        i += m ? m[0].length : 1;
        if (name === 'left' || name === 'right' || name === 'big' || name === 'Big') {
          while (s[i] === ' ') i++;
          if (s[i] === '.') { i++; continue; }
          if (s[i] === '\\') continue; // \left\{ and friends: the next command writes it.
          out += s[i++];
        } else if (name === 'frac' || name === 'dfrac' || name === 'tfrac') {
          var top = texToText(group()), bottom = texToText(group());
          out += wrap(top) + '/' + wrap(bottom);
        } else if (name === 'sqrt') {
          var index = '';
          if (s[i] === '[') { var close = s.indexOf(']', i); index = texToText(s.slice(i + 1, close)); i = close + 1; }
          out += (index ? script(index, SUP, '') : '') + '√' + wrap(texToText(group()));
        } else if (name === 'mathbb' || name === 'Bbb') {
          var letter = group();
          out += DOUBLE[letter] || letter;
        } else if (name === 'mathcal') {
          var l = group();
          out += l === 'P' ? '𝒫' : l;
        } else if (name === 'text' || name === 'textit' || name === 'textbf' || name === 'mathrm' ||
            name === 'mathbf' || name === 'mathit' || name === 'operatorname') {
          out += texToText(group());
        } else if (name === 'overline' || name === 'bar') {
          out += Array.from(texToText(group())).map(function (ch) { return ch + '\u0305'; }).join('');
        } else if (name === 'hat' || name === 'widehat' || name === 'vec') {
          var accent = name === 'vec' ? '\u20d7' : '\u0302';
          out += Array.from(texToText(group())).map(function (ch) { return ch + accent; }).join('');
        } else if (name === 'embed') {
          group();
        } else if (NAMED.test(name)) {
          out += name;
          var next = s.slice(i).replace(/^ +/, '');
          if (/^[a-zA-Z0-9\\]/.test(next) && !/^\\left/.test(next)) out += ' ';
        } else if (Object.prototype.hasOwnProperty.call(UNI, name)) {
          out += UNI[name];
        } else {
          out += name;
        }
      } else if (c === '^' || c === '_') {
        i++;
        var body = texToText(group());
        out += c === '^' ? script(body, SUP, '^') : script(body, SUB, '_');
      } else if (c === '{' || c === '}') {
        i++;
      } else if (c === ' ') {
        i++;
      } else if (c === '~') {
        out += ' ';
        i++;
      } else {
        out += c;
        i++;
      }
    }
    return out;
  }

  // Piecewise braces, {x<0:-x,x}, written as a textbook writes them:
  // \begin{cases} for LaTeX, or "{−x if x<0, x otherwise}" for plain text.
  // A brace whose pieces have no comparison before the colon is a set,
  // {x : x>0}, and stays as it is (as the editor shows it).
  function piecewiseParts(src) {
    var lines = [], cond = null, start = 0, depth = 0, nest = 0;
    var push = function (end) {
      lines.push({ cond: cond, val: src.slice(start, end).trim() });
      cond = null;
      start = end + 1;
    };
    for (var i = 0; i < src.length; i++) {
      var ch = src[i];
      if (ch === '\\') {
        var m = /^\\([a-zA-Z]+|[^a-zA-Z]?)/.exec(src.slice(i));
        if (m[1] === 'left' || m[1] === 'begin') nest++;
        else if (m[1] === 'right' || m[1] === 'end') nest--;
        i += m[0].length - 1;
      } else if (ch === '{') depth++;
      else if (ch === '}') depth--;
      else if (!depth && !nest && ch === ',') push(i);
      else if (!depth && !nest && ch === ':' && cond === null) {
        cond = src.slice(start, i).trim();
        start = i + 1;
      }
    }
    push(src.length);
    return lines;
  }
  var PIECEWISE_CONDITION = /[<>=]|\\(?:le|ge|leq|geq|ne|neq|lt|gt)(?![a-zA-Z])/;
  function piecewiseAs(latex, kind) {
    var s = String(latex || ''), out = '', i = 0;
    while (i < s.length) {
      var at = s.indexOf('\\left\\{', i);
      if (at < 0) { out += s.slice(i); break; }
      out += s.slice(i, at);
      // The matching \right, counting \left and \right in between.
      var j = at + 7, nest = 1, end = -1;
      while (j < s.length) {
        var m = /^\\(left|right)(?![a-zA-Z])/.exec(s.slice(j));
        if (m) {
          nest += m[1] === 'left' ? 1 : -1;
          if (!nest) { end = j; break; }
          j += m[0].length;
        } else j += s[j] === '\\' ? 2 : 1;
      }
      if (end < 0) { out += s.slice(at); break; }
      var close = /^\\right\\\}/.exec(s.slice(end));
      var inner = s.slice(at + 7, end);
      var lines = piecewiseParts(inner);
      var stacked = close && lines.some(function (l) { return l.cond !== null && PIECEWISE_CONDITION.test(l.cond); });
      if (!stacked) {
        out += '\\left\\{' + piecewiseAs(inner, kind);
        i = end;
        continue;
      }
      var parts = lines.map(function (l) {
        var val = piecewiseAs(l.val, kind), cond = l.cond === null ? null : piecewiseAs(l.cond, kind);
        if (kind === 'latex') return val + ', & ' + (cond === null ? '\\text{otherwise}' : '\\text{if } ' + cond);
        return val + (cond === null ? '~\\text{otherwise}' : '~\\text{if}~' + cond);
      });
      out += kind === 'latex' ? '\\begin{cases} ' + parts.join(' \\\\ ') + ' \\end{cases}' :
        '\\left\\{' + parts.join(',~') + '\\right\\}';
      i = end + close[0].length;
    }
    return out;
  }

  // MathQuill's LaTeX made to compile with amsmath and amssymb.
  function texForLatex(latex) {
    return piecewiseAs(String(latex || ''), 'latex')
      .replace(/\\embed\{[^}]*\}(\[[^\]]*\])?/g, '')
      .replace(/\\nsubset(?![a-z])/g, '\\not\\subset')
      .replace(/\\nsupset(?![a-z])/g, '\\not\\supset')
      .replace(/\\notni(?![a-z])/g, '\\not\\ni');
  }

  function textParts(text, math, plain) {
    return parseText(text || '').map(function (p) {
      if (p.math !== undefined) return math(p.math);
      if (p.ref) return '[' + p.ref + ']';
      return plain(p.text);
    }).join('');
  }

  var THEOREM_LIKE = { theorem: 1, lemma: 1, definition: 1, corollary: 1 };

  function documentAs(kind) {
    var doc = serialize();
    var out = [], count = 0, open = [];
    var latex = kind === 'latex';
    var escape = function (t) {
      return t.replace(/\\/g, '\\textbackslash{}').replace(/([#%&_{}$])/g, '\\$1')
        .replace(/~/g, '\\textasciitilde{}').replace(/\^/g, '\\textasciicircum{}');
    };
    var inline = function (t) {
      return latex ? textParts(t, function (m) { return '$' + texForLatex(m) + '$'; }, escape) :
        textParts(t, texToText, function (x) { return x; });
    };
    if (latex) {
      out.push('\\documentclass{article}', '\\usepackage{amsmath,amssymb,amsthm}',
        '\\newtheorem{theorem}{Theorem}', '\\newtheorem{lemma}[theorem]{Lemma}',
        '\\newtheorem{corollary}[theorem]{Corollary}', '\\theoremstyle{definition}',
        '\\newtheorem{definition}[theorem]{Definition}');
      if (doc.title) out.push('\\title{' + escape(doc.title) + '}', '\\date{}');
      out.push('\\begin{document}');
      if (doc.title) out.push('\\maketitle');
      out.push('');
    } else if (doc.title) {
      out.push(doc.title, Array.from(doc.title).map(function () { return '='; }).join(''), '');
    }
    doc.lines.forEach(function (l) {
      if (l.type === 'end') {
        var env = open.pop() || l.env;
        if (latex) out.push('\\end{' + env + '}', '');
        else if (env === 'proof') out.push('∎', '');
        else out.push('');
        return;
      }
      if (l.type === 'text' && l.env) {
        open.push(l.env);
        if (latex) { out.push('\\begin{' + l.env + '}' + (l.text ? ' ' + inline(l.text) : '')); return; }
        var label = ENV_NAMES[l.env] + (THEOREM_LIKE[l.env] ? ' ' + (++count) : '') + '.';
        out.push(label + (l.text ? ' ' + inline(l.text) : ''));
        return;
      }
      if (l.type === 'heading') {
        var h = inline(l.text);
        if (latex) out.push((l.level > 1 ? '\\subsection*{' : '\\section*{') + h + '}', '');
        else out.push(h, Array.from(h).map(function () { return l.level > 1 ? '-' : '='; }).join(''), '');
      } else if (l.type === 'text') {
        out.push(inline(l.text));
      } else if (l.type === 'math') {
        if (!l.latex) { out.push(''); return; }
        out.push(latex ? '\\[ ' + texForLatex(l.latex) + ' \\]' : '    ' + texToText(l.latex));
      } else if (l.type === 'graph') {
        out.push(latex ? '% (a graph: export the PDF to keep it)' : '[graph]');
      }
    });
    while (open.length) out.push(latex ? '\\end{' + open.pop() + '}' : '');
    if (latex) out.push('', '\\end{document}');
    return out.join('\n').replace(/\n{3,}/g, '\n\n').trim() + '\n';
  }

  function copyText(text) {
    var area = document.createElement('textarea');
    area.value = text;
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    var copied = false;
    try { copied = document.execCommand('copy'); } catch (err) { copied = false; }
    area.remove();
    return copied;
  }

  var copyMenu = document.getElementById('doc-copy-menu');
  var copyBtn = document.getElementById('doc-copy-btn');
  copyBtn.addEventListener('mousedown', function (e) {
    e.preventDefault();
    if (copyMenu.classList.contains('open')) { copyMenu.classList.remove('open'); return; }
    var r = copyBtn.getBoundingClientRect();
    copyMenu.style.left = Math.min(r.left, window.innerWidth - 230) + 'px';
    copyMenu.style.top = r.bottom + 4 + 'px';
    copyMenu.classList.add('open');
  });
  copyMenu.addEventListener('mousedown', function (e) {
    e.preventDefault();
    var b = e.target.closest('button');
    if (!b) return;
    copyMenu.classList.remove('open');
    var ok = copyText(documentAs(b.dataset.as));
    showStatus(ok ? (b.dataset.as === 'latex' ? 'Copied as LaTeX' : 'Copied as text') : 'Could not copy', !ok);
  });
  document.addEventListener('mousedown', function (e) {
    if (!copyMenu.contains(e.target) && e.target !== copyBtn) copyMenu.classList.remove('open');
  });

  // ---- PDF export ----------------------------------------------------------

  // The engine has WebView2 print this page with its print styles (doc.css,
  // @media print): only the title and the lines, without the app around them.
  var pdfBox = document.getElementById('doc-pdf');
  var pdfName = document.getElementById('pdf-name');
  var pdfPage = document.getElementById('pdf-page');
  var pdfHeader = document.getElementById('pdf-header');
  var pdfBreaks = document.getElementById('pdf-breaks');
  var pdfOpen = document.getElementById('pdf-open');
  var pdfPrefs = {};
  var pdfBusy = false;

  function showPdfPrefs(prefs) {
    pdfPrefs = prefs && typeof prefs === 'object' ? prefs : {};
    pdfName.value = pdfPrefs.name || '';
    pdfPage.value = pdfPrefs.page === 'a4' ? 'a4' : 'letter';
    pdfHeader.checked = pdfPrefs.header !== false;
    pdfBreaks.checked = !!pdfPrefs.breaks;
    pdfOpen.checked = pdfPrefs.open !== false;
  }

  function openPdf() {
    if (pdfBusy) return;
    showPdfPrefs(pdfPrefs);
    pdfBox.classList.add('open');
    (pdfName.value ? pdfBox.querySelector('.go') : pdfName).focus();
  }
  function closePdf() { pdfBox.classList.remove('open'); }

  // Marks the lines for print: empty ones are left out, and Problem
  // headings after the first can start a page.
  function preparePrint(breaks) {
    if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
    lines.forEach(function (l) { l.el.classList.remove('focused'); });
    var seenProblem = false;
    lines.forEach(function (l) {
      l.el.classList.toggle('print-empty', isEmpty(l));
      var problem = l.kind === 'heading' && /^problem\b/i.test(lineText(l));
      l.el.classList.toggle('page-break', breaks && problem && seenProblem);
      if (problem) seenProblem = true;
    });
    document.body.classList.toggle('print-untitled', !titleEl.value.trim());
  }

  function exportPdf() {
    var options = {
      name: pdfName.value.trim(),
      page: pdfPage.value,
      header: pdfHeader.checked,
      breaks: pdfBreaks.checked,
      open: pdfOpen.checked
    };
    pdfPrefs = options;
    closePdf();
    flush();
    layout();
    preparePrint(options.breaks);
    pdfBusy = true;
    showStatus('Saving PDF…');
    send({ type: 'exportPdf', title: titleEl.value || 'Untitled', options: options });
  }

  pdfBox.querySelector('.go').addEventListener('click', exportPdf);
  pdfBox.querySelector('.cancel').addEventListener('click', closePdf);
  pdfBox.querySelector('.close').addEventListener('click', closePdf);
  pdfBox.addEventListener('mousedown', function (e) { if (e.target === pdfBox) closePdf(); });
  pdfBox.addEventListener('keydown', function (e) {
    if (e.key === 'Enter') { e.preventDefault(); exportPdf(); }
  });
  document.getElementById('doc-pdf-btn').addEventListener('click', openPdf);

  function pdfDone(result) {
    pdfBusy = false;
    lines.forEach(function (l) { l.el.classList.remove('print-empty', 'page-break'); });
    if (result.error) showStatus(result.error, true);
    else if (result.path) showStatus('Saved ' + String(result.path).split(/[\\/]/).pop());
    else showStatus('');
    focusLine(Math.min(lastFocus, lines.length - 1), 'end');
  }

  // ---- Called by Rust through evaluate_script ------------------------------

  window.doc = {
    show: show,
    // Saves typing that hasn't been saved yet, as before a restart.
    flush: flush,
    graphRendered: graphRendered,
    graphEdited: graphEdited,
    init: function (info) {
      if (info.complex && typeof info.complex.letters === 'string') {
        window.complexDefaultValue = info.complex;
        if (window.showComplexDefault) window.showComplexDefault();
      }
      library.folder = info.library || '';
      root.querySelector('.side-foot .folder').textContent = library.folder;
      root.querySelector('.side-foot .folder').title = library.folder;
      if (info.opened && info.opened.doc && !dirty) {
        path = info.opened.path;
        build(info.opened.doc);
        forgetHistory();
      }
      if (window.shortcuts) window.shortcuts.set(info.shortcuts);
      showPdfPrefs(info.pdf);
      if (info.view === 'doc') show(true);
    },
    load: function (opened) {
      path = opened.path;
      dirty = false;
      clearTimeout(saveTimer);
      saveTimer = null;
      build(opened.doc);
      forgetHistory();
      showStatus('');
      renderLibrary();
      if (visible()) focusLine(0, 'start');
    },
    saved: function (info) {
      saving = false;
      path = info.path;
      showStatus('Saved');
      renderLibrary();
      if (saveAgain) {
        saveAgain = false;
        dirty = true;
        save();
      }
    },
    library: function (info) {
      library = info;
      root.querySelector('.side-foot .folder').textContent = info.folder;
      root.querySelector('.side-foot .folder').title = info.folder;
      renderLibrary();
    },
    deleted: deleted,
    error: function (message) {
      saving = false;
      showStatus(message, true);
    },
    evaluated: evaluated,
    solved: solved,
    checked: checked,
    fixed: fixed,
    // For the Daily problems page: which file is open, its library, and
    // problems added at the bottom (one step of undo).
    currentPath: function () { return path; },
    libraryItems: function () { return library.items.slice(); },
    flush: flush,
    appendLines: function (added) {
      var d = serialize();
      while (d.lines.length > 1 && d.lines[d.lines.length - 1].type === 'math' &&
        !d.lines[d.lines.length - 1].latex) d.lines.pop();
      if (d.lines.length === 1 && d.lines[0].type === 'math' && !d.lines[0].latex) d.lines = [];
      d.lines = d.lines.concat(added);
      build(d);
      changed();
    },
    // For tests: the document as it would be saved.
    serialize: serialize,
    documentAs: documentAs,
    texToText: texToText,
    stepLines: stepLines,
    pdfDone: pdfDone,
    // For tests: lay the page out as the PDF export does.
    preparePrint: preparePrint,
    openShortcuts: openShortcuts
  };

  build({ title: '', lines: [] });
  forgetHistory();
  renderLibrary();
  send({ type: 'docInit' });
})();
