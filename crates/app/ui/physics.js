// Physics mode: draw a problem's scene with the toolbar (blocks, ramps,
// floors, walls, pulleys, ropes, springs, forces, beams, hinges, charges,
// electric fields), type its numbers in the problem row, and press Solve:
// the engine works out each body's free body diagram, writes Newton's
// second law along well-chosen axes (torques for beams; motion, energy or
// momentum when asked) and solves it step by step, exact then decimal.
//
// The scene lives in one "physics problem" row. The rows that draw it come
// from the engine and sit, hidden, right after that row; their plain points
// are handles, so dragging one moves the object it belongs to.
(function () {
  'use strict';
  var panel = window.panel;
  var MQ = MathQuill.getInterface(2);
  var bar = document.getElementById('phys-bar');
  if (!panel || !panel.list || !bar) return;

  // ---- The scene row ---------------------------------------------------------

  function problems() {
    return panel.rows().filter(function (r) { return r.kind === 'physics'; });
  }

  // The row the toolbar adds to: the one in use, or a new one.
  var current = null;
  function scene() {
    var list = problems();
    if (current && list.indexOf(current) >= 0) return current;
    current = list[0] || add(0, null);
    return current;
  }

  var ANALYSES = [
    ['forces', 'Forces and acceleration'],
    ['motion', 'Motion: distances, times, projectiles'],
    ['energy', 'Work and energy'],
    ['collision', 'Collision (momentum)']
  ];

  function blank() {
    return { objects: [], analysis: 'forces', g: '', ke: '', collision: 'elastic', restitution: '', drawn: false };
  }

  function add(at, saved) {
    saved = saved || {};
    var el = document.createElement('div');
    el.className = 'row physics-row';
    el.innerHTML =
      '<div class="tab"><span class="index"></span></div>' +
      '<div class="body">' +
      '<div class="phys-head">' +
      '<span class="phys-title">Physics problem</span>' +
      '<select class="phys-analysis" title="What to work out">' +
      ANALYSES.map(function (a) { return '<option value="' + a[0] + '">' + a[1] + '</option>'; }).join('') +
      '</select>' +
      '<button class="phys-solve" title="Solve: free body diagrams, equations and answers (Ctrl+Enter)">Solve</button>' +
      '<button class="phys-help" title="How Physics mode works">?</button>' +
      '</div>' +
      '<div class="phys-settings">' +
      '<span class="phys-set"><span class="phys-lab">g =</span><span class="phys-field phys-g"></span>' +
      '<button class="phys-mini phys-g981" title="Use g = 9.81 m/s²">9.81</button><button class="phys-mini phys-g98" title="Use g = 9.8 m/s²">9.8</button></span>' +
      '<span class="phys-set phys-ke-set"><span class="phys-lab">k<sub>e</sub> =</span><span class="phys-field phys-ke"></span>' +
      '<button class="phys-mini phys-ke899" title="Coulomb\'s constant, 8.99 × 10⁹ N·m²/C²">8.99×10⁹</button></span>' +
      '<span class="phys-set phys-coll-set"><select class="phys-collision">' +
      '<option value="elastic">Elastic</option><option value="inelastic">Stick together</option><option value="restitution">Restitution e</option>' +
      '</select><span class="phys-e-set"><span class="phys-lab">e =</span><span class="phys-field phys-e"></span></span></span>' +
      '</div>' +
      '<div class="phys-view">' +
      '<label title="Each body\'s forces drawn on it"><input type="checkbox" class="pv-forces" checked> Forces</label>' +
      '<label title="Each body\'s free body diagram again, beside the picture"><input type="checkbox" class="pv-separate"> Separate diagrams</label>' +
      '<label title="Forces at an angle split into dashed parts along the axes"><input type="checkbox" class="pv-components"> Components</label>' +
      '<label title="Draw the forces yourself with the Force on body tool, then Check"><input type="checkbox" class="pv-drawn"> Draw forces myself</label>' +
      '</div>' +
      '<div class="phys-objects"></div>' +
      '<div class="phys-actions">' +
      '<button class="phys-check" title="Check the forces you drew against the right ones">Check my diagram</button>' +
      '<button class="phys-play" title="Play the motion (after solving)">&#x25B6; Play</button>' +
      '<input type="range" class="phys-time" min="0" max="3" step="0.01" value="0" title="Time">' +
      '<button class="phys-doc" title="Put the problem, its diagram and the working into the open document">To document</button>' +
      '<button class="phys-copy" title="Copy the working as text">Copy</button>' +
      '</div>' +
      '<div class="phys-out"></div>' +
      '</div>' +
      '<button class="remove" title="Delete">&#x2715;</button>';
    var row = {
      kind: 'physics',
      id: panel.newId(),
      el: el,
      indexEl: el.querySelector('.index'),
      scene: Object.assign(blank(), saved.scene || {}),
      view: Object.assign({ forces: true, separate: false, components: false }, saved.view || {}),
      solution: null,
      solved: false,
      findings: null,
      selected: null,
      time: 0,
      playing: false
    };
    if (!Array.isArray(row.scene.objects)) row.scene.objects = [];
    var rows = panel.rows();
    var target = rows[at];
    if (target) panel.list.insertBefore(el, target.el); else panel.list.appendChild(el);
    rows.splice(at, 0, row);
    wire(row);
    showObjects(row);
    showSettings(row);
    panel.renumber();
    request(row, 'draw');
    return row;
  }

  function saved(row) {
    return { id: row.id, latex: '', physics: { scene: row.scene, view: row.view } };
  }

  function field(el, latex, onEdit) {
    var f = MQ.MathField(el, Object.assign({}, panel.mathOptions, {
      handlers: { edit: function () { onEdit(f.latex()); } }
    }));
    f.latex(latex || '');
    return f;
  }

  function wire(row) {
    var el = row.el;
    var q = function (s) { return el.querySelector(s); };
    q('.phys-analysis').value = row.scene.analysis || 'forces';
    q('.phys-analysis').addEventListener('change', function (e) {
      row.scene.analysis = e.target.value;
      changed(row, true);
    });
    q('.phys-collision').value = row.scene.collision || 'elastic';
    q('.phys-collision').addEventListener('change', function (e) {
      row.scene.collision = e.target.value;
      changed(row, true);
    });
    row.gField = field(q('.phys-g'), row.scene.g, function (l) { if (row.scene.g !== l) { row.scene.g = l; changed(row); } });
    row.keField = field(q('.phys-ke'), row.scene.ke, function (l) { if (row.scene.ke !== l) { row.scene.ke = l; changed(row); } });
    row.eField = field(q('.phys-e'), row.scene.restitution, function (l) { if (row.scene.restitution !== l) { row.scene.restitution = l; changed(row); } });
    q('.phys-g981').addEventListener('click', function () { row.gField.latex('9.81'); });
    q('.phys-g98').addEventListener('click', function () { row.gField.latex('9.8'); });
    q('.phys-ke899').addEventListener('click', function () { row.keField.latex('8.99\\times10^{9}'); });
    [['forces', '.pv-forces'], ['separate', '.pv-separate'], ['components', '.pv-components']].forEach(function (v) {
      var box = q(v[1]);
      box.checked = !!row.view[v[0]];
      box.addEventListener('change', function () {
        row.view[v[0]] = box.checked;
        changed(row, true);
      });
    });
    var drawn = q('.pv-drawn');
    drawn.checked = !!row.scene.drawn;
    drawn.addEventListener('change', function () {
      row.scene.drawn = drawn.checked;
      row.findings = null;
      showSettings(row);
      changed(row, true);
    });
    q('.phys-solve').addEventListener('click', function () { solve(row); });
    q('.phys-check').addEventListener('click', function () { request(row, 'check'); });
    q('.phys-help').addEventListener('click', function () { panel.openHelp('physics'); });
    q('.phys-play').addEventListener('click', function () { togglePlay(row); });
    q('.phys-time').addEventListener('input', function (e) { setTime(row, parseFloat(e.target.value) || 0); });
    q('.phys-doc').addEventListener('click', function () { toDocument(row); });
    q('.phys-copy').addEventListener('click', function () { copyWorking(row); });
    el.addEventListener('focusin', function () { current = row; panel.setActive(row); });
    el.addEventListener('mousedown', function () { current = row; });
    el.addEventListener('keydown', function (e) {
      if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); solve(row); }
    });
    q('.remove').addEventListener('click', function () {
      stopPlay(row);
      clearGenerated(row);
      panel.removeRow(row);
      if (current === row) current = null;
      panel.sendRows();
    });
  }

  function showSettings(row) {
    var s = row.scene;
    var charged = s.objects.some(function (o) { return o.charge; });
    row.el.querySelector('.phys-ke-set').hidden = !charged;
    row.el.querySelector('.phys-coll-set').hidden = s.analysis !== 'collision';
    row.el.querySelector('.phys-e-set').hidden = s.collision !== 'restitution';
    row.el.querySelector('.phys-check').hidden = !s.drawn;
    row.el.querySelector('.phys-solve').hidden = !!s.drawn;
  }

  // ---- What each object's card shows -----------------------------------------

  var ICONS = {
    block: '▭', ball: '●', dot: '•', floor: '▁', ramp: '◺', wall: '▕', ceiling: '▔', pulley: '◎',
    anchor: '⊤', rope: '⌇', spring: '⌁', force: '→', beam: '━', hinge: '◉', pivot: '▲', efield: '⇉'
  };
  var TYPE_NAMES = {
    block: 'Block', ball: 'Ball', dot: 'Point mass', floor: 'Floor', ramp: 'Ramp', wall: 'Wall',
    ceiling: 'Ceiling', pulley: 'Pulley', anchor: 'Fixed point', rope: 'Rope', spring: 'Spring',
    force: 'Force', beam: 'Beam', hinge: 'Hinge', pivot: 'Pivot', efield: 'Electric field'
  };
  var STATES = [
    ['auto', 'Moves if it can'], ['rest', 'At rest'], ['steady', 'Constant velocity'],
    ['verge', 'About to slip'], ['sliding', 'Sliding'], ['circle', 'Moving in a circle']
  ];
  var FORCE_KINDS = [
    ['gravity', 'Gravity'], ['normal', 'Normal'], ['friction', 'Friction'], ['tension', 'Tension'],
    ['spring', 'Spring'], ['applied', 'Applied'], ['electric', 'Electric'], ['reaction', 'Support']
  ];

  // The boxes an object shows: [key, label, unit, tip], by what is being
  // worked out.
  function fieldsOf(o, analysis) {
    var t = o.type;
    if (t === 'block' || t === 'ball' || t === 'dot') {
      var f = [['mass', 'm', 'kg', 'Mass (blank: the letter m; ? to find it)']];
      if (t === 'dot' || o.charge) f.push(['charge', 'q', 'C', 'Charge (blank: uncharged)']);
      if (o.state === 'circle') {
        f.push(['radius', 'r', 'm', 'Radius of the circle']);
        f.push(['v', 'v', 'm/s', 'Speed round the circle']);
        if (analysis === 'motion') f.push(['t', 'T', 's', 'Time for one lap']);
      }
      if (o.on && isBeam(o.on)) f.push(['atBeam', 'at', 'm', 'Distance along the beam from its first end']);
      if (analysis === 'motion') {
        f.push(['v0', 'v₀', 'm/s', 'Starting speed (blank: from rest)']);
        if (!o.on && !o.state) {
          f.push(['launch', 'θ₀', '°', 'Launch angle above the horizontal']);
          f.push(['h', 'h', 'm', 'Launch height above the ground (blank: as drawn)']);
          f.push(['t', 't', 's', 'Time of flight (blank: found)']);
          f.push(['range', 'R', 'm', 'Range (found when blank)']);
          f.push(['peak', 'H', 'm', 'Greatest height (found when blank)']);
          f.push(['v', 'v', 'm/s', 'Landing speed (found when blank)']);
        } else if (o.state !== 'circle') {
          f.push(['d', 'd', 'm', 'Distance travelled (? to find)']);
          f.push(['t', 't', 's', 'Time taken (? to find)']);
          f.push(['v', 'v', 'm/s', 'Speed at the end (? to find)']);
        }
      } else if (analysis === 'energy') {
        f.push(['v0', 'v₀', 'm/s', 'Speed at the start (blank: from rest)']);
        f.push(['v', 'v', 'm/s', 'Speed at the end']);
        if (o.on) f.push(['d', 'd', 'm', 'Distance along its path']);
        else {
          f.push(['h', 'h', 'm', 'Height it drops']);
          f.push(['launch', 'θ₀', '°', 'Pendulum: angle it is let go from']);
          f.push(['radius', 'L', 'm', 'Pendulum: length of the string']);
        }
      } else if (analysis === 'collision') {
        f.push(['u', 'u', 'm/s', 'Velocity before (positive to the right)']);
        f.push(['uAngle', '∠', '°', 'Direction before, from +x (2D collisions)']);
        f.push(['w', 'v', 'm/s', 'Velocity after (? to find)']);
        f.push(['wAngle', '∠', '°', 'Direction after, from +x (2D collisions)']);
      }
      return f;
    }
    if (t === 'ramp') return [['angle', 'θ', '°', 'Angle of the ramp (blank: θ)'], ['muS', 'μₛ', '', 'Static friction (blank: smooth)'], ['muK', 'μₖ', '', 'Kinetic friction (blank: smooth)']];
    if (t === 'floor' || t === 'wall' || t === 'ceiling') return [['muS', 'μₛ', '', 'Static friction (blank: smooth)'], ['muK', 'μₖ', '', 'Kinetic friction (blank: smooth)']];
    if (t === 'spring') return [['k', 'k', 'N/m', 'Spring constant'], ['stretch', 'x', 'm', 'Stretch (negative: compressed)']];
    if (t === 'force') return o.drawn ? [['angle', '∠', '°', 'Direction from +x']] : [['magnitude', 'F', 'N', 'Size (blank: a letter; ? to find)'], ['angle', '∠', '°', 'Direction from the +x axis'], ['at', 'at', 'm', 'On a beam: distance from its first end']];
    if (t === 'beam') return [['mass', 'M', 'kg', 'Mass of the beam'], ['length', 'L', 'm', 'Length (blank: as drawn)'], ['angle', 'θ', '°', 'Angle above the horizontal (blank: as drawn)']];
    if (t === 'hinge' || t === 'pivot') return [['at', 'at', 'm', 'Distance from the beam\'s first end']];
    if (t === 'efield') return [['magnitude', 'E', 'N/C', 'Field strength'], ['angle', '∠', '°', 'Direction from +x']];
    if (t === 'rope') {
      var n = (o.nodes || []).length;
      if (n <= 2) return [['angles.0', 'θ', '°', 'Angle of the rope above or below the horizontal (blank: as drawn; ? to find)']];
      return [['angles.0', 'θ₁', '°', 'First end: angle above or below the horizontal (blank: as drawn)'],
        ['angles.' + (n - 2), 'θ₂', '°', 'Last end: angle above or below the horizontal (blank: as drawn)']];
    }
    return [];
  }

  function isBeam(id) {
    var o = find(scene(), id);
    return o && o.type === 'beam';
  }

  function find(row, id) {
    return row.scene.objects.filter(function (o) { return o.id === id; })[0] || null;
  }

  function title(row, o) {
    var name = o.name ? ' ' + o.name : '';
    var extra = '';
    if (o.type === 'force') {
      var on = find(row, o.on);
      extra = on ? ' on ' + (on.name || TYPE_NAMES[on.type].toLowerCase()) : '';
      if (o.drawn) extra = ' (' + (FORCE_KINDS.filter(function (k) { return k[0] === o.kind; })[0] || ['', 'drawn'])[1].toLowerCase() + ')' + extra;
    }
    if (o.type === 'rope') {
      extra = ' ' + (o.nodes || []).map(function (n) {
        var x = find(row, n.id);
        return x ? (x.name || TYPE_NAMES[x.type].toLowerCase()) : '?';
      }).join(' – ');
    }
    return (TYPE_NAMES[o.type] || o.type) + name + extra;
  }

  function showObjects(row) {
    var box = row.el.querySelector('.phys-objects');
    box.innerHTML = '';
    if (!row.scene.objects.length) {
      var empty = document.createElement('div');
      empty.className = 'phys-empty';
      empty.innerHTML = 'Draw the problem with the toolbar above the list, or start from a <b>Setup</b>. Press <b>?</b> for how it works.';
      box.appendChild(empty);
      return;
    }
    row.scene.objects.forEach(function (o) {
      // Ropes and springs are listed after what they join; forces after their body.
      var card = document.createElement('div');
      card.className = 'phys-obj' + (row.selected === o.id ? ' on' : '');
      card.dataset.id = o.id;
      var head = document.createElement('div');
      head.className = 'phys-obj-head';
      head.innerHTML = '<span class="phys-icon"></span><span class="phys-name"></span>';
      head.querySelector('.phys-icon').textContent = ICONS[o.type] || '?';
      head.querySelector('.phys-name').textContent = title(row, o);
      head.title = 'Select it on the graph';
      head.addEventListener('click', function () { select(row, o.id); });
      if (o.type === 'block' || o.type === 'ball' || o.type === 'dot') {
        var nm = document.createElement('input');
        nm.className = 'phys-rename';
        nm.value = o.name || '';
        nm.title = 'Name: the subscript its quantities get (A gives m_A, N_A)';
        nm.addEventListener('input', function () { o.name = nm.value.replace(/[^A-Za-z0-9]/g, '').slice(0, 3); changed(row); });
        head.appendChild(nm);
        var st = document.createElement('select');
        st.className = 'phys-state';
        st.title = 'How it moves';
        st.innerHTML = STATES.map(function (s) { return '<option value="' + s[0] + '">' + s[1] + '</option>'; }).join('');
        st.value = o.state || 'auto';
        st.addEventListener('change', function () {
          o.state = st.value;
          if (o.state === 'circle' && !o.center) {
            o.center = [o.at[0] - 2, o.at[1]];
            hint('Drag the grey centre point to where the circle\'s centre is');
          }
          showObjects(row);
          changed(row, true);
        });
        head.appendChild(st);
      }
      if (o.type === 'force' && o.drawn) {
        var kind = document.createElement('select');
        kind.className = 'phys-state';
        kind.innerHTML = FORCE_KINDS.map(function (k) { return '<option value="' + k[0] + '">' + k[1] + '</option>'; }).join('');
        kind.value = o.kind || 'applied';
        kind.addEventListener('change', function () { o.kind = kind.value; showObjects(row); changed(row, true); });
        head.appendChild(kind);
      }
      if (o.type === 'beam') {
        [['verge', 'About to slip'], ['rotating', 'Turning']].forEach(function (c) {
          var lab = document.createElement('label');
          lab.className = 'phys-check-label';
          lab.innerHTML = '<input type="checkbox"> ' + c[1];
          var cb = lab.querySelector('input');
          cb.checked = !!o[c[0]];
          cb.addEventListener('change', function () { o[c[0]] = cb.checked; changed(row, true); });
          head.appendChild(lab);
        });
      }
      var del = document.createElement('button');
      del.className = 'phys-del';
      del.title = 'Delete';
      del.innerHTML = '&#x2715;';
      del.addEventListener('click', function (e) { e.stopPropagation(); remove(row, o.id); });
      head.appendChild(del);
      card.appendChild(head);
      var fs = fieldsOf(o, row.scene.analysis);
      if (fs.length) {
        var body = document.createElement('div');
        body.className = 'phys-fields';
        fs.forEach(function (fd) {
          var wrap = document.createElement('span');
          wrap.className = 'phys-set';
          wrap.title = fd[3];
          wrap.innerHTML = '<span class="phys-lab"></span><span class="phys-field"></span><span class="phys-unit"></span>';
          wrap.querySelector('.phys-lab').textContent = fd[1] + ' =';
          wrap.querySelector('.phys-unit').textContent = fd[2];
          body.appendChild(wrap);
          field(wrap.querySelector('.phys-field'), getKey(o, fd[0]), function (l) {
            if (getKey(o, fd[0]) === l) return;
            setKey(o, fd[0], l);
            if (fd[0] === 'charge') showSettings(row);
            changed(row);
          });
        });
        card.appendChild(body);
      }
      box.appendChild(card);
    });
  }

  // A key, or 'angles.1' for a rope's second piece.
  function getKey(o, k) {
    var p = k.split('.');
    var v = p.length > 1 ? (o[p[0]] || [])[+p[1]] : o[k];
    return v == null ? '' : String(v);
  }
  function setKey(o, k, v) {
    var p = k.split('.');
    if (p.length === 1) { o[k] = v; return; }
    var list = o[p[0]] = o[p[0]] || [];
    while (list.length <= +p[1]) list.push('');
    list[+p[1]] = v;
  }

  function select(row, id) {
    row.selected = id;
    row.el.querySelectorAll('.phys-obj').forEach(function (c) { c.classList.toggle('on', c.dataset.id === id); });
    var card = row.el.querySelector('.phys-obj[data-id="' + id + '"]');
    if (card) card.scrollIntoView({ block: 'nearest' });
  }

  function remove(row, id) {
    var s = row.scene;
    var gone = {};
    gone[id] = true;
    // What hangs on it goes too: its ropes, springs, forces and supports.
    for (var pass = 0; pass < 3; pass++) {
      s.objects.forEach(function (o) {
        if (gone[o.id]) return;
        var refs = [o.on, o.beam];
        (o.nodes || []).forEach(function (n) { refs.push(n.id); });
        if (o.a && o.a.id) refs.push(o.a.id);
        if (o.b && o.b.id) refs.push(o.b.id);
        if (o.type === 'block' || o.type === 'ball' || o.type === 'dot') {
          if (o.on && gone[o.on]) { delete o.on; }
          return;
        }
        if (refs.some(function (r) { return r && gone[r]; })) gone[o.id] = true;
      });
    }
    s.objects = s.objects.filter(function (o) { return !gone[o.id]; });
    showObjects(row);
    showSettings(row);
    changed(row, true);
  }

  // ---- Talking to the engine ---------------------------------------------------

  var waiting = {};
  var again = {};
  function request(row, op) {
    if (waiting[row.id]) { again[row.id] = op; return; }
    waiting[row.id] = true;
    var view = Object.assign({}, row.view, { animate: op === 'solve' });
    panel.send({ type: 'physics', id: row.id, op: op, scene: row.scene, view: view });
  }

  // Something changed: drawn again, solved again if it was solved.
  var timers = {};
  function changed(row, now) {
    clearTimeout(timers[row.id]);
    var run = function () {
      if (row.solved && !row.scene.drawn) request(row, 'solve');
      else if (row.findings) request(row, 'check');
      else request(row, 'draw');
    };
    if (now) run(); else timers[row.id] = setTimeout(run, 180);
    remember();
  }

  // Undo sees scene changes through the rows' own history.
  var rememberTimer = 0;
  function remember() {
    clearTimeout(rememberTimer);
    rememberTimer = setTimeout(function () { panel.sendRows(); }, 400);
  }

  function solve(row) {
    row.solved = true;
    row.findings = null;
    stopPlay(row);
    setTime(row, 0, true);
    request(row, 'solve');
  }

  function reply(msg) {
    var row = problems().filter(function (r) { return r.id === msg.id; })[0];
    if (!row) return;
    waiting[row.id] = false;
    if (again[row.id]) {
      var op = again[row.id];
      delete again[row.id];
      request(row, op);
    }
    replaceGenerated(row, msg.rows || []);
    if (msg.op === 'solve') {
      row.solution = msg.solution;
      showSolution(row);
      if (row.docAfter) { row.docAfter = false; setTimeout(function () { toDocument(row); }, 0); }
    } else if (msg.op === 'check') {
      row.findings = msg.findings || [];
      showFindings(row);
    } else if (!row.solved) {
      row.el.querySelector('.phys-out').innerHTML = '';
    }
    setTime(row, row.time, true);
    panel.sendRows();
  }

  // ---- The rows that draw it -----------------------------------------------------

  function generatedAfter(row) {
    var rows = panel.rows();
    var out = [];
    for (var i = panel.indexOf(row) + 1; i < rows.length && rows[i].generated && rows[i].physicsOwned; i++) out.push(rows[i]);
    return out;
  }

  function clearGenerated(row) {
    var rows = panel.rows();
    // Also rows saved with the graph, which come back plain generated.
    var i = panel.indexOf(row) + 1;
    while (i < rows.length && rows[i].generated) {
      rows[i].el.parentNode.removeChild(rows[i].el);
      rows.splice(i, 1);
    }
  }

  function styleRow(r, m) {
    ['color', 'fillOpacity', 'width', 'style', 'label', 'showLabel', 'pointSize', 'hidden'].forEach(function (k) {
      r[k] = m[k] !== undefined ? m[k] : (k === 'hidden' || k === 'showLabel' ? false : r[k]);
    });
    if (m.style === undefined) r.style = 'solid';
    if (m.label === undefined) r.label = '';
    r.domain = m.domain || undefined;
    if (m.slider) r.slider = { min: m.slider.min, max: m.slider.max, step: null };
    r.handle = m.handle || null;
  }

  function replaceGenerated(row, made) {
    var old = generatedAfter(row);
    // Rows saved with the graph (not yet ours) are cleared first.
    var rows = panel.rows();
    var next = rows[panel.indexOf(row) + 1 + old.length];
    if (next && next.generated && !next.physicsOwned) {
      clearGenerated(row);
      old = [];
    }
    var at = panel.indexOf(row) + 1;
    made.forEach(function (m, i) {
      var r = old[i];
      if (!r) {
        r = panel.addRow(m.latex, at + i);
        panel.markGenerated(r);
        r.physicsOwned = true;
        r.el.classList.add('phys-gen');
      } else if (r.field.latex() !== m.latex) {
        r.field.latex(m.latex);
      }
      styleRow(r, m);
      panel.paintRow(r);
    });
    for (var i = made.length; i < old.length; i++) {
      var r = old[i];
      r.el.parentNode.removeChild(r.el);
      rows.splice(rows.indexOf(r), 1);
    }
    panel.renumber();
  }

  // ---- Showing the solution -------------------------------------------------------

  function mathSpan(latex) {
    var s = document.createElement('span');
    s.className = 'phys-math';
    MQ.StaticMath(s).latex(latex);
    return s;
  }

  function rich(el, text) {
    String(text || '').split('$').forEach(function (part, i) {
      if (i % 2) el.appendChild(mathSpan(part));
      else el.appendChild(document.createTextNode(part));
    });
  }

  function fmt(v) {
    if (v == null || !isFinite(v)) return '';
    var a = Math.abs(v);
    if (a !== 0 && (a < 1e-3 || a >= 1e7)) {
      var e = v.toExponential(3).split('e');
      return e[0].replace(/\.?0+$/, '') + '\\times10^{' + parseInt(e[1], 10) + '}';
    }
    return String(Math.round(v * 1e4) / 1e4);
  }

  function answerLatex(a) {
    var s = a.name + '=' + a.exact;
    if (a.value) s += '=' + a.value;
    if (a.approx != null && isFinite(a.approx)) {
      var unit = a.unit ? '\\ ' + a.unit : '';
      var deg = a.unit === '' && /theta|alpha|beta|phi|^\\/.test(a.key) && !/mu/.test(a.key) ? '^{\\circ}' : '';
      var shown = fmt(a.approx);
      var last = String(a.value || a.exact).replace(/\^\{\\circ\}$/, '');
      if (last !== shown && Math.abs(parseFloat(last) - a.approx) > 1e-9 * (1 + Math.abs(a.approx)) || !/^-?[0-9.]+$/.test(last)) s += '\\approx ' + shown + deg + unit;
      else s += (/\\circ\}$/.test(s) ? '' : deg) + unit;
    }
    return s;
  }

  function showSolution(row) {
    var out = row.el.querySelector('.phys-out');
    out.innerHTML = '';
    var sol = row.solution;
    if (!sol) return;
    if (sol.error) {
      var err = document.createElement('div');
      err.className = 'phys-error';
      rich(err, sol.error);
      out.appendChild(err);
    }
    if (sol.answers && sol.answers.length) {
      var ans = document.createElement('div');
      ans.className = 'phys-answers';
      sol.answers.forEach(function (a) {
        var line = document.createElement('div');
        line.className = 'phys-answer' + (a.asked ? ' asked' : '');
        var what = document.createElement('span');
        what.className = 'phys-what';
        what.textContent = a.what;
        line.appendChild(what);
        line.appendChild(mathSpan(answerLatex(a)));
        ans.appendChild(line);
      });
      out.appendChild(ans);
    }
    (sol.notes || []).forEach(function (n) {
      var d = document.createElement('div');
      d.className = 'phys-note';
      rich(d, n);
      out.appendChild(d);
    });
    (sol.sections || []).forEach(function (sec, i) {
      var det = document.createElement('details');
      det.className = 'phys-section';
      if (sec.title !== 'Free body diagrams' || sol.sections.length < 3) det.open = i < 4;
      var sum = document.createElement('summary');
      sum.textContent = sec.title;
      det.appendChild(sum);
      sec.steps.forEach(function (st) {
        var d = document.createElement('div');
        d.className = 'phys-step';
        var note = document.createElement('div');
        note.className = 'phys-step-note';
        rich(note, st.note);
        d.appendChild(note);
        if (st.latex) {
          var m = document.createElement('div');
          m.className = 'phys-step-math';
          m.appendChild(mathSpan(st.latex));
          d.appendChild(m);
        }
        det.appendChild(d);
      });
      out.appendChild(det);
    });
  }

  function showFindings(row) {
    var out = row.el.querySelector('.phys-out');
    out.innerHTML = '';
    var list = row.findings || [];
    var right = list.filter(function (f) { return f.verdict === 'right'; }).length;
    var head = document.createElement('div');
    head.className = 'phys-check-head';
    head.textContent = right === list.length && list.length ? 'All ' + right + ' forces are right.' :
      right + ' of ' + list.filter(function (f) { return f.verdict !== 'extra'; }).length + ' forces right.';
    out.appendChild(head);
    var groups = {};
    list.forEach(function (f) { (groups[f.body] = groups[f.body] || []).push(f); });
    Object.keys(groups).forEach(function (b) {
      var o = find(row, b);
      var h = document.createElement('div');
      h.className = 'phys-check-body';
      h.textContent = o ? title(row, o) : b;
      out.appendChild(h);
      groups[b].forEach(function (f) {
        var d = document.createElement('div');
        d.className = 'phys-finding ' + f.verdict;
        d.textContent = (f.verdict === 'right' ? '✓ ' : '✗ ') + f.text;
        if (f.force) d.addEventListener('click', function () { select(row, f.force); });
        out.appendChild(d);
      });
    });
    var reveal = document.createElement('button');
    reveal.className = 'phys-mini';
    reveal.textContent = 'Show the right diagram';
    reveal.addEventListener('click', function () {
      row.scene.drawn = false;
      row.el.querySelector('.pv-drawn').checked = false;
      showSettings(row);
      solve(row);
    });
    out.appendChild(reveal);
  }

  // ---- Animation ------------------------------------------------------------------

  function timeRow(row) {
    return generatedAfter(row).filter(function (r) { return /^t_\{phys\}=/.test(r.field.latex()); })[0];
  }

  function setTime(row, t, quiet) {
    row.time = t;
    row.el.querySelector('.phys-time').value = String(t);
    var r = timeRow(row);
    if (r) {
      var l = 't_{phys}=' + (Math.round(t * 1000) / 1000);
      if (r.field.latex() !== l) {
        r.field.latex(l);
        if (!quiet) panel.sendRows();
      }
    }
  }

  function togglePlay(row) {
    if (row.playing) { stopPlay(row); return; }
    if (!row.solved) solve(row);
    row.playing = true;
    row.el.querySelector('.phys-play').innerHTML = '&#x23F8; Pause';
    var start = performance.now() - row.time * 1000;
    if (row.time >= 2.99) start = performance.now();
    var step = function (now) {
      if (!row.playing) return;
      var t = Math.min(3, (now - start) / 1000);
      setTime(row, t);
      if (t >= 3) { stopPlay(row); return; }
      requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }

  function stopPlay(row) {
    row.playing = false;
    var b = row.el.querySelector('.phys-play');
    if (b) b.innerHTML = '&#x25B6; Play';
  }

  // ---- To a document, and as text -------------------------------------------------

  function workingText(row) {
    var sol = row.solution;
    if (!sol) return '';
    var lines = [];
    (sol.sections || []).forEach(function (sec) {
      lines.push(sec.title);
      sec.steps.forEach(function (st) {
        lines.push('  ' + st.note.replace(/\$/g, '') + (st.latex ? ':  ' + st.latex : ''));
      });
    });
    lines.push('Answers');
    (sol.answers || []).forEach(function (a) { lines.push('  ' + a.what + ': ' + answerLatex(a)); });
    return lines.join('\n');
  }

  function copyWorking(row) {
    if (!row.solution) solve(row);
    var text = workingText(row);
    if (navigator.clipboard && text) navigator.clipboard.writeText(text);
  }

  // Where the scene is, for a document's graph block.
  function bounds(row) {
    var xs = [], ys = [];
    row.scene.objects.forEach(function (o) {
      [o.at, o.a, o.b, o.center].forEach(function (p) {
        if (Array.isArray(p) && p.length === 2) { xs.push(p[0]); ys.push(p[1]); }
      });
    });
    if (!xs.length) return { x: 0, y: 0, w: 20 };
    var x0 = Math.min.apply(null, xs), x1 = Math.max.apply(null, xs);
    var y0 = Math.min.apply(null, ys), y1 = Math.max.apply(null, ys);
    var wide = row.view.separate ? 2.2 : 1.6;
    return { x: (x0 + x1) / 2 + (row.view.separate ? (x1 - x0) * 0.3 + 2 : 0), y: (y0 + y1) / 2, w: Math.max(8, (x1 - x0) * wide + 4, (y1 - y0) * 1.8 + 4) };
  }

  // Into a document: the picture as a graph block, then the working. It
  // goes at the end of the open document, or into a new one.
  function toDocument(row) {
    if (!row.solution) {
      row.docAfter = true;
      solve(row);
      return;
    }
    var lines = [{ type: 'heading', level: 2, text: 'Physics problem' }];
    var rowsForBlock = generatedAfter(row).filter(function (r) { return !r.handle; }).map(function (r) {
      var out = { latex: r.field.latex(), color: r.color, hidden: r.hidden || undefined, style: r.style, width: r.width,
        fillOpacity: r.fillOpacity, pointSize: r.pointSize, label: r.label || undefined, showLabel: r.showLabel || undefined };
      if (r.domain) out.domain = r.domain;
      if (r.slider) out.slider = r.slider;
      return out;
    });
    lines.push({ type: 'graph', rows: rowsForBlock, view: bounds(row), height: 320 });
    var sol = row.solution;
    if (sol.answers && sol.answers.length) {
      lines.push({ type: 'heading', level: 3, text: 'Answers' });
      sol.answers.forEach(function (a) { lines.push({ type: 'text', text: a.what + ': $' + answerLatex(a) + '$' }); });
    }
    (sol.notes || []).forEach(function (n) { lines.push({ type: 'text', text: n }); });
    (sol.sections || []).forEach(function (sec) {
      lines.push({ type: 'heading', level: 3, text: sec.title });
      sec.steps.forEach(function (st) {
        if (st.note) lines.push({ type: 'text', text: st.note });
        if (st.latex) lines.push({ type: 'math', latex: st.latex });
      });
    });
    lines.push({ type: 'math', latex: '' });
    if (window.doc && window.doc.currentPath && window.doc.currentPath()) {
      window.doc.appendLines(lines);
      window.doc.show(true);
    } else {
      var d = new Date();
      var title = 'Physics ' + (d.getMonth() + 1) + '-' + d.getDate();
      panel.send({ type: 'dailyNewDoc', doc: { format: 'graphcalc-document', version: 1, title: title, lines: lines }, folder: 'Physics' });
      hint('Making the document "' + title + '"…');
    }
  }

  // ---- The toolbar --------------------------------------------------------------

  var TOOLS = [
    { group: 'Select', icon: '↖', tools: [{ id: 'select', name: 'Select', hint: 'Drag the points to move things; click one to edit it in the list' }] },
    { group: 'Body', icon: '▭', tools: [
      { id: 'block', name: 'Block', hint: 'Click a floor or ramp to put a block on it, or anywhere for a hanging block' },
      { id: 'ball', name: 'Ball', hint: 'Click to place a ball (on a surface, or in the air to throw it)' },
      { id: 'dot', name: 'Point mass', hint: 'Click to place a point mass' },
      { id: 'charge', name: 'Charge', hint: 'Click to place a charge (type its q in the list)' }
    ] },
    { group: 'Surface', icon: '◺', tools: [
      { id: 'floor', name: 'Floor', hint: 'Click where the floor starts, then where it ends' },
      { id: 'ramp', name: 'Ramp', hint: 'Click the foot of the ramp, then its top' },
      { id: 'wall', name: 'Wall', hint: 'Click the bottom of the wall, then its top' },
      { id: 'ceiling', name: 'Ceiling', hint: 'Click where the ceiling starts, then where it ends' }
    ] },
    { group: 'Connect', icon: '◎', tools: [
      { id: 'rope', name: 'Rope', hint: 'Click a body, any pulleys it goes over, then what it ties to (a body, fixed point or beam)' },
      { id: 'pulley', name: 'Pulley', hint: 'Click where the pulley goes' },
      { id: 'anchor', name: 'Fixed point', hint: 'Click where a rope or spring is tied (a hook in the ceiling)' },
      { id: 'spring', name: 'Spring', hint: 'Click a body, then the body or fixed point the spring joins it to' }
    ] },
    { group: 'Force', icon: '→', tools: [
      { id: 'force', name: 'Push or pull', hint: 'Click a body (or a point on a beam), then the way the force points' },
      { id: 'drawn', name: 'Force on body', hint: 'For drawing a diagram yourself: pick its kind in the list after. Click a body, then the way it points' },
      { id: 'efield', name: 'Electric field', hint: 'Click where the field is, then the way it points' }
    ] },
    { group: 'Beam', icon: '━', tools: [
      { id: 'beam', name: 'Beam', hint: 'Click one end of the beam (ladder, plank, rod), then the other' },
      { id: 'hinge', name: 'Hinge', hint: 'Click a point on a beam for a hinge (pin)' },
      { id: 'pivot', name: 'Pivot', hint: 'Click a point on a beam for a pivot (fulcrum) under it' }
    ] }
  ];

  var tool = TOOLS[0].tools[0];
  var chosen = {};
  var picked = [];
  var hintEl = document.createElement('div');
  hintEl.className = 'geo-hint';

  function hint(text) {
    hintEl.textContent = text || tool.hint || '';
  }

  function build() {
    bar.innerHTML = '';
    TOOLS.forEach(function (g, gi) {
      var cur = chosen[gi] || g.tools[0];
      var wrap = document.createElement('div');
      wrap.className = 'geo-group';
      var b = document.createElement('button');
      b.className = 'geo-tool' + (g.tools.indexOf(tool) >= 0 ? ' on' : '');
      b.title = cur.name + (g.tools.length > 1 ? ' (click again for more)' : '');
      b.innerHTML = '<span class="geo-icon">' + (ICONS[cur.id] || g.icon) + '</span><span class="geo-name">' + cur.name + '</span>';
      b.addEventListener('mousedown', function (e) { e.preventDefault(); });
      b.addEventListener('click', function () {
        if (g.tools.length > 1 && g.tools.indexOf(tool) >= 0) { wrap.classList.toggle('open'); return; }
        closeMenus();
        choose(cur, gi);
      });
      wrap.appendChild(b);
      if (g.tools.length > 1) {
        var menu = document.createElement('div');
        menu.className = 'geo-menu';
        g.tools.forEach(function (t) {
          var item = document.createElement('button');
          item.textContent = t.name;
          if (t === tool) item.className = 'on';
          item.addEventListener('mousedown', function (e) { e.preventDefault(); });
          item.addEventListener('click', function () { closeMenus(); choose(t, gi); });
          menu.appendChild(item);
        });
        wrap.appendChild(menu);
      }
      bar.appendChild(wrap);
    });
    // Setups: whole problems to start from.
    var wrap = document.createElement('div');
    wrap.className = 'geo-group';
    var b = document.createElement('button');
    b.className = 'geo-tool';
    b.title = 'Start from a classic set-up';
    b.innerHTML = '<span class="geo-icon">&#x2630;</span><span class="geo-name">Setups</span>';
    b.addEventListener('mousedown', function (e) { e.preventDefault(); });
    b.addEventListener('click', function () { wrap.classList.toggle('open'); });
    wrap.appendChild(b);
    var menu = document.createElement('div');
    menu.className = 'geo-menu phys-setups';
    SETUPS.forEach(function (s) {
      var item = document.createElement('button');
      item.textContent = s.name;
      item.title = s.tip || '';
      item.addEventListener('mousedown', function (e) { e.preventDefault(); });
      item.addEventListener('click', function () { closeMenus(); setup(s); });
      menu.appendChild(item);
    });
    wrap.appendChild(menu);
    bar.appendChild(wrap);
    var help = document.createElement('button');
    help.className = 'geo-tool';
    help.title = 'How Physics mode works';
    help.innerHTML = '<span class="geo-icon">?</span><span class="geo-name">Help</span>';
    help.addEventListener('mousedown', function (e) { e.preventDefault(); });
    help.addEventListener('click', function () { panel.openHelp('physics'); });
    bar.appendChild(help);
    bar.appendChild(hintEl);
    hint();
  }

  function closeMenus() {
    bar.querySelectorAll('.geo-group.open').forEach(function (w) { w.classList.remove('open'); });
  }
  document.addEventListener('mousedown', function (e) {
    if (!bar.contains(e.target)) closeMenus();
  });

  function choose(t, gi) {
    tool = t;
    if (gi != null) chosen[gi] = t;
    picked = [];
    panel.send({ type: 'geoTool', on: t.id !== 'select' });
    build();
    if (t.id === 'drawn') {
      var row = scene();
      if (!row.scene.drawn) {
        row.scene.drawn = true;
        row.el.querySelector('.pv-drawn').checked = true;
        showSettings(row);
        changed(row, true);
      }
    }
  }

  // ---- Clicks on the graph ---------------------------------------------------------

  function newId(row, prefix) {
    var used = {};
    row.scene.objects.forEach(function (o) { used[o.id] = true; });
    for (var i = 1; ; i++) if (!used[prefix + i]) return prefix + i;
  }

  function nextName(row, types, first) {
    var used = {};
    row.scene.objects.forEach(function (o) { if (types.indexOf(o.type) >= 0 && o.name) used[o.name] = true; });
    if (first === 'A') {
      for (var i = 0; i < 26; i++) { var n = String.fromCharCode(65 + i); if (!used[n]) return n; }
    }
    for (var k = 1; ; k++) if (!used[String(k)]) return String(k);
  }

  function dist(a, b) { return Math.hypot(a[0] - b[0], a[1] - b[1]); }

  function segDist(p, a, b) {
    var dx = b[0] - a[0], dy = b[1] - a[1];
    var l2 = dx * dx + dy * dy;
    var t = l2 ? Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)) : 0;
    var c = [a[0] + t * dx, a[1] + t * dy];
    return { d: dist(p, c), t: t, at: c };
  }

  function isBody(o) { return o.type === 'block' || o.type === 'ball' || o.type === 'dot'; }
  function isSurface(o) { return o.type === 'floor' || o.type === 'ramp' || o.type === 'wall' || o.type === 'ceiling'; }

  // What is under the mouse: a body, pulley, fixed point, beam or surface.
  function hit(row, p, kinds) {
    var best = null;
    row.scene.objects.forEach(function (o) {
      if (kinds && kinds.indexOf(o.type) < 0 && !(kinds.indexOf('body') >= 0 && isBody(o)) && !(kinds.indexOf('surface') >= 0 && isSurface(o))) return;
      var d = Infinity, extra = null;
      if (isBody(o)) {
        var sz = o.size || [1, 0.7];
        d = Math.max(0, dist(p, o.at) - Math.max(sz[0], sz[1]) / 2);
      } else if (o.type === 'pulley') {
        d = Math.max(0, dist(p, o.at) - (o.r || 0.4));
      } else if (o.type === 'anchor') {
        d = dist(p, o.at);
      } else if (o.type === 'beam' || isSurface(o)) {
        var s = segDist(p, o.a, o.b);
        d = s.d;
        extra = s;
      }
      if (d < 0.45 && (!best || d < best.d)) best = { o: o, d: d, seg: extra };
    });
    return best;
  }

  function surfaceFrame(s) {
    var dx = s.b[0] - s.a[0], dy = s.b[1] - s.a[1];
    var l = Math.hypot(dx, dy) || 1;
    var t = [dx / l, dy / l];
    if (s.type === 'ramp' && t[0] < 0) t = [-t[0], -t[1]];
    var n = [-t[1], t[0]];
    if (s.type === 'ceiling') n = [0, -1];
    if (s.type === 'wall') n = [1, 0];
    if (s.type === 'floor') { t = [1, 0]; n = [0, 1]; }
    return { t: t, n: n };
  }

  // A body put down at p: on the surface under it, or on another body.
  function placeBody(row, o, p) {
    var sz = o.size;
    var under = hit(row, p, ['surface', 'body']);
    delete o.on;
    if (under && isBody(under.o) && under.o.id !== o.id && under.o.type === 'block') {
      var lower = under.o;
      o.on = lower.id;
      o.at = [p[0], lower.at[1] + lower.size[1] / 2 + sz[1] / 2];
      return;
    }
    if (under && isSurface(under.o)) {
      var s = under.o, fr = surfaceFrame(s), c = under.seg.at;
      if (s.type === 'wall') {
        var side = p[0] >= c[0] ? 1 : -1;
        o.at = [c[0] + side * sz[0] / 2, c[1]];
      } else {
        o.at = [c[0] + fr.n[0] * sz[1] / 2, c[1] + fr.n[1] * sz[1] / 2];
      }
      o.on = s.id;
      return;
    }
    var beam = hit(row, p, ['beam']);
    if (beam) {
      o.on = beam.o.id;
      var len = dist(beam.o.a, beam.o.b);
      o.at = [beam.seg.at[0], beam.seg.at[1] + 0.12 + sz[1] / 2];
      o.atBeam = String(Math.round(beam.seg.t * len * 10) / 10);
      return;
    }
    o.at = p;
  }

  function round(v, k) { k = k || 10; return Math.round(v * k) / k; }

  function click(e) {
    var row = scene();
    var p = [e.x, e.y];
    var s = row.scene;
    var id = tool.id;
    var made = null;
    if (id === 'select') {
      var h = hit(row, p);
      if (h) select(row, h.o.id);
      return;
    }
    if (id === 'block' || id === 'ball' || id === 'dot' || id === 'charge') {
      var type = id === 'charge' ? 'dot' : id;
      var o = {
        id: newId(row, 'b'), type: type, name: nextName(row, ['block', 'ball', 'dot'], 'A'),
        size: type === 'block' ? [1, 0.7] : type === 'ball' ? [0.8, 0.8] : [0.2, 0.2],
        mass: '', state: 'auto'
      };
      if (id === 'charge') o.charge = '1\\times10^{-6}';
      placeBody(row, o, p);
      s.objects.push(o);
      made = o;
    } else if (id === 'pulley' || id === 'anchor') {
      made = { id: newId(row, id === 'pulley' ? 'p' : 'k'), type: id, at: [round(p[0]), round(p[1])] };
      if (id === 'pulley') made.r = 0.4;
      s.objects.push(made);
    } else if (id === 'floor' || id === 'ramp' || id === 'wall' || id === 'ceiling' || id === 'beam') {
      picked.push([round(p[0]), round(p[1])]);
      if (picked.length < 2) { hint(id === 'ramp' ? 'Now click the top of the ramp' : 'Now click the other end'); return; }
      var a = picked[0], b = picked[1];
      picked = [];
      if (id === 'floor' || id === 'ceiling') b = [b[0], a[1]];
      if (id === 'wall') b = [a[0], b[1]];
      if (id === 'ramp' && b[1] < a[1]) { var t = a; a = b; b = t; }
      made = { id: newId(row, id === 'beam' ? 'm' : 's'), type: id, a: a, b: b };
      if (id === 'ramp') {
        made.angle = String(Math.round(Math.atan2(Math.abs(b[1] - a[1]), Math.abs(b[0] - a[0])) * 180 / Math.PI));
      }
      if (id === 'beam') {
        made.mass = '';
        made.name = '';
      }
      s.objects.push(made);
    } else if (id === 'rope') {
      var hr = hit(row, p, ['body', 'pulley', 'anchor', 'beam']);
      if (!hr) { hint('Click a body, pulley, fixed point or beam'); return; }
      var node = { kind: isBody(hr.o) ? 'body' : hr.o.type === 'beam' ? 'beam' : hr.o.type, id: hr.o.id };
      if (node.kind === 'beam') node.at = String(round(hr.seg.t * dist(hr.o.a, hr.o.b)));
      if (picked.length && picked[picked.length - 1].id === node.id) return;
      picked.push(node);
      if (picked.length === 1 || node.kind === 'pulley') {
        hint(picked.length === 1 ? 'Now click the pulleys it goes over, then what it ties to' : 'Another pulley, or what the rope ties to');
        return;
      }
      made = { id: newId(row, 'r'), type: 'rope', name: nextName(row, ['rope'], '1'), nodes: picked, angles: [] };
      picked = [];
      s.objects.push(made);
    } else if (id === 'spring') {
      var hs = hit(row, p, ['body', 'anchor']);
      if (!hs) { hint('Click a body or fixed point'); return; }
      picked.push({ kind: isBody(hs.o) ? 'body' : 'anchor', id: hs.o.id });
      if (picked.length < 2) { hint('Now click what the other end is joined to'); return; }
      made = { id: newId(row, 'q'), type: 'spring', name: nextName(row, ['spring'], '1'), a: picked[0], b: picked[1], k: '', stretch: '' };
      picked = [];
      s.objects.push(made);
    } else if (id === 'force' || id === 'drawn' || id === 'efield') {
      if (!picked.length) {
        if (id === 'efield') { picked.push({ at: p }); hint('Now click the way the field points'); return; }
        var hf = hit(row, p, ['body', 'beam']);
        if (!hf) { hint('Click a body or beam first'); return; }
        var on = { id: hf.o.id, at: isBody(hf.o) ? hf.o.at : hf.seg.at };
        if (hf.o.type === 'beam') on.along = String(round(hf.seg.t * dist(hf.o.a, hf.o.b)));
        picked.push(on);
        hint('Now click the way it points');
        return;
      }
      var from = picked[0].at;
      var ang = Math.round(Math.atan2(p[1] - from[1], p[0] - from[0]) * 180 / Math.PI);
      if (id === 'efield') {
        made = { id: newId(row, 'e'), type: 'efield', magnitude: '', angle: String(ang), at: from };
      } else {
        made = { id: newId(row, 'f'), type: 'force', on: picked[0].id, angle: String(ang), magnitude: '', name: '' };
        if (picked[0].along) made.at = picked[0].along;
        if (id === 'drawn') { made.drawn = true; made.kind = guessKind(row, picked[0].id, ang); }
      }
      picked = [];
      s.objects.push(made);
    } else if (id === 'hinge' || id === 'pivot') {
      var hb = hit(row, p, ['beam']);
      if (!hb) { hint('Click on a beam'); return; }
      made = { id: newId(row, 'h'), type: id, beam: hb.o.id, at: String(round(hb.seg.t * dist(hb.o.a, hb.o.b))) };
      s.objects.push(made);
    }
    if (made) {
      row.selected = made.id;
      showObjects(row);
      showSettings(row);
      changed(row, true);
      hint();
    }
  }

  // A drawn force's kind, guessed from its direction: down is gravity.
  function guessKind(row, on, ang) {
    if (Math.abs(ang + 90) < 10) return 'gravity';
    var b = find(row, on);
    if (b && b.on) {
      var s = find(row, b.on);
      if (s && isSurface(s)) {
        var fr = surfaceFrame(s);
        var a = Math.atan2(fr.n[1], fr.n[0]) * 180 / Math.PI;
        if (Math.abs(((ang - a + 540) % 360) - 180) < 15) return 'normal';
        return 'friction';
      }
    }
    return 'tension';
  }

  // ---- Dragging handles ------------------------------------------------------------

  function handleOf(rowId) {
    var r = panel.rows().filter(function (x) { return x.id === rowId; })[0];
    if (!r || !r.physicsOwned || !r.handle) return null;
    var owner = null, rows = panel.rows(), i = rows.indexOf(r);
    while (i >= 0 && rows[i] !== undefined && rows[i].kind !== 'physics') i--;
    owner = rows[i];
    return owner ? { row: owner, handle: r.handle } : null;
  }

  function drag(owner, h, x, y) {
    var o = find(owner, h.id);
    if (!o) return;
    var p = [round(x, 20), round(y, 20)];
    if (isBody(o)) {
      if (h.part === 'center') { o.center = p; }
      else {
        placeBody(owner, o, p);
        // Its forces drawn by hand stay with it.
      }
    } else if (o.type === 'pulley' || o.type === 'anchor' || o.type === 'efield') {
      o.at = p;
    } else if (isSurface(o) || o.type === 'beam') {
      var other = h.part === 'a' ? o.b : o.a;
      if (o.type === 'floor' || o.type === 'ceiling') p = [p[0], other[1]];
      if (o.type === 'wall') p = [other[0], p[1]];
      o[h.part] = p;
      if (o.type === 'ramp') {
        o.angle = String(Math.round(Math.atan2(Math.abs(o.b[1] - o.a[1]), Math.abs(o.b[0] - o.a[0])) * 180 / Math.PI));
      }
      // Bodies on it move with it.
      owner.scene.objects.forEach(function (b) {
        if (isBody(b) && b.on === o.id) placeBody(owner, b, b.at);
      });
    } else if (o.type === 'force' && h.part === 'tip') {
      var body = find(owner, o.on);
      var from = body ? body.at : p;
      o.angle = String(Math.round(Math.atan2(p[1] - from[1], p[0] - from[0]) * 180 / Math.PI));
    }
    showObjects(owner);
    changed(owner);
  }

  var originalMove = window.engine.movePoint;
  window.engine.movePoint = function (id, x, y) {
    var h = handleOf(id);
    if (h) { drag(h.row, h.handle, x, y); return; }
    if (originalMove) originalMove(id, x, y);
  };

  var originalClick = window.engine.geoClick;
  window.engine.geoClick = function (e) {
    if (panel.mode() === 'physics') click(e);
    else if (originalClick) originalClick(e);
  };

  // ---- Mode ----------------------------------------------------------------------

  function mode(m) {
    var on = m === 'physics';
    bar.hidden = !on;
    document.body.classList.toggle('physics-mode', on);
    if (!on && tool.id !== 'select') {
      tool = TOOLS[0].tools[0];
      picked = [];
    }
    if (on) build();
  }

  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape' && panel.mode() === 'physics' && tool.id !== 'select') {
      choose(TOOLS[0].tools[0], 0);
    }
  });

  function pick(id) {
    for (var g = 0; g < TOOLS.length; g++) {
      for (var t = 0; t < TOOLS[g].tools.length; t++) {
        if (TOOLS[g].tools[t].id === id) { choose(TOOLS[g].tools[t], g); return true; }
      }
    }
    return false;
  }

  // ---- Setups --------------------------------------------------------------------

  var SETUPS = [
    { name: 'Block on a ramp', tip: 'A block on a rough 30° ramp', scene: {
      objects: [
        { id: 's1', type: 'ramp', a: [-4, 0], b: [3, 4.04], angle: '30', muS: '0.4', muK: '0.3' },
        { id: 's2', type: 'floor', a: [-7, 0], b: [6, 0] },
        { id: 'b1', type: 'block', name: 'A', size: [1, 0.7], mass: '5', state: 'auto', on: 's1', at: [-0.675, 2.223] }
      ] } },
    { name: 'Atwood machine', tip: 'Two masses over one pulley', scene: {
      objects: [
        { id: 's1', type: 'ceiling', a: [-3, 6], b: [3, 6] },
        { id: 'p1', type: 'pulley', at: [0, 5], r: 0.6 },
        { id: 'b1', type: 'block', name: 'A', size: [0.8, 0.8], mass: '3', state: 'auto', at: [-0.6, 2] },
        { id: 'b2', type: 'block', name: 'B', size: [0.8, 0.8], mass: '5', state: 'auto', at: [0.6, 3] },
        { id: 'r1', type: 'rope', name: '1', nodes: [{ kind: 'body', id: 'b1' }, { kind: 'pulley', id: 'p1' }, { kind: 'body', id: 'b2' }], angles: [] }
      ] } },
    { name: 'Table and hanging mass', tip: 'A block on a table pulled by a hanging mass over a pulley', scene: {
      objects: [
        { id: 's1', type: 'floor', a: [-6, 0], b: [2, 0], muS: '0.3', muK: '0.2' },
        { id: 'p1', type: 'pulley', at: [2.3, 0.05], r: 0.3 },
        { id: 'b1', type: 'block', name: 'A', size: [1, 0.7], mass: '4', state: 'auto', on: 's1', at: [-2, 0.35] },
        { id: 'b2', type: 'block', name: 'B', size: [0.7, 0.7], mass: '2', state: 'auto', at: [2.6, -2.5] },
        { id: 'r1', type: 'rope', name: '1', nodes: [{ kind: 'body', id: 'b1' }, { kind: 'pulley', id: 'p1' }, { kind: 'body', id: 'b2' }], angles: [] }
      ] } },
    { name: 'Ramp and hanging mass', tip: 'A block on a ramp tied over a pulley at the top to a hanging mass', scene: {
      objects: [
        { id: 's1', type: 'ramp', a: [-5, 0], b: [2, 4.04], angle: '30', muK: '0.2' },
        { id: 's2', type: 'floor', a: [-7, 0], b: [5, 0] },
        { id: 'p1', type: 'pulley', at: [2.25, 4.45], r: 0.35 },
        { id: 'b1', type: 'block', name: 'A', size: [1, 0.7], mass: '4', state: 'auto', on: 's1', at: [-1.675, 2.223] },
        { id: 'b2', type: 'block', name: 'B', size: [0.7, 0.7], mass: '3', state: 'auto', at: [2.6, 2] },
        { id: 'r1', type: 'rope', name: '1', nodes: [{ kind: 'body', id: 'b1' }, { kind: 'pulley', id: 'p1' }, { kind: 'body', id: 'b2' }], angles: [] }
      ] } },
    { name: 'Pushed block', tip: 'A block pushed across a rough floor at an angle', scene: {
      objects: [
        { id: 's1', type: 'floor', a: [-6, 0], b: [6, 0], muK: '0.25' },
        { id: 'b1', type: 'block', name: 'A', size: [1.2, 0.8], mass: '10', state: 'auto', on: 's1', at: [0, 0.4] },
        { id: 'f1', type: 'force', on: 'b1', magnitude: '50', angle: '30', name: '' }
      ] } },
    { name: 'Stacked blocks', tip: 'A block on a block, the bottom one pulled', scene: {
      objects: [
        { id: 's1', type: 'floor', a: [-6, 0], b: [6, 0] },
        { id: 'b1', type: 'block', name: 'A', size: [2, 0.8], mass: '6', state: 'auto', on: 's1', at: [0, 0.4] },
        { id: 'b2', type: 'block', name: 'B', size: [1, 0.6], mass: '2', state: 'auto', on: 'b1', at: [0, 1.1] },
        { id: 'f1', type: 'force', on: 'b1', magnitude: '24', angle: '0', name: '' }
      ] } },
    { name: 'Hanging sign', tip: 'A weight held by two ropes at angles', scene: {
      objects: [
        { id: 's1', type: 'ceiling', a: [-4, 3], b: [4, 3] },
        { id: 'k1', type: 'anchor', at: [-3, 3] },
        { id: 'k2', type: 'anchor', at: [2, 3] },
        { id: 'b1', type: 'block', name: 'A', size: [1, 0.7], mass: '10', state: 'rest', at: [0, 0] },
        { id: 'r1', type: 'rope', name: '1', nodes: [{ kind: 'body', id: 'b1' }, { kind: 'anchor', id: 'k1' }], angles: ['45'] },
        { id: 'r2', type: 'rope', name: '2', nodes: [{ kind: 'body', id: 'b1' }, { kind: 'anchor', id: 'k2' }], angles: ['60'] }
      ] } },
    { name: 'Block on a spring', tip: 'A mass hanging at rest from a spring', scene: {
      objects: [
        { id: 's1', type: 'ceiling', a: [-2, 4], b: [2, 4] },
        { id: 'k1', type: 'anchor', at: [0, 4] },
        { id: 'b1', type: 'block', name: 'A', size: [1, 0.8], mass: '2', state: 'rest', at: [0, 1] },
        { id: 'q1', type: 'spring', name: '1', a: { kind: 'body', id: 'b1' }, b: { kind: 'anchor', id: 'k1' }, k: '200', stretch: '?' }
      ] } },
    { name: 'Banked curve', tip: 'A car going round a banked bend with no friction', scene: {
      objects: [
        { id: 's1', type: 'ramp', a: [-3, 0], b: [2, 2.89], angle: '30' },
        { id: 'b1', type: 'block', name: 'A', size: [1, 0.6], mass: '1000', state: 'circle', on: 's1', at: [-0.15, 1.9], center: [-6, 1.9], radius: '50', v: '?' }
      ] } },
    { name: 'Conical pendulum', tip: 'A ball on a string going round in a horizontal circle', scene: {
      objects: [
        { id: 's1', type: 'ceiling', a: [-3, 5], b: [3, 5] },
        { id: 'k1', type: 'anchor', at: [0, 5] },
        { id: 'b1', type: 'ball', name: 'A', size: [0.6, 0.6], mass: '0.5', state: 'circle', at: [2, 1.54], center: [0, 1.54], radius: '2', v: '?' },
        { id: 'r1', type: 'rope', name: '1', nodes: [{ kind: 'body', id: 'b1' }, { kind: 'anchor', id: 'k1' }], angles: ['60'] }
      ] } },
    { name: 'Ladder against a wall', tip: 'A ladder on a rough floor, leaning on a smooth wall', scene: {
      objects: [
        { id: 's1', type: 'floor', a: [-4, 0], b: [4, 0], muS: '0.4' },
        { id: 's2', type: 'wall', a: [2.5, 0], b: [2.5, 6] },
        { id: 'm1', type: 'beam', name: '', a: [-0.5, 0], b: [2.5, 5.2], mass: '20', length: '6', angle: '60' }
      ] } },
    { name: 'Beam on a hinge', tip: 'A beam hinged to a wall, held up by a rope, with a weight on the end', scene: {
      objects: [
        { id: 's1', type: 'wall', a: [-3, -1], b: [-3, 4] },
        { id: 'm1', type: 'beam', name: '', a: [-3, 0], b: [1, 0], mass: '10', length: '4', angle: '0' },
        { id: 'h1', type: 'hinge', beam: 'm1', at: '0' },
        { id: 'k1', type: 'anchor', at: [-3, 3] },
        { id: 'r1', type: 'rope', name: '1', nodes: [{ kind: 'beam', id: 'm1', at: '4' }, { kind: 'anchor', id: 'k1' }], angles: ['37'] }
      ] } },
    { name: 'Seesaw', tip: 'Two children balanced on a plank over a pivot', scene: {
      objects: [
        { id: 'm1', type: 'beam', name: '', a: [-3, 1], b: [3, 1], mass: '0', length: '6', angle: '0' },
        { id: 'h1', type: 'pivot', beam: 'm1', at: '3' },
        { id: 'b1', type: 'block', name: 'A', size: [0.7, 0.7], mass: '30', state: 'rest', on: 'm1', atBeam: '1.5', at: [-1.5, 1.47] },
        { id: 'b2', type: 'block', name: 'B', size: [0.7, 0.7], mass: '20', state: 'rest', on: 'm1', atBeam: '?', at: [2, 1.47] }
      ] } },
    { name: 'Projectile', tip: 'A ball thrown from a cliff', scene: {
      analysis: 'motion',
      objects: [
        { id: 's1', type: 'floor', a: [-2, 0], b: [14, 0] },
        { id: 'b1', type: 'ball', name: 'A', size: [0.4, 0.4], mass: '1', state: 'auto', at: [0, 3.2], v0: '15', launch: '30', h: '3' }
      ] } },
    { name: 'Block sliding down (energy)', tip: 'Speed at the bottom of a rough ramp, by work and energy', scene: {
      analysis: 'energy',
      objects: [
        { id: 's1', type: 'ramp', a: [-4, 0], b: [3, 4.04], angle: '30', muK: '0.2' },
        { id: 'b1', type: 'block', name: 'A', size: [1, 0.7], mass: '2', state: 'sliding', on: 's1', at: [1.95, 3.74], d: '5', v: '?' }
      ] } },
    { name: 'Pendulum (energy)', tip: 'Speed at the bottom of a swing', scene: {
      analysis: 'energy',
      objects: [
        { id: 's1', type: 'ceiling', a: [-2, 4], b: [2, 4] },
        { id: 'k1', type: 'anchor', at: [0, 4] },
        { id: 'b1', type: 'ball', name: 'A', size: [0.5, 0.5], mass: '1', state: 'rest', at: [1.5, 1.4], launch: '35', radius: '3', v: '?' },
        { id: 'r1', type: 'rope', name: '1', nodes: [{ kind: 'body', id: 'b1' }, { kind: 'anchor', id: 'k1' }], angles: [] }
      ] } },
    { name: 'Collision', tip: 'Two carts colliding head-on', scene: {
      analysis: 'collision', collision: 'elastic',
      objects: [
        { id: 's1', type: 'floor', a: [-6, 0], b: [6, 0] },
        { id: 'b1', type: 'block', name: 'A', size: [1, 0.6], mass: '2', state: 'auto', on: 's1', at: [-2, 0.3], u: '3', w: '?' },
        { id: 'b2', type: 'block', name: 'B', size: [1, 0.6], mass: '1', state: 'auto', on: 's1', at: [1, 0.3], u: '0', w: '?' }
      ] } },
    { name: 'Three charges', tip: 'The net electric force on a charge between two others', scene: {
      g: '0',
      objects: [
        { id: 'b1', type: 'dot', name: 'A', size: [0.2, 0.2], mass: '', charge: '2\\times10^{-6}', state: 'rest', at: [-2, 0] },
        { id: 'b2', type: 'dot', name: 'B', size: [0.2, 0.2], mass: '', charge: '-3\\times10^{-6}', state: 'rest', at: [2, 0] },
        { id: 'b3', type: 'dot', name: 'C', size: [0.2, 0.2], mass: '0.01', charge: '1\\times10^{-6}', state: 'auto', at: [0, 1] }
      ], ke: '8.99\\times10^{9}' } },
    { name: 'Charge in a field', tip: 'A charged ball hanging in a sideways electric field', scene: {
      objects: [
        { id: 's1', type: 'ceiling', a: [-2, 4], b: [2, 4] },
        { id: 'k1', type: 'anchor', at: [0, 4] },
        { id: 'e1', type: 'efield', magnitude: '2\\times10^{4}', angle: '0', at: [-3, 1.5] },
        { id: 'b1', type: 'ball', name: 'A', size: [0.4, 0.4], mass: '0.002', charge: '5\\times10^{-7}', state: 'rest', at: [1, 1.2] },
        { id: 'r1', type: 'rope', name: '1', nodes: [{ kind: 'body', id: 'b1' }, { kind: 'anchor', id: 'k1' }], angles: ['?'] }
      ], g: '9.8' } }
  ];

  function setup(s, into) {
    var row = into || scene();
    var copy = JSON.parse(JSON.stringify(s.scene));
    row.scene = Object.assign(blank(), copy);
    row.solved = false;
    row.solution = null;
    row.findings = null;
    row.selected = null;
    var q = function (sel) { return row.el.querySelector(sel); };
    q('.phys-analysis').value = row.scene.analysis;
    q('.phys-collision').value = row.scene.collision;
    row.gField.latex(row.scene.g || '');
    row.keField.latex(row.scene.ke || '');
    q('.pv-drawn').checked = !!row.scene.drawn;
    showObjects(row);
    showSettings(row);
    row.el.querySelector('.phys-out').innerHTML = '';
    changed(row, true);
  }

  // ---- Wiring -------------------------------------------------------------------

  window.physicsRows = {
    add: add, saved: saved, setup: setup, setups: SETUPS,
    // A practice problem's scene, in a problem row of its own.
    open: function (sc, title) {
      var gb = document.querySelector('#views button[data-view="graph"]');
      if (gb) gb.click();
      var mb = document.querySelector('#mode button[data-mode="physics"]');
      if (panel.mode() !== 'physics' && mb) mb.click();
      var row = problems().filter(function (r) { return !r.scene.objects.length; })[0];
      if (!row) {
        var rows = panel.rows();
        var at = rows.length;
        var last = rows[at - 1];
        if (last && !last.kind && last.field && last.field.latex() === '') at--;
        row = add(at, null);
      }
      current = row;
      setup({ scene: sc }, row);
      if (title) row.el.querySelector('.phys-title').textContent = title;
      row.el.scrollIntoView({ block: 'nearest' });
      panel.sendRows();
    },
    ensure: function () {
      if (problems().length) return;
      var rows = panel.rows();
      var at = rows.length;
      // Before the empty row at the end.
      var last = rows[at - 1];
      if (last && !last.kind && last.field && last.field.latex() === '') at--;
      current = add(at, null);
      panel.sendRows();
    },
  };
  window.physics = { reply: reply, mode: mode, pick: pick, tools: TOOLS, scene: scene, solve: function () { solve(scene()); } };
  mode(panel.mode());

  // Palette entries, when the command palette is there.
  if (window.palette && window.palette.register) {
    window.palette.register([
      { id: 'physics-new', title: 'Physics: new problem', keywords: 'physics free body diagram force newton', run: function () {
        var r = add(panel.rows().length, null); current = r; r.el.scrollIntoView({ block: 'nearest' }); panel.sendRows();
      } },
      { id: 'physics-solve', title: 'Physics: solve the problem', keywords: 'physics solve fbd', run: function () { solve(scene()); } },
      { id: 'physics-help', title: 'Physics: how it works', keywords: 'physics help guide', run: function () { panel.openHelp('physics'); } }
    ].concat(SETUPS.map(function (s, i) {
      return { id: 'physics-setup-' + i, title: 'Physics setup: ' + s.name, keywords: 'physics ' + (s.tip || ''), run: function () { setup(s); } };
    })));
  }
})();
