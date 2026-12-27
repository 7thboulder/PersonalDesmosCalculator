// GIF and video export: the box that sets up an animation (a slider swept
// across its range, a 3D spin, a zoom into the view) or a recording of the
// graph as it is used. The engine draws and writes the frames (record.rs).
(function () {
  var box = document.getElementById('record');
  if (!box) return;
  var pill = document.getElementById('rec-pill');
  var $ = function (sel) { return box.querySelector(sel); };
  var send = function (msg) { window.panel.send(msg); };
  var info = null;
  var kind = 'slider';
  var format = 'gif';
  // form: setting up; working: drawing frames; done: saved (or failed).
  var stage = 'form';
  var savedPath = null;
  var pendingNote = '';
  var pillTimer = null, pillStart = 0;

  var SIZES = [[1280, 720], [1920, 1080], [1080, 1080], [800, 600], [3840, 2160]];

  function num(text) {
    var t = String(text).trim().replace(/\u2212/g, '-').replace(/\s+/g, '');
    if (/^-?\u03c0$|^-?pi$/i.test(t)) return (t[0] === '-' ? -1 : 1) * Math.PI;
    if (t === '') return NaN;
    var v = Number(t);
    return isFinite(v) ? v : NaN;
  }
  function show(v) {
    if (!isFinite(v)) return '';
    var a = Math.abs(v);
    var text = a !== 0 && (a < 1e-4 || a >= 1e7) ? v.toExponential(4).replace(/\.?0+e/, 'e') : String(+v.toPrecision(8));
    return text.replace('-', '\u2212');
  }
  function plainName(latex) {
    return String(latex).replace(/\\left|\\right|\\operatorname\{([^}]*)\}/g, '$1')
      .replace(/\\([a-zA-Z]+)/g, function (m, g) { return GREEK[g] || g; })
      .replace(/[{}]/g, '');
  }
  var GREEK = {
    alpha: '\u03b1', beta: '\u03b2', gamma: '\u03b3', delta: '\u03b4', epsilon: '\u03b5', zeta: '\u03b6',
    eta: '\u03b7', theta: '\u03b8', iota: '\u03b9', kappa: '\u03ba', lambda: '\u03bb', mu: '\u03bc',
    nu: '\u03bd', xi: '\u03be', pi: '\u03c0', rho: '\u03c1', sigma: '\u03c3', tau: '\u03c4',
    upsilon: '\u03c5', phi: '\u03c6', chi: '\u03c7', psi: '\u03c8', omega: '\u03c9'
  };

  function setStage(s) {
    stage = s;
    box.classList.toggle('working', s === 'working');
    box.classList.toggle('finished', s === 'done');
    $('.go').style.display = s === 'form' ? '' : 'none';
    $('.open-file').style.display = s === 'done' && savedPath ? '' : 'none';
    $('.cancel').textContent = s === 'done' ? 'Close' : 'Cancel';
  }

  function pick(group, attr, value) {
    box.querySelectorAll(group + ' button').forEach(function (b) {
      b.classList.toggle('on', b.dataset[attr] === value);
    });
  }

  function refresh() {
    var three = info && info.threeD;
    box.querySelector('[data-kind="spin"]').style.display = three ? '' : 'none';
    if (kind === 'spin' && !three) kind = 'zoom';
    pick('.rec-kinds', 'kind', kind);
    pick('.rec-formats', 'format', format);
    box.querySelectorAll('.rec-part').forEach(function (p) {
      p.style.display = p.dataset.for === kind ? '' : 'none';
    });
    var live = kind === 'live';
    $('.rec-timing').style.display = live ? 'none' : '';
    $('.rec-size-line').style.display = live ? 'none' : '';
    var none = !info || !info.sliders.length;
    $('.rec-no-sliders').style.display = none ? '' : 'none';
    $('.rec-slider').closest('.rec-line').style.display = none ? 'none' : '';
    $('.rec-from').closest('.rec-line').style.display = none ? 'none' : '';
    $('.rec-back').closest('label').style.display = none ? 'none' : '';
    var fps = Number($('.rec-fps').value);
    var note = format === 'gif'
      ? 'Plays anywhere and loops by itself. Each frame keeps at most 256 colors, so smooth shading (fractals) can band; MP4 keeps it smooth and is usually smaller.'
      : 'H.264 video: plays in browsers, on phones, in PowerPoint and on Windows and Mac.';
    if (format === 'gif' && fps > 50) note += ' GIFs play at most 50 frames a second, so this one will.';
    $('.rec-format-note').textContent = note;
    if (live && info && !info.canRecord) {
      $('.rec-error').textContent = 'This window\u2019s graphics can\u2019t be read back for recording. Slider, Spin and Zoom still work.';
    } else if ($('.rec-error').dataset.kind === 'live') {
      $('.rec-error').textContent = '';
    }
    $('.rec-error').dataset.kind = live ? 'live' : '';
    var sizes = $('.rec-size');
    if (info && sizes.dataset.for !== info.width + 'x' + info.height) {
      var keep = sizes.value;
      sizes.innerHTML = '';
      var here = document.createElement('option');
      here.value = '';
      here.textContent = 'This graph (' + info.width + ' \u00d7 ' + info.height + ')';
      sizes.appendChild(here);
      SIZES.forEach(function (s) {
        var o = document.createElement('option');
        o.value = s[0] + 'x' + s[1];
        o.textContent = s[0] + ' \u00d7 ' + s[1];
        sizes.appendChild(o);
      });
      sizes.value = keep || '';
      if (sizes.value !== keep) sizes.value = '';
      sizes.dataset.for = info.width + 'x' + info.height;
    }
  }

  function fillSlider() {
    var s = info && info.sliders.filter(function (x) { return String(x.id) === $('.rec-slider').value; })[0];
    if (!s) return;
    $('.rec-from').value = show(s.min);
    $('.rec-to').value = show(s.max);
  }

  function showInfo(i) {
    info = i;
    if (i.busy) {
      if (stage === 'form') return;
      box.classList.add('open');
      return;
    }
    var sel = $('.rec-slider');
    var was = sel.value;
    sel.innerHTML = '';
    i.sliders.forEach(function (s) {
      var o = document.createElement('option');
      o.value = String(s.id);
      o.textContent = plainName(s.latex) + ' = ' + show(s.value);
      sel.appendChild(o);
    });
    if (was && i.sliders.some(function (s) { return String(s.id) === was; })) sel.value = was;
    else fillSlider();
    if (!box.classList.contains('open')) {
      kind = i.threeD ? 'spin' : i.sliders.length ? 'slider' : 'zoom';
      fillSlider();
    }
    var from = i.viewWidth < i.homeWidth * 0.5 ? i.homeWidth : i.viewWidth * 20;
    $('.rec-zoom-from').value = show(from);
    $('.rec-zoom-to').textContent = show(i.viewWidth);
    $('.rec-zoom-note').textContent = i.extreme
      ? 'The zoom closes in on the middle of the view at a steady rate. Extreme zoom is on, so it can go as deep as the view is; past about 1e\u221211 wide only fractal rows show.'
      : 'The zoom closes in on the middle of the view at a steady rate, so each second goes the same number of times deeper.';
    $('.rec-error').textContent = '';
    savedPath = null;
    setStage('form');
    refresh();
    box.classList.add('open');
  }

  function close() {
    box.classList.remove('open');
    if (stage !== 'working') setStage('form');
  }

  function start() {
    var err = $('.rec-error');
    err.textContent = '';
    var motion;
    if (kind === 'slider') {
      if (!info.sliders.length) { err.textContent = 'Make a slider first, such as a = 1.'; return; }
      var from = num($('.rec-from').value), to = num($('.rec-to').value);
      if (isNaN(from) || isNaN(to)) { err.textContent = 'Type numbers for where the slider starts and ends.'; return; }
      if (from === to) { err.textContent = 'The slider would stand still: give it two different ends.'; return; }
      motion = { kind: 'slider', id: Number($('.rec-slider').value), from: from, to: to, back: $('.rec-back').checked };
    } else if (kind === 'spin') {
      var turns = num($('.rec-turns').value);
      if (isNaN(turns) || turns === 0) { err.textContent = 'Type how many turns, such as 1.'; return; }
      motion = { kind: 'spin', turns: turns };
    } else if (kind === 'zoom') {
      var w = num($('.rec-zoom-from').value);
      if (!(w > 0)) { err.textContent = 'Type how wide the zoom starts, a number above 0.'; return; }
      if (Math.abs(Math.log(w / info.viewWidth)) < 1e-6) { err.textContent = 'That is this view\u2019s own width, so nothing would move: zoom out or in first, or type another width.'; return; }
      motion = { kind: 'zoom', fromWidth: w, out: $('.rec-zoom-out').checked };
    } else {
      if (!info.canRecord) return;
      motion = { kind: 'live' };
    }
    var seconds = num($('.rec-seconds').value);
    if (kind !== 'live' && !(seconds > 0 && seconds <= 600)) {
      err.textContent = 'Type a length from 0.1 to 600 seconds.';
      return;
    }
    var size = $('.rec-size').value ? $('.rec-size').value.split('x').map(Number) : null;
    pendingNote = '';
    if (kind !== 'live') {
      setStage('working');
      $('.rec-bar div').style.width = '0';
      $('.rec-count').textContent = 'Choose where to save it\u2026';
    }
    send({ type: 'recordStart', motion: motion, format: format, fps: Number($('.rec-fps').value), seconds: seconds, size: size });
  }

  function progress(i, n) {
    if (stage !== 'working') return;
    $('.rec-bar div').style.width = (100 * i / Math.max(1, n)).toFixed(1) + '%';
    $('.rec-count').textContent = i < n ? 'Drawing frame ' + i + ' of ' + n + '\u2026' : 'Finishing the file\u2026';
  }

  function size(bytes) {
    if (bytes >= 1e6) return (bytes / 1e6).toFixed(1) + ' MB';
    return Math.max(1, Math.round(bytes / 1e3)) + ' KB';
  }

  function done(r) {
    if (r.cancelled) {
      // Unasked: the save box was closed, so the form is still wanted.
      setStage('form');
      if (!r.unasked) close();
      return;
    }
    if (r.error) {
      savedPath = null;
      setStage('form');
      $('.rec-error').textContent = 'Couldn\u2019t save ' + (r.name || 'it') + ': ' + r.error;
      box.classList.add('open');
      return;
    }
    savedPath = r.path;
    $('.rec-saved').textContent = 'Saved ' + r.name + ' (' + size(r.bytes) + ', ' +
      r.frames + (r.frames === 1 ? ' frame' : ' frames') + ').' + (pendingNote ? ' ' + pendingNote : '');
    pendingNote = '';
    setStage('done');
    box.classList.add('open');
  }

  function recording(on) {
    pill.classList.toggle('open', on);
    clearInterval(pillTimer);
    if (on) {
      close();
      pillStart = Date.now();
      var tick = function () {
        var s = Math.floor((Date.now() - pillStart) / 1000);
        pill.querySelector('.rec-time').textContent = Math.floor(s / 60) + ':' + ('0' + s % 60).slice(-2);
      };
      tick();
      pillTimer = setInterval(tick, 500);
    }
  }

  box.querySelector('.rec-kinds').addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b) return;
    kind = b.dataset.kind;
    $('.rec-error').textContent = '';
    refresh();
  });
  box.querySelector('.rec-formats').addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b) return;
    format = b.dataset.format;
    refresh();
  });
  $('.rec-fps').addEventListener('change', refresh);
  $('.rec-slider').addEventListener('change', fillSlider);
  $('.go').addEventListener('click', start);
  $('.cancel').addEventListener('click', function () {
    if (stage === 'working') {
      send({ type: 'recordCancel' });
      $('.rec-count').textContent = 'Stopping\u2026';
    } else {
      close();
    }
  });
  $('.open-file').addEventListener('click', function () {
    if (savedPath) send({ type: 'recordOpen', path: savedPath });
  });
  box.addEventListener('mousedown', function (e) {
    if (e.target === box && stage !== 'working') { e.preventDefault(); close(); }
  });
  box.addEventListener('keydown', function (e) {
    if (e.key === 'Escape' && stage !== 'working') { e.preventDefault(); e.stopPropagation(); close(); }
    if (e.key === 'Enter' && stage === 'form' && e.target.tagName === 'INPUT') { e.preventDefault(); start(); }
  });
  pill.querySelector('.rec-stop').addEventListener('click', function () { send({ type: 'recordStop' }); });
  var btn = document.getElementById('record-btn');
  if (btn) btn.addEventListener('click', function () { send({ type: 'recordInfo' }); });

  if (window.palette && window.palette.register) {
    window.palette.register([
      { id: 'record.export', title: 'Export GIF or video', group: 'Command', detail: 'Slider, spin, zoom or record', keywords: 'gif mp4 video animation movie record export save', view: 'graph', run: function () { send({ type: 'recordInfo' }); } },
      { id: 'record.stop', title: 'Stop recording', group: 'Command', keywords: 'gif mp4 video record stop', view: 'graph', when: function () { return pill.classList.contains('open'); }, run: function () { send({ type: 'recordStop' }); } }
    ]);
  }

  window.recorder = {
    open: function () { send({ type: 'recordInfo' }); },
    info: showInfo,
    progress: progress,
    done: done,
    recording: recording,
    note: function (text) { pendingNote = text; }
  };
})();
