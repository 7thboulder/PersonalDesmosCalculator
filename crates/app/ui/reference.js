// The reference panel: trig identities, derivatives and integrals, Laplace
// Fourier and other transforms, and the definitions of the special functions the app knows. It opens beside the
// expression list (or on the right of a document) with the book button or
// Ctrl+Alt+R. Clicking one side of a formula types that side at the cursor
// of the last math field; the + button types the whole formula.
(function () {
  'use strict';

  var MQ = MathQuill.getInterface(2);

  // ---- LaTeX helpers ---------------------------------------------------------

  function P(x) { return '\\left(' + x + '\\right)'; }
  function B(x) { return '\\left[' + x + '\\right]'; }
  function A(x) { return '\\left|' + x + '\\right|'; }
  function F(a, b) { return '\\frac{' + a + '}{' + b + '}'; }
  function R(x) { return '\\sqrt{' + x + '}'; }
  // Operator names LaTeX knows are written \sin; the rest \operatorname{sech}.
  var BUILT_IN = ' sin cos tan sec csc cot arcsin arccos arctan sinh cosh tanh coth ln log exp ';
  function op(name) {
    return BUILT_IN.indexOf(' ' + name + ' ') >= 0 ? '\\' + name + ' ' : '\\operatorname{' + name + '}';
  }
  // f(x) with the argument in brackets, f x when it is one letter.
  function fn(name, arg) {
    return /^\\?[a-zA-Z]+$/.test(arg) && !/^[a-zA-Z]{2,}$/.test(arg) ? op(name) + arg : op(name) + P(arg);
  }
  var t = '\\theta';
  var al = '\\alpha', be = '\\beta', ga = '\\gamma';
  function sin(x) { return fn('sin', x); }
  function cos(x) { return fn('cos', x); }
  function tan(x) { return fn('tan', x); }
  function sec(x) { return fn('sec', x); }
  function csc(x) { return fn('csc', x); }
  function cot(x) { return fn('cot', x); }
  function ln(x) { return fn('ln', x); }
  function sq(f, x) { return op(f) + '^2' + x; }
  function pw(f, n, x) { return op(f) + '^{' + n + '}' + x; }
  function dx(x) { return '\\frac{d}{dx}' + x; }
  function I(body, d) { return '\\int ' + body + '\\ d' + (d || 'x'); }
  function DI(lo, hi, body, d) { return '\\int_{' + lo + '}^{' + hi + '}' + body + '\\ d' + (d || 't'); }
  // Antiderivatives leave off + C, so a side can be typed into a row as it is.
  var C = '';
  var Gam = function (x) { return '\\Gamma' + P(x); };
  var psi = function (x) { return '\\psi' + P(x); };
  var zeta = function (x) { return '\\zeta' + P(x); };
  var erf = function (x) { return op('erf') + P(x); };
  var half = F('1', '2');
  var inf = '\\infty';

  // ---- The reference ---------------------------------------------------------
  //
  // A section has groups; a group has a heading and items. An item is
  //   { m: [side, relation, side, ...], n: note }  a formula, each side clickable
  //     (ex: the same thing written out, shown under it but never inserted)
  //   { table: { cols: [...], rows: [[...]] } }     a table; '#text' cells are text
  // A group can also say how to type a function (type) and where it is
  // defined (domain), and add search words (k).

  var TRIG = [
    { h: 'Right triangle', n: 'For 0 < θ < π/2', items: [
      { m: [sin(t), '=', F('\\text{opposite}', '\\text{hypotenuse}')] },
      { m: [cos(t), '=', F('\\text{adjacent}', '\\text{hypotenuse}')] },
      { m: [tan(t), '=', F('\\text{opposite}', '\\text{adjacent}')] },
      { m: [csc(t), '=', F('\\text{hypotenuse}', '\\text{opposite}')] },
      { m: [sec(t), '=', F('\\text{hypotenuse}', '\\text{adjacent}')] },
      { m: [cot(t), '=', F('\\text{adjacent}', '\\text{opposite}')] }] },
    { h: 'Unit circle', n: 'For any angle θ, where (x, y) is the point at angle θ on the unit circle', items: [
      { m: [sin(t), '=', 'y'] }, { m: [cos(t), '=', 'x'] }, { m: [tan(t), '=', F('y', 'x')] },
      { m: [csc(t), '=', F('1', 'y')] }, { m: [sec(t), '=', F('1', 'x')] }, { m: [cot(t), '=', F('x', 'y')] }] },
    { h: 'Domain', n: 'n is any integer', items: [
      { m: [sin(t) + ',\\ ' + cos(t)], n: 'Defined for every θ' },
      { m: [t, '\\ne', P('n+' + half) + '\\pi'], n: 'Domain of tan θ and sec θ' },
      { m: [t, '\\ne', 'n\\pi'], n: 'Domain of csc θ and cot θ' }] },
    { h: 'Range', items: [
      { m: ['-1', '\\le', sin(t), '\\le', '1'] },
      { m: ['-1', '\\le', cos(t), '\\le', '1'] },
      { m: ['-' + inf, '<', tan(t), '<', inf], n: 'Same for cot θ' },
      { m: [sec(t), '\\ge', '1'], n: 'or sec θ ≤ −1' },
      { m: [csc(t), '\\ge', '1'], n: 'or csc θ ≤ −1' }] },
    { h: 'Period', k: 'periodic omega', items: [
      { m: ['T', '=', F('2\\pi', '\\omega')], n: 'Period of sin(ωθ), cos(ωθ), csc(ωθ) and sec(ωθ)' },
      { m: ['T', '=', F('\\pi', '\\omega')], n: 'Period of tan(ωθ) and cot(ωθ)' }] },
    { h: 'Degrees and radians', k: 'convert conversion', n: 'x in degrees, t in radians', items: [
      { m: [F('\\pi', '180'), '=', F('t', 'x')] },
      { m: ['t', '=', F('\\pi x', '180')] },
      { m: ['x', '=', F('180t', '\\pi')] }] }
  ];

  var IDENTITIES = [
    { h: 'Tangent and cotangent', k: 'quotient', items: [
      { m: [tan(t), '=', F(sin(t), cos(t))] },
      { m: [cot(t), '=', F(cos(t), sin(t))] }] },
    { h: 'Reciprocal', items: [
      { m: [csc(t), '=', F('1', sin(t))] }, { m: [sin(t), '=', F('1', csc(t))] },
      { m: [sec(t), '=', F('1', cos(t))] }, { m: [cos(t), '=', F('1', sec(t))] },
      { m: [cot(t), '=', F('1', tan(t))] }, { m: [tan(t), '=', F('1', cot(t))] }] },
    { h: 'Pythagorean', items: [
      { m: [sq('sin', t) + '+' + sq('cos', t), '=', '1'] },
      { m: [sq('tan', t) + '+1', '=', sq('sec', t)] },
      { m: ['1+' + sq('cot', t), '=', sq('csc', t)] }] },
    { h: 'Even and odd', k: 'negative', items: [
      { m: [sin('-' + t), '=', '-' + sin(t)] }, { m: [csc('-' + t), '=', '-' + csc(t)] },
      { m: [cos('-' + t), '=', cos(t)] }, { m: [sec('-' + t), '=', sec(t)] },
      { m: [tan('-' + t), '=', '-' + tan(t)] }, { m: [cot('-' + t), '=', '-' + cot(t)] }] },
    { h: 'Periodic', n: 'n is any integer', items: [
      { m: [sin(t + '+2\\pi n'), '=', sin(t)] }, { m: [csc(t + '+2\\pi n'), '=', csc(t)] },
      { m: [cos(t + '+2\\pi n'), '=', cos(t)] }, { m: [sec(t + '+2\\pi n'), '=', sec(t)] },
      { m: [tan(t + '+\\pi n'), '=', tan(t)] }, { m: [cot(t + '+\\pi n'), '=', cot(t)] }] },
    { h: 'Cofunction', items: [
      { m: [sin(F('\\pi', '2') + '-' + t), '=', cos(t)] }, { m: [cos(F('\\pi', '2') + '-' + t), '=', sin(t)] },
      { m: [csc(F('\\pi', '2') + '-' + t), '=', sec(t)] }, { m: [sec(F('\\pi', '2') + '-' + t), '=', csc(t)] },
      { m: [tan(F('\\pi', '2') + '-' + t), '=', cot(t)] }, { m: [cot(F('\\pi', '2') + '-' + t), '=', tan(t)] }] },
    { h: 'Sum and difference', k: 'addition angle', items: [
      { m: [sin(al + '\\pm ' + be), '=', sin(al) + cos(be) + '\\pm ' + cos(al) + sin(be)] },
      { m: [cos(al + '\\pm ' + be), '=', cos(al) + cos(be) + '\\mp ' + sin(al) + sin(be)] },
      { m: [tan(al + '\\pm ' + be), '=', F(tan(al) + '\\pm ' + tan(be), '1\\mp ' + tan(al) + tan(be))] }] },
    { h: 'Double angle', items: [
      { m: [sin('2' + t), '=', '2' + sin(t) + cos(t)] },
      { m: [cos('2' + t), '=', sq('cos', t) + '-' + sq('sin', t), '=', '2' + sq('cos', t) + '-1', '=', '1-2' + sq('sin', t)] },
      { m: [tan('2' + t), '=', F('2' + tan(t), '1-' + sq('tan', t))] }] },
    { h: 'Triple angle', items: [
      { m: [sin('3' + t), '=', '3' + sin(t) + '-4' + pw('sin', 3, t)] },
      { m: [cos('3' + t), '=', '4' + pw('cos', 3, t) + '-3' + cos(t)] },
      { m: [tan('3' + t), '=', F('3' + tan(t) + '-' + pw('tan', 3, t), '1-3' + sq('tan', t))] }] },
    { h: 'Half angle', n: 'The sign is the sign of the left side', items: [
      { m: [sin(F(t, '2')), '=', '\\pm ' + R(F('1-' + cos(t), '2'))] },
      { m: [cos(F(t, '2')), '=', '\\pm ' + R(F('1+' + cos(t), '2'))] },
      { m: [tan(F(t, '2')), '=', '\\pm ' + R(F('1-' + cos(t), '1+' + cos(t)))] },
      { m: [tan(F(t, '2')), '=', F('1-' + cos(t), sin(t)), '=', F(sin(t), '1+' + cos(t))] }] },
    { h: 'Power reducing', k: 'half angle alternate squared', items: [
      { m: [sq('sin', t), '=', F('1-' + cos('2' + t), '2')] },
      { m: [sq('cos', t), '=', F('1+' + cos('2' + t), '2')] },
      { m: [sq('tan', t), '=', F('1-' + cos('2' + t), '1+' + cos('2' + t))] },
      { m: [pw('sin', 3, t), '=', F('3' + sin(t) + '-' + sin('3' + t), '4')] },
      { m: [pw('cos', 3, t), '=', F('3' + cos(t) + '+' + cos('3' + t), '4')] },
      { m: [pw('sin', 4, t), '=', F('3-4' + cos('2' + t) + '+' + cos('4' + t), '8')] },
      { m: [pw('cos', 4, t), '=', F('3+4' + cos('2' + t) + '+' + cos('4' + t), '8')] },
      { m: [sq('sin', t) + sq('cos', t), '=', F('1-' + cos('4' + t), '8')] }] },
    { h: 'Product to sum', items: [
      { m: [sin(al) + sin(be), '=', half + B(cos(al + '-' + be) + '-' + cos(al + '+' + be))] },
      { m: [cos(al) + cos(be), '=', half + B(cos(al + '-' + be) + '+' + cos(al + '+' + be))] },
      { m: [sin(al) + cos(be), '=', half + B(sin(al + '+' + be) + '+' + sin(al + '-' + be))] },
      { m: [cos(al) + sin(be), '=', half + B(sin(al + '+' + be) + '-' + sin(al + '-' + be))] }] },
    { h: 'Sum to product', items: [
      { m: [sin(al) + '+' + sin(be), '=', '2' + sin(F(al + '+' + be, '2')) + cos(F(al + '-' + be, '2'))] },
      { m: [sin(al) + '-' + sin(be), '=', '2' + cos(F(al + '+' + be, '2')) + sin(F(al + '-' + be, '2'))] },
      { m: [cos(al) + '+' + cos(be), '=', '2' + cos(F(al + '+' + be, '2')) + cos(F(al + '-' + be, '2'))] },
      { m: [cos(al) + '-' + cos(be), '=', '-2' + sin(F(al + '+' + be, '2')) + sin(F(al + '-' + be, '2'))] }] },
    { h: 'Combining a sine and a cosine', k: 'harmonic addition amplitude phase', n: 'arctan(b, a) is the angle of the point (a, b)', items: [
      { m: ['a' + sin(t) + '+b' + cos(t), '=', R('a^2+b^2') + sin(t + '+\\varphi')] },
      { m: ['\\varphi', '=', op('arctan') + P('b,a')] }] },
    { h: 'Tangent half-angle substitution', k: 'weierstrass t substitution', n: 't = tan(θ/2), for integrals of rational functions of sin and cos', items: [
      { m: [sin(t), '=', F('2t', '1+t^2')] },
      { m: [cos(t), '=', F('1-t^2', '1+t^2')] },
      { m: [tan(t), '=', F('2t', '1-t^2')] },
      { m: ['d' + t, '=', F('2', '1+t^2') + 'dt'] }] },
    { h: 'Euler’s formula', k: 'complex exponential de moivre', items: [
      { m: ['e^{i' + t + '}', '=', cos(t) + '+i' + sin(t)] },
      { m: ['e^{i\\pi}+1', '=', '0'] },
      { m: [cos(t), '=', F('e^{i' + t + '}+e^{-i' + t + '}', '2')] },
      { m: [sin(t), '=', F('e^{i' + t + '}-e^{-i' + t + '}', '2i')] },
      { m: [P(cos(t) + '+i' + sin(t)) + '^n', '=', cos('n' + t) + '+i' + sin('n' + t)], n: 'De Moivre’s formula' }] }
  ];

  var aSin = function (x) { return fn('arcsin', x); };
  var aCos = function (x) { return fn('arccos', x); };
  var aTan = function (x) { return fn('arctan', x); };
  var INVERSE = [
    { h: 'Definitions', items: [
      { m: ['y=' + aSin('x'), '\\Longleftrightarrow', 'x=' + sin('y')] },
      { m: ['y=' + aCos('x'), '\\Longleftrightarrow', 'x=' + cos('y')] },
      { m: ['y=' + aTan('x'), '\\Longleftrightarrow', 'x=' + tan('y')] }] },
    { h: 'Domain and range', k: 'arcsin arccos arctan arccsc arcsec arccot', items: [
      { table: { cols: ['#Function', '#Domain', '#Range'], rows: [
        [aSin('x'), '-1\\le x\\le 1', '-' + F('\\pi', '2') + '\\le y\\le ' + F('\\pi', '2')],
        [aCos('x'), '-1\\le x\\le 1', '0\\le y\\le \\pi'],
        [aTan('x'), '-\\infty<x<\\infty', '-' + F('\\pi', '2') + '<y<' + F('\\pi', '2')],
        [fn('arccsc', 'x'), A('x') + '\\ge 1', '-' + F('\\pi', '2') + '\\le y\\le ' + F('\\pi', '2') + ',\\ y\\ne 0'],
        [fn('arcsec', 'x'), A('x') + '\\ge 1', '0\\le y\\le \\pi,\\ y\\ne ' + F('\\pi', '2')],
        [fn('arccot', 'x'), '-\\infty<x<\\infty', '0<y<\\pi']] } }] },
    { h: 'Inverse properties', items: [
      { m: [sin(aSin('x')), '=', 'x'], n: 'For −1 ≤ x ≤ 1' },
      { m: [aSin(sin(t)), '=', t], n: 'For −π/2 ≤ θ ≤ π/2' },
      { m: [cos(aCos('x')), '=', 'x'], n: 'For −1 ≤ x ≤ 1' },
      { m: [aCos(cos(t)), '=', t], n: 'For 0 ≤ θ ≤ π' },
      { m: [tan(aTan('x')), '=', 'x'] },
      { m: [aTan(tan(t)), '=', t], n: 'For −π/2 < θ < π/2' }] },
    { h: 'Alternate notation', items: [
      { m: [op('sin') + '^{-1}x', '=', aSin('x')] },
      { m: [op('cos') + '^{-1}x', '=', aCos('x')] },
      { m: [op('tan') + '^{-1}x', '=', aTan('x')] }] },
    { h: 'More inverse identities', items: [
      { m: [aSin('x') + '+' + aCos('x'), '=', F('\\pi', '2')] },
      { m: [aTan('x') + '+' + fn('arccot', 'x'), '=', F('\\pi', '2')] },
      { m: [aTan('x') + '+' + aTan(F('1', 'x')), '=', F('\\pi', '2')], n: 'For x > 0' },
      { m: [aSin('-x'), '=', '-' + aSin('x')] },
      { m: [aCos('-x'), '=', '\\pi-' + aCos('x')] },
      { m: [aTan('-x'), '=', '-' + aTan('x')] },
      { m: [fn('arccsc', 'x'), '=', aSin(F('1', 'x'))] },
      { m: [fn('arcsec', 'x'), '=', aCos(F('1', 'x'))] },
      { m: [sin(aCos('x')), '=', R('1-x^2')] },
      { m: [cos(aSin('x')), '=', R('1-x^2')] },
      { m: [tan(aSin('x')), '=', F('x', R('1-x^2'))] },
      { m: [tan(aCos('x')), '=', F(R('1-x^2'), 'x')] },
      { m: [sin(aTan('x')), '=', F('x', R('1+x^2'))] },
      { m: [cos(aTan('x')), '=', F('1', R('1+x^2'))] }] }
  ];

  var TRIANGLES = [
    { h: 'Labels', items: [{ text: 'Angles α, β and γ are opposite sides a, b and c. R is the radius of the circle through the three corners.' }] },
    { h: 'Law of sines', items: [
      { m: [F(sin(al), 'a'), '=', F(sin(be), 'b'), '=', F(sin(ga), 'c')] },
      { m: [F('a', sin(al)), '=', '2R'] }] },
    { h: 'Law of cosines', items: [
      { m: ['a^2', '=', 'b^2+c^2-2bc' + cos(al)] },
      { m: ['b^2', '=', 'a^2+c^2-2ac' + cos(be)] },
      { m: ['c^2', '=', 'a^2+b^2-2ab' + cos(ga)] }] },
    { h: 'Law of tangents', items: [
      { m: [F('a-b', 'a+b'), '=', F(tan(F(al + '-' + be, '2')), tan(F(al + '+' + be, '2')))] },
      { m: [F('b-c', 'b+c'), '=', F(tan(F(be + '-' + ga, '2')), tan(F(be + '+' + ga, '2')))] },
      { m: [F('a-c', 'a+c'), '=', F(tan(F(al + '-' + ga, '2')), tan(F(al + '+' + ga, '2')))] }] },
    { h: 'Mollweide’s formula', items: [
      { m: [F('a+b', 'c'), '=', F(cos(F(al + '-' + be, '2')), sin(F(ga, '2')))] },
      { m: [F('a-b', 'c'), '=', F(sin(F(al + '-' + be, '2')), cos(F(ga, '2')))] }] },
    { h: 'Area', k: 'heron', items: [
      { m: ['\\text{Area}', '=', half + 'ab' + sin(ga)] },
      { m: ['\\text{Area}', '=', R('s' + P('s-a') + P('s-b') + P('s-c'))], n: 'Heron’s formula, with s = (a + b + c)/2' }] }
  ];

  // Exact values around the unit circle.
  var R2 = R('2'), R3 = R('3');
  var UNIT = [
    ['0', '0', '0', '1', '0'],
    [F('\\pi', '6'), '30', half, F(R3, '2'), F(R3, '3')],
    [F('\\pi', '4'), '45', F(R2, '2'), F(R2, '2'), '1'],
    [F('\\pi', '3'), '60', F(R3, '2'), half, R3],
    [F('\\pi', '2'), '90', '1', '0', '#undefined'],
    [F('2\\pi', '3'), '120', F(R3, '2'), '-' + half, '-' + R3],
    [F('3\\pi', '4'), '135', F(R2, '2'), '-' + F(R2, '2'), '-1'],
    [F('5\\pi', '6'), '150', half, '-' + F(R3, '2'), '-' + F(R3, '3')],
    ['\\pi', '180', '0', '-1', '0'],
    [F('7\\pi', '6'), '210', '-' + half, '-' + F(R3, '2'), F(R3, '3')],
    [F('5\\pi', '4'), '225', '-' + F(R2, '2'), '-' + F(R2, '2'), '1'],
    [F('4\\pi', '3'), '240', '-' + F(R3, '2'), '-' + half, R3],
    [F('3\\pi', '2'), '270', '-1', '0', '#undefined'],
    [F('5\\pi', '3'), '300', '-' + F(R3, '2'), half, '-' + R3],
    [F('7\\pi', '4'), '315', '-' + F(R2, '2'), F(R2, '2'), '-1'],
    [F('11\\pi', '6'), '330', '-' + half, F(R3, '2'), '-' + F(R3, '3')]
  ];
  var UNIT_CIRCLE = [
    { h: 'Exact values', k: 'special angles table', n: 'Click a value to type it', items: [
      { table: { cols: ['\\theta', '#degrees', sin(t), cos(t), tan(t)], rows: UNIT } }] }
  ];

  var sh = function (x) { return fn('sinh', x); };
  var ch = function (x) { return fn('cosh', x); };
  var th = function (x) { return fn('tanh', x); };
  var HYPERBOLIC = [
    { h: 'Definitions', items: [
      { m: [sh('x'), '=', F('e^x-e^{-x}', '2')] },
      { m: [ch('x'), '=', F('e^x+e^{-x}', '2')] },
      { m: [th('x'), '=', F(sh('x'), ch('x')), '=', F('e^x-e^{-x}', 'e^x+e^{-x}')] },
      { m: [fn('coth', 'x'), '=', F(ch('x'), sh('x'))] },
      { m: [fn('sech', 'x'), '=', F('1', ch('x'))] },
      { m: [fn('csch', 'x'), '=', F('1', sh('x'))] }] },
    { h: 'Pythagorean', items: [
      { m: [sq('cosh', 'x') + '-' + sq('sinh', 'x'), '=', '1'] },
      { m: ['1-' + sq('tanh', 'x'), '=', op('sech') + '^2x'] },
      { m: [sq('coth', 'x') + '-1', '=', op('csch') + '^2x'] }] },
    { h: 'Even and odd', items: [
      { m: [sh('-x'), '=', '-' + sh('x')] },
      { m: [ch('-x'), '=', ch('x')] },
      { m: [th('-x'), '=', '-' + th('x')] }] },
    { h: 'Sum and difference', items: [
      { m: [sh('x\\pm y'), '=', sh('x') + ch('y') + '\\pm ' + ch('x') + sh('y')] },
      { m: [ch('x\\pm y'), '=', ch('x') + ch('y') + '\\pm ' + sh('x') + sh('y')] },
      { m: [th('x\\pm y'), '=', F(th('x') + '\\pm ' + th('y'), '1\\pm ' + th('x') + th('y'))] }] },
    { h: 'Double angle', items: [
      { m: [sh('2x'), '=', '2' + sh('x') + ch('x')] },
      { m: [ch('2x'), '=', sq('cosh', 'x') + '+' + sq('sinh', 'x'), '=', '2' + sq('cosh', 'x') + '-1', '=', '1+2' + sq('sinh', 'x')] },
      { m: [th('2x'), '=', F('2' + th('x'), '1+' + sq('tanh', 'x'))] }] },
    { h: 'Half angle and power reducing', items: [
      { m: [sq('sinh', 'x'), '=', F(ch('2x') + '-1', '2')] },
      { m: [sq('cosh', 'x'), '=', F(ch('2x') + '+1', '2')] },
      { m: [sh(F('x', '2')), '=', '\\pm ' + R(F(ch('x') + '-1', '2'))], n: 'The sign is the sign of x' },
      { m: [ch(F('x', '2')), '=', R(F(ch('x') + '+1', '2'))] },
      { m: [th(F('x', '2')), '=', F(sh('x'), ch('x') + '+1')] }] },
    { h: 'Exponentials and the link to trig', k: 'complex osborn', items: [
      { m: [ch('x') + '+' + sh('x'), '=', 'e^x'] },
      { m: [ch('x') + '-' + sh('x'), '=', 'e^{-x}'] },
      { m: [P(ch('x') + '+' + sh('x')) + '^n', '=', ch('nx') + '+' + sh('nx')] },
      { m: [sh('ix'), '=', 'i' + sin('x')] },
      { m: [ch('ix'), '=', cos('x')] },
      { m: [th('ix'), '=', 'i' + tan('x')] }] },
    { h: 'Inverses as logarithms', k: 'arcsinh arccosh arctanh arcoth arsech arcsch', items: [
      { m: [fn('arcsinh', 'x'), '=', ln('x+' + R('x^2+1'))] },
      { m: [fn('arccosh', 'x'), '=', ln('x+' + R('x^2-1'))], n: 'For x ≥ 1' },
      { m: [fn('arctanh', 'x'), '=', half + ln(F('1+x', '1-x'))], n: 'For |x| < 1' },
      { m: [fn('arccoth', 'x'), '=', half + ln(F('x+1', 'x-1'))], n: 'For |x| > 1' },
      { m: [fn('arcsech', 'x'), '=', ln(F('1+' + R('1-x^2'), 'x'))], n: 'For 0 < x ≤ 1' },
      { m: [fn('arccsch', 'x'), '=', ln(F('1', 'x') + '+' + R(F('1', 'x^2') + '+1'))], n: 'For x ≠ 0' }] }
  ];

  var DERIVATIVES = [
    { h: 'Trig', items: [
      { m: [dx(sin('x')), '=', cos('x')] },
      { m: [dx(cos('x')), '=', '-' + sin('x')] },
      { m: [dx(tan('x')), '=', sq('sec', 'x')] },
      { m: [dx(cot('x')), '=', '-' + sq('csc', 'x')] },
      { m: [dx(sec('x')), '=', sec('x') + tan('x')] },
      { m: [dx(csc('x')), '=', '-' + csc('x') + cot('x')] },
      { m: [dx(sin('u')), '=', cos('u') + F('du', 'dx')], n: 'Chain rule: every derivative here works the same way with u in place of x' }] },
    { h: 'Inverse trig', items: [
      { m: [dx(aSin('x')), '=', F('1', R('1-x^2'))] },
      { m: [dx(aCos('x')), '=', '-' + F('1', R('1-x^2'))] },
      { m: [dx(aTan('x')), '=', F('1', '1+x^2')] },
      { m: [dx(fn('arccot', 'x')), '=', '-' + F('1', '1+x^2')] },
      { m: [dx(fn('arcsec', 'x')), '=', F('1', A('x') + R('x^2-1'))] },
      { m: [dx(fn('arccsc', 'x')), '=', '-' + F('1', A('x') + R('x^2-1'))] }] },
    { h: 'Hyperbolic', items: [
      { m: [dx(sh('x')), '=', ch('x')] },
      { m: [dx(ch('x')), '=', sh('x')] },
      { m: [dx(th('x')), '=', op('sech') + '^2x'] },
      { m: [dx(fn('coth', 'x')), '=', '-' + op('csch') + '^2x'] },
      { m: [dx(fn('sech', 'x')), '=', '-' + fn('sech', 'x') + th('x')] },
      { m: [dx(fn('csch', 'x')), '=', '-' + fn('csch', 'x') + fn('coth', 'x')] }] },
    { h: 'Inverse hyperbolic', items: [
      { m: [dx(fn('arcsinh', 'x')), '=', F('1', R('x^2+1'))] },
      { m: [dx(fn('arccosh', 'x')), '=', F('1', R('x^2-1'))], n: 'For x > 1' },
      { m: [dx(fn('arctanh', 'x')), '=', F('1', '1-x^2')], n: 'For |x| < 1' },
      { m: [dx(fn('arccoth', 'x')), '=', F('1', '1-x^2')], n: 'For |x| > 1' },
      { m: [dx(fn('arcsech', 'x')), '=', '-' + F('1', 'x' + R('1-x^2'))] },
      { m: [dx(fn('arccsch', 'x')), '=', '-' + F('1', A('x') + R('1+x^2'))] }] }
  ];

  var INTEGRALS = [
    { h: 'Trig', n: 'Each answer is + C, left off so it can be typed into a row', items: [
      { m: [I(sin('x')), '=', '-' + cos('x') + C] },
      { m: [I(cos('x')), '=', sin('x') + C] },
      { m: [I(tan('x')), '=', ln(A(sec('x'))) + C, '=', '-' + ln(A(cos('x'))) + C] },
      { m: [I(cot('x')), '=', ln(A(sin('x'))) + C] },
      { m: [I(sec('x')), '=', ln(A(sec('x') + '+' + tan('x'))) + C] },
      { m: [I(csc('x')), '=', '-' + ln(A(csc('x') + '+' + cot('x'))) + C, '=', ln(A(csc('x') + '-' + cot('x'))) + C] },
      { m: [I(sq('sec', 'x')), '=', tan('x') + C] },
      { m: [I(sq('csc', 'x')), '=', '-' + cot('x') + C] },
      { m: [I(sec('x') + tan('x')), '=', sec('x') + C] },
      { m: [I(csc('x') + cot('x')), '=', '-' + csc('x') + C] },
      { m: [I(sin('ax')), '=', '-' + F(cos('ax'), 'a') + C] },
      { m: [I(cos('ax')), '=', F(sin('ax'), 'a') + C] }] },
    { h: 'Powers of trig', items: [
      { m: [I(sq('sin', 'x')), '=', F('x', '2') + '-' + F(sin('2x'), '4') + C] },
      { m: [I(sq('cos', 'x')), '=', F('x', '2') + '+' + F(sin('2x'), '4') + C] },
      { m: [I(sq('tan', 'x')), '=', tan('x') + '-x' + C] },
      { m: [I(sq('cot', 'x')), '=', '-' + cot('x') + '-x' + C] },
      { m: [I(pw('sin', 3, 'x')), '=', F(pw('cos', 3, 'x'), '3') + '-' + cos('x') + C] },
      { m: [I(pw('cos', 3, 'x')), '=', sin('x') + '-' + F(pw('sin', 3, 'x'), '3') + C] },
      { m: [I(pw('sec', 3, 'x')), '=', half + P(sec('x') + tan('x') + '+' + ln(A(sec('x') + '+' + tan('x')))) + C] },
      { m: [I(pw('csc', 3, 'x')), '=', half + P('-' + csc('x') + cot('x') + '+' + ln(A(csc('x') + '-' + cot('x')))) + C] },
      { m: [I(sin('x') + cos('x')), '=', F(sq('sin', 'x'), '2') + C] }] },
    { h: 'Reduction formulas', k: 'power n', items: [
      { m: [I(pw('sin', 'n', 'x')), '=', '-' + F(pw('sin', 'n-1', 'x') + cos('x'), 'n') + '+' + F('n-1', 'n') + I(pw('sin', 'n-2', 'x'))] },
      { m: [I(pw('cos', 'n', 'x')), '=', F(pw('cos', 'n-1', 'x') + sin('x'), 'n') + '+' + F('n-1', 'n') + I(pw('cos', 'n-2', 'x'))] },
      { m: [I(pw('tan', 'n', 'x')), '=', F(pw('tan', 'n-1', 'x'), 'n-1') + '-' + I(pw('tan', 'n-2', 'x'))] },
      { m: [I(pw('sec', 'n', 'x')), '=', F(pw('sec', 'n-2', 'x') + tan('x'), 'n-1') + '+' + F('n-2', 'n-1') + I(pw('sec', 'n-2', 'x'))] }] },
    { h: 'Giving inverse trig', k: 'arcsin arctan arcsec trig substitution', n: 'a > 0', items: [
      { m: [I(F('1', R('a^2-x^2'))), '=', aSin(F('x', 'a')) + C] },
      { m: [I(F('1', 'a^2+x^2')), '=', F('1', 'a') + aTan(F('x', 'a')) + C] },
      { m: [I(F('1', 'x' + R('x^2-a^2'))), '=', F('1', 'a') + fn('arcsec', F(A('x'), 'a')) + C] },
      { m: [I(R('a^2-x^2')), '=', F('x', '2') + R('a^2-x^2') + '+' + F('a^2', '2') + aSin(F('x', 'a')) + C] }] },
    { h: 'Of inverse trig', items: [
      { m: [I(aSin('x')), '=', 'x' + aSin('x') + '+' + R('1-x^2') + C] },
      { m: [I(aCos('x')), '=', 'x' + aCos('x') + '-' + R('1-x^2') + C] },
      { m: [I(aTan('x')), '=', 'x' + aTan('x') + '-' + half + ln('1+x^2') + C] }] },
    { h: 'Hyperbolic', items: [
      { m: [I(sh('x')), '=', ch('x') + C] },
      { m: [I(ch('x')), '=', sh('x') + C] },
      { m: [I(th('x')), '=', ln(ch('x')) + C] },
      { m: [I(fn('coth', 'x')), '=', ln(A(sh('x'))) + C] },
      { m: [I(fn('sech', 'x')), '=', aTan(sh('x')) + C] },
      { m: [I(fn('csch', 'x')), '=', ln(A(th(F('x', '2')))) + C] },
      { m: [I(op('sech') + '^2x'), '=', th('x') + C] },
      { m: [I(op('csch') + '^2x'), '=', '-' + fn('coth', 'x') + C] },
      { m: [I(fn('sech', 'x') + th('x')), '=', '-' + fn('sech', 'x') + C] },
      { m: [I(fn('csch', 'x') + fn('coth', 'x')), '=', '-' + fn('csch', 'x') + C] }] },
    { h: 'Giving inverse hyperbolic', k: 'arcsinh arccosh arctanh', n: 'a > 0', items: [
      { m: [I(F('1', R('x^2+a^2'))), '=', fn('arcsinh', F('x', 'a')) + C, '=', ln('x+' + R('x^2+a^2')) + C] },
      { m: [I(F('1', R('x^2-a^2'))), '=', ln(A('x+' + R('x^2-a^2'))) + C], n: 'Equal to arccosh(x/a) + C for x > a' },
      { m: [I(F('1', 'a^2-x^2')), '=', F('1', '2a') + ln(A(F('a+x', 'a-x'))) + C], n: 'Equal to (1/a) arctanh(x/a) + C for |x| < a' }] }
  ];

  // ---- Series ----------------------------------------------------------------
  //
  // Sums are written the way the calculator reads them, so a side typed into a
  // row evaluates (or graphs, when it has x in it). An item's ex is the same
  // series written out term by term: shown for reading, never inserted.

  function S(lo, hi, body, v) { return '\\sum_{' + (v || 'n') + '=' + lo + '}^{' + hi + '}' + body; }
  function Sn(lo, body) { return S(lo, inf, body); }
  var neg = '\\left(-1\\right)';
  var lim = '\\lim_{n\\to\\infty}';
  function T(s) { return '\\text{' + s + '}'; }

  var SERIES = [
    { h: 'Geometric', k: 'geometric ratio common', n: 'a is the first term, r the common ratio', items: [
      { m: [S('0', 'N-1', 'ar^n'), '=', F('a' + P('1-r^N'), '1-r')], n: 'The first N terms, for r ≠ 1 (when r = 1 the sum is aN)', ex: 'a+ar+ar^2+\\cdots+ar^{N-1}' },
      { m: [Sn('0', 'ar^n'), '=', F('a', '1-r')], n: 'Converges for |r| < 1, diverges for |r| ≥ 1', ex: 'a+ar+ar^2+ar^3+\\cdots' },
      { m: [Sn('1', 'ar^n'), '=', F('ar', '1-r')], n: 'Starting at n = 1: first term over (1 − r), for |r| < 1' },
      { m: [Sn('0', 'nr^n'), '=', F('r', P('1-r') + '^2')], n: 'For |r| < 1; the derivative of the geometric series times r' },
      { m: [Sn('0', 'n^2r^n'), '=', F('r' + P('1+r'), P('1-r') + '^3')], n: 'For |r| < 1' }] },
    { h: 'Arithmetic', k: 'arithmetic difference common', n: 'a₁ is the first term, d the common difference', items: [
      { m: ['a_n', '=', 'a_1+' + P('n-1') + 'd'], n: 'The nth term' },
      { m: [S('1', 'n', P('a_1+' + P('k-1') + 'd'), 'k'), '=', F('n', '2') + P('2a_1+' + P('n-1') + 'd'), '=', F('n' + P('a_1+a_n'), '2')], n: 'n terms: the average of the first and last, times n', ex: 'a_1+\\left(a_1+d\\right)+\\left(a_1+2d\\right)+\\cdots+a_n' }] },
    { h: 'Sums of powers', k: 'faulhaber power sum integers squares cubes', items: [
      { m: [S('1', 'n', '1', 'k'), '=', 'n'] },
      { m: [S('1', 'n', 'k', 'k'), '=', F('n' + P('n+1'), '2')], ex: '1+2+3+\\cdots+n' },
      { m: [S('1', 'n', 'k^2', 'k'), '=', F('n' + P('n+1') + P('2n+1'), '6')], ex: '1+4+9+\\cdots+n^2' },
      { m: [S('1', 'n', 'k^3', 'k'), '=', P(F('n' + P('n+1'), '2')) + '^2'], n: 'The square of 1 + 2 + … + n', ex: '1+8+27+\\cdots+n^3' },
      { m: [S('1', 'n', 'k^4', 'k'), '=', F('n' + P('n+1') + P('2n+1') + P('3n^2+3n-1'), '30')] },
      { m: [S('1', 'n', P('2k-1'), 'k'), '=', 'n^2'], n: 'The first n odd numbers', ex: '1+3+5+\\cdots+\\left(2n-1\\right)' }] },
    { h: 'p-series and harmonic series', k: 'p series harmonic zeta basel', items: [
      { m: [Sn('1', F('1', 'n^p')), '=', zeta('p')], n: 'Converges for p > 1, diverges for p ≤ 1', ex: '1+\\frac{1}{2^p}+\\frac{1}{3^p}+\\cdots' },
      { m: [Sn('1', F('1', 'n'))], n: 'The harmonic series: diverges, though slowly', ex: '1+\\frac{1}{2}+\\frac{1}{3}+\\frac{1}{4}+\\cdots' },
      { m: ['H_n', '=', S('1', 'n', F('1', 'k'), 'k')], n: 'The nth harmonic number; Hₙ ≈ ln n + γ for large n (γ ≈ 0.5772156649)' },
      { m: [Sn('1', F('1', 'n^2')), '=', F('\\pi^2', '6')], n: 'The Basel problem' },
      { m: [Sn('1', F('1', 'n^4')), '=', F('\\pi^4', '90')] },
      { m: [Sn('1', F('1', P('2n-1') + '^2')), '=', F('\\pi^2', '8')], n: 'Odd squares only' }] },
    { h: 'Alternating series', k: 'alternating leibniz ln 2', items: [
      { m: [Sn('1', F(neg + '^{n+1}', 'n')), '=', ln('2')], n: 'The alternating harmonic series: converges, but not absolutely', ex: '1-\\frac{1}{2}+\\frac{1}{3}-\\frac{1}{4}+\\cdots' },
      { m: [Sn('0', F(neg + '^n', '2n+1')), '=', F('\\pi', '4')], n: 'The Leibniz series', ex: '1-\\frac{1}{3}+\\frac{1}{5}-\\frac{1}{7}+\\cdots' },
      { m: [Sn('1', F(neg + '^{n+1}', 'n^2')), '=', F('\\pi^2', '12')] },
      { m: [A('S-S_N'), '\\le', 'b_{N+1}'], n: 'Error after N terms of Σ(−1)ⁿbₙ when the alternating series test applies: at most the first term left out' }] },
    { h: 'Telescoping', k: 'telescoping partial fractions cancel', n: 'Split the term into a difference, often with partial fractions, so neighbouring terms cancel', items: [
      { m: [S('1', 'N', P('b_n-b_{n+1}')), '=', 'b_1-b_{N+1}'], n: 'So the infinite sum is b₁ − lim bₙ when that limit exists', ex: '\\left(b_1-b_2\\right)+\\left(b_2-b_3\\right)+\\cdots+\\left(b_N-b_{N+1}\\right)' },
      { m: [F('1', 'n' + P('n+1')), '=', F('1', 'n') + '-' + F('1', 'n+1')] },
      { m: [Sn('1', F('1', 'n' + P('n+1'))), '=', '1'] },
      { m: [Sn('1', F('1', 'n' + P('n+2'))), '=', F('3', '4')], n: 'Terms two apart: 1/(n(n+2)) = ½(1/n − 1/(n+2))' },
      { m: [Sn('2', F('1', 'n^2-1')), '=', F('3', '4')] },
      { m: [S('1', 'N', ln(F('n+1', 'n'))), '=', ln('N+1')], n: 'So Σ ln(1 + 1/n) diverges' }] },
    { h: 'Sums for e and π', k: 'constant euler number e pi', items: [
      { m: [Sn('0', F('1', 'n!')), '=', 'e'], ex: '1+1+\\frac{1}{2!}+\\frac{1}{3!}+\\cdots' },
      { m: [Sn('0', F(neg + '^n', 'n!')), '=', F('1', 'e')] },
      { m: [Sn('1', F('n', '2^n')), '=', '2'] },
      { m: [Sn('0', F('1', '2^n')), '=', '2'], ex: '1+\\frac{1}{2}+\\frac{1}{4}+\\frac{1}{8}+\\cdots' },
      { m: [Sn('1', F('1', 'n^2')), '=', F('\\pi^2', '6')] },
      { m: [Sn('0', F(neg + '^n', '2n+1')), '=', F('\\pi', '4')] }] },
    { h: 'Taylor series', k: 'taylor maclaurin polynomial remainder lagrange', n: 'f⁽ⁿ⁾ is the nth derivative of f; a Maclaurin series is a Taylor series at a = 0', items: [
      { m: ['f' + P('x'), '=', Sn('0', F('f^{\\left(n\\right)}' + P('a'), 'n!') + P('x-a') + '^n')], n: 'The Taylor series of f at a, where it converges to f', ex: 'f\\left(a\\right)+f\'\\left(a\\right)\\left(x-a\\right)+\\frac{f\'\'\\left(a\\right)}{2!}\\left(x-a\\right)^2+\\cdots' },
      { m: ['f' + P('x'), '=', Sn('0', F('f^{\\left(n\\right)}' + P('0'), 'n!') + 'x^n')], n: 'Maclaurin series', ex: 'f\\left(0\\right)+f\'\\left(0\\right)x+\\frac{f\'\'\\left(0\\right)}{2!}x^2+\\cdots' },
      { m: ['T_N' + P('x'), '=', S('0', 'N', F('f^{\\left(n\\right)}' + P('a'), 'n!') + P('x-a') + '^n')], n: 'The Taylor polynomial of degree N' },
      { m: ['R_N' + P('x'), '=', F('f^{\\left(N+1\\right)}' + P('c'), P('N+1') + '!') + P('x-a') + '^{N+1}'], n: 'Lagrange remainder f(x) − T_N(x), for some c between a and x' },
      { m: [A('R_N' + P('x')), '\\le', F('M', P('N+1') + '!') + A('x-a') + '^{N+1}'], n: 'Taylor’s inequality, where |f⁽ᴺ⁺¹⁾| ≤ M between a and x' }] },
    { h: 'Maclaurin series of common functions', k: 'maclaurin taylor expansion exp sin cos ln arctan sinh cosh binomial', n: 'Each grey note says where the series converges', items: [
      { m: ['e^x', '=', Sn('0', F('x^n', 'n!'))], n: 'Every x', ex: '1+x+\\frac{x^2}{2!}+\\frac{x^3}{3!}+\\cdots' },
      { m: [sin('x'), '=', Sn('0', F(neg + '^nx^{2n+1}', P('2n+1') + '!'))], n: 'Every x', ex: 'x-\\frac{x^3}{3!}+\\frac{x^5}{5!}-\\cdots' },
      { m: [cos('x'), '=', Sn('0', F(neg + '^nx^{2n}', P('2n') + '!'))], n: 'Every x', ex: '1-\\frac{x^2}{2!}+\\frac{x^4}{4!}-\\cdots' },
      { m: [F('1', '1-x'), '=', Sn('0', 'x^n')], n: '|x| < 1', ex: '1+x+x^2+x^3+\\cdots' },
      { m: [F('1', '1+x'), '=', Sn('0', neg + '^nx^n')], n: '|x| < 1', ex: '1-x+x^2-x^3+\\cdots' },
      { m: [F('1', P('1-x') + '^2'), '=', Sn('1', 'nx^{n-1}')], n: '|x| < 1', ex: '1+2x+3x^2+4x^3+\\cdots' },
      { m: [ln('1+x'), '=', Sn('1', F(neg + '^{n+1}x^n', 'n'))], n: '−1 < x ≤ 1', ex: 'x-\\frac{x^2}{2}+\\frac{x^3}{3}-\\cdots' },
      { m: ['-' + ln('1-x'), '=', Sn('1', F('x^n', 'n'))], n: '−1 ≤ x < 1', ex: 'x+\\frac{x^2}{2}+\\frac{x^3}{3}+\\cdots' },
      { m: [fn('arctan', 'x'), '=', Sn('0', F(neg + '^nx^{2n+1}', '2n+1'))], n: '|x| ≤ 1', ex: 'x-\\frac{x^3}{3}+\\frac{x^5}{5}-\\cdots' },
      { m: [fn('arcsin', 'x'), '=', Sn('0', F(P('2n') + '!', '4^n' + P('n!') + '^2' + P('2n+1')) + 'x^{2n+1}')], n: '|x| ≤ 1', ex: 'x+\\frac{1}{2}\\cdot\\frac{x^3}{3}+\\frac{1\\cdot3}{2\\cdot4}\\cdot\\frac{x^5}{5}+\\cdots' },
      { m: [fn('sinh', 'x'), '=', Sn('0', F('x^{2n+1}', P('2n+1') + '!'))], n: 'Every x', ex: 'x+\\frac{x^3}{3!}+\\frac{x^5}{5!}+\\cdots' },
      { m: [fn('cosh', 'x'), '=', Sn('0', F('x^{2n}', P('2n') + '!'))], n: 'Every x', ex: '1+\\frac{x^2}{2!}+\\frac{x^4}{4!}+\\cdots' },
      { m: [fn('arctanh', 'x'), '=', Sn('0', F('x^{2n+1}', '2n+1'))], n: '|x| < 1', ex: 'x+\\frac{x^3}{3}+\\frac{x^5}{5}+\\cdots' },
      { m: ['e^{-x^2}', '=', Sn('0', F(neg + '^nx^{2n}', 'n!'))], n: 'Every x; integrate term by term for erf', ex: '1-x^2+\\frac{x^4}{2!}-\\frac{x^6}{3!}+\\cdots' },
      { m: [P('1+x') + '^{\\alpha}', '=', Sn('0', '\\binom{\\alpha}{n}x^n')], n: 'Binomial series: |x| < 1, or every x when α is a whole number (then it stops). The coefficient (α choose n) = α(α−1)…(α−n+1)/n!, typed ;nck', ex: '1+\\alpha x+\\frac{\\alpha\\left(\\alpha-1\\right)}{2!}x^2+\\cdots' },
      { m: [R('1+x'), '=', '1+' + F('x', '2') + '-' + F('x^2', '8') + '+' + F('x^3', '16') + '-\\cdots'], n: 'α = ½ in the binomial series; |x| ≤ 1' },
      { m: [tan('x'), '=', 'x+' + F('x^3', '3') + '+' + F('2x^5', '15') + '+' + F('17x^7', '315') + '+\\cdots'], n: '|x| < π/2; no simple general term' }] },
    { h: 'Power series', k: 'power series radius interval convergence term by term', n: 'cₙ are the coefficients and a the centre', items: [
      { m: [Sn('0', 'c_n' + P('x-a') + '^n')], n: 'Converges for |x − a| < R and diverges for |x − a| > R; test the two endpoints x = a ± R on their own', ex: 'c_0+c_1\\left(x-a\\right)+c_2\\left(x-a\\right)^2+\\cdots' },
      { m: ['R', '=', lim + A(F('c_n', 'c_{n+1}'))], n: 'Radius of convergence, when the limit exists (∞ means every x)' },
      { m: [F('1', 'R'), '=', '\\limsup_{n\\to\\infty}' + A('c_n') + '^{' + F('1', 'n') + '}'], n: 'Cauchy–Hadamard formula: always works' },
      { m: [dx(Sn('0', 'c_nx^n')), '=', Sn('1', 'nc_nx^{n-1}')], n: 'Differentiate term by term; the radius stays R' },
      { m: [I(Sn('0', 'c_nx^n')), '=', Sn('0', F('c_nx^{n+1}', 'n+1'))], n: 'Integrate term by term (+ C); the radius stays R' }] },
    { h: 'Fourier series', k: 'fourier trigonometric periodic coefficients parseval', n: 'f has period 2L; for period 2π put L = π', items: [
      { m: ['f' + P('x'), '=', F('a_0', '2') + '+' + Sn('1', P('a_n' + cos(F('n\\pi x', 'L')) + '+b_n' + sin(F('n\\pi x', 'L'))))], n: 'Converges to f where f is smooth, and to the average of the two sides at a jump', ex: '\\frac{a_0}{2}+a_1\\cos\\frac{\\pi x}{L}+b_1\\sin\\frac{\\pi x}{L}+a_2\\cos\\frac{2\\pi x}{L}+\\cdots' },
      { m: ['a_n', '=', F('1', 'L') + DI('-L', 'L', 'f' + P('x') + cos(F('n\\pi x', 'L')), 'x')], n: 'n = 0, 1, 2, …; a₀/2 is the average of f' },
      { m: ['b_n', '=', F('1', 'L') + DI('-L', 'L', 'f' + P('x') + sin(F('n\\pi x', 'L')), 'x')], n: 'n = 1, 2, 3, …; an even f has every bₙ = 0, an odd f every aₙ = 0' },
      { m: ['f' + P('x'), '=', S('-' + inf, inf, 'c_ne^{' + F('in\\pi x', 'L') + '}')], n: 'Complex form' },
      { m: ['c_n', '=', F('1', '2L') + DI('-L', 'L', 'f' + P('x') + 'e^{-' + F('in\\pi x', 'L') + '}', 'x')] },
      { m: [F('1', 'L') + DI('-L', 'L', 'f' + P('x') + '^2', 'x'), '=', F('a_0^2', '2') + '+' + Sn('1', P('a_n^2+b_n^2'))], n: 'Parseval’s identity' }] },
    { h: 'Fourier series of common waves', k: 'fourier square sawtooth triangle wave', n: 'Period 2π. Insert a sum to graph it; change ∞ to a number such as 10 to see a partial sum', items: [
      { m: ['f' + P('x'), '=', F('4', '\\pi') + Sn('1', F(sin(P('2n-1') + 'x'), '2n-1'))], n: 'Square wave: 1 on (0, π) and −1 on (−π, 0)', ex: '\\frac{4}{\\pi}\\left(\\sin x+\\frac{\\sin 3x}{3}+\\frac{\\sin 5x}{5}+\\cdots\\right)' },
      { m: ['f' + P('x'), '=', '2' + Sn('1', F(neg + '^{n+1}' + sin('nx'), 'n'))], n: 'Sawtooth wave: x on (−π, π)', ex: '2\\left(\\sin x-\\frac{\\sin 2x}{2}+\\frac{\\sin 3x}{3}-\\cdots\\right)' },
      { m: ['f' + P('x'), '=', F('\\pi', '2') + '-' + F('4', '\\pi') + Sn('1', F(cos(P('2n-1') + 'x'), P('2n-1') + '^2'))], n: 'Triangle wave: |x| on (−π, π)', ex: '\\frac{\\pi}{2}-\\frac{4}{\\pi}\\left(\\cos x+\\frac{\\cos 3x}{9}+\\frac{\\cos 5x}{25}+\\cdots\\right)' },
      { m: ['f' + P('x'), '=', F('\\pi^2', '3') + '+4' + Sn('1', F(neg + '^n' + cos('nx'), 'n^2'))], n: 'Repeated parabola: x² on (−π, π); at x = π it gives Σ 1/n² = π²/6' }] }
  ];

  var an = 'a_n', sa = Sn('1', 'a_n'), sb = Sn('1', 'b_n');
  var CONVERGENCE = [
    { h: 'Divergence test (nth term test)', k: 'nth term divergence limit zero', items: [
      { m: [lim + an + '\\ne 0', '\\Rightarrow', sa + '\\ ' + T('diverges')], n: 'If the limit is 0 the test says nothing (the harmonic series has limit 0 and diverges)' }] },
    { h: 'Geometric series test', k: 'geometric ratio', items: [
      { m: [Sn('0', 'ar^n') + '\\ ' + T('converges'), '\\iff', A('r') + '<1'], n: 'To a/(1 − r), for a ≠ 0' }] },
    { h: 'p-series test', k: 'p series', items: [
      { m: [Sn('1', F('1', 'n^p')) + '\\ ' + T('converges'), '\\iff', 'p>1'], n: 'p ≤ 1 diverges, so Σ 1/n and Σ 1/√n diverge' }] },
    { h: 'Integral test', k: 'integral improper', n: 'f positive, continuous and decreasing for x ≥ 1, with aₙ = f(n)', items: [
      { m: [sa + '\\ ' + T('converges'), '\\iff', DI('1', inf, 'f' + P('x'), 'x') + '\\ ' + T('converges')] },
      { m: [DI('N+1', inf, 'f' + P('x'), 'x'), '\\le', 'S-S_N', '\\le', DI('N', inf, 'f' + P('x'), 'x')], n: 'Bounds on the error after N terms' }] },
    { h: 'Comparison test', k: 'direct comparison', n: '0 ≤ aₙ ≤ bₙ for every n past some point', items: [
      { m: [sb + '\\ ' + T('converges'), '\\Rightarrow', sa + '\\ ' + T('converges')] },
      { m: [sa + '\\ ' + T('diverges'), '\\Rightarrow', sb + '\\ ' + T('diverges')], n: 'Compare with geometric series and p-series' }] },
    { h: 'Limit comparison test', k: 'limit comparison', n: 'aₙ > 0 and bₙ > 0', items: [
      { m: [lim + F('a_n', 'b_n'), '=', 'c'], n: '0 < c < ∞: both converge or both diverge. c = 0 and Σbₙ converges: Σaₙ converges. c = ∞ and Σbₙ diverges: Σaₙ diverges' }] },
    { h: 'Ratio test', k: 'ratio factorial', items: [
      { m: [lim + A(F('a_{n+1}', 'a_n')), '=', 'L'], n: 'L < 1: converges absolutely. L > 1 or L = ∞: diverges. L = 1: no conclusion. Best for factorials and nth powers' }] },
    { h: 'Root test', k: 'root nth root', items: [
      { m: [lim + A(an) + '^{' + F('1', 'n') + '}', '=', 'L'], n: 'L < 1: converges absolutely. L > 1 or L = ∞: diverges. L = 1: no conclusion. Best when aₙ is something to the nth power' }] },
    { h: 'Alternating series test', k: 'alternating leibniz', n: 'bₙ > 0', items: [
      { m: ['b_{n+1}\\le b_n\\ ' + T('and') + '\\ ' + lim + 'b_n=0', '\\Rightarrow', Sn('1', neg + '^{n+1}b_n') + '\\ ' + T('converges')] },
      { m: [A('S-S_N'), '\\le', 'b_{N+1}'], n: 'The error after N terms is at most the next term, and has its sign' }] },
    { h: 'Absolute and conditional convergence', k: 'absolute conditional rearrangement', items: [
      { m: [Sn('1', A(an)) + '\\ ' + T('converges'), '\\Rightarrow', sa + '\\ ' + T('converges')], n: 'Σaₙ then converges absolutely, and any rearrangement has the same sum' },
      { m: [sa + '\\ ' + T('converges and') + '\\ ' + Sn('1', A(an)) + '\\ ' + T('diverges')], n: 'Conditional convergence: rearranging the terms can give any sum (Riemann rearrangement theorem). Example: Σ(−1)ⁿ⁺¹/n' }] },
    { h: 'Choosing a test', k: 'which test strategy', items: [
      { text: '1. Does aₙ fail to go to 0? Then it diverges (divergence test).' },
      { text: '2. Geometric or p-series? Read the answer off directly.' },
      { text: '3. Alternating? Try the alternating series test, and check absolute convergence.' },
      { text: '4. Factorials or nth powers? Ratio test; aₙ = (something)ⁿ: root test.' },
      { text: '5. A fraction of powers of n? Limit comparison with the p-series of the leading terms.' },
      { text: '6. aₙ = f(n) with f easy to integrate? Integral test.' },
      { text: 'To check numerically, type the sum with ∞ on top into a row: it shows the value, or says it diverges.' }] }
  ];

  // Laplace transforms: 𝓛{f(t)} = F(s). Click F(s) to type the transform.
  function Lp(x) { return '\\mathcal{L}\\left\\{' + x + '\\right\\}'; }
  function iLp(x) { return '\\mathcal{L}^{-1}\\left\\{' + x + '\\right\\}'; }
  var Fs = 'F' + P('s'), Gs = 'G' + P('s'), ft = 'f' + P('t'), gt = 'g' + P('t');
  function u(x) { return 'u' + P(x); }
  function dl(x) { return '\\delta' + P(x); }
  function E(x) { return 'e^{' + x + '}'; }
  var LAPLACE = [
    { h: 'Definition', k: 'laplace transform definition exponential order', n: 'f is defined for t ≥ 0; s is the transform variable', items: [
      { m: [Lp(ft), '=', Fs, '=', DI('0', inf, E('-st') + ft)], n: 'Exists for s > a when f is piecewise continuous and |f(t)| ≤ Meᵃᵗ (exponential order a)' },
      { m: [Lp(ft), '=', '\\lim_{A\\to\\infty}' + DI('0', 'A', E('-st') + ft)], n: 'The improper integral written as a limit' },
      { m: ['\\lim_{s\\to\\infty}' + Fs, '=', '0'], n: 'True of every transform of a function, so s, 1 or eˢ are not transforms of one (δ is the exception)' },
      { text: 'Solve on an expression offers “Laplace transform” (in t, or the row’s own variable); Solve on an expression in s offers the inverse. Type ;lt or ;ilt for 𝓛{ } and 𝓛⁻¹{ }, and Solve works out the inside.' }] },
    { h: 'Inverse transform', k: 'inverse laplace bromwich mellin complex inversion residue', items: [
      { m: [ft, '=', iLp(Fs)] },
      { m: [ft, '=', F('1', '2\\pi i') + '\\int_{\\gamma-i\\infty}^{\\gamma+i\\infty}' + E('st') + Fs + '\\ ds'], n: 'The Bromwich integral: a vertical line Re(s) = γ to the right of every singularity of F, for t > 0' },
      { m: [ft, '=', S('1', 'm', T('Res') + P(E('st') + Fs + ',\\ s_k'), 'k')], n: 'The Bromwich integral by residues, summed over the m poles s₁, …, sₘ of F (F rational, or F → 0 fast enough)' },
      { m: [iLp('a' + Fs + '+b' + Gs), '=', 'a' + ft + '+b' + gt], n: 'The inverse is linear too; it is unique for continuous f (Lerch’s theorem)' },
      { text: 'In practice: split F(s) into partial fractions (Solve → Partial fractions), complete the square in s² + bs + c, then read each piece off the table with the shifting rules.' }] },
    { h: 'Table of transforms', k: 'laplace table pairs power exponential sine cosine sinh cosh gamma', n: 'Each grey note gives where the transform exists; a, b, c are constants and n = 0, 1, 2, …', items: [
      { m: [Lp('1'), '=', F('1', 's')], n: 's > 0' },
      { m: [Lp('t'), '=', F('1', 's^2')], n: 's > 0' },
      { m: [Lp('t^n'), '=', F('n!', 's^{n+1}')], n: 's > 0' },
      { m: [Lp('t^a'), '=', F(Gam('a+1'), 's^{a+1}')], n: 'a > −1, s > 0' },
      { m: [Lp(R('t')), '=', F(R('\\pi'), '2s^{3/2}')], n: 's > 0' },
      { m: [Lp(F('1', R('t'))), '=', R(F('\\pi', 's'))], n: 's > 0' },
      { m: [Lp(E('at')), '=', F('1', 's-a')], n: 's > a' },
      { m: [Lp('t^n' + E('at')), '=', F('n!', P('s-a') + '^{n+1}')], n: 's > a' },
      { m: [Lp(sin('bt')), '=', F('b', 's^2+b^2')], n: 's > 0' },
      { m: [Lp(cos('bt')), '=', F('s', 's^2+b^2')], n: 's > 0' },
      { m: [Lp(fn('sinh', 'bt')), '=', F('b', 's^2-b^2')], n: 's > |b|' },
      { m: [Lp(fn('cosh', 'bt')), '=', F('s', 's^2-b^2')], n: 's > |b|' },
      { m: [Lp(E('at') + sin('bt')), '=', F('b', P('s-a') + '^2+b^2')], n: 's > a' },
      { m: [Lp(E('at') + cos('bt')), '=', F('s-a', P('s-a') + '^2+b^2')], n: 's > a' },
      { m: [Lp('t' + sin('bt')), '=', F('2bs', P('s^2+b^2') + '^2')], n: 's > 0' },
      { m: [Lp('t' + cos('bt')), '=', F('s^2-b^2', P('s^2+b^2') + '^2')], n: 's > 0' },
      { m: [Lp(sin('bt') + '-bt' + cos('bt')), '=', F('2b^3', P('s^2+b^2') + '^2')], n: 's > 0; resonance terms' },
      { m: [Lp(sin('bt') + '+bt' + cos('bt')), '=', F('2bs^2', P('s^2+b^2') + '^2')], n: 's > 0' },
      { m: [Lp('1-' + cos('bt')), '=', F('b^2', 's' + P('s^2+b^2'))], n: 's > 0' },
      { m: [Lp('bt-' + sin('bt')), '=', F('b^3', 's^2' + P('s^2+b^2'))], n: 's > 0' },
      { m: [Lp(F(E('at') + '-' + E('bt'), 'a-b')), '=', F('1', P('s-a') + P('s-b'))], n: 'a ≠ b, s > max(a, b)' },
      { m: [Lp(F('a' + E('at') + '-b' + E('bt'), 'a-b')), '=', F('s', P('s-a') + P('s-b'))], n: 'a ≠ b, s > max(a, b)' },
      { m: [Lp(F(sin('bt'), 't')), '=', fn('arctan', F('b', 's'))], n: 's > 0' },
      { m: [Lp(ln('t')), '=', '-' + F('\\gamma+' + ln('s'), 's')], n: 's > 0; γ ≈ 0.5772156649 is the Euler–Mascheroni constant' },
      { m: [Lp(erf(R('t'))), '=', F('1', 's' + R('s+1'))], n: 's > 0' }] },
    { h: 'Unit step and delta', k: 'heaviside unit step dirac delta impulse switch piecewise', n: 'u(t − c) is 0 for t < c and 1 for t > c (also written u_c(t) or H(t − c)); type u(t − c) or H(t − c). δ(t − c) is the Dirac delta, an impulse at t = c; c ≥ 0. Laplace integrals start just below 0, so an impulse at t = 0 counts whole', items: [
      { m: [Lp(u('t-c')), '=', F(E('-cs'), 's')], n: 's > 0' },
      { m: [Lp(u('t-c') + 'f' + P('t-c')), '=', E('-cs') + Fs], n: 'Second shifting theorem: delay f by c' },
      { m: [Lp(u('t-c') + gt), '=', E('-cs') + Lp('g' + P('t+c'))], n: 'The form to use when g is not written in t − c' },
      { m: [iLp(E('-cs') + Fs), '=', u('t-c') + 'f' + P('t-c')] },
      { m: [Lp(dl('t')), '=', '1'] },
      { m: [Lp(dl('t-c')), '=', E('-cs')] },
      { m: [DI('0', inf, ft + dl('t-c')), '=', 'f' + P('c')], n: 'The sifting property, for f continuous at c' },
      { m: [Lp(u('t-a') + '-' + u('t-b')), '=', F(E('-as') + '-' + E('-bs'), 's')], n: 'A box: on for a ≤ t < b' },
      { m: [Lp(ft), '=', F(DI('0', 'T', E('-st') + ft), '1-' + E('-sT'))], n: 'f periodic with period T' }] },
    { h: 'Properties', k: 'linearity shift shifting theorem scaling multiplication division by t', items: [
      { m: [Lp('a' + ft + '+b' + gt), '=', 'a' + Fs + '+b' + Gs], n: 'Linearity' },
      { m: [Lp(E('at') + ft), '=', 'F' + P('s-a')], n: 'First shifting theorem (shift in s)' },
      { m: [Lp(u('t-c') + 'f' + P('t-c')), '=', E('-cs') + Fs], n: 'Second shifting theorem (shift in t)' },
      { m: [Lp('f' + P('at')), '=', F('1', 'a') + 'F' + P(F('s', 'a'))], n: 'Scaling, a > 0' },
      { m: [Lp('t' + ft), '=', '-' + "F'" + P('s')] },
      { m: [Lp('t^n' + ft), '=', neg + '^n' + 'F^{\\left(n\\right)}' + P('s')], n: 'Multiplying by t differentiates in s' },
      { m: [Lp(F(ft, 't')), '=', '\\int_s^{\\infty}F' + P('\\sigma') + '\\ d\\sigma'], n: 'Dividing by t integrates in s, when lim f(t)/t as t → 0⁺ exists' }] },
    { h: 'Derivatives and integrals', k: 'derivative integral initial conditions ode differential equation', items: [
      { m: [Lp("f'" + P('t')), '=', 's' + Fs + '-f' + P('0')] },
      { m: [Lp("f''" + P('t')), '=', 's^2' + Fs + '-sf' + P('0') + "-f'" + P('0')] },
      { m: [Lp("f'''" + P('t')), '=', 's^3' + Fs + '-s^2f' + P('0') + "-sf'" + P('0') + "-f''" + P('0')] },
      { m: [Lp('f^{\\left(n\\right)}' + P('t')), '=', 's^n' + Fs + '-' + S('1', 'n', 's^{n-k}f^{\\left(k-1\\right)}' + P('0'), 'k')], ex: 's^nF\\left(s\\right)-s^{n-1}f\\left(0\\right)-s^{n-2}f\'\\left(0\\right)-\\cdots-f^{\\left(n-1\\right)}\\left(0\\right)' },
      { m: [Lp(DI('0', 't', 'f' + P('\\tau'), '\\tau')), '=', F(Fs, 's')] },
      { text: 'To solve a linear ODE: transform both sides, put in the initial values, solve for Y(s), then invert with partial fractions and the table.' }] },
    { h: 'Convolution', k: 'convolution product star', items: [
      { m: [P('f*g') + P('t'), '=', DI('0', 't', 'f' + P('\\tau') + 'g' + P('t-\\tau'), '\\tau')], n: 'The convolution; f * g = g * f' },
      { m: [Lp(P('f*g') + P('t')), '=', Fs + Gs] },
      { m: [iLp(Fs + Gs), '=', DI('0', 't', 'f' + P('\\tau') + 'g' + P('t-\\tau'), '\\tau')], n: 'Inverts a product without partial fractions' },
      { m: [iLp(F('1', 's') + Fs), '=', DI('0', 't', 'f' + P('\\tau'), '\\tau')] }] },
    { h: 'Limit theorems', k: 'initial value theorem final value theorem', items: [
      { m: ['\\lim_{t\\to0^+}' + ft, '=', '\\lim_{s\\to\\infty}s' + Fs], n: 'Initial value theorem' },
      { m: ['\\lim_{t\\to\\infty}' + ft, '=', '\\lim_{s\\to0}s' + Fs], n: 'Final value theorem: only when every pole of sF(s) has Re(s) < 0 (no sin or cos left, nothing growing)' }] }
  ];

  // Fourier transforms: 𝓕{f(x)} = F(ω) = ∫ f(x)e^{−iωx} dx, the convention
  // Solve uses. Click F(ω) to type the transform.
  var om = '\\omega ';
  function Fo(x) { return '\\mathcal{F}\\left\\{' + x + '\\right\\}'; }
  function iFo(x) { return '\\mathcal{F}^{-1}\\left\\{' + x + '\\right\\}'; }
  function Fc(x) { return '\\mathcal{F}_c\\left\\{' + x + '\\right\\}'; }
  function Fsn(x) { return '\\mathcal{F}_s\\left\\{' + x + '\\right\\}'; }
  function Fw(x) { return 'F' + P(x || om); }
  function Gw(x) { return 'G' + P(x || om); }
  var fx = 'f' + P('x'), gx = 'g' + P('x');
  function WI(body, d) { return '\\int_{-\\infty}^{\\infty}' + body + '\\ d' + (d || 'x'); }
  function sgn(x) { return op('sgn') + P(x); }
  function bar(x) { return '\\overline{' + x + '}'; }
  var FOURIER = [
    { h: 'Definition', k: 'fourier transform definition frequency spectrum absolutely integrable', n: 'f is defined on the whole line; ω is the angular frequency', items: [
      { m: [Fo(fx), '=', Fw(), '=', WI(fx + E('-i' + om + 'x'))], n: 'Exists when ∫|f(x)| dx is finite; δ, 1, sin and cos have transforms with δ in them' },
      { m: [Fw(), '=', WI(fx + cos(om + 'x')) + '-i' + WI(fx + sin(om + 'x'))], n: 'The same integral split into real and imaginary parts' },
      { m: ['\\lim_{\\left|' + om + '\\right|\\to\\infty}' + Fw(), '=', '0'], n: 'Riemann–Lebesgue lemma, for absolutely integrable f' },
      { text: 'Solve on an expression in x (or t) offers “Fourier transform”, “Fourier cosine transform” and “Fourier sine transform”; Solve on an expression in ω offers the inverse. Type ;ft, ;ift, ;fct or ;fst for 𝓕{ }, 𝓕⁻¹{ }, 𝓕_c{ } and 𝓕_s{ }, and Solve works out the inside.' }] },
    { h: 'Inverse transform', k: 'inverse fourier integral theorem', items: [
      { m: [fx, '=', iFo(Fw())] },
      { m: [fx, '=', F('1', '2\\pi') + WI(Fw() + E('i' + om + 'x'), om)], n: 'At a jump of f the integral gives the average of the two one-sided limits' },
      { m: [iFo('a' + Fw() + '+b' + Gw()), '=', 'a' + fx + '+b' + gx], n: 'The inverse is linear too' },
      { text: 'In practice: split F(ω) into partial fractions in iω (Solve → Partial fractions), then read each piece off the table with the shift rules. Poles in the lower half plane give terms for x > 0.' }] },
    { h: 'Other conventions', k: 'unitary ordinary frequency hertz xi convention 2 pi', n: 'Books differ in where the 2π goes; this panel and Solve use the first row', items: [
      { table: { cols: ['#Transform', '#Inverse'], rows: [
        [WI(fx + E('-i' + om + 'x')), F('1', '2\\pi') + WI(Fw() + E('i' + om + 'x'), om)],
        [F('1', R('2\\pi')) + WI(fx + E('-i' + om + 'x')), F('1', R('2\\pi')) + WI(Fw() + E('i' + om + 'x'), om)],
        [WI(fx + E('-2\\pi i\\xi x')), WI('\\hat{f}' + P('\\xi') + E('2\\pi i\\xi x'), '\\xi')]] } },
      { m: ['\\hat{f}' + P('\\xi'), '=', Fw('2\\pi\\xi')], n: 'Ordinary frequency ξ (in hertz when x is time) from angular frequency ω = 2πξ' }] },
    { h: 'Table of transforms', k: 'fourier table pairs gaussian exponential decay box rect triangle sinc lorentzian sech', n: 'a > 0 and b are constants, n = 0, 1, 2, …; u is the unit step, u(x) = 1 for x ≥ 0 and 0 before (type {x≥0:1,0})', items: [
      { m: [Fo(E('-a\\left|x\\right|')), '=', F('2a', 'a^2+' + om + '^2')] },
      { m: [Fo(E('-ax') + u('x')), '=', F('1', 'a+i' + om)], n: 'Decay for x > 0, zero before' },
      { m: [Fo(E('ax') + u('-x')), '=', F('1', 'a-i' + om)] },
      { m: [Fo('x^n' + E('-ax') + u('x')), '=', F('n!', P('a+i' + om) + '^{n+1}')] },
      { m: [Fo(E('-ax') + cos('bx') + u('x')), '=', F('a+i' + om, P('a+i' + om) + '^2+b^2')] },
      { m: [Fo(E('-ax') + sin('bx') + u('x')), '=', F('b', P('a+i' + om) + '^2+b^2')] },
      { m: [Fo(E('-ax^2')), '=', R(F('\\pi', 'a')) + E('-' + F(om + '^2', '4a'))], n: 'A Gaussian transforms to a Gaussian' },
      { m: [Fo(E('-' + F('x^2', '2'))), '=', R('2\\pi') + E('-' + F(om + '^2', '2'))] },
      { m: [Fo(u('x+a') + '-' + u('x-a')), '=', F('2' + sin('a' + om), om)], n: 'A box of width 2a: 1 for |x| < a (type {−a<x<a:1,0})' },
      { m: [Fo(op('max') + P('1-' + F(A('x'), 'a') + ',0')), '=', F('4' + pw('sin', '2', P(F('a' + om, '2'))), 'a' + om + '^2')], n: 'A triangle of height 1 and half-width a' },
      { m: [Fo(F(sin('ax'), 'x')), '=', '\\pi' + B(u(om + '+a') + '-' + u(om + '-a'))], n: 'The sinc function transforms to a box' },
      { m: [Fo(F('1', 'x^2+a^2')), '=', F('\\pi', 'a') + E('-a\\left|' + om + '\\right|')], n: 'Lorentzian (Cauchy) profile' },
      { m: [Fo(F('x', 'x^2+a^2')), '=', '-i\\pi' + sgn(om) + E('-a\\left|' + om + '\\right|')] },
      { m: [Fo(fn('sech', 'ax')), '=', F('\\pi', 'a') + fn('sech', F('\\pi' + om, '2a'))] },
      { m: [Fo(F('1', R(A('x')))), '=', R(F('2\\pi', A(om)))] }] },
    { h: 'Delta, step and waves', k: 'dirac delta heaviside sign signum constant sine cosine comb distribution generalized', n: 'These are generalized functions: the integral is read in the sense of distributions; δ is the Dirac delta and a is real', items: [
      { m: [Fo(dl('x')), '=', '1'] },
      { m: [Fo(dl('x-a')), '=', E('-ia' + om)] },
      { m: [Fo('1'), '=', '2\\pi' + dl(om)] },
      { m: [Fo(E('iax')), '=', '2\\pi' + dl(om + '-a')] },
      { m: [Fo(cos('ax')), '=', '\\pi' + B(dl(om + '-a') + '+' + dl(om + '+a'))] },
      { m: [Fo(sin('ax')), '=', '-i\\pi' + B(dl(om + '-a') + '-' + dl(om + '+a'))] },
      { m: [Fo(sgn('x')), '=', F('2', 'i' + om)] },
      { m: [Fo(u('x')), '=', '\\pi' + dl(om) + '+' + F('1', 'i' + om)] },
      { m: [Fo(F('1', 'x')), '=', '-i\\pi' + sgn(om)], n: 'As a principal value; this is the Hilbert transform kernel' },
      { m: [Fo('x^n'), '=', '2\\pi i^n' + '\\delta^{\\left(n\\right)}' + P(om)] },
      { m: [Fo('\\sum_{n=-\\infty}^{\\infty}' + dl('x-nT')), '=', F('2\\pi', 'T') + '\\sum_{k=-\\infty}^{\\infty}' + dl(om + '-' + F('2\\pi k', 'T'))], n: 'Dirac comb with spacing T' }] },
    { h: 'Properties', k: 'linearity shift shifting modulation scaling reflection conjugate duality symmetry even odd real', items: [
      { m: [Fo('a' + fx + '+b' + gx), '=', 'a' + Fw() + '+b' + Gw()], n: 'Linearity' },
      { m: [Fo('f' + P('x-a')), '=', E('-ia' + om) + Fw()], n: 'Shift in x' },
      { m: [Fo(E('iax') + fx), '=', Fw(om + '-a')], n: 'Shift in ω' },
      { m: [Fo(fx + cos('ax')), '=', half + B(Fw(om + '-a') + '+' + Fw(om + '+a'))], n: 'Modulation' },
      { m: [Fo(fx + sin('ax')), '=', F('1', '2i') + B(Fw(om + '-a') + '-' + Fw(om + '+a'))] },
      { m: [Fo('f' + P('ax')), '=', F('1', A('a')) + Fw(F(om, 'a'))], n: 'Scaling, a ≠ 0: squeezing f spreads F' },
      { m: [Fo('f' + P('-x')), '=', Fw('-' + om)], n: 'Reflection' },
      { m: [Fo(bar(fx)), '=', bar(Fw('-' + om))], n: 'Conjugation' },
      { m: [Fo('F' + P('x')), '=', '2\\pi f' + P('-' + om)], n: 'Duality: every pair gives another' },
      { m: [Fw('-' + om), '=', bar(Fw())], n: 'f real. Real and even f: F is real and even. Real and odd f: F is imaginary and odd' }] },
    { h: 'Derivatives and integrals', k: 'derivative integral differentiation multiplication by x ode', items: [
      { m: [Fo("f'" + P('x')), '=', 'i' + om + Fw()], n: 'f → 0 as x → ±∞' },
      { m: [Fo("f''" + P('x')), '=', '-' + om + '^2' + Fw()] },
      { m: [Fo('f^{\\left(n\\right)}' + P('x')), '=', P('i' + om) + '^n' + Fw()], n: 'Differentiating multiplies by iω' },
      { m: [Fo('x' + fx), '=', "iF'" + P(om)] },
      { m: [Fo('x^n' + fx), '=', 'i^n' + 'F^{\\left(n\\right)}' + P(om)], n: 'Multiplying by x differentiates in ω' },
      { m: [Fo('\\int_{-\\infty}^{x}f' + P('\\tau') + '\\ d\\tau'), '=', F(Fw(), 'i' + om) + '+\\pi F' + P('0') + dl(om)] },
      { text: 'To solve a linear ODE on the whole line: transform both sides, solve for Y(ω), then invert. The answer is the solution that decays at ±∞.' }] },
    { h: 'Convolution', k: 'convolution product star', items: [
      { m: [P('f*g') + P('x'), '=', WI('f' + P('\\tau') + 'g' + P('x-\\tau'), '\\tau')], n: 'The convolution over the whole line; f * g = g * f' },
      { m: [Fo(P('f*g') + P('x')), '=', Fw() + Gw()] },
      { m: [Fo(fx + gx), '=', F('1', '2\\pi') + P('F*G') + P(om)] },
      { m: [iFo(Fw() + Gw()), '=', WI('f' + P('\\tau') + 'g' + P('x-\\tau'), '\\tau')], n: 'Inverts a product' }] },
    { h: 'Parseval and Plancherel', k: 'parseval plancherel energy power uncertainty', items: [
      { m: [WI(A(fx) + '^2'), '=', F('1', '2\\pi') + WI(A(Fw()) + '^2', om)], n: 'Energy is the same on both sides (Plancherel)' },
      { m: [WI(fx + bar(gx)), '=', F('1', '2\\pi') + WI(Fw() + bar(Gw()), om)], n: 'Parseval' },
      { m: ['\\Delta x\\ \\Delta' + om, '\\ge', half], n: 'Uncertainty principle, with Δ the standard deviations of |f|² and |F|²; equality for Gaussians' }] },
    { h: 'Cosine and sine transforms', k: 'fourier cosine sine transform half line semi infinite', n: 'For f on x ≥ 0 only. For an ODE or PDE on x ≥ 0, use the sine transform when f(0) is given and the cosine transform when f′(0) is given', items: [
      { m: [Fc(fx), '=', DI('0', inf, fx + cos(om + 'x'), 'x')], n: 'Inverse: f(x) = (2/π)∫₀^∞ F_c(ω)cos ωx dω' },
      { m: [Fsn(fx), '=', DI('0', inf, fx + sin(om + 'x'), 'x')], n: 'Inverse: f(x) = (2/π)∫₀^∞ F_s(ω)sin ωx dω' },
      { m: [Fc(E('-ax')), '=', F('a', 'a^2+' + om + '^2')], n: 'a > 0' },
      { m: [Fsn(E('-ax')), '=', F(om, 'a^2+' + om + '^2')], n: 'a > 0' },
      { m: [Fc("f'" + P('x')), '=', om + '\\mathcal{F}_s\\left\\{f\\right\\}-f' + P('0')] },
      { m: [Fsn("f'" + P('x')), '=', '-' + om + '\\mathcal{F}_c\\left\\{f\\right\\}'] },
      { m: [Fc("f''" + P('x')), '=', '-' + om + '^2\\mathcal{F}_c\\left\\{f\\right\\}-' + "f'" + P('0')], n: 'Use when f′(0) is given' },
      { m: [Fsn("f''" + P('x')), '=', '-' + om + '^2\\mathcal{F}_s\\left\\{f\\right\\}+' + om + 'f' + P('0')], n: 'Use when f(0) is given' },
      { m: [Fo(fx), '=', '2\\mathcal{F}_c\\left\\{f\\right\\}'], n: 'f even' }] },
    { h: 'Uses and links', k: 'heat equation kernel pde laplace relation fourier series dft fft discrete', items: [
      { m: [F('\\partial u', '\\partial t') + '=k' + F('\\partial^2u', '\\partial x^2'), '\\Rightarrow', '\\hat{u}' + P(om + ',t') + '=' + Fw() + E('-k' + om + '^2t')], n: 'Heat equation on the whole line, u(x, 0) = f(x): transform in x, solve the ODE in t' },
      { m: ['u' + P('x,t'), '=', F('1', R('4\\pi kt')) + WI('f' + P('y') + E('-' + F(P('x-y') + '^2', '4kt')), 'y')], n: 'Inverting gives a convolution with the heat kernel' },
      { m: [Fw(), '=', 'F_{\\mathcal{L}}' + P('i' + om)], n: 'F_𝓛(s) = 𝓛{f}(s) put at s = iω: true when f = 0 for x < 0 and the Laplace integral converges on Re s = 0' },
      { m: ['X_k', '=', S('0', 'N-1', 'x_n' + E('-' + F('2\\pi ikn', 'N')))], n: 'Discrete Fourier transform of N samples; inverse x_n = (1/N)Σ X_k e^{2πikn/N}. In a Python script: numpy.fft.fft' },
      { text: 'A Fourier series is the transform of a periodic function: its transform is a comb of deltas at the harmonics, 2π Σ cₙ δ(ω − nπ/L).' }] }
  ];

  // Other transforms: Z, Mellin, Hilbert and Hankel. Typed with ;zt, ;mt,
  // ;hil and ;hank; Solve reads them.
  function Zt(x) { return '\\mathcal{Z}\\left\\{' + x + '\\right\\}'; }
  function iZt(x) { return '\\mathcal{Z}^{-1}\\left\\{' + x + '\\right\\}'; }
  function Mt(x) { return '\\mathcal{M}\\left\\{' + x + '\\right\\}'; }
  function Ht(x) { return '\\mathcal{H}\\left\\{' + x + '\\right\\}'; }
  function Hk(nu, x) { return '\\mathcal{H}_{' + nu + '}\\left\\{' + x + '\\right\\}'; }
  var Xz = 'X' + P('z');
  function J(nu, x) { return 'J_{' + nu + '}' + P(x); }
  var OTHER = [
    { h: 'Z-transform: definition', k: 'z transform discrete sequence difference equation', n: 'For a sequence xₙ, n = 0, 1, 2, … (type it in n). Type ;zt and ;izt', items: [
      { m: [Zt('x_n'), '=', Xz, '=', S('0', inf, 'x_nz^{-n}')], n: 'Converges for |z| outside a circle through the largest pole' },
      { m: ['x_n', '=', iZt(Xz), '=', F('1', '2\\pi i') + '\\oint_C ' + Xz + 'z^{n-1}\\ dz'], n: 'C circles every pole; in practice split X(z)/z into partial fractions and read off the table' },
      { text: 'Solve on an expression in n offers “Z-transform”; on an expression in z, the inverse.' }] },
    { h: 'Z-transform: table', k: 'z transform table unit step impulse geometric ramp', n: 'a and b are constants', items: [
      { m: [Zt('\\delta_n'), '=', '1'], n: 'The unit impulse: 1 at n = 0, 0 after' },
      { m: [Zt('1'), '=', F('z', 'z-1')], n: '|z| > 1; the unit step' },
      { m: [Zt('a^n'), '=', F('z', 'z-a')], n: '|z| > |a|' },
      { m: [Zt('n'), '=', F('z', P('z-1') + '^2')] },
      { m: [Zt('n^2'), '=', F('z' + P('z+1'), P('z-1') + '^3')] },
      { m: [Zt('na^n'), '=', F('az', P('z-a') + '^2')] },
      { m: [Zt(sin('bn')), '=', F('z' + sin('b'), 'z^2-2z' + cos('b') + '+1')] },
      { m: [Zt(cos('bn')), '=', F('z' + P('z-' + cos('b')), 'z^2-2z' + cos('b') + '+1')] },
      { m: [Zt('a^n' + sin('bn')), '=', F('az' + sin('b'), 'z^2-2az' + cos('b') + '+a^2')] }] },
    { h: 'Z-transform: properties', k: 'z transform shift delay advance convolution initial final value', items: [
      { m: [Zt('x_{n-k}'), '=', 'z^{-k}' + Xz], n: 'Delay by k (xₙ = 0 for n < 0)' },
      { m: [Zt('x_{n+1}'), '=', 'z' + Xz + '-zx_0'] },
      { m: [Zt('x_{n+2}'), '=', 'z^2' + Xz + '-z^2x_0-zx_1'], n: 'Use these to solve recurrences, as the Laplace transform solves ODEs' },
      { m: [Zt('a^nx_n'), '=', 'X' + P(F('z', 'a'))] },
      { m: [Zt('nx_n'), '=', "-zX'" + P('z')] },
      { m: [Zt(S('0', 'n', 'x_ky_{n-k}', 'k')), '=', Xz + 'Y' + P('z')], n: 'Convolution' },
      { m: ['x_0', '=', '\\lim_{z\\to\\infty}' + Xz], n: 'Initial value theorem' },
      { m: ['\\lim_{n\\to\\infty}x_n', '=', '\\lim_{z\\to1}' + P('z-1') + Xz], n: 'Final value theorem, when the limit exists' }] },
    { h: 'Mellin transform', k: 'mellin transform gamma power scaling', n: 'Type ;mt. Solve works out the integral', items: [
      { m: [Mt(fx), '=', 'F' + P('s'), '=', DI('0', inf, 'x^{s-1}' + fx, 'x')], n: 'Converges in a strip a < Re s < b' },
      { m: [fx, '=', F('1', '2\\pi i') + '\\int_{c-i\\infty}^{c+i\\infty}x^{-s}F' + P('s') + '\\ ds'], n: 'The inverse, with c in the strip' },
      { m: [Mt(E('-x')), '=', Gam('s')], n: 'Re s > 0' },
      { m: [Mt(E('-ax')), '=', 'a^{-s}' + Gam('s')], n: 'a > 0, Re s > 0' },
      { m: [Mt(E('-x^2')), '=', half + Gam(F('s', '2'))], n: 'Re s > 0' },
      { m: [Mt(F('1', '1+x')), '=', F('\\pi', sin('\\pi s'))], n: '0 < Re s < 1' },
      { m: [Mt(sin('x')), '=', Gam('s') + sin(F('\\pi s', '2'))], n: '−1 < Re s < 1' },
      { m: [Mt(cos('x')), '=', Gam('s') + cos(F('\\pi s', '2'))], n: '0 < Re s < 1' },
      { m: [Mt(ln('1+x')), '=', F('\\pi', 's' + sin('\\pi s'))], n: '−1 < Re s < 0' },
      { m: [Mt('x^a' + fx), '=', 'F' + P('s+a')] },
      { m: [Mt('f' + P('ax')), '=', 'a^{-s}F' + P('s')], n: 'a > 0' },
      { m: [Mt('f' + P('x^a')), '=', F('1', 'a') + 'F' + P(F('s', 'a'))], n: 'a > 0' },
      { m: [Mt("xf'" + P('x')), '=', '-sF' + P('s')] },
      { m: [Mt(ln('x') + fx), '=', "F'" + P('s')] }] },
    { h: 'Hilbert transform', k: 'hilbert transform analytic signal principal value quadrature', n: 'Type ;hil. Solve does ratios of polynomials, sines and cosines', items: [
      { m: [Ht(fx), '=', F('1', '\\pi') + '\\operatorname{p.v.}\\int_{-\\infty}^{\\infty}' + F('f' + P('\\tau'), 'x-\\tau') + '\\ d\\tau'], n: 'The principal value: the same distance left and right of τ = x is cut out' },
      { m: [Ht(cos('ax')), '=', sin('ax')], n: 'a > 0' },
      { m: [Ht(sin('ax')), '=', '-' + cos('ax')], n: 'a > 0' },
      { m: [Ht(F('1', '1+x^2')), '=', F('x', '1+x^2')] },
      { m: [Ht(F('x', '1+x^2')), '=', '-' + F('1', '1+x^2')] },
      { m: [Ht(F(sin('x'), 'x')), '=', F('1-' + cos('x'), 'x')] },
      { m: [Ht(dl('x')), '=', F('1', '\\pi x')] },
      { m: [Ht(u('x+a') + '-' + u('x-a')), '=', F('1', '\\pi') + ln(A(F('x+a', 'x-a')))], n: 'A box of half-width a' },
      { m: [Ht(Ht(fx)), '=', '-' + fx], n: 'So the inverse is −ℋ' },
      { m: [Fo(Ht(fx)), '=', '-i' + sgn(om) + Fw()], n: 'In frequency: positive frequencies turned by −90°, negative by +90°' },
      { m: [fx + '+i' + Ht(fx)], n: 'The analytic signal: no negative frequencies; its modulus is the envelope' }] },
    { h: 'Hankel transform', k: 'hankel transform bessel radial circular symmetry', n: 'Type ;hank (order ν, then the function of r). Solve tries the integral', items: [
      { m: [Hk('\\nu', 'f' + P('r')), '=', 'F_{\\nu}' + P('k'), '=', DI('0', inf, 'f' + P('r') + J('\\nu', 'kr') + 'r', 'r')] },
      { m: ['f' + P('r'), '=', DI('0', inf, 'F_{\\nu}' + P('k') + J('\\nu', 'kr') + 'k', 'k')], n: 'It is its own inverse' },
      { m: [Hk('0', E('-ar^2')), '=', F(E('-' + F('k^2', '4a')), '2a')], n: 'a > 0' },
      { m: [Hk('0', E('-ar')), '=', F('a', P('a^2+k^2') + '^{3/2}')], n: 'a > 0' },
      { m: [Hk('0', F(E('-ar'), 'r')), '=', F('1', R('a^2+k^2'))], n: 'a > 0' },
      { m: [Hk('0', F('1', 'r')), '=', F('1', 'k')] },
      { m: [Hk('\\nu', 'f' + P('ar')), '=', F('1', 'a^2') + 'F_{\\nu}' + P(F('k', 'a'))], n: 'a > 0' },
      { m: [Hk('0', "f''" + P('r') + '+' + F('1', 'r') + "f'" + P('r')), '=', '-k^2F_0' + P('k')], n: 'The radial Laplacian becomes multiplying by −k²' },
      { m: [Fo('f' + P(R('x^2+y^2'))), '=', '2\\pi F_0' + P(R('\\omega_x^2+\\omega_y^2'))], n: 'A 2D Fourier transform of a circularly symmetric function is a Hankel transform of order 0' }] }
  ];

  var SPECIAL = [
    { h: 'Gamma function Γ(x)', type: 'Gamma(x)', domain: 'Every x except 0, −1, −2, … (and complex z in a z row)', k: 'factorial', items: [
      { m: [Gam('x'), '=', DI('0', inf, 't^{x-1}e^{-t}')], n: 'The definition, for x > 0; the rest follows from Γ(x + 1) = xΓ(x)' },
      { m: [Gam('x+1'), '=', 'x' + Gam('x')] },
      { m: [Gam('n'), '=', P('n-1') + '!'], n: 'n a positive integer; x! = Γ(x + 1) for any x' },
      { m: [Gam(half), '=', R('\\pi')] },
      { m: [Gam('x') + Gam('1-x'), '=', F('\\pi', sin('\\pi x'))], n: 'Reflection formula' }] },
    { h: 'Digamma function ψ(x)', type: 'psi(x)', domain: 'Every x except 0, −1, −2, …', k: 'psi polygamma harmonic', items: [
      { m: [psi('x'), '=', '\\frac{d}{dx}' + ln(Gam('x')), '=', F("\\Gamma '" + P('x'), Gam('x'))], n: 'The definition' },
      { m: [psi('x+1'), '=', psi('x') + '+' + F('1', 'x')] },
      { m: [psi('1'), '=', '-\\gamma'], n: 'γ ≈ 0.5772156649 is the Euler–Mascheroni constant (in the app, γ is an ordinary variable)' },
      { m: [psi('n'), '=', '\\sum_{k=1}^{n-1}' + F('1', 'k') + '-\\gamma'], n: 'n a positive integer' },
      { m: [psi('x'), '=', '-\\gamma+\\sum_{k=0}^{\\infty}' + P(F('1', 'k+1') + '-' + F('1', 'k+x'))] },
      { m: [psi('1-x') + '-' + psi('x'), '=', '\\pi' + cot('\\pi x')], n: 'Reflection formula' }] },
    { h: 'Beta function B(a, b)', type: 'B(a, b)', domain: 'a > 0 and b > 0 for the integral; elsewhere through Γ', items: [
      { m: ['B' + P('a,b'), '=', DI('0', '1', 't^{a-1}' + P('1-t') + '^{b-1}')], n: 'The definition' },
      { m: ['B' + P('a,b'), '=', F(Gam('a') + Gam('b'), Gam('a+b'))] },
      { m: ['B' + P('a,b'), '=', 'B' + P('b,a')] },
      { m: ['B' + P('a,b'), '=', '2' + DI('0', F('\\pi', '2'), pw('sin', '2a-1', t) + pw('cos', '2b-1', t), t)] }] },
    { h: 'Riemann zeta function ζ(s)', type: 'zeta(s)', domain: 'Every s except 1 (and complex s in a z row)', k: 'riemann basel', items: [
      { m: [zeta('s'), '=', '\\sum_{n=1}^{\\infty}' + F('1', 'n^s')], n: 'The definition, for s > 1; other s by analytic continuation' },
      { m: [zeta('s'), '=', '\\prod_{p\\ \\text{prime}}' + F('1', '1-p^{-s}')], n: 'Euler product, for s > 1' },
      { m: [zeta('s'), '=', '2^s\\pi^{s-1}' + sin(F('\\pi s', '2')) + Gam('1-s') + zeta('1-s')], n: 'Functional equation' },
      { m: [zeta('2'), '=', F('\\pi^2', '6')], n: 'The Basel problem' },
      { m: [zeta('4'), '=', F('\\pi^4', '90')] },
      { m: [zeta('0'), '=', '-' + half] },
      { m: [zeta('-1'), '=', '-' + F('1', '12')] },
      { m: [zeta('-2n'), '=', '0'], n: 'The trivial zeros, n a positive integer' }] },
    { h: 'Error functions erf, erfc, erfi', type: 'erf(x), erfc(x), erfi(x)', domain: 'Every x', k: 'gaussian normal', items: [
      { m: [erf('x'), '=', F('2', R('\\pi')) + DI('0', 'x', 'e^{-t^2}')], n: 'The definition' },
      { m: [op('erfc') + P('x'), '=', '1-' + erf('x'), '=', F('2', R('\\pi')) + DI('x', inf, 'e^{-t^2}')], n: 'Complementary error function' },
      { m: [op('erfi') + P('x'), '=', '-i' + erf('ix'), '=', F('2', R('\\pi')) + DI('0', 'x', 'e^{t^2}')], n: 'Imaginary error function' },
      { m: [erf('-x'), '=', '-' + erf('x')] },
      { m: ['\\lim_{x\\to\\infty}' + erf('x'), '=', '1'] },
      { m: [dx(erf('x')), '=', F('2', R('\\pi')) + 'e^{-x^2}'] },
      { m: [I('e^{-x^2}'), '=', F(R('\\pi'), '2') + erf('x') + C] },
      { m: ['\\Phi' + P('x'), '=', half + P('1+' + erf(F('x', R('2'))))], n: 'The standard normal CDF' }] },
    { h: 'Sine and cosine integrals Si, Ci', type: 'Si(x), Ci(x)', domain: 'Si: every x. Ci: x > 0', items: [
      { m: [op('Si') + P('x'), '=', DI('0', 'x', F(sin('t'), 't'))], n: 'The definition' },
      { m: [op('Ci') + P('x'), '=', '-' + DI('x', inf, F(cos('t'), 't')), '=', '\\gamma+' + ln('x') + '+' + DI('0', 'x', F(cos('t') + '-1', 't'))], n: 'The definition (γ ≈ 0.5772156649)' },
      { m: ['\\lim_{x\\to\\infty}' + op('Si') + P('x'), '=', F('\\pi', '2')] },
      { m: [dx(op('Si') + P('x')), '=', F(sin('x'), 'x')] },
      { m: [dx(op('Ci') + P('x')), '=', F(cos('x'), 'x')] }] },
    { h: 'Exponential and logarithmic integrals Ei, li', type: 'Ei(x), li(x)', domain: 'Ei: x ≠ 0. li: x > 0, x ≠ 1', k: 'prime counting', items: [
      { m: [op('Ei') + P('x'), '=', '-' + DI('-x', inf, F('e^{-t}', 't')), '=', DI('-\\infty', 'x', F('e^t', 't'))], n: 'The definition (principal value across t = 0)' },
      { m: [op('Ei') + P('x'), '=', '\\gamma+' + ln(A('x')) + '+\\sum_{n=1}^{\\infty}' + F('x^n', 'n\\cdot n!')] },
      { m: [op('li') + P('x'), '=', DI('0', 'x', F('1', ln('t')))], n: 'The definition (principal value across t = 1)' },
      { m: [op('li') + P('x'), '=', op('Ei') + P(ln('x'))] },
      { m: [dx(op('Ei') + P('x')), '=', F('e^x', 'x')] },
      { m: [dx(op('li') + P('x')), '=', F('1', ln('x'))] }] },
    { h: 'Polylogarithm Liₛ(x)', type: 'Li_2(x), or Li_s(x) for any real order s', domain: '|x| ≤ 1 for the series; real x < 1 by continuation', k: 'dilogarithm spence', items: [
      { m: [op('Li') + '_s' + P('x'), '=', '\\sum_{k=1}^{\\infty}' + F('x^k', 'k^s')], n: 'The definition' },
      { m: [op('Li') + '_1' + P('x'), '=', '-' + ln('1-x')] },
      { m: [op('Li') + '_2' + P('x'), '=', '-' + DI('0', 'x', F(ln('1-t'), 't'))], n: 'The dilogarithm' },
      { m: [op('Li') + '_s' + P('1'), '=', zeta('s')], n: 'For s > 1' },
      { m: [op('Li') + '_2' + P('1'), '=', F('\\pi^2', '6')] },
      { m: [op('Li') + '_2' + P('-1'), '=', '-' + F('\\pi^2', '12')] },
      { m: [dx(op('Li') + '_s' + P('x')), '=', F(op('Li') + '_{s-1}' + P('x'), 'x')] }] },
    { h: 'Lambert W function W(x)', type: 'W(x)', domain: 'x ≥ −1/e (the principal branch, W ≥ −1)', k: 'product log omega', items: [
      { m: ['W' + P('x') + 'e^{W' + P('x') + '}', '=', 'x'], n: 'The definition: W is the inverse of x eˣ' },
      { m: ['W' + P('xe^x'), '=', 'x'], n: 'For x ≥ −1' },
      { m: ['W' + P('0'), '=', '0'] },
      { m: ['W' + P('e'), '=', '1'] },
      { m: ['W' + P('-' + F('1', 'e')), '=', '-1'] },
      { m: [dx('W' + P('x')), '=', F('W' + P('x'), 'x' + P('1+W' + P('x')))] },
      { m: ['x', '=', F(ln('a'), 'W' + P(ln('a')))], n: 'Solves xˣ = a' }] },
    { h: 'Complete elliptic integrals K(k), E(k)', type: 'K(k), E(k)', domain: 'Modulus k: |k| < 1 for K, |k| ≤ 1 for E', k: 'ellipse perimeter pendulum', items: [
      { m: ['K' + P('k'), '=', DI('0', F('\\pi', '2'), F('1', R('1-k^2' + sq('sin', t))), t)], n: 'The definition (K with a subscript is the Bessel Kₙ)' },
      { m: ['E' + P('k'), '=', DI('0', F('\\pi', '2'), R('1-k^2' + sq('sin', t)), t)], n: 'The definition' },
      { m: ['K' + P('0'), '=', 'E' + P('0'), '=', F('\\pi', '2')] },
      { m: ['E' + P('1'), '=', '1'] },
      { m: ['\\text{perimeter}', '=', '4aE' + P(R('1-' + F('b^2', 'a^2')))], n: 'Ellipse with semi-axes a ≥ b' },
      { m: ['T', '=', '4' + R(F('L', 'g')) + 'K' + P(sin(F('\\theta_0', '2')))], n: 'Period of a pendulum swinging to angle θ₀' }] },
    { h: 'Incomplete elliptic integrals F(φ,k), E(φ,k), Π(n,φ,k)', type: 'F(φ,k), E(φ,k), Pi(n,φ,k); Pi(n,k) is the complete third kind (type Pi for Π)', domain: 'Modulus k with k² sin²φ ≤ 1. Π takes its principal value where 1 − n sin²θ crosses 0', k: 'elliptic incomplete amplitude legendre third kind carlson', items: [
      { m: ['F' + P('\\phi,k'), '=', DI('0', '\\phi', F('1', R('1-k^2' + sq('sin', t))), t)], n: 'First kind' },
      { m: ['E' + P('\\phi,k'), '=', DI('0', '\\phi', R('1-k^2' + sq('sin', t)), t)], n: 'Second kind' },
      { m: ['\\Pi' + P('n,\\phi,k'), '=', DI('0', '\\phi', F('1', P('1-n' + sq('sin', t)) + R('1-k^2' + sq('sin', t))), t)], n: 'Third kind' },
      { m: ['F' + P(F('\\pi', '2') + ',k'), '=', 'K' + P('k')] },
      { m: ['E' + P(F('\\pi', '2') + ',k'), '=', 'E' + P('k')] },
      { m: ['\\Pi' + P('n,k'), '=', '\\Pi' + P('n,' + F('\\pi', '2') + ',k')] },
      { m: ['F' + P('\\phi+m\\pi,k'), '=', 'F' + P('\\phi,k') + '+2mK' + P('k')], n: 'For integer m; the same for E' },
      { m: [I(F('1', R('a-b' + sq('sin', 'x')))), '=', F('1', R('a')) + 'F' + P('x,' + R(F('b', 'a')))], n: 'Solve recognizes these forms (also with cos²x and √ on top)' },
      { m: [dx('E' + P('x,k')), '=', R('1-k^2' + sq('sin', 'x'))] }] },
    { h: 'Jacobi elliptic functions sn, cn, dn', type: 'sn(u,k), cn(u,k), dn(u,k)', domain: 'Every u; modulus k (k > 1 too)', k: 'jacobi elliptic amplitude pendulum', items: [
      { m: [op('sn') + P('u,k'), '=', sin('\\phi')], n: 'Where u = F(φ, k): φ is the amplitude' },
      { m: [op('cn') + P('u,k'), '=', cos('\\phi')] },
      { m: [op('dn') + P('u,k'), '=', R('1-k^2' + sq('sin', '\\phi'))] },
      { m: [op('sn') + '^2' + P('u,k') + '+' + op('cn') + '^2' + P('u,k'), '=', '1'] },
      { m: [op('dn') + '^2' + P('u,k') + '+k^2' + op('sn') + '^2' + P('u,k'), '=', '1'] },
      { m: [F('d', 'du') + op('sn') + P('u,k'), '=', op('cn') + P('u,k') + op('dn') + P('u,k')] },
      { m: [op('sn') + P('u,0'), '=', sin('u')], n: 'And sn(u, 1) = tanh u' },
      { m: ['\\theta' + P('t'), '=', '2\\arcsin' + B('k' + op('sn') + P(R(F('g', 'L')) + 't,k'))], n: 'Exact pendulum, k = sin(θ₀/2), starting at the bottom' }] },
    { h: 'Struve functions Hₙ, Lₙ', type: 'H_n(x), L_n(x) (any real order n; H_{n+1}(x) for an order that is an expression)', domain: 'Every x for whole n; x ≥ 0 otherwise', k: 'struve modified', items: [
      { m: ['H_n' + P('x'), '=', '\\sum_{m=0}^{\\infty}' + F('\\left(-1\\right)^m', Gam('m+' + F('3', '2')) + Gam('m+n+' + F('3', '2'))) + P(F('x', '2')) + '^{2m+n+1}'], n: 'The definition' },
      { m: ['L_n' + P('x'), '=', '\\sum_{m=0}^{\\infty}' + F('1', Gam('m+' + F('3', '2')) + Gam('m+n+' + F('3', '2'))) + P(F('x', '2')) + '^{2m+n+1}'], n: 'Modified Struve function' },
      { m: [dx('H_0' + P('x')), '=', F('2', '\\pi') + '-H_1' + P('x')] },
      { m: [dx('H_n' + P('x')), '=', '-H_{n+1}' + P('x') + '+' + F('n', 'x') + 'H_n' + P('x') + '+' + F(P(F('x', '2')) + '^n', R('\\pi') + Gam('n+' + F('3', '2')))] },
      { m: ['H_{' + F('1', '2') + '}' + P('x'), '=', R(F('2', '\\pi x')) + P('1-' + cos('x'))] },
      { m: ['x^2y\'\'+xy\'+' + P('x^2-n^2') + 'y', '=', F('4' + P(F('x', '2')) + '^{n+1}', R('\\pi') + Gam('n+' + F('1', '2')))], n: 'Struve’s equation: y = Hₙ(x) solves it' }] },
    { h: 'Mellin transforms', type: 'Solve works ∫₀^∞ xᵃ(ln x)ʲ g(bx) dx with these', domain: 'M(s) = ∫₀^∞ x^{s−1} g(x) dx, in the strip shown', k: 'mellin transform integral log struve bessel', items: [
      { m: ['e^{-x}', '\\to', Gam('s')], n: 's > 0' },
      { m: [sin('x'), '\\to', Gam('s') + sin(F('\\pi s', '2'))], n: '−1 < s < 1' },
      { m: ['J_n' + P('x'), '\\to', F('2^{s-1}' + Gam(F('s+n', '2')), Gam(F('n-s', '2') + '+1'))], n: '−n < s < 3/2' },
      { m: ['K_n' + P('x'), '\\to', '2^{s-2}' + Gam(F('s-n', '2')) + Gam(F('s+n', '2'))], n: 's > |n|' },
      { m: ['H_n' + P('x'), '\\to', F('2^{s-1}' + Gam(F('s+n', '2')) + tan(F('\\pi' + P('s+n'), '2')), Gam(F('n-s', '2') + '+1'))], n: '−n − 1 < s < min(1 − n, 3/2), n ≥ 0' },
      { m: [DI('0', inf, 'x^{s-1}' + ln('x') + 'g' + P('x'), 'x'), '=', "M'" + P('s')], n: 'Each ln x is one derivative in s' }] },
    { h: 'Bessel functions Jₙ, Yₙ', type: 'J_n(x), Y_n(x); J_{n+1}(x) for an order that is an expression', domain: 'J: every x (x ≥ 0 for non-integer n). Y: x > 0. Any real order n', k: 'bessel first second kind', items: [
      { m: ['J_n' + P('x'), '=', '\\sum_{m=0}^{\\infty}' + F('\\left(-1\\right)^m', 'm!' + Gam('m+n+1')) + P(F('x', '2')) + '^{2m+n}'], n: 'The definition' },
      { m: ['J_n' + P('x'), '=', F('1', '\\pi') + DI('0', '\\pi', cos('n\\tau-x' + sin('\\tau')), '\\tau')], n: 'For integer n' },
      { m: ['Y_n' + P('x'), '=', F('J_n' + P('x') + cos('n\\pi') + '-J_{-n}' + P('x'), sin('n\\pi'))], n: 'The definition (its limit at integer n)' },
      { m: ['x^2y\'\'+xy\'+' + P('x^2-n^2') + 'y', '=', '0'], n: 'Bessel’s equation: y = Jₙ(x) and Yₙ(x) solve it' },
      { m: ['J_{-n}' + P('x'), '=', '\\left(-1\\right)^nJ_n' + P('x')], n: 'For integer n' },
      { m: ['J_{n-1}' + P('x') + '+J_{n+1}' + P('x'), '=', F('2n', 'x') + 'J_n' + P('x')] },
      { m: [dx('J_0' + P('x')), '=', '-J_1' + P('x')] }] },
    { h: 'Modified Bessel functions Iₙ, Kₙ', type: 'I_n(x), K_n(x)', domain: 'I: every x (x ≥ 0 for non-integer n). K: x > 0. Any real order n', k: 'bessel modified', items: [
      { m: ['I_n' + P('x'), '=', '\\sum_{m=0}^{\\infty}' + F('1', 'm!' + Gam('m+n+1')) + P(F('x', '2')) + '^{2m+n}', '=', 'i^{-n}J_n' + P('ix')], n: 'The definition' },
      { m: ['K_n' + P('x'), '=', F('\\pi', '2') + F('I_{-n}' + P('x') + '-I_n' + P('x'), sin('n\\pi'))], n: 'The definition (its limit at integer n)' },
      { m: ['x^2y\'\'+xy\'-' + P('x^2+n^2') + 'y', '=', '0'], n: 'The modified Bessel equation: y = Iₙ(x) and Kₙ(x) solve it' }] },
    { h: 'Airy functions Ai, Bi', type: 'Ai(x), Bi(x)', domain: 'Every x', items: [
      { m: [op('Ai') + P('x'), '=', F('1', '\\pi') + DI('0', inf, cos(F('t^3', '3') + '+xt'))], n: 'The definition' },
      { m: [op('Bi') + P('x'), '=', F('1', '\\pi') + DI('0', inf, B('e^{-' + F('t^3', '3') + '+xt}+' + sin(F('t^3', '3') + '+xt')))], n: 'The definition' },
      { m: ['y\'\'', '=', 'xy'], n: 'Airy’s equation: y = Ai(x) and Bi(x) solve it' },
      { m: [op('Ai') + P('0'), '=', F('1', '3^{\\frac{2}{3}}' + Gam(F('2', '3')))] },
      { m: [op('Bi') + P('0'), '=', F('1', '3^{\\frac{1}{6}}' + Gam(F('2', '3')))] }] },
    { h: 'Dirac delta δ(x)', type: 'delta(x) types δ(x); δ\'(x) for its derivative', domain: 'An impulse at x = 0: rows draw it as an arrow as tall as its weight, and integrals pick out its weight. δ(x) on its own is 0 away from 0', k: 'dirac delta impulse unit sifting distribution generalized spike', items: [
      { m: [DI('-\\infty', inf, dl('x'), 'x'), '=', '1'], n: 'All its weight sits at x = 0' },
      { m: [DI('a', 'b', 'f' + P('x') + dl('x-c'), 'x'), '=', 'f' + P('c')], n: 'The sifting property, for a < c < b (an impulse exactly at a bound counts half)' },
      { m: [dl('kx'), '=', F(dl('x'), A('k'))], n: 'Scaling, k ≠ 0' },
      { m: [dl('g' + P('x')), '=', '\\sum_i' + F(dl('x-x_i'), A("g'" + P('x_i')))], n: 'Over the simple zeros xᵢ of g' },
      { m: [DI('a', 'b', 'f' + P('x') + "\\delta '" + P('x-c'), 'x'), '=', "-f'" + P('c')], n: 'Each derivative on δ moves to f with a minus sign' },
      { m: [dx('H' + P('x')), '=', dl('x')], n: 'The step’s slope is the impulse' },
      { m: [dl('x'), '=', '\\lim_{\\varepsilon\\to 0^+}' + F('1', '\\varepsilon' + R('\\pi')) + 'e^{-x^2/\\varepsilon^2}'], n: 'As a limit of ever narrower Gaussians' }] },
    { h: 'Heaviside step H(x)', type: 'H(x) or u(x) (u when no row uses u otherwise)', domain: 'Every x: 0 for x < 0, 1 for x > 0 and ½ at 0', k: 'heaviside unit step switch u', items: [
      { m: ['H' + P('x'), '=', DI('-\\infty', 'x', dl('t'))], n: 'The definition' },
      { m: ['H' + P('x-a') + '-H' + P('x-b'), '=', T('1 for a < x < b')], n: 'A box that switches on at a and off at b' },
      { m: [DI('0', 'b', 'H' + P('x-a') + 'f' + P('x'), 'x'), '=', DI('a', 'b', 'f' + P('x'), 'x')], n: 'For 0 < a < b: the step cuts the interval' },
      { m: [I('H' + P('x-a') + 'f' + P('x')), '=', 'H' + P('x-a') + P('F' + P('x') + '-F' + P('a')) + C], n: 'F an antiderivative of f' },
      { m: ['H' + P('x'), '=', F('1+' + sgn('x'), '2')] }] },
    { h: 'Kronecker delta δₘₙ', type: 'δ_{mn} (two one-character subscripts) or delta(m, n)', domain: 'Any m, n', k: 'kronecker delta identity index', items: [
      { m: ['\\delta_{mn}', '=', T('1 if m = n, else 0')], n: 'The definition' },
      { m: ['\\sum_{m}a_m\\delta_{mn}', '=', 'a_n'], n: 'A sum over m picks out one term' },
      { m: [DI('-\\pi', '\\pi', sin('mx') + sin('nx'), 'x'), '=', '\\pi\\delta_{mn}'], n: 'Orthogonality of sines, m, n ≥ 1' }] },
    { h: 'sinc, rect and tri', type: 'sinc(x), rect(x), tri(x)', domain: 'Every x', k: 'sinc rect box triangle signal fourier', items: [
      { m: [op('sinc') + P('x'), '=', F(sin('x'), 'x')], n: 'Unnormalized; 1 at x = 0' },
      { m: [DI('-\\infty', inf, op('sinc') + P('x'), 'x'), '=', '\\pi'] },
      { m: [op('rect') + P('x'), '=', 'H' + P('x+' + half) + '-H' + P('x-' + half)], n: '1 for |x| < ½, ½ at the edges' },
      { m: [op('tri') + P('x'), '=', op('max') + P('1-' + A('x') + ',0')], n: 'The box convolved with itself' },
      { m: [DI('-\\infty', inf, op('rect') + P('x') + 'e^{-i\\omega x}', 'x'), '=', F(sin(F('\\omega', '2')), F('\\omega', '2'))], n: 'The box transforms to a sinc' }] },
    { h: 'Fresnel integrals S(x), C(x)', type: 'S(x), C(x)', domain: 'Every x', k: 'fresnel clothoid euler spiral diffraction cornu', items: [
      { m: ['S' + P('x'), '=', DI('0', 'x', sin(F('\\pi t^2', '2')))], n: 'The definition' },
      { m: ['C' + P('x'), '=', DI('0', 'x', cos(F('\\pi t^2', '2')))], n: 'The definition' },
      { m: ['\\lim_{x\\to\\infty}S' + P('x'), '=', '\\lim_{x\\to\\infty}C' + P('x'), '=', half] },
      { m: [P('C' + P('t') + ',S' + P('t'))], n: 'The Euler spiral: its curvature grows in step with arc length' },
      { m: [dx('S' + P('x')), '=', sin(F('\\pi x^2', '2'))] }] },
    { h: 'Incomplete gamma functions Γ(s, x), γ(s, x)', type: 'Gamma(s, x), gamma(s, x)', domain: 'x ≥ 0; γ needs s > 0, Γ takes any s (x > 0 when s ≤ 0)', k: 'incomplete gamma upper lower regularized', items: [
      { m: [Gam('s,x'), '=', DI('x', inf, 't^{s-1}e^{-t}')], n: 'Upper' },
      { m: ['\\gamma' + P('s,x'), '=', DI('0', 'x', 't^{s-1}e^{-t}')], n: 'Lower' },
      { m: [Gam('s,x') + '+\\gamma' + P('s,x'), '=', Gam('s')] },
      { m: [Gam('n,x'), '=', P('n-1') + '!e^{-x}\\sum_{k=0}^{n-1}' + F('x^k', 'k!')], n: 'n a positive integer; Solve writes these out' },
      { m: [Gam(half + ',x'), '=', R('\\pi') + op('erfc') + P(R('x'))] },
      { m: [dx(Gam('s,x')), '=', '-x^{s-1}e^{-x}'] }] },
    { h: 'Orthogonal polynomials', type: 'P_n(x), T_n(x), U_n(x), hermite(n, x), laguerre(n, x)', domain: 'Whole-number degree n ≥ 0; Solve writes them out as polynomials', k: 'legendre chebyshev hermite laguerre orthogonal polynomial recurrence', items: [
      { m: ['P_n' + P('x'), '=', F('1', '2^nn!') + F('d^n', 'dx^n') + P('x^2-1') + '^n'], n: 'Legendre (Rodrigues’ formula)' },
      { m: [P('n+1') + 'P_{n+1}' + P('x'), '=', P('2n+1') + 'xP_n' + P('x') + '-nP_{n-1}' + P('x')] },
      { m: [DI('-1', '1', 'P_m' + P('x') + 'P_n' + P('x'), 'x'), '=', F('2', '2n+1') + '\\delta_{mn}'] },
      { m: ['T_n' + P(cos('\\theta')), '=', cos('n\\theta')], n: 'Chebyshev, first kind; T_{n+1} = 2xTₙ − T_{n−1}' },
      { m: ['U_n' + P(cos('\\theta')), '=', F(sin(P('n+1') + '\\theta'), sin('\\theta'))], n: 'Chebyshev, second kind' },
      { m: [op('hermite') + P('n,x'), '=', P('-1') + '^ne^{x^2}' + F('d^n', 'dx^n') + 'e^{-x^2}'], n: 'Hermite (physicists’), Hₙ; H with a subscript is the Struve function' },
      { m: [op('laguerre') + P('n,x'), '=', F('e^x', 'n!') + F('d^n', 'dx^n') + P('e^{-x}x^n')], n: 'Laguerre Lₙ' }] }
  ];

  // Statistics: the formulas behind the statistics functions, as a course
  // writes them.
  var xb = '\\bar{x}', ss = '\\sum_{i=1}^{n}', mu = '\\mu', sg = '\\sigma';
  var STATISTICS = [
    { h: 'Summaries', type: 'mean(L), stdev(L), var(L), mad(L), quartile(L, q)', k: 'average deviation spread', items: [
      { m: [xb, '=', F('1', 'n') + ss + 'x_i'], n: 'Mean' },
      { m: ['s^2', '=', F('1', 'n-1') + ss + P('x_i-' + xb) + '^2'], n: 'Sample variance, var; s = stdev' },
      { m: [sg + '^2', '=', F('1', 'n') + ss + P('x_i-' + mu) + '^2'], n: 'Population variance, varp; σ = stdevp' },
      { m: ['\\text{MAD}', '=', F('1', 'n') + ss + A('x_i-' + xb)], n: 'Mean absolute deviation, mad' },
      { m: ['\\text{IQR}', '=', 'Q_3-Q_1'], n: 'Outliers lie beyond Q₁ − 1.5 IQR or Q₃ + 1.5 IQR' },
      { m: ['z', '=', F('x-' + mu, sg)], n: 'z-score' }] },
    { h: 'Correlation and regression', type: 'corr(X, Y), cov(X, Y), y_1 ~ mx_1 + b', k: 'least squares line slope', items: [
      { m: ['r', '=', F(ss + P('x_i-' + xb) + P('y_i-\\bar{y}'), R(ss + P('x_i-' + xb) + '^2' + ss + P('y_i-\\bar{y}') + '^2'))], n: "Pearson's r, corr" },
      { m: ['m', '=', 'r' + F('s_y', 's_x')], n: 'Least-squares slope' },
      { m: ['b', '=', '\\bar{y}-m' + xb], n: 'Intercept: the line passes through the means' },
      { m: ['R^2', '=', '1-' + F(ss + P('y_i-\\hat{y}_i') + '^2', ss + P('y_i-\\bar{y}') + '^2')], n: 'Share of the variation the model explains' }] },
    { h: 'Probability rules', k: 'complement union conditional independent bayes', items: [
      { m: ['P' + P('A^c'), '=', '1-P' + P('A')] },
      { m: ['P' + P('A\\cup B'), '=', 'P' + P('A') + '+P' + P('B') + '-P' + P('A\\cap B')] },
      { m: ['P' + P('A|B'), '=', F('P' + P('A\\cap B'), 'P' + P('B'))], n: 'Conditional probability' },
      { m: ['P' + P('A|B'), '=', F('P' + P('B|A') + 'P' + P('A'), 'P' + P('B'))], n: "Bayes' rule" },
      { m: [op('nCr') + P('n,k'), '=', F('n!', 'k!' + P('n-k') + '!')], n: 'Combinations' }] },
    { h: 'Distributions', type: 'normaldist(μ, σ), binomialdist(n, p), poissondist(λ), …', k: 'pdf pmf density bell', items: [
      { m: ['f' + P('x'), '=', F('1', sg + R('2\\pi')) + 'e^{-' + F(P('x-' + mu) + '^2', '2' + sg + '^2') + '}'], n: 'Normal density' },
      { m: ['P' + P('X=k'), '=', op('nCr') + P('n,k') + 'p^k' + P('1-p') + '^{n-k}'], n: 'Binomial: mean np, variance np(1 − p)' },
      { m: ['P' + P('X=k'), '=', F('\\lambda^ke^{-\\lambda}', 'k!')], n: 'Poisson: mean and variance λ' },
      { m: ['P' + P('X=k'), '=', P('1-p') + '^{k-1}p'], n: 'Geometric (geodist): the first success on trial k; mean 1/p' },
      { m: ['f' + P('x'), '=', '\\lambda e^{-\\lambda x}'], n: 'Exponential (expdist), x ≥ 0; mean 1/λ' },
      { table: { cols: ['#Within', '#Share'], rows: [['#μ ± σ', '#68.27%'], ['#μ ± 2σ', '#95.45%'], ['#μ ± 3σ', '#99.73%']] } }] },
    { h: 'Sampling and inference', type: 'ttest(L, μ₀), tinterval(L, C), proptest(x, n, p₀), …', k: 'hypothesis test confidence interval standard error', items: [
      { m: ['\\text{SE}', '=', F('s', R('n'))], n: 'Standard error of a mean' },
      { m: ['t', '=', F(xb + '-' + mu + '_0', 's/' + R('n'))], n: 'One-sample t, with n − 1 degrees of freedom' },
      { m: ['z', '=', F('\\hat{p}-p_0', R(F('p_0' + P('1-p_0'), 'n')))], n: 'One-proportion z' },
      { m: [xb + '\\pm t^*' + F('s', R('n'))], n: 'Confidence interval for a mean' },
      { m: ['\\hat{p}\\pm z^*' + R(F('\\hat{p}' + P('1-\\hat{p}'), 'n'))], n: 'Confidence interval for a proportion' },
      { m: ['\\chi^2', '=', '\\sum' + F(P('O-E') + '^2', 'E')], n: 'Chi-square statistic' }] }
  ];

  // Statistics tools: every statistics function the calculator has, as it
  // is typed. Click one to put it in a row. L and M are lists.
  function c(name) {
    var args = [].slice.call(arguments, 1).join(',');
    return op(name) + P(args);
  }
  var L1 = B('1,2,3,4');
  var TOOLS = [
    { h: 'List summaries', k: 'statistics average spread center count', items: [
      { m: [c('mean', 'L')], n: 'Mean' },
      { m: [c('median', 'L')], n: 'Median' },
      { m: [c('stdev', 'L')], n: 'Sample standard deviation (stdevp: population)' },
      { m: [c('var', 'L')], n: 'Sample variance (varp: population)' },
      { m: [c('mad', 'L')], n: 'Mean absolute deviation' },
      { m: [c('quartile', 'L', '1')], n: 'Quartile 0 to 4' },
      { m: [c('quantile', 'L', '0.9')], n: 'Quantile between 0 and 1' },
      { m: [c('count', 'L')], n: 'Number of items (same as length)' },
      { m: [c('total', 'L')], n: 'Sum' },
      { m: [c('tscore', 'L', 'x')], n: 'How many stdevs x is from the mean' },
      { m: [c('stats', 'L')], n: 'On its own row: a table of min, Q1, median, Q3, max, mean, stdev, …' }] },
    { h: 'Two lists', k: 'correlation covariance relationship', items: [
      { m: [c('corr', 'L', 'M')], n: "Pearson's r" },
      { m: [c('spearman', 'L', 'M')], n: 'Rank correlation' },
      { m: [c('cov', 'L', 'M')], n: 'Sample covariance (covp: population)' },
      { m: ['y_1\\sim mx_1+b'], n: 'Regression with R²; a table’s Statistics… menu offers eight models' }] },
    { h: 'Distributions', k: 'probability pdf cdf normal binomial poisson', items: [
      { m: [c('normaldist', '\\mu', '\\sigma')], n: 'Normal; on its own row it draws the curve and offers Find Cumulative Probability' },
      { m: [c('tdist', '\\nu')], n: "Student's t" },
      { m: [c('binomialdist', 'n', 'p')], n: 'Binomial (drawn as bars)' },
      { m: [c('poissondist', '\\lambda')], n: 'Poisson (bars)' },
      { m: [c('uniformdist', 'a', 'b')], n: 'Uniform' },
      { m: [c('chisqdist', 'k')], n: 'Chi-square' },
      { m: [c('fdist', 'd_1', 'd_2')], n: 'F' },
      { m: [c('expdist', '\\lambda')], n: 'Exponential' },
      { m: [c('geodist', 'p')], n: 'Geometric (bars)' },
      { m: [c('gammadist', 'k', '\\theta')], n: 'Gamma' },
      { m: [c('betadist', '\\alpha', '\\beta')], n: 'Beta' }] },
    { h: 'Using a distribution', k: 'probability density cumulative inverse', type: 'D = normaldist(0, 1) on its own row', items: [
      { m: ['D.' + c('pdf', 'x')], n: 'Density (or P(X = x) for a discrete one)' },
      { m: ['D.' + c('cdf', 'x')], n: 'P(X ≤ x)' },
      { m: ['D.' + c('cdf', 'a', 'b')], n: 'P(a ≤ X ≤ b)' },
      { m: [c('quantile', 'D', '0.975')], n: 'Inverse cdf' },
      { m: [c('mean', 'D')], n: 'Mean (also median, stdev, var)' },
      { m: ['D.' + c('random', '10')], n: '10 random draws' }] },
    { h: 'Random', k: 'sample shuffle seed rerandomize', n: 'The ⚄ button on a row draws new numbers', items: [
      { m: [c('random')], n: 'A number from 0 to 1' },
      { m: [c('random', '5')], n: 'A list of 5' },
      { m: [c('random', '5', 's')], n: 'With a seed s, the same draws every time' },
      { m: [c('random', 'L')], n: 'One item picked from L (random(L, n) picks n)' },
      { m: [c('shuffle', 'L')], n: 'L in random order' }] },
    { h: 'Plots', k: 'histogram dotplot boxplot bins bars chart', n: 'Each goes on a row of its own; the row has options for bins, heights and offset', items: [
      { m: [c('histogram', 'L')], n: 'Histogram, bin width picked for you' },
      { m: [c('histogram', 'L', '2')], n: 'Bin width 2' },
      { m: [c('histogram', c('freq', 'L', 'M'))], n: 'Values L with frequencies M' },
      { m: [c('dotplot', 'L')], n: 'Dot plot' },
      { m: [c('boxplot', 'L')], n: 'Box plot, outliers as dots' },
      { m: [c('freq', 'L', 'M')], n: 'A frequency table: L repeated M times' }] },
    { h: 'Hypothesis tests', k: 'significance p-value null alternative tail', n: 'On a row of their own; pick the tail (<, ≠, >) under the table', items: [
      { m: [c('ttest', 'L', '\\mu_0')], n: 'One-sample t test (for paired data, test the differences: ttest(L − M, 0))' },
      { m: [c('ittest', 'L', 'M')], n: 'Two independent samples (Welch)' },
      { m: [c('ztest', 'L', '\\mu_0', '\\sigma')], n: 'z test with known σ' },
      { m: [c('proptest', 'x', 'n', 'p_0')], n: 'One proportion: x successes in n' },
      { m: [c('twoproptest', 'x_1', 'n_1', 'x_2', 'n_2')], n: 'Two proportions' },
      { m: [c('chisqgof', 'O', 'E')], n: 'Chi-square goodness of fit' },
      { m: [c('chisqtest', 'R_1', 'R_2')], n: 'Chi-square independence: one list of counts per row of the table' }] },
    { h: 'Confidence intervals', k: 'interval estimate margin level', items: [
      { m: [c('tinterval', 'L', '0.95')], n: 'Mean, σ unknown' },
      { m: [c('ittinterval', 'L', 'M', '0.95')], n: 'Difference of two means' },
      { m: [c('zinterval', 'L', '\\sigma', '0.95')], n: 'Mean, σ known' },
      { m: [c('propinterval', 'x', 'n', '0.95')], n: 'One proportion' },
      { m: [c('twopropinterval', 'x_1', 'n_1', 'x_2', 'n_2', '0.95')], n: 'Two proportions' }] },
    { h: 'Tables of data', k: 'paste excel sheets csv import', items: [
      { table: { cols: ['#To', '#Do'], rows: [
        ['#Paste from Excel or Sheets', '#Ctrl+V in a table cell or an empty row'],
        ['#Open a CSV file', '#☰ then Open CSV as table…'],
        ['#Summarize a column', '#The Σ stats button, or the table’s Statistics… menu'],
        ['#Plot or fit a column', '#The table’s Statistics… menu']] } }] }
  ];

  // Proof symbols: each one with the ; shortcut that types it, read from the
  // Shortcuts list when the panel is built so renamed ones show as renamed.
  var PROOF_EXAMPLES = {
    ';bcup': '\\bigcup_{i=1}^{n}A_i', ';bcap': '\\bigcap_{i=1}^{n}A_i',
    ';pow': '\\mathcal{P}\\left(A\\right)', ';card': '\\left|A\\right|',
    ';set': '\\left\\{x:P\\left(x\\right)\\right\\}',
    ';sup': '\\sup_{x\\in S}', ';lub': '\\sup_{x\\in S}', ';glb': '\\inf_{x\\in S}',
    ';lsup': '\\limsup_{n\\to \\infty }a_n', ';linf': '\\liminf_{n\\to \\infty }a_n',
    ';cl': '\\overline{A}', ';cmp': 'A^{c}', ';itr': 'A^{\\circ}'
  };
  var PROOF_GROUPS = ['Number systems', 'Logic', 'Sets', 'Analysis'];
  var PROOF_NOTES = {
    'Number systems': 'ℕ starts at 1. Add _0, ^+, ^- or ^n after one: ℕ_0, ℤ^+, ℝ^n. ℕ ℤ ℚ ℝ ℙ ℂ work in rows; the rest are for writing',
    'Logic': 'A row with ∀ or ∃ shows true or false, checked with numbers (ℕ and ℤ up to 10,000) and naming a counterexample or a witness. Solve tries a proof first',
    'Sets': 'In rows, a list is a set: A∪B, A∩B and A∖B give sorted lists without repeats, and 3∈A is true or false. |A| stays the absolute value; length(A) is the size'
  };
  var PROOF_EXTRA = {
    'Number systems': [
      { m: ['\\mathbb{N}_0'], n: 'Natural numbers with 0' },
      { m: ['\\mathbb{Z}^+'], n: 'Positive integers' },
      { m: ['\\mathbb{Z}_n'], n: 'Integers mod n' },
      { m: ['\\mathbb{Q}^+'], n: 'Positive rationals' },
      { m: ['\\mathbb{R}^+'], n: 'Positive reals (ℝ^- negative)' },
      { m: ['\\mathbb{R}^n'], n: 'n-dimensional space' },
      { m: ['\\mathbb{R}\\setminus \\mathbb{Q}'], n: 'Irrationals' }],
    'Logic': [
      { m: ['\\Rightarrow '], n: 'Implies', t: ';=>' },
      { m: ['\\Leftrightarrow '], n: 'If and only if', t: ';<=>' },
      { m: ['\\forall \\epsilon >0\\exists \\delta >0:\\delta \\le \\frac{\\epsilon }{2}'], n: 'Quantifiers nest; a bound like ε>0 is the set it runs over' },
      { m: ['\\forall n\\in \\mathbb{N}:\\sum_{k=1}^{n}k=\\frac{n\\left(n+1\\right)}{2}'], n: 'Press Solve to prove it' }],
    'Sets': [
      { m: ['y=x^2\\left\\{x\\in \\left[0,2\\right]\\right\\}'], n: 'Restrict a graph to an interval (any brackets: (0,2], [0,2), …)' },
      { m: ['y=x^2\\left\\{x\\in \\mathbb{Z}\\right\\}'], n: 'Over ℕ, ℤ or ℙ the graph is dots' },
      { m: ['x^2=4,x\\in \\mathbb{N}'], n: 'Solve keeps only answers in the set (or put x∈ℕ on its own row)' },
      { m: ['3x+5y=1,x,y\\in \\mathbb{Z}'], n: 'Solve in whole numbers' }]
  };

  function proofGroups() {
    var all = (window.shortcuts && window.shortcuts.list()) || [];
    var groups = PROOF_GROUPS.map(function (name) {
      var items = all.filter(function (s) { return s.group === name; }).map(function (s) {
        var key = s.base || s.trigger;
        var latex = PROOF_EXAMPLES[key] || s.latex.split(window.shortcuts.SLOT).join('A');
        return { m: [latex], n: s.note + '   ·   type ' + s.trigger };
      });
      (PROOF_EXTRA[name] || []).forEach(function (e) {
        var found = e.t && all.filter(function (s) { return (s.base || s.trigger) === e.t; })[0];
        items.push({ m: e.m, n: e.n + (found ? '   ·   type ' + found.trigger : '') });
      });
      return { h: name, k: 'proof real analysis symbol', n: PROOF_NOTES[name], items: items };
    });
    var blocks = all.filter(function (s) { return s.group === 'Proofs'; });
    groups.push({ h: 'Proof blocks', k: 'proof theorem lemma definition corollary qed', n: 'In a document, type one at the start of a text line. Theorem, Lemma, Definition and Corollary share one count. Enter on an empty line at the end leaves the block; Backspace at its start removes it',
      items: blocks.map(function (s) { return { text: s.trigger + '   ' + s.note }; }) });
    return groups;
  }

  // Vectors and multivariable calculus.
  var VECTORS = [
    { h: 'Hats, bars and arrows over letters', type: 'Type the letter, then hat, bar or vec: nhat, xbar, vvec, thetahat', domain: 'Each is one character, a name of its own (î, ĵ, k̂ are unit vectors). A bar over a complex letter (z, w) is the conjugate', k: 'hat bar vec accent unit vector mean conjugate', items: [
      { m: ['\\hat{n}', '\\text{ from }', '\\text{nhat}'] },
      { m: ['\\bar{x}', '\\text{ from }', '\\text{xbar}'] },
      { m: ['\\vec{v}', '\\text{ from }', '\\text{vvec}'] },
      { m: ['\\hat{\\theta}', '\\text{ from }', '\\text{thetahat}'] },
      { m: ['\\bar{z}', '=', op('conj') + P('z')], n: 'For a complex letter' }] },
    { h: 'Writing vectors', type: '(a, b, c), \u27e8a, b, c\u27e9 (type langle) or aî + bĵ + ck̂', domain: 'Solve answers in the form you typed. Name one on another row: v⃗ = (1, 2, 3) or F(x, y, z) = (P, Q, R)', k: 'vector components angle brackets unit vectors i j k', items: [
      { m: ['\\left\\langle 1,2,3\\right\\rangle', '=', '\\hat{i}+2\\hat{j}+3\\hat{k}'] },
      { m: [A('\\vec{v}'), '=', R('v_1^2+v_2^2+v_3^2')], n: 'Length (Solve → Length)' },
      { m: ['\\hat{v}', '=', F('\\vec{v}', A('\\vec{v}'))], n: 'Unit vector' }] },
    { h: 'Dot and cross products', type: 'a \u00b7 b (type *) and a \u00d7 b (type cross or \\times) in Solve', domain: 'Solve shows each component; on a · b it can also give the angle between them', k: 'dot product cross product scalar vector angle orthogonal', items: [
      { m: ['\\vec{a}\\cdot\\vec{b}', '=', 'a_1b_1+a_2b_2+a_3b_3'] },
      { m: ['\\vec{a}\\cdot\\vec{b}', '=', A('\\vec{a}') + A('\\vec{b}') + '\\cos\\theta'] },
      { m: ['\\vec{a}\\times\\vec{b}', '=', P('a_2b_3-a_3b_2,\\ a_3b_1-a_1b_3,\\ a_1b_2-a_2b_1')] },
      { m: [A('\\vec{a}\\times\\vec{b}'), '=', A('\\vec{a}') + A('\\vec{b}') + '\\sin\\theta'], n: 'The area of the parallelogram' }] },
    { h: 'Projections', type: 'proj_b a or proj(a, b), comp_b a', k: 'projection component scalar vector', items: [
      { m: [op('proj') + '_{\\vec{b}}\\vec{a}', '=', F('\\vec{a}\\cdot\\vec{b}', '\\vec{b}\\cdot\\vec{b}') + '\\vec{b}'] },
      { m: [op('comp') + '_{\\vec{b}}\\vec{a}', '=', F('\\vec{a}\\cdot\\vec{b}', A('\\vec{b}'))] }] },
    { h: 'Gradient, divergence, curl and Laplacian', type: '\u2207f, \u2207\u00b7F, \u2207\u00d7F, \u2207\u00b2f (type nabla), or Solve on a field', domain: 'In Solve these work symbolically with steps; div(F) and curl(F) as rows are drawn as colour maps', k: 'gradient divergence curl laplacian nabla del operator', items: [
      { m: ['\\nabla f', '=', P('f_x,f_y,f_z')] },
      { m: ['\\nabla\\cdot F', '=', 'P_x+Q_y+R_z'] },
      { m: ['\\nabla\\times F', '=', P('R_y-Q_z,\\ P_z-R_x,\\ Q_x-P_y')] },
      { m: ['\\nabla^2f', '=', 'f_{xx}+f_{yy}+f_{zz}'] },
      { m: ['\\nabla\\times' + P('\\nabla f'), '=', '\\vec{0}'], n: 'Every gradient has no curl' },
      { m: ['\\nabla\\cdot' + P('\\nabla\\times F'), '=', '0'] }] },
    { h: 'Directional derivative', type: 'D_u f, or D_u f(1, 2) at a point', domain: 'u is made a unit vector first', k: 'directional derivative gradient steepest', items: [
      { m: ['D_{\\vec{u}}f', '=', '\\nabla f\\cdot\\hat{u}'] },
      { m: ['\\max D_{\\vec{u}}f', '=', A('\\nabla f')], n: 'In the direction of ∇f' }] },
    { h: 'Jacobians and changes of coordinates', type: '\\frac{\u2202(x,y)}{\u2202(r,\u03b8)}, or Solve on F(u, v) → Jacobian', domain: 'x, y (and z) come from other rows, or the usual polar, cylindrical and spherical formulas', k: 'jacobian determinant change of variables polar cylindrical spherical coordinates', items: [
      { m: [F('\\partial' + P('x,y'), '\\partial' + P('r,\\theta')), '=', 'r'], n: 'Polar: dA = r dr dθ' },
      { m: [F('\\partial' + P('x,y,z'), '\\partial' + P('r,\\theta,z')), '=', 'r'], n: 'Cylindrical' },
      { m: [F('\\partial' + P('x,y,z'), '\\partial' + P('\\rho,\\phi,\\theta')), '=', '\\rho^2\\sin\\phi'], n: 'Spherical, φ down from the z-axis' },
      { m: ['\\rho', '=', R('x^2+y^2+z^2')], n: 'Solve on a point → Spherical coordinates' }] },
    { h: 'Hessian and critical points', type: 'Solve on f(x, y) → Hessian matrix, or Critical points', k: 'hessian second derivative test critical point saddle maximum minimum', items: [
      { m: ['H', '=', '\\begin{bmatrix}f_{xx}&f_{xy}\\\\f_{yx}&f_{yy}\\end{bmatrix}'] },
      { m: ['D', '=', 'f_{xx}f_{yy}-f_{xy}^2'], n: 'D > 0, f_xx > 0: minimum; D > 0, f_xx < 0: maximum; D < 0: saddle' }] },
    { h: 'Lagrange multipliers', type: 'f, g = c in one row, like xy, x^2+y^2=1', domain: 'Solve finds every point where ∇f = λ∇g on the constraint and names the largest and smallest values', k: 'lagrange multiplier constraint optimization maximum minimum', items: [
      { m: ['\\nabla f', '=', '\\lambda\\nabla g'] },
      { m: ['g' + P('x,y'), '=', 'c'] }] },
    { h: 'Line integrals', type: 'Type int or oint, C below, then F*drvec; C(t) = \u2026 {a \u2264 t \u2264 b} goes on another row', domain: 'Solve shows the working, then a second method: the fundamental theorem when F is conservative, or Green\u2019s or Stokes\u2019 theorem for a closed curve', k: 'line integral work circulation conservative potential path independence', items: [
      { m: ['\\int_CF\\cdot d\\vec{r}', '=', DI('a', 'b', 'F' + P('\\vec{r}' + P('t')) + "\\cdot\\vec{r}'" + P('t'), 't')] },
      { m: ['\\int_Cf\\ ds', '=', DI('a', 'b', 'f' + P('\\vec{r}' + P('t')) + A("\\vec{r}'" + P('t')), 't')], n: 'In arc length' },
      { m: ['\\int_C\\nabla\\phi\\cdot d\\vec{r}', '=', '\\phi' + P('\\vec{r}' + P('b')) + '-\\phi' + P('\\vec{r}' + P('a'))], n: 'Fundamental theorem of line integrals' }] },
    { h: 'Flux and the big theorems', type: 'Type iint, S below, then F*dSvec; S(u, v) = \u2026 {a \u2264 u \u2264 b}{c \u2264 v \u2264 d} goes on another row', domain: 'The normal is S_u × S_v. For a closed surface Solve checks with the divergence theorem', k: 'flux surface integral divergence theorem gauss stokes green normal', items: [
      { m: ['\\iint_SF\\cdot d\\vec{S}', '=', '\\iint_DF' + P('S') + '\\cdot' + P('S_u\\times S_v') + '\\ dA'] },
      { m: ['\\oint_CP\\ dx+Q\\ dy', '=', '\\iint_D' + P('Q_x-P_y') + '\\ dA'], n: "Green's theorem" },
      { m: ['\\oint_CF\\cdot d\\vec{r}', '=', '\\iint_S' + P('\\nabla\\times F') + '\\cdot d\\vec{S}'], n: "Stokes' theorem" },
      { m: ['\\oiint_SF\\cdot d\\vec{S}', '=', '\\iiint_V\\nabla\\cdot F\\ dV'], n: 'Divergence theorem' }] }
  ];

  // Vector fields as rows: arrows, flow lines, div and curl.
  var pd = function (top, v) { return '\\frac{\\partial ' + top + '}{\\partial ' + v + '}'; };
  var FIELDS = [
    { h: 'Drawing a vector field', type: 'A point in x and y: (y, -x), or F(x,y) = (P, Q)', domain: 'Arrows over the plane. Hold the colour circle for arrows, flow lines or both, density, equal or true length, colour by size, streamlines and particles', k: 'vector field arrows flow lines streamlines particles quiver direction field', items: [
      { m: [P('y,-x')], n: 'A rotation: arrows round the origin' },
      { m: ['F' + P('x,y'), '=', P('x^2-y,\\ xy')], n: 'Named, so div(F) and curl(F) can use it' },
      { m: ['F' + P('x,y,z'), '=', P('-y,x,z')], n: 'In a 3D graph: arrows through the box' }] },
    { h: 'Flow lines through points', type: 'Type points in the row\u2019s through box, or drag them', domain: 'Each flow line follows the field both ways from its point; it is the solution of x\u2032 = P, y\u2032 = Q through it', k: 'flow line integral curve trajectory phase portrait', items: [
      { m: ['\\frac{dx}{dt}', '=', 'P' + P('x,y')] },
      { m: ['\\frac{dy}{dt}', '=', 'Q' + P('x,y')] }] },
    { h: 'Divergence', type: 'div(F)', domain: 'Shown as a colour map: red where the field spreads out (sources), blue where it gathers (sinks). In 3D it shows on a slice plane the row moves', k: 'div divergence source sink colour map heat', items: [
      { m: [op('div') + P('F'), '=', pd('P', 'x') + '+' + pd('Q', 'y')], n: 'In the plane' },
      { m: [op('div') + P('F'), '=', pd('P', 'x') + '+' + pd('Q', 'y') + '+' + pd('R', 'z')], n: 'In space' }] },
    { h: 'Curl', type: 'curl(F)', domain: 'In the plane a number (colour map): red where the field turns anticlockwise. In space a field of its own, drawn with arrows', k: 'curl rotation vorticity circulation', items: [
      { m: [op('curl') + P('F'), '=', pd('Q', 'x') + '-' + pd('P', 'y')], n: 'In the plane' },
      { m: [op('curl') + P('F'), '=', P(pd('R', 'y') + '-' + pd('Q', 'z') + ',\\ ' + pd('P', 'z') + '-' + pd('R', 'x') + ',\\ ' + pd('Q', 'x') + '-' + pd('P', 'y'))], n: 'In space' }] }
  ];

  // The calculus tool rows, each also in the + menu's calculus tool list.
  var TOOLS_CALC = [
    { h: 'Taylor polynomial', type: 'taylor(f, a, n), or + → calculus tool', domain: 'The degree-n polynomial about x = a, shown exactly; the error between it and f is shaded', k: 'taylor maclaurin polynomial approximation remainder', items: [
      { m: [op('taylor') + P('f,a,n'), '=', '\\sum_{k=0}^{n}' + F('f^{\\left(k\\right)}' + P('a'), 'k!') + P('x-a') + '^k'] }] },
    { h: 'Riemann sum', type: 'riemann(f, a, b, n)', domain: 'n strips from a to b. Hold the colour circle for left, right, mid, trapezoid, Simpson, upper or lower; the row shows the sum, the integral and the error. In 3D, riemann(f, a, b, c, d, n) stacks n×n boxes under z = f(x, y)', k: 'riemann sum rectangles trapezoid simpson upper lower integral boxes double', items: [
      { m: ['L_n', '=', '\\sum_{i=0}^{n-1}f' + P('x_i') + '\\Delta x'], n: 'Left; Δx = (b − a)/n, x_i = a + iΔx' },
      { m: ['T_n', '=', F('\\Delta x', '2') + B('f' + P('x_0') + '+2f' + P('x_1') + '+\\cdots+f' + P('x_n'))], n: 'Trapezoids' },
      { m: ['S_n', '=', F('\\Delta x', '3') + B('f' + P('x_0') + '+4f' + P('x_1') + '+2f' + P('x_2') + '+\\cdots+f' + P('x_n'))], n: "Simpson's rule, n even" }] },
    { h: 'Secant to tangent', type: 'secant(f, a, h)', domain: 'The line through x = a and x = a + h; slide h to 0 for the tangent', k: 'secant tangent difference quotient derivative', items: [
      { m: [F('f' + P('a+h') + '-f' + P('a'), 'h'), '\\to', "f'" + P('a')], n: 'As h → 0' }] },
    { h: "Newton's method", type: 'newton(f, x_0, n)', domain: 'n steps, each down the tangent to the x axis', k: 'newton raphson root iteration', items: [
      { m: ['x_{n+1}', '=', 'x_n-' + F('f' + P('x_n'), "f'" + P('x_n'))] }] },
    { h: 'ε-δ limit', type: 'Type epsilondelta(f, a, ε)', domain: 'The band f(a) ± ε, and the widest band a ± δ inside which f stays in it', k: 'epsilon delta limit continuity band', items: [
      { m: ['0<' + A('x-a') + '<\\delta', '\\Rightarrow', A('f' + P('x') + '-L') + '<\\varepsilon'] }] },
    { h: 'Solid of revolution', type: 'revolve(f, a, b) or revolve(f, g, a, b), in 3D', domain: 'Hold the colour circle for the axis (y = k or x = k), the angle and the slices. The row shows the exact volume', k: 'revolve solid revolution volume disc washer shell', items: [
      { m: ['V', '=', '\\pi' + DI('a', 'b', B('R' + P('x')) + '^2-' + B('r' + P('x')) + '^2', 'x')], n: 'Discs and washers, about a horizontal axis' },
      { m: ['V', '=', '2\\pi' + DI('a', 'b', A('x-k') + B('f' + P('x') + '-g' + P('x')), 'x')], n: 'Shells, about x = k' }] },
    { h: 'Curve through points', type: 'spline(P) or curvefit(P, n), or + → calculus tool → Curve through points', domain: 'P is a list of points, in 3D or flat. spline goes through every point in order (a cubic spline) and closes up when the last point is the first. curvefit gives the degree-n curve closest to them by least squares, for points with noise; leave n out and it picks the degree. Both run over 0 ≤ t ≤ 1, spaced by distance along the points', k: 'spline curve fit through points interpolate smooth 3d regression least squares polynomial', items: [
      { m: [op('spline') + P('P')], n: 'Through every point; a list (x₁, y₁, z₁) of table columns works too' },
      { m: [op('curvefit') + P('P,n'), '=', P('x' + P('t') + ',\\ y' + P('t') + ',\\ z' + P('t'))], n: 'Each a degree-n polynomial in t, shown under the row with the RMS error' }] }
  ];

  // Geometry: the functions geometry mode's toolbar writes, which work in
  // any graph, as in desmos.com/geometry.
  var GEOMETRY = [
    { h: 'Geometry mode', type: 'Press Geo beside 2D and 3D', domain: 'A toolbar like desmos.com/geometry: pick a tool, then click points (or objects) on the graph. Clicking an object for a point makes a glider. Drag points and gliders to move everything built on them. Esc goes back to Select', k: 'geometry mode toolbar construction tools compass straightedge', items: [
      { m: ['A', '=', P('1,2')], n: 'Points are named A, B, C… and drag in geometry' },
      { m: ['G', '=', op('glider') + P('c_1,0.25')], n: 'A point on an object: 0 at its start, 1 at its end (once round a circle)' }] },
    { h: 'Segments, lines, rays and vectors', type: 'segment(A, B), line(A, B), ray(A, B), vector(A, B)', domain: 'A segment or vector shows its length under the row; length(s) and midpoint(s) work too', k: 'segment line ray vector length midpoint', items: [
      { m: [op('segment') + P('A,B')] },
      { m: [op('line') + P('A,B')] },
      { m: [op('ray') + P('A,B')], n: 'From A through B' },
      { m: [op('vector') + P('A,B')], n: 'From A to B, with an arrowhead' },
      { m: [op('length') + P('s'), '=', A('B-A')] }] },
    { h: 'Circles and arcs', type: 'circle(C, r), circle(C, P), circle(C, s), arc(A, B, C)', domain: 'A radius, a point on the circle, or a segment as long as the radius (the compass). An arc runs from A through B to C', k: 'circle compass arc radius center', items: [
      { m: [op('circle') + P('C,r')] },
      { m: [op('arc') + P('A,B,C')] },
      { m: [op('radius') + P('c')], n: 'And center(c)' }] },
    { h: 'Angles', type: 'angle(A, B, C), directedangle(A, B, C)', domain: 'The angle at B, shown in degrees in geometry (the wrench menu switches). A directed angle turns counterclockwise from BA to BC, 0° to 360°. Angles work as numbers: 2θ, sin θ', k: 'angle directed degrees measure bisector supplement coterminal', items: [
      { m: ['\\alpha', '=', op('angle') + P('A,B,C')] },
      { m: [op('anglebisector') + P('\\alpha')], n: 'Or anglebisector(A, B, C)' },
      { m: [op('supplement') + P('\\alpha')], n: 'And coterminal(α), the rest of the turn' }] },
    { h: 'Constructions', type: 'parallel(l, P), perpendicular(l, P), intersection(a, b)', domain: 'Lines through P. Where two lines meet is a point; a line and a circle, or two circles, give a list of the points', k: 'parallel perpendicular intersection meet construction', items: [
      { m: [op('parallel') + P('l,P')] },
      { m: [op('perpendicular') + P('l,P')] },
      { m: [op('intersection') + P('l,c')] }] },
    { h: 'Polygons', type: 'polygon(A, B, C, …)', domain: 'area, perimeter and the polygon’s parts', k: 'polygon area perimeter vertices segments angles', items: [
      { m: [op('area') + P('p'), '=', F('1', '2') + A('\\sum_{i}x_iy_{i+1}-x_{i+1}y_i')], n: 'The shoelace formula; area(c) for a circle' },
      { m: [op('perimeter') + P('p')] },
      { m: [op('vertices') + P('p')], n: 'Also segments(p), angles(p), directedangles(p)' }] },
    { h: 'Transformations', type: 'translate, reflect, rotate, dilate', domain: 'Each moves a point, polygon or object', k: 'transformation translate reflect rotate dilate image', items: [
      { m: [op('translate') + P('o,A,B')], n: 'By the vector from A to B; or translate(o, v)' },
      { m: [op('reflect') + P('o,l')], n: 'In a line; reflect(o, P) is a half turn about P' },
      { m: [op('rotate') + P('o,C,90')], n: 'Counterclockwise about C (degrees in degree mode), or by an angle' },
      { m: [op('dilate') + P('o,C,2')], n: 'From C by a scale factor' }] }
  ];

  // Python script rows: a guide, and examples to add to a graph.
  var PYTHON = [
    { h: 'Getting started', type: '+ → python script', domain: 'Python 3.12 with numpy (as np) and scipy, inside the app; the first run unpacks it (a few seconds, once). Ctrl+Enter or ▶ Run runs the script; while it runs, ■ Stop or Esc stops it (what it showed stays), and Ctrl+Enter restarts it with your edits. Auto runs it again whenever another row or a slider changes; Ticker runs it on each tick of the ticker. What it prints shows under it; an error names its line', k: 'python script code numpy scipy run stop esc interrupt ctrl enter auto ticker print', items: [
      { code: "print('hello from Python')\nprint(np.pi, math.sqrt(2))" }] },
    { h: 'Reading the graph', type: 'Sliders and rows are Python names', domain: 'a = 3 is the number a; a list is a numpy array; a point is a tuple (x, y); a function row f(x) = … is a Python function that takes numbers or numpy arrays. calc.eval works out anything the calculator can, with the graph’s definitions. x, y, r and θ are graph letters, so r = 3 is a polar circle, not a number', k: 'read slider variable list point function eval values', items: [
      { code: "print(a, L.mean())          # a slider and a list\nx, y = P                     # a point\nprint(f(np.linspace(0, 1, 5)))  # a function row, on an array\nprint(calc.eval(r'\\int_0^1 f(x) dx'))\nprint(calc.values)           # every value, by name" }] },
    { h: 'Writing to the graph', type: 'calc.row, calc.define, calc.point, calc.points, calc.curve, calc.polygon, calc.set', domain: 'Rows a script makes appear right under it, marked, and the next run replaces them. Each takes style words: color=\'#c74440\', hidden, style (\'dashed\', \'dotted\'), width, pointSize, fillOpacity. calc.set moves a slider', k: 'write row curve points polygon define set slider color style output', items: [
      { code: "calc.row('y=x^2')                     # any row, as LaTeX\ncalc.define('b', 2.5)                 # b = 2.5\ncalc.point(1, 2)\nxs = np.linspace(0, 2*np.pi, 100)\ncalc.curve(xs, np.sin(xs), color='#2d70b3')\ncalc.points(xs[::10], np.cos(xs[::10]))\ncalc.polygon([(0, 0), (1, 0), (0, 1)])\ncalc.set('a', 4)                       # move slider a" }] },
    { h: 'Solve from a script', type: 'calc.solve(latex, op)', domain: 'Solve, as the Solve button does: the answer as LaTeX, with .steps (the working) and .error. print shows answers and steps as typeset math, and calc.math(latex) prints any LaTeX that way. op is optional, as the Solve menu names it: solve:x, factor, simplify, diff:x, int:x …', k: 'solve algebra symbolic steps answer op', items: [
      { code: "r = calc.solve('x^2-5x+6=0')\nprint(r)              # x=[2,3]\nfor s in r.steps:\n    print(s)          # the rule, then its math\nprint(calc.solve(r'\\sin(x)^2', 'diff:x'))\nprint('Area:', calc.math(r'\\frac{\\pi r^2}{2}'))" }] },
    { h: 'numpy and scipy', type: 'np, scipy.integrate, scipy.optimize, scipy.stats …', domain: 'Import any part of scipy. Numbers come back as numpy values, which calc.define and calc.row write as decimals', k: 'scipy integrate quad optimize fsolve minimize curve_fit odeint solve_ivp fft linalg stats interpolate', items: [
      { code: "from scipy.integrate import quad\nfrom scipy.optimize import brentq\nv, err = quad(lambda t: np.exp(-t**2), 0, a)\nroot = brentq(lambda x: np.cos(x) - x, 0, 1)\ncalc.define('I', v)\ncalc.point(root, np.cos(root))" }] },
    { h: 'Animation', type: 'Ticker on: calc.tick counts the ticks', domain: 'Add a ticker (+ → ticker), press play, and tick Ticker on the script. Each tick runs the script with calc.tick one higher', k: 'animation ticker tick frame time', items: [
      { code: "t = calc.tick * 0.05\nangles = np.linspace(0, 2*np.pi, 7) + t\ncalc.points(np.cos(angles), np.sin(angles))" }] },
    { h: 'Live updates', type: 'time.sleep or calc.update() shows the script so far', domain: 'A loop that sleeps animates on its own: each time.sleep (or calc.update()) shows the output, rows and slider moves so far, while the script keeps running. Stop ends it. A script that runs 60 seconds without one is stopped', k: 'live sleep update loop animate simulation orbit progress', items: [
      { code: "import time\nfor i in range(100):\n    calc.set('a', i / 10)     # a slider a = … must exist\n    time.sleep(0.05)" }] },
    { h: 'Examples', type: 'Add to graph puts the rows and the script at the end of this graph', k: 'example examples demo', items: [
      { example: { title: '1. Plotting with numpy', rows: [],
        code: "xs = np.linspace(-6, 6, 400)\ncalc.curve(xs, np.sin(xs) * np.exp(-xs**2 / 10), color='#c74440')\ncalc.curve(xs, np.exp(-xs**2 / 10), color='#2d70b3', style='dashed')\ncalc.curve(xs, -np.exp(-xs**2 / 10), color='#2d70b3', style='dashed')",
        n: 'A damped wave and its envelope' } },
      { example: { title: '2. An integral with a slider', rows: ['a=2', 'f\\left(x\\right)=e^{-x^2}'], auto: true,
        code: "from scipy.integrate import quad\nv, err = quad(f, 0, a)\nprint(f'integral from 0 to {a} = {v:.6f} (error {err:.1e})')\ncalc.define('I', v)\nxs = np.linspace(0, a, 60)\ncalc.polygon(list(zip(xs, f(xs))) + [(a, 0), (0, 0)], fillOpacity=0.3)",
        n: 'Auto is on: drag a and the area and I follow' } },
      { example: { title: '3. A pendulum with solve_ivp', rows: ['g=9.8', 'L=2'], auto: true,
        code: "from scipy.integrate import solve_ivp\ndef pend(t, s):\n    th, w = s\n    return [w, -(g / L) * np.sin(th)]\nsol = solve_ivp(pend, [0, 10], [2.5, 0], max_step=0.02)\ncalc.curve(sol.t, sol.y[0], color='#388c46')\nprint('period about', round(2 * np.pi * np.sqrt(L / g), 3), 's for small swings')",
        n: 'The angle against time, without the small-angle approximation' } },
      { example: { title: '4. Fitting a curve to data', rows: ['X=\\left[0,1,2,3,4,5,6\\right]', 'Y=\\left[1.1,1.9,3.2,5.1,8.3,13.2,21.4\\right]', '\\left(X,Y\\right)'],
        code: "from scipy.optimize import curve_fit\nmodel = lambda x, A, k: A * np.exp(k * x)\n(A, k), cov = curve_fit(model, X, Y, p0=[1, 0.5])\nprint(f'y = {A:.4f} e^({k:.4f} x)')\ncalc.row(f'y={A:.6f}e^{{{k:.6f}x}}')",
        n: 'scipy.optimize.curve_fit, then the fitted curve as a row' } },
      { example: { title: '5. A spinning star on the ticker', rows: ['R=3'], tick: true,
        code: "t = calc.tick * 0.04\nk = np.arange(11)\nrad = np.where(k % 2 == 0, R, R / 2.5)\nang = k * np.pi / 5 + t\ncalc.polygon(list(zip(rad * np.cos(ang), rad * np.sin(ang)))[:-1], color='#fa7e19')",
        n: 'Add a ticker (+ → ticker) and press its play button' } }] }
  ];

  // Complex analysis: what Solve does with complex letters (z, w, or the
  // letters the wrench menu names).
  var OI = function (c, body) { return '\\oint_{' + c + '}' + body + '\\ dz'; };
  var COMPLEX = [
    { h: 'Complex letters', type: 'z and w are complex in Solve. Change the letters in the wrench menu (graphs) or the ℂ button (documents)', domain: 'Write {x∈ℝ} on a row to keep a letter real, or w∈ℂ to make one complex. Answers come as a + bi, then re^{iθ}', k: 'complex letters z w real imaginary settings', items: [
      { m: ['z', '=', 'x+iy'], n: 'x = Re z, y = Im z' },
      { m: ['\\overline{z}', '=', 'x-iy'], n: 'Type zbar' },
      { m: [A('z'), '=', R('x^2+y^2')] }] },
    { h: 'Polar form', domain: 'r = |z|, θ = arg z in (−π, π]', k: 'polar euler modulus argument de moivre', items: [
      { m: ['z', '=', 're^{i\\theta}'] },
      { m: ['e^{i\\theta}', '=', cos(t) + '+i' + sin(t)], n: "Euler's formula" },
      { m: [P('re^{i\\theta}') + '^n', '=', 'r^ne^{in\\theta}'], n: "De Moivre's theorem" },
      { m: ['z^n=w', '\\Rightarrow', 'z=' + A('w') + '^{\\frac{1}{n}}e^{i' + F('\\arg w+2\\pi k', 'n') + '}'], n: 'k = 0, 1, …, n − 1' }] },
    { h: 'Logarithms and powers', domain: 'Log and the principal value take k = 0', k: 'complex logarithm principal branch power', items: [
      { m: [op('Log') + 'z', '=', ln(A('z')) + '+i\\arg z'] },
      { m: [op('log') + 'z', '=', ln(A('z')) + '+i' + P('\\arg z+2\\pi k')], n: 'Every branch, k ∈ ℤ' },
      { m: ['z^w', '=', 'e^{w\\operatorname{Log}z}'] },
      { m: ['i^i', '=', 'e^{-\\frac{\\pi}{2}}'] }] },
    { h: 'Cauchy–Riemann equations', type: 'Solve on f(z) → Cauchy–Riemann', domain: 'f = u + iv is analytic where these hold and the partials are continuous', k: 'cauchy riemann analytic holomorphic differentiable', items: [
      { m: ['u_x', '=', 'v_y'] },
      { m: ['u_y', '=', '-v_x'] },
      { m: ["f'" + P('z'), '=', 'u_x+iv_x'] }] },
    { h: 'Laurent series', type: 'Solve on f(z) → Laurent series at a point', domain: 'Valid in an annulus 0 < |z − a| < R out to the nearest other singular point', k: 'laurent series principal part pole essential removable singularity', items: [
      { m: ['f' + P('z'), '=', '\\sum_{n=-\\infty}^{\\infty}c_n' + P('z-a') + '^n'] },
      { m: ['c_n', '=', F('1', '2\\pi i') + OI('C', F('f' + P('z'), P('z-a') + '^{n+1}'))] },
      { m: ['e^{\\frac{1}{z}}', '=', '\\sum_{n=0}^{\\infty}' + F('1', 'n!z^n')], n: 'An essential singularity at 0' }] },
    { h: 'Residues', type: 'Solve on f(z) → Residues', domain: 'The coefficient of 1/(z − a) in the Laurent series', k: 'residue pole simple order', items: [
      { m: [op('Res') + '_{z=a}f', '=', '\\lim_{z\\to a}' + P('z-a') + 'f' + P('z')], n: 'Simple pole' },
      { m: [op('Res') + '_{z=a}' + F('P', 'Q'), '=', F('P' + P('a'), "Q'" + P('a'))], n: 'Simple zero of Q' },
      { m: [op('Res') + '_{z=a}f', '=', F('1', P('m-1') + '!') + '\\lim_{z\\to a}' + F('d^{m-1}', 'dz^{m-1}') + B(P('z-a') + '^mf' + P('z'))], n: 'Pole of order m' }] },
    { h: 'Contour integrals', type: 'Type oint, put the contour below: |z−1|=2, or C with C(t) = … {a ≤ t ≤ b} on another row', domain: 'Circles go once anticlockwise. Solve uses residues for closed paths and F(end) − F(start) or z = z(t) for open ones, then checks numerically', k: 'contour integral oint residue theorem cauchy integral formula', items: [
      { m: [OI('C', 'f' + P('z')), '=', '2\\pi i\\sum ' + op('Res') + 'f'], n: 'Residue theorem: singular points inside C' },
      { m: [OI('C', F('f' + P('z'), 'z-a')), '=', '2\\pi if' + P('a')], n: 'Cauchy integral formula, a inside C' },
      { m: [OI('C', F('f' + P('z'), P('z-a') + '^{n+1}')), '=', F('2\\pi i', 'n!') + 'f^{' + P('n') + '}' + P('a')] },
      { m: ['\\int_C f' + P('z') + '\\ dz', '=', DI('a', 'b', 'f' + P('z' + P('t')) + "z'" + P('t'), 't')] },
      { m: [OI(A('z') + '=1', F('1', 'z')), '=', '2\\pi i'] }] }
  ];

  // Fractals: how a recurrence draws one, interesting ones to type, the
  // functions that build them, and 3D fractals. Formulas typed as rows
  // insert as they are; + → fractal adds most of them with sliders.
  var zn = 'z_n', zn1 = 'z_{n+1}', pn = 'p_n', pn1 = 'p_{n+1}';
  function re(x) { return op('real') + P(x); }
  function im(x) { return op('imag') + P(x); }
  var th = '\\theta ', ph = '\\phi ';
  var RECURRENCES = [
    { h: 'A recurrence', type: 'Type z_{n+1} = … on its own row (z_n is z sub n)', domain: 'Start at z₀ and apply the formula over and over: z₁ = f(z₀), z₂ = f(z₁), … The list z₀, z₁, z₂, … is the orbit. Each point of the plane gets its own orbit, and its colour says what the orbit does', k: 'recurrence recursion iteration orbit sequence fractal how', items: [
      { m: [zn1, '=', 'f' + P(zn)], n: 'The next term from the one before' },
      { m: ['z_2', '=', 'f' + P('f' + P('z_0'))], n: 'Two steps: f composed with itself' },
      { m: [zn1, '=', zn + '^2+c'], n: 'The Mandelbrot formula' }] },
    { h: 'Which number is the point', type: 'Leave c undefined, or define c on another row', domain: 'With no row defining c, c is each point x + iy and z starts at 0 (or at a z₀ = … row): a Mandelbrot-type set. Define c (c = −0.8 + 0.156i) and z starts at each point instead: a Julia set. x, y (and z in 3D) read the point too', k: 'mandelbrot julia parameter plane dynamical plane c point start z0', items: [
      { m: ['z_0', '=', '0'], n: 'Mandelbrot-type: c = x + iy changes across the plane' },
      { m: ['z_0', '=', 'x+iy'], n: 'Julia-type: z starts at the point, c is fixed' },
      { m: ['z_0', '=', 'c'], n: 'A start row may read c, x and y' }] },
    { h: 'Escape time', type: 'Hold the row’s colour circle: Escape, iterations, bailout', domain: 'A point escapes at the first n with |zₙ| past the bailout R. The gradient colours by that n; points that never escape within the iterations get the "never escapes" colour. Smooth blends between whole steps (d is the power of z, read from how fast |z| grows)', k: 'escape time bailout iterations divergence colour smooth banding', items: [
      { m: ['N', '=', '\\min\\left\\{n:' + A(zn) + '>R\\right\\}'] },
      { m: ['\\mu', '=', 'N+1-' + F(ln(F(ln(A('z_N')), ln('R'))), ln('d'))], n: 'Smooth (continuous) escape time' },
      { m: [A(zn) + '>\\max' + P('2,' + A('c')), '\\Rightarrow', A('z_{n+k}') + '\\to\\infty'], n: 'For z² + c: past 2 it never comes back, so R = 2 is enough' }] },
    { h: 'Settling instead of escaping', type: 'Hold the colour circle → Settle (chosen for you for Newton-like formulas)', domain: 'Some formulas pull points in to a fixed value instead. A point settles once a step moves it less than ε; it is coloured by how many steps that took, and with "Color by where it settles" by which root it reached', k: 'converge settle newton root basin attraction fixed point', items: [
      { m: [A(zn1 + '-' + zn), '<\\varepsilon'], n: 'Settled' },
      { m: ['z^*', '=', 'f' + P('z^*')], n: 'A fixed point' },
      { m: [A("f'" + P('z^*')), '<1'], n: 'Attracting: nearby orbits fall in. Above 1 it repels' }] },
    { h: 'Using n and the term before', type: 'z_{n-1} is the previous term; n counts the steps from 0', domain: 'A formula may read the step number n and the term before, z_{n−1} (0 at the first step). The Phoenix fractal uses the term before', k: 'previous term phoenix n step count memory', items: [
      { m: [zn1, '=', zn + '^2+0.5667+p\\cdot z_{n-1}'], n: 'Phoenix, p a slider near −0.5' },
      { m: [zn1, '=', zn + '^2+' + F('c', 'n+1')], n: 'c fading as the steps go on' }] },
    { h: 'The Mandelbrot set’s shape', domain: 'Where the orbit of 0 under z² + c settles into a cycle', k: 'cardioid bulb period main cardioid boundary', items: [
      { m: ['c', '=', F('e^{i' + th + '}', '2') + '-' + F('e^{2i' + th + '}', '4')], n: 'The main cardioid’s edge: a fixed point attracts inside it' },
      { m: [A('c+1'), '<', F('1', '4')], n: 'The period-2 bulb' },
      { m: ['d', '\\approx', F(A('z_N') + ln(A('z_N')), '2' + A("z'_N"))], n: 'Distance to the set, which draws its thin filaments' },
      { m: ["z'_{n+1}", '=', "2z_nz'_n+1"], n: 'The derivative it needs, from z′₀ = 0' }] },
    { h: 'Orbit trap', type: '3D fractals colour this way unless set to Escape', domain: 'Colour by how near the orbit ever comes to a shape, here the origin. Points on the same layer of the fractal come near in the same way, so their colours match', k: 'orbit trap minimum distance colour layers', items: [
      { m: ['T', '=', '\\min_{n\\ge1}' + A(zn)] }] }
  ];

  var FRACTALS_2D = [
    { h: 'Mandelbrot and Multibrot', type: '+ → fractal → Mandelbrot set or Multibrot', domain: 'c is each point. Zoom anywhere on the edge: it never runs out of detail', k: 'mandelbrot multibrot power cardioid', items: [
      { m: [zn1, '=', zn + '^2+c'], n: 'Spans −2 to 0.47 along x' },
      { m: [zn1, '=', zn + '^d+c'], n: 'd − 1 bulbs round the edge; d a slider' },
      { m: [zn1, '=', zn + '^{-2}+c'], n: 'A negative power: holes instead of bulbs' }] },
    { h: 'Places to zoom into the Mandelbrot set', domain: 'Centre the view here and zoom; extreme zoom (wrench → Fractals) goes as deep as you like', k: 'zoom seahorse elephant valley minibrot misiurewicz spiral', items: [
      { m: ['-0.75+0.1i'], n: 'Seahorse valley' },
      { m: ['0.275+0.007i'], n: 'Elephant valley' },
      { m: ['-1.7549'], n: 'A small copy of the whole set (minibrot) on the real axis' },
      { m: ['-0.1011+0.9563i'], n: 'A Misiurewicz point: spirals that look the same at every zoom' },
      { m: ['-0.7453+0.1127i'], n: 'Double spirals' }] },
    { h: 'Julia sets', type: '+ → fractal → Julia set, or define c and type the formula', domain: 'c fixed, z starts at each point. Connected when c is in the Mandelbrot set, dust when it is not; the most detail is near its edge', k: 'julia set rabbit basilica dendrite san marco siegel disc', items: [
      { m: ['c', '=', '-0.8+0.156i'], n: 'Classic swirls' },
      { m: ['c', '=', '-0.123+0.745i'], n: 'Douady’s rabbit' },
      { m: ['c', '=', '-1'], n: 'The basilica' },
      { m: ['c', '=', 'i'], n: 'A dendrite: all branches, no inside' },
      { m: ['c', '=', '-0.391-0.587i'], n: 'A Siegel disc' },
      { m: ['c', '=', '0.285+0.01i'], n: 'Near the elephant valley' },
      { m: [zn1, '=', zn + '^2+c'], n: 'With c defined above' }] },
    { h: 'Burning ship, tricorn and celtic', type: '+ → fractal → Burning ship or Tricorn', domain: 'Folding z (absolute values, conjugates) before squaring breaks the smooth symmetry and gives sharp, flame-like edges. Flip the y axis to see the ship upright', k: 'burning ship tricorn mandelbar celtic absolute fold', items: [
      { m: [zn1, '=', P(A(re(zn)) + '+i' + A(im(zn))) + '^2+c'], n: 'Burning ship; its fleet near −1.76 − 0.03i' },
      { m: [zn1, '=', op('conj') + P(zn) + '^2+c'], n: 'Tricorn (Mandelbar)' },
      { m: [zn1, '=', A(re(zn + '^2')) + '+i' + im(zn + '^2') + '+c'], n: 'Celtic' }] },
    { h: 'Newton fractals', type: '+ → fractal → Newton’s method; coloured by which root each point reaches', domain: 'Newton’s method for f(z) = 0 from every point. The boundaries between the roots’ basins are fractals', k: 'newton fractal roots basins nova relaxed', items: [
      { m: [zn1, '=', zn + '-' + F(zn + '^3-1', '3' + zn + '^2')], n: 'z³ = 1: three basins' },
      { m: [zn1, '=', zn + '-' + F(zn + '^4-1', '4' + zn + '^3')], n: 'z⁴ = 1' },
      { m: [zn1, '=', zn + '-a' + F(zn + '^3-1', '3' + zn + '^2')], n: 'Relaxed Newton; a a slider from 0.5 to 2' },
      { m: [zn1, '=', zn + '-' + F(zn + '^3-1', '3' + zn + '^2') + '+c'], n: 'Nova: Newton plus c, with z₀ = 1 on its own row' }] },
    { h: 'Transcendental Julia sets', domain: 'Julia sets of exp, sin and cosh: long hairs and tendrils. Escape is slow, so try a bailout of 50 and more iterations', k: 'exponential sine cosine transcendental hairs julia', items: [
      { m: [zn1, '=', 'c\\cdot e^{' + zn + '}'], n: 'c = 0.36 (define it): Cantor bouquets of hairs' },
      { m: [zn1, '=', 'c\\cdot' + sin(zn)], n: 'c = 1 + 0.3i' },
      { m: [zn1, '=', fn('cosh', zn) + '+c'], n: 'Mandelbrot-type, c each point' }] },
    { h: 'More to try', k: 'magnet lambda logistic collatz phoenix mandelbrot variants', items: [
      { m: [zn1, '=', P(F(zn + '^2+c-1', '2' + zn + '+c-2')) + '^2'], n: 'Magnet I, from a model of magnetism' },
      { m: [zn1, '=', 'c' + zn + P('1-' + zn)], n: 'The logistic map in the complex plane, with z₀ = 0.5 on its own row' },
      { m: [zn1, '=', zn + '^2+0.5667+p\\cdot z_{n-1}'], n: 'Phoenix: + → fractal → Phoenix' },
      { m: [zn1, '=', F('1', '4') + P('2+7' + zn + '-' + P('2+5' + zn) + cos('\\pi ' + zn))], n: 'The Collatz fractal: 3z + 1 and z/2 joined smoothly' }] },
    { h: 'Real dynamics', type: 'cobweb(f, x₀, n), bifurcation(f, x₀)', domain: 'One real number instead of a point: the logistic map, where steady states split in two again and again on the way to chaos', k: 'logistic map cobweb bifurcation feigenbaum chaos period doubling', items: [
      { m: ['f' + P('r,x'), '=', 'rx' + P('1-x')], n: 'Then bifurcation(f, 0.5): r along x' },
      { m: [op('cobweb') + P('g,0.2,40')], n: 'With g(x) = 3.7x(1 − x): steps to the curve and across to y = x' },
      { m: ['\\delta', '\\approx', '4.6692'], n: 'Feigenbaum’s constant: each split comes about 4.67 times sooner' }] }
  ];

  var FRACTALS_3D = [
    { h: 'Typing a 3D fractal', type: 'In a 3D graph: p_{n+1} = … with p_n a point (x, y, z). + → fractal → Mandelbulb, Mandelbox, …', domain: 'Works as in 2D: with no row defining c, c is each point of space and p starts at (0, 0, 0) (or a p₀ = … row); define c = (a, b, c) and p starts at each point. p_n.x, .y, .z are its coordinates and x, y, z the point’s. Drawn by marching rays through the box, trimmed to it; the colour circle sets the gradient, Orbit trap or Escape colouring, iterations and bailout. Detail holds down to a box about 10⁻⁴ wide (100,000× zoom)', k: '3d fractal ray march mandelbulb point type how', items: [
      { m: [pn1, '=', pn + '^8+c'], n: 'The Mandelbulb' },
      { m: ['p_0', '=', P('0,0,0')] },
      { m: [pn1, '=', P(pn + '.x^2-' + pn + '.y^2-' + pn + '.z^2,\\ 2' + pn + '.x' + pn + '.y,\\ 2' + pn + '.x' + pn + '.z') + '+c'], n: 'Written by coordinates (a squaring) — any formula in p_n.x, .y, .z works' }] },
    { h: 'Mandelbulb', type: '+ → fractal → Mandelbulb', domain: 'p^d on a point is the "triplex" power: its distance to the d, and both its angles times d (θ from the z axis, φ around it). d = 8 is the famous one; d = 2 is the closest to the Mandelbrot set', k: 'mandelbulb triplex power white nylander', items: [
      { m: ['p^d', '=', 'r^d' + P(sin('d' + th) + cos('d' + ph) + ',\\ ' + sin('d' + th) + sin('d' + ph) + ',\\ ' + cos('d' + th))], n: 'r = |p|, θ = arccos(z/r), φ = arctan(y, x)' },
      { m: [pn1, '=', pn + '^8+c'], n: 'Box ±1.2' },
      { m: [pn1, '=', pn + '^d+c'], n: 'd a slider: 2 to 16' },
      { m: ['c', '=', P('0.45,0.5,-0.2')], n: 'With the row above: a Julia bulb, c fixed and p starting at each point' }] },
    { h: 'Mandelbox', type: '+ → fractal → Mandelbox', domain: 'Fold each coordinate back into a box, turn the inside of a ball inside out, scale by s and add c. s = 2 fills a cube from −6 to 6; s = −1.5 a cube from −2 to 2', k: 'mandelbox box fold sphere fold scale amazing box', items: [
      { m: [pn1, '=', 's\\cdot' + op('spherefold') + P(op('boxfold') + P(pn)) + '+c'] },
      { m: [op('boxfold') + P('p'), '=', '2\\max' + P('-1,\\min' + P('1,p')) + '-p'], n: 'Per coordinate; boxfold(p, L) folds at ±L' },
      { m: [op('spherefold') + P('p'), '=', '\\left\\{' + A('p') + '<0.5:4p,\\ ' + A('p') + '<1:' + F('p', A('p') + '^2') + ',\\ p\\right\\}'], n: 'spherefold(p, r_min, r_fixed) for other radii' }] },
    { h: 'Quaternion Julia sets', type: '+ → fractal → Quaternion Julia', domain: 'qpow(p, d) raises (x, y, z) as the quaternion x + yi + zj. Such a slice is the complex Julia set of the same c spun about the x axis, with all its detail', k: 'quaternion julia qpow hypercomplex', items: [
      { m: [op('qpow') + P('p,2'), '=', P('x^2-y^2-z^2,\\ 2xy,\\ 2xz')] },
      { m: ['q_{n+1}', '=', op('qpow') + P('q_n,2') + '+c'], n: 'With c = (−0.8, 0.156, 0) on another row' },
      { m: ['q_{n+1}', '=', op('qpow') + P('q_n,3') + '+c'], n: 'Cubic, with c left undefined: a 3D Multibrot' }] },
    { h: 'More 3D fractals', k: 'burning ship bulb 3d abs fold juliabox variations', items: [
      { m: [pn1, '=', P(A(pn + '.x') + ',' + A(pn + '.y') + ',' + pn + '.z') + '^8+c'], n: 'Burning ship bulb: fold before the power' },
      { m: [pn1, '=', '2' + op('spherefold') + P(op('boxfold') + P(pn)) + '+c'], n: 'A Julia Mandelbox, with c = (1, 1, 1) on another row' },
      { m: [pn1, '=', op('boxfold') + P(pn) + '^2+c'], n: 'Folds and powers mix freely' }] },
    { h: 'Distance estimates', domain: 'How the rays find the surface: from how fast the orbit escapes and how fast it stretches space (its derivative), a radius that the set cannot reach into. The ray steps that far, again and again, until it is within a pixel', k: 'distance estimate estimator ray marching sphere tracing derivative', items: [
      { m: ['d', '\\approx', F(A('p_N') + ln(A('p_N')), '2' + A("p'_N"))], n: 'For powers, as the Mandelbulb' },
      { m: ["p'_{n+1}", '=', 'd' + A(pn) + "^{d-1}p'_n+1"], n: 'The Mandelbulb’s derivative, tracked with the orbit' },
      { m: ['d', '\\approx', F(A('p_N'), A("p'_N"))], n: 'For folds and scales, as the Mandelbox' }] }
  ];

  var FRACTAL_PARTS = [
    { h: 'Powers', domain: 'zᵈ + c gives d − 1-fold symmetry. Higher powers escape faster, so fewer iterations do', k: 'power exponent symmetry multibrot building blocks', items: [
      { m: [zn + '^d+c'] }, { m: [zn + '^{2.5}+c'], n: 'A fractional power: a cut where the angle jumps' }, { m: [zn + '^2+' + zn + '+c'], n: 'Any polynomial' }] },
    { h: 'Folds', domain: 'Absolute values and conjugates reflect part of the plane onto the rest before the next step: sharp edges and lost symmetry', k: 'fold absolute value conjugate reflect mirror', items: [
      { m: [A(re(zn)) + '+i' + A(im(zn))] }, { m: [op('conj') + P(zn)] }, { m: [A(re(zn)) + '+i' + im(zn)], n: 'Fold one way only' }] },
    { h: 'Exponentials and trig', domain: 'exp, sin, cos, sinh, cosh grow so fast off the real axis that their sets are made of hairs. Raise the bailout to 50 or more', k: 'exponential trig sin cos sinh cosh transcendental', items: [
      { m: ['e^{' + zn + '}+c'] }, { m: ['c\\cdot' + sin(zn)] }, { m: [fn('cosh', zn) + '+c'] }, { m: [zn + '^2+e^{-' + zn + '}+c'] }] },
    { h: 'Division and inversion', domain: 'Dividing (1/z, rational functions) brings infinity in close, so the set fills the plane with copies', k: 'inversion rational division magnet 1/z', items: [
      { m: [F('1', zn + '^2') + '+c'] }, { m: [zn + '^2+' + F('c', zn)], n: 'The McMullen family, with c defined' }, { m: [F(zn + '^2+c', zn + '-1')] }] },
    { h: 'Root-finding', domain: 'Any equation f(z) = 0 makes a Newton fractal: write the step with f and f′ (or define f and use f′(z_n))', k: 'newton halley root finding f prime', items: [
      { m: [zn + '-' + F('f' + P(zn), "f'" + P(zn))], n: 'Newton' },
      { m: [zn + '-' + F('2f' + P(zn) + "f'" + P(zn), "2f'" + P(zn) + '^2-f' + P(zn) + "f''" + P(zn))], n: 'Halley' }] },
    { h: '3D building blocks', domain: 'In a 3D graph: points add and scale as vectors, p^d is the triplex power, and these reshape space', k: '3d boxfold spherefold qpow rotate scale building', items: [
      { m: [op('boxfold') + P('p')] }, { m: [op('spherefold') + P('p')] }, { m: [op('qpow') + P('p,d')] },
      { m: ['s\\cdot p+c'], n: 'Scale' },
      { m: [P('p.x' + cos('a') + '-p.y' + sin('a') + ',\\ p.x' + sin('a') + '+p.y' + cos('a') + ',\\ p.z')], n: 'Turn by a about the z axis between steps: twisted fractals' }] }
  ];

  // Probability simulations: lists drawn from a seed, so a slider on the
  // steps or samples grows the same walk, chain or pile of means.
  var PROBABILITY = [
    { h: 'Random walks', type: '+ → probability sim for ready-made animations; press ▶ on the n slider', domain: 'Steps of ±1, each a coin flip. After n steps the walk is typically about √n from the start (its spread is exactly √n), and where many walks end is close to a normal curve: the central limit theorem for coin flips', k: 'random walk brownian motion coin flip drunkard diffusion lattice', items: [
      { m: [c('randomwalk', 'n')], n: 'The points (k, Sₖ) of a walk of n steps from 0' },
      { m: [c('randomwalk', 'n', '1')], n: 'With a seed, the same walk every time: more steps only add on' },
      { m: [c('planewalk', 'n', '1')], n: 'A walk on the grid of the plane: the points it visits' },
      { m: [c('walkends', 'n', '1000')], n: 'Where 1000 walks of n steps end (the walks with seeds 1 to 1000)' },
      { m: ['y^{2}=4x'], n: 'The curves ±2√n: about 95% of the time a walk is inside' }] },
    { h: 'Markov chains', type: 'markov(P, s, n): P the transition probabilities row by row', domain: 'A chain jumps from state i to state j with probability Pᵢⱼ, whatever came before. P is typed as one list, row after row (k² numbers for k states); each row is scaled to add up to 1. The share of time in each state settles to the stationary distribution π, with πP = π', k: 'markov chain transition matrix stationary distribution steady state ergodic', items: [
      { m: ['P=' + B('0.7,0.2,0.1,0.3,0.4,0.3,0.2,0.3,0.5')], n: 'Three states' },
      { m: [c('markov', 'P', '1', 'n')], n: 'The states visited in n steps from state 1' },
      { m: [c('markov', 'P', '1', 'n', 's')], n: 'With a seed s, the same chain every time' },
      { m: [c('stationary', 'P')], n: 'The long-run share of time in each state' },
      { m: ['X' + B('X=j')], n: 'The visits to state j (length of it counts them)' }] },
    { h: 'Central limit theorem', type: 'samplemeans(D, n, N)', domain: 'Means of samples of size n from almost any distribution pile up in a normal curve with the same mean and standard deviation σ/√n as n grows, however skewed the distribution started', k: 'central limit theorem clt sample mean sampling distribution normal approximation', items: [
      { m: [c('samplemeans', c('expdist', '1'), 'n', '2000')], n: '2000 means of n exponential values' },
      { m: [c('samplemeans', B('1...6'), 'n', 'N')], n: 'From a list, with replacement: the average of n dice' },
      { m: [c('samplemeans', 'D', 'n', 'N', 's')], n: 'With a seed s' },
      { m: [op('normaldist') + P('\\mu,' + F('\\sigma', '\\sqrt{n}')) + '.' + c('pdf', 'x')], n: 'The normal curve the means approach (set the histogram to Density)' }] }
  ];

  var CHAOS = [
    { h: 'What chaos looks like', type: '+ → chaos for every example below, ready to drag', domain: 'A system is chaotic when it never settles or repeats, yet stays in a bounded region, and starts a hair apart end up far apart. The tools: a cobweb or orbit shows one path; a bifurcation diagram shows where paths settle as a parameter changes; a Lyapunov exponent measures how fast neighbours separate; a Poincaré section slices a flow so its structure shows', k: 'chaos chaotic sensitive dependence attractor what is', items: [
      { m: ['\\lambda', '>', '0'], n: 'Chaotic: nearby paths separate like e^{λn}' },
      { m: ['\\lambda', '<', '0'], n: 'Settles: to a steady state or a cycle' },
      { m: ['\\lambda', '=', '0'], n: 'On the edge: a bifurcation, or quasi-periodic motion' }] },
    { h: 'Cobweb plots', type: 'cobweb(f, x₀, n), f(x) = … on its own row', domain: 'Iterating x → f(x): up to the curve, across to y = x, again. Spirals in to a stable fixed point, out from an unstable one, and wanders for ever in chaos. Add y = x to see the diagonal', k: 'cobweb staircase iteration fixed point logistic', items: [
      { m: ['f' + P('x'), '=', 'ax' + P('1-x')], n: 'a a slider from 0 to 4' },
      { m: [op('cobweb') + P('f,0.2,40')], n: '40 steps from 0.2; a list of starts draws one each' },
      { m: [op('orbit') + P('f,0.2,100')], n: 'The same orbit as points (n, xₙ) against n' }] },
    { h: 'Bifurcation diagrams', type: 'bifurcation(f, x₀), f(r, x) = … on its own row', domain: 'For each r across the graph, where x → f(r, x) ends up after settling: one branch for a steady state, two for a 2-cycle, a smear for chaos. Worked out on the graphics card, so zoom in to see the windows of order inside the chaos', k: 'bifurcation diagram period doubling feigenbaum orbit diagram logistic', items: [
      { m: ['f' + P('r,x'), '=', 'rx' + P('1-x')], n: 'Logistic: zoom to 3.4 ≤ x ≤ 4, 0 ≤ y ≤ 1' },
      { m: [op('bifurcation') + P('f,0.5')] },
      { m: ['f' + P('r,x'), '=', 'r' + sin('\\pi x')], n: 'Sine map: the same cascade, the same δ' },
      { m: ['\\delta', '\\approx', '4.6692'], n: 'Feigenbaum’s constant: each split comes about 4.67 times sooner' }] },
    { h: 'Lyapunov exponents', type: 'lyapunov(f), or lyapunov(f, x₀) for one number', domain: 'The average of ln|f′(x)| along the orbit (after 300 settling steps, over 1000). With f(r, x) it is drawn as a curve against r, which lines up with a bifurcation diagram: dips to −∞ at superstable cycles, above 0 in the chaos. With f(x) the row shows the number', k: 'lyapunov exponent separation chaos measure', items: [
      { m: ['\\lambda', '=', '\\lim_{n\\to\\infty}' + F('1', 'n') + '\\sum_{k=0}^{n-1}\\ln' + A("f'" + P('x_k'))], n: 'The definition' },
      { m: [op('lyapunov') + P('f')], n: 'Curve for f(r, x), from x₀ = π/10' },
      { m: [op('lyapunov') + P('g,0.3')], n: 'For g(x) = 4x(1 − x): ln 2 ≈ 0.693' }] },
    { h: 'Orbits of maps of the plane', type: 'orbit(F, P₀, n), F(x, y) = (…, …) on its own row', domain: 'The points F visits from P₀, as small dots (2000 when n is left out, up to a million). A list of starts draws an orbit from each, which is how the standard map’s islands and chaotic sea appear', k: 'henon map orbit standard map chirikov ikeda strange attractor 2d map', items: [
      { m: ['F' + P('x,y'), '=', P('1-1.4x^2+y,\\ 0.3x')], n: 'The Hénon map' },
      { m: [op('orbit') + P('F,' + P('0,0') + ',20000')], n: 'Its strange attractor' },
      { m: ['F' + P('x,y'), '=', P(op('mod') + P('x+y+K' + sin('x') + ',2\\pi') + ',\\ ' + op('mod') + P('y+K' + sin('x') + ',2\\pi'))], n: 'The standard map; K near 1 for islands and chaos' },
      { m: [op('orbit') + P('F,' + B(P('\\pi,0.1j') + '\\operatorname{for}j=' + B('1...62')) + ',800')], n: '62 orbits at once' }] },
    { h: 'Systems in x, y and z', type: "x' = …, y' = …, z' = … (or (x′, y′, z′) = (…)), in t", domain: 'Flows in three unknowns. In a 2D graph, pick any two of t, x, y and z on the axes under the row (the third starts from its box). In a 3D graph the path is drawn in space from each start (x, y, z), for t from 0 to 50 unless you change the range under the row', k: 'lorenz rossler system three variables 3d attractor butterfly', items: [
      { m: ["x'", '=', '10' + P('y-x')], n: 'Lorenz, σ = 10' },
      { m: ["y'", '=', 'x' + P('28-z') + '-y'], n: 'ρ = 28' },
      { m: ["z'", '=', 'xy-' + F('8', '3') + 'z'], n: 'β = 8/3; type all three on one row, with commas' },
      { m: ["x'=-y-z,\\ y'=x+0.2y,\\ z'=0.2+z" + P('x-5.7')], n: 'Rössler' }] },
    { h: 'Poincaré sections', type: 'Under a differential equation: solution curves ▾ → Poincaré section', domain: 'Instead of the whole curve, a dot each time a solution comes round: every period T of a forced equation (the stroboscopic map), or each time it crosses a surface upward, such as z = 27 for Lorenz. A closed loop of dots means quasi-periodic motion; a few dots, a periodic orbit; a fractal smear, a strange attractor. 2000 dots per start unless you say', k: 'poincare section stroboscopic map return map duffing forced oscillator', items: [
      { m: ["y''", '=', "-0.3y'+y-y^3+0.5" + cos('1.2x')], n: 'Forced Duffing: every 2π/1.2, with y and y′ on the axes' },
      { m: ['T', '=', F('2\\pi', '\\omega')], n: 'The period for a forcing cos(ωt)' },
      { m: ['z', '=', '27'], n: 'Lorenz: where z = 27 is crossed, with x and y on the axes' }] }
  ];

  // Optics: the ray and wave rows, and the formulas behind them.
  var OPTICS = [
    { h: 'Lenses and mirrors', type: '+ → optics for ready-made examples; drag the object’s tip P', domain: 'The x axis is the optical axis. lens(f, P) puts a thin lens at x = 0 (lens(f, P, c) at x = c); f < 0 diverges. mirror(f, P) is concave for f > 0, convex for f < 0. The object is an arrow from the axis up to P. Three principal rays are drawn: parallel then through the focus, through the centre, and through the focus then parallel. Dashed lines and a dashed arrow mean a virtual image; the row shows d_o, d_i and m', k: 'optics lens mirror ray diagram focal length image thin lens concave convex converging diverging magnification', items: [
      { m: [F('1', 'd_o') + '+' + F('1', 'd_i'), '=', F('1', 'f')], n: 'The thin lens (and mirror) equation' },
      { m: ['m', '=', '-' + F('d_i', 'd_o')], n: 'Magnification: negative means inverted' },
      { m: ['f', '=', F('R', '2')], n: 'A mirror’s focal length is half its radius' },
      { m: [op('lens') + P('3,' + P('-7,3'))], n: 'Converging lens, object 7 to the left' },
      { m: [op('mirror') + P('-3,P')], n: 'Convex mirror' }] },
    { h: 'Lens systems', type: 'lenses(X, F, P, n): lenses at x positions X with focal lengths F', domain: 'n rays (5 unless you say) leave the tip of the object and bend at each lens. Each lens images the image of the one before; the row shows where the final image is and the total magnification', k: 'lens system microscope telescope two lenses compound', items: [
      { m: [op('lenses') + P(B('-7,3') + ',' + B('2,2.5') + ',P,7')], n: 'A simple microscope' },
      { m: ['m', '=', 'm_1m_2'], n: 'Magnifications multiply' }] },
    { h: 'Refraction', type: 'refract(n₁, n₂, θ): light in n₁ above meets n₂ below', domain: 'θ is from the normal (a list draws several rays). The refracted ray bends by Snell’s law; the reflected ray is dashed, or solid when all the light is reflected. The row shows θ₂ and the critical angle', k: 'refraction snell law total internal reflection critical angle index', items: [
      { m: ['n_1' + sin('\\theta_1'), '=', 'n_2' + sin('\\theta_2')], n: 'Snell’s law' },
      { m: [sin('\\theta_c'), '=', F('n_2', 'n_1')], n: 'Critical angle, when n₁ > n₂' }] },
    { h: 'Interference', type: 'fringes(I, λ): the pattern of I(x) on a screen, in the colour of λ nm', domain: 'Define the intensity I(x) on its own row (x in mm on a screen L m away, slit sizes in mm, λ in nm), then fringes(I, λ) draws what the screen shows under the axis. fringes(I, λ, x₀, x₁) sets how wide the screen is. For two sources in a ripple tank, a row in x and y colours the plane: play t to move the waves', k: 'interference diffraction double slit young grating single slit fringes wavelength ripple tank waves', items: [
      { m: ['I', '=', '\\cos^2' + P(F('\\pi dx', '\\lambda L'))], n: 'Two slits d apart' },
      { m: ['I', '=', op('sinc') + '^2' + P(F('\\pi ax', '\\lambda L'))], n: 'One slit a wide' },
      { m: ['I', '=', P(F(sin('N\\phi'), 'N' + sin('\\phi')))+ '^2'], n: 'A grating of N slits, φ = πdx/(λL)' },
      { m: ['y_m', '=', F('m\\lambda L', 'd')], n: 'Bright fringes' }] }
  ];

  // Physics: the formulas Physics mode uses, by topic.
  var PHYSICS_MODE = [
    { h: 'Physics mode', type: 'Press Phys beside 2D, 3D and Geo', domain: 'Draw the problem (blocks, ramps, ropes, pulleys, springs, beams, charges) with the toolbar, type the numbers in the problem row (? for what to find, empty for a letter) and press Solve. The ? help box has a Physics tab with the whole guide', k: 'physics mode free body diagram fbd toolbar scene solve', items: [
      { m: ['\\sum\\vec{F}', '=', 'm\\vec{a}'], n: 'Written along each axis for every body' }] },
    { h: 'Free body diagrams', type: 'One body, every force on it, drawn from its centre', domain: 'Only forces ON the body: what touches it (normal, friction, ropes, springs, pushes) and what acts at a distance (gravity, electric). Pick axes along the motion: tilted on a ramp', k: 'free body diagram fbd forces axes tilted components', items: [
      { m: ['F_x', '=', 'F\\cos\\theta'], n: 'Components of a force at θ from the x axis' },
      { m: ['F_y', '=', 'F\\sin\\theta'] }] }
  ];
  var PHYSICS_FORCES = [
    { h: "Newton's laws", type: '1st, 2nd and 3rd', domain: 'No net force: velocity stays the same. Net force: acceleration. Every force has an equal and opposite partner on the other body', k: 'newton laws inertia second third action reaction', items: [
      { m: ['\\sum\\vec{F}', '=', 'm\\vec{a}'] },
      { m: ['\\vec{F}_{AB}', '=', '-\\vec{F}_{BA}'], n: 'Third law pairs act on different bodies' }] },
    { h: 'Weight and normal force', type: 'F_g = mg', domain: 'g ≈ 9.81 m/s² near the Earth; the normal force pushes out of a surface, as hard as needed', k: 'weight gravity mass normal force', items: [
      { m: ['F_g', '=', 'mg'] },
      { m: ['N', '=', 'mg\\cos\\theta'], n: 'On a ramp at θ with nothing else pressing' }] },
    { h: 'Friction', type: 'static and kinetic', domain: 'Static friction is as big as needed to stop slipping, up to μₛN. Sliding, kinetic friction is μₖN against the motion', k: 'friction static kinetic coefficient mu slipping', items: [
      { m: ['f_s', '\\le', '\\mu_sN'] },
      { m: ['f_k', '=', '\\mu_kN'] },
      { m: ['\\tan\\theta', '=', '\\mu_s'], n: 'The steepest ramp a block rests on' }] },
    { h: 'Inclines', type: 'axes along and across the slope', domain: 'Gravity splits into mg sin θ down the slope and mg cos θ into it', k: 'incline ramp slope plane angle', items: [
      { m: ['a', '=', 'g\\left(\\sin\\theta-\\mu_k\\cos\\theta\\right)'], n: 'Sliding down a rough ramp' },
      { m: ['a', '=', 'g\\sin\\theta'], n: 'Smooth ramp' }] },
    { h: 'Ropes and pulleys', type: 'tension', domain: 'A light rope over a smooth, light pulley has the same tension all along; bodies tied together share the size of their acceleration', k: 'tension rope string pulley atwood machine connected', items: [
      { m: ['a', '=', F('\\left(m_2-m_1\\right)g', 'm_1+m_2')], n: 'Atwood machine' },
      { m: ['T', '=', F('2m_1m_2g', 'm_1+m_2')] }] },
    { h: 'Springs', type: "Hooke's law", domain: 'Pulls back towards its natural length', k: 'spring hooke law constant stretch compression', items: [
      { m: ['F_s', '=', 'kx'] },
      { m: ['E_s', '=', F('1', '2') + 'kx^2'], n: 'Energy stored' }] },
    { h: 'Circular motion', type: 'centripetal', domain: 'The net force points to the centre: it is made of real forces (tension, gravity, normal, friction), never a new one', k: 'circular motion centripetal banked curve conical pendulum orbit', items: [
      { m: ['a_c', '=', F('v^2', 'r'), '=', '\\omega^2r'] },
      { m: ['\\tan\\theta', '=', F('v^2', 'rg')], n: 'Banked curve with no friction' },
      { m: ['T_{period}', '=', F('2\\pi r', 'v')] }] }
  ];
  var PHYSICS_TORQUE = [
    { h: 'Torque', type: 'τ = rF sin φ', domain: 'About a chosen point; counterclockwise positive. Choosing the point where unknown forces act removes them from the equation', k: 'torque moment lever arm rigid body', items: [
      { m: ['\\tau', '=', 'rF\\sin\\varphi'] },
      { m: ['\\sum\\tau', '=', 'I\\alpha'] }] },
    { h: 'Equilibrium of a rigid body', type: 'beams, ladders, hinges, seesaws', domain: 'Both the forces and the torques balance. A beam’s weight acts at its middle; a hinge pushes both ways (Hₓ, Hᵧ)', k: 'equilibrium static beam ladder hinge pivot seesaw', items: [
      { m: ['\\sum F_x', '=', '0'] },
      { m: ['\\sum F_y', '=', '0'] },
      { m: ['\\sum\\tau', '=', '0'] }] },
    { h: 'Moments of inertia', type: 'I', domain: 'For turning about an axis', k: 'moment of inertia rod parallel axis', items: [
      { m: ['I_{rod,centre}', '=', F('1', '12') + 'ML^2'] },
      { m: ['I_{rod,end}', '=', F('1', '3') + 'ML^2'] },
      { m: ['I', '=', 'I_{cm}+Md^2'], n: 'Parallel axis theorem' }] }
  ];
  var PHYSICS_MOTION = [
    { h: 'Constant acceleration', type: 'suvat', domain: 'In a straight line', k: 'kinematics suvat constant acceleration equations of motion', items: [
      { m: ['v', '=', 'v_0+at'] },
      { m: ['d', '=', 'v_0t+' + F('1', '2') + 'at^2'] },
      { m: ['v^2', '=', 'v_0^2+2ad'] }] },
    { h: 'Projectiles', type: 'launched at θ₀', domain: 'Horizontal speed stays the same; vertically, a = −g', k: 'projectile launch range height trajectory parabola', items: [
      { m: ['x', '=', 'v_0\\cos\\theta_0t'] },
      { m: ['y', '=', 'h+v_0\\sin\\theta_0t-' + F('1', '2') + 'gt^2'] },
      { m: ['R', '=', F('v_0^2\\sin2\\theta_0', 'g')], n: 'Range on level ground' },
      { m: ['H', '=', F('v_0^2\\sin^2\\theta_0', '2g')], n: 'Greatest height' }] }
  ];
  var PHYSICS_ENERGY = [
    { h: 'Work and energy', type: 'work–energy theorem', domain: 'The work done by all the forces is the change in kinetic energy', k: 'work energy kinetic potential conservation power', items: [
      { m: ['W', '=', 'Fd\\cos\\theta'] },
      { m: ['K', '=', F('1', '2') + 'mv^2'] },
      { m: ['U_g', '=', 'mgh'] },
      { m: ['W_{net}', '=', '\\Delta K'] },
      { m: ['K_1+U_1+W_{other}', '=', 'K_2+U_2'] },
      { m: ['P', '=', F('W', 't'), '=', 'Fv'], n: 'Power' }] },
    { h: 'Momentum and collisions', type: 'p = mv', domain: 'Total momentum stays the same in a collision. Elastic: kinetic energy too. Sticking together: one final velocity', k: 'momentum impulse collision elastic inelastic restitution', items: [
      { m: ['m_Au_A+m_Bu_B', '=', 'm_Av_A+m_Bv_B'] },
      { m: ['J', '=', 'F\\Delta t', '=', '\\Delta p'], n: 'Impulse' },
      { m: ['e', '=', F('v_B-v_A', 'u_A-u_B')], n: 'Coefficient of restitution (1 elastic, 0 sticking)' }] }
  ];
  var PHYSICS_ELECTRIC = [
    { h: "Coulomb's law", type: 'between two charges', domain: 'Along the line joining them: like charges push apart, unlike pull together. k_e ≈ 8.99×10⁹ N·m²/C²', k: 'coulomb electric force charge electrostatic', items: [
      { m: ['F', '=', F('k_e\\left|q_1q_2\\right|', 'r^2')] },
      { m: ['k_e', '=', F('1', '4\\pi\\varepsilon_0')] }] },
    { h: 'Electric fields', type: 'F = qE', domain: 'On a positive charge the force is along the field, on a negative one against it', k: 'electric field force charge uniform', items: [
      { m: ['\\vec{F}', '=', 'q\\vec{E}'] },
      { m: ['E', '=', F('k_eq', 'r^2')], n: 'Of a point charge' }] }
  ];

  var SECTIONS = [
    { title: 'Trig basics', groups: TRIG },
    { title: 'Trig identities', groups: IDENTITIES },
    { title: 'Unit circle', groups: UNIT_CIRCLE },
    { title: 'Inverse trig', groups: INVERSE },
    { title: 'Triangles', groups: TRIANGLES },
    { title: 'Hyperbolic', groups: HYPERBOLIC },
    { title: 'Derivatives', groups: DERIVATIVES },
    { title: 'Integrals', groups: INTEGRALS },
    { title: 'Series', groups: SERIES },
    { title: 'Convergence tests', groups: CONVERGENCE },
    { title: 'Laplace transforms', groups: LAPLACE },
    { title: 'Fourier transforms', groups: FOURIER },
    { title: 'Other transforms', groups: OTHER },
    { title: 'Special functions', groups: SPECIAL },
    { title: 'Complex analysis', groups: COMPLEX },
    { title: 'Fractals: how they work', groups: RECURRENCES },
    { title: 'Fractals (2D)', groups: FRACTALS_2D },
    { title: 'Fractals (3D)', groups: FRACTALS_3D },
    { title: 'Fractal building blocks', groups: FRACTAL_PARTS },
    { title: 'Chaos', groups: CHAOS },
    { title: 'Vectors & multivariable', groups: VECTORS },
    { title: 'Vector fields', groups: FIELDS },
    { title: 'Calculus tools', groups: TOOLS_CALC },
    { title: 'Geometry', groups: GEOMETRY },
    { title: 'Optics', groups: OPTICS },
    { title: 'Physics mode', groups: PHYSICS_MODE },
    { title: 'Physics: forces', groups: PHYSICS_FORCES },
    { title: 'Physics: torque', groups: PHYSICS_TORQUE },
    { title: 'Physics: motion', groups: PHYSICS_MOTION },
    { title: 'Physics: energy & momentum', groups: PHYSICS_ENERGY },
    { title: 'Physics: electric', groups: PHYSICS_ELECTRIC },
    { title: 'Python scripts', groups: PYTHON },
    { title: 'Statistics', groups: STATISTICS },
    { title: 'Statistics tools', groups: TOOLS },
    { title: 'Probability simulations', groups: PROBABILITY },
    { title: 'Proof symbols', groups: proofGroups }
  ];

  // ---- The panel -------------------------------------------------------------

  var panel = document.getElementById('reference');
  var body = panel.querySelector('.ref-body');
  var search = panel.querySelector('.ref-search');
  var jump = panel.querySelector('.ref-jump');
  var built = false;
  var entries = []; // { el, text } for search

  // The section list can be folded away to leave more room for formulas;
  // the choice is remembered.
  function setContents(open) {
    panel.classList.toggle('toc-hidden', !open);
    try { localStorage.setItem('refContents', open ? '1' : '0'); } catch (e) {}
  }
  try { if (localStorage.getItem('refContents') === '0') panel.classList.add('toc-hidden'); } catch (e) {}

  function esc(s) {
    return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  }

  // The words a formula is found by: its LaTeX without the backslashes.
  function words(latex) {
    return latex.replace(/\\operatorname\{([^}]*)\}/g, ' $1 ').replace(/\\(left|right|frac|sqrt|text)/g, ' ')
      .replace(/\\/g, ' ').replace(/[{}^_]/g, ' ');
  }

  // A formula's whole LaTeX: its sides with the relations between them.
  function whole(m) {
    return m.map(function (s, i) { return i % 2 ? s + ' ' : s; }).join('');
  }

  function mathSpan(latex, cls) {
    var span = document.createElement('span');
    span.className = cls;
    span.dataset.latex = latex;
    span.textContent = latex;
    return span;
  }

  function buildItem(item) {
    var el = document.createElement('div');
    var text = '';
    if (item.text) {
      el.className = 'ref-text';
      el.textContent = item.text;
      return { el: el, text: item.text };
    }
    if (item.table) {
      el.className = 'ref-table-wrap';
      var table = document.createElement('table');
      table.className = 'ref-table';
      var head = document.createElement('tr');
      item.table.cols.forEach(function (c) {
        var cell = document.createElement('th');
        if (c[0] === '#') cell.textContent = c.slice(1);
        else cell.appendChild(mathSpan(c, 'ref-static'));
        head.appendChild(cell);
        text += ' ' + (c[0] === '#' ? c.slice(1) : words(c));
      });
      table.appendChild(head);
      item.table.rows.forEach(function (r) {
        var tr = document.createElement('tr');
        r.forEach(function (c) {
          var td = document.createElement('td');
          if (c[0] === '#') td.textContent = c.slice(1);
          else td.appendChild(mathSpan(c, 'ref-side'));
          tr.appendChild(td);
          text += ' ' + (c[0] === '#' ? c.slice(1) : words(c));
        });
        table.appendChild(tr);
      });
      el.appendChild(table);
      return { el: el, text: text };
    }
    // Python: code to read, with a button that puts it in a script row.
    if (item.code || item.example) {
      el.className = 'ref-code';
      var ex = item.example;
      var code = ex ? ex.code : item.code;
      if (ex) {
        var title = document.createElement('div');
        title.className = 'ref-code-title';
        title.textContent = ex.title;
        el.appendChild(title);
        if (ex.rows && ex.rows.length) {
          var given = document.createElement('div');
          given.className = 'ref-code-rows';
          ex.rows.forEach(function (r) { given.appendChild(mathSpan(r, 'ref-static')); });
          el.appendChild(given);
        }
      }
      var pre = document.createElement('pre');
      pre.textContent = code;
      el.appendChild(pre);
      var put = document.createElement('button');
      put.className = 'ref-code-add';
      put.textContent = ex ? 'Add to graph' : 'Insert';
      put.title = ex ? 'Adds these rows and the script to the end of the graph' :
        'Types this into the Python script you used last (or a new one)';
      put.addEventListener('mousedown', function (e) { e.preventDefault(); });
      put.addEventListener('click', function () {
        if (!window.scriptRows) return;
        if (ex) window.scriptRows.example(ex); else window.scriptRows.insertCode(code);
      });
      el.appendChild(put);
      var about = item.n || (ex && ex.n);
      if (about) {
        var n = document.createElement('div');
        n.className = 'ref-note';
        n.textContent = about;
        el.appendChild(n);
      }
      return { el: el, text: code + ' ' + (about || '') + ' ' + (ex ? ex.title : '') };
    }
    el.className = 'ref-item';
    var line = document.createElement('div');
    line.className = 'ref-line';
    item.m.forEach(function (part, i) {
      line.appendChild(mathSpan(part, i % 2 ? 'ref-rel' : 'ref-side'));
      text += ' ' + words(part);
    });
    el.appendChild(line);
    if (item.m.length > 1) {
      var all = document.createElement('button');
      all.className = 'ref-all';
      all.title = 'Insert the whole formula';
      all.textContent = '+';
      all.dataset.latex = whole(item.m);
      el.appendChild(all);
    }
    // The series written out term by term, for reading only.
    if (item.ex) {
      var ex = document.createElement('div');
      ex.className = 'ref-expanded';
      ex.appendChild(mathSpan('=' + item.ex, 'ref-static'));
      el.appendChild(ex);
      text += ' ' + words(item.ex);
    }
    if (item.n) {
      var note = document.createElement('div');
      note.className = 'ref-note';
      note.textContent = item.n;
      el.appendChild(note);
      text += ' ' + item.n;
    }
    return { el: el, text: text };
  }

  // Formulas built but not typeset yet. Typesetting them all at once
  // takes most of a second (several on a slow laptop) and keys typed
  // meanwhile wait, so it happens a few milliseconds at a time.
  var untypeset = [];
  var typesetTimer = 0;
  function typesetFor(ms) {
    var end = performance.now() + ms;
    while (untypeset.length && performance.now() < end) {
      var span = untypeset.shift();
      try { MQ.StaticMath(span); } catch (e) { /* Left as its LaTeX. */ }
    }
  }
  function typesetLater() {
    clearTimeout(typesetTimer);
    if (!untypeset.length) return;
    typesetTimer = setTimeout(function () {
      typesetFor(6);
      typesetLater();
    }, 30);
  }

  function build() {
    built = true;
    SECTIONS.forEach(function (s, si) {
      var sec = document.createElement('section');
      sec.className = 'ref-section';
      sec.id = 'ref-s' + si;
      var h = document.createElement('h2');
      h.textContent = s.title;
      sec.appendChild(h);
      var chip = document.createElement('button');
      chip.textContent = s.title;
      chip.dataset.section = sec.id;
      jump.appendChild(chip);
      var groups = typeof s.groups === 'function' ? s.groups() : s.groups;
      groups.forEach(function (g) {
        var group = document.createElement('div');
        group.className = 'ref-group';
        var gh = document.createElement('h3');
        gh.textContent = g.h;
        group.appendChild(gh);
        var label = s.title + ' ' + g.h + ' ' + (g.k || '') + ' ' + (g.type || '');
        var info = [];
        if (g.type) info.push('<div class="ref-info"><span>Type</span><code>' + esc(g.type) + '</code></div>');
        if (g.domain) info.push('<div class="ref-info"><span>Domain</span>' + esc(g.domain) + '</div>');
        if (g.n) info.push('<div class="ref-info plain">' + esc(g.n) + '</div>');
        if (info.length) group.insertAdjacentHTML('beforeend', info.join(''));
        g.items.forEach(function (item) {
          var made = buildItem(item);
          group.appendChild(made.el);
          entries.push({ el: made.el, group: group, section: sec, text: (label + ' ' + made.text).toLowerCase() });
        });
        sec.appendChild(group);
      });
      body.appendChild(sec);
    });
    untypeset = Array.prototype.filter.call(body.querySelectorAll('[data-latex]'), function (span) {
      return span.tagName !== 'BUTTON';
    });
  }

  function filter() {
    var query = search.value.toLowerCase().split(/\s+/).filter(Boolean);
    var shownGroups = new Set(), shownSections = new Set();
    entries.forEach(function (e) {
      var show = query.every(function (w) { return e.text.indexOf(w) >= 0; });
      e.el.style.display = show ? '' : 'none';
      if (show) { shownGroups.add(e.group); shownSections.add(e.section); }
    });
    body.querySelectorAll('.ref-group').forEach(function (g) { g.style.display = shownGroups.has(g) ? '' : 'none'; });
    body.querySelectorAll('.ref-section').forEach(function (s) { s.style.display = shownSections.has(s) ? '' : 'none'; });
    panel.querySelector('.ref-empty').style.display = shownSections.size ? 'none' : '';
  }

  // ---- Inserting -------------------------------------------------------------

  // The math field typed in last, in the graph list and in the document.
  var lastGraph = null, lastDoc = null;
  document.addEventListener('focusin', function (e) {
    var f = e.target.closest && e.target.closest('.mq-editable-field');
    if (!f || panel.contains(f)) return;
    if (f.closest('#doc')) lastDoc = f; else lastGraph = f;
  }, true);

  function docView() { return document.body.classList.contains('doc-view'); }

  function targetField() {
    var el = docView() ? lastDoc : lastGraph;
    if (el && document.body.contains(el)) return MQ(el);
    if (!docView() && window.panel && window.panel.currentField) return window.panel.currentField();
    return null;
  }

  function insert(latex) {
    var mf = targetField();
    if (!mf) {
      flash(docView() ? 'Click into a math line first' : 'Click into an expression first');
      return;
    }
    mf.focus();
    mf.write(latex);
  }

  var flashTimer = null;
  function flash(text) {
    var f = panel.querySelector('.ref-flash');
    f.textContent = text;
    f.classList.add('on');
    clearTimeout(flashTimer);
    flashTimer = setTimeout(function () { f.classList.remove('on'); }, 1600);
  }

  panel.addEventListener('mousedown', function (e) {
    var chip = e.target.closest('.ref-jump button');
    if (chip) {
      e.preventDefault();
      var target = document.getElementById(chip.dataset.section);
      if (target) body.scrollTop = target.offsetTop;
      return;
    }
    if (e.target.closest('.ref-close')) { e.preventDefault(); show(false); return; }
    if (e.target.closest('.ref-contents')) {
      e.preventDefault();
      setContents(panel.classList.contains('toc-hidden'));
      return;
    }
    var hit = e.target.closest('.ref-all') || e.target.closest('.ref-side');
    if (hit && hit.dataset.latex) {
      // Keep the focus (and cursor) in the math field being typed in.
      e.preventDefault();
      insert(hit.dataset.latex);
      return;
    }
    if (e.target !== search) e.preventDefault();
  });

  search.addEventListener('input', filter);
  search.addEventListener('keydown', function (e) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (search.value) { search.value = ''; filter(); } else show(false);
    }
  });

  // ---- Opening and closing ---------------------------------------------------

  function isOpen() { return document.body.classList.contains('ref-open'); }

  // `section` (optional) is searched for once open, such as 'Python'.
  function show(open, section) {
    if (open && section) {
      if (!isOpen()) show(true);
      search.value = section;
      filter();
      return;
    }
    if (open === isOpen()) return;
    if (open && !built) build();
    // Opening shows every formula, so the rest are typeset now.
    if (open) typesetFor(Infinity);
    document.body.classList.toggle('ref-open', open);
    if (window.panel) window.panel.send({ type: 'reference', open: open });
    document.querySelectorAll('.ref-toggle').forEach(function (b) { b.classList.toggle('on', open); });
    if (open) {
      search.focus();
      search.select();
    } else if (panel.contains(document.activeElement)) {
      var mf = targetField();
      if (mf) mf.focus();
    }
  }

  document.querySelectorAll('.ref-toggle').forEach(function (b) {
    b.addEventListener('mousedown', function (e) { e.preventDefault(); show(!isOpen()); });
  });

  window.addEventListener('keydown', function (e) {
    var ctrl = e.ctrlKey || e.metaKey;
    if (ctrl && e.altKey && !e.shiftKey && e.key.toLowerCase() === 'r') {
      e.preventDefault();
      e.stopPropagation();
      show(!isOpen());
    } else if (e.key === 'Escape' && isOpen() && !ctrl && !e.altKey &&
        !document.querySelector('.overlay.open')) {
      e.preventDefault();
      e.stopPropagation();
      show(false);
    }
  }, true);

  // Typesetting a thousand formulas takes most of a second, so it happens
  // once the app has settled rather than when the panel is first opened.
  setTimeout(function () {
    if (built) return;
    build();
    typesetLater();
  }, 2500);

  window.reference = { show: show, isOpen: isOpen, sections: SECTIONS, whole: whole };
})();
