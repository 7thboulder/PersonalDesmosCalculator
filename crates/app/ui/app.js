// Expression list: one MathQuill field per row, set up the way Desmos
// configures it. Every change sends all rows to the Rust engine, which
// replies with what each row means (curve, value, slider, error).
(function () {
  'use strict';

  // Solve's complex letters as last chosen in any graph or document: what a
  // new one starts with (z and w at first). The document side's init
  // brings the remembered choice.
  window.complexDefaultValue = null;
  window.complexDefault = function () {
    var c = window.complexDefaultValue;
    if (c && typeof c.letters === 'string') return { letters: c.letters, all: !!c.all };
    return { letters: 'z, w', all: false };
  };
  window.rememberComplex = function (c) {
    window.complexDefaultValue = { letters: c.letters, all: !!c.all };
    if (window.ipc) window.ipc.postMessage(JSON.stringify({ type: 'complexDefault', value: window.complexDefaultValue }));
  };

  var MQ = MathQuill.getInterface(2);
  var COLORS = ['#c74440', '#2d70b3', '#388c46', '#6042a6', '#fa7e19', '#000000'];
  var DEFAULT_WIDTH = 2.5;
  var DEFAULT_POINT_SIZE = 9;
  // Seconds for a playing slider to cross its whole range once.
  var PLAY_SECONDS = 8;
  var LONG_PRESS_MS = 450;
  var nextColor = 0;
  var nextId = 1;
  var rows = [];
  var list = document.getElementById('list');

  // MathQuill sizes brackets, roots and |..| from the height of what they
  // hold, measured when the math is typeset. Math typeset before it is on
  // the page, or while its view is hidden, measures nothing and keeps
  // small brackets sitting high. So math is sized again the first time it
  // shows, and all of it when the view changes.
  //
  // Typing adds nodes on every key, and the page holds a couple of thousand
  // typeset formulas (the reference panel alone has most of them), so a
  // key only sizes math in what it changed. Everything else is looked over
  // once typing pauses, for math that has come into view some other way.
  var sizedMath = new WeakSet();
  var sizeFrame = 0;
  var sizeRoots = [];
  var sweepTimer = 0;
  var SWEEP_MS = 400;
  function sizeOne(all, el) {
    if (!all && sizedMath.has(el)) return;
    if (!el.getClientRects().length) return; // hidden: try when it shows
    var api = MQ(el);
    if (!api) return;
    // Not api.reflow(): on a field that also runs its edit handler,
    // which would mark a document edited. resize() measures every bracket
    // before resizing any, so a long list sizes in one layout.
    api.resize();
    sizedMath.add(el);
  }
  function sizeMath(all) {
    document.querySelectorAll('.mq-math-mode').forEach(function (el) { sizeOne(all, el); });
  }
  // Math in or around the nodes that changed: new math, math a shown
  // dialog holds, and the formula that new nodes were typed into.
  function sizeMathIn(roots) {
    var seen = new Set();
    roots.forEach(function (root) {
      if (!root.isConnected) return;
      var outer = root.closest('.mq-math-mode');
      if (outer && !seen.has(outer)) { seen.add(outer); sizeOne(false, outer); }
      root.querySelectorAll('.mq-math-mode').forEach(function (el) {
        if (seen.has(el)) return;
        seen.add(el);
        sizeOne(false, el);
      });
    });
  }
  function scheduleSweep() {
    clearTimeout(sweepTimer);
    sweepTimer = setTimeout(function () {
      var idle = window.requestIdleCallback || function (f) { return setTimeout(f, 0); };
      idle(function () { sizeMath(false); });
    }, SWEEP_MS);
  }
  function scheduleSizeMath(all, roots) {
    if (all) sizeMath.all = true;
    if (roots) Array.prototype.push.apply(sizeRoots, roots);
    if (sizeFrame) return;
    sizeFrame = requestAnimationFrame(function () {
      sizeFrame = 0;
      var every = !!sizeMath.all;
      var changed = sizeRoots;
      sizeMath.all = false;
      sizeRoots = [];
      if (every) sizeMath(true);
      else {
        sizeMathIn(changed);
        scheduleSweep();
      }
    });
  }
  new MutationObserver(function (records) {
    // New math, or a dialog shown. MathQuill's blinking cursor only
    // toggles a class, which is not watched here.
    var roots = [];
    records.forEach(function (r) {
      if (r.type === 'attributes') roots.push(r.target);
      else Array.prototype.forEach.call(r.addedNodes, function (n) {
        if (n.nodeType === 1) roots.push(n);
      });
    });
    if (roots.length) scheduleSizeMath(false, roots);
  }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['hidden'] });
  new MutationObserver(function () { scheduleSizeMath(true); })
    .observe(document.body, { attributes: true, attributeFilter: ['class'] });

  // The Greek letters typing turns into symbols, as in Desmos. Desmos has
  // no capitals that look like Latin ones (A, B, E, ...).
  var GREEK_LETTERS = 'alpha beta gamma delta epsilon zeta eta theta iota kappa lambda ' +
    'mu nu xi rho sigma upsilon phi chi psi omega ' +
    'Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega';

  // Older files (and Desmos graphs) may hold abs(x), floor(x) or ceil(x);
  // they open as |x|, ⌊x⌋ and ⌈x⌉, as typing them gives.
  var BRACKETED = [
    ['\\operatorname{abs}\\left(', '\\left|', '\\right|'],
    ['\\operatorname{floor}\\left(', '\\left\\lfloor ', '\\right\\rfloor '],
    ['\\operatorname{ceil}\\left(', '\\left\\lceil ', '\\right\\rceil ']
  ];
  function absBars(latex) {
    BRACKETED.forEach(function (b) {
      var open = b[0];
      var at = latex.indexOf(open);
      while (at >= 0) {
        var i = at + open.length, depth = 1;
        while (i < latex.length && depth > 0) {
          if (latex.startsWith('\\left', i)) { depth++; i += 5; } else if (latex.startsWith('\\right', i)) { depth--; i += 6; } else i++;
        }
        if (depth > 0 || latex[i] !== ')') break;
        latex = latex.slice(0, at) + b[1] + latex.slice(at + open.length, i - 6) + b[2] + latex.slice(i + 1);
        at = latex.indexOf(open);
      }
    });
    return latex;
  }

  // Options matching how Desmos's editor behaves when typing.
  var MATH_OPTIONS = {
    spaceBehavesLikeTab: false,
    leftRightIntoCmdGoes: 'up',
    restrictMismatchedBrackets: true,
    sumStartsWithNEquals: true,
    supSubsRequireOperand: true,
    charsThatBreakOutOfSupSub: '+-=<>',
    autoSubscriptNumerals: true,
    // Every Greek letter Desmos spells out, so typing omega gives ω, and
    // matrix for a matrix in place.
    // Typing abs makes |x| bars, as in Desmos, and floor and ceil make ⌊x⌋
    // and ⌈x⌉; partial gives ∂ and nabla ∇. Typed after a letter, hat,
    // bar and vec make that letter n̂, x̄ or v⃗, one character (z̄ is the
    // conjugate); typed first, they go over what is typed next. Typing
    // and / or joins restrictions, as in Desmos: {0≤x≤2π and y≥0}.
    autoCommands: 'sqrt sum prod int oint iint oiint langle cross nthroot infinity infty pi tau matrix abs floor ceil partial nabla hat bar vec ' + GREEK_LETTERS,
    autoOperatorNames: 'sin cos tan sec csc cot arcsin arccos arctan arcsec arccsc arccot ' +
      'sinh cosh tanh sech csch coth arcsinh arccosh arctanh ' +
      'ln log exp min max round sign sgn mod mean median total length ' +
      'gcd lcm nCr nPr for with of and or rgb hsv cdf pdf signum polygon join sort unique distance midpoint real imag conj arg Re Im Arg Log Res ' +
      'det inv transpose rref trace rank eigenvalues eigenvectors identity ' +
      'mandelbrot julia cobweb bifurcation lyapunov orbit lim ' +
      // Geometry, as desmos.com/geometry names its functions.
      'segment line ray vector circle arc angle directedangle parallel perpendicular ' +
      'anglebisector intersection glider area perimeter vertices segments angles ' +
      'directedangles radius center reflect rotate translate dilate coterminal supplement ' +
      // Statistics, as in Desmos, and the tests and distributions beyond it.
      'stdev stddev stdevp stddevp var variance varp mad count cov covp corr spearman ' +
      'quantile quartile stats random shuffle freq histogram dotplot boxplot ' +
      'ttest ittest tscore ztest proptest twoproptest chisqgof chisqtest ' +
      'tinterval ittinterval zinterval propinterval twopropinterval ' +
      'normaldist tdist binomialdist poissondist uniformdist chisqdist fdist expdist geodist ' +
      'gammadist betadist pdf cdf ' +
      // Special functions, beyond Desmos. Γ, ψ, ζ, B, W, K, E, F, Π, the
      // Bessel J_n, Y_n, I_n, K_n, Struve H_n, L_n, Legendre P_n and
      // Chebyshev T_n, U_n, the delta δ, step H, Fresnel S, C and the
      // incomplete Γ(s,x), γ(s,x) are letters, so they need no name here;
      // sn, cn, dn are the Jacobi elliptic functions.
      'erf erfc erfi Si Ci Ei li Li Ai Bi sn cn dn div curl proj comp grad ' +
      'sinc rect tri hermite laguerre ' +
      // Calculus tools; epsilondelta types as ε then δ, which the engine joins.
      'taylor riemann secant newton revolve ' +
      // Curves through a list of points.
      'spline curvefit ' +
      // Moves for 3D fractals: the Mandelbox's folds, quaternion powers.
      'boxfold spherefold qpow ' +
      // More of Desmos's names: repeat (freq), inverse cdf, the z
      // proportion test, 3D spheres and triangles, and the OK colour spaces.
      'repeat inversecdf zproptest sphere triangle okhsv oklab oklch'
  };

  // Whether a subscript block is the one under lim, as in lim_{x→0}.
  function limSub(block) {
    var supsub = block.parentElement;
    if (!supsub || !supsub.classList.contains('mq-supsub')) return false;
    var word = '';
    for (var n = supsub.previousElementSibling; n && word.length < 3 &&
        n.classList.contains('mq-operator-name'); n = n.previousElementSibling) {
      word = n.textContent + word;
    }
    return word === 'lim';
  }

  // Desmos subscripts hold only letters and digits, so typing anything else
  // at the end of one, like = or a comma, steps out of it first: t_rack=2
  // types as t_{rack}=2. MathQuill only does this for superscripts.
  // A bracket typed straight after _ stays in, so H_(2n-1) puts the whole
  // expression in the subscript.
  document.addEventListener('keydown', function (e) {
    if (e.key.length !== 1 || /[A-Za-z0-9_]/.test(e.key) || e.ctrlKey || e.metaKey || e.altKey) return;
    var root = e.target.closest && e.target.closest('.mq-editable-field');
    var cursor = root && root.querySelector('.mq-cursor');
    // floor(x) and ceil(x) typed out of habit: the ( is already there as
    // ⌊ or ⌈, and ) at the end steps out past ⌋ or ⌉.
    var opener = cursor && cursor.parentElement && cursor.parentElement.previousElementSibling;
    if (opener && /^[\u230a\u2308]$/.test(opener.textContent.trim()) && !cursor.nextElementSibling &&
        (e.key === '(' && !cursor.previousElementSibling || e.key === ')' && cursor.previousElementSibling)) {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === ')') { var out = MQ(root); if (out) out.keystroke('Right'); }
      return;
    }
    // Typing -> makes the action arrow, as in Desmos.
    var before = cursor && cursor.previousElementSibling;
    if (e.key === '>' && before && /^[-\u2212]$/.test(before.textContent.trim())) {
      var mf = MQ(root);
      if (mf) {
        e.preventDefault();
        e.stopPropagation();
        mf.keystroke('Backspace');
        mf.cmd('\\to');
        return;
      }
    }
    if (!cursor) return;
    var block = cursor.parentElement;
    // An integral's bounds take any expression, as in Desmos, but MathQuill
    // keeps them in a subscript and superscript, which + - = < > leave.
    // Writing the character puts it in the bound instead.
    // Anything else, like ; or a comma, stays in the bound too.
    var inBound = block.closest('.mq-int') && (block.classList.contains('mq-sub') ||
        block.classList.contains('mq-sup-inner'));
    if (inBound && '+-=<>'.indexOf(e.key) >= 0) {
      var bound = MQ(root);
      if (bound) {
        e.preventDefault();
        e.stopPropagation();
        bound.write(e.key);
      }
      return;
    }
    if (inBound) return;
    if (cursor.nextElementSibling || !block.classList.contains('mq-sub')) return;
    // A limit's subscript holds all of x→0⁺ (^ then + or - gives the side).
    if (limSub(block)) return;
    if (e.key === '(' && !cursor.previousElementSibling) return;
    var field = MQ(root);
    if (field) field.keystroke('Right');
  }, true);

  // In a graph row a space is never kept as a gap in the math, as in
  // Desmos: at the end of an exponent or subscript it steps out (x^2 +1 types
  // as x²+1), and anywhere else it is dropped. Text in quotes keeps it.
  document.addEventListener('keydown', function (e) {
    if (e.key !== ' ' || e.ctrlKey || e.metaKey || e.altKey) return;
    var root = e.target.closest && e.target.closest('#list .row .math .mq-editable-field');
    var cursor = root && root.querySelector('.mq-cursor');
    if (!cursor) return;
    var block = cursor.parentElement;
    if (block.closest('.mq-text-mode')) return;
    e.preventDefault();
    e.stopPropagation();
    var inSupSub = block.classList.contains('mq-sub') || block.classList.contains('mq-sup') ||
        block.classList.contains('mq-sup-inner');
    if (inSupSub && !cursor.nextElementSibling && !limSub(block)) {
      var field = MQ(root);
      if (field) field.keystroke('Right');
    }
  }, true);

  // A hat goes over one letter, so once it has one, the next key steps out
  // of it first: hat k+1 types as k̂+1 and hat k_1 as k̂₁. A letter that
  // could still spell a Greek name, as in hat theta, stays under the hat.
  document.addEventListener('keydown', function (e) {
    if (e.key.length !== 1 || e.ctrlKey || e.metaKey || e.altKey) return;
    var root = e.target.closest && e.target.closest('.mq-editable-field');
    var cursor = root && root.querySelector('.mq-cursor');
    var block = cursor && cursor.parentElement;
    if (!block || !block.classList.contains('mq-hat-stem')) return;
    if (cursor.nextElementSibling || !cursor.previousElementSibling) return;
    // The cursor itself holds a zero-width space.
    var typed = block.textContent.replace(/​/g, '');
    if (/[A-Za-z]/.test(e.key)) {
      var word = typed + e.key;
      if ((GREEK_LETTERS + ' pi tau').split(' ').some(function (g) { return g.indexOf(word) === 0; })) return;
    }
    var field = MQ(root);
    if (field) field.keystroke('Right');
  }, true);

  // Typing cbrt makes a cube root ∛ with the cursor under it, as in Desmos.
  document.addEventListener('keydown', function (e) {
    if (e.key !== 't' || e.ctrlKey || e.metaKey || e.altKey) return;
    var root = e.target.closest && e.target.closest('.mq-editable-field');
    var cursor = root && root.querySelector('.mq-cursor');
    if (!cursor || cursor.parentElement.closest('.mq-text-mode')) return;
    var typed = '';
    for (var n = cursor.previousElementSibling; n && typed.length < 3; n = n.previousElementSibling) {
      if (n.tagName !== 'VAR' || n.classList.contains('mq-operator-name')) break;
      typed = n.textContent + typed;
    }
    if (typed !== 'cbr') return;
    var field = MQ(root);
    if (!field) return;
    e.preventDefault();
    e.stopPropagation();
    for (var i = 0; i < 3; i++) field.keystroke('Backspace');
    field.cmd('\\nthroot');
    field.typedText('3');
    field.keystroke('Right');
  }, true);

  // MathQuill turns the psi inside epsilon and upsilon into ψ before the
  // whole word is typed. Writing that i as a plain letter skips the
  // shortcut, so finishing the word still gives ε or υ.
  document.addEventListener('keydown', function (e) {
    if (e.key !== 'i' || e.ctrlKey || e.metaKey || e.altKey) return;
    var root = e.target.closest && e.target.closest('.mq-editable-field');
    var cursor = root && root.querySelector('.mq-cursor');
    if (!cursor) return;
    var typed = '';
    for (var n = cursor.previousElementSibling; n && typed.length < 3; n = n.previousElementSibling) {
      if (n.tagName !== 'VAR' || n.classList.contains('mq-operator-name')) break;
      typed = n.textContent + typed;
    }
    if (typed !== 'eps' && typed !== 'ups') return;
    var field = MQ(root);
    if (!field) return;
    e.preventDefault();
    e.stopPropagation();
    field.write('i');
  }, true);

  // A Greek keyboard types the character itself. The field writes the
  // letter's command instead, the same as typing its name. Pasted Greek
  // stays as characters, which the engine reads as the same letters.
  var GREEK_KEYS = {
    'α': 'alpha', 'β': 'beta', 'γ': 'gamma', 'δ': 'delta', 'ε': 'epsilon', 'ζ': 'zeta',
    'η': 'eta', 'θ': 'theta', 'ι': 'iota', 'κ': 'kappa', 'λ': 'lambda', 'μ': 'mu',
    'ν': 'nu', 'ξ': 'xi', 'π': 'pi', 'ρ': 'rho', 'σ': 'sigma', 'ς': 'sigma', 'τ': 'tau',
    'υ': 'upsilon', 'φ': 'phi', 'χ': 'chi', 'ψ': 'psi', 'ω': 'omega', 'Γ': 'Gamma',
    'Δ': 'Delta', 'Θ': 'Theta', 'Λ': 'Lambda', 'Ξ': 'Xi', 'Π': 'Pi', 'Σ': 'Sigma',
    'Υ': 'Upsilon', 'Φ': 'Phi', 'Ψ': 'Psi', 'Ω': 'Omega'
  };
  document.addEventListener('beforeinput', function (e) {
    var name = e.inputType === 'insertText' && GREEK_KEYS[e.data];
    if (!name) return;
    var root = e.target.closest && e.target.closest('.mq-editable-field');
    var field = root && MQ(root);
    if (!field) return;
    e.preventDefault();
    e.stopPropagation();
    field.cmd('\\' + name);
  }, true);

  function send(message) {
    if (window.ipc && window.ipc.postMessage) {
      window.ipc.postMessage(JSON.stringify(message));
    }
  }

  // The style settings rows and table columns share.
  function styleOf(t) {
    return {
      color: t.color, hidden: t.hidden, style: t.style, width: t.width,
      opacity: t.opacity, pointStyle: t.pointStyle, pointSize: t.pointSize,
      dots: t.dots, connect: t.connect, fillOpacity: t.fillOpacity, complex: t.complex,
      fractal: t.fractalStyle || undefined,
      field: t.vfield || undefined, slice: t.sliceAt || undefined, tool: t.toolOptions || undefined,
      label: t.label || undefined, showLabel: t.showLabel || undefined, dragMode: t.dragMode || undefined,
      labelSize: t.labelSize || undefined, labelPlace: t.labelPlace || undefined,
      hidePoint: t.hidePoint || undefined,
      colorLatex: t.colorLatex || undefined
    };
  }

  // Set while a saved graph is being loaded, so rows are sent once at the end.
  var loading = false;

  // As in Desmos, the list always ends in an empty expression row, ready to
  // type into.
  function keepEmptyLastRow() {
    var last = rows[rows.length - 1];
    if (last && !last.kind && last.field.latex() === '' && !last.inFolder) return;
    var row = addRow('', rows.length);
    row.inFolder = false;
    renumber();
  }

  function sendRows() {
    if (loading) return;
    keepEmptyLastRow();
    var folder = null;
    var sent = rows.map(function (r) {
        var out = sentRow(r);
        if (r.kind === 'folder') folder = r;
        else if (!r.inFolder) folder = null;
        if (r.inFolder && folder) {
          out.inFolder = true;
          // A hidden folder hides everything in it, without changing the
          // rows' own settings.
          if (folder.hidden) out.folderHidden = true;
        }
        return out;
      });
    finishSend(sent);
  }

  function sentRow(r) {
        if (r.kind === 'folder') {
          return { id: r.id, latex: '', folder: { title: r.title.value, collapsed: !!r.collapsed }, hidden: !!r.hidden || undefined };
        }
        if (r.kind === 'note') return { id: r.id, latex: '', note: r.text.value };
        if (r.kind === 'script') return window.scriptRows.saved(r);
        if (r.kind === 'physics') return window.physicsRows.saved(r);
        if (r.kind === 'matrix') {
          return Object.assign(styleOf(r), {
            id: r.id, latex: r.field.latex(),
            matrix: r.cells.map(function (line) { return line.map(function (f) { return f.latex(); }); }),
            transform: transformOf(r)
          });
        }
        if (r.kind === 'table') {
          return {
            id: r.id, latex: '',
            table: r.columns.map(function (c) {
              return Object.assign(styleOf(c), {
                header: c.field.latex(),
                cells: c.cells.map(function (f) { return f.latex(); })
              });
            })
          };
        }
        return Object.assign(styleOf(r), {
          id: r.id, latex: r.field.latex(), domain: r.domain, slider: r.slider,
          transform: transformOf(r),
          seeds: r.seeds, derivs: r.derivs,
          sim: r.sim || undefined,
          axes: r.axes || undefined,
          start: r.start[0] || r.start[1] ? r.start : undefined,
          section: r.section || undefined,
          stats: statsSent(r),
          // Made by the Python script above; the next run replaces it.
          generated: r.generated || undefined
        });
  }

  function finishSend(sent) {
    // The ticker goes first, as a hidden row the engine analyzes like any
    // other; `ticker` marks it for saving and loading.
    if (ticker) {
      sent.unshift({
        id: ticker.id, latex: ticker.field.latex(), hidden: true,
        ticker: { step: ticker.step.latex(), playing: ticker.playing }
      });
    }
    if (ticker) ticker.waiting = true;
    send({ type: 'rows', rows: sent });
    remember(sent);
    if (window.scriptRows) window.scriptRows.rowsChanged();
  }

  // ---- Undo and redo -------------------------------------------------------

  // Every state the rows have been in, as loadRows takes them, oldest first.
  // Changes in quick succession (typing a word, dragging a slider, a playing
  // ticker) make one step, as in Desmos.
  var history = [];
  var historyAt = -1;
  var lastChange = 0;
  var restoring = false;
  var MERGE_MS = 800;

  function snapshot(sent) {
    return JSON.stringify(sent.map(function (r) {
      var c = Object.assign({}, r);
      delete c.id;
      if (c.ticker) c.ticker = { step: c.ticker.step, playing: false };
      // Play and pause aren't steps to undo.
      if (c.sim) c.sim = Object.assign({}, c.sim, { playing: false });
      return c;
    }));
  }

  function remember(sent) {
    if (restoring) return;
    var state = snapshot(sent);
    if (history[historyAt] === state) return;
    var now = Date.now();
    history.length = historyAt + 1;
    // A change soon after the last one joins its step, unless that step is
    // the starting state.
    if (historyAt > 0 && now - lastChange < MERGE_MS) history[historyAt] = state;
    else history.push(state);
    historyAt = history.length - 1;
    lastChange = now;
    showUndoState();
  }

  function forgetHistory() {
    history = [];
    historyAt = -1;
  }

  function undoTo(at) {
    if (at < 0 || at >= history.length || at === historyAt) return;
    var focused = activeIndex();
    var before = historyAt >= 0 ? JSON.parse(history[historyAt]) : [];
    historyAt = at;
    restoring = true;
    var after = JSON.parse(history[at]);
    // Only some rows' text changed (the usual undo): change just those,
    // rather than building every row again, which is slow for big rows.
    if (!quickRestore(before, after)) loadRows(after);
    restoring = false;
    // The next change starts a new step.
    lastChange = 0;
    if (focused >= 0) focusRow(Math.min(focused, rows.length - 1));
    showUndoState();
  }

  function quickRestore(before, after) {
    if (before.length !== after.length || before.length !== rows.length) return false;
    var changes = [];
    for (var i = 0; i < after.length; i++) {
      var a = before[i], b = after[i];
      if (JSON.stringify(a) === JSON.stringify(b)) continue;
      var r = rows[i];
      if (a.ticker || b.ticker || !r || r.kind || !r.field) return false;
      var a2 = Object.assign({}, a, { latex: '' }), b2 = Object.assign({}, b, { latex: '' });
      if (JSON.stringify(a2) !== JSON.stringify(b2)) return false;
      if (r.field.latex() !== (a.latex || '')) return false;
      changes.push([r, b.latex || '']);
    }
    changes.forEach(function (c) { c[0].field.latex(c[1]); });
    sendRows();
    return true;
  }

  function undo() { undoTo(historyAt - 1); }
  function redo() { undoTo(historyAt + 1); }

  var undoButton = document.getElementById('undo');
  var redoButton = document.getElementById('redo');
  function showUndoState() {
    undoButton.disabled = historyAt <= 0;
    redoButton.disabled = historyAt >= history.length - 1;
  }
  undoButton.addEventListener('click', undo);
  redoButton.addEventListener('click', redo);
  // Ctrl+Z undoes, Ctrl+Y or Ctrl+Shift+Z redoes, wherever the focus is.
  document.addEventListener('keydown', function (e) {
    if (document.body.classList.contains('doc-view')) return;
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    var k = e.key.toLowerCase();
    if (k !== 'z' && k !== 'y') return;
    e.preventDefault();
    e.stopPropagation();
    if (k === 'y' || e.shiftKey) redo(); else undo();
  }, true);

  function indexOf(row) { return rows.indexOf(row); }

  function renumber() {
    rows.forEach(function (r, i) { r.indexEl.textContent = String(i + 1); });
    layoutFolders();
  }

  // ---- Folders -------------------------------------------------------------

  // A folder holds the rows marked inFolder right below it, as Desmos's
  // folders hold the rows that follow them. A new row (inFolder not yet
  // set) joins the folder of the row above it.
  function layoutFolders() {
    var folder = null;
    rows.forEach(function (r, i) {
      if (r.kind === 'folder') {
        folder = r;
        r.el.classList.toggle('collapsed', !!r.collapsed);
        r.el.classList.toggle('folder-hidden', !!r.hidden);
        return;
      }
      if (r.inFolder === undefined) {
        var above = rows[i - 1];
        r.inFolder = !!(folder && above && ((above === folder && !folder.collapsed) || above.inFolder));
      }
      if (!folder) r.inFolder = false;
      if (!r.inFolder) folder = null;
      r.el.classList.toggle('in-folder', !!r.inFolder);
      r.el.classList.toggle('folded-away', !!(r.inFolder && folder && folder.collapsed));
    });
  }

  // The rows in a folder, in order.
  function folderMembers(folder) {
    var out = [];
    for (var i = indexOf(folder) + 1; i < rows.length && rows[i].inFolder; i++) out.push(rows[i]);
    return out;
  }

  function addFolder(at, title, saved) {
    var el = document.createElement('div');
    el.className = 'row folder-row';
    el.innerHTML =
      '<div class="tab"><span class="index"></span>' +
      '<button class="folder-eye" title="Show or hide everything in the folder"></button></div>' +
      '<div class="body"><button class="folder-toggle" title="Open or close the folder"></button>' +
      '<span class="folder-icon">&#x1F4C1;</span>' +
      '<input class="folder-title" placeholder="Folder" spellcheck="false"></div>' +
      '<button class="remove" title="Delete the folder (what was in it stays)">&#x2715;</button>';
    var folder = {
      kind: 'folder',
      id: nextId++,
      el: el,
      indexEl: el.querySelector('.index'),
      title: el.querySelector('.folder-title'),
      collapsed: !!(saved && saved.collapsed),
      hidden: !!(saved && saved.hidden),
      inFolder: false
    };
    folder.title.value = title || '';
    var target = rows[at];
    if (target) list.insertBefore(el, target.el); else list.appendChild(el);
    rows.splice(at, 0, folder);
    folder.title.addEventListener('input', function () { sendRows(); });
    folder.title.addEventListener('keydown', function (e) {
      var i = indexOf(folder);
      if (e.key === 'Enter') {
        e.preventDefault();
        // Enter starts the folder's first row.
        if (folder.collapsed) { folder.collapsed = false; }
        var r = addRow('', i + 1);
        r.inFolder = true;
        renumber();
        r.field.focus();
        sendRows();
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        focusRow(i - 1, true, true);
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        var below = folder.collapsed ? i + folderMembers(folder).length + 1 : i + 1;
        if (below >= rows.length) addRow('', rows.length).field.focus(); else focusRow(below, false);
      } else if (e.key === 'Backspace' && folder.title.value === '' && folderMembers(folder).length === 0) {
        e.preventDefault();
        removeRow(folder);
      }
    });
    el.querySelector('.folder-toggle').addEventListener('click', function () {
      folder.collapsed = !folder.collapsed;
      renumber();
      sendRows();
    });
    el.querySelector('.folder-eye').addEventListener('click', function () {
      folder.hidden = !folder.hidden;
      renumber();
      sendRows();
    });
    el.addEventListener('focusin', function () { setActive(folder); });
    el.querySelector('.remove').addEventListener('click', function () {
      folderMembers(folder).forEach(function (r) { r.inFolder = false; });
      removeRow(folder);
    });
    renumber();
    return folder;
  }

  // The active row is the selected one: the graph shows its points of
  // interest.
  var selectedId = null;
  function setActive(row) {
    rows.forEach(function (r) { r.el.classList.toggle('active', r === row); });
    var id = row ? row.id : null;
    if (id !== selectedId) {
      selectedId = id;
      send({ type: 'select', id: id });
    }
  }

  // `fromBelow` says focus is arriving from the row underneath, so a table
  // takes it in its last row instead of its header.
  function focusRow(i, atEnd, fromBelow) {
    var at = Math.max(0, Math.min(rows.length - 1, i));
    var row = rows[at];
    if (!row) return;
    // A row inside a closed folder: the folder's title instead.
    while (row.el.classList.contains('folded-away') && at > 0) row = rows[--at];
    if (row.kind === 'table') {
      tableFocus(row, 0, fromBelow ? row.nrows - 1 : -1);
      return;
    }
    if (row.kind === 'matrix') {
      var f = fromBelow ? row.cells[row.cells.length - 1][0] : row.field;
      f.focus();
      if (atEnd === false) f.moveToLeftEnd(); else f.moveToRightEnd();
      return;
    }
    if (row.kind === 'script') {
      row.text.focus();
      return;
    }
    if (row.kind === 'folder') {
      row.title.focus();
      return;
    }
    if (row.kind === 'note') {
      row.text.focus();
      var end = atEnd === false ? 0 : row.text.value.length;
      row.text.setSelectionRange(end, end);
      return;
    }
    row.field.focus();
    if (atEnd === false) row.field.moveToLeftEnd(); else row.field.moveToRightEnd();
  }

  function removeRow(row) {
    var i = indexOf(row);
    if (i < 0) return;
    // Deleting a folder keeps what was in it.
    if (row.kind === 'folder') folderMembers(row).forEach(function (r) { r.inFolder = false; });
    row.el.parentNode.removeChild(row.el);
    rows.splice(i, 1);
    if (rows.length === 0) addRow('', 0);
    renumber();
    focusRow(Math.max(0, i - 1));
    sendRows();
  }

  // ---- Dragging rows -------------------------------------------------------

  // Pressing a row's left tab (its number or icon) and dragging moves the row
  // up or down the list, as in Desmos. The row follows the mouse while the
  // others slide out of its way; letting go drops it there, as one undo step.
  // A press that hardly moves stays a click, so the icon still hides and shows.
  var DRAG_START_PX = 4;
  var drag = null;
  // Set when a drag ends, so the click that follows the mouseup is ignored.
  var dragJustEnded = false;

  list.addEventListener('mousedown', function (e) {
    if (e.button !== 0) return;
    // A drag whose mouseup never came (a double tap on a touchpad, a
    // release outside the window) ends here instead of blocking presses.
    if (drag) endDrag();
    var tab = e.target.closest && e.target.closest('.tab');
    if (!tab || tab.parentNode.parentNode !== list) return;
    if (e.target.closest('.play, .warn')) return;
    var row = rows.filter(function (r) { return r.el === tab.parentNode; })[0];
    if (!row) return;
    drag = { row: row, startY: e.clientY, y: e.clientY, moved: false };
  }, true);

  function startDrag() {
    drag.moved = true;
    var el = drag.row.el;
    closeMenu();
    if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
    setActive(drag.row);
    // Measured after the blur, which can change row heights. Each row's
    // middle is measured once so rows sliding aside don't move the marks.
    drag.from = indexOf(drag.row);
    drag.to = drag.from;
    drag.height = el.getBoundingClientRect().height;
    drag.startScroll = list.scrollTop;
    drag.mids = rows.map(function (r) {
      var b = r.el.getBoundingClientRect();
      return b.top + b.height / 2 + list.scrollTop;
    });
    el.classList.add('dragging');
    document.body.classList.add('dragging-row');
    rows.forEach(function (r) { if (r !== drag.row) r.el.classList.add('drag-shift'); });
  }

  function moveDrag() {
    var dy = drag.y - drag.startY + list.scrollTop - drag.startScroll;
    drag.row.el.style.transform = 'translateY(' + dy + 'px)';
    // The dragged row's middle decides which gap it goes in.
    var mid = drag.mids[drag.from] + dy;
    var to = drag.from;
    while (to < rows.length - 1 && mid > drag.mids[to + 1]) to++;
    while (to > 0 && mid < drag.mids[to - 1]) to--;
    drag.to = to;
    rows.forEach(function (r, i) {
      if (i === drag.from) return;
      var shift = 0;
      if (drag.from < to && i > drag.from && i <= to) shift = -drag.height;
      if (drag.from > to && i < drag.from && i >= to) shift = drag.height;
      r.el.style.transform = shift ? 'translateY(' + shift + 'px)' : '';
    });
  }

  // Near the top or bottom of the list, the list scrolls so a row can be
  // dragged past what fits on screen.
  function autoScroll() {
    if (!drag || !drag.moved) return;
    var b = list.getBoundingClientRect();
    var edge = 40, by = 0;
    if (drag.y < b.top + edge) by = -Math.ceil((b.top + edge - drag.y) / 4);
    else if (drag.y > b.bottom - edge) by = Math.ceil((drag.y - b.bottom + edge) / 4);
    if (by) {
      var before = list.scrollTop;
      list.scrollTop += by;
      if (list.scrollTop !== before) moveDrag();
    }
    requestAnimationFrame(autoScroll);
  }

  document.addEventListener('mousemove', function (e) {
    if (!drag) return;
    // The button is already up but the mouseup was lost: drop the row
    // here rather than leave it stuck to the mouse.
    if (!(e.buttons & 1)) { endDrag(); return; }
    drag.y = e.clientY;
    if (!drag.moved) {
      if (Math.abs(drag.y - drag.startY) < DRAG_START_PX) return;
      startDrag();
      requestAnimationFrame(autoScroll);
    }
    e.preventDefault();
    moveDrag();
  });

  function endDrag() {
    if (!drag) return;
    var d = drag;
    drag = null;
    if (!d.moved) return;
    dragJustEnded = true;
    setTimeout(function () { dragJustEnded = false; }, 0);
    document.body.classList.remove('dragging-row');
    rows.forEach(function (r) {
      r.el.classList.remove('dragging', 'drag-shift');
      r.el.style.transform = '';
    });
    if (d.to === d.from) return;
    if (d.row.kind === 'folder') {
      var count = 1 + folderMembers(d.row).length;
      // Dropped among its own rows: nothing moves.
      if (d.to > d.from && d.to < d.from + count) { renumber(); return; }
      var block = rows.splice(d.from, count);
      var to = d.to > d.from ? d.to - count + 1 : d.to;
      // Not into the middle of another folder: after its last row instead.
      while (rows[to] && rows[to].inFolder) to++;
      Array.prototype.splice.apply(rows, [to, 0].concat(block));
      var next = rows[to + count];
      block.forEach(function (r) {
        if (next) list.insertBefore(r.el, next.el); else list.appendChild(r.el);
      });
    } else {
      rows.splice(d.from, 1);
      rows.splice(d.to, 0, d.row);
      var after = rows[d.to + 1];
      if (after) list.insertBefore(d.row.el, after.el); else list.appendChild(d.row.el);
      // It joins the folder it was dropped into, or leaves one.
      d.row.inFolder = undefined;
    }
    renumber();
    // A move is its own undo step, even right after typing.
    lastChange = 0;
    sendRows();
  }

  document.addEventListener('mouseup', function (e) { if (e.button === 0) endDrag(); });
  window.addEventListener('blur', endDrag);
  document.addEventListener('mouseleave', function (e) {
    if (drag && !(e.buttons & 1)) endDrag();
  });
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape' && drag) endDrag();
  }, true);
  // The browser's own drag and drop (of a selection in the tab) would
  // swallow the mouseup, so it never starts from a row's tab.
  list.addEventListener('dragstart', function (e) {
    var t = e.target.nodeType === 3 ? e.target.parentNode : e.target;
    if (t && t.closest && t.closest('.tab')) e.preventDefault();
  }, true);
  document.addEventListener('click', function (e) {
    if (!dragJustEnded) return;
    e.stopPropagation();
    e.preventDefault();
  }, true);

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

  // ---- Live PDE simulations ----------------------------------------------

  // How many times real time a simulation can run, slowest first.
  var SIM_SPEEDS = [0.05, 0.1, 0.25, 0.5, 1, 2, 5, 10, 20, 50, 100];

  // A PDE row's play bar. It waits for Play; the slider goes to any time
  // between the start and its end, and the engine says how far it has got.
  function showSim(row, pde) {
    row.el.classList.toggle('has-sim', !!pde);
    if (!pde) return;
    if (!row.sim) row.sim = { playing: false, speed: 1 };
    row.simT0 = +pde.t0 || 0;
    if (!(row.sim.end > row.simT0)) row.sim.end = row.simT0 + 10;
    var bar = row.el.querySelector('.sim-bar');
    var range = bar.querySelector('.sim-range');
    var endEl = bar.querySelector('.sim-end');
    if (!bar.bound) {
      bar.bound = true;
      bar.querySelector('.sim-play').addEventListener('click', function () { toggleSim(row); });
      bar.querySelector('.sim-restart').addEventListener('click', function () { restartSim(row); });
      bar.querySelector('.sim-slower').addEventListener('click', function () { simSpeed(row, -1); });
      bar.querySelector('.sim-faster').addEventListener('click', function () { simSpeed(row, 1); });
      range.addEventListener('input', function () {
        if (row.sim.playing) { row.sim.playing = false; paintSim(row); sendRows(); }
        seekSim(row, +range.value);
      });
      range.addEventListener('mousedown', function () { row.simDragging = true; });
      document.addEventListener('mouseup', function () { row.simDragging = false; });
      endEl.addEventListener('change', function () {
        var v = parseFloat(endEl.value);
        if (isFinite(v) && v > row.simT0) {
          row.sim.end = v;
          range.max = String(v);
          if (row.simValue > v) seekSim(row, v);
          sendRows();
        } else {
          endEl.value = formatNumber(row.sim.end, 4);
        }
      });
      endEl.addEventListener('keydown', function (e) { if (e.key === 'Enter') endEl.blur(); });
      row.simValue = row.simT0;
      showSimTime(row, row.simT0);
    }
    range.min = String(row.simT0);
    range.max = String(row.sim.end);
    if (document.activeElement !== endEl) endEl.value = formatNumber(row.sim.end, 4);
    paintSim(row);
    var note = bar.querySelector('.sim-note');
    if (!row.simError) {
      note.classList.remove('bad');
      note.textContent = pde.noStart
        ? 'Starts from ' + quantityText(pde.unknown) + ' = 0: add a row like ' + quantityText(pde.unknown) +
          (pde.dims === 2 ? '(x,y,0)' : '(x,0)') + ' = \u2026 for its starting shape'
        : '';
    }
  }

  function paintSim(row) {
    var bar = row.el.querySelector('.sim-bar');
    var play = bar.querySelector('.sim-play');
    play.textContent = row.sim.playing ? '\u275A\u275A' : '\u25B6 Play';
    play.title = row.sim.playing ? 'Pause the simulation' : 'Play the simulation';
    bar.querySelector('.sim-speed').textContent = formatNumber(row.sim.speed, 2) + '\u00D7';
  }

  function showSimTime(row, t, slowed) {
    var bar = row.el.querySelector('.sim-bar');
    bar.querySelector('.sim-time').textContent = 't = ' + formatNumber(t, 3) + (slowed ? ' (slowed to keep up)' : '');
    if (!row.simDragging) bar.querySelector('.sim-range').value = String(t);
  }

  // Asks the engine for time t, at most once a frame while dragging.
  function seekSim(row, t) {
    row.simValue = t;
    showSimTime(row, t);
    if (row.seekPending) return;
    row.seekPending = true;
    requestAnimationFrame(function () {
      row.seekPending = false;
      send({ type: 'pdeSeek', id: row.id, t: row.simValue });
    });
  }

  function toggleSim(row) {
    row.sim.playing = !row.sim.playing;
    // Play at the end starts again from the beginning.
    if (row.sim.playing && row.simValue != null && row.simValue >= row.sim.end - 1e-9) {
      row.simError = null;
      seekSim(row, row.simT0);
    }
    paintSim(row);
    sendRows();
  }

  function restartSim(row) {
    row.simError = null;
    if (row.sim.playing) { row.sim.playing = false; paintSim(row); sendRows(); }
    seekSim(row, row.simT0);
  }

  function simSpeed(row, by) {
    var at = 0;
    SIM_SPEEDS.forEach(function (v, i) {
      if (Math.abs(v - row.sim.speed) < Math.abs(SIM_SPEEDS[at] - row.sim.speed)) at = i;
    });
    row.sim.speed = SIM_SPEEDS[Math.max(0, Math.min(SIM_SPEEDS.length - 1, at + by))];
    paintSim(row);
    sendRows();
  }

  // From the engine, ten times a second while simulations play.
  window.pdeStatus = function (list) {
    list.forEach(function (st) {
      var row = rows.filter(function (r) { return r.id === st.id; })[0];
      if (!row || !row.sim) return;
      var bar = row.el.querySelector('.sim-bar');
      // While a drag's time is on its way, the slider keeps the drag's.
      if (!row.seekPending && !row.simDragging) {
        row.simValue = st.value;
        showSimTime(row, st.value, st.slowed);
      }
      row.simError = st.error || null;
      var note = bar.querySelector('.sim-note');
      if (st.error) {
        note.textContent = st.error + '. Drag the time back or press \u27F2 to start again.';
        note.classList.add('bad');
      } else if (note.classList.contains('bad')) {
        note.classList.remove('bad');
        note.textContent = '';
      }
      if ((st.ended || st.error) && row.sim.playing) {
        row.sim.playing = false;
        paintSim(row);
        sendRows();
      }
    });
  };

  // A Poincaré section instead of the solution curves: dots where each
  // solution is every period T of the independent variable (for a forced
  // equation), or where it crosses a surface such as z = 27 upward.
  function showSection(row, ode, result) {
    var box = row.el.querySelector('.section');
    box.style.display = ode.field ? 'none' : '';
    var mode = box.querySelector('.sec-mode');
    var names = ode.names || [];
    if (!row.sectionField) {
      row.sectionField = MQ.MathField(box.querySelector('.sec-field'), Object.assign({}, MATH_OPTIONS, {
        handlers: {
          edit: function () {
            if (row.settingSeeds || !row.section) return;
            row.section.latex = row.sectionField.latex();
            sendRows();
          },
          enter: function () { row.field.focus(); }
        }
      }));
      var points = box.querySelector('.sec-points');
      mode.addEventListener('change', function () {
        var names = (row.result && row.result.ode && row.result.ode.names) || [];
        if (!mode.value) {
          row.section = null;
        } else {
          var every = mode.value === 'every';
          var old = row.section;
          var guess = every ? '2\\pi' :
            (names.length === 4 ? 'z=27' : (names[names.length - 1] || 'y') + '=0');
          row.section = {
            every: every,
            latex: old && old.every === every ? old.latex : guess,
            points: old ? old.points : ''
          };
        }
        row.sectionKey = '';
        sendRows();
        showSection(row, (row.result && row.result.ode) || ode, null);
      });
      points.addEventListener('input', function () {
        if (!row.section) return;
        row.section.points = points.value.trim();
        sendRows();
      });
      points.addEventListener('keydown', function (e) { e.stopPropagation(); });
    }
    var sec = row.section;
    var key = sec ? (sec.every ? 'every' : 'where') + '|' + sec.latex + '|' + sec.points : '';
    if (row.sectionKey !== key) {
      row.sectionKey = key;
      mode.value = sec ? (sec.every ? 'every' : 'where') : '';
      row.settingSeeds = true;
      row.sectionField.latex(sec ? sec.latex : '');
      row.settingSeeds = false;
      box.querySelector('.sec-points').value = sec ? sec.points : '';
    }
    box.classList.toggle('on', !!sec);
    var unit = names[0] ? quantityText(names[0]) : 't';
    box.querySelector('.sec-in').textContent = sec && sec.every ? ' in ' + unit : '';
    var bad = !!(result && result.error);
    box.classList.toggle('bad', bad);
    if (!box.dataset.title) box.dataset.title = box.title;
    box.title = bad ? result.error : box.dataset.title;
    box.querySelector('.sec-note').textContent = result && !bad ? result.count + ' dots' : '';
  }

  function sliderButton(row, latex, names, label) {
    var b = document.createElement('button');
    b.className = 'add-slider';
    if (latex) MQ.StaticMath(b).latex(latex); else b.textContent = label;
    b.addEventListener('click', function () {
      var at = indexOf(row) + 1;
      names.forEach(function (m, i) { addRow(m.latex + '=1', at + i); });
      sendRows();
    });
    return b;
  }

  function addRow(latex, at) {
    var el = document.createElement('div');
    el.className = 'row';
    el.innerHTML =
      '<div class="tab"><span class="index"></span>' +
      '<button class="swatch"></button>' +
      '<button class="play" title="Play"><span class="tri"></span><span class="bars"></span></button>' +
      '<span class="warn" tabindex="-1">⚠</span></div>' +
      '<div class="body">' +
      '<div class="math"><span class="field"></span></div>' +
      '<div class="value"><span class="value-math"></span></div>' +
      '<div class="matrix-value"><span class="mx-equals">=</span><div class="mx-bracket"></div></div>' +
      TRANSFORM_HTML +
      '<div class="run-box"><button class="run" title="Run this action">&#x25B6; Run</button></div>' +
      '<div class="slider-box"><span class="lim min" title="Edit range"></span>' +
      '<input type="range" min="-10" max="10" step="any">' +
      '<span class="lim max" title="Edit range"></span>' +
      '<span class="play-options"><button class="slower" title="Slower">\u2212</button>' +
      '<span class="speed"></span><button class="faster" title="Faster">+</button>' +
      '<button class="loop"></button></span></div>' +
      '<div class="limits"><input class="lmin" size="5"> ≤ <span class="lname"></span> ≤ ' +
      '<input class="lmax" size="5"> Step: <input class="lstep" size="4"></div>' +
      '<div class="domain"><span class="bound dmin"></span> ≤ <span class="dname"></span> ≤ ' +
      '<span class="bound dmax"></span></div>' +
      '<div class="seeds" title="">through <span class="bound seeds-field"></span>' +
      '<span class="derivs"></span></div>' +
      '<div class="sim-bar"><button class="sim-play" title="Pause or play the simulation"></button>' +
      '<button class="sim-restart" title="Start the simulation again">\u27F2</button>' +
      '<button class="sim-slower" title="Slower">\u2212</button><span class="sim-speed"></span>' +
      '<button class="sim-faster" title="Faster">+</button><span class="sim-time"></span>' +
      '<span class="sim-break"></span><input class="sim-range" type="range" step="any" title="Drag to any time">' +
      '<span class="sim-end-box">to <input class="sim-end" size="4" title="Where the time slider ends"></span>' +
      '<span class="sim-note"></span></div>' +
      '<div class="phase" title="Choose what each axis shows, as angle against angular velocity for a pendulum">' +
      'horizontal <select class="ax-h"></select> vertical <select class="ax-v"></select></div>' +
      '<div class="section" title="A Poincar\u00e9 section: a dot where each solution is every period of a forced equation, or each time it crosses a surface such as z = 27">' +
      '<select class="sec-mode"><option value="">solution curves</option>' +
      '<option value="every">Poincar\u00e9 section, every</option>' +
      '<option value="where">Poincar\u00e9 section, where</option></select>' +
      '<span class="bound sec-field"></span><span class="sec-in"></span>' +
      '<span class="sec-count">points <input class="sec-points" size="5" placeholder="2000"></span>' +
      '<span class="sec-note"></span></div>' +
      '<div class="check"><span class="check-reason"></span> <button class="show-fix">Show correct step</button>' +
      '<span class="fix-math"></span></div>' +
      '<div class="slice" title="Move the plane that shows this number across space">' +
      'slice <select class="slice-axis"><option>x</option><option>y</option><option selected>z</option></select>' +
      ' = <input class="slice-at" size="4" value="0"><input class="slice-range" type="range" min="-10" max="10" step="0.1" value="0"></div>' +
      STATS_HTML +
      '<div class="missing">add slider: <span class="buttons"></span></div>' +
      '<div class="steps"></div>' +
      '</div>' +
      '<button class="solve-btn" title="Solve with steps (Ctrl+Alt+S)">Solve</button>' +
      '<button class="reroll" title="Re-randomize">&#x2684;</button>' +
      '<button class="summary-btn" title="Summary statistics of this list">\u03a3 stats</button>' +
      '<button class="remove" title="Delete">&#x2715;</button>';
    var row = {
      id: nextId++,
      el: el,
      indexEl: el.querySelector('.index'),
      swatch: el.querySelector('.swatch'),
      play: el.querySelector('.play'),
      warn: el.querySelector('.warn'),
      range: el.querySelector('.slider-box input[type=range]'),
      minEl: el.querySelector('.lim.min'),
      maxEl: el.querySelector('.lim.max'),
      limMin: el.querySelector('.lmin'),
      limMax: el.querySelector('.lmax'),
      limStep: el.querySelector('.lstep'),
      speedEl: el.querySelector('.speed'),
      loopEl: el.querySelector('.loop'),
      missingButtons: el.querySelector('.missing .buttons'),
      stepsEl: el.querySelector('.steps'),
      solveLatex: null,
      solveOp: null,
      valueMath: null,
      domain: null,
      domainShown: false,
      settingDomain: false,
      domainMin: null,
      domainMax: null,
      seeds: null,
      derivs: [],
      start: ['', ''],
      axes: null,
      section: null,
      sectionField: null,
      sectionKey: '',
      derivFields: [],
      derivsKey: '',
      axesKey: '',
      seedsShown: false,
      settingSeeds: false,
      seedsField: null,
      stats: {},
      statsShown: false,
      settingStats: false,
      slider: { min: -10, max: 10, step: null },
      playing: false,
      settingSlider: false,
      playDir: 1,
      playPos: null,
      result: null,
      resultKey: '',
      field: null
    };
    Object.assign(row, newStyle());

    var options = Object.assign({}, MATH_OPTIONS, {
      handlers: {
        edit: function () {
          // Typing table into an empty row makes a table there, as in Desmos,
          // and matrix makes a matrix row; anywhere else, matrix makes a
          // matrix in place.
          var latex = row.field.latex(), before = row.typed;
          row.typed = latex;
          if (!loading && latex === 'table') { replaceWithTable(row); return; }
          if (!loading && latex === 'folder') { replaceWithFolder(row); return; }
          // note and ticker typed into an empty row, as in Desmos.
          if (!loading && latex === 'note') { replaceWithNote(row); return; }
          if (!loading && latex === 'ticker') { replaceWithTicker(row); return; }
          if (!loading && /^matrix?$/.test(before) && latex === EMPTY_MATRIX) { replaceWithMatrix(row); return; }
          if (!row.settingSlider) row.playPos = null;
          markStepsStale(row);
          showReroll(row);
          sendRows();
        },
        enter: function () {
          var i = indexOf(row);
          var next = rows[i + 1];
          // The list's empty last row is already there to type into, as in
          // Desmos: Enter moves to it rather than adding a second one.
          if (row.field.latex() !== '' && !row.inFolder && next && i + 1 === rows.length - 1 &&
              !next.kind && !next.inFolder && next.field.latex() === '') {
            next.field.focus();
            return;
          }
          addRow('', i + 1).field.focus();
        },
        upOutOf: function () { focusRow(indexOf(row) - 1, true, true); },
        downOutOf: function () { leaveDown(row); },
        deleteOutOf: function (dir) {
          if (dir === MQ.L && row.field.latex() === '' && rows.length > 1) removeRow(row);
        }
      }
    });

    var target = rows[at];
    if (target) list.insertBefore(el, target.el); else list.appendChild(el);
    rows.splice(at, 0, row);
    row.field = MQ.MathField(el.querySelector('.field'), options);
    row.valueMath = MQ.StaticMath(el.querySelector('.value-math'));
    bindSlice(row);
    // MathQuill keeps and rewrites the options it is given, so each field
    // needs an object of its own.
    var domainOptions = function () {
      return Object.assign({}, MATH_OPTIONS, {
        handlers: {
          edit: function () {
            if (row.settingDomain || !row.domainMin || !row.domainMax) return;
            row.domain = [row.domainMin.latex(), row.domainMax.latex()];
            sendRows();
          },
          enter: function () { row.field.focus(); }
        }
      });
    };
    row.domainMin = lazyCell(el.querySelector('.dmin'), domainOptions());
    row.domainMax = lazyCell(el.querySelector('.dmax'), domainOptions());
    row.seedsField = lazyCell(el.querySelector('.seeds-field'), Object.assign({}, MATH_OPTIONS, {
      handlers: {
        edit: function () {
          if (row.settingSeeds) return;
          row.seeds = row.seedsField.latex();
          sendRows();
        },
        enter: function () { row.field.focus(); }
      }
    }));
    bindBig(row);
    if (latex) row.field.latex(absBars(latex));
    el.querySelector('.math').addEventListener('keydown', function (e) {
      if (e.key === '"' && row.field.latex() === '') {
        e.preventDefault();
        e.stopPropagation();
        replaceWithNote(row);
      }
    }, true);

    el.addEventListener('focusin', function (e) {
      if (!e.target.closest('.limits')) setActive(row);
    });
    el.querySelector('.math').addEventListener('mousedown', function (e) {
      if (e.target === e.currentTarget) { e.preventDefault(); row.field.focus(); }
    });
    el.querySelector('.remove').addEventListener('click', function () { removeRow(row); });
    el.querySelector('.solve-btn').addEventListener('mousedown', function (e) { e.preventDefault(); });
    el.querySelector('.solve-btn').addEventListener('click', function () { requestSolve(row, null); });
    el.querySelector('.run').addEventListener('mousedown', function (e) { e.preventDefault(); });
    el.querySelector('.run').addEventListener('click', function () {
      if (row.result) runUpdates(row.result.updates);
    });

    bindSwatch(row);
    bindTransform(row);
    bindStats(row);
    showReroll(row);
    ['.reroll', '.summary-btn'].forEach(function (sel) {
      el.querySelector(sel).addEventListener('mousedown', function (e) { e.preventDefault(); });
    });
    el.querySelector('.reroll').addEventListener('click', reroll);
    el.querySelector('.summary-btn').addEventListener('click', function () { summaryOf(row); });

    row.play.addEventListener('click', function () { togglePlay(row); });
    el.querySelector('.slower').addEventListener('click', function () { changeSpeed(row, -1); });
    el.querySelector('.faster').addEventListener('click', function () { changeSpeed(row, 1); });
    row.loopEl.addEventListener('click', function () { nextLoop(row); });
    row.range.addEventListener('input', function () {
      row.playPos = null;
      setSlider(row, Number(row.range.value));
    });
    row.minEl.addEventListener('click', function () { openLimits(row); });
    row.maxEl.addEventListener('click', function () { openLimits(row); });
    [row.limMin, row.limMax, row.limStep].forEach(function (input) {
      input.addEventListener('change', function () { applyLimits(row); });
      input.addEventListener('keydown', function (e) {
        if (e.key === 'Enter' || e.key === 'Escape') {
          applyLimits(row);
          el.classList.remove('limits-open');
          row.field.focus();
        }
      });
    });
    el.addEventListener('focusout', function (e) {
      // Close the range editor once focus leaves it.
      if (e.relatedTarget && e.relatedTarget.closest && e.relatedTarget.closest('.limits')) return;
      if (e.target.closest('.limits')) {
        applyLimits(row);
        el.classList.remove('limits-open');
      }
    });

    paintRow(row);
    renumber();
    return row;
  }

  // ---- Statistics rows -------------------------------------------------------

  // What a distribution, histogram, dot plot, box plot, test or summary row
  // shows under it, as Desmos lays it out: Find Cumulative Probability with
  // its min and max, bin alignment and bar heights, a box plot's offset and
  // height, a test's tail picker and its table of results.
  var STATS_HTML =
    '<div class="stats-box">' +
    '<div class="st-cdf">' +
    '<button class="st-toggle st-cdf-toggle"><span class="st-check"></span>Find Cumulative Probability</button>' +
    '<div class="st-cdf-fields"><span class="st-label">Min</span><span class="bound st-min"></span>' +
    '<span class="st-label">Max</span><span class="bound st-max"></span>' +
    '<span class="st-prob"></span></div></div>' +
    '<div class="st-bins">' +
    '<span class="st-label">Bins</span><span class="st-seg st-align">' +
    '<button data-v="left" title="Bins start at multiples of the width">Left</button>' +
    '<button data-v="center" title="Bins are centred on multiples of the width">Center</button></span>' +
    '<span class="st-seg st-height">' +
    '<button data-v="count" title="Bar height is how many values fall in the bin">Count</button>' +
    '<button data-v="relative" title="Bar height is the share of all values">Relative</button>' +
    '<button data-v="density" title="Bar area is the share of all values, so the bars total 1">Density</button></span></div>' +
    '<div class="st-box"><span class="st-label">Offset</span><span class="bound st-offset"></span>' +
    '<span class="st-label">Height</span><span class="bound st-bh"></span>' +
    '<button class="st-toggle st-outliers" title="Draw values more than 1.5 IQR past the box as dots">' +
    '<span class="st-check"></span>Show outliers</button></div>' +
    '<div class="st-table"><div class="st-tails"><span class="st-hyp"></span>' +
    '<span class="st-seg"><button data-v="less" title="Alternative: less than">&lt;</button>' +
    '<button data-v="ne" title="Alternative: not equal">&ne;</button>' +
    '<button data-v="greater" title="Alternative: greater than">&gt;</button></span></div>' +
    '<div class="st-grid"></div></div>' +
    '</div>';

  // The settings a row keeps, as the engine reads them.
  function statsSent(row) {
    var s = row.stats;
    if (!s || !Object.keys(s).length) return undefined;
    return s;
  }

  function changeStats(row, change) {
    row.stats = Object.assign({}, row.stats || {}, change);
    paintStats(row);
    sendRows();
  }

  function bindStats(row) {
    var el = row.el.querySelector('.stats-box');
    var fieldOptions = function (key) {
      return Object.assign({}, MATH_OPTIONS, {
        handlers: {
          edit: function () {
            if (row.settingStats) return;
            if (key === 'cdf') {
              row.stats = Object.assign({}, row.stats, { cdf: [row.cdfMin.latex(), row.cdfMax.latex()] });
            } else {
              var change = {};
              change[key] = (key === 'offset' ? row.offsetField : row.heightField).latex();
              row.stats = Object.assign({}, row.stats, change);
            }
            sendRows();
          },
          enter: function () { row.field.focus(); }
        }
      });
    };
    row.cdfMin = lazyCell(el.querySelector('.st-min'), fieldOptions('cdf'));
    row.cdfMax = lazyCell(el.querySelector('.st-max'), fieldOptions('cdf'));
    row.offsetField = lazyCell(el.querySelector('.st-offset'), fieldOptions('offset'));
    row.heightField = lazyCell(el.querySelector('.st-bh'), fieldOptions('boxHeight'));
    el.querySelectorAll('button').forEach(function (b) {
      b.addEventListener('mousedown', function (e) { e.preventDefault(); });
    });
    el.querySelector('.st-cdf-toggle').addEventListener('click', function () {
      var on = !(row.stats && row.stats.cdf);
      // Desmos starts from the whole line; typing a bound narrows it.
      var last = row.lastCdf || ['', ''];
      changeStats(row, { cdf: on ? last : null });
      if (on) {
        row.settingStats = true;
        row.cdfMin.latex(last[0]);
        row.cdfMax.latex(last[1]);
        row.settingStats = false;
        row.cdfMin.focus();
      }
    });
    el.querySelector('.st-outliers').addEventListener('click', function () {
      changeStats(row, { ends: !(row.stats && row.stats.ends) });
    });
    [['.st-align', 'align'], ['.st-height', 'height'], ['.st-tails .st-seg', 'tail']].forEach(function (p) {
      el.querySelectorAll(p[0] + ' button').forEach(function (b) {
        b.addEventListener('click', function () {
          var change = {};
          change[p[1]] = b.dataset.v;
          changeStats(row, change);
        });
      });
    });
  }

  // The buttons and fields as the row's settings say.
  function paintStats(row) {
    var el = row.el.querySelector('.stats-box');
    var s = row.stats || {};
    el.classList.toggle('cdf-on', !!s.cdf);
    if (s.cdf) row.lastCdf = s.cdf;
    el.classList.toggle('outliers-on', !s.ends);
    var pick = function (sel, v) {
      el.querySelectorAll(sel + ' button').forEach(function (b) { b.classList.toggle('on', b.dataset.v === v); });
    };
    pick('.st-align', s.align || 'left');
    pick('.st-height', s.height || 'count');
    pick('.st-tails .st-seg', s.tail || 'ne');
  }

  // Shows what the engine said about a statistics row.
  function showStats(row, r) {
    var st = r.stats;
    var el = row.el;
    var box = el.querySelector('.stats-box');
    el.classList.toggle('has-stats', !!st);
    ['distribution', 'histogram', 'dotplot', 'boxplot', 'table'].forEach(function (k) {
      box.classList.toggle('st-' + k, !!st && st.kind === k);
    });
    if (!st) return;
    if (!row.statsShown) {
      // The fields take what was saved, the first time.
      row.statsShown = true;
      var s = row.stats || {};
      row.settingStats = true;
      if (s.cdf) { row.cdfMin.latex(s.cdf[0] || ''); row.cdfMax.latex(s.cdf[1] || ''); }
      // Empty means the defaults, which the fields show.
      row.offsetField.latex(s.offset || '1');
      row.heightField.latex(s.boxHeight || '1');
      row.settingStats = false;
    }
    paintStats(row);
    box.querySelector('.st-cdf-fields').classList.toggle('bad', !!st.cdfError);
    box.querySelector('.st-cdf-fields').title = st.cdfError || '';
    box.querySelector('.st-box').classList.toggle('bad', !!st.boxError);
    box.querySelector('.st-box').title = st.boxError || '';
    var prob = box.querySelector('.st-prob');
    if (st.probability != null) {
      var range = st.discrete ? '\\le x\\le' : '<x<';
      MQ.StaticMath(prob).latex('P\\left(\\min' + range + '\\max\\right)=' + st.probability);
    } else {
      prob.textContent = '';
    }
    box.querySelector('.st-tails').style.display = st.tails ? '' : 'none';
    var hyp = box.querySelector('.st-hyp');
    if (st.hypotheses) MQ.StaticMath(hyp).latex(st.hypotheses[0] + ',\\ \\ ' + st.hypotheses[1]);
    else hyp.textContent = '';
    var grid = box.querySelector('.st-grid');
    grid.innerHTML = '';
    (st.rows || []).forEach(function (pair) {
      var cell = document.createElement('span');
      cell.className = 'st-cell';
      grid.appendChild(cell);
      MQ.StaticMath(cell).latex(pair[0] + '=' + pair[1]);
    });
  }

  // Rows with random draws get a button to draw again, as in Desmos. All
  // draws change together, from a new seed for the graph.
  function showReroll(row) {
    var latex = row.field.latex();
    row.el.classList.toggle('random', /operatorname\{(random|shuffle)\}/.test(latex));
  }
  function reroll() {
    changeSettings({ randomSeed: 1 + Math.floor(Math.random() * 2147483646) });
  }

  // Adds a row under `after` (or at the end).
  function addRowAfter(after, latex) {
    var at = after ? indexOf(after) + 1 : rows.length;
    var r = addRow(latex, at);
    sendRows();
    return r;
  }

  // A row's value is a list of numbers: offer its summary.
  function showSummaryButton(row, r) {
    var list = r.value != null && !r.error && /^\\left\[/.test(r.value) && r.value.indexOf('\\left(') < 0;
    row.el.classList.toggle('number-list', !!list);
  }
  function summaryOf(row) {
    var latex = row.field.latex();
    var m = /^([A-Za-z](?:_\{?[A-Za-z0-9]+\}?)?)=/.exec(latex);
    var arg = m ? m[1] : latex;
    addRowAfter(row, '\\operatorname{stats}\\left(' + arg + '\\right)').field.focus();
  }

  // ---- Tables: statistics menu, regressions and pasted data ---------------

  // Regressions Desmos users type, with the table's columns in place.
  // Each model has #p for a parameter p and X for the first column.
  var FITS = [
    ['Linear', '#mX+#b', ['m', 'b'], 'mx + b'],
    ['Quadratic', '#aX^{2}+#bX+#c', ['a', 'b', 'c'], 'ax\u00b2 + bx + c'],
    ['Cubic', '#aX^{3}+#bX^{2}+#cX+#d', ['a', 'b', 'c', 'd'], 'ax\u00b3 + bx\u00b2 + cx + d'],
    ['Exponential', '#a#b^{X}', ['a', 'b'], 'ab\u02e3'],
    ['Logarithmic', '#a+#b\\ln X', ['a', 'b'], 'a + b ln x'],
    ['Power', '#aX^{#b}', ['a', 'b'], 'ax\u1d47'],
    ['Logistic', '\\frac{#c}{1+#ae^{-#bX}}', ['a', 'b', 'c'], 'c / (1 + ae\u207b\u1d47\u02e3)'],
    ['Sinusoidal', '#a\\sin\\left(#bX+#c\\right)+#d', ['a', 'b', 'c', 'd'], 'a sin(bx + c) + d']
  ];

  // Names some row already defines, so a regression's parameters can
  // steer clear of them.
  function definedNames() {
    var names = {};
    rows.forEach(function (r) {
      if (r.kind === 'table') {
        r.columns.forEach(function (c) { names[c.field.latex()] = true; });
        return;
      }
      if (!r.field) return;
      var m = /^([A-Za-z](?:_\{?[A-Za-z0-9]+\}?)?)(?:\\left\(.*\\right\))?=/.exec(r.field.latex());
      if (m) names[m[1]] = true;
      var fit = /\\sim/.test(r.field.latex()) ? r.field.latex() : '';
      if (fit) FITS.forEach(function (f) { f[2].forEach(function (p) { if (fit.indexOf(p) >= 0) names[p] = true; }); });
    });
    return names;
  }

  function regressionLatex(xName, yName, fit) {
    var taken = definedNames();
    var used = fit[2].some(function (p) { return taken[p]; });
    // a, b → a_1, b_1, or the first subscript that is free.
    var n = 0;
    if (used) {
      n = 1;
      while (fit[2].some(function (p) { return taken[p + '_' + n]; })) n++;
    }
    var body = fit[1].replace(/#([a-z])/g, function (all, p) { return n ? p + '_' + n : p; });
    // x in the model is the table's first column, so a product such as
    // m x_1 keeps a space.
    body = body.replace(/X/g, ' ' + xName + ' ').replace(/ +/g, ' ').replace(/ (?=[+^}=]|$)/g, '');
    return yName + '\\sim ' + body.trim();
  }

  var TABLE_TOOLS_HTML =
    '<div class="table-tools"><select class="st-menu" title="Statistics for this table">' +
    '<option value="">Statistics…</option></select></div>';

  function fillTableMenu(t) {
    var sel = t.el.querySelector('.st-menu');
    var names = t.columns.map(function (c) { return c.field.latex(); }).filter(function (n) { return n; });
    var key = names.join('|');
    if (sel.dataset.key === key) return;
    sel.dataset.key = key;
    sel.innerHTML = '<option value="">Statistics…</option>';
    var group = function (label, items) {
      var g = document.createElement('optgroup');
      g.label = label;
      items.forEach(function (it) {
        var o = document.createElement('option');
        o.value = it[0];
        o.textContent = it[1];
        g.appendChild(o);
      });
      sel.appendChild(g);
    };
    var plain = function (n) { return quantityText(n.replace(/_\{?([^}]*)\}?/, '$1')); };
    group('Summary', names.map(function (n) { return ['stats|' + n, 'Summary of ' + plain(n)]; }));
    group('Plot', names.reduce(function (out, n) {
      return out.concat([
        ['histogram|' + n, 'Histogram of ' + plain(n)],
        ['dotplot|' + n, 'Dot plot of ' + plain(n)],
        ['boxplot|' + n, 'Box plot of ' + plain(n)]
      ]);
    }, []));
    if (names.length >= 2) {
      var x = names[0];
      group('Fit ' + names.slice(1).map(plain).join(', ') + ' against ' + plain(x),
        FITS.map(function (f, i) { return ['fit|' + i, f[0] + ': ' + plain(names[1]) + ' ~ ' + f[3]]; }));
    }
  }

  function bindTableTools(t) {
    var sel = t.el.querySelector('.st-menu');
    sel.addEventListener('focus', function () { fillTableMenu(t); });
    sel.addEventListener('mousedown', function () { fillTableMenu(t); });
    sel.addEventListener('change', function () {
      var v = sel.value;
      sel.value = '';
      if (!v) return;
      var parts = v.split('|');
      var latex;
      if (parts[0] === 'fit') {
        var names = t.columns.map(function (c) { return c.field.latex(); });
        latex = regressionLatex(names[0], names[1], FITS[Number(parts[1])]);
      } else {
        latex = '\\operatorname{' + parts[0] + '}\\left(' + parts[1] + '\\right)';
      }
      addRowAfter(t, latex);
    });
  }

  // A number as typed into a cell: 1.5e3 becomes 1.5·10³, and thousands
  // separators go.
  function cellLatex(text) {
    var s = text.trim().replace(/^"|"$/g, '').replace(/,(?=\d{3}(\D|$))/g, '');
    var m = /^([+-]?\d*\.?\d+)[eE]([+-]?\d+)$/.exec(s);
    if (m) return m[1] + '\\cdot10^{' + m[2] + '}';
    return s.replace(/^\+/, '');
  }
  function numeric(text) {
    var s = text.trim().replace(/^"|"$/g, '').replace(/,(?=\d{3}(\D|$))/g, '');
    return s === '' || /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(s);
  }

  // Rows of cells from text copied out of Excel or Google Sheets (tabs),
  // or a CSV file (commas). Null when it isn't a grid of numbers.
  function parseGrid(text, csv) {
    var lines = text.replace(/\r\n?/g, '\n').replace(/\n+$/, '').split('\n');
    var sep = text.indexOf('\t') >= 0 ? '\t' : csv || /,/.test(lines[0]) ? ',' : null;
    if (!sep || (lines.length < 2 && sep === ',')) {
      if (lines.length < 2) return null;
      sep = '\t';
    }
    var grid = lines.map(function (l) {
      if (sep !== ',') return l.split(sep);
      // Quoted CSV fields may hold commas.
      var out = [], cur = '', q = false;
      for (var i = 0; i < l.length; i++) {
        var ch = l.charAt(i);
        if (ch === '"') q = !q;
        else if (ch === ',' && !q) { out.push(cur); cur = ''; }
        else cur += ch;
      }
      out.push(cur);
      return out;
    });
    // A header row of words is dropped.
    var header = null;
    if (grid.length > 1 && !grid[0].every(numeric)) header = grid.shift();
    if (!grid.length || !grid.every(function (r) { return r.every(numeric); })) return null;
    var width = grid.reduce(function (w, r) { return Math.max(w, r.length); }, 0);
    return { header: header, rows: grid, width: width };
  }

  // Puts a grid of numbers into table `t` from column `ci`, row `ri`,
  // adding rows and columns as needed.
  function fillTable(t, ci, ri, g) {
    t.filling = true;
    while (t.columns.length < ci + g.width) addColumn(t, nextColumnName(t));
    while (t.nrows < ri + g.rows.length) addTableRow(t);
    g.rows.forEach(function (r, i) {
      r.forEach(function (v, j) { t.columns[ci + j].cells[ri + i].latex(cellLatex(v)); });
    });
    t.filling = false;
    growTable(t);
    sendRows();
  }

  // A table made from a grid of numbers, in place of row `at`.
  function tableFromGrid(at, g) {
    var t = addTable(at);
    // addTable gives two columns and one row to start.
    fillTable(t, 0, 0, g);
    tableFocus(t, 0, 0);
    return t;
  }

  // Pasting copied cells into a table fills it from the cell; pasting them
  // into an empty expression makes a table there.
  document.addEventListener('paste', function (e) {
    if (document.body.classList.contains('doc-view')) return;
    var text = e.clipboardData && e.clipboardData.getData('text/plain');
    if (!text || looksLikeDesmos(text)) return;
    var cellBox = e.target.closest && e.target.closest('.table-row');
    var g = parseGrid(text, false);
    if (!g) return;
    if (cellBox) {
      var t = rows.filter(function (r) { return r.el === cellBox; })[0];
      if (!t) return;
      var ci = -1, ri = -1;
      t.columns.forEach(function (c, i) {
        c.cells.forEach(function (f, j) {
          if (f.el().contains(e.target) || f.el().classList.contains('mq-focused')) { ci = i; ri = j; }
        });
      });
      if (ci < 0) return;
      e.preventDefault();
      e.stopPropagation();
      fillTable(t, ci, ri, g);
      return;
    }
    var i = activeIndex();
    var row = rows[i];
    if (!row || row.kind || !row.field || row.field.latex() !== '') return;
    e.preventDefault();
    e.stopPropagation();
    row.el.parentNode.removeChild(row.el);
    rows.splice(i, 1);
    tableFromGrid(i, g);
    renumber();
  }, true);

  // ☰ → Open CSV as table: a file picker in the panel, read here.
  var csvInput = document.createElement('input');
  csvInput.type = 'file';
  csvInput.accept = '.csv,.tsv,.txt,text/csv';
  csvInput.style.display = 'none';
  document.body.appendChild(csvInput);
  csvInput.addEventListener('change', function () {
    var file = csvInput.files && csvInput.files[0];
    csvInput.value = '';
    if (!file) return;
    var reader = new FileReader();
    reader.onload = function () {
      var g = parseGrid(String(reader.result), /\.csv$/i.test(file.name));
      if (!g) {
        showToast(file.name + ' has no table of numbers to open');
        return;
      }
      // Into an empty last row, or a new one at the end.
      var at = rows.length;
      var last = rows[rows.length - 1];
      if (last && !last.kind && last.field && last.field.latex() === '') {
        at = rows.length - 1;
        last.el.parentNode.removeChild(last.el);
        rows.splice(at, 1);
      }
      tableFromGrid(at, g);
      renumber();
    };
    reader.readAsText(file);
  });
  function openCsv() { csvInput.click(); }

  var toastTimer = 0;
  function showToast(message) {
    toast.textContent = message;
    toast.classList.add('open');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { toast.classList.remove('open'); }, 3500);
  }

  // ---- Deleting graphs and documents ----------------------------------------

  // One "Delete …?" box for both views, in the style of Desmos's own
  // confirmations. Files go to the Recycle Bin (the Trash on a Mac), so a
  // slip can be undone from there.
  var deleteBox = document.getElementById('confirm-delete');
  var deleteYes = null;
  var deleteFocus = null;
  function binName() { return window.GRAPHCALC_MAC ? 'Trash' : 'Recycle Bin'; }
  function askDelete(title, text, yes) {
    deleteYes = yes;
    deleteFocus = document.activeElement;
    deleteBox.querySelector('h2').textContent = title;
    deleteBox.querySelector('.text').textContent = text;
    deleteBox.classList.add('open');
    deleteBox.querySelector('.cancel').focus();
  }
  function closeDelete(confirmed) {
    if (!deleteBox.classList.contains('open')) return;
    deleteBox.classList.remove('open');
    var yes = deleteYes;
    deleteYes = null;
    if (deleteFocus && deleteFocus.focus && document.contains(deleteFocus)) deleteFocus.focus();
    deleteFocus = null;
    if (confirmed && yes) yes();
  }
  deleteBox.addEventListener('mousedown', function (e) {
    e.stopPropagation();
    if (e.target === deleteBox) { e.preventDefault(); closeDelete(false); }
  });
  deleteBox.querySelector('.cancel').addEventListener('click', function () { closeDelete(false); });
  deleteBox.querySelector('.go').addEventListener('click', function () { closeDelete(true); });
  // While the box is up no other shortcut runs; Esc cancels, and Enter
  // presses the focused button (Cancel, unless Tab moved to Delete).
  window.addEventListener('keydown', function (e) {
    if (!deleteBox.classList.contains('open')) return;
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); closeDelete(false); }
    else if (e.key === 'Tab') {
      e.preventDefault();
      var b = deleteBox.querySelectorAll('button');
      (document.activeElement === b[0] ? b[1] : b[0]).focus();
    }
  }, true);
  window.confirmDelete = {
    ask: askDelete,
    bin: binName,
  };

  // ☰ → Delete graph…: the engine says which file is open.
  function confirmGraphDelete(info) {
    if (!info || info.unsaved || !info.path) {
      showToast('This graph isn\u2019t saved to a file, so there is nothing to delete.');
      return;
    }
    askDelete('Delete \u201c' + info.name + '\u201d?',
      'The graph file moves to the ' + binName() + ', where you can restore it. ' +
      'A new, empty graph takes its place.',
      function () { send({ type: 'deleteGraphConfirmed', path: info.path }); });
  }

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

  // A matrix value under an expression row, such as rref(A).
  function showMatrixValue(row, mx) {
    var box = row.el.querySelector('.matrix-value');
    row.el.classList.toggle('has-matrix', !!mx);
    var key = mx ? JSON.stringify(mx.cells) : '';
    if (key === row.matrixKey) return;
    row.matrixKey = key;
    var bracket = box.querySelector('.mx-bracket');
    bracket.innerHTML = '';
    if (!mx) return;
    var table = document.createElement('table');
    table.className = 'mx-grid';
    mx.cells.forEach(function (line) {
      var tr = document.createElement('tr');
      line.forEach(function (latex) {
        var td = document.createElement('td');
        var span = document.createElement('span');
        span.textContent = latex;
        td.appendChild(span);
        tr.appendChild(td);
        MQ.StaticMath(span);
      });
      table.appendChild(tr);
    });
    bracket.appendChild(table);
  }

  // ---- The transformation view ---------------------------------------------

  // A 2×2 matrix can show what it does to the plane, 3Blue1Brown style: the
  // grid, the unit square and the basis arrows move from where they are to
  // where the matrix sends them. t runs from 0 (nothing done) to 1.
  var TRANSFORM_HTML =
    '<div class="transform-box">' +
    '<button class="tf-toggle" title="Show what this matrix does to the plane">' +
    '<span class="tf-check"></span>Show transformation</button>' +
    '<span class="tf-controls"><button class="tf-play" title="Play the transformation">' +
    '<span class="tri"></span><span class="bars"></span></button>' +
    '<input class="tf-t" type="range" min="0" max="1" step="any">' +
    '<span class="tf-label"></span></span></div>';

  function transformOf(row) {
    return row.transform && row.transform.on ? row.transform.t : undefined;
  }

  function bindTransform(row) {
    var box = row.el.querySelector('.transform-box');
    row.tfRange = box.querySelector('.tf-t');
    row.tfLabel = box.querySelector('.tf-label');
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
    row.tfLabel.textContent = 't = ' + tf.t.toFixed(2);
  }

  function playTransform(row) {
    var tf = row.transform;
    tf.playing = true;
    paintTransform(row);
    var last = null;
    function frame(now) {
      if (!tf.playing || row.transform !== tf || !document.body.contains(row.el)) return;
      if (last != null) tf.t = Math.min(1, tf.t + (now - last) / 1000 / TRANSFORM_SECONDS);
      last = now;
      if (tf.t >= 1) tf.playing = false;
      paintTransform(row);
      sendRows();
      if (tf.playing) requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
  }

  function showTransform(row, r) {
    var can = !!(r.matrix && r.matrix.transforms) && !r.error;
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

  // ---- Actions and the ticker -----------------------------------------------

  // Runs an action: each variable it sets has its row rewritten with the
  // new value, keeping the left side as typed, as Desmos does.
  function runUpdates(updates) {
    if (!updates || !updates.length) return;
    // Every row changes before the rows go out once, so no analysis (and no
    // ticker run) ever sees some of an action's updates without the rest.
    loading = true;
    updates.forEach(function (u) {
      var row = rows.filter(function (r) { return r.id === u.row; })[0];
      if (row && row.kind === 'matrix' && u.cells) {
        // A matrix row takes the new matrix cell by cell.
        var same = u.cells.length === row.cells.length &&
          u.cells[0].length === row.cells[0].length;
        if (same) {
          row.filling = true;
          u.cells.forEach(function (line, ri) {
            line.forEach(function (v, ci) { row.cells[ri][ci].latex(v); });
          });
          row.filling = false;
        } else {
          fillMatrix(row, u.cells.length, u.cells[0].length, u.cells);
        }
        return;
      }
      if (!row || row.kind) return;
      var latex = row.field.latex();
      var eq = latex.indexOf('=');
      if (eq < 0) return;
      row.settingSlider = true;
      row.field.latex(latex.slice(0, eq) + '=' + u.latex);
      row.settingSlider = false;
      row.playPos = null;
    });
    loading = false;
    sendRows();
  }

  // The ticker runs an action over and over, at most once per `step`
  // milliseconds, as Desmos's does. It waits for each run's results before
  // the next, so every run sees the values the last one set.
  var ticker = null;

  function addTicker(latex, step) {
    if (ticker) return ticker;
    var el = document.createElement('div');
    el.id = 'ticker';
    el.innerHTML =
      '<button class="tick-play" title="Run the ticker"><span class="tri"></span><span class="bars"></span></button>' +
      '<div class="tick-body"><div class="tick-line"><span class="tick-label">Run</span>' +
      '<span class="tick-field"></span></div>' +
      '<div class="tick-line"><span class="tick-label">every</span><span class="tick-step"></span>' +
      '<span class="tick-label">ms</span></div>' +
      '<div class="tick-error"></div></div>' +
      '<button class="remove" title="Delete ticker">&#x2715;</button>';
    list.parentNode.insertBefore(el, list);
    ticker = {
      id: nextId++, el: el, playing: false, waiting: false, last: 0, result: null,
      field: MQ.MathField(el.querySelector('.tick-field'), Object.assign({}, MATH_OPTIONS, {
        handlers: { edit: function () { sendRows(); } }
      })),
      step: MQ.MathField(el.querySelector('.tick-step'), Object.assign({}, MATH_OPTIONS, {
        handlers: { edit: function () { sendRows(); } }
      }))
    };
    ticker.field.latex(latex);
    ticker.step.latex(step);
    el.querySelector('.tick-play').addEventListener('click', function () { toggleTicker(); });
    el.querySelector('.remove').addEventListener('click', function () { removeTicker(); sendRows(); });
    return ticker;
  }

  function removeTicker() {
    if (!ticker) return;
    ticker.el.parentNode.removeChild(ticker.el);
    ticker = null;
  }

  function toggleTicker() {
    if (!ticker) return;
    ticker.playing = !ticker.playing;
    ticker.el.classList.toggle('playing', ticker.playing);
    if (ticker.playing) {
      ticker.last = 0;
      requestAnimationFrame(tickerFrame);
    }
  }

  function tickerStep() {
    var v = Number(ticker.step.latex().replace(/\\left|\\right|[{}]/g, ''));
    return isFinite(v) && v > 0 ? v : 0;
  }

  function tickerFrame(now) {
    if (!ticker || !ticker.playing) return;
    if (!ticker.waiting && now - ticker.last >= tickerStep()) {
      var r = ticker.result;
      var acts = r && r.kind === 'action' && !r.error;
      // Python scripts set to run on the ticker run each tick too.
      var scripts = window.scriptRows && window.scriptRows.ticking();
      if (acts || scripts) {
        ticker.last = now;
        if (acts) runUpdates(r.updates);
        if (scripts) window.scriptRows.tick();
      }
    }
    requestAnimationFrame(tickerFrame);
  }

  function showTickerResult(r) {
    ticker.waiting = false;
    ticker.result = r || null;
    var error = r && r.error ? r.error :
      r && r.kind !== 'action' && r.kind !== 'empty' ? 'The ticker runs an action, like a \u2192 a+1' : '';
    ticker.el.classList.toggle('has-error', !!error);
    ticker.el.querySelector('.tick-error').textContent = error;
  }

  // ---- On-screen keypad ------------------------------------------------------

  // The keys type into whichever field was focused last, the way Desmos's
  // keypad does; pressing one never takes the focus away from it.
  var lastField = null;
  document.addEventListener('focusin', function (e) {
    var f = e.target.closest && e.target.closest('.mq-editable-field');
    if (f) lastField = f;
  });
  function currentField() {
    var mf = lastField && document.body.contains(lastField) && MQ(lastField);
    if (mf) return mf;
    focusRow(Math.max(0, activeIndex()));
    return lastField && MQ(lastField);
  }

  // Each key is [label, action, class]. Actions: t: types text as if from
  // the keyboard, c: a MathQuill command, w: writes LaTeX, k: a keystroke,
  // and fn/abc/123/shift switch panels.
  var MAIN_KEYS = [
    ['<i>x</i>', 't:x'], ['<i>y</i>', 't:y'], ['<i>a</i><sup>2</sup>', 'w:^2'], ['<i>a</i><sup>b</sup>', 'c:^'], null,
    ['7', 't:7'], ['8', 't:8'], ['9', 't:9'], ['\u00f7', 'c:/'], null,
    ['functions', 'fn', 'dark wide2'],
    ['(', 't:('], [')', 't:)'], ['&lt;', 't:<'], ['&gt;', 't:>'], null,
    ['4', 't:4'], ['5', 't:5'], ['6', 't:6'], ['\u00d7', 't:*'], null,
    ['\u2190', 'k:Left', 'dark'], ['\u2192', 'k:Right', 'dark'],
    ['|<i>a</i>|', 'c:|'], [',', 't:,'], ['\u2264', 'c:\\le'], ['\u2265', 'c:\\ge'], null,
    ['1', 't:1'], ['2', 't:2'], ['3', 't:3'], ['\u2212', 't:-'], null,
    ['\u232b', 'k:Backspace', 'dark wide2'],
    ['ABC', 'abc', 'dark'], ['<i>a</i><sub>b</sub>', 'c:_'], ['\u221a', 'c:\\sqrt'], ['\u03c0', 'c:\\pi'], null,
    ['0', 't:0'], ['.', 't:.'], ['=', 't:='], ['+', 't:+'], null,
    ['\u21b5', 'k:Enter', 'blue wide2']
  ];
  var ABC_KEYS = 'qwertyuiop'.split('').concat('asdfghjkl'.split('')).map(function (ch) {
    return ['<i>' + ch + '</i>', 't:' + ch, 'letter'];
  });
  ABC_KEYS.push(['\u03b8', 'c:\\theta']);
  ABC_KEYS.push(['\u21e7', 'shift', 'dark']);
  'zxcvbnm'.split('').forEach(function (ch) { ABC_KEYS.push(['<i>' + ch + '</i>', 't:' + ch, 'letter']); });
  ABC_KEYS.push(['\u232b', 'k:Backspace', 'dark wide2']);
  ABC_KEYS.push(['123', '123', 'dark wide2'], ['<i>a</i><sub>b</sub>', 'c:_'], ['!', 't:!'],
    ['[', 't:['], [']', 't:]'], ['{', 't:{'], ['~', 'c:\\sim'], ['\u21b5', 'k:Enter', 'blue wide2']);

  // Named functions are typed out, so they come out exactly as typing them
  // would.
  function named(list) {
    return list.split(' ').map(function (n) { return [n, 'f:' + n]; });
  }
  var FUNCTION_GROUPS = [
    ['TRIG FUNCTIONS', named('sin cos tan csc sec cot')],
    ['INVERSE TRIG', named('arcsin arccos arctan arccsc arcsec arccot')],
    ['HYPERBOLIC', named('sinh cosh tanh csch sech coth')],
    ['STATISTICS', named('mean median min max total length')],
    ['LIST OPERATIONS', named('join sort unique').concat([['for', 't: for ']])],
    ['CALCULUS', [['d/dx', 'w:\\frac{d}{dx}'], ['\u2202/\u2202x', 'w:\\frac{\\partial}{\\partial x}'], ['\u2207', 'c:\\nabla'], ['f\u2032', "t:'"], ['\u03a3', 'c:\\sum'], ['\u220f', 'c:\\prod'],
      ['\u222b', 'c:\\int'], ['\u221e', 'c:\\infty'], ['exp', 'f:exp'], ['ln', 'f:ln'], ['log', 'f:log']]],
    ['NUMBER THEORY', named('gcd lcm mod').concat([['floor', 'c:\\floor'], ['ceil', 'c:\\ceil']], named('round'), [['abs', 'c:|']], named('sign nCr nPr'), [['n!', 't:!']])],
    ['GEOMETRY', named('polygon distance midpoint segment line ray vector circle arc angle intersection parallel perpendicular glider area reflect rotate translate dilate')],
    ['COMPLEX', named('real imag conj arg')],
    ['MATRICES', named('det inv transpose rref trace rank eigenvalues eigenvectors identity')],
    ['FRACTALS AND CHAOS', named('mandelbrot julia cobweb bifurcation lyapunov orbit')],
    ['CALCULUS TOOLS', named('taylor riemann secant newton revolve')]
  ];

  var keypad = document.getElementById('keypad');
  var keysButton = document.getElementById('keys');
  var keypadMode = 'main';
  var shifted = false;

  function keyButtons(keys) {
    return keys.map(function (k) {
      if (!k) return '<span class="gap"></span>';
      return '<button class="' + (k[2] || '') + '" data-key="' + k[1].replace(/"/g, '&quot;') + '">' +
        k[0] + '</button>';
    }).join('');
  }

  function drawKeypad() {
    var html = '';
    if (keypadMode === 'fn') {
      html += '<div class="functions">' + FUNCTION_GROUPS.map(function (g) {
        return '<h3>' + g[0] + '</h3><div class="keys">' + keyButtons(g[1]) + '</div>';
      }).join('') + '</div>';
    }
    html += keypadMode === 'abc' ?
      '<div class="keys abc">' + keyButtons(ABC_KEYS) + '</div>' :
      '<div class="keys main">' + keyButtons(MAIN_KEYS) + '</div>';
    keypad.innerHTML = html;
    if (keypadMode === 'abc') {
      keypad.querySelectorAll('.letter').forEach(function (b) {
        var ch = b.dataset.key.slice(2);
        if (shifted) ch = ch.toUpperCase();
        b.dataset.key = 't:' + ch;
        b.innerHTML = '<i>' + ch + '</i>';
      });
      keypad.querySelector('[data-key="shift"]').classList.toggle('held', shifted);
    }
    if (keypadMode === 'fn') keypad.querySelector('[data-key="fn"]').classList.add('held');
  }

  function showKeypad(open) {
    keypad.classList.toggle('open', open);
    keysButton.classList.toggle('on', open);
    keysButton.title = (open ? 'Hide' : 'Show') + ' keypad (Ctrl+Alt+K)';
    if (open) drawKeypad();
    try { localStorage.setItem('keypad', open ? '1' : ''); } catch (e) { /* storage is optional */ }
  }

  function pressKey(action) {
    if (action === 'fn' || action === 'abc' || action === '123') {
      keypadMode = action === '123' || keypadMode === action ? 'main' : action;
      shifted = false;
      drawKeypad();
      return;
    }
    if (action === 'shift') {
      shifted = !shifted;
      drawKeypad();
      return;
    }
    var mf = currentField();
    if (!mf) return;
    var arg = action.slice(2);
    switch (action[0]) {
      case 't': mf.typedText(arg); break;
      case 'c': mf.cmd(arg); break;
      case 'w': mf.write(arg); break;
      case 'k':
        // MathQuill's keystroke() skips the enter handler, so ↵ calls it
        // through the (vendored, pinned) controller to make the next row.
        if (arg === 'Enter') {
          mf.__controller.handle('enter');
        } else {
          mf.keystroke(arg);
        }
        break;
      case 'f': mf.typedText(arg); mf.typedText('('); break;
    }
    // A function is picked once, and a capital is typed once, as in Desmos.
    if (keypadMode === 'fn' && action !== 'fn') {
      keypadMode = 'main';
      drawKeypad();
    } else if (shifted && action[0] === 't') {
      shifted = false;
      drawKeypad();
    }
  }

  // Holding an arrow or backspace repeats it.
  var repeat = null;
  function stopRepeat() { clearTimeout(repeat); clearInterval(repeat); repeat = null; }
  keypad.addEventListener('mousedown', function (e) {
    e.preventDefault();
    var b = e.target.closest('button');
    if (!b) return;
    var action = b.dataset.key;
    pressKey(action);
    if (/^k:(Left|Right|Backspace)$/.test(action)) {
      stopRepeat();
      repeat = setTimeout(function () {
        repeat = setInterval(function () { pressKey(action); }, 60);
      }, 400);
    }
  });
  document.addEventListener('mouseup', stopRepeat);
  keysButton.addEventListener('mousedown', function (e) {
    e.preventDefault();
    showKeypad(!keypad.classList.contains('open'));
  });
  try { if (localStorage.getItem('keypad')) showKeypad(true); } catch (e) { /* storage is optional */ }

  // ---- Importing a Desmos graph -------------------------------------------

  // A desmos.com link, or the text Calc.getState() gives. The engine checks
  // it properly; this only decides whether a paste is meant as a graph.
  function looksLikeDesmos(text) {
    text = text.trim();
    return /^(https?:\/\/)?(www\.)?desmos\.com\/calculator\/\w+\S*$/.test(text) ||
      (text.charAt(0) === '{' && text.indexOf('"expressions"') >= 0);
  }

  var importBox = document.getElementById('import');
  var importText = importBox.querySelector('textarea');
  function openImport() {
    importText.value = '';
    importBox.classList.add('open');
    importText.focus();
  }
  function closeImport() {
    importBox.classList.remove('open');
    focusRow(Math.max(0, activeIndex()));
  }
  importBox.addEventListener('mousedown', function (e) {
    if (e.target === importBox) { e.preventDefault(); closeImport(); }
  });
  importBox.querySelector('.cancel').addEventListener('click', closeImport);
  importBox.querySelector('.go').addEventListener('click', function () {
    var text = importText.value;
    if (!text.trim()) return;
    closeImport();
    send({ type: 'paste', text: text });
  });

  // Export: the engine sends the graph as Desmos's Calc.setState takes it,
  // and the box shows it ready to copy into desmos.com's console.
  var exportBox = document.getElementById('export');
  var exportText = exportBox.querySelector('textarea');
  function closeExport() {
    exportBox.classList.remove('open');
    focusRow(Math.max(0, activeIndex()));
  }
  function showExport(reply) {
    exportText.value = 'Calc.setState(' + reply.state + ')';
    var site = reply.threeD ? 'desmos.com/3d' : 'desmos.com/calculator';
    exportBox.querySelector('.site').textContent = site;
    var list = exportBox.querySelector('.warnings');
    list.innerHTML = '';
    reply.warnings.forEach(function (w) {
      var li = document.createElement('li');
      li.textContent = w;
      list.appendChild(li);
    });
    exportBox.querySelector('.go').textContent = 'Copy';
    exportBox.classList.add('open');
    exportText.focus();
    exportText.select();
  }
  exportBox.addEventListener('mousedown', function (e) {
    if (e.target === exportBox) { e.preventDefault(); closeExport(); }
  });
  exportBox.querySelector('.cancel').addEventListener('click', closeExport);
  exportBox.querySelector('.go').addEventListener('click', function () {
    exportText.focus();
    exportText.select();
    var copied = false;
    try { copied = document.execCommand('copy'); } catch (err) { copied = false; }
    this.textContent = copied ? 'Copied' : 'Press Ctrl+C';
  });

  // Ctrl+V of a Desmos graph anywhere opens it, instead of typing it in.
  document.addEventListener('paste', function (e) {
    if (e.target === importText) return;
    var text = e.clipboardData && e.clipboardData.getData('text/plain');
    if (!text || !looksLikeDesmos(text)) return;
    e.preventDefault();
    e.stopPropagation();
    send({ type: 'paste', text: text });
  }, true);

  var toast = document.getElementById('toast');

  // ---- Keyboard shortcuts, as Desmos lists them under Ctrl+/ ---------------

  // Every function the calculator knows, with an example of each, for the
  // help box's Functions tab.
  var FUNCTION_REFERENCE = [
    ['GRAPHING', [
      ['y=x^2', 'Curve; x=y^2 works too'], ['x^2+y^2=25', 'Implicit equation'],
      ['y>x^2', 'Inequality, shaded'], ['r=2\\sin\\left(3\\theta\\right)', 'Polar curve'],
      ['\\left(\\cos t,\\sin t\\right)', 'Parametric curve'],
      ['y=x^2\\left\\{x>0\\right\\}', 'Restriction'],
      ['z=x\\left\\{0\\le x\\le 2\\pi\\ \\operatorname{and}\\ y\\ge 0\\right\\}', 'Both must hold: type and, or use {…}{…}. A comma, {a, b}, or "or" means either'],
      ['\\left\\{x<0:-x,x\\right\\}', 'Piecewise: type {x<0:-x,x}. It stacks at the colon; a comma starts the next line, ↑ ↓ move between lines. Solve works on it'],
      ['y_1\\sim mx_1+b', 'Regression: fits m and b'],
      ['\\hat{k}=2', 'A letter with a hat is a name of its own (type hat, then the letter)'],
      ["y'=x-y", 'Slope field, with solution curves through the points under it (drag them)'],
      ["y''=-y", "Any order up to 6; set y'(x\u2080) under it"],
      ["\\left(y'\\right)^2+y^2=1", "Not solved for y': every branch is drawn"],
      ["x'=y,y'=-x", 'System: direction field and trajectories from t = 0'],
      ['a\\to a+1', 'Action (type ->)']]],
    ['TRIG (RADIANS)', [
      ['\\sin x,\\ \\cos x,\\ \\tan x', 'Also csc, sec, cot'],
      ['\\arcsin x,\\ \\sin^{-1}x', 'Inverses; also arccos, arctan, arccsc, arcsec, arccot'],
      ['\\arctan\\left(b,a\\right)', 'Angle of the point (a, b)'],
      ['\\sinh x,\\ \\operatorname{arcsinh}x', 'Hyperbolic: sinh to coth and their inverses']]],
    ['POWERS AND LOGS', [
      ['e^x,\\ \\exp\\left(x\\right)', 'Exponential'], ['\\ln x', 'Natural log'],
      ['\\log x', 'Log base 10'], ['\\log_2x', 'Log base 2'],
      ['\\sqrt{x},\\ \\sqrt[3]{x}', 'Square and nth roots (type sqrt, nthroot)'], ['n!', 'Factorial']]],
    ['NUMBERS', [
      ['\\left|x\\right|', 'Absolute value (type | or abs)'],
      ['\\left\\lfloor x\\right\\rfloor ,\\ \\left\\lceil x\\right\\rceil ', 'Floor and ceiling (type floor, ceil)'],
      ['\\operatorname{round}\\left(x,2\\right)', 'Round, optionally to places'],
      ['\\operatorname{sign}\\left(x\\right)', 'Sign: -1, 0 or 1'],
      ['\\operatorname{mod}\\left(a,b\\right)', 'Remainder'],
      ['\\operatorname{gcd}\\left(a,b\\right)', 'Also lcm'],
      ['\\operatorname{nCr}\\left(5,2\\right)', 'Combinations; nPr for permutations']]],
    ['STATISTICS', [
      ['\\operatorname{mean}\\left(L\\right)', 'Also median'],
      ['\\min\\left(L\\right),\\ \\max\\left(L\\right)', 'Smallest and largest'],
      ['\\operatorname{total}\\left(L\\right)', 'Sum of a list'],
      ['\\operatorname{length}\\left(L\\right)', 'Number of elements; count works too'],
      ['\\operatorname{stdev}\\left(L\\right)', 'Sample standard deviation; stdevp for the population'],
      ['\\operatorname{var}\\left(L\\right)', 'Sample variance; varp for the population'],
      ['\\operatorname{mad}\\left(L\\right)', 'Mean absolute deviation'],
      ['\\operatorname{quartile}\\left(L,1\\right)', 'Quartile 0 to 4 (the median of each half, as on a TI-84)'],
      ['\\operatorname{quantile}\\left(L,0.9\\right)', 'Quantile p from 0 to 1, interpolated'],
      ['\\operatorname{cov}\\left(X,Y\\right)', 'Sample covariance; covp for the population'],
      ['\\operatorname{corr}\\left(X,Y\\right)', "Pearson's r; spearman for rank correlation"],
      ['\\operatorname{stats}\\left(L\\right)', 'Summary: n, mean, SDs, five-number summary, IQR, outliers (also \u03a3 stats on a list)'],
      ['\\operatorname{freq}\\left(L,F\\right)', 'Frequency table: each value of L repeated F times, for any function here'],
      ['\\operatorname{random}\\left(5\\right)', 'Random numbers 0 to 1; random() for one, random(L, n) picks from L, a last number seeds it; the dice button draws again'],
      ['\\operatorname{shuffle}\\left(L\\right)', 'Random order']]],
    ['STATISTICAL PLOTS', [
      ['\\operatorname{histogram}\\left(L,2\\right)', 'Bins of width 2 (1 if left out); under the row: Left or Center bins, Count, Relative or Density'],
      ['\\operatorname{dotplot}\\left(L\\right)', 'Stacked dots; dotplot(L, w) bins them'],
      ['\\operatorname{boxplot}\\left(L\\right)', 'Box plot; under the row: offset, height, and outliers as dots'],
      ['y_1\\sim mx_1+b', 'Regressions with R\u00b2; a table\u2019s Statistics menu writes them for you']]],
    ['DISTRIBUTIONS', [
      ['\\operatorname{normaldist}\\left(\\mu,\\sigma\\right)', 'Normal (0, 1 if left out); a row draws it, with Find Cumulative Probability under it'],
      ['\\operatorname{tdist}\\left(\\nu\\right),\\ \\operatorname{chisqdist}\\left(k\\right),\\ \\operatorname{fdist}\\left(d_1,d_2\\right)', 't, \u03c7\u00b2 and F'],
      ['\\operatorname{binomialdist}\\left(n,p\\right),\\ \\operatorname{poissondist}\\left(\\lambda\\right)', 'Discrete ones are drawn as bars; also geodist(p)'],
      ['\\operatorname{uniformdist}\\left(a,b\\right),\\ \\operatorname{expdist}\\left(\\lambda\\right)', 'Also gammadist(k, \u03b8) and betadist(\u03b1, \u03b2)'],
      ['D.\\operatorname{pdf}\\left(x\\right)', 'Density (or P(X = x) for a discrete one)'],
      ['D.\\operatorname{cdf}\\left(x\\right),\\ D.\\operatorname{cdf}\\left(a,b\\right)', 'P(X \u2264 x) and P(a \u2264 X \u2264 b)'],
      ['D.\\operatorname{random}\\left(100\\right)', '100 draws'],
      ['\\operatorname{quantile}\\left(D,0.975\\right)', 'Inverse cdf; mean, median, stdev and var of D work too']]],
    ['TESTS AND INTERVALS', [
      ['\\operatorname{ttest}\\left(L,\\mu_0\\right)', 'One-sample t-test; pick <, \u2260 or > under the row'],
      ['\\operatorname{ittest}\\left(A,B\\right)', 'Two-sample t-test (Welch)'],
      ['\\operatorname{tscore}\\left(L,\\mu_0\\right)', 'The t statistic alone'],
      ['\\operatorname{ztest}\\left(L,\\mu_0,\\sigma\\right)', 'z-test with \u03c3 known'],
      ['\\operatorname{proptest}\\left(x,n,p_0\\right)', 'One-proportion z-test: x successes in n trials; twoproptest(x\u2081, n\u2081, x\u2082, n\u2082)'],
      ['\\operatorname{chisqgof}\\left(O,E\\right)', '\u03c7\u00b2 goodness of fit: observed and expected counts'],
      ['\\operatorname{chisqtest}\\left(R_1,R_2\\right)', '\u03c7\u00b2 test of independence, one list per row of counts'],
      ['\\operatorname{tinterval}\\left(L,0.95\\right)', 'Confidence interval for a mean; ittinterval(A, B, C) for a difference'],
      ['\\operatorname{zinterval}\\left(L,\\sigma,0.95\\right)', 'z interval with \u03c3 known'],
      ['\\operatorname{propinterval}\\left(x,n,0.95\\right)', 'For a proportion; twopropinterval for a difference']]],
    ['LISTS', [
      ['\\left[1,2,3\\right],\\ \\left[1...10\\right]', 'Lists and ranges'],
      ['L\\left[2\\right],\\ L\\left[2...4\\right]', 'Element (from 1) and slice'],
      ['L\\left[L>0\\right]', 'Filter: the elements where a condition holds'],
      ['\\left[n^2\\ \\operatorname{for}\\ n=\\left[1...5\\right]\\right]', 'Comprehension'],
      ['\\operatorname{sort}\\left(L\\right)', 'Sort; sort(L, keys) sorts by keys'],
      ['\\operatorname{join}\\left(A,B\\right)', 'Join lists'],
      ['\\operatorname{unique}\\left(L\\right)', 'Drop repeats']]],
    ['CALCULUS', [
      ['\\frac{d}{dx}\\sin\\left(x^2\\right)', 'Derivative (exact)'], ["f'\\left(x\\right)", "Also f''"],
      ['\\frac{d^2}{dx^2}x^4', 'Higher derivatives'],
      ['\\frac{\\partial}{\\partial y}x^2y^3', 'Partial derivative (type partial for \u2202); other letters are held constant'],
      ['\\frac{\\partial^2}{\\partial x\\partial y}x^2y^3', 'Mixed partials'],
      ['\\nabla\\left(x^2+y^2\\right)', 'Gradient (type nabla for \u2207)'],
      ['\\frac{\\partial u}{\\partial t}=\\alpha\\frac{\\partial^2u}{\\partial x^2}', 'A PDE (or u_{t}=u_{xx}): Solve solves heat, wave, Laplace and first-order ones'],
      ['u\\left(0,t\\right)=0,\\ u\\left(x,0\\right)=f\\left(x\\right)', 'Conditions for a PDE, each in its own row: ends, start, and u_{t}(x,0) for waves'],
      ['\\sum_{n=1}^{10}n^2', 'Sum (type sum); prod for products'],
      ['\\int_0^1x^2dx', 'Integral (type int)'],
      ['\\int_0^{\\infty}e^{-x}dx', 'Type infinity (or infty) for \u221e, as in improper integrals and bounds'],
      ['\\sum_{n=1}^{\\infty}\\frac{1}{n^2}', 'Infinite sums and products; divergent ones show \u221e or undefined'],
      ['\\lim_{x\\to0}\\frac{\\sin x}{x}', 'Limit (type lim_, or ;lim+ / ;lim- for one side); Solve finds it exactly'],
      ['\\lim_{x\\to0^+}\\frac{1}{x}', 'One side: ^ then + or \u2212 after the point'],
      ['\\mathcal{F}\\left\\{e^{-\\left|x\\right|}\\right\\}', 'Transforms: ;ft Fourier, ;lt Laplace, ;zt Z, ;mt Mellin, ;hil Hilbert, ;hank Hankel (;ift, ;ilt, ;izt for inverses); press Solve']]],
    ['POINTS AND GEOMETRY', [
      ['p=\\left(1,2\\right),\\ p.x', 'Point and its coordinates'],
      ['\\operatorname{distance}\\left(p,q\\right)', 'Distance between points'],
      ['\\operatorname{midpoint}\\left(p,q\\right)', 'Midpoint'],
      ['\\operatorname{polygon}\\left(\\left(0,0\\right),\\left(4,0\\right),\\left(2,3\\right)\\right)', 'Filled polygon']]],
    ['COMPLEX NUMBERS', [
      ['3+2i,\\ e^{i\\pi}', 'i is the imaginary unit'],
      ['\\operatorname{Re}\\left(z\\right),\\ \\operatorname{Im}\\left(z\\right)', 'Real and imaginary parts (also real, imag)'],
      ['\\operatorname{conj}\\left(z\\right),\\ \\overline{z}', 'Conjugate (type bar for the bar)'],
      ['\\operatorname{arg}\\left(z\\right)', 'Angle in (\u2212\u03c0, \u03c0] (also Arg)'],
      ['\\left|z\\right|', 'Modulus, the size'],
      ['z^2+1', 'A row in z colors the plane by its value (hold the circle for Grid)'],
      ['\\sin z,\\ \\ln z', 'Also cos, tan, sinh, cosh, tanh, log, exp, sqrt']]],
    ['MATRICES (+ THEN MATRIX, OR TYPE matrix)', [
      ['\\det\\left(A\\right)', 'Determinant'],
      ['A^{-1},\\ \\operatorname{inv}\\left(A\\right)', 'Inverse'],
      ['A^T,\\ \\operatorname{transpose}\\left(A\\right)', 'Transpose'],
      ['AB,\\ 2A,\\ A+B,\\ A^3', 'Products, sums and whole-number powers'],
      ['\\operatorname{rref}\\left(A\\right)', 'Reduced row echelon form; also rank'],
      ['\\operatorname{trace}\\left(A\\right)', 'Sum of the diagonal'],
      ['\\operatorname{eigenvalues}\\left(A\\right)', 'Eigenvalues, complex ones too'],
      ['\\operatorname{eigenvectors}\\left(A\\right)', 'Eigenvectors as columns, drawn as arrows'],
      ['A\\left(1,2\\right),\\ A\\left(\\cos t,\\sin t\\right)', 'A point or curve moved by A'],
      ['A\\left[2,1\\right]', 'Entry in row 2, column 1'],
      ['\\operatorname{identity}\\left(3\\right)', 'Identity matrix'],
      ['B=\\begin{bmatrix}1&2\\\\3&4\\end{bmatrix}', 'Type matrix anywhere for one in place: Enter for the next row, Shift+Enter adds a row, Shift+Space a column'],
      ['V\\to V+aA', 'An action can set a matrix to a new one']]],
    ['CALCULUS TOOLS (+ THEN CALCULUS TOOL ADDS ONE WITH SLIDERS)', [
      ['\\operatorname{taylor}\\left(f,0,5\\right)', 'Taylor polynomial of f about 0, degree 5, with the error shaded'],
      ['\\operatorname{riemann}\\left(f,0,2,10\\right)', 'Riemann sum, 10 strips; hold the colour circle for left, right, mid, trapezoid, Simpson, upper, lower'],
      ['\\operatorname{secant}\\left(f,1,h\\right)', 'Secant through x = 1 and 1 + h; the tangent as h \u2192 0'],
      ['\\operatorname{newton}\\left(f,1,5\\right)', "Newton's method from 1, 5 steps"],
      ['\\varepsilon\\delta\\left(f,2,0.5\\right)', 'Type epsilondelta: the band f(2) \u00b1 \u03b5 and the \u03b4 that keeps f inside it'],
      ['\\operatorname{revolve}\\left(f,0,4\\right)', 'In 3D: the solid made by turning f about an axis, with slices and the exact volume'],
      ['\\operatorname{spline}\\left(P\\right)', 'The smooth curve through every point of a list P, flat or 3D, in order; closes up when the last point is the first'],
      ['\\operatorname{curvefit}\\left(P,3\\right)', 'The degree-3 curve closest to points with noise in them (least squares), with its formula in t']]],
    ['GEOMETRY (PRESS GEO FOR THE TOOLBAR)', [
      ['\\operatorname{segment}\\left(A,B\\right)', 'Segment; also line, ray and vector(A, B). A segment shows its length'],
      ['\\operatorname{circle}\\left(C,r\\right)', 'Circle by centre and radius, a point on it, or a segment as long as the radius; arc(A, B, C)'],
      ['\\alpha=\\operatorname{angle}\\left(A,B,C\\right)', 'The angle at B (degrees in degree mode), drawn with a mark; directedangle goes counterclockwise'],
      ['\\operatorname{intersection}\\left(l,c\\right)', 'Where two lines, segments, circles or arcs meet'],
      ['\\operatorname{perpendicular}\\left(l,P\\right)', 'The line through P at right angles to l; also parallel and anglebisector'],
      ['\\operatorname{glider}\\left(c,0.25\\right)', 'A point a quarter of the way round c; drag it along'],
      ['\\operatorname{area}\\left(p\\right)', 'Area of a polygon or circle; also perimeter, vertices, segments, angles'],
      ['\\operatorname{rotate}\\left(p,C,90\\right)', 'Also translate(o, A, B), reflect(o, l) and dilate(o, C, k)']]],
    ['FRACTALS AND ITERATION', [
      ['z_{n+1}=z_n^{2}+c', 'Any recurrence draws a fractal. With no row defining c, c is each point and z starts at 0; + \u2192 fractal has more'],
      ['z_{0}=c', 'Where z starts, for the fractal z_{n+1} = \u2026 (may read c, x and y)'],
      ['c=-0.8+0.156i', 'With c defined, z starts at each point instead: a Julia set'],
      ['z_{n+1}=z_n^{2}+c+pz_{n-1}', 'A formula can also use the term before, z_{n-1}, and n'],
      ['z_{n+1}=z_n-\\frac{z_n^{3}-1}{3z_n^{2}}', 'Without c, z starts at each point; colored by how fast it settles (Newton\u2019s method)'],
      ['', 'Hold a fractal\u2019s color circle for its gradient, colors, iterations and bailout'],
      ['\\operatorname{mandelbrot}\\left(\\right)', 'Mandelbrot set, sharp however far you zoom; mandelbrot(n) sets the iterations'],
      ['\\operatorname{julia}\\left(-0.8+0.156i\\right)', 'Julia set of z^2+c; julia(c, n) sets the iterations'],
      ['\\operatorname{cobweb}\\left(f,0.2,30\\right)', 'Cobweb of x \u2192 f(x) from 0.2, 30 steps; f(x) = \u2026 on its own row'],
      ['\\operatorname{bifurcation}\\left(f,0.5\\right)', 'Where x \u2192 f(r, x) settles, r along the x axis; f(r, x) = \u2026 on its own row'],
      ['p_{n+1}=p_n^{8}+c', 'In a 3D graph, p is a point: the Mandelbulb, ray traced in the box. + \u2192 fractal has more 3D fractals'],
      ['\\operatorname{boxfold}\\left(p\\right),\\ \\operatorname{spherefold}\\left(p\\right)', 'The Mandelbox\u2019s folds of a 3D point: s spherefold(boxfold(p_n)) + c'],
      ['\\operatorname{qpow}\\left(p,2\\right)', 'A 3D point as the quaternion x + yi + zj, to a power: quaternion Julia sets']]]
  ];

  var shortcuts = document.getElementById('shortcuts');
  var functionsTab = shortcuts.querySelector('.tab.functions');
  function showHelpTab(name) {
    shortcuts.querySelectorAll('.tabs [data-tab]').forEach(function (b) {
      b.classList.toggle('on', b.dataset.tab === name);
    });
    shortcuts.querySelectorAll('.tab').forEach(function (t) { t.classList.toggle('on', t.classList.contains(name)); });
    if (name === 'functions' && !functionsTab.firstChild) {
      functionsTab.innerHTML = FUNCTION_REFERENCE.map(function (g) {
        return '<h3>' + g[0] + '</h3><table>' + g[1].map(function (f) {
          return '<tr><td><span class="ref-math"></span></td><td></td></tr>';
        }).join('') + '</table>';
      }).join('');
      var cells = functionsTab.querySelectorAll('tr');
      var i = 0;
      FUNCTION_REFERENCE.forEach(function (g) {
        g[1].forEach(function (f) {
          var tr = cells[i++];
          tr.children[1].textContent = f[1];
          var m = tr.querySelector('.ref-math');
          m.textContent = f[0];
          MQ.StaticMath(m);
        });
      });
    }
  }
  function openHelp(tab) {
    showHelpTab(tab || 'keys');
    shortcuts.classList.add('open');
  }
  shortcuts.addEventListener('mousedown', function (e) {
    var tab = e.target.closest('[data-tab]');
    if (tab) { e.preventDefault(); showHelpTab(tab.dataset.tab); return; }
    if (e.target === shortcuts || e.target.closest('.close')) {
      e.preventDefault();
      shortcuts.classList.remove('open');
    }
  });
  document.getElementById('help').addEventListener('mousedown', function (e) {
    e.preventDefault();
    if (shortcuts.classList.contains('open')) shortcuts.classList.remove('open'); else openHelp();
  });

  // The row (or table) the focus is in.
  function focusedRow() {
    var el = document.activeElement && document.activeElement.closest &&
      document.activeElement.closest('.row');
    return rows.filter(function (r) { return r.el === el; })[0] || rows[activeIndex()] || null;
  }

  // Typing " into an empty expression makes it a note, as in Desmos.
  function replaceWithNote(row) {
    var i = indexOf(row);
    row.el.parentNode.removeChild(row.el);
    rows.splice(i, 1);
    var note = addNote(i, '');
    renumber();
    note.text.focus();
    sendRows();
  }

  function replaceWithFolder(row) {
    var i = indexOf(row);
    row.el.parentNode.removeChild(row.el);
    rows.splice(i, 1);
    var f = addFolder(i, '');
    f.title.focus();
    sendRows();
  }

  function replaceWithTicker(row) {
    var i = indexOf(row);
    row.el.parentNode.removeChild(row.el);
    rows.splice(i, 1);
    if (rows.length === 0) addRow('', 0);
    renumber();
    addTicker('', '0').field.focus();
    sendRows();
  }

  // Ctrl+Shift+C: a copy of the row right below it, as in Desmos.
  function duplicateRow(row) {
    if (!row) return;
    var i = indexOf(row);
    var copy;
    if (row.kind === 'note') {
      copy = addNote(i + 1, row.text.value);
    } else if (!row.kind) {
      copy = addRow(row.field.latex(), i + 1);
      applyStyle(copy, styleOf(row));
    } else {
      showToast('Only expressions and notes can be duplicated so far');
      return;
    }
    copy.inFolder = row.inFolder;
    renumber();
    if (copy.field) copy.field.focus(); else copy.text.focus();
    lastChange = 0;
    sendRows();
  }

  // Ctrl+Shift+L: clears every row, as in Desmos (Ctrl+Z brings them back).
  function clearAll() {
    rows.slice().forEach(function (r) {
      if (r.playing) togglePlay(r);
      r.el.parentNode.removeChild(r.el);
    });
    rows = [];
    nextColor = 0;
    addRow('', 0).field.focus();
    renumber();
    lastChange = 0;
    sendRows();
  }

  // Alt+Shift+M picks the row up; the arrow keys move it and Enter or Esc
  // puts it down, as in Desmos.
  var movingRow = null;
  function moveRowBy(row, by) {
    var i = indexOf(row);
    var j = i + by;
    if (row.kind === 'folder' || j < 0 || j >= rows.length) return;
    rows.splice(i, 1);
    rows.splice(j, 0, row);
    var after = rows[j + 1];
    if (after) list.insertBefore(row.el, after.el); else list.appendChild(row.el);
    row.inFolder = undefined;
    renumber();
    lastChange = 0;
    sendRows();
    row.el.scrollIntoView({ block: 'nearest' });
  }
  document.addEventListener('keydown', function (e) {
    if (!movingRow) return;
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault();
      e.stopPropagation();
      moveRowBy(movingRow, e.key === 'ArrowUp' ? -1 : 1);
    } else if (e.key === 'Enter' || e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      movingRow.el.classList.remove('moving');
      movingRow = null;
    }
  }, true);

  // The folder a row is in (or is): Alt+Up and Alt+Down close and open it.
  function folderOf(row) {
    if (!row) return null;
    if (row.kind === 'folder') return row;
    if (!row.inFolder) return null;
    for (var i = indexOf(row) - 1; i >= 0; i--) if (rows[i].kind === 'folder') return rows[i];
    return null;
  }

  function replaceWithTable(row) {
    var i = indexOf(row);
    row.el.parentNode.removeChild(row.el);
    rows.splice(i, 1);
    var t = addTable(i);
    renumber();
    tableFocus(t, 0, 0);
    sendRows();
  }

  document.addEventListener('keydown', function (e) {
    // The document view has its own shortcuts (doc.js).
    if (document.body.classList.contains('doc-view')) return;
    if (shortcuts.classList.contains('open') && (e.key === 'Escape' || e.key === '/')) {
      e.preventDefault();
      shortcuts.classList.remove('open');
      return;
    }
    if (importBox.classList.contains('open')) {
      if (e.key === 'Escape') { e.preventDefault(); closeImport(); }
      return;
    }
    if (exportBox.classList.contains('open')) {
      if (e.key === 'Escape') { e.preventDefault(); closeExport(); }
      return;
    }
    var ctrl = e.ctrlKey || e.metaKey;
    var k = e.key.toLowerCase();
    var row = focusedRow();
    var at = row ? indexOf(row) + 1 : rows.length;
    var handled = true;
    if (ctrl && !e.altKey && !e.shiftKey && (k === '/' || k === '?')) {
      openHelp();
    } else if (ctrl && e.altKey && k === 'x') {
      addRow('', at).field.focus();
      sendRows();
    } else if (ctrl && e.altKey && k === 't') {
      tableFocus(addTable(at), 0, 0);
      renumber();
      sendRows();
    } else if (ctrl && e.altKey && k === 'o') {
      addNote(at, '').text.focus();
      sendRows();
    } else if (ctrl && e.altKey && k === 'e') {
      focusRow(Math.max(0, activeIndex()));
    } else if (ctrl && e.altKey && k === 's') {
      requestSolve(row, null);
    } else if (ctrl && e.altKey && k === 'a') {
      // Curve analysis of the row: domain, extrema, asymptotes and the rest.
      requestSolve(row, 'analyze');
    } else if (ctrl && e.altKey && k === 'k') {
      showKeypad(!keypad.classList.contains('open'));
    } else if (ctrl && e.shiftKey && !e.altKey && k === 'd') {
      if (row) removeRow(row);
    } else if (ctrl && e.altKey && k === 'f') {
      addFolder(at, '').title.focus();
      sendRows();
    } else if (ctrl && e.altKey && k === 'g') {
      setMenuOpen(!settingsMenu.classList.contains('open'));
    } else if (ctrl && e.altKey && k === 'h') {
      openHelp();
    } else if (ctrl && e.shiftKey && !e.altKey && k === 'o' && row && row.swatch) {
      // The row's style menu, as holding its color circle opens it.
      if (menu.classList.contains('open') && menuRow === row) closeMenu(); else openMenu(row);
    } else if (ctrl && e.shiftKey && !e.altKey && k === 'c' && row &&
        !(window.getSelection && String(window.getSelection()))) {
      duplicateRow(row);
    } else if (ctrl && e.shiftKey && !e.altKey && k === 'l') {
      clearAll();
    } else if (!ctrl && e.altKey && e.shiftKey && (k === 'm' || e.code === 'KeyM') && row) {
      movingRow = row;
      row.el.classList.add('moving');
      showToast('Moving the row: arrow keys move it, Enter puts it down');
    } else if (!ctrl && e.altKey && e.shiftKey && (k === 'z' || e.code === 'KeyZ')) {
      send({ type: 'zoomFit' });
    } else if (!ctrl && e.altKey && !e.shiftKey && (k === 'k' || e.code === 'KeyK')) {
      showKeypad(!keypad.classList.contains('open'));
    } else if (!ctrl && e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown') && (folderOf(row) || e.shiftKey)) {
      // Alt+Up closes the folder, Alt+Down opens it; with Shift, every folder.
      var close = e.key === 'ArrowUp';
      var folders = e.shiftKey ? rows.filter(function (r) { return r.kind === 'folder'; }) : [folderOf(row)];
      folders.forEach(function (f) { f.collapsed = close; });
      renumber();
      sendRows();
      if (close && !e.shiftKey) folders[0].title.focus();
    } else if (ctrl && e.shiftKey && !e.altKey && k === 'b' && window.toggleClipToBox()) {
      // Handled: a 3D graph's Clip to box turned on or off.
    } else if (e.key === 'Escape' && !ctrl && !e.altKey && document.activeElement &&
        document.activeElement.closest && document.activeElement.closest('#list')) {
      document.activeElement.blur();
    } else {
      handled = false;
    }
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  }, true);

  // The + button offers an expression or a table, as Desmos's does.
  var addMenu = document.getElementById('add-menu');
  document.getElementById('add').addEventListener('mousedown', function (e) {
    e.stopPropagation();
    addMenu.classList.toggle('open');
  });
  addMenu.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  addMenu.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b) return;
    // Where the item was, for a submenu beside it, before the menu closes.
    var box = b.getBoundingClientRect();
    addMenu.classList.remove('open');
    var at = activeIndex() + 1 || rows.length;
    if (b.dataset.add === 'ticker') {
      addTicker('', '0').field.focus();
      sendRows();
    } else if (b.dataset.add === 'note') {
      addNote(at, '').text.focus();
      sendRows();
    } else if (b.dataset.add === 'folder') {
      addFolder(at, '').title.focus();
      sendRows();
    } else if (b.dataset.add === 'physics' && window.physicsRows) {
      window.physicsRows.add(at, null);
      sendRows();
    } else if (b.dataset.add === 'script' && window.scriptRows) {
      window.scriptRows.add(at, null).text.focus();
      sendRows();
    } else if (b.dataset.add === 'table') {
      var t = addTable(at);
      tableFocus(t, 0, 0);
      sendRows();
    } else if (b.dataset.add === 'matrix') {
      matrixFocus(addMatrix(at), 0, 0);
      sendRows();
    } else if (b.dataset.add === 'calculus' || b.dataset.add === 'fractal' || b.dataset.add === 'chaos') {
      var tools = b.dataset.add === 'fractal' ? fractalTools :
        b.dataset.add === 'chaos' ? chaosTools : calcTools;
      tools.style.top = box.top + 'px';
      tools.style.left = (box.right + 4) + 'px';
      tools.classList.add('open');
    } else {
      addRow('', at).field.focus();
    }
  });
  document.addEventListener('mousedown', function () {
    addMenu.classList.remove('open');
    calcTools.classList.remove('open');
    fractalTools.classList.remove('open');
    chaosTools.classList.remove('open');
  });

  // ---- Calculus tools ---------------------------------------------------------

  // Each tool adds its function, sliders for what it depends on, and the
  // tool row itself, with names no other row uses. {f} is the function,
  // other braces the sliders.
  var calcTools = document.getElementById('calc-tools');
  var fractalTools = document.getElementById('fractal-tools');
  var chaosTools = document.getElementById('chaos-tools');
  // Chaos: maps whose orbits wander, and differential equations whose
  // solutions do, with the plots that show it. `last` sets the last row's
  // initial points, axes and Poincaré section.
  var LORENZ = "x'=10\\left(y-x\\right),y'=x\\left(28-z\\right)-y,z'=xy-\\frac{8}{3}z";
  var CHAOS_TOOLS = {
    cobweb: {
      rows: ['{a}=3.7', '{f}\\left(x\\right)={a}x\\left(1-x\\right)', 'y=x', '{x}=0.2',
        '\\operatorname{cobweb}\\left({f},{x},40\\right)'],
      sliders: { a: [0, 4, null], x: [0, 1, null] }
    },
    bifurcation: {
      rows: ['{f}\\left(r,x\\right)=rx\\left(1-x\\right)', '\\operatorname{bifurcation}\\left({f},0.5\\right)',
        '\\operatorname{lyapunov}\\left({f}\\right)']
    },
    henon: {
      rows: ['{a}=1.4', '{b}=0.3', '{p}\\left(x,y\\right)=\\left(1-{a}x^{2}+y,{b}x\\right)',
        '\\operatorname{orbit}\\left({p},\\left(0,0\\right),20000\\right)'],
      hide: [2],
      sliders: { a: [0, 1.5, null], b: [-0.5, 0.5, null] }
    },
    standard: {
      rows: ['{d}=0.97', '{p}\\left(x,y\\right)=\\left(\\operatorname{mod}\\left(x+y+{d}\\sin x,2\\pi\\right),\\operatorname{mod}\\left(y+{d}\\sin x,2\\pi\\right)\\right)',
        '\\operatorname{orbit}\\left({p},\\left[\\left(\\pi,0.1j\\right)\\operatorname{for}j=\\left[1...62\\right]\\right],800\\right)'],
      hide: [1],
      sliders: { d: [0, 3, null] }
    },
    lorenz: {
      rows: [LORENZ],
      last: { seeds: '\\left(1,1\\right)', axes: [1, 3], derivs: ['1', ''] }
    },
    lorenzSection: {
      rows: [LORENZ],
      last: { seeds: '\\left(1,1\\right)', derivs: ['', '27'],
        section: { every: false, latex: 'z=27', points: '3000' } }
    },
    duffing: {
      rows: ["y''=-0.3y'+y-y^{3}+0.5\\cos\\left(1.2x\\right)"],
      last: { seeds: '\\left(1,0\\right)', axes: [1, 2],
        section: { every: true, latex: '\\frac{2\\pi}{1.2}', points: '5000' } }
    },
    lorenz3: {
      threeD: true, bounds: { xmin: '-25', xmax: '25', ymin: '-30', ymax: '30', zmin: '0', zmax: '55' },
      rows: [LORENZ],
      last: { seeds: '\\left(1,1,1\\right)' }
    },
    rossler3: {
      threeD: true, bounds: { xmin: '-12', xmax: '12', ymin: '-12', ymax: '12', zmin: '0', zmax: '24' },
      rows: ["x'=-y-z,y'=x+0.2y,z'=0.2+z\\left(x-5.7\\right)"],
      last: { seeds: '\\left(1,1,0\\right)', domain: ['0', '200'] }
    }
  };
  // Fractals typed as recurrences: with no row defining c, c is each point
  // of the plane; with c defined, z starts at each point.
  var FRACTAL_TOOLS = {
    mandelbrot: { rows: ['z_{n+1}=z_n^{2}+c'] },
    julia: {
      rows: ['{a}=-0.8', '{b}=0.156', 'c={a}+{b}i', 'z_{n+1}=z_n^{2}+c'],
      sliders: { a: [-2, 2, null], b: [-2, 2, null] }
    },
    multibrot: {
      rows: ['{d}=3', 'z_{n+1}=z_n^{{d}}+c'],
      sliders: { d: [2, 8, null] }
    },
    ship: {
      rows: ['z_{n+1}=\\left(\\left|\\operatorname{real}\\left(z_n\\right)\\right|+i\\left|\\operatorname{imag}\\left(z_n\\right)\\right|\\right)^{2}+c']
    },
    tricorn: { rows: ['z_{n+1}=\\operatorname{conj}\\left(z_n\\right)^{2}+c'] },
    newton3: { rows: ['z_{n+1}=z_n-\\frac{z_n^{3}-1}{3z_n^{2}}'] },
    phoenix: {
      rows: ['{p}=-0.5', 'z_{n+1}=z_n^{2}+0.5667+{p}z_{n-1}'],
      sliders: { p: [-1, 1, null] }
    },
    // 3D fractals: recurrences on 3D points, drawn by ray marching. Each
    // switches to a 3D graph and sets the box (±box) around the shape.
    mandelbulb: {
      threeD: true, box: 1.25,
      rows: ['{d}=8', 'p_{n+1}=p_n^{{d}}+c'],
      sliders: { d: [2, 16, null] }
    },
    juliabulb: {
      threeD: true, box: 1.4,
      rows: ['c=\\left(0.45,0.5,-0.2\\right)', 'p_{n+1}=p_n^{8}+c']
    },
    mandelbox: {
      threeD: true, box: 2.2,
      rows: ['{d}=-1.5', 'p_{n+1}={d}\\operatorname{spherefold}\\left(\\operatorname{boxfold}\\left(p_n\\right)\\right)+c'],
      sliders: { d: [-3, 3, null] }
    },
    quaternion: {
      threeD: true, box: 1.6,
      rows: ['c=\\left(-0.8,0.156,0\\right)', 'q_{n+1}=\\operatorname{qpow}\\left(q_n,2\\right)+c']
    },
    shipbulb: {
      threeD: true, box: 1.4,
      rows: ['p_{n+1}=\\left(\\left|p_n.x\\right|,\\left|p_n.y\\right|,p_n.z\\right)^{8}+c']
    }
  };
  var CALC_TOOLS = {
    taylor: {
      rows: ['{f}\\left(x\\right)=\\sin x', '{a}=0', '{n}=3',
        '\\operatorname{taylor}\\left({f},{a},{n}\\right)'],
      sliders: { a: [-5, 5, null], n: [0, 15, 1] }
    },
    riemann: {
      rows: ['{f}\\left(x\\right)=\\sin x+1.5', '{n}=8',
        '\\operatorname{riemann}\\left({f},0,6,{n}\\right)'],
      sliders: { n: [1, 60, 1] }
    },
    secant: {
      rows: ['{f}\\left(x\\right)=x^{2}', '{a}=1', '{h}=1',
        '\\operatorname{secant}\\left({f},{a},{h}\\right)'],
      sliders: { a: [-5, 5, null], h: [-2, 2, null] }
    },
    newton: {
      rows: ['{f}\\left(x\\right)=x^{3}-2x-5', '{x}=1', '{n}=4',
        '\\operatorname{newton}\\left({f},{x},{n}\\right)'],
      sliders: { x: [-5, 5, null], n: [0, 10, 1] }
    },
    epsilondelta: {
      rows: ['{f}\\left(x\\right)=x^{2}', '{a}=2', '{e}=0.5',
        '\\varepsilon\\delta\\left({f},{a},{e}\\right)'],
      sliders: { a: [-5, 5, null], e: [0.01, 2, null] }
    },
    revolve: {
      threeD: true,
      rows: ['{f}\\left(x\\right)=\\sqrt{x}', '\\operatorname{revolve}\\left({f},0,4\\right)'],
      tool: { slices: 6 }
    },
    spline: {
      threeD: true,
      rows: ['{p}=\\left[\\left(-4,-2,0\\right),\\left(-2,1,2\\right),\\left(0,-1,3\\right),\\left(2,2,1\\right),\\left(4,0,-1\\right)\\right]',
        '\\operatorname{spline}\\left({p}\\right)']
    },
    double: {
      threeD: true,
      rows: ['{g}\\left(x,y\\right)=4-\\frac{x^{2}+y^{2}}{2}', '{n}=6',
        '\\operatorname{riemann}\\left({g},-2,2,-2,2,{n}\\right)'],
      sliders: { n: [1, 30, 1] }
    }
  };
  // The first of these each placeholder can use without clashing.
  var CANDIDATES = {
    f: ['f', 'g', 'h', 'p', 'q', 'f_{1}', 'f_{2}', 'f_{3}'],
    g: ['g', 'h', 'p', 'q', 'g_{1}', 'g_{2}'],
    a: ['a', 'c', 'a_{1}', 'a_{2}', 'a_{3}'],
    n: ['n', 'm', 'n_{1}', 'n_{2}', 'n_{3}'],
    h: ['h', 'k', 'h_{1}', 'h_{2}'],
    x: ['x_{0}', 'x_{1}', 'x_{2}', 'x_{3}'],
    e: ['\\varepsilon', '\\varepsilon_{1}', '\\varepsilon_{2}'],
    b: ['b', 'd', 'b_{1}', 'b_{2}'],
    d: ['d', 'k', 'd_{1}', 'd_{2}'],
    p: ['P', 'Q', 'P_{1}', 'P_{2}', 'P_{3}']
  };
  function usedNames() {
    var used = {};
    rows.forEach(function (r) {
      if (!r.field || !r.field.latex) return;
      var m = /^((?:\\[a-zA-Z]+|[a-zA-Z])(?:_\{[^}]*\})?)(?:=|\\left\()/.exec(r.field.latex());
      if (m) used[m[1]] = true;
    });
    return used;
  }
  calcTools.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  fractalTools.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  chaosTools.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  chaosTools.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b) return;
    chaosTools.classList.remove('open');
    if (CHAOS_TOOLS[b.dataset.tool]) insertTool(CHAOS_TOOLS[b.dataset.tool]);
  });
  fractalTools.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b) return;
    fractalTools.classList.remove('open');
    if (FRACTAL_TOOLS[b.dataset.tool]) insertTool(FRACTAL_TOOLS[b.dataset.tool]);
  });
  calcTools.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b) return;
    calcTools.classList.remove('open');
    if (CALC_TOOLS[b.dataset.tool]) insertTool(CALC_TOOLS[b.dataset.tool]);
  });
  // Adds a tool's rows where the cursor is, with names no other row uses.
  function insertTool(spec) {
    if (spec.threeD && !document.querySelector('#mode button[data-mode="3d"].on')) {
      showMode(true);
      send({ type: 'mode', mode: '3d' });
    }
    var used = usedNames();
    var names = {};
    Object.keys(CANDIDATES).forEach(function (k) {
      names[k] = CANDIDATES[k].filter(function (c) { return !used[c]; })[0] || CANDIDATES[k][0];
    });
    // An empty row where the cursor is gets replaced.
    var at = activeIndex();
    if (at >= 0 && rows[at].field && rows[at].field.latex && rows[at].field.latex() === '' && rows.length > 1) {
      removeRow(rows[at]);
    } else {
      at = at >= 0 ? at + 1 : rows.length;
    }
    if (at < 0 || at > rows.length) at = rows.length;
    var last = null;
    loading = true;
    spec.rows.forEach(function (template, i) {
      var latex = template.replace(/\{([a-z])\}/g, function (m, k) { return names[k]; });
      var row = addRow(latex, at + i);
      // A map of the plane F(x, y) = (…, …) would draw as a vector field.
      if (spec.hide && spec.hide.indexOf(i) >= 0) {
        row.hidden = true;
        paintRow(row);
      }
      var slider = /^\{([a-z])\}=/.exec(template);
      if (slider && spec.sliders && spec.sliders[slider[1]]) {
        var s = spec.sliders[slider[1]];
        row.slider = { min: s[0], max: s[1], step: s[2] };
      }
      last = row;
    });
    if (spec.tool && last) last.toolOptions = JSON.parse(JSON.stringify(spec.tool));
    if (spec.last && last) {
      var more = JSON.parse(JSON.stringify(spec.last));
      if (more.seeds) last.seeds = more.seeds;
      if (more.axes) last.axes = more.axes;
      if (more.derivs) last.derivs = more.derivs;
      if (more.section) last.section = more.section;
      if (more.domain) last.domain = more.domain;
    }
    loading = false;
    renumber();
    sendRows();
    if (spec.box) {
      var r = String(spec.box), bounds = {};
      ['x', 'y', 'z'].forEach(function (a) { bounds[a + 'min'] = '-' + r; bounds[a + 'max'] = r; });
      send({ type: 'bounds3', bounds: bounds });
    }
    if (spec.bounds) send({ type: 'bounds3', bounds: spec.bounds });
    if (last) last.field.focus();
  }
  list.addEventListener('mousedown', function (e) {
    // Clicking the empty space under the rows adds a row, like Desmos.
    if (e.target === list) { e.preventDefault(); addRow('', rows.length).field.focus(); }
  });
  buildMenu();

  // ---- Saving and opening ---------------------------------------------------

  // The ☰ drawer: My graphs, as Desmos lists them, above the file
  // commands. The engine does the file work; the panel only asks.
  var fileMenu = document.getElementById('file-menu');
  var graphListEl = document.getElementById('graph-list');
  var graphSearch = document.getElementById('graph-search');
  var graphItems = { items: [], current: null };
  var GRAPH_TRASH = '<svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">' +
    '<path d="M2.5 4h11M6 4V2.6h4V4M4 4l.7 9.4h6.6L12 4M6.6 6.5v4.6M9.4 6.5v4.6" fill="none" ' +
    'stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>';

  function openDrawer(open) {
    if (open) {
      var panelEl = document.getElementById('panel');
      fileMenu.style.width = panelEl.getBoundingClientRect().width + 'px';
      graphSearch.value = '';
      renderGraphs();
      send({ type: 'graphList' });
    }
    fileMenu.classList.toggle('open', open);
  }
  function drawerOpen() { return fileMenu.classList.contains('open'); }

  function graphWhen(ms) {
    if (!ms) return '';
    var d = new Date(ms);
    var now = new Date();
    if (d.toDateString() === now.toDateString()) {
      return 'Today ' + d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
    }
    return d.toLocaleDateString([], { month: 'short', day: 'numeric',
      year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric' });
  }
  function sameFile(a, b) {
    return !!a && !!b && String(a).replace(/\\/g, '/').toLowerCase() ===
      String(b).replace(/\\/g, '/').toLowerCase();
  }

  function renderGraphs() {
    var q = graphSearch.value.trim().toLowerCase();
    graphListEl.textContent = '';
    var items = graphItems.items.filter(function (it) {
      return !q || it.name.toLowerCase().indexOf(q) >= 0 || (it.folder || '').toLowerCase().indexOf(q) >= 0;
    });
    if (!items.length) {
      var empty = document.createElement('div');
      empty.className = 'empty';
      empty.textContent = q ? 'No graphs match.' :
        'No saved graphs yet. Graphs you save or open show up here.';
      graphListEl.appendChild(empty);
      return;
    }
    items.forEach(function (it) {
      var el = document.createElement('div');
      el.className = 'item' + (sameFile(it.path, graphItems.current) ? ' on' : '');
      el.title = it.path;
      var name = document.createElement('span');
      name.className = 'name';
      name.textContent = it.name;
      var sub = document.createElement('span');
      sub.className = 'sub';
      sub.textContent = [graphWhen(it.modified), it.folder].filter(Boolean).join(' \u00b7 ');
      var del = document.createElement('button');
      del.className = 'delete';
      del.title = 'Delete ' + it.name;
      del.innerHTML = GRAPH_TRASH;
      del.addEventListener('click', function (e) {
        e.stopPropagation();
        askDelete('Delete \u201c' + it.name + '\u201d?',
          'The graph file moves to the ' + binName() + ', where you can restore it.' +
          (sameFile(it.path, graphItems.current) ? ' It is the graph that is open, so a new, empty graph takes its place.' : ''),
          function () { send({ type: 'deleteGraphConfirmed', path: it.path }); });
      });
      el.appendChild(name);
      el.appendChild(sub);
      el.appendChild(del);
      el.addEventListener('click', function () {
        openDrawer(false);
        if (!sameFile(it.path, graphItems.current)) send({ type: 'openGraph', path: it.path });
      });
      graphListEl.appendChild(el);
    });
  }
  graphSearch.addEventListener('input', renderGraphs);
  graphSearch.addEventListener('keydown', function (e) {
    if (e.key === 'Enter') {
      var first = graphListEl.querySelector('.item');
      if (first) first.click();
    }
  });

  document.getElementById('menu').addEventListener('mousedown', function (e) {
    e.stopPropagation();
    openDrawer(!drawerOpen());
  });
  fileMenu.querySelector('.close').addEventListener('click', function () { openDrawer(false); });
  fileMenu.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  fileMenu.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b || !b.dataset.file) return;
    openDrawer(false);
    if (b.dataset.file === 'import') openImport();
    else if (b.dataset.file === 'csv') openCsv();
    else if (b.dataset.file === 'help') openHelp();
    else if (b.dataset.file === 'daily') { if (window.daily) window.daily.open(); }
    else if (b.dataset.file === 'palette') { if (window.palette) window.palette.open(''); }
    else if (b.dataset.file === 'practice') { if (window.practice) window.practice.open(); }
    else if (b.dataset.file === 'changelog') { if (window.changelog) window.changelog.open(); }
    else if (b.dataset.file === 'record') { if (window.recorder) window.recorder.open(); }
    else send({ type: b.dataset.file });
  });
  document.addEventListener('mousedown', function () { openDrawer(false); });
  window.addEventListener('resize', function () {
    if (drawerOpen()) fileMenu.style.width = document.getElementById('panel').getBoundingClientRect().width + 'px';
  });
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape' && drawerOpen()) {
      e.preventDefault();
      e.stopPropagation();
      openDrawer(false);
    }
  }, true);
  document.addEventListener('keydown', function (e) {
    if (document.body.classList.contains('doc-view')) return;
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    var k = e.key.toLowerCase();
    var action = k === 's' ? (e.shiftKey ? 'saveAs' : 'save') : k === 'o' ? 'open' : null;
    if (!action) return;
    e.preventDefault();
    e.stopPropagation();
    send({ type: action });
  }, true);

  function applyStyle(target, saved) {
    ['color', 'hidden', 'style', 'width', 'opacity', 'fillOpacity', 'pointStyle', 'pointSize',
      'dots', 'connect', 'complex', 'label', 'showLabel', 'dragMode', 'colorLatex',
      'labelSize', 'labelPlace', 'hidePoint']
      .forEach(function (k) { if (saved[k] !== undefined && saved[k] !== null) target[k] = saved[k]; });
    // A vector field's settings and a slice plane's place.
    if (saved.field && typeof saved.field === 'object') target.vfield = saved.field;
    if (saved.slice && typeof saved.slice === 'object') target.sliceAt = saved.slice;
    if (saved.tool && typeof saved.tool === 'object') target.toolOptions = saved.tool;
    if (saved.fractal && typeof saved.fractal === 'object') target.fractalStyle = saved.fractal;
  }

  function loadTransform(row, saved) {
    if (typeof saved.transform !== 'number') return;
    row.transform = { on: true, t: Math.max(0, Math.min(1, saved.transform)) };
    paintTransform(row);
  }

  // Replaces every row with the saved ones (the rows array the panel sends).
  function loadRows(saved) {
    loading = true;
    closeMenu();
    rows.slice().forEach(function (r) {
      if (r.playing) togglePlay(r);
      r.el.parentNode.removeChild(r.el);
    });
    rows = [];
    nextColor = 0;
    selectedId = null;
    removeTicker();
    (saved || []).filter(function (s) { return s.ticker; }).slice(0, 1).forEach(function (s) {
      addTicker(s.latex || '', s.ticker.step || '0');
    });
    // Brackets in every row are sized together once all rows are in,
    // still while loading, so sizing them sends nothing.
    MQ.deferReflows(function () { (saved || []).filter(function (s) { return !s.ticker; }).forEach(function (s, i) {
      if (s.folder && typeof s.folder === 'object') {
        addFolder(i, s.folder.title || '', { collapsed: s.folder.collapsed, hidden: s.hidden });
        return;
      }
      if (typeof s.note === 'string') {
        addNote(i, s.note).inFolder = !!s.inFolder;
        return;
      }
      if (s.physics && typeof s.physics === 'object' && window.physicsRows) {
        var pr = window.physicsRows.add(i, s.physics);
        if (pr) pr.inFolder = !!s.inFolder;
        return;
      }
      if (s.script && typeof s.script === 'object' && window.scriptRows) {
        var sr = window.scriptRows.add(i, s.script);
        if (sr) sr.inFolder = !!s.inFolder;
        return;
      }
      if (s.matrix) {
        var m = addMatrix(i, s.latex || '', s.matrix);
        m.inFolder = !!s.inFolder;
        applyStyle(m, s);
        paintMatrix(m);
        loadTransform(m, s);
        return;
      }
      if (s.table) {
        var t = addTable(i, s.table.map(function (c) { return { header: c.header, cells: c.cells }; }));
        t.inFolder = !!s.inFolder;
        t.columns.forEach(function (c, ci) {
          applyStyle(c, s.table[ci] || {});
          paintColumn(c);
        });
        return;
      }
      var row = addRow(s.latex || '', i);
      row.inFolder = !!s.inFolder;
      applyStyle(row, s);
      if (s.slider && typeof s.slider.min === 'number') row.slider = s.slider;
      if (s.domain && s.domain.length === 2) row.domain = s.domain;
      loadTransform(row, s);
      if (typeof s.seeds === 'string') row.seeds = s.seeds;
      if (Array.isArray(s.derivs)) row.derivs = s.derivs.map(String);
      // A simulation saved while playing opens paused: it waits for Play.
      if (s.sim && typeof s.sim === 'object') row.sim = { playing: false, speed: +s.sim.speed || 1, end: +s.sim.end || undefined };
      if (Array.isArray(s.axes) && s.axes.length === 2) row.axes = s.axes.map(Number);
      if (s.section && typeof s.section === 'object') {
        row.section = {
          every: !!s.section.every,
          latex: String(s.section.latex || ''),
          points: String(s.section.points || '')
        };
      }
      if (Array.isArray(s.start)) row.start = [String(s.start[0] || ''), String(s.start[1] || '')];
      if (s.stats && typeof s.stats === 'object') row.stats = s.stats;
      if (s.generated) markGenerated(row);
      paintRow(row);
    }); });
    if (rows.length === 0) addRow('', 0);
    // Colors carry on after the last one used, as in Desmos.
    nextColor = rows.length;
    loading = false;
    renumber();
    // Focus typesets a shortened long list in full (seconds for thousands
    // of points), so the first row that isn't one takes it.
    var first = 0;
    while (first < rows.length - 1 && typeof rows[first].big === 'string') first++;
    if (typeof rows[first].big !== 'string') focusRow(first);
    sendRows();
  }

  // ---- 2D or 3D ----------------------------------------------------------------

  var modeButtons = document.querySelectorAll('#mode button');
  // '2d', '3d' or 'geometry' (true and false for 3D and 2D, as before).
  var currentMode = '2d';
  function showMode(mode) {
    if (mode === true) mode = '3d';
    else if (mode === false || !mode) mode = '2d';
    currentMode = mode;
    // The wrench menu shows a 3D graph's own settings.
    document.getElementById('settings-menu').classList.toggle('three', mode === '3d');
    modeButtons.forEach(function (b) {
      b.classList.toggle('on', b.dataset.mode === mode);
    });
    if (window.geometry) window.geometry.mode(mode);
    if (window.physics) window.physics.mode(mode);
  }
  modeButtons.forEach(function (b) {
    b.addEventListener('mousedown', function (e) { e.preventDefault(); });
    b.addEventListener('click', function () {
      var was = currentMode;
      if (was === b.dataset.mode) return;
      showMode(b.dataset.mode);
      send({ type: 'mode', mode: b.dataset.mode });
      // Physics starts with a problem row to draw into.
      if (b.dataset.mode === 'physics' && window.physicsRows) window.physicsRows.ensure();
      // Geometry starts as desmos.com/geometry does: plain paper, angles
      // in degrees. Leaving it brings the grid and axes back.
      if (b.dataset.mode === 'geometry') {
        changeSettings({ showGrid: false, showXAxis: false, showYAxis: false, degreeMode: true });
      } else if (was === 'geometry') {
        changeSettings({ showGrid: true, showXAxis: true, showYAxis: true });
      }
    });
  });

  // ---- Graph settings (the wrench menu) -------------------------------------

  // As Desmos names them in a graph's state. The engine keeps the real copy
  // and sends it back whenever a graph opens. The axis steps and the normal
  // distribution helper are this app's own: LaTeX, which may name sliders.
  var NORMAL_DEFAULTS = {
    on: false, mean: '0', sd: '1', sigmaLabels: true, yAuto: true,
    shade: false, shadeFrom: '-1', shadeTo: '1'
  };
  var graphSettings = {
    polarMode: false, showGrid: true, minorGridlines: true, showXAxis: true,
    showYAxis: true, xAxisNumbers: true, yAxisNumbers: true, degreeMode: false,
    xAxisScale: 'linear', yAxisScale: 'linear',
    showZAxis: true, zAxisNumbers: true, showBox: true, clipToBox: true, translucentSurfaces: false,
    xStep: '', yStep: '', xCenter: '', normal: Object.assign({}, NORMAL_DEFAULTS),
    complexLetters: null, allComplex: false, roundScriptData: false, extremeZoom: false,
    fractalQuality: 2
  };
  var settingsMenu = document.getElementById('settings-menu');
  var normalBox = settingsMenu.querySelector('.normal');

  // The step fields, by the setting each holds: 'xStep', or 'normal.mean'.
  var stepFields = {};
  var settingSteps = false;
  function stepValue(g, key) {
    return key.indexOf('normal.') === 0 ? g.normal[key.slice(7)] : g[key];
  }
  settingsMenu.querySelectorAll('.step-field:not([data-bound])').forEach(function (el) {
    var key = el.dataset.axis || 'normal.' + el.dataset.normalField;
    var field = MQ.MathField(el, Object.assign({}, MATH_OPTIONS, {
      handlers: {
        edit: function () {
          if (settingSteps) return;
          var change = {};
          if (key.indexOf('normal.') === 0) {
            change.normal = Object.assign({}, graphSettings.normal);
            change.normal[key.slice(7)] = field.latex();
          } else {
            change[key] = field.latex();
          }
          changeSettings(change);
        },
        enter: function () { field.blur(); }
      }
    }));
    stepFields[key] = field;
  });
  MQ.StaticMath(settingsMenu.querySelector('.peak-math')).latex('\\frac{1}{\\sigma\\sqrt{2\\pi}}');

  // A 3D graph's range: what the box shows along each axis. Typing sets an
  // axis once both its ends are numbers, low below high; turning and
  // zooming the box fill them in.
  var boundFields = {};
  settingsMenu.querySelectorAll('[data-bound]').forEach(function (el) {
    var key = el.dataset.bound;
    var field = MQ.MathField(el, Object.assign({}, MATH_OPTIONS, {
      handlers: {
        edit: function () {
          if (settingBounds) return;
          var axis = key.charAt(0), bounds = {};
          bounds[axis + 'min'] = boundFields[axis + 'min'].latex();
          bounds[axis + 'max'] = boundFields[axis + 'max'].latex();
          send({ type: 'bounds3', bounds: bounds });
        },
        enter: function () { field.blur(); }
      }
    }));
    boundFields[key] = field;
  });
  var settingBounds = false;
  function showBounds(b) {
    settingBounds = true;
    Object.keys(boundFields).forEach(function (key) {
      var field = boundFields[key];
      if (typeof b[key] !== 'number' || field.el().classList.contains('mq-focused')) return;
      var text = String(Number(b[key].toPrecision(6)));
      if (/e/.test(text)) text = text.replace(/e\+?(-?\d+)/, '\\cdot10^{$1}');
      if (field.latex() !== text) field.latex(text);
    });
    settingBounds = false;
  }
  function setMenuOpen(open) {
    if (settingsMenu.classList.contains('open') === open) return;
    settingsMenu.classList.toggle('open', open);
    send({ type: 'settingsOpen', open: open });
  }
  var spinBox = settingsMenu.querySelector('.spin-box');
  var spinSpeed = settingsMenu.querySelector('.spin-speed');
  function sendSpin() {
    settingsMenu.querySelector('.spin-value').textContent = spinSpeed.value + '\u00d7';
    settingsMenu.querySelector('.spin-line').classList.toggle('off', !spinBox.checked);
    send({ type: 'spin', on: spinBox.checked, speed: Number(spinSpeed.value) });
  }
  settingsMenu.querySelector('.spin-line').classList.add('off');
  spinSpeed.addEventListener('input', function (e) { e.stopPropagation(); sendSpin(); });

  function showSettings(s) {
    Object.keys(graphSettings).forEach(function (k) {
      if (typeof s[k] === 'boolean') graphSettings[k] = s[k];
    });
    ['xStep', 'yStep', 'xCenter'].forEach(function (k) {
      graphSettings[k] = typeof s[k] === 'string' ? s[k] : '';
    });
    ['xAxisScale', 'yAxisScale'].forEach(function (k) {
      graphSettings[k] = s[k] === 'logarithmic' ? 'logarithmic' : 'linear';
    });
    graphSettings.normal = Object.assign({}, NORMAL_DEFAULTS, s.normal || {});
    graphSettings.complexLetters = typeof s.complexLetters === 'string' ? s.complexLetters : null;
    // Written only when on, so a graph without it has it off.
    graphSettings.roundScriptData = !!s.roundScriptData;
    graphSettings.extremeZoom = !!s.extremeZoom;
    graphSettings.fractalQuality = s.fractalQuality >= 1 && s.fractalQuality <= 4
      ? Math.round(s.fractalQuality) : 2;
    var g = graphSettings;
    // A graph that never chose its complex letters shows the last choice.
    var cx = complexChoice();
    var cxField = settingsMenu.querySelector('.complex-field');
    if (document.activeElement !== cxField) cxField.value = cx.letters;
    settingsMenu.querySelector('.complex-all').checked = cx.all;
    settingsMenu.querySelectorAll('[data-grid]').forEach(function (b) {
      b.classList.toggle('on', (b.dataset.grid === 'polar') === g.polarMode);
    });
    settingsMenu.querySelectorAll('[data-degrees]').forEach(function (b) {
      b.classList.toggle('on', (b.dataset.degrees === 'true') === g.degreeMode);
    });
    settingsMenu.querySelectorAll('[data-quality]').forEach(function (b) {
      b.classList.toggle('on', Number(b.dataset.quality) === g.fractalQuality);
    });
    // Linear or logarithmic per axis; the polar grid is always linear.
    settingsMenu.querySelectorAll('[data-axis-scale]').forEach(function (box) {
      var key = box.dataset.axisScale;
      box.classList.toggle('off', g.polarMode);
      box.title = g.polarMode ? 'The polar grid has linear axes'
        : 'How the ' + key.charAt(0) + ' axis is spaced';
      box.querySelectorAll('button').forEach(function (b) {
        b.classList.toggle('on', b.dataset.scale === g[key]);
      });
    });
    var xLog = g.xAxisScale === 'logarithmic' && !g.polarMode;
    var yLog = g.yAxisScale === 'logarithmic' && !g.polarMode;
    settingsMenu.querySelectorAll('input[data-set]').forEach(function (box) {
      box.checked = g[box.dataset.set];
    });
    settingsMenu.querySelectorAll('[data-set-choice]').forEach(function (box) {
      box.value = g[box.dataset.setChoice] || 'NONE';
    });
    settingsMenu.querySelectorAll('[data-set-text]').forEach(function (box) {
      if (document.activeElement !== box) box.value = g[box.dataset.setText] || '';
    });
    // A sub-option only matters while its parent is on.
    [['minorGridlines', 'showGrid'], ['xAxisNumbers', 'showXAxis'], ['yAxisNumbers', 'showYAxis'],
      ['zAxisNumbers', 'showZAxis'], ['showBox', 'clipToBox']]
      .forEach(function (p) {
        var box = settingsMenu.querySelector('input[data-set="' + p[0] + '"]');
        box.disabled = !g[p[1]];
        box.parentNode.classList.toggle('off', !g[p[1]]);
      });
    // The fields, unless one is being typed in: the engine's echo of an
    // earlier keystroke must not undo a later one.
    settingSteps = true;
    Object.keys(stepFields).forEach(function (key) {
      var field = stepFields[key];
      var value = stepValue(g, key) || '';
      if (field.latex() !== value && !field.el().classList.contains('mq-focused')) field.latex(value);
    });
    settingSteps = false;
    var n = g.normal;
    normalBox.classList.toggle('on', n.on);
    settingsMenu.querySelectorAll('input[data-normal]').forEach(function (box) {
      box.checked = !!n[box.dataset.normal];
    });
    settingsMenu.querySelectorAll('[data-labels]').forEach(function (b) {
      b.classList.toggle('on', (b.dataset.labels === 'sigma') === n.sigmaLabels);
    });
    // The helper sets the x step and centre, and the y step when auto.
    stepFields.xStep.el().parentNode.classList.toggle('covered', n.on);
    stepFields.xCenter.el().parentNode.classList.toggle('covered', n.on);
    stepFields.yStep.el().parentNode.classList.toggle('covered', n.on && n.yAuto);
    stepFields.xStep.el().parentNode.classList.toggle('logged', xLog);
    stepFields.xCenter.el().parentNode.classList.toggle('logged', xLog);
    stepFields.yStep.el().parentNode.classList.toggle('logged', yLog);
    settingsMenu.querySelector('.auto-note').style.display = n.yAuto ? '' : 'none';
    settingsMenu.querySelector('.shade-line').classList.toggle('off', !n.shade);
    settingsMenu.querySelector('.shade-note').style.display = n.shade ? '' : 'none';
  }
  // The letters Solve takes as complex: the graph's own, or else the last
  // choice made in any graph or document (z and w at first).
  function complexChoice() {
    if (typeof graphSettings.complexLetters === 'string') {
      return { letters: graphSettings.complexLetters, all: !!graphSettings.allComplex };
    }
    return window.complexDefault();
  }
  settingsMenu.querySelector('.complex-field').addEventListener('input', function (e) {
    var choice = { letters: e.target.value, all: settingsMenu.querySelector('.complex-all').checked };
    window.rememberComplex(choice);
    changeSettings({ complexLetters: choice.letters, allComplex: choice.all });
  });
  settingsMenu.querySelector('.complex-field').addEventListener('keydown', function (e) {
    e.stopPropagation();
    if (e.key === 'Enter' || e.key === 'Escape') e.target.blur();
  });
  settingsMenu.querySelector('.complex-all').addEventListener('change', function (e) {
    var choice = { letters: settingsMenu.querySelector('.complex-field').value, all: e.target.checked };
    window.rememberComplex(choice);
    changeSettings({ complexLetters: choice.letters, allComplex: choice.all });
    e.stopPropagation();
  });
  // Ctrl+Shift+B: a 3D graph's graphs cut off at the box, or running out
  // into the open world. Also called by the graph when it has the keyboard.
  // Whether there was a 3D graph to change.
  window.toggleClipToBox = function () {
    if (!settingsMenu.classList.contains('three')) return false;
    changeSettings({ clipToBox: !graphSettings.clipToBox });
    return true;
  };
  function changeSettings(change) {
    var next = Object.assign({}, graphSettings, change);
    showSettings(next);
    send({ type: 'settings', settings: Object.assign({}, graphSettings) });
  }
  // Once the remembered choice arrives, a graph without its own shows it.
  window.showComplexDefault = function () { showSettings(graphSettings); };
  function changeNormal(change) {
    changeSettings({ normal: Object.assign({}, graphSettings.normal, change) });
  }
  // Numbers in the menu: four significant figures.
  function shortNumber(v) {
    if (typeof v !== 'number' || !isFinite(v)) return '';
    return String(Number(v.toPrecision(4))).replace('-', '−');
  }
  // What the engine made of the fields: which are not numbers, the peak and
  // the shaded probability.
  function showAxes(r) {
    var errors = (r && r.errors) || [];
    Object.keys(stepFields).forEach(function (key) {
      var name = key.indexOf('normal.') === 0 ? key.slice(7) : key;
      stepFields[key].el().classList.toggle('bad', errors.indexOf(name) >= 0);
    });
    settingsMenu.querySelector('.peak-value').textContent =
      r && typeof r.peak === 'number' ? ' = ' + shortNumber(r.peak) : '';
    settingsMenu.querySelector('.shade-note').textContent =
      r && typeof r.probability === 'number' ? 'P = ' + shortNumber(r.probability) : '';
  }
  // The normal density as a row, with the helper's μ and σ.
  function normalCurveLatex() {
    var n = graphSettings.normal;
    var simple = function (t) {
      return /^([A-Za-z](_\{?[A-Za-z0-9]+\}?)?|\\[A-Za-z]+|\d+(\.\d+)?)$/.test(t);
    };
    var group = function (t) { return simple(t) ? t : '\\left(' + t + '\\right)'; };
    var m = group(n.mean || '0'), sd = group(n.sd || '1');
    var times = /^\d/.test(sd) ? '\\cdot ' : '';
    return 'y=\\frac{1}{' + sd + '\\sqrt{2\\pi}}e^{-\\frac{\\left(x-' + m + '\\right)^{2}}{2' +
      times + sd + '^{2}}}';
  }
  document.getElementById('settings-btn').addEventListener('mousedown', function (e) {
    e.stopPropagation();
    e.preventDefault();
    setMenuOpen(!settingsMenu.classList.contains('open'));
  });
  settingsMenu.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  settingsMenu.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b) return;
    if (b.dataset.facing) send({ type: 'facing', facing: b.dataset.facing });
    else if (b.dataset.zoom) send({ type: b.dataset.zoom });
    else if (b.dataset.grid) changeSettings({ polarMode: b.dataset.grid === 'polar', showGrid: true });
    else if (b.dataset.degrees) changeSettings({ degreeMode: b.dataset.degrees === 'true' });
    else if (b.dataset.quality) changeSettings({ fractalQuality: Number(b.dataset.quality) });
    else if (b.dataset.scale) {
      var box = b.closest('[data-axis-scale]');
      if (graphSettings.polarMode) return;
      var change = {};
      change[box.dataset.axisScale] = b.dataset.scale;
      changeSettings(change);
    }
    else if (b.dataset.labels) changeNormal({ sigmaLabels: b.dataset.labels === 'sigma' });
    else if (b.dataset.normalAction === 'fit') send({ type: 'fitNormal' });
    else if (b.dataset.normalAction === 'curve') {
      addRow(normalCurveLatex(), rows.length);
      sendRows();
    }
  });
  settingsMenu.addEventListener('change', function (e) {
    var box = e.target;
    if (box === spinBox || box === spinSpeed) {
      sendSpin();
      return;
    }
    if (!box.dataset) return;
    if (box.dataset.normal) {
      var change = {};
      change[box.dataset.normal] = box.checked;
      changeNormal(change);
      // Turning the helper on shows the whole bell.
      if (box.dataset.normal === 'on' && box.checked) send({ type: 'fitNormal' });
      return;
    }
    var change = {};
    // Axis arrows and labels, as Desmos's settings name them.
    if (box.dataset.setChoice || box.dataset.setText) {
      change[box.dataset.setChoice || box.dataset.setText] = box.value;
      changeSettings(change);
      return;
    }
    if (!box.dataset.set) return;
    change[box.dataset.set] = box.checked;
    changeSettings(change);
  });
  document.addEventListener('mousedown', function () { setMenuOpen(false); });
  showSettings(graphSettings);

  // Called by Rust through evaluate_script.
  window.engine = {
    // The wrench menu's settings, from a graph opened or a graph block.
    settings: showSettings,
    // What the wrench menu's axis fields came to, after every update.
    axes: showAxes,
    // The graph became 2D or 3D, from the switch, a file or a new graph.
    mode: showMode,
    // The 3D box's range, for the wrench menu's fields while it is open.
    bounds3: showBounds,
    // While desmos.com is asked for a pasted link.
    fetching: function (on) {
      toast.textContent = 'Getting the graph from desmos.com\u2026';
      toast.classList.toggle('open', on);
    },
    // A graph opened from a file starts a fresh history.
    load: function (saved) {
      forgetHistory();
      loadRows(saved);
    },
    // A document's graph block is open (its document's title), or null
    // once it is back in the document.
    blockMode: function (title) {
      var bar = document.getElementById('block-bar');
      bar.hidden = title == null;
      if (title != null) bar.querySelector('b').textContent = title;
    },
    // The graph for Desmos, after Export to Desmos in the menu.
    exported: showExport,
    // ☰ → My graphs: the graph files the engine knows of.
    graphs: function (info) {
      graphItems = { items: info.items || [], current: info.current || null };
      if (drawerOpen()) renderGraphs();
    },
    // ☰ → Delete graph: ask first, then the engine deletes it.
    confirmDelete: confirmGraphDelete,
    deleted: function (info) {
      showToast('Deleted \u201c' + info.name + '\u201d. It is in the ' + binName() + '.');
    },
    info: function (adapter) {
      document.getElementById('engine').textContent = 'Graph engine: ' + adapter;
    },
    stats: function (sceneMs, frameMs, vertices, updateMs) {
      document.getElementById('frame').textContent =
        'Last frame: ' + frameMs.toFixed(2) + ' ms (scene ' + sceneMs.toFixed(2) + ' ms, ' +
        vertices.toLocaleString() + ' vertices)' +
        (updateMs != null ? ', last edit: ' + updateMs.toFixed(2) + ' ms' : '');
    },
    analysis: function (results) {
      var byId = {};
      results.forEach(function (r) { byId[r.id] = r; });
      if (ticker) showTickerResult(byId[ticker.id]);
      rows.forEach(function (row) {
        var r = byId[row.id];
        if (!r || row.kind === 'note' || row.kind === 'script' || row.kind === 'folder') return;
        if (row.kind === 'table') showTableResult(row, r);
        else if (row.kind === 'matrix') showMatrixResult(row, r);
        else showResult(row, r);
      });
    },
    // Clicking a curve on the graph selects its row; clicking empty paper
    // selects nothing, as in Desmos.
    select: function (id) {
      var row = rows.filter(function (r) { return r.id === id; })[0] || null;
      selectedId = id;
      setActive(row);
      if (row) row.el.scrollIntoView({ block: 'nearest' });
      else if (document.activeElement) document.activeElement.blur();
    },
    // Dragging a point on the graph moves the sliders it is made of.
    setSliders: function (pairs) {
      pairs.forEach(function (p) {
        var row = rows.filter(function (r) { return r.id === p[0]; })[0];
        if (!row || row.kind) return;
        row.playPos = null;
        setSlider(row, p[1], true);
      });
    },
    // The correct step for a wrong step row, after Show correct step.
    fixed: fixed,
    // The working for a row, after its Solve button was pressed.
    solved: function (r) {
      var row = rows.filter(function (x) { return x.id === r.id; })[0];
      if (row && !row.kind && row.solveLatex != null) showSteps(row, r);
    },
    // Dragging a differential equation's initial point on the graph
    // rewrites its initial points.
    setSeeds: function (id, latex) {
      var row = rows.filter(function (r) { return r.id === id; })[0];
      if (!row || row.kind || !row.seedsField) return;
      row.seeds = latex;
      row.settingSeeds = true;
      row.seedsField.latex(latex);
      row.settingSeeds = false;
      sendRows();
    },
    // Used by the smoke test: adds a slider and plays it.
    demo: function () {
      var at = rows.length;
      addRow('a=1', at);
      addRow('y=a\\cos\\left(x\\right)', at + 1);
      sendRows();
      togglePlay(rows[at]);
    }
  };

  // The divider on the list's right edge. The window owns the width (it
  // clamps it and remembers it across starts) and moves the panel and the
  // graph; the list follows the pointer at once so dragging feels direct.
  var LIST_DEFAULT = 380, LIST_MIN = 250;
  var listMax = Infinity;
  var divider = document.createElement('div');
  divider.id = 'list-divider';
  divider.title = 'Drag to resize the expression list (double-click to reset)';
  document.body.appendChild(divider);
  function clampListWidth(w) {
    return Math.round(Math.max(LIST_MIN, Math.min(listMax, w)));
  }
  function showListWidth(w) {
    document.documentElement.style.setProperty('--list-w', w + 'px');
  }
  function setListWidth(w, max) {
    if (max) listMax = Math.max(LIST_MIN, max);
    if (!divider.classList.contains('dragging')) showListWidth(w);
  }
  var dragFrom = null, dragLast = null;
  divider.addEventListener('pointerdown', function (e) {
    if (e.button !== 0) return;
    e.preventDefault();
    divider.setPointerCapture(e.pointerId);
    var current = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--list-w')) || LIST_DEFAULT;
    dragFrom = { x: e.clientX, w: current };
    dragLast = current;
    divider.classList.add('dragging');
    document.body.classList.add('list-resizing');
  });
  divider.addEventListener('pointermove', function (e) {
    if (!dragFrom) return;
    var w = clampListWidth(dragFrom.w + e.clientX - dragFrom.x);
    if (w === dragLast) return;
    dragLast = w;
    showListWidth(w);
    send({ type: 'listWidth', width: w });
  });
  // Not endDrag: a second function of that name in this scope would
  // replace the row drag's, and a dragged row would never let go.
  function endListResize() {
    if (!dragFrom) return;
    dragFrom = null;
    divider.classList.remove('dragging');
    document.body.classList.remove('list-resizing');
    showListWidth(dragLast);
    send({ type: 'listWidth', width: dragLast, done: true });
  }
  divider.addEventListener('pointerup', endListResize);
  divider.addEventListener('pointercancel', endListResize);
  divider.addEventListener('lostpointercapture', endListResize);
  divider.addEventListener('dblclick', function () {
    var w = clampListWidth(LIST_DEFAULT);
    dragLast = w;
    showListWidth(w);
    send({ type: 'listWidth', width: w, done: true });
  });

  // Formulas shown but not edited (values, steps, the reference panel)
  // write the app's own operator names (div, curl, taylor …) upright too,
  // as the rows do.
  MQ.config({ autoOperatorNames: MATH_OPTIONS.autoOperatorNames });

  // The document view (doc.js) types with the same editor settings.
  window.panel = {
    mathOptions: MATH_OPTIONS, absBars: absBars, send: send, currentField: currentField,
    setListWidth: setListWidth,
    // For the geometry tools (geometry.js).
    rows: function () { return rows; }, addRow: addRow, sendRows: sendRows,
    focusRow: focusRow, indexOf: indexOf, formatNumber: formatNumber,
    // For Python script rows (script.js).
    list: list, newId: function () { return nextId++; }, renumber: renumber,
    removeRow: removeRow, setActive: setActive, leaveDown: leaveDown,
    applyStyle: applyStyle, paintRow: paintRow, markGenerated: markGenerated,
    isLoading: function () { return loading; },
    mode: function () { return currentMode; },
    // For the command palette (palette.js).
    functionReference: FUNCTION_REFERENCE, openHelp: openHelp
  };
  document.getElementById('block-done').addEventListener('click', function () {
    if (window.doc) window.doc.show(true);
  });
  document.getElementById('to-doc').addEventListener('click', function () {
    if (window.doc) window.doc.show(true);
  });

  addRow('y=\\sin\\left(x\\right)', 0);
  // The empty row after it comes from keepEmptyLastRow.
  keepEmptyLastRow();
  focusRow(0);
  // Rows first, so a graph the engine loads on 'ready' replaces them. History
  // starts from here, not from the rows being built.
  forgetHistory();
  sendRows();
  // Ready once every script on the page has run: the engine answers by
  // loading the last session, and rows such as Python scripts need their
  // own script (loaded after this one) to come back.
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', function () { send({ type: 'ready' }); });
  } else {
    send({ type: 'ready' });
  }
})();
