// Expression list, part 5 of 6 (actions, keypad, import, shortcuts,
// calculus tools). The parts run as one script: this continues the closure
// opened in 01-setup.js.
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
    ['MATRICES', named('det inv transpose rref trace rank eigenvalues eigenvectors identity proj')],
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
      ['\\operatorname{rref}\\left(A\\right)', 'Reduced row echelon form; tick Show steps to step through each row operation (an augmented matrix draws its rows as lines, or planes in 3D)'],
      ['\\operatorname{trace}\\left(A\\right)', 'Sum of the diagonal'],
      ['\\operatorname{eigenvalues}\\left(A\\right)', 'Eigenvalues, complex ones too'],
      ['\\operatorname{eigenvectors}\\left(A\\right)', 'Eigenvectors as columns, drawn as arrows (lines in 3D); Show transformation on a 2\u00d72 matrix shows them stretch by \u03bb'],
      ['\\operatorname{proj}\\left(u,v\\right),\\ \\operatorname{proj}\\left(u,A\\right)', 'Projection of u onto v, or onto the columns of A, drawn with the drop and right angle'],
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
    } else if (b.dataset.add === 'calculus' || b.dataset.add === 'fractal' || b.dataset.add === 'chaos' ||
        b.dataset.add === 'optics' || b.dataset.add === 'probability') {
      var tools = b.dataset.add === 'fractal' ? fractalTools :
        b.dataset.add === 'chaos' ? chaosTools : b.dataset.add === 'optics' ? opticsTools :
        b.dataset.add === 'probability' ? probTools : calcTools;
      tools.classList.add('open');
      placeSubmenu(tools, box);
    } else {
      addRow('', at).field.focus();
    }
  });
  // A submenu opens beside its item, moved up as far as it needs to keep its
  // bottom in the window; a window too short for it scrolls the menu.
  function placeSubmenu(menu, box) {
    var margin = 6, h = window.innerHeight, w = window.innerWidth;
    menu.style.maxHeight = (h - 2 * margin) + 'px';
    var height = menu.offsetHeight, width = menu.offsetWidth;
    var top = Math.max(margin, Math.min(box.top, h - height - margin));
    var left = box.right + 4;
    if (left + width > w - margin) left = Math.max(margin, box.left - width - 4);
    menu.style.top = top + 'px';
    menu.style.left = left + 'px';
    menu.scrollTop = 0;
  }
  document.addEventListener('mousedown', function () {
    addMenu.classList.remove('open');
    calcTools.classList.remove('open');
    fractalTools.classList.remove('open');
    chaosTools.classList.remove('open');
    opticsTools.classList.remove('open');
    probTools.classList.remove('open');
  });

  // ---- Calculus tools ---------------------------------------------------------

  // Each tool adds its function, sliders for what it depends on, and the
  // tool row itself, with names no other row uses. {f} is the function,
  // other braces the sliders.
  var calcTools = document.getElementById('calc-tools');
  var fractalTools = document.getElementById('fractal-tools');
  var chaosTools = document.getElementById('chaos-tools');
  var probTools = document.getElementById('prob-tools');
  // Probability simulations: each grows as its slider plays (press ▶ on
  // the slider), with the same draws every time, so the walk, chain or
  // pile of means only adds to what is there. `props` sets row options by
  // index; `view` is the 2D range to show.
  var SIM_PATH = { connect: true, dots: false };
  var PROB_TOOLS = {
    walk: {
      rows: ['{n}=0', '\\operatorname{randomwalk}\\left({n},1\\right)',
        '\\operatorname{randomwalk}\\left({n},2\\right)', '\\operatorname{randomwalk}\\left({n},3\\right)',
        'y^{2}=4x'],
      sliders: { n: [0, 400, 1] },
      props: { 1: SIM_PATH, 2: SIM_PATH, 3: SIM_PATH, 4: { style: 'dashed' } },
      view: [-20, 420, -50, 50]
    },
    walkEnds: {
      rows: ['{n}=10', '{w}=\\operatorname{walkends}\\left({n},5000\\right)',
        '\\operatorname{histogram}\\left({w},2\\right)',
        'y=\\operatorname{normaldist}\\left(0,\\sqrt{{n}}\\right).\\operatorname{pdf}\\left(x\\right)'],
      sliders: { n: [1, 200, 1] },
      props: { 2: { stats: { height: 'density' } } },
      view: [-45, 45, -0.015, 0.15]
    },
    walk2: {
      rows: ['{n}=0', '\\operatorname{planewalk}\\left({n},1\\right)',
        '\\operatorname{planewalk}\\left({n},1\\right)\\left[{n}+1\\right]',
        'x^{2}+y^{2}={n}'],
      sliders: { n: [0, 5000, 1] },
      props: { 1: SIM_PATH, 3: { style: 'dashed' } },
      view: [-90, 90, -90, 90]
    },
    markov: {
      rows: ['{p}=\\left[0.7,0.2,0.1,0.3,0.4,0.3,0.2,0.3,0.5\\right]', '{n}=0',
        '{k}=\\operatorname{markov}\\left({p},1,{n},1\\right)',
        '\\left(\\left[0...{n}\\right],{k}\\right)',
        '\\left({n},{k}\\left[{n}+1\\right]\\right)',
        '{s}=\\left[\\frac{\\operatorname{length}\\left({k}\\left[{k}=j\\right]\\right)}{{n}+1}\\operatorname{for}j=\\left[1...3\\right]\\right]',
        '\\operatorname{polygon}\\left(\\left(0,\\left[1,2,3\\right]-0.3\\right),\\left(-200{s},\\left[1,2,3\\right]-0.3\\right),\\left(-200{s},\\left[1,2,3\\right]+0.3\\right),\\left(0,\\left[1,2,3\\right]+0.3\\right)\\right)',
        '{t}=\\operatorname{stationary}\\left({p}\\right)',
        '\\operatorname{segment}\\left(\\left(-200{t},\\left[1,2,3\\right]-0.42\\right),\\left(-200{t},\\left[1,2,3\\right]+0.42\\right)\\right)'],
      sliders: { n: [0, 500, 1] },
      props: { 3: SIM_PATH, 4: { pointSize: 14 }, 8: { style: 'dashed' } },
      view: [-210, 520, 0, 4]
    },
    clt: {
      rows: ['{q}=\\operatorname{expdist}\\left(1\\right)', '{n}=1', '{c}=3000',
        '{m}=\\operatorname{samplemeans}\\left({q},{n},{c}\\right)',
        '\\operatorname{histogram}\\left({m},0.05\\right)',
        'y=\\operatorname{normaldist}\\left(\\operatorname{mean}\\left({q}\\right),\\frac{\\operatorname{stdev}\\left({q}\\right)}{\\sqrt{{n}}}\\right).\\operatorname{pdf}\\left(x\\right)'],
      sliders: { n: [1, 40, 1], c: [1, 10000, 1] },
      props: { 4: { stats: { height: 'density' } } },
      view: [-0.3, 4, -0.15, 2.6]
    },
    cltDice: {
      rows: ['{n}=1', '{c}=1',
        '{m}=\\operatorname{samplemeans}\\left(\\left[1...6\\right],{n},{c}\\right)',
        '\\operatorname{histogram}\\left({m},\\frac{1}{{n}}\\right)',
        'y=\\operatorname{normaldist}\\left(3.5,\\frac{1.7078}{\\sqrt{{n}}}\\right).\\operatorname{pdf}\\left(x\\right)'],
      sliders: { n: [1, 30, 1], c: [1, 5000, 1] },
      props: { 3: { stats: { height: 'density', align: 'center' } } },
      view: [0.5, 6.5, -0.1, 1.6]
    }
  };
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
  // Optics: rays through lenses and mirrors (the x axis is the optical
  // axis; drag the object's tip P), and interference patterns. In the
  // slit patterns x is in mm on a screen L m away, λ in nm and d, a in mm.
  var opticsTools = document.getElementById('optics-tools');
  var SLIT = '\\frac{1000\\pi {d}x}{\\lambda L}';
  var OPTICS_TOOLS = {
    convex: {
      rows: ['{f}=3', '{p}=\\left(-7,3\\right)', '\\operatorname{lens}\\left({f},{p}\\right)'],
      sliders: { f: [-8, 8, null] }
    },
    concave: {
      rows: ['{f}=-3', '{p}=\\left(-6,3\\right)', '\\operatorname{lens}\\left({f},{p}\\right)'],
      sliders: { f: [-8, 8, null] }
    },
    concaveMirror: {
      rows: ['{f}=3', '{p}=\\left(-8,3\\right)', '\\operatorname{mirror}\\left({f},{p}\\right)'],
      sliders: { f: [-8, 8, null] }
    },
    convexMirror: {
      rows: ['{f}=-3', '{p}=\\left(-7,3\\right)', '\\operatorname{mirror}\\left({f},{p}\\right)'],
      sliders: { f: [-8, 8, null] }
    },
    system: {
      rows: ['{p}=\\left(-10,1\\right)', 'X=\\left[-7,3\\right]', 'F=\\left[2,2.5\\right]',
        '\\operatorname{lenses}\\left(X,F,{p},7\\right)']
    },
    snell: {
      rows: ['n_{1}=1', 'n_{2}=1.5', '\\theta_{1}=0.6',
        '\\operatorname{refract}\\left(n_{1},n_{2},\\theta_{1}\\right)'],
      named: { 'n_{1}': [1, 3, null], 'n_{2}': [1, 3, null], '\\theta_{1}': [0, 1.55, null] }
    },
    tir: {
      rows: ['n_{1}=1.5', 'n_{2}=1',
        '\\operatorname{refract}\\left(n_{1},n_{2},\\left[0.2,0.4,0.6,0.8,1,1.2\\right]\\right)'],
      named: { 'n_{1}': [1, 3, null], 'n_{2}': [1, 3, null] }
    },
    doubleSlit: {
      rows: ['\\lambda=550', '{d}=0.25', '{a}=0.05', 'L=1',
        'I\\left(x\\right)=4\\cos^{2}\\left(' + SLIT + '\\right)\\operatorname{sinc}^{2}\\left(' + SLIT.replace('{d}', '{a}') + '\\right)',
        '\\operatorname{fringes}\\left(I,\\lambda\\right)'],
      sliders: { d: [0.05, 1, null], a: [0.01, 0.2, null] },
      named: { '\\lambda': [380, 750, 1], 'L': [0.2, 3, null] }
    },
    singleSlit: {
      rows: ['\\lambda=550', '{a}=0.1', 'L=1',
        'I\\left(x\\right)=4\\operatorname{sinc}^{2}\\left(' + SLIT.replace('{d}', '{a}') + '\\right)',
        '\\operatorname{fringes}\\left(I,\\lambda\\right)'],
      sliders: { a: [0.01, 0.5, null] },
      named: { '\\lambda': [380, 750, 1], 'L': [0.2, 3, null] }
    },
    grating: {
      rows: ['\\lambda=650', 'N=5', '{d}=0.25', 'L=1',
        'I\\left(x\\right)=4\\left(\\frac{\\sin\\left(N' + SLIT + '\\right)}{N\\sin\\left(' + SLIT + '\\right)}\\right)^{2}',
        '\\operatorname{fringes}\\left(I,\\lambda\\right)'],
      sliders: { d: [0.05, 1, null] },
      named: { '\\lambda': [380, 750, 1], 'N': [1, 20, 1], 'L': [0.2, 3, null] }
    },
    ripple: {
      rows: ['\\lambda=1', '{d}=3', 't=0',
        '\\cos\\left(\\frac{2\\pi}{\\lambda}\\sqrt{\\left(x-\\frac{{d}}{2}\\right)^{2}+y^{2}}-t\\right)+\\cos\\left(\\frac{2\\pi}{\\lambda}\\sqrt{\\left(x+\\frac{{d}}{2}\\right)^{2}+y^{2}}-t\\right)',
        '\\left(\\left[-\\frac{{d}}{2},\\frac{{d}}{2}\\right],0\\right)'],
      sliders: { d: [0, 10, null] },
      named: { '\\lambda': [0.2, 4, null], 't': [0, 6.283, null] }
    }
  };
  opticsTools.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  opticsTools.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b) return;
    opticsTools.classList.remove('open');
    if (OPTICS_TOOLS[b.dataset.tool]) insertTool(OPTICS_TOOLS[b.dataset.tool]);
  });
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
    p: ['P', 'Q', 'P_{1}', 'P_{2}', 'P_{3}'],
    w: ['E', 'E_{1}', 'E_{2}', 'E_{3}'],
    k: ['X', 'X_{1}', 'X_{2}', 'X_{3}'],
    s: ['S', 'S_{1}', 'S_{2}', 'S_{3}'],
    t: ['T', 'T_{1}', 'T_{2}', 'T_{3}'],
    q: ['D', 'D_{1}', 'D_{2}', 'D_{3}'],
    c: ['N', 'N_{1}', 'N_{2}', 'N_{3}'],
    m: ['M', 'M_{1}', 'M_{2}', 'M_{3}']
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
  probTools.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  probTools.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b) return;
    probTools.classList.remove('open');
    if (PROB_TOOLS[b.dataset.tool]) insertTool(PROB_TOOLS[b.dataset.tool]);
  });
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
      // Sliders named outright, as λ = 550: by the name before the =.
      var named = spec.named && spec.named[template.split('=')[0]];
      if (named) row.slider = { min: named[0], max: named[1], step: named[2] };
      if (spec.props && spec.props[i]) {
        Object.assign(row, JSON.parse(JSON.stringify(spec.props[i])));
        paintRow(row);
        if (row.stats && typeof paintStats === 'function') paintStats(row);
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
    if (spec.view) send({ type: 'view2', range: spec.view });
    if (last) last.field.focus();
  }
  list.addEventListener('mousedown', function (e) {
    // Clicking the empty space under the rows adds a row, like Desmos.
    if (e.target === list) { e.preventDefault(); addRow('', rows.length).field.focus(); }
  });
  buildMenu();

