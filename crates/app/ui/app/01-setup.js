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
      'det inv transpose rref trace rank eigenvalues eigenvectors identity proj ' +
      'mandelbrot julia cobweb bifurcation lyapunov orbit lim lens lenses mirror refract fringes ' +
      // Geometry, as desmos.com/geometry names its functions.
      'segment line ray vector circle arc angle directedangle parallel perpendicular ' +
      'anglebisector intersection glider area perimeter vertices segments angles ' +
      'directedangles radius center reflect rotate translate dilate coterminal supplement ' +
      // Statistics, as in Desmos, and the tests and distributions beyond it.
      'stdev stddev stdevp stddevp var variance varp mad count cov covp corr spearman ' +
      'quantile quartile stats random shuffle freq histogram dotplot boxplot ' +
      'randomwalk planewalk walkends markov stationary samplemeans ' +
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

